//! Write authorization, atomic broadcast intent, and explicit receipt reconciliation.
use std::sync::Arc;

use serde_json::{Value, json};

use crate::domain::error::{ErrorCode, StructuredError, invalid_request};
use crate::domain::operation::{
    EffectClass, OperationId, OperationRecord, OperationState, ReadKind, ReadResult, Transition,
    advance_write,
};
use crate::domain::plan::digest_hex;
use crate::domain::trace::TraceKind;
use crate::domain::write::{
    ExecuteWriteRequest, PrepareWriteRequest, RevocationOutcome, SessionIdentity,
    TransactionReceipt, WritePlan,
};
use crate::ports::records::{CommitReceipt, NewEntry, NonceClaim, RecordPatchFields};
use crate::ports::transactions::{TransactionPort, WriteConnection};

use super::{Engine, now_ms, storage_error};
mod observed_replacements;
mod replacements;

#[derive(Clone)]
pub(super) struct WriteRuntime {
    pub(super) connection: WriteConnection,
    pub(super) identity_ref: String,
    pub(super) valid_until_ms: i64,
    pub(super) _preparation_slot: Arc<tokio::sync::OwnedSemaphorePermit>,
}

// Reconciliation is explicit and bounded. A second caller for the same record
// must wait for a new user request, rather than racing an older block snapshot.
struct ReconciliationGuard {
    inner: Arc<super::Inner>,
    operation: OperationId,
}

impl Drop for ReconciliationGuard {
    fn drop(&mut self) {
        if let Ok(mut active) = self.inner.reconciliations.lock() {
            active.remove(&self.operation);
        }
    }
}

impl Engine {
    pub(super) fn transactions(&self) -> Result<Arc<dyn TransactionPort>, StructuredError> {
        self.inner.transactions.clone().ok_or_else(|| {
            StructuredError::new(ErrorCode::Unsupported, "EVM write services are unavailable")
        })
    }

    pub async fn import_session_identity(
        &self,
        secret: String,
    ) -> Result<SessionIdentity, StructuredError> {
        self.transactions()?.import_identity(secret).await
    }

    pub async fn revoke_session_identity(&self, reference: &str) -> Result<(), StructuredError> {
        self.transactions()?.revoke_identity(reference).await
    }

    pub(super) async fn write_connection(
        &self,
        endpoint: &str,
        credential_ref: Option<&str>,
    ) -> Result<(String, WriteConnection), StructuredError> {
        let prepared = self
            .connection_endpoint(
                crate::domain::connection::ConnectionFamily::EvmRpc,
                endpoint,
                credential_ref,
            )
            .await?;
        Ok((
            prepared.canonical,
            WriteConnection {
                endpoint: prepared.raw,
                redactions: prepared.redactions,
                evidence: None,
            },
        ))
    }

    pub async fn prepare_write(
        &self,
        request: PrepareWriteRequest,
    ) -> Result<OperationRecord, StructuredError> {
        let preparation = Arc::new(self.clone())
            .start_write_preparation(request)
            .await?;
        self.await_prepared_write(preparation).await
    }

