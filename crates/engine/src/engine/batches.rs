//! Immutable transfer batches, independent children and a single bounded submission lane.
use super::writes::WriteRuntime;
use super::{CancelOutcome, Engine, now_ms, storage_error};
use crate::domain::batch::{
    BatchPlan, BatchRecord, PrepareBatchRequest, advance_batch, is_write_batch, validate_intents,
};
use crate::domain::error::{ErrorCode, StructuredError, invalid_request};
use crate::domain::operation::{
    EffectClass, OperationId, OperationRecord, OperationState, Transition,
};
use crate::domain::plan::digest_hex;
use crate::domain::trace::TraceKind;
use crate::domain::write::ExecuteWriteRequest;
use crate::ports::records::{CommitReceipt, NewEntry, RecordPatchFields};
use serde_json::{Value, json};
use std::sync::Arc;

impl Engine {
    pub async fn prepare_write_batch(
        &self,
        request: PrepareBatchRequest,
    ) -> Result<BatchRecord, StructuredError> {
        let preparation = Arc::new(self.clone())
            .start_batch_preparation(request)
            .await?;
        let frozen = self.await_prepared_write(preparation).await?;
        self.get_write_batch(frozen.id).await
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
            self.transactions()?.validate_batch(
                &self.traced_connection(&runtime.connection, op, "batch_preflight"),
                &transactions,
                &intents,
            ),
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
