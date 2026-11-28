//! Read coordination owns the frozen queue; existing Finite executors own child outcomes.
use super::{CancelOutcome, Engine, now_ms, storage_error};
use crate::adapters::evm_abi::normalize_contract_asset;

struct ReadBatchExecution {
    op: OperationId,
    plan: ReadBatchPlan,
    children: Vec<OperationRecord>,
    adapter: ChainAdapterConfig,
    display: String,
    reservation: Arc<tokio::sync::OwnedSemaphorePermit>,
    cancel: watch::Receiver<bool>,
}
use crate::domain::batch::BatchRecord;
use crate::domain::error::{ErrorCode, StructuredError, invalid_request};
use crate::domain::operation::{
    AdapterKind, EffectClass, OperationId, OperationRecord, OperationState, Transition, advance,
};
use crate::domain::plan::{Address, PreparedPlan, digest_hex, normalize_network};
use crate::domain::read_batch::{
    MAX_READ_ADDRESSES, MAX_READ_CONCURRENCY, ReadAsset, ReadBatchKind, ReadBatchPlan,
    StartReadBatchRequest, is_read_batch, read_methods,
};
use crate::domain::trace::TraceKind;
use crate::ports::chain::ChainAdapterConfig;
use crate::ports::records::{ClaimRequest, NewEntry, RecordPatchFields};
use serde_json::json;
use std::sync::Arc;
use tokio::sync::watch;
use tokio::task::JoinSet;

impl Engine {
    pub async fn start_read_batch(
        self: &Arc<Self>,
        request: StartReadBatchRequest,
    ) -> Result<BatchRecord, StructuredError> {
        if request.request_id.trim().is_empty()
            || request.request_id.len() > 128
            || request
                .credential_ref
                .as_ref()
                .is_some_and(|value| value.len() > 128)
        {
            return Err(invalid_request(
                "read batch request id or credential reference exceeds limits",
            ));
        }
        if request.addresses.len() > MAX_READ_ADDRESSES
            || request.addresses.iter().any(|value| value.len() > 128)
            || !(1..=MAX_READ_CONCURRENCY).contains(&request.concurrency)
        {
            return Err(invalid_request(
                "read batches require 1..=50 addresses and concurrency 1..=8",
            ));
        }
        let expected_network = normalize_network(&request.expected_network)?;
        let addresses = request
            .addresses
            .iter()
            .map(|value| Address::parse(value))
            .collect::<Result<Vec<_>, _>>()?;
        let asset = match request.asset {
            ReadAsset::Native => ReadAsset::Native,
            ReadAsset::NetworkData => ReadAsset::NetworkData,
            ReadAsset::AccountInspection => ReadAsset::AccountInspection,
            asset @ ReadAsset::ContractCalls { .. } => normalize_contract_asset(asset)?,
            ReadAsset::Erc20 { token } => {
                if token.len() > 128 {
                    return Err(invalid_request("token address exceeds its input limit"));
                }
                ReadAsset::Erc20 {
                    token: Address::parse(&token)?.as_str().into(),
                }
            }
        };
        let (endpoint, connection) = self
            .write_connection(&request.endpoint, request.credential_ref.as_deref())
            .await?;
        let display = crate::domain::plan::prepare_endpoint(
            &request.endpoint,
            connection.redactions.first().map(String::as_str),
        )?
        .display;
        let children = read_methods(&asset, &addresses)?
            .into_iter()
            .map(|method| PreparedPlan {
                batch_request_id: Some(request.request_id.clone()),
                adapter_kind: AdapterKind::JsonRpc,
                endpoint: endpoint.clone(),
                method,
                expected_network: Some(expected_network.clone()),
            })
            .collect();
        let plan = ReadBatchPlan {
            kind: ReadBatchKind::EvmReadBatch,
            endpoint,
            expected_network,
            addresses,
            asset,
            concurrency: request.concurrency.min(
                self.config
                    .max_concurrent_operations
                    .max(1)
                    .min(usize::from(MAX_READ_CONCURRENCY)) as u8,
            ),
            children,
        };
        let public = json!({"plan":plan,"request_id":request.request_id});
        if serde_json::to_vec(&public)
            .map_err(|_| invalid_request("read batch cannot be encoded"))?
            .len()
            > 2 * 1024 * 1024
        {
            return Err(invalid_request("read batch frozen plan exceeds 2 MiB"));
        }
        if super::preparations::public_input_conflicts(&public, &connection.redactions, 0) {
            return Err(invalid_request(
                "read batch input conflicts with connection credential material",
            ));
        }
        let adapter = ChainAdapterConfig::JsonRpc {
            endpoint: connection.endpoint,
            redactions: connection.redactions,
        };
        let now = now_ms();
        let parent = read_claim(request.request_id, &plan, now)?;
        let children = plan
            .children
            .iter()
            .map(|child| read_claim("child".into(), child, now))
            .collect::<Result<Vec<_>, _>>()?;
        let claimed = self
            .inner
            .store
            .claim_batch(parent.clone(), children)
            .await
            .map_err(storage_error)?;
        if claimed.parent.record.plan_digest != parent.plan_digest {
            return Err(StructuredError::new(
                ErrorCode::RequestIdConflict,
                "read batch request id belongs to a different frozen plan",
            ));
        }
        if claimed.parent.existed {
            return self.get_read_batch(claimed.parent.record.id).await;
        }
        let op = claimed.parent.record.id;
        for child in &claimed.children {
            self.publish(child.id, child.last_event_seq, child.state);
        }
        self.publish(op, claimed.parent.last_seq, claimed.parent.record.state);
        let reservation = self
            .inner
            .execution_slots
            .clone()
            .try_acquire_many_owned(u32::from(plan.concurrency))
            .ok()
            .map(Arc::new);
        let Some(reservation) = reservation else {
            if self
                .read_batch_transition(op, OperationState::Prepared, Transition::Start, None)
                .await?
            {
                self.stop_read_children(op).await?;
                self.read_batch_transition(
                    op,
                    OperationState::Running,
                    Transition::Fail,
                    Some(StructuredError::new(
                        ErrorCode::Unsupported,
                        "read batch exceeds available operation capacity",
                    )),
                )
                .await?;
                self.finish_read_batch(op).await?;
            }
            return self.get_read_batch(op).await;
        };
        let (cancel_tx, cancel_rx) = watch::channel(false);
        self.inner.cancels.lock().await.insert(op, cancel_tx);
        let engine = self.clone();
        self.register_job(tokio::spawn(async move {
            let child_ids = claimed
                .children
                .iter()
                .map(|child| child.id)
                .collect::<Vec<_>>();
            if let Err(error) = engine
                .run_read_batch(ReadBatchExecution {
                    op,
                    plan,
                    children: claimed.children,
                    adapter,
                    display,
                    reservation,
                    cancel: cancel_rx,
                })
                .await
            {
                eprintln!(
                    "event=read_batch_executor_stopped operation={} code={:?}",
                    op.0, error.code
                );
            }
            let mut cancels = engine.inner.cancels.lock().await;
            cancels.remove(&op);
            for child in child_ids {
                cancels.remove(&child);
            }
        }))
        .await;
        self.get_read_batch(op).await
    }

