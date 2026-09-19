//! Per-operation executor: applies the domain state machine, drives the
//! adapter, journals evidence, and resolves cancellation races.

use std::sync::Arc;

use alloy_dyn_abi::{FunctionExt, JsonAbiExt, Specifier};
use alloy_json_abi::JsonAbi;
use serde_json::json;

use crate::domain::error::{ErrorCode, StructuredError, error};
use crate::domain::operation::{
    ArtifactRef, OperationId, OperationState, ReadKind, Transition, advance,
};
use crate::domain::plan::InspectionMethod;
use crate::domain::trace::TraceKind;
use crate::ports::chain::{
    ChainAdapterConfig, ChainCallError, ChainPort, IdentityObservation, RawResponse, ReadCall,
    ReadEvidence,
};
use crate::ports::records::{CommitReceipt, NewEntry, RecordPatchFields};

use super::{EngineEvent, Inner, now_ms, storage_error};

/// Upper bound for inline evidence previews; the effective cap is the
/// smaller of this and the artifact threshold.
const PREVIEW_CHARS: usize = 512;

pub(super) struct ExecutorTask {
    pub(super) inner: Arc<Inner>,
    pub(super) op: OperationId,
    pub(super) adapter: ChainAdapterConfig,
    pub(super) method: InspectionMethod,
    pub(super) expected_network: Option<String>,
    pub(super) endpoint_display: String,
    pub(super) cancel: tokio::sync::watch::Receiver<bool>,
    pub(super) read_timeout: std::time::Duration,
    pub(super) cancel_grace: std::time::Duration,
    pub(super) large_result_bytes: u64,
    pub(super) max_response_bytes: u64,
    pub(super) _execution_permit: tokio::sync::OwnedSemaphorePermit,
}

struct CallFailure {
    stage: &'static str,
    error: ChainCallError,
}

enum WorkOutcome {
    Done {
        observed: IdentityObservation,
        read: Option<ReadEvidence>,
        identity_recorded: bool,
    },
    Failed {
        observed: Option<IdentityObservation>,
        failure: CallFailure,
    },
    IdentityMismatch {
        observed: IdentityObservation,
        expected: String,
    },
    EngineFailed(StructuredError),
}

impl ExecutorTask {
    pub(super) async fn run(self) {
        let op = self.op;
        let inner = self.inner.clone();
        let result = self.execute().await;
        // Registry cleanup on every path; a stale entry after a storage
        // failure is harmless (its watch sender is simply never fired).
        inner.cancels.lock().await.remove(&op);
        if let Err(failure) = result {
            // Storage failed mid-execution: leave the record non-terminal so
            // the next startup sweep marks it Interrupted. Nothing is retried
            // here; the failure surfaces through subsequent queries/open.
            let _ = failure;
        }
    }

