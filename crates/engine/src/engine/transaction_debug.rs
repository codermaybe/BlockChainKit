use super::{Engine, StartRequest, storage_error};
use crate::{
    adapters::transaction_debug::DebugAbi,
    domain::{
        error::{ErrorCode, StructuredError, invalid_request},
        operation::OperationRecord,
        plan::{
            Address, InspectionMethod, PreparedPlan, RawAdapterSpec, RawMethod, normalize_network,
        },
        transaction_debug::{
            ContractCallDraft, DebugAbiInput, FrozenTraceAbiBinding, StartCallDebugRequest,
            StartTransactionDebugRequest, TraceAbiBindingRequest,
        },
        transaction_inspection::transaction_hash,
    },
};

impl Engine {
    async fn read_debug_abi(
        &self,
        input: &DebugAbiInput,
    ) -> Result<crate::domain::abi_directory::AbiDocument, StructuredError> {
        match input {
            DebugAbiInput::Directory(selection) => self.read_directory_abi(selection.clone()).await,
            DebugAbiInput::Inline(document) => {
                if document.abi.len() > crate::domain::abi_directory::MAX_ABI_BYTES {
                    return Err(invalid_request("ABI exceeds 256 KiB"));
                }
                Self::guard_abi_value(&document.abi, &self.abi_redactions().await?)?;
                DebugAbi::new(&document.abi)?;
                Ok(crate::domain::abi_directory::AbiDocument {
                    abi: document.abi.clone(),
                    abi_digest: crate::domain::plan::digest_hex(&document.abi),
                    source: None,
                })
            }
        }
    }

    async fn debug_candidates(
        &self,
        input: &DebugAbiInput,
    ) -> Result<Vec<crate::domain::transaction_debug::FrozenTraceCandidateAbi>, StructuredError>
    {
        match input {
            DebugAbiInput::Directory(selection) => self.freeze_trace_candidates(selection).await,
            DebugAbiInput::Inline(_) => Ok(vec![]),
        }
    }

    pub async fn start_transaction_debug(
        &self,
        request: StartTransactionDebugRequest,
    ) -> Result<OperationRecord, StructuredError> {
        let hash = transaction_hash(&request.hash)
            .map_err(|_| invalid_request("Transaction hash must be 32 hexadecimal bytes"))?;
        let focus_address = Address::parse(&request.focus_address)?;
        let expected_network = normalize_network(&request.expected_network)?;
        if let Some(record) = self
            .inner
            .store
            .get_by_request_id(request.request_id.trim())
            .await
            .map_err(storage_error)?
        {
            let endpoint = self
                .connection_endpoint(
                    crate::domain::connection::ConnectionFamily::EvmRpc,
                    &request.endpoint,
                    request.credential_ref.as_deref(),
                )
                .await?;
            let same = serde_json::from_value::<PreparedPlan>(record.plan_snapshot.clone()).is_ok_and(|plan| {
                plan.endpoint == endpoint.canonical && plan.expected_network.as_deref() == Some(expected_network.as_str()) && matches!(plan.method,
                    InspectionMethod::TransactionDebug { hash: saved_hash, focus_address: saved_focus, abi_selection, trace, bindings, .. }
                    if saved_hash == hash && saved_focus == focus_address && abi_selection == request.abi && trace == request.trace && bindings_match(&bindings, &request.bindings))
            });
            return if same {
                Ok(record)
            } else {
                Err(StructuredError::new(
                    ErrorCode::RequestIdConflict,
                    "Request id is already claimed by a different transaction diagnosis",
                ))
            };
        }
        let abi = self.read_debug_abi(&request.abi).await?;
        DebugAbi::new(&abi.abi)?;
        let bindings = self
            .freeze_trace_bindings(&request.bindings, &focus_address)
            .await?;
        let candidates = if request.trace {
            self.debug_candidates(&request.abi).await?
        } else {
            vec![]
        };
        let method = InspectionMethod::TransactionDebug {
            hash: hash.clone(),
            focus_address,
            abi,
            abi_selection: request.abi,
            trace: request.trace,
            bindings,
            candidates,
        };
        self.start_inspection(
            StartRequest {
                request_id: request.request_id,
                adapter: RawAdapterSpec::JsonRpc {
                    endpoint: request.endpoint,
                    credential_ref: request.credential_ref,
                },
                method: RawMethod::TransactionInspection { hash },
                expected_network: Some(expected_network),
                source_operation_id: None,
            },
            method,
        )
        .await
    }
}