    pub async fn get_read_batch(&self, op: OperationId) -> Result<BatchRecord, StructuredError> {
        let operation = self.get_operation(op).await?.ok_or_else(|| {
            StructuredError::new(ErrorCode::UnknownOperation, "no such read batch")
        })?;
        if operation.effect_class != EffectClass::Read || !is_read_batch(&operation) {
            return Err(invalid_request("operation is not a read batch"));
        }
        let plan: ReadBatchPlan = serde_json::from_value(operation.plan_snapshot.clone())
            .map_err(|_| invalid_request("stored read batch plan is invalid"))?;
        let canonical = serde_json::to_string(&plan)
            .map_err(|_| invalid_request("read batch cannot be encoded"))?;
        if digest_hex(&canonical) != operation.plan_digest
            || !(1..=MAX_READ_CONCURRENCY).contains(&plan.concurrency)
        {
            return Err(StructuredError::new(
                ErrorCode::Storage,
                "read batch failed frozen plan verification",
            ));
        }
        let methods = read_methods(&plan.asset, &plan.addresses)?;
        if matches!(plan.asset, ReadAsset::ContractCalls { .. })
            && normalize_contract_asset(plan.asset.clone())? != plan.asset
        {
            return Err(invalid_request("stored contract batch is not canonical"));
        }
        let children = self
            .inner
            .store
            .batch_children(op)
            .await
            .map_err(storage_error)?;
        if children.len() != plan.children.len() || children.len() != methods.len() {
            return Err(invalid_request("stored read batch child count is invalid"));
        }
        for ((child, frozen), method) in children.iter().zip(&plan.children).zip(methods) {
            let canonical = frozen.canonical_json()?;
            if child.effect_class != EffectClass::Read
                || child.plan_snapshot != crate::domain::plan::plan_value(frozen)?
                || child.plan_digest != digest_hex(&canonical)
                || frozen.method != method
                || frozen.endpoint != plan.endpoint
                || frozen.expected_network.as_deref() != Some(plan.expected_network.as_str())
                || frozen.batch_request_id.as_deref() != Some(operation.request_id.as_str())
            {
                return Err(StructuredError::new(
                    ErrorCode::Storage,
                    "read batch child failed frozen plan verification",
                ));
            }
        }
        Ok(BatchRecord {
            operation,
            children,
        })
    }