    async fn execute(self) -> Result<(), StructuredError> {
        // Split the mutable cancel receiver from the shared context so the
        // select below can hold both without borrowing conflicts.
        let Self {
            inner,
            op,
            adapter,
            method,
            expected_network,
            endpoint_display,
            mut cancel,
            read_timeout,
            cancel_grace,
            large_result_bytes,
            max_response_bytes,
            _execution_permit,
        } = self;
        let ctx = ExecContext {
            inner,
            op,
            method,
            expected_network,
            endpoint_display,
            large_result_bytes,
        };

        // 1. Prepared -> Running, guarded: a concurrent Prepared-cancel fails
        //    the guard and owns the record.
        let receipt = ctx
            .commit(
                OperationState::Prepared,
                Transition::Start,
                RecordPatchFields::default(),
                Vec::new(),
            )
            .await?;
        if !receipt.applied {
            return Ok(());
        }

        // 2. Build the per-operation adapter instance. Any Connection
        //    Credential exists only inside this instance.
        let chain = match ctx
            .inner
            .chain_factory
            .create(adapter, read_timeout, max_response_bytes)
        {
            Ok(chain) => chain,
            Err(error) => {
                return ctx
                    .apply_failure(
                        None,
                        CallFailure {
                            stage: "adapter_construction",
                            error,
                        },
                    )
                    .await;
            }
        };

        // 3. Record the request only after construction succeeds and
        // immediately before the work future can issue it.
        let request_receipt = ctx
            .inner
            .store
            .append_entries(
                ctx.op,
                vec![NewEntry::new(
                    now_ms(),
                    TraceKind::RpcRequest,
                    json!({ "method": "eth_chainId", "params": [], "endpoint": ctx.endpoint_display, "stage": "identity" }),
                )],
            )
            .await
            .map_err(storage_error)?;
        ctx.publish(request_receipt.last_seq, request_receipt.record.state);

        // 4. Run the work under cancellation. `biased` polls the result
        //    first: when both a definite outcome and cancellation are ready,
        //    the real outcome wins (phase-01 §6).
        let mut work = std::pin::pin!(run_work(
            chain.as_ref(),
            &ctx.method,
            ctx.expected_network.as_deref(),
            read_timeout,
            &ctx,
        ));
        tokio::select! {
            biased;
            outcome = &mut work => ctx.apply_outcome(outcome).await,
            _ = cancel.changed() => {
                // Cooperative cancellation: the remote request was already
                // issued and cannot be recalled, so it gets one short
                // bounded window (cancel_grace, well below the read
                // timeout) to report a decided outcome. A decided result
                // wins and the race is journalled; only a still-undecided
                // read is abandoned as Cancelled.
                match tokio::time::timeout(cancel_grace, work).await {
                    Ok(outcome) => ctx.apply_outcome(outcome).await,
                    Err(_grace_elapsed) => {
                        ctx.commit(
                            OperationState::CancelRequested,
                            Transition::CancelConfirmed,
                            RecordPatchFields::default(),
                            Vec::new(),
                        )
                        .await
                        .map(|_| ())
                    }
                }
            }
        }
    }
}

/// Shared, immutable execution context owned by the executor task.
struct ExecContext {
    inner: Arc<Inner>,
    op: OperationId,
    method: InspectionMethod,
    expected_network: Option<String>,
    endpoint_display: String,
    large_result_bytes: u64,
}

impl ExecContext {
    /// Apply a guarded transition. The `state_changed` evidence entry is
    /// appended by this method with the actual `from` state, so callers
    /// never journal it themselves. On a cancel guard race with a decided
    /// outcome in hand, the outcome wins and the race is journalled.
    async fn commit(
        &self,
        expected_from: OperationState,
        transition: Transition,
        fields: RecordPatchFields,
        entries: Vec<NewEntry>,
    ) -> Result<CommitReceipt, StructuredError> {
        let target = advance(expected_from, transition)?;
        let mut with_state = entries.clone();
        with_state.push(self.state_entry(expected_from, target));
        let receipt = self
            .inner
            .store
            .commit_transition(self.op, expected_from, target, fields.clone(), with_state)
            .await
            .map_err(storage_error)?;
        if receipt.applied {
            self.publish(receipt.last_seq, target);
            return Ok(receipt);
        }
        // Guard failed — cancellation landed first. If we hold a definite
        // outcome, the outcome wins and the race is journalled.
        let current = self
            .inner
            .store
            .get_record(self.op)
            .await
            .map_err(storage_error)?
            .ok_or_else(|| {
                error(
                    ErrorCode::UnknownOperation,
                    "record vanished mid-execution",
                    json!({ "id": self.op.0 }),
                )
            })?;
        if current.state == OperationState::CancelRequested {
            let mut retry_entries = entries;
            retry_entries.push(NewEntry::new(
                now_ms(),
                TraceKind::CancelRace,
                json!({ "note": "definite outcome arrived while cancellation was requested; the real outcome is recorded" }),
            ));
            retry_entries.push(self.state_entry(OperationState::CancelRequested, target));
            let receipt = self
                .inner
                .store
                .commit_transition(
                    self.op,
                    OperationState::CancelRequested,
                    target,
                    fields,
                    retry_entries,
                )
                .await
                .map_err(storage_error)?;
            if receipt.applied {
                self.publish(receipt.last_seq, target);
            }
            return Ok(receipt);
        }
        // Terminal via another path (e.g. Prepared-cancel): nothing to do.
        Ok(receipt)
    }

