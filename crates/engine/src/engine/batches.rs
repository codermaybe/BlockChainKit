//! Immutable transfer batches, independent children and a single bounded submission lane.
use super::writes::WriteRuntime;
use super::{CancelOutcome, Engine, now_ms, storage_error};
use crate::domain::batch::{
    BatchKind, BatchPlan, BatchRecord, PrepareBatchRequest, advance_batch, is_write_batch,
    validate_intents,
};
use crate::domain::error::{ErrorCode, StructuredError, invalid_request};
use crate::domain::operation::{
    AdapterKind, EffectClass, OperationId, OperationRecord, OperationState, Transition,
};
use crate::domain::plan::digest_hex;
use crate::domain::trace::TraceKind;
use crate::domain::write::{ExecuteWriteRequest, WritePlan};
use crate::ports::records::{ClaimRequest, CommitReceipt, NewEntry, RecordPatchFields};
use serde_json::{Value, json};
use std::sync::Arc;

impl Engine {
    pub async fn prepare_write_batch(
        &self,
        request: PrepareBatchRequest,
    ) -> Result<BatchRecord, StructuredError> {
        validate_intents(&request.intents)?;
        if request.request_id.is_empty()
            || request.request_id.len() > 128
            || request.identity_ref.len() > 128
        {
            return Err(invalid_request(
                "batch request id or identity reference is invalid",
            ));
        }
        let expected = request
            .expected_network
            .strip_prefix("0x")
            .and_then(|value| u64::from_str_radix(value, 16).ok())
            .map(|value| format!("0x{value:x}"))
            .ok_or_else(|| {
                invalid_request("batch expected network must be a hexadecimal uint64")
            })?;
        let port = self.transactions()?;
        let identity = port.identity(&request.identity_ref).await?;
        let (endpoint, connection) = self
            .write_connection(&request.endpoint, request.credential_ref.as_deref())
            .await?;
        let input = json!([endpoint, identity.address, expected, request.intents]).to_string();
        if input.len() > 1024 * 1024 {
            return Err(invalid_request("batch input exceeds its payload limit"));
        }
        let intent_digest = digest_hex(&input);
        let handoff = self.inner.write_preparation_gate.lock().await;
        if let Some(existing) = self
            .inner
            .store
            .get_by_request_id(&request.request_id)
            .await
            .map_err(storage_error)?
        {
            check_batch_intent(&existing, &intent_digest)?;
            return self.get_write_batch(existing.id).await;
        }
        drop(handoff);
        let _quote_slot = self
            .inner
            .execution_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| invalid_request("operation capacity has been reached"))?;
        self.inner
            .write_runtime
            .lock()
            .await
            .retain(|_, runtime| runtime.valid_until_ms > now_ms());
        let preparation_slot = self
            .inner
            .prepared_write_slots
            .clone()
            .try_acquire_many_owned(request.intents.len() as u32 + 1)
            .map_err(|_| invalid_request("prepared batch capacity has been reached"))?;
        let transactions = tokio::time::timeout(
            self.config.read_timeout * 12,
            port.prepare_batch(&connection, &identity, &expected, &request.intents),
        )
        .await
        .map_err(|_| {
            StructuredError::new(
                ErrorCode::RequestTimeout,
                "batch preparation exceeded its time limit",
            )
        })??;
        if transactions.len() != request.intents.len() {
            return Err(invalid_request(
                "batch quote returned an incorrect number of plans",
            ));
        }
        let now = now_ms();
        let expiry = now + 300_000;
        let children: Vec<WritePlan> = request
            .intents
            .into_iter()
            .zip(transactions)
            .map(|(intent, transaction)| WritePlan {
                batch_request_id: Some(request.request_id.clone()),
                endpoint: endpoint.clone(),
                intent_digest: digest_hex(
                    &json!([endpoint, identity.address, expected, intent]).to_string(),
                ),
                intent,
                transaction,
                valid_until_ms: expiry,
            })
            .collect();
        let plan = BatchPlan {
            kind: BatchKind::EvmWriteBatch,
            intent_digest: intent_digest.clone(),
            children,
            valid_until_ms: expiry,
        };
        let parent = batch_claim(request.request_id, &plan, now)?;
        let children = plan
            .children
            .iter()
            .enumerate()
            .map(|(index, child)| batch_claim(format!("child-{index}"), child, now))
            .collect::<Result<Vec<_>, _>>()?;
        let _handoff = self.inner.write_preparation_gate.lock().await;
        let claimed = self
            .inner
            .store
            .claim_batch(parent, children)
            .await
            .map_err(storage_error)?;
        check_batch_intent(&claimed.parent.record, &intent_digest)?;
        if !claimed.parent.existed {
            self.inner.write_runtime.lock().await.insert(
                claimed.parent.record.id,
                WriteRuntime {
                    connection,
                    identity_ref: request.identity_ref,
                    valid_until_ms: expiry,
                    _preparation_slot: Arc::new(preparation_slot),
                },
            );
            for child in &claimed.children {
                self.publish(child.id, child.last_event_seq, child.state);
            }
            self.publish(
                claimed.parent.record.id,
                claimed.parent.last_seq,
                claimed.parent.record.state,
            );
        }
        self.get_write_batch(claimed.parent.record.id).await
    }

    pub async fn get_write_batch(&self, op: OperationId) -> Result<BatchRecord, StructuredError> {
        let operation = self.write_record(op).await?;
        if !is_write_batch(&operation) {
            return Err(invalid_request("operation is not a write batch"));
        }
        let plan = decode_batch_plan(&operation)?;
        let children = self
            .inner
            .store
            .batch_children(op)
            .await
            .map_err(storage_error)?;
        if children.len() != plan.children.len() {
            return Err(invalid_request(
                "stored batch children do not match the immutable plan",
            ));
        }
        for (child, frozen) in children.iter().zip(&plan.children) {
            let snapshot = serde_json::to_value(frozen)
                .map_err(|_| invalid_request("batch child snapshot cannot be encoded"))?;
            let digest = digest_hex(
                &serde_json::to_string(frozen)
                    .map_err(|_| invalid_request("batch child plan cannot be encoded"))?,
            );
            if child.effect_class != EffectClass::Broadcast
                || child.plan_snapshot != snapshot
                || child.plan_digest != digest
            {
                return Err(StructuredError::new(
                    ErrorCode::Storage,
                    "batch child failed immutable plan verification",
                ));
            }
        }
        Ok(BatchRecord {
            operation,
            children,
        })
    }

    pub async fn execute_write_batch(
        self: &Arc<Self>,
        request: ExecuteWriteRequest,
    ) -> Result<BatchRecord, StructuredError> {
        let _authorization = self.inner.write_authorization_gate.lock().await;
        let op = OperationId(request.operation_id);
        let batch = self.get_write_batch(op).await?;
        if !request.confirmed || batch.operation.plan_digest != request.plan_digest {
            return Err(invalid_request(
                "batch authorization must confirm the exact frozen plan digest",
            ));
        }
        if batch.operation.state != OperationState::Prepared {
            return Ok(batch);
        }
        let plan = decode_batch_plan(&batch.operation)?;
        let runtime = self
            .inner
            .write_runtime
            .lock()
            .await
            .get(&op)
            .cloned()
            .ok_or_else(|| invalid_request("batch session is unavailable; prepare a new batch"))?;
        if runtime.valid_until_ms <= now_ms()
            || batch
                .children
                .iter()
                .any(|child| child.state != OperationState::Prepared)
        {
            return Err(invalid_request(
                "batch quote expired or a child stopped; prepare a new batch",
            ));
        }
        let permit = self
            .inner
            .execution_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| invalid_request("operation capacity has been reached"))?;
        let started = self
            .batch_transition(
                op,
                OperationState::Prepared,
                Transition::Start,
                json!({ "authorization_digest": request.plan_digest }),
                None,
            )
            .await?;
        if !started.applied {
            return self.get_write_batch(op).await;
        }
        self.inner.write_runtime.lock().await.remove(&op);
        let engine = self.clone();
        self.register_job(tokio::spawn(async move {
            let _permit = permit;
            if let Err(error) = engine.run_write_batch(op, plan, runtime).await {
                eprintln!(
                    "event=batch_executor_stopped operation={} code={:?}",
                    op.0, error.code
                );
            }
        }))
        .await;
        self.get_write_batch(op).await
    }

    async fn run_write_batch(
        &self,
        op: OperationId,
        plan: BatchPlan,
        runtime: WriteRuntime,
    ) -> Result<(), StructuredError> {
        let _lane = self.inner.write_gate.lock().await;
        let batch = self.get_write_batch(op).await?;
        if batch.operation.state != OperationState::Running {
            self.stop_batch_children(&batch).await?;
            return self.finish_batch(op).await;
        }
        let transactions = plan
            .children
            .iter()
            .map(|child| child.transaction.clone())
            .collect::<Vec<_>>();
        let intents = plan
            .children
            .iter()
            .map(|child| child.intent.clone())
            .collect::<Vec<_>>();
        let preflight = tokio::time::timeout(
            self.config.read_timeout * 8,
            self.transactions()?
                .validate_batch(&runtime.connection, &transactions, &intents),
        )
        .await;
        let failure = if plan.valid_until_ms <= now_ms() {
            Some(invalid_request("batch quote expired before execution"))
        } else {
            match preflight {
                Ok(Ok(())) => None,
                Ok(Err(error)) => Some(error),
                _ => Some(StructuredError::new(
                    ErrorCode::RequestTimeout,
                    "batch validation exceeded its time limit",
                )),
            }
        };
        if let Some(error) = failure {
            self.stop_batch_children(&self.get_write_batch(op).await?)
                .await?;
            let current = self.write_record(op).await?;
            if current.state == OperationState::Running {
                self.batch_transition(
                    op,
                    current.state,
                    Transition::Fail,
                    json!({"stage":"batch_preflight"}),
                    Some(error),
                )
                .await?;
            }
            return self.finish_batch(op).await;
        }
        for child in batch.children {
            if self.write_record(op).await?.state != OperationState::Running {
                break;
            }
            let started = self
                .write_transition(
                    child.id,
                    OperationState::Prepared,
                    Transition::Start,
                    RecordPatchFields {
                        observed_chain_id: Some(format!(
                            "0x{:x}",
                            plan.children[0].transaction.chain_id
                        )),
                        ..RecordPatchFields::default()
                    },
                    TraceKind::StateChanged,
                    json!({"authorized_by_batch":op.0}),
                )
                .await?;
            if !started.applied {
                break;
            }
            self.run_write_in_lane(child.id, runtime.clone()).await?;
            if !matches!(
                self.write_record(child.id).await?.state,
                OperationState::Submitted | OperationState::Succeeded
            ) {
                break;
            }
        }
        self.stop_batch_children(&self.get_write_batch(op).await?)
            .await?;
        self.finish_batch(op).await
    }

    async fn stop_batch_children(&self, batch: &BatchRecord) -> Result<(), StructuredError> {
        for child in &batch.children {
            if matches!(
                child.state,
                OperationState::Prepared | OperationState::Running
            ) {
                self.cancel_single(child.id).await?;
            }
        }
        Ok(())
    }

    pub(super) async fn cancel_write_batch(
        &self,
        op: OperationId,
    ) -> Result<CancelOutcome, StructuredError> {
        let outcome = self.cancel_single(op).await?;
        let batch = self.get_write_batch(op).await?;
        if matches!(
            batch.operation.state,
            OperationState::Cancelled | OperationState::CancelRequested
        ) {
            self.stop_batch_children(&batch).await?;
        }
        Ok(outcome)
    }

    async fn finish_batch(&self, op: OperationId) -> Result<(), StructuredError> {
        for _ in 0..4 {
            let batch = self.get_write_batch(op).await?;
            let from = batch.operation.state;
            let transition = match from {
                OperationState::CancelRequested => Some(Transition::CancelConfirmed),
                OperationState::Running
                    if batch
                        .children
                        .iter()
                        .any(|child| child.state == OperationState::Indeterminate) =>
                {
                    Some(Transition::Unknown)
                }
                OperationState::Running
                    if batch
                        .children
                        .iter()
                        .any(|child| child.state == OperationState::Submitted) =>
                {
                    Some(Transition::Submit)
                }
                OperationState::Running
                    if batch
                        .children
                        .iter()
                        .all(|child| child.state == OperationState::Succeeded) =>
                {
                    Some(Transition::Succeed)
                }
                OperationState::Running => Some(Transition::Fail),
                OperationState::Submitted | OperationState::Indeterminate
                    if batch.children.iter().all(|child| child.state.is_terminal()) =>
                {
                    Some(
                        if batch
                            .children
                            .iter()
                            .all(|child| child.state == OperationState::Succeeded)
                        {
                            Transition::Succeed
                        } else {
                            Transition::Fail
                        },
                    )
                }
                _ => None,
            };
            if let Some(transition) = transition {
                let receipt = self.batch_transition(op, from, transition, json!({ "children": batch.children.iter().map(|child| json!({"id":child.id.0,"state":child.state})).collect::<Vec<_>>() }), None).await?;
                if !receipt.applied {
                    continue;
                }
            }
            return Ok(());
        }
        Err(StructuredError::new(
            ErrorCode::Storage,
            "batch settlement lost every state guard race",
        ))
    }

    pub async fn reconcile_write_batch(
        &self,
        op: OperationId,
        credential_ref: Option<&str>,
    ) -> Result<BatchRecord, StructuredError> {
        let batch = self.get_write_batch(op).await?;
        if matches!(
            batch.operation.state,
            OperationState::Prepared | OperationState::Running | OperationState::CancelRequested
        ) {
            return Err(invalid_request("batch execution has not settled yet"));
        }
        let work = async {
            for child in batch.children {
                if matches!(
                    child.state,
                    OperationState::Submitted | OperationState::Indeterminate
                ) {
                    self.reconcile_write(child.id, credential_ref).await?;
                }
            }
            Ok::<(), StructuredError>(())
        };
        if let Ok(result) = tokio::time::timeout(self.config.read_timeout * 4, work).await {
            result?;
        }
        self.finish_batch(op).await?;
        self.get_write_batch(op).await
    }

    async fn batch_transition(
        &self,
        op: OperationId,
        from: OperationState,
        transition: Transition,
        detail: Value,
        error: Option<StructuredError>,
    ) -> Result<CommitReceipt, StructuredError> {
        let target = advance_batch(from, transition)?;
        let receipt = self
            .inner
            .store
            .commit_transition(
                op,
                from,
                target,
                RecordPatchFields {
                    error,
                    ..RecordPatchFields::default()
                },
                vec![NewEntry::new(
                    now_ms(),
                    TraceKind::StateChanged,
                    json!({"from":from,"to":target,"batch":detail}),
                )],
            )
            .await
            .map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        Ok(receipt)
    }
}