    pub async fn execute_write(
        self: &Arc<Self>,
        request: ExecuteWriteRequest,
    ) -> Result<OperationRecord, StructuredError> {
        let _authorization = self.inner.write_authorization_gate.lock().await;
        let op = OperationId(request.operation_id);
        if self
            .inner
            .store
            .batch_parent(op)
            .await
            .map_err(storage_error)?
            .is_some()
        {
            return Err(invalid_request(
                "batch children require authorization of their immutable parent plan",
            ));
        }
        let record = self.write_record(op).await?;
        if crate::domain::batch::is_write_batch(&record) {
            return Err(invalid_request(
                "authorize a batch through its batch lifecycle",
            ));
        }
        if record.plan_digest != request.plan_digest {
            return Err(StructuredError::new(
                ErrorCode::RequestIdConflict,
                "write authorization does not match the immutable plan",
            ));
        }
        if !request.confirmed {
            return Err(invalid_request(
                "the frozen write plan requires explicit authorization",
            ));
        }
        if record.state != OperationState::Prepared {
            return Ok(record);
        }
        let plan = decode_write_plan(&record)?;
        let runtime = self
            .inner
            .write_runtime
            .lock()
            .await
            .get(&op)
            .cloned()
            .ok_or_else(|| {
                invalid_request("write session context is unavailable; prepare a new operation")
            })?;
        if runtime.valid_until_ms <= now_ms() {
            return Err(invalid_request(
                "write quote expired; prepare and review a new operation",
            ));
        }
        let permit = self
            .inner
            .execution_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| {
                StructuredError::new(
                    ErrorCode::Unsupported,
                    "operation capacity has been reached",
                )
            })?;
        let started = self
            .write_transition(
                op,
                OperationState::Prepared,
                Transition::Start,
                RecordPatchFields {
                    observed_chain_id: Some(format!("0x{:x}", plan.transaction.chain_id)),
                    ..RecordPatchFields::default()
                },
                TraceKind::StateChanged,
                json!({ "authorization_digest": request.plan_digest }),
            )
            .await?;
        if !started.applied {
            return Ok(started.record);
        }
        self.inner.write_runtime.lock().await.remove(&op);
        let engine = self.clone();
        let job = tokio::spawn(async move {
            let _permit = permit;
            if let Err(error) = engine.run_write(op, runtime).await {
                // Storage failure leaves the last durable state intact. Never submit again.
                eprintln!(
                    "event=write_executor_stopped operation={} code={:?}",
                    op.0, error.code
                );
            }
        });
        self.register_job(job).await;
        Ok(started.record)
    }

    async fn run_write(
        &self,
        op: OperationId,
        runtime: WriteRuntime,
    ) -> Result<(), StructuredError> {
        // One bounded submission lane preserves nonce ordering inside this core.
        let _lane = self.inner.write_gate.lock().await;
        self.run_write_in_lane(op, runtime).await
    }

    pub(super) async fn run_write_in_lane(
        &self,
        op: OperationId,
        runtime: WriteRuntime,
    ) -> Result<(), StructuredError> {
        let record = self.write_record(op).await?;
        if record.state != OperationState::Running {
            self.finish_write_cancel(op, &record).await?;
            return Ok(());
        }
        let plan = match decode_write_plan(&record) {
            Ok(plan) => plan,
            Err(error) => {
                self.fail_before_broadcast(op, error).await?;
                return Ok(());
            }
        };
        let port = self.transactions()?;
        let work = async {
            if plan.valid_until_ms <= now_ms() {
                return Err(invalid_request("write quote expired before execution"));
            }
            self.validate_replacement_source(&plan).await?;
            port.validate(
                &self.traced_connection(&runtime.connection, op, "validation"),
                &plan.transaction,
            )
            .await?;
            port.sign(&runtime.identity_ref, &plan.transaction).await
        };
        let signed = match tokio::time::timeout(self.config.read_timeout * 8, work).await {
            Ok(Ok(signed)) => signed,
            result => {
                let error = match result {
                    Ok(Err(error)) => error,
                    _ => StructuredError::new(
                        ErrorCode::RequestTimeout,
                        "write validation exceeded its time limit",
                    ),
                };
                self.fail_before_broadcast(op, error).await?;
                return Ok(());
            }
        };
        if plan.valid_until_ms <= now_ms() {
            self.fail_before_broadcast(
                op,
                invalid_request("write quote expired before broadcast intent"),
            )
            .await?;
            return Ok(());
        }
        let intent = self
            .write_transition(
                op,
                OperationState::Running,
                Transition::BeginBroadcast,
                RecordPatchFields {
                    nonce_claim: Some(NonceClaim {
                        chain_id: plan.transaction.chain_id,
                        address: plan.transaction.from.clone(),
                        nonce: plan.transaction.nonce,
                        count: if plan.transaction.revocation.is_some() { 2 } else { 1 },
                        replaces: plan.transaction.replacement.as_ref().map(|replacement| crate::ports::records::ReplacementClaim {
                            operation_id: OperationId(replacement.source_operation_id),
                            plan_digest: replacement.source_plan_digest.clone(),
                            transaction_hash: replacement.transaction_hash.clone(),
                        }),
                    }),
                    result: Some(ReadResult {
                        kind: ReadKind::Transaction,
                        value: signed.hash.clone(),
                        raw_size: signed.raw.len() as u64,
                        artifact: None,
                    }),
                    ..RecordPatchFields::default()
                },
                TraceKind::BroadcastIntent,
                json!({ "hash": signed.hash, "nonce": plan.transaction.nonce,
                    "authorization_nonce": plan.transaction.revocation.as_ref().map(|revocation| revocation.authorization_nonce.to_string()),
                    "replacement": plan.transaction.replacement }),
            )
            .await;
        let intent = match intent {
            Ok(receipt) => receipt,
            Err(error) => {
                self.fail_before_broadcast(op, error).await?;
                return Ok(());
            }
        };
        if !intent.applied {
            self.finish_write_cancel(op, &intent.record).await?;
            return Ok(());
        }
        // This is the only broadcast call. Intent/hash/nonce ownership were committed atomically above.
        let result = tokio::time::timeout(
            self.config.read_timeout,
            port.broadcast(&runtime.connection, &signed),
        )
        .await;
        match result {
            Ok(Ok(())) => {
                self.write_transition(
                    op,
                    OperationState::Broadcasting,
                    Transition::Submit,
                    RecordPatchFields::default(),
                    TraceKind::BroadcastResponse,
                    json!({ "hash": signed.hash, "accepted": true }),
                )
                .await?;
            }
            other => {
                let code = match other {
                    Ok(Err(error)) => error.code,
                    _ => ErrorCode::RequestTimeout,
                };
                self.write_transition(
                    op,
                    OperationState::Broadcasting,
                    Transition::Unknown,
                    RecordPatchFields::default(),
                    TraceKind::BroadcastResponse,
                    json!({ "hash": signed.hash, "outcome": "indeterminate", "code": code }),
                )
                .await?;
            }
        }
        Ok(())
    }

    async fn fail_before_broadcast(
        &self,
        op: OperationId,
        error: StructuredError,
    ) -> Result<(), StructuredError> {
        let receipt = self
            .write_transition(
                op,
                OperationState::Running,
                Transition::Fail,
                RecordPatchFields {
                    error: Some(error),
                    ..RecordPatchFields::default()
                },
                TraceKind::StateChanged,
                json!({ "stage": "before_broadcast" }),
            )
            .await?;
        if !receipt.applied {
            self.finish_write_cancel(op, &receipt.record).await?;
        }
        Ok(())
    }

    async fn finish_write_cancel(
        &self,
        op: OperationId,
        record: &OperationRecord,
    ) -> Result<(), StructuredError> {
        if record.state == OperationState::CancelRequested {
            self.write_transition(
                op,
                record.state,
                Transition::CancelConfirmed,
                RecordPatchFields::default(),
                TraceKind::StateChanged,
                json!({ "cancelled_before_broadcast": true }),
            )
            .await?;
        }
        Ok(())
    }

    pub async fn reconcile_write(
        &self,
        op: OperationId,
        credential_ref: Option<&str>,
    ) -> Result<OperationRecord, StructuredError> {
        let _reconciliation = {
            let mut active = self.inner.reconciliations.lock().map_err(|_| {
                StructuredError::new(
                    ErrorCode::Unsupported,
                    "reconciliation registry is unavailable",
                )
            })?;
            if active.contains(&op) {
                return Err(invalid_request(
                    "this operation is already being reconciled",
                ));
            }
            if active.len() >= self.config.max_concurrent_operations {
                return Err(invalid_request("reconciliation capacity has been reached"));
            }
            active.insert(op);
            ReconciliationGuard {
                inner: self.inner.clone(),
                operation: op,
            }
        };
        let record = self.write_record(op).await?;
        if !matches!(
            record.state,
            OperationState::Submitted | OperationState::Indeterminate
        ) {
            return Ok(record);
        }
        let plan = decode_write_plan(&record)?;
        let result = record
            .result
            .as_ref()
            .ok_or_else(|| invalid_request("write record has no known transaction hash"))?;
        let hash = if result.kind == ReadKind::DelegationRevocation {
            serde_json::from_str::<RevocationOutcome>(&result.value)
                .map_err(|_| invalid_request("stored revocation outcome is invalid"))?
                .transaction_hash
        } else {
            result.value.clone()
        };
        let template = plan
            .endpoint
            .replace("__bk_session_credential__", "{credential}");
        let (_, connection) = self.write_connection(&template, credential_ref).await?;
        let _permit = self
            .inner
            .execution_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| invalid_request("operation capacity has been reached"))?;
        let outcome = tokio::time::timeout(
            self.config.read_timeout
                * if plan.transaction.revocation.is_some() {
                    6
                } else {
                    2
                },
            self.transactions()?.receipt_details(
                &self.traced_connection(&connection, op, "reconciliation"),
                &plan.transaction,
                &hash,
            ),
        )
        .await;
        match outcome {
            Ok(Ok(Some(receipt))) if plan.transaction.revocation.is_some() => {
                self.reconcile_revocation(&record, &plan, &hash, receipt)
                    .await
            }
            Ok(Ok(Some(receipt))) => {
                let success = receipt.execution_success;
                let transition = if success {
                    Transition::Succeed
                } else {
                    Transition::Fail
                };
                let error = if success {
                    None
                } else {
                    Some(StructuredError::new(
                        ErrorCode::RpcRejected,
                        "transaction receipt reports a reverted execution",
                    ))
                };
                let receipt = self
                    .write_transition(
                        op,
                        record.state,
                        transition,
                        RecordPatchFields {
                            error,
                            ..RecordPatchFields::default()
                        },
                        TraceKind::Reconciliation,
                        json!({ "hash": hash, "receipt_success": success }),
                    )
                    .await?;
                Ok(receipt.record)
            }
            other => {
                // TransactionPort errors already passed the adapter's credential
                // scrubber; preserve their structured cause beside the RPC trace.
                let error = match other {
                    Ok(Err(error)) => Some(error),
                    Err(_) => Some(StructuredError::new(
                        ErrorCode::RequestTimeout,
                        "receipt reconciliation exceeded its time limit",
                    )),
                    _ => None,
                };
                let receipt = self
                    .inner
                    .store
                    .append_entries(
                        op,
                        vec![NewEntry::new(
                            now_ms(),
                            TraceKind::Reconciliation,
                            json!({ "hash": hash, "outcome": "not_established", "error": error }),
                        )],
                    )
                    .await
                    .map_err(storage_error)?;
                self.publish(op, receipt.last_seq, receipt.record.state);
                Ok(receipt.record)
            }
        }
    }

    async fn reconcile_revocation(
        &self,
        record: &OperationRecord,
        plan: &WritePlan,
        hash: &str,
        receipt: TransactionReceipt,
    ) -> Result<OperationRecord, StructuredError> {
        let Some(check) = receipt.revocation else {
            let appended = self.inner.store.append_entries(record.id, vec![NewEntry::new(
                now_ms(), TraceKind::Reconciliation,
                json!({"hash": hash, "receipt_success": receipt.execution_success, "outcome": "delegation_not_established"}),
            )]).await.map_err(storage_error)?;
            self.publish(record.id, appended.last_seq, appended.record.state);
            return Ok(appended.record);
        };
        if !check.transaction_hash.eq_ignore_ascii_case(hash) {
            return Err(invalid_request(
                "revocation receipt has a different transaction hash",
            ));
        }
        let mut outcome = RevocationOutcome {
            transaction_hash: hash.to_string(),
            execution_success: receipt.execution_success,
            receipt_block_number: check.receipt_block_number,
            receipt_block_hash: check.receipt_block_hash,
            delegation: check.delegation,
            verification_error: check.verification_error,
        };
        if let Some(observation) = &outcome.delegation
            && (observation.account.as_str() != plan.transaction.from
                || observation.block.number != outcome.receipt_block_number
                || observation.block.hash != outcome.receipt_block_hash)
        {
            outcome.verification_error = Some(invalid_request(
                "revocation observation does not match the account and receipt block",
            ));
        }
        let established = outcome.verification_error.is_none() && outcome.delegation.is_some();
        let cleared = established
            && matches!(
                outcome.delegation.as_ref().map(|value| &value.state),
                Some(crate::domain::delegation::DelegationState::Empty)
            );
        let transition = if !established {
            Transition::Checkpoint
        } else if cleared {
            Transition::Succeed
        } else {
            Transition::Fail
        };
        let error = if established && !cleared {
            Some(StructuredError::new(
                ErrorCode::RpcRejected,
                "account code is nonempty at the receipt block; delegation clearance was not established",
            ))
        } else {
            None
        };
        let value = serde_json::to_string(&outcome)
            .map_err(|_| invalid_request("revocation outcome cannot be encoded"))?;
        let result = ReadResult {
            kind: ReadKind::DelegationRevocation,
            raw_size: value.len() as u64,
            value,
            artifact: None,
        };
        let committed = self.write_transition(
            record.id, record.state, transition,
            RecordPatchFields { result: Some(result), error, ..RecordPatchFields::default() },
            TraceKind::Reconciliation,
            json!({"hash":hash,"receipt_success":outcome.execution_success,"revocation":outcome,
                "outcome":if !established {"not_established"} else if cleared {"code_empty_at_receipt_block"} else {"code_nonempty_at_receipt_block"}}),
        ).await?;
        Ok(committed.record)
    }

    pub(super) async fn write_record(
        &self,
        op: OperationId,
    ) -> Result<OperationRecord, StructuredError> {
        let record = self
            .inner
            .store
            .get_record(op)
            .await
            .map_err(storage_error)?
            .ok_or_else(|| {
                StructuredError::new(ErrorCode::UnknownOperation, "no such write operation")
            })?;
        if record.effect_class != EffectClass::Broadcast {
            return Err(invalid_request("operation is not an EVM write"));
        }
        Ok(record)
    }

    pub(super) async fn write_transition(
        &self,
        op: OperationId,
        from: OperationState,
        transition: Transition,
        fields: RecordPatchFields,
        kind: TraceKind,
        detail: Value,
    ) -> Result<CommitReceipt, StructuredError> {
        let target = advance_write(from, transition)?;
        let receipt = self
            .inner
            .store
            .commit_transition(
                op,
                from,
                target,
                fields,
                vec![NewEntry::new(now_ms(), kind, detail)],
            )
            .await
            .map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        Ok(receipt)
    }
}

fn decode_write_plan(record: &OperationRecord) -> Result<WritePlan, StructuredError> {
    let plan: WritePlan = serde_json::from_value(record.plan_snapshot.clone())
        .map_err(|_| invalid_request("stored write plan is invalid"))?;
    let canonical = serde_json::to_string(&plan)
        .map_err(|_| invalid_request("stored write plan cannot be encoded"))?;
    if digest_hex(&canonical) != record.plan_digest {
        return Err(StructuredError::new(
            ErrorCode::Storage,
            "stored write plan failed digest integrity verification",
        ));
    }
    Ok(plan)
}