    async fn apply_outcome(&self, outcome: WorkOutcome) -> Result<(), StructuredError> {
        match outcome {
            WorkOutcome::Done {
                observed,
                read,
                identity_recorded,
            } => self.apply_success(observed, read, identity_recorded).await,
            WorkOutcome::Failed { observed, failure } => {
                self.apply_failure(observed, failure).await
            }
            WorkOutcome::IdentityMismatch { observed, expected } => {
                self.apply_identity_mismatch(observed, expected).await
            }
            WorkOutcome::EngineFailed(error) => Err(error),
        }
    }

    async fn apply_identity_mismatch(
        &self,
        observed: IdentityObservation,
        expected: String,
    ) -> Result<(), StructuredError> {
        let mismatch = error(
            ErrorCode::IdentityMismatch,
            "observed network identity does not match the expected network",
            json!({ "observed": observed.chain_id, "expected": expected }),
        );
        let entries = vec![
            self.response_entry("eth_chainId", &observed.raw),
            NewEntry::new(
                now_ms(),
                TraceKind::IdentityProbed,
                json!({
                    "observed_chain_id": observed.chain_id,
                    "expected_network": expected,
                    "matches": false,
                }),
            ),
        ];
        let fields = RecordPatchFields {
            observed_chain_id: Some(observed.chain_id),
            result: None,
            error: Some(mismatch),
        };
        self.commit(OperationState::Running, Transition::Fail, fields, entries)
            .await?;
        Ok(())
    }

    async fn apply_success(
        &self,
        observed: IdentityObservation,
        read: Option<ReadEvidence>,
        identity_recorded: bool,
    ) -> Result<(), StructuredError> {
        let mut entries = if identity_recorded {
            Vec::new()
        } else {
            vec![self.identity_entry(&observed, true)]
        };

        let (kind, value, raw) = match (&self.method, read) {
            (InspectionMethod::ChainId, _) => (
                ReadKind::ChainId,
                observed.chain_id.clone(),
                observed.raw.clone(),
            ),
            (method, Some(evidence)) => (read_kind_of(method), evidence.value, evidence.raw),
            (method, None) => {
                // Defensive: run_work always reads for non-chain-id methods.
                let internal = error(
                    ErrorCode::Storage,
                    "executor produced no read evidence for a read method",
                    json!({ "method": method.rpc_method() }),
                );
                let fields = RecordPatchFields {
                    observed_chain_id: Some(observed.chain_id.clone()),
                    result: None,
                    error: Some(internal),
                };
                self.commit(OperationState::Running, Transition::Fail, fields, entries)
                    .await?;
                return Ok(());
            }
        };

        // Oversized evidence becomes a Managed Artifact; the trace keeps a
        // labelled preview (no silent global truncation).
        let artifact: Option<ArtifactRef> = if raw.size > self.large_result_bytes {
            let reference = self
                .inner
                .store
                .store_artifact(
                    self.op,
                    "rpc-response".to_string(),
                    raw.body.clone().into_bytes(),
                )
                .await
                .map_err(storage_error)?;
            entries.push(NewEntry::new(
                now_ms(),
                TraceKind::ArtifactStored,
                json!({ "id": reference.id, "sha256": reference.sha256, "size": reference.size, "kind": reference.kind }),
            ));
            Some(reference)
        } else {
            None
        };
        entries.push(self.response_entry(self.method.rpc_method(), &raw));

        let result = crate::domain::operation::ReadResult {
            kind,
            value,
            raw_size: raw.size,
            artifact,
        };
        let fields = RecordPatchFields {
            observed_chain_id: Some(observed.chain_id.clone()),
            result: Some(result),
            error: None,
        };
        self.commit(
            OperationState::Running,
            Transition::Succeed,
            fields,
            entries,
        )
        .await?;
        Ok(())
    }

