//! Journal consumer for sanitized, operation-scoped transaction RPC evidence.
use super::{Engine, EngineEvent, Inner, now_ms, storage_error};
use crate::{
    domain::{
        error::{ErrorCode, StructuredError},
        operation::{OperationId, OperationState},
        trace::TraceKind,
    },
    ports::{
        records::NewEntry,
        transactions::{TransactionEvidence, TransactionEvidenceSink, WriteConnection},
    },
};
use async_trait::async_trait;
use serde_json::json;
use std::sync::Arc;

struct JournalEvidence {
    inner: Arc<Inner>,
    op: OperationId,
    stage: &'static str,
    artifact_threshold: u64,
}
impl Engine {
    pub(super) fn traced_connection(
        &self,
        connection: &WriteConnection,
        op: OperationId,
        stage: &'static str,
    ) -> WriteConnection {
        WriteConnection {
            endpoint: connection.endpoint.clone(),
            redactions: connection.redactions.clone(),
            evidence: Some(Arc::new(JournalEvidence {
                inner: self.inner.clone(),
                op,
                stage,
                artifact_threshold: self.config.large_result_bytes,
            })),
        }
    }
}
#[async_trait]
impl TransactionEvidenceSink for JournalEvidence {
    async fn record(&self, evidence: TransactionEvidence) -> Result<(), StructuredError> {
        let entry = match evidence {
            TransactionEvidence::Request { method, params } => {
                let record = self
                    .inner
                    .store
                    .get_record(self.op)
                    .await
                    .map_err(storage_error)?
                    .ok_or_else(|| {
                        StructuredError::new(
                            ErrorCode::UnknownOperation,
                            "RPC trace owner disappeared",
                        )
                    })?;
                if !matches!(
                    record.state,
                    OperationState::Running
                        | OperationState::Submitted
                        | OperationState::Indeterminate
                ) {
                    return Err(StructuredError::new(
                        ErrorCode::InvalidTransition,
                        "operation stopped before its next RPC checkpoint",
                    ));
                }
                let encoded = params.to_string();
                let artifact = if encoded.len() as u64 > self.artifact_threshold {
                    Some(
                        self.inner
                            .store
                            .store_artifact(
                                self.op,
                                "write_rpc_request".into(),
                                encoded.as_bytes().to_vec(),
                            )
                            .await
                            .map_err(storage_error)?,
                    )
                } else {
                    None
                };
                NewEntry::new(
                    now_ms(),
                    TraceKind::RpcRequest,
                    json!({"stage":self.stage,"method":method,"params":artifact.is_none().then_some(&params),"params_preview":artifact.as_ref().map(|_|encoded.chars().take(512).collect::<String>()),"artifact":artifact}),
                )
            }
            TransactionEvidence::Response {
                method,
                raw,
                elapsed_ms,
            } => {
                let artifact = if raw.body.len() as u64 > self.artifact_threshold {
                    Some(
                        self.inner
                            .store
                            .store_artifact(
                                self.op,
                                "write_rpc_response".into(),
                                raw.body.as_bytes().to_vec(),
                            )
                            .await
                            .map_err(storage_error)?,
                    )
                } else {
                    None
                };
                NewEntry::new(
                    now_ms(),
                    TraceKind::RpcResponse,
                    json!({"stage":self.stage,"method":method,"elapsed_ms":elapsed_ms,"size":raw.size,"decoded_form":raw.decoded_form,"body":artifact.is_none().then_some(raw.body.as_str()),"body_preview":artifact.as_ref().map(|_|raw.body.chars().take(512).collect::<String>()),"artifact":artifact}),
                )
            }
            TransactionEvidence::Failure {
                method,
                error,
                elapsed_ms,
            } => {
                let mut entry = super::executor::evidence_for_failure(
                    self.stage,
                    &error,
                    self.artifact_threshold,
                );
                entry.detail["method"] = json!(method);
                entry.detail["elapsed_ms"] = json!(elapsed_ms);
                if let Some(raw) = super::executor::failure_raw(&error)
                    && raw.len() as u64 > self.artifact_threshold
                {
                    let artifact = self
                        .inner
                        .store
                        .store_artifact(self.op, "write_rpc_error".into(), raw.as_bytes().to_vec())
                        .await
                        .map_err(storage_error)?;
                    entry.detail["artifact"] = json!(artifact);
                }
                entry
            }
            TransactionEvidence::Identity { chain_id } => NewEntry::new(
                now_ms(),
                TraceKind::IdentityProbed,
                json!({"stage":self.stage,"chain_id":chain_id}),
            ),
        };
        let receipt = self
            .inner
            .store
            .append_entries(self.op, vec![entry])
            .await
            .map_err(storage_error)?;
        let _ = self.inner.events.send(EngineEvent {
            operation: self.op,
            seq: receipt.last_seq,
            state: receipt.record.state,
        });
        Ok(())
    }
}
