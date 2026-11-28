use super::{Engine, StartRequest, storage_error};
use crate::{
    adapters::transaction_debug::DebugAbi,
    domain::{
        error::{ErrorCode, StructuredError, invalid_request},
        operation::OperationRecord,
        plan::{
            Address, InspectionMethod, PreparedPlan, RawAdapterSpec, RawMethod, normalize_network,
        },
        transaction_debug::StartTransactionDebugRequest,
        transaction_inspection::transaction_hash,
    },
};

impl Engine {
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
                    InspectionMethod::TransactionDebug { hash: saved_hash, focus_address: saved_focus, abi_selection, trace, .. }
                    if saved_hash == hash && saved_focus == focus_address && abi_selection == request.abi && trace == request.trace)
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
        let abi = self.read_directory_abi(request.abi.clone()).await?;
        DebugAbi::new(&abi.abi)?;
        let method = InspectionMethod::TransactionDebug {
            hash: hash.clone(),
            focus_address,
            abi,
            abi_selection: request.abi,
            trace: request.trace,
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