    async fn apply_failure(
        &self,
        observed: Option<IdentityObservation>,
        failure: CallFailure,
    ) -> Result<(), StructuredError> {
        let mut entries = Vec::new();
        if let Some(raw) = failure_raw(&failure.error)
            && raw.len() as u64 > self.large_result_bytes
        {
            let reference = self
                .inner
                .store
                .store_artifact(
                    self.op,
                    "rpc-error-response".to_string(),
                    raw.as_bytes().to_vec(),
                )
                .await
                .map_err(storage_error)?;
            entries.push(NewEntry::new(
                now_ms(),
                TraceKind::ArtifactStored,
                json!({ "id": reference.id, "sha256": reference.sha256, "size": reference.size, "kind": reference.kind }),
            ));
        }
        entries.push(evidence_for_failure(
            failure.stage,
            &failure.error,
            self.large_result_bytes,
        ));
        let structured = chain_error_to_structured(&failure.error);
        let fields = RecordPatchFields {
            observed_chain_id: observed.map(|o| o.chain_id.clone()),
            result: None,
            error: Some(structured),
        };
        self.commit(OperationState::Running, Transition::Fail, fields, entries)
            .await?;
        Ok(())
    }

    fn state_entry(&self, from: OperationState, to: OperationState) -> NewEntry {
        NewEntry::new(
            now_ms(),
            TraceKind::StateChanged,
            json!({ "from": from.as_str(), "to": to.as_str() }),
        )
    }

    fn response_entry(&self, method: &str, raw: &RawResponse) -> NewEntry {
        if raw.size > self.large_result_bytes {
            // The preview is bounded by the artifact threshold itself, so it
            // is always strictly smaller than the stored evidence.
            let cap = (self.large_result_bytes as usize).min(PREVIEW_CHARS);
            NewEntry::new(
                now_ms(),
                TraceKind::RpcResponse,
                json!({
                    "method": method,
                    "size": raw.size,
                    "decoded_form": raw.decoded_form,
                    "body": preview(&raw.body, cap),
                    "truncated": true,
                }),
            )
        } else {
            NewEntry::new(
                now_ms(),
                TraceKind::RpcResponse,
                json!({ "method": method, "size": raw.size, "decoded_form": raw.decoded_form, "body": raw.body }),
            )
        }
    }

    fn identity_entry(&self, observed: &IdentityObservation, matches: bool) -> NewEntry {
        NewEntry::new(
            now_ms(),
            TraceKind::IdentityProbed,
            json!({
                "observed_chain_id": observed.chain_id,
                "expected_network": self.expected_network,
                "matches": matches,
            }),
        )
    }

    async fn record_read_start(
        &self,
        observed: &IdentityObservation,
    ) -> Result<(), StructuredError> {
        let params = match &self.method {
            InspectionMethod::ChainId => json!([]),
            InspectionMethod::Balance(address) | InspectionMethod::TransactionCount(address) => {
                json!([address.as_str(), "latest"])
            }
            InspectionMethod::ContractCall {
                to,
                abi,
                function,
                args,
            } => {
                let data = encode_contract_call(abi, function, args)?;
                json!([{ "to": to.as_str(), "data": data }, "latest"])
            }
        };
        let receipt = self
            .inner
            .store
            .append_entries(
                self.op,
                vec![
                    self.response_entry("eth_chainId", &observed.raw),
                    self.identity_entry(observed, true),
                    NewEntry::new(
                        now_ms(),
                        TraceKind::RpcRequest,
                        json!({
                            "method": self.method.rpc_method(),
                            "params": params,
                            "endpoint": self.endpoint_display,
                            "stage": "read",
                        }),
                    ),
                ],
            )
            .await
            .map_err(storage_error)?;
        self.publish(receipt.last_seq, receipt.record.state);
        Ok(())
    }

    fn publish(&self, seq: i64, state: OperationState) {
        let _ = self.inner.events.send(EngineEvent {
            operation: self.op,
            seq,
            state,
        });
    }
}