    async fn run_read_batch(&self, execution: ReadBatchExecution) -> Result<(), StructuredError> {
        let ReadBatchExecution {
            op,
            plan,
            children,
            adapter,
            display,
            reservation,
            mut cancel,
        } = execution;
        let started = self
            .read_batch_transition(op, OperationState::Prepared, Transition::Start, None)
            .await?;
        if !started {
            self.stop_read_children(op).await?;
            return Ok(());
        }
        let mut jobs = JoinSet::new();
        let mut cursor = 0;
        loop {
            let state = self
                .get_operation(op)
                .await?
                .ok_or_else(|| invalid_request("read batch record disappeared"))?
                .state;
            if state != OperationState::Running {
                self.stop_read_children(op).await?;
                cursor = children.len();
            }
            while cursor < children.len() && jobs.len() < usize::from(plan.concurrency) {
                let child = &children[cursor];
                let method = plan.children[cursor].method.clone();
                cursor += 1;
                if self
                    .get_operation(op)
                    .await?
                    .is_none_or(|parent| parent.state != OperationState::Running)
                {
                    break;
                }
                let (sender, receiver) = watch::channel(false);
                self.inner.cancels.lock().await.insert(child.id, sender);
                let task = super::executor::ExecutorTask {
                    inner: self.inner.clone(),
                    op: child.id,
                    adapter: adapter.clone(),
                    method,
                    expected_network: Some(plan.expected_network.clone()),
                    endpoint_display: display.clone(),
                    cancel: receiver,
                    read_timeout: self.config.read_timeout,
                    cancel_grace: self.config.cancel_grace,
                    large_result_bytes: self.config.large_result_bytes,
                    max_response_bytes: self.config.max_response_bytes,
                    _execution_permit: reservation.clone(),
                };
                jobs.spawn(async move {
                    task.run().await;
                });
            }
            if jobs.is_empty() && cursor == children.len() {
                break;
            }
            tokio::select! {
                result = jobs.join_next(), if !jobs.is_empty() => {
                    if result.is_some_and(|result| result.is_err()) { return Err(StructuredError::new(ErrorCode::Storage,"read batch child executor stopped unexpectedly")); }
                }
                changed = cancel.changed() => {
                    if changed.is_ok() && *cancel.borrow() { self.stop_read_children(op).await?; cursor = children.len(); }
                }
            }
        }
        self.finish_read_batch(op).await
    }

    pub(super) async fn cancel_read_batch(
        &self,
        op: OperationId,
    ) -> Result<CancelOutcome, StructuredError> {
        let outcome = self.cancel_single(op).await?;
        let batch = self.get_read_batch(op).await?;
        if matches!(
            batch.operation.state,
            OperationState::Cancelled | OperationState::CancelRequested
        ) {
            self.stop_read_children(op).await?;
        }
        Ok(outcome)
    }

    async fn stop_read_children(&self, op: OperationId) -> Result<(), StructuredError> {
        for child in self
            .inner
            .store
            .batch_children(op)
            .await
            .map_err(storage_error)?
        {
            if matches!(
                child.state,
                OperationState::Prepared | OperationState::Running
            ) {
                self.cancel_single(child.id).await?;
            }
        }
        Ok(())
    }

    async fn finish_read_batch(&self, op: OperationId) -> Result<(), StructuredError> {
        for _ in 0..4 {
            let batch = self.get_read_batch(op).await?;
            if batch.operation.state.is_terminal() {
                return Ok(());
            }
            if batch
                .children
                .iter()
                .any(|child| !child.state.is_terminal())
            {
                return Err(StructuredError::new(
                    ErrorCode::Storage,
                    "read batch executor left an unfinished child",
                ));
            }
            let transition = if batch
                .children
                .iter()
                .all(|child| child.state == OperationState::Succeeded)
            {
                Transition::Succeed
            } else if batch.operation.state == OperationState::CancelRequested {
                Transition::CancelConfirmed
            } else {
                Transition::Fail
            };
            if self
                .read_batch_transition(op, batch.operation.state, transition, None)
                .await?
            {
                return Ok(());
            }
        }
        Err(StructuredError::new(
            ErrorCode::Storage,
            "read batch settlement lost every state guard race",
        ))
    }

    async fn read_batch_transition(
        &self,
        op: OperationId,
        from: OperationState,
        transition: Transition,
        error: Option<StructuredError>,
    ) -> Result<bool, StructuredError> {
        let target = advance(from, transition)?;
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
                    json!({"from":from,"to":target}),
                )],
            )
            .await
            .map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        Ok(receipt.applied)
    }
}

fn read_claim(
    request_id: String,
    plan: &impl serde::Serialize,
    now: i64,
) -> Result<ClaimRequest, StructuredError> {
    let encoded = serde_json::to_string(plan)
        .map_err(|_| invalid_request("read batch plan cannot be encoded"))?;
    let digest = digest_hex(&encoded);
    Ok(ClaimRequest {
        now_ms: now,
        request_id,
        plan_digest: digest.clone(),
        plan_snapshot: serde_json::to_value(plan)
            .map_err(|_| invalid_request("read batch snapshot cannot be encoded"))?,
        adapter_kind: AdapterKind::JsonRpc,
        effect_class: EffectClass::Read,
        source_operation_id: None,
        first_entries: vec![NewEntry::new(
            now,
            TraceKind::PlanPrepared,
            json!({"digest":digest}),
        )],
    })
}