fn bindings_match(frozen: &[FrozenTraceAbiBinding], requests: &[TraceAbiBindingRequest]) -> bool {
    frozen.len() == requests.len()
        && frozen.iter().zip(requests).all(|(saved, request)| {
            Address::parse(&request.address).is_ok_and(|address| address == saved.address)
                && saved.selection == request.abi
        })
}
fn call_params(abi: &str, call: &ContractCallDraft) -> Result<serde_json::Value, StructuredError> {
    use crate::adapters::transaction_debug::simulation::{
        ContractSimulationRequest, prepare_contract_simulation,
    };
    let simulation = prepare_contract_simulation(ContractSimulationRequest {
        abi: abi.into(),
        function: call.function.clone(),
        args: call.args.clone(),
        address: call.address.clone(),
        from: call.from.clone(),
        block: call.block.clone(),
        value: call.value.clone(),
        state_overrides: call.state_overrides.clone(),
    })?;
    let mut config = serde_json::json!({"tracer":"callTracer","timeout":"5s","tracerConfig":{"onlyTopCall":false}});
    if let Some(overrides) = simulation.params.get(2) {
        config["stateOverrides"] = overrides.clone();
    }
    Ok(serde_json::json!([
        simulation.params[0],
        simulation.params[1],
        config
    ]))
}

impl Engine {
    async fn freeze_trace_bindings(
        &self,
        requests: &[TraceAbiBindingRequest],
        focus: &Address,
    ) -> Result<Vec<FrozenTraceAbiBinding>, StructuredError> {
        if requests.len() > 16 {
            return Err(invalid_request(
                "Call trace supports at most 16 additional ABI bindings",
            ));
        }
        let mut addresses = std::collections::BTreeSet::from([focus.as_str().to_owned()]);
        let mut frozen = Vec::with_capacity(requests.len());
        for request in requests {
            let address = Address::parse(&request.address)?;
            if !addresses.insert(address.as_str().into()) {
                return Err(invalid_request("Duplicate trace ABI binding address"));
            }
            let abi = self.read_directory_abi(request.abi.clone()).await?;
            DebugAbi::new(&abi.abi)?;
            frozen.push(FrozenTraceAbiBinding {
                address,
                abi,
                selection: request.abi.clone(),
            });
        }
        if serde_json::to_vec(&frozen).map_or(usize::MAX, |bytes| bytes.len()) > 512 * 1024 {
            return Err(invalid_request("Frozen trace ABI bindings exceed 512 KiB"));
        }
        Ok(frozen)
    }

    pub async fn start_call_debug(
        &self,
        request: StartCallDebugRequest,
    ) -> Result<OperationRecord, StructuredError> {
        let focus_address = Address::parse(&request.call.address)?;
        let expected_network = normalize_network(&request.expected_network)?;
        if let Some(record) = self
            .inner
            .store
            .get_by_request_id(request.request_id.trim())
            .await
            .map_err(storage_error)?
        {
            let endpoint = self
                .connection_endpoint(
                    crate::domain::connection::ConnectionFamily::EvmRpc,
                    &request.endpoint,
                    request.credential_ref.as_deref(),
                )
                .await?;
            let same = serde_json::from_value::<PreparedPlan>(record.plan_snapshot.clone())
                .is_ok_and(|plan| {
                    plan.endpoint == endpoint.canonical
                        && plan.expected_network.as_deref() == Some(expected_network.as_str())
                        && match plan.method {
                            InspectionMethod::CallDebug {
                                focus_address: saved_focus,
                                abi,
                                abi_selection,
                                params,
                                bindings,
                                ..
                            } => {
                                saved_focus == focus_address
                                    && abi_selection == request.abi
                                    && bindings_match(&bindings, &request.bindings)
                                    && call_params(&abi.abi, &request.call)
                                        .is_ok_and(|current| current == params)
                            }
                            _ => false,
                        }
                });
            return if same {
                Ok(record)
            } else {
                Err(StructuredError::new(
                    ErrorCode::RequestIdConflict,
                    "Request id is already claimed by a different call diagnosis",
                ))
            };
        }
        let abi = self.read_debug_abi(&request.abi).await?;
        let params = call_params(&abi.abi, &request.call)?;
        let bindings = self
            .freeze_trace_bindings(&request.bindings, &focus_address)
            .await?;
        let candidates = self.debug_candidates(&request.abi).await?;
        let method = InspectionMethod::CallDebug {
            focus_address,
            abi,
            abi_selection: request.abi,
            params,
            bindings,
            candidates,
        };
        self.start_inspection(
            StartRequest {
                request_id: request.request_id,
                adapter: RawAdapterSpec::JsonRpc {
                    endpoint: request.endpoint,
                    credential_ref: request.credential_ref,
                },
                method: RawMethod::ChainId,
                expected_network: Some(expected_network),
                source_operation_id: None,
            },
            method,
        )
        .await
    }
}