async fn run_work(
    chain: &dyn ChainPort,
    method: &InspectionMethod,
    expected_network: Option<&str>,
    timeout: std::time::Duration,
    ctx: &ExecContext,
) -> WorkOutcome {
    let observed = match tokio::time::timeout(timeout, chain.probe_identity()).await {
        Err(_elapsed) => {
            return WorkOutcome::Failed {
                observed: None,
                failure: CallFailure {
                    stage: "identity",
                    error: ChainCallError::Timeout {
                        after_ms: timeout.as_millis() as u64,
                    },
                },
            };
        }
        Ok(Ok(observed)) => observed,
        Ok(Err(call_error)) => {
            return WorkOutcome::Failed {
                observed: None,
                failure: CallFailure {
                    stage: "identity",
                    error: call_error,
                },
            };
        }
    };
    if let Some(expected) = expected_network.filter(|expected| *expected != observed.chain_id) {
        return WorkOutcome::IdentityMismatch {
            observed,
            expected: expected.to_string(),
        };
    }
    let read_call = match method {
        InspectionMethod::ChainId => {
            return WorkOutcome::Done {
                observed,
                read: None,
                identity_recorded: false,
            };
        }
        InspectionMethod::Balance(address) => ReadCall::Balance(address.clone()),
        InspectionMethod::TransactionCount(address) => ReadCall::TransactionCount(address.clone()),
        InspectionMethod::ContractCall {
            to,
            abi,
            function,
            args,
        } => {
            let data = match encode_contract_call(abi, function, args) {
                Ok(data) => data,
                Err(error) => return WorkOutcome::EngineFailed(error),
            };
            ReadCall::ContractCall {
                to: to.clone(),
                data,
            }
        }
    };
    if let Err(error) = ctx.record_read_start(&observed).await {
        return WorkOutcome::EngineFailed(error);
    }
    match tokio::time::timeout(timeout, chain.read(read_call)).await {
        Ok(Ok(mut evidence)) => {
            if let InspectionMethod::ContractCall { abi, function, .. } = method {
                match decode_contract_result(abi, function, &evidence.value) {
                    Ok(value) => evidence.value = value,
                    Err(error) => return WorkOutcome::EngineFailed(error),
                }
            }
            WorkOutcome::Done {
                observed,
                read: Some(evidence),
                identity_recorded: true,
            }
        }
        Ok(Err(call_error)) => WorkOutcome::Failed {
            observed: Some(observed),
            failure: CallFailure {
                stage: "read",
                error: call_error,
            },
        },
        Err(_elapsed) => WorkOutcome::Failed {
            observed: Some(observed),
            failure: CallFailure {
                stage: "read",
                error: ChainCallError::Timeout {
                    after_ms: timeout.as_millis() as u64,
                },
            },
        },
    }
}

fn read_kind_of(method: &InspectionMethod) -> ReadKind {
    match method {
        InspectionMethod::ChainId => ReadKind::ChainId,
        InspectionMethod::Balance(_) => ReadKind::Balance,
        InspectionMethod::TransactionCount(_) => ReadKind::TransactionCount,
        InspectionMethod::ContractCall { .. } => ReadKind::ContractCall,
    }
}

fn encode_contract_call(
    abi_json: &str,
    function_name: &str,
    args: &[String],
) -> Result<String, StructuredError> {
    let abi = JsonAbi::from_json_str(abi_json).map_err(|reason| {
        error(
            ErrorCode::InvalidRequest,
            "contract ABI is not valid JSON ABI",
            json!({ "reason": reason.to_string() }),
        )
    })?;
    let function = abi
        .functions
        .get(function_name)
        .and_then(|functions| functions.first())
        .ok_or_else(|| {
            error(
                ErrorCode::InvalidRequest,
                "contract function was not found in ABI",
                json!({ "function": function_name }),
            )
        })?;
    if function.inputs.len() != args.len() {
        return Err(error(
            ErrorCode::InvalidRequest,
            "contract argument count does not match ABI",
            json!({ "expected": function.inputs.len(), "actual": args.len() }),
        ));
    }
    let values = function
        .inputs
        .iter()
        .zip(args)
        .map(|(param, value)| {
            let ty = param.resolve().map_err(|reason| {
                error(
                    ErrorCode::InvalidRequest,
                    "contract ABI type is invalid",
                    json!({ "reason": reason.to_string() }),
                )
            })?;
            ty.coerce_str(value).map_err(|reason| {
                error(
                    ErrorCode::InvalidRequest,
                    "contract argument is invalid",
                    json!({ "reason": reason.to_string() }),
                )
            })
        })
        .collect::<Result<Vec<_>, StructuredError>>()?;
    let encoded = function.abi_encode_input(&values).map_err(|reason| {
        error(
            ErrorCode::InvalidRequest,
            "contract arguments could not be ABI encoded",
            json!({ "reason": reason.to_string() }),
        )
    })?;
    Ok(format!("0x{}", hex::encode(encoded)))
}

