//! Write authorization, atomic broadcast intent, and explicit receipt reconciliation.
use std::sync::Arc;

use serde_json::{Value, json};

use crate::domain::error::{ErrorCode, StructuredError, invalid_request};
use crate::domain::operation::{
    AdapterKind, EffectClass, OperationId, OperationRecord, OperationState, ReadKind, ReadResult,
    Transition, advance_write,
};
use crate::domain::plan::{digest_hex, prepare_endpoint};
use crate::domain::trace::TraceKind;
use crate::domain::write::{ExecuteWriteRequest, PrepareWriteRequest, SessionIdentity, WritePlan};
use crate::ports::records::{ClaimRequest, CommitReceipt, NewEntry, NonceClaim, RecordPatchFields};
use crate::ports::transactions::{TransactionPort, WriteConnection};

use super::{Engine, credential_error, now_ms, storage_error};

#[derive(Clone)]
pub(super) struct WriteRuntime {
    pub(super) connection: WriteConnection,
    pub(super) identity_ref: String,
    pub(super) valid_until_ms: i64,
    pub(super) _preparation_slot: Arc<tokio::sync::OwnedSemaphorePermit>,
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
        let credential = match credential_ref {
            Some(reference) => Some(
                self.inner
                    .credentials
                    .resolve(reference)
                    .await
                    .map_err(credential_error)?,
            ),
            None => None,
        };
        let prepared = prepare_endpoint(endpoint, credential.as_ref().map(|value| value.expose()))?;
        Ok((
            prepared.canonical,
            WriteConnection {
                endpoint: prepared.raw,
                redactions: prepared.redactions,
            },
        ))
    }

    pub async fn prepare_write(
        &self,
        request: PrepareWriteRequest,
    ) -> Result<OperationRecord, StructuredError> {
        if request.request_id.is_empty()
            || request.request_id.len() > 128
            || request.identity_ref.len() > 128
        {
            return Err(invalid_request(
                "write request id or identity reference is invalid",
            ));
        }
        let expected = request
            .expected_network
            .strip_prefix("0x")
            .and_then(|value| u64::from_str_radix(value, 16).ok())
            .map(|value| format!("0x{value:x}"))
            .ok_or_else(|| {
                invalid_request("write expected network must be a hexadecimal uint64")
            })?;
        let port = self.transactions()?;
        let identity = port.identity(&request.identity_ref).await?;
        let (canonical_endpoint, connection) = self
            .write_connection(&request.endpoint, request.credential_ref.as_deref())
            .await?;
        let intent_json = serde_json::to_string(&json!([
            canonical_endpoint,
            identity.address,
            expected,
            request.intent
        ]))
        .map_err(|_| invalid_request("write intent could not be serialized"))?;
        if intent_json.len() > 1024 * 1024 {
            return Err(invalid_request("write intent exceeds the payload limit"));
        }
        let intent_digest = digest_hex(&intent_json);
        let handoff = self.inner.write_preparation_gate.lock().await;
        if let Some(record) = self
            .inner
            .store
            .get_by_request_id(&request.request_id)
            .await
            .map_err(storage_error)?
        {
            return check_intent(record, &intent_digest);
        }
        drop(handoff);
        let _permit = self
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
        let mut runtimes = self.inner.write_runtime.lock().await;
        runtimes.retain(|_, runtime| runtime.valid_until_ms > now_ms());
        if runtimes.len() >= 128 {
            return Err(invalid_request("prepared write capacity has been reached"));
        }
        drop(runtimes);
        let preparation_slot = self
            .inner
            .prepared_write_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| invalid_request("prepared write capacity has been reached"))?;
        let transaction = tokio::time::timeout(
            self.config.read_timeout * 12,
            port.prepare(&connection, &identity, &expected, &request.intent),
        )
        .await
        .map_err(|_| {
            StructuredError::new(
                ErrorCode::RequestTimeout,
                "write preparation exceeded its time limit",
            )
        })??;
        let now = now_ms();
        let plan = WritePlan {
            batch_request_id: None,
            endpoint: canonical_endpoint,
            intent_digest: intent_digest.clone(),
            intent: request.intent,
            transaction,
            valid_until_ms: now + 300_000,
        };
        let plan_json = serde_json::to_string(&plan)
            .map_err(|_| invalid_request("prepared write could not be serialized"))?;
        let plan_digest = digest_hex(&plan_json);
        let plan_snapshot = serde_json::to_value(&plan)
            .map_err(|_| invalid_request("prepared write snapshot could not be serialized"))?;
        let _handoff = self.inner.write_preparation_gate.lock().await;
        let claimed = self.inner.store.claim_and_create(ClaimRequest {
            now_ms: now, request_id: request.request_id, plan_digest: plan_digest.clone(), plan_snapshot,
            adapter_kind: AdapterKind::JsonRpc, effect_class: EffectClass::Broadcast, source_operation_id: None,
            first_entries: vec![NewEntry::new(now, TraceKind::PlanPrepared, json!({ "digest": plan_digest, "chain_id": expected, "from": identity.address }))],
        }).await.map_err(storage_error)?;
        if claimed.existed {
            return check_intent(claimed.record, &intent_digest);
        }
        self.inner.write_runtime.lock().await.insert(
            claimed.record.id,
            WriteRuntime {
                connection,
                identity_ref: request.identity_ref,
                valid_until_ms: plan.valid_until_ms,
                _preparation_slot: Arc::new(preparation_slot),
            },
        );
        self.publish(claimed.record.id, claimed.last_seq, claimed.record.state);
        Ok(claimed.record)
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
            port.validate(&runtime.connection, &plan.transaction)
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
                json!({ "hash": signed.hash, "nonce": plan.transaction.nonce }),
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
        let record = self.write_record(op).await?;
        if !matches!(
            record.state,
            OperationState::Submitted | OperationState::Indeterminate
        ) {
            return Ok(record);
        }
        let plan = decode_write_plan(&record)?;
        let hash = record
            .result
            .as_ref()
            .map(|result| result.value.as_str())
            .ok_or_else(|| invalid_request("write record has no known transaction hash"))?;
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
            self.config.read_timeout * 2,
            self.transactions()?
                .receipt(&connection, &plan.transaction, hash),
        )
        .await;
        match outcome {
            Ok(Ok(Some(success))) => {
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
            _ => {
                let receipt = self
                    .inner
                    .store
                    .append_entries(
                        op,
                        vec![NewEntry::new(
                            now_ms(),
                            TraceKind::Reconciliation,
                            json!({ "hash": hash, "outcome": "not_established" }),
                        )],
                    )
                    .await
                    .map_err(storage_error)?;
                self.publish(op, receipt.last_seq, receipt.record.state);
                Ok(receipt.record)
            }
        }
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

fn check_intent(record: OperationRecord, digest: &str) -> Result<OperationRecord, StructuredError> {
    if record.effect_class == EffectClass::Broadcast
        && record
            .plan_snapshot
            .get("intent_digest")
            .and_then(Value::as_str)
            == Some(digest)
    {
        Ok(record)
    } else {
        Err(StructuredError::new(
            ErrorCode::RequestIdConflict,
            "request id already belongs to a different immutable intent",
        ))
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