fn batch_claim(
    request_id: String,
    plan: &impl serde::Serialize,
    now: i64,
) -> Result<ClaimRequest, StructuredError> {
    let encoded = serde_json::to_string(plan)
        .map_err(|_| invalid_request("batch plan could not be encoded"))?;
    let digest = digest_hex(&encoded);
    Ok(ClaimRequest {
        now_ms: now,
        request_id,
        plan_digest: digest.clone(),
        plan_snapshot: serde_json::to_value(plan)
            .map_err(|_| invalid_request("batch snapshot could not be encoded"))?,
        adapter_kind: AdapterKind::JsonRpc,
        effect_class: EffectClass::Broadcast,
        source_operation_id: None,
        first_entries: vec![NewEntry::new(
            now,
            TraceKind::PlanPrepared,
            json!({"digest":digest}),
        )],
    })
}
fn check_batch_intent(record: &OperationRecord, digest: &str) -> Result<(), StructuredError> {
    if !is_write_batch(record) || record.plan_snapshot["intent_digest"].as_str() != Some(digest) {
        return Err(StructuredError::new(
            ErrorCode::RequestIdConflict,
            "request id already belongs to another immutable intent",
        ));
    }
    Ok(())
}
fn decode_batch_plan(record: &OperationRecord) -> Result<BatchPlan, StructuredError> {
    let plan: BatchPlan = serde_json::from_value(record.plan_snapshot.clone())
        .map_err(|_| invalid_request("stored batch plan is invalid"))?;
    validate_intents(
        &plan
            .children
            .iter()
            .map(|child| child.intent.clone())
            .collect::<Vec<_>>(),
    )?;
    let encoded = serde_json::to_string(&plan)
        .map_err(|_| invalid_request("stored batch plan cannot be encoded"))?;
    if digest_hex(&encoded) != record.plan_digest {
        return Err(StructuredError::new(
            ErrorCode::Storage,
            "stored batch failed plan digest verification",
        ));
    }
    Ok(plan)
}