fn decode_contract_result(
    abi_json: &str,
    function_name: &str,
    encoded: &str,
) -> Result<String, StructuredError> {
    let abi = JsonAbi::from_json_str(abi_json).map_err(|reason| {
        error(
            ErrorCode::InvalidRequest,
            "contract ABI is not valid JSON ABI",
            json!({ "reason": reason.to_string() }),
        )
    })?;
    let function = abi
        .functions
        .get(function_name)
        .and_then(|items| items.first())
        .ok_or_else(|| {
            error(
                ErrorCode::InvalidRequest,
                "contract function was not found in ABI",
                json!({ "function": function_name }),
            )
        })?;
    let bytes = hex::decode(encoded.strip_prefix("0x").unwrap_or(encoded)).map_err(|reason| {
        error(
            ErrorCode::InvalidRequest,
            "contract response is not valid hex",
            json!({ "reason": reason.to_string() }),
        )
    })?;
    let values = function.abi_decode_output(&bytes).map_err(|reason| {
        error(
            ErrorCode::InvalidRequest,
            "contract response could not be ABI decoded",
            json!({ "reason": reason.to_string() }),
        )
    })?;
    let Some(value) = values.first() else {
        return Ok(format!("0x{}", hex::encode(bytes)));
    };
    Ok(match value {
        alloy_dyn_abi::DynSolValue::Uint(value, _) => value.to_string(),
        alloy_dyn_abi::DynSolValue::Int(value, _) => value.to_string(),
        alloy_dyn_abi::DynSolValue::Bool(value) => value.to_string(),
        alloy_dyn_abi::DynSolValue::Address(value) => {
            format!("0x{}", hex::encode(value.as_slice()))
        }
        alloy_dyn_abi::DynSolValue::String(value) => value.clone(),
        alloy_dyn_abi::DynSolValue::Bytes(value) => format!("0x{}", hex::encode(value)),
        other => format!("{other:?}"),
    })
}

/// Inline preview for oversized evidence, explicitly labelled and capped.
fn preview(body: &str, cap: usize) -> String {
    let mut taken: String = body.chars().take(cap).collect();
    if taken.chars().count() < body.chars().count() {
        taken.push_str(&format!("…[preview of first {cap} characters]"));
    }
    taken
}

fn bounded_detail_value(value: &serde_json::Value) -> serde_json::Value {
    let serialized = value.to_string();
    if serialized.len() > PREVIEW_CHARS {
        json!({
            "preview": preview(&serialized, PREVIEW_CHARS),
            "truncated": true,
            "size": serialized.len(),
        })
    } else {
        value.clone()
    }
}

#[cfg(test)]
mod contract_call_tests {
    use super::{decode_contract_result, encode_contract_call};

    const BALANCE_OF_ABI: &str = r#"[
        {"inputs":[{"internalType":"address","name":"owner","type":"address"}],
         "name":"balanceOf","outputs":[{"internalType":"uint256","name":"","type":"uint256"}],
         "stateMutability":"view","type":"function"}
    ]"#;

    #[test]
    fn encodes_contract_arguments_using_json_abi() {
        let encoded = encode_contract_call(
            BALANCE_OF_ABI,
            "balanceOf",
            &["0x000000000000000000000000000000000000dEaD".to_string()],
        )
        .expect("valid ABI call");
        assert_eq!(
            encoded,
            "0x70a08231000000000000000000000000000000000000000000000000000000000000dead"
        );
    }

    #[test]
    fn decodes_uint256_contract_result_to_decimal() {
        let encoded = format!("0x{:064x}", 42u64);
        let decoded = decode_contract_result(BALANCE_OF_ABI, "balanceOf", &encoded)
            .expect("valid ABI result");
        assert_eq!(decoded, "42");
    }
}

fn evidence_for_failure(
    stage: &str,
    call_error: &ChainCallError,
    artifact_threshold: u64,
) -> NewEntry {
    let safe_raw = |raw: &str| {
        if raw.len() as u64 > artifact_threshold {
            json!({
                "body": preview(raw, (artifact_threshold as usize).min(PREVIEW_CHARS)),
                "truncated": true,
                "size": raw.len(),
            })
        } else {
            json!({ "body": raw, "truncated": false, "size": raw.len() })
        }
    };
    let detail = match call_error {
        ChainCallError::Timeout { after_ms } => {
            json!({ "stage": stage, "classification": "timeout", "after_ms": after_ms })
        }
        ChainCallError::Rpc {
            code,
            message,
            data,
            raw,
        } => {
            json!({
                "stage": stage,
                "classification": "rpc_error",
                "code": code,
                "message": preview(message, PREVIEW_CHARS),
                "data": data.as_ref().map(bounded_detail_value),
                "raw": raw.as_deref().map(safe_raw),
            })
        }
        ChainCallError::Malformed { reason, raw } => {
            json!({
                "stage": stage,
                "classification": "malformed",
                "reason": reason,
                "raw": safe_raw(raw),
            })
        }
        ChainCallError::TooLarge { size, limit } => {
            json!({ "stage": stage, "classification": "too_large", "size": size, "limit": limit })
        }
        ChainCallError::Transport { kind, status, note } => {
            json!({
                "stage": stage,
                "classification": "transport",
                "transport_kind": kind,
                "status": status,
                "note": safe_raw(note),
            })
        }
        ChainCallError::Internal { reason } => {
            json!({ "stage": stage, "classification": "internal", "reason": reason })
        }
    };
    let kind = if matches!(call_error, ChainCallError::Timeout { .. }) {
        TraceKind::Timeout
    } else {
        TraceKind::RpcError
    };
    NewEntry::new(now_ms(), kind, detail)
}

fn failure_raw(call_error: &ChainCallError) -> Option<&str> {
    match call_error {
        ChainCallError::Rpc { raw, .. } => raw.as_deref(),
        ChainCallError::Malformed { raw, .. } => Some(raw),
        ChainCallError::Transport { note, .. } => Some(note),
        ChainCallError::Timeout { .. }
        | ChainCallError::TooLarge { .. }
        | ChainCallError::Internal { .. } => None,
    }
}

fn chain_error_to_structured(call_error: &ChainCallError) -> StructuredError {
    let structured = match call_error {
        ChainCallError::Timeout { after_ms } => error(
            ErrorCode::RequestTimeout,
            "the remote call exceeded its explicit timeout",
            json!({ "after_ms": after_ms }),
        ),
        ChainCallError::Rpc {
            code,
            message,
            data,
            ..
        } => error(
            ErrorCode::RpcRejected,
            "the node rejected the call",
            json!({
                "code": code,
                "message": preview(message, PREVIEW_CHARS),
                "data": data.as_ref().map(bounded_detail_value),
            }),
        ),
        ChainCallError::Malformed { reason, .. } => error(
            ErrorCode::MalformedResponse,
            "the node response could not be decoded",
            json!({ "reason": reason }),
        ),
        ChainCallError::TooLarge { size, limit } => error(
            ErrorCode::ResponseTooLarge,
            "the node response exceeded the size limit",
            json!({ "size": size, "limit": limit }),
        ),
        ChainCallError::Transport { kind, status, .. } => error(
            ErrorCode::Transport,
            "the http transport failed",
            json!({ "transport_kind": kind, "status": status }),
        ),
        ChainCallError::Internal { reason } => error(
            ErrorCode::Unsupported,
            "adapter internal failure",
            json!({ "reason": reason }),
        ),
    };
    let source = match call_error {
        ChainCallError::Timeout { after_ms } => format!("timeout after {after_ms}ms"),
        ChainCallError::Rpc { code, .. } => format!("json-rpc error code {code}"),
        ChainCallError::Malformed { .. } => "response decoding rejected".into(),
        ChainCallError::TooLarge { size, limit } => {
            format!("response size {size} exceeded limit {limit}")
        }
        ChainCallError::Transport { kind, status, .. } => {
            format!("transport kind={kind} status={status:?}")
        }
        ChainCallError::Internal { .. } => "adapter construction or invariant failure".into(),
    };
    structured.with_source("chain_adapter", source)
}
