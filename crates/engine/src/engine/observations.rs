//! Serialized, explicitly bounded HTTP observation. Recovery never schedules work.
use super::{CancelOutcome, Engine, now_ms, storage_error};
use crate::{
    adapters::evm_events::{EventFilter, hash, quantity},
    domain::{
        error::{ErrorCode, StructuredError, invalid_request},
        observation::*,
        operation::{
            AdapterKind, EffectClass, OperationId, OperationRecord, OperationState, ReadKind,
            ReadResult, Transition,
        },
        plan::{Address, RpcReadMethod, digest_hex, normalize_network},
        trace::TraceKind,
    },
    ports::{
        chain::{ChainAdapterConfig, ChainCallError, ChainPort, RawResponse, ReadCall},
        records::{ClaimRequest, NewEntry, RecordPatchFields},
    },
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::sync::watch;

const CHECKPOINT_BYTES: usize = 512 * 1024;
// Keep room for a bounded StructuredError and pause/settlement metadata.
const CHECKPOINT_PAYLOAD_BYTES: usize = CHECKPOINT_BYTES - 16 * 1024;

impl Engine {
    /// Claim a frozen bounded filter once. Replaying an id never schedules reads.
    pub async fn start_observation(
        self: &Arc<Self>,
        request: StartObservationRequest,
    ) -> Result<OperationRecord, StructuredError> {
        if request.request_id.trim().is_empty()
            || request.request_id.len() > 128
            || request
                .credential_ref
                .as_ref()
                .is_some_and(|s| s.len() > 128)
            || request.address.len() > 128
            || request.abi.len() > 128 * 1024
            || request.events.len() > 32
            || request.events.iter().any(|event| event.len() > 512)
        {
            return Err(invalid_request(
                "observation request identifier exceeds limits",
            ));
        }
        let (endpoint, connection) = self
            .write_connection(&request.endpoint, request.credential_ref.as_deref())
            .await?;
        let mut events = request.events;
        events.sort();
        let plan = ObservationPlan {
            kind: ObservationKind::EvmLogObservation,
            continuation: None,
            endpoint,
            expected_network: normalize_network(&request.expected_network)?,
            address: Address::parse(&request.address)?,
            abi: request.abi,
            events,
            from_block: request
                .from_block
                .map(|s| block_number(&s).map(|n| n.to_string()))
                .transpose()?,
            poll_interval_ms: request.poll_interval_ms,
            max_polls: request.max_polls,
            block_span: request.block_span,
            max_events: request.max_events,
        };
        EventFilter::new(&plan)?;
        let encoded = serde_json::to_string(&plan)
            .map_err(|_| invalid_request("observation plan cannot be encoded"))?;
        if connection.redactions.iter().any(|secret| {
            !secret.is_empty()
                && (encoded.contains(secret)
                    || plan.abi.contains(secret)
                    || request.request_id.contains(secret))
        }) {
            return Err(invalid_request(
                "public observation input conflicts with connection credential",
            ));
        }
        let digest = digest_hex(&encoded);
        let _gate = self.inner.observation_gate.lock().await;
        let claimed = self
            .inner
            .store
            .claim_and_create(ClaimRequest {
                now_ms: now_ms(),
                request_id: request.request_id,
                plan_digest: digest.clone(),
                plan_snapshot: serde_json::to_value(&plan)
                    .map_err(|_| invalid_request("observation snapshot cannot be encoded"))?,
                adapter_kind: AdapterKind::JsonRpc,
                effect_class: EffectClass::Read,
                source_operation_id: None,
                first_entries: vec![NewEntry::new(
                    now_ms(),
                    TraceKind::PlanPrepared,
                    json!({"digest":digest,"transport":"bounded_http_polling"}),
                )],
            })
            .await
            .map_err(storage_error)?;
        if claimed.record.plan_digest != digest {
            return Err(StructuredError::new(
                ErrorCode::RequestIdConflict,
                "observation request id belongs to a different plan",
            ));
        }
        if claimed.existed {
            return Ok(claimed.record);
        }
        self.publish(claimed.record.id, claimed.last_seq, claimed.record.state);
        self.launch_observation(
            claimed.record,
            plan,
            ChainAdapterConfig::JsonRpc {
                endpoint: connection.endpoint,
                redactions: connection.redactions,
            },
        )
        .await
    }

    /// Query and verify durable plan/cursor integrity without creating a connection.
    pub async fn get_observation(
        &self,
        op: OperationId,
    ) -> Result<OperationRecord, StructuredError> {
        let record = self.get_operation(op).await?.ok_or_else(|| {
            StructuredError::new(ErrorCode::UnknownOperation, "no such observation")
        })?;
        let plan = observation_plan(&record)?;
        let cp = checkpoint(&record)?;
        validate_checkpoint(&plan, &cp)?;
        Ok(record)
    }

    /// Create one linked continuation per stopped source (ADR-0003). Its cursor
    /// and remaining budget are inherited; the source record remains unchanged.
    pub async fn resume_observation(
        self: &Arc<Self>,
        request: ResumeObservationRequest,
    ) -> Result<OperationRecord, StructuredError> {
        if request.plan_digest.len() != 64
            || request
                .credential_ref
                .as_ref()
                .is_some_and(|s| s.len() > 128)
        {
            return Err(invalid_request("resume request exceeds limits"));
        }
        let _gate = self.inner.observation_gate.lock().await;
        let record = self.get_observation(request.operation_id).await?;
        let plan = observation_plan(&record)?;
        let cp = checkpoint(&record)?;
        if record.plan_digest != request.plan_digest || record.state != OperationState::Dormant {
            return Err(invalid_request(
                "resume requires a dormant observation and its frozen digest",
            ));
        }
        if cp.polls_used >= plan.max_polls
            || cp.logs.len() >= plan.max_events as usize
            || matches!(
                cp.stop_reason.as_deref(),
                Some("reorganization" | "record_limit" | "event_limit")
            )
        {
            return Err(invalid_request(
                "observation budget or range requires a new operation",
            ));
        }
        let template = plan
            .endpoint
            .replace("__bk_session_credential__", "{credential}");
        let (canonical, connection) = self
            .write_connection(&template, request.credential_ref.as_deref())
            .await?;
        if canonical != plan.endpoint {
            return Err(invalid_request(
                "resume connection differs from frozen endpoint",
            ));
        }
        let mut continuation = plan;
        continuation.continuation = Some(ObservationContinuation {
            source_operation_id: record.id,
            checkpoint_digest: digest_hex(
                &serde_json::to_string(&cp)
                    .map_err(|_| invalid_request("source checkpoint cannot be encoded"))?,
            ),
        });
        let encoded = serde_json::to_string(&continuation)
            .map_err(|_| invalid_request("continuation plan cannot be encoded"))?;
        let digest = digest_hex(&encoded);
        let claimed = self.inner.store.claim_and_create(ClaimRequest {
            now_ms: now_ms(),
            request_id: format!("observation-continuation-{}", record.id.0),
            plan_digest: digest.clone(),
            plan_snapshot: serde_json::to_value(&continuation)
                .map_err(|_| invalid_request("continuation snapshot cannot be encoded"))?,
            adapter_kind: AdapterKind::JsonRpc,
            effect_class: EffectClass::Read,
            source_operation_id: Some(record.id),
            first_entries: vec![
                NewEntry::new(now_ms(), TraceKind::PlanPrepared, json!({"digest":digest})),
                NewEntry::new(now_ms(), TraceKind::RetrySource, json!({
                    "operation_id":record.id.0,
                    "checkpoint_digest":continuation.continuation.as_ref().map(|s|&s.checkpoint_digest),
                })),
            ],
        }).await.map_err(storage_error)?;
        if claimed.record.plan_digest != digest {
            return Err(StructuredError::new(
                ErrorCode::RequestIdConflict,
                "source observation already has a different continuation",
            ));
        }
        if claimed.existed {
            return self.get_observation(claimed.record.id).await;
        }
        self.publish(claimed.record.id, claimed.last_seq, claimed.record.state);
        self.launch_observation(
            claimed.record,
            continuation,
            ChainAdapterConfig::JsonRpc {
                endpoint: connection.endpoint,
                redactions: connection.redactions,
            },
        )
        .await
    }

    async fn launch_observation(
        self: &Arc<Self>,
        record: OperationRecord,
        plan: ObservationPlan,
        adapter: ChainAdapterConfig,
    ) -> Result<OperationRecord, StructuredError> {
        let permit = self.inner.execution_slots.clone().try_acquire_owned().ok();
        let op = record.id;
        let mut cp = if let Some(source) = &plan.continuation {
            let source_record = self.get_observation(source.source_operation_id).await?;
            let inherited = checkpoint(&source_record)?;
            let encoded = serde_json::to_string(&inherited)
                .map_err(|_| invalid_request("source checkpoint cannot be encoded"))?;
            if source_record.state != OperationState::Dormant
                || digest_hex(&encoded) != source.checkpoint_digest
            {
                return Err(StructuredError::new(
                    ErrorCode::Storage,
                    "continuation source checkpoint changed",
                ));
            }
            inherited
        } else {
            checkpoint(&record)?
        };
        if cp.next_block.is_none() {
            cp.next_block = plan.from_block.clone();
        }
        if permit.is_none() {
            cp.stop_reason = Some("capacity".into());
            cp.last_error = Some(StructuredError::new(
                ErrorCode::Unsupported,
                "observation capacity unavailable; explicitly resume later",
            ));
            if record.state == OperationState::Prepared {
                self.observation_commit(&record, Transition::Interrupt, &cp)
                    .await?;
            }
            return self.get_observation(op).await;
        }
        let permit =
            permit.ok_or_else(|| invalid_request("observation reservation disappeared"))?;
        cp.stop_reason = None;
        cp.last_error = None;
        let (sender, receiver) = watch::channel(false);
        if !self
            .observation_commit(&record, Transition::Start, &cp)
            .await?
        {
            return self.get_observation(op).await;
        }
        self.inner.cancels.lock().await.insert(op, sender);
        let engine = self.clone();
        self.register_job(tokio::spawn(async move {
            let _permit = permit;
            let outcome = engine.run_observation(op, &plan, adapter, receiver).await;
            let _gate = engine.inner.observation_gate.lock().await;
            if let Err(error) = engine.settle_observation(op, outcome).await {
                eprintln!(
                    "event=observation_executor_stopped operation={} code={:?}",
                    op.0, error.code
                );
            }
            engine.inner.cancels.lock().await.remove(&op);
        }))
        .await;
        self.get_observation(op).await
    }

    pub(super) async fn stop_observation(
        &self,
        op: OperationId,
    ) -> Result<CancelOutcome, StructuredError> {
        let _gate = self.inner.observation_gate.lock().await;
        let record = self.get_observation(op).await?;
        match record.state {
            OperationState::Prepared => {
                self.observation_commit(
                    &record,
                    Transition::CancelConfirmed,
                    &checkpoint(&record)?,
                )
                .await?;
                Ok(CancelOutcome::Applied(self.get_observation(op).await?))
            }
            OperationState::Running => {
                if !self
                    .observation_commit(&record, Transition::CancelRequested, &checkpoint(&record)?)
                    .await?
                {
                    return Ok(CancelOutcome::AlreadyTerminal(
                        self.get_observation(op).await?,
                    ));
                }
                if let Some(sender) = self.inner.cancels.lock().await.get(&op) {
                    let _ = sender.send(true);
                }
                Ok(CancelOutcome::Applied(self.get_observation(op).await?))
            }
            OperationState::CancelRequested => Ok(CancelOutcome::AlreadyRequested(record)),
            _ => Ok(CancelOutcome::AlreadyTerminal(record)),
        }
    }

    async fn observation_commit(
        &self,
        record: &OperationRecord,
        transition: Transition,
        cp: &ObservationCheckpoint,
    ) -> Result<bool, StructuredError> {
        let target = advance_observation(record.state, transition)?;
        let value = serde_json::to_string(cp)
            .map_err(|_| invalid_request("observation checkpoint cannot be encoded"))?;
        if value.len() > CHECKPOINT_BYTES {
            return Err(StructuredError::new(
                ErrorCode::ResponseTooLarge,
                "observation checkpoint exceeds its record budget",
            )
            .with_detail(json!({"observation_limit":"checkpoint"})));
        }
        let receipt = self
            .inner
            .store
            .commit_transition(
                record.id,
                record.state,
                target,
                RecordPatchFields {
                    result: Some(ReadResult {
                        kind: ReadKind::Observation,
                        value,
                        raw_size: 0,
                        artifact: None,
                    }),
                    ..RecordPatchFields::default()
                },
                vec![
                    NewEntry::new(
                        now_ms(),
                        TraceKind::Checkpoint,
                        json!({
                            "next_block":cp.next_block,
                            "last_block_hash":cp.last_block_hash,
                            "polls_used":cp.polls_used,
                            "events":cp.logs.len(),
                            "stop_reason":cp.stop_reason,
                        }),
                    ),
                    NewEntry::new(
                        now_ms(),
                        TraceKind::StateChanged,
                        json!({"from":record.state,"to":target}),
                    ),
                ],
            )
            .await
            .map_err(storage_error)?;
        self.publish(record.id, receipt.last_seq, receipt.record.state);
        Ok(receipt.applied)
    }

    // Serialize checkpoint writes with pause/resume. A state-only SQL guard
    // cannot protect a cursor from being overwritten by an older Running snapshot.
    async fn observation_checkpoint(
        &self,
        op: OperationId,
        cp: &ObservationCheckpoint,
    ) -> Result<bool, StructuredError> {
        let _gate = self.inner.observation_gate.lock().await;
        let record = self.get_observation(op).await?;
        if record.state != OperationState::Running {
            return Ok(false);
        }
        self.observation_commit(&record, Transition::Checkpoint, cp)
            .await
    }

    async fn run_observation(
        &self,
        op: OperationId,
        plan: &ObservationPlan,
        adapter: ChainAdapterConfig,
        mut cancel: watch::Receiver<bool>,
    ) -> Result<(), StructuredError> {
        let chain = self
            .inner
            .chain_factory
            .create(
                adapter,
                self.config.read_timeout,
                self.config.max_response_bytes,
            )
            .map_err(|e| super::executor::chain_error_to_structured(&e))?;
        let filter = EventFilter::new(plan)?;
        loop {
            let record = self.get_observation(op).await?;
            if record.state != OperationState::Running || *cancel.borrow() {
                return Ok(());
            }
            let mut cp = checkpoint(&record)?;
            if cp.polls_used >= plan.max_polls || cp.logs.len() >= plan.max_events as usize {
                return Ok(());
            }
            // Consume budget before issuing a request, including failed/aborted attempts.
            cp.polls_used += 1;
            if !self.observation_checkpoint(op, &cp).await? {
                return Ok(());
            }
            tokio::select! {
                result = self.observation_tick(op,plan,&filter,chain.as_ref(),&mut cp) => result?,
                _ = cancel.changed() => return Ok(()),
            }
            if cp.polls_used >= plan.max_polls || cp.logs.len() >= plan.max_events as usize {
                return Ok(());
            }
            tokio::select! { _ = tokio::time::sleep(Duration::from_millis(u64::from(plan.poll_interval_ms))) => {}, _ = cancel.changed() => return Ok(()) }
        }
    }

    async fn observation_tick(
        &self,
        op: OperationId,
        plan: &ObservationPlan,
        filter: &EventFilter,
        chain: &dyn ChainPort,
        cp: &mut ObservationCheckpoint,
    ) -> Result<(), StructuredError> {
        self.observation_trace(op, TraceKind::RpcRequest, json!({"method":"eth_chainId"}))
            .await?;
        let identity = tokio::time::timeout(self.config.read_timeout, chain.probe_identity())
            .await
            .unwrap_or({
                Err(ChainCallError::Timeout {
                    after_ms: self.config.read_timeout.as_millis() as u64,
                })
            });
        let identity = match identity {
            Ok(identity) => {
                self.observation_evidence(op, "eth_chainId", &identity.raw)
                    .await?;
                identity
            }
            Err(error) => return Err(self.observation_failure(op, "eth_chainId", error).await?),
        };
        if identity.chain_id != plan.expected_network {
            return Err(StructuredError::new(
                ErrorCode::IdentityMismatch,
                "observation network differs from frozen network",
            ));
        }
        {
            let _gate = self.inner.observation_gate.lock().await;
            let record = self.get_observation(op).await?;
            if record.state != OperationState::Running {
                return Ok(());
            }
            let target = advance_observation(record.state, Transition::Checkpoint)?;
            let receipt = self
                .inner
                .store
                .commit_transition(
                    op,
                    record.state,
                    target,
                    RecordPatchFields {
                        observed_chain_id: Some(identity.chain_id.clone()),
                        ..RecordPatchFields::default()
                    },
                    vec![NewEntry::new(
                        now_ms(),
                        TraceKind::IdentityProbed,
                        json!({"chain_id":identity.chain_id}),
                    )],
                )
                .await
                .map_err(storage_error)?;
            self.publish(op, receipt.last_seq, receipt.record.state);
            if !receipt.applied {
                return Ok(());
            }
        }
        if let (Some(last), Some(expected)) = (&cp.last_block, &cp.last_block_hash) {
            let actual = self
                .observation_block_hash(op, chain, block_number(last)?)
                .await?;
            if actual != *expected {
                return Err(reorganization());
            }
        }
        let latest = quantity(
            &self
                .observation_rpc(op, chain, RpcReadMethod::BlockNumber, json!([]))
                .await?,
        )?;
        if cp.next_block.is_none() {
            cp.next_block = Some(latest.to_string());
            let record = self.get_observation(op).await?;
            if record.state != OperationState::Running
                || !self.observation_checkpoint(op, cp).await?
            {
                return Ok(());
            }
        }
        let from = block_number(
            cp.next_block
                .as_deref()
                .ok_or_else(|| invalid_request("observation cursor missing"))?,
        )?;
        if from > latest {
            return Ok(());
        }
        let to = from
            .saturating_add(u64::from(plan.block_span) - 1)
            .min(latest);
        let next = to
            .checked_add(1)
            .ok_or_else(|| invalid_request("observation cursor exceeds uint64"))?;
        let end_hash = self.observation_block_hash(op, chain, to).await?;
        let value = self
            .observation_rpc(
                op,
                chain,
                RpcReadMethod::Logs,
                json!([{
                    "address":plan.address.as_str(),
                    "fromBlock":format!("0x{from:x}"),
                    "toBlock":format!("0x{to:x}"),
                    "topics":[filter.topics()],
                }]),
            )
            .await?;
        let logs = filter.decode(
            plan,
            &value,
            from,
            to,
            plan.max_events as usize - cp.logs.len(),
        )?;
        let encoded = serde_json::to_string(&logs)
            .map_err(|_| invalid_request("decoded events cannot be encoded"))?;
        chain
            .validate_decoded_value(&encoded)
            .map_err(|e| super::executor::chain_error_to_structured(&e))?;
        if logs
            .iter()
            .any(|log| log.block_number == to.to_string() && log.block_hash != end_hash)
            || self.observation_block_hash(op, chain, to).await? != end_hash
        {
            return Err(reorganization());
        }
        let mut candidate = cp.clone();
        candidate.next_block = Some(next.to_string());
        candidate.last_block = Some(to.to_string());
        candidate.last_block_hash = Some(end_hash);
        candidate.logs.extend(logs);
        if serde_json::to_vec(&candidate)
            .map_err(|_| invalid_request("event checkpoint cannot be encoded"))?
            .len()
            > CHECKPOINT_PAYLOAD_BYTES
        {
            return Err(StructuredError::new(
                ErrorCode::ResponseTooLarge,
                "observation checkpoint exceeds its record budget",
            )
            .with_detail(json!({"observation_limit":"checkpoint"})));
        }
        let record = self.get_observation(op).await?;
        if record.state == OperationState::Running
            && self.observation_checkpoint(op, &candidate).await?
        {
            *cp = candidate;
        }
        Ok(())
    }

    async fn observation_block_hash(
        &self,
        op: OperationId,
        chain: &dyn ChainPort,
        block: u64,
    ) -> Result<String, StructuredError> {
        let value = self
            .observation_rpc(
                op,
                chain,
                RpcReadMethod::BlockByNumber,
                json!([format!("0x{block:x}"), false]),
            )
            .await?;
        if quantity(&value["number"])? != block {
            return Err(reorganization());
        }
        hash(&value["hash"])
    }
    async fn observation_rpc(
        &self,
        op: OperationId,
        chain: &dyn ChainPort,
        method: RpcReadMethod,
        params: Value,
    ) -> Result<Value, StructuredError> {
        let label = method.as_str();
        self.observation_trace(
            op,
            TraceKind::RpcRequest,
            json!({"method":label,"params":params}),
        )
        .await?;
        let outcome = tokio::time::timeout(
            self.config.read_timeout,
            chain.read(ReadCall::RpcRead { method, params }),
        )
        .await
        .unwrap_or({
            Err(ChainCallError::Timeout {
                after_ms: self.config.read_timeout.as_millis() as u64,
            })
        });
        match outcome {
            Ok(evidence) => {
                self.observation_evidence(op, label, &evidence.raw).await?;
                serde_json::from_str(&evidence.value).map_err(|_| {
                    StructuredError::new(
                        ErrorCode::MalformedResponse,
                        "observation RPC result is invalid JSON",
                    )
                })
            }
            Err(error) => Err(self.observation_failure(op, label, error).await?),
        }
    }
    pub(super) async fn observation_failure(
        &self,
        op: OperationId,
        stage: &str,
        error: ChainCallError,
    ) -> Result<StructuredError, StructuredError> {
        if let Some(raw) = super::executor::failure_raw(&error)
            && raw.len() as u64 > self.config.large_result_bytes
        {
            let artifact = self
                .inner
                .store
                .store_artifact(op, "observation_rpc_error".into(), raw.as_bytes().to_vec())
                .await
                .map_err(storage_error)?;
            self.observation_trace(
                op,
                TraceKind::ArtifactStored,
                json!({"stage":stage,"artifact":artifact}),
            )
            .await?;
        }
        let receipt = self
            .inner
            .store
            .append_entries(
                op,
                vec![super::executor::evidence_for_failure(
                    stage,
                    &error,
                    self.config.large_result_bytes,
                )],
            )
            .await
            .map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        Ok(super::executor::chain_error_to_structured(&error))
    }
    pub(super) async fn observation_evidence(
        &self,
        op: OperationId,
        method: &str,
        raw: &RawResponse,
    ) -> Result<(), StructuredError> {
        let artifact = if raw.body.len() as u64 > self.config.large_result_bytes {
            Some(
                self.inner
                    .store
                    .store_artifact(op, "observation_rpc".into(), raw.body.as_bytes().to_vec())
                    .await
                    .map_err(storage_error)?,
            )
        } else {
            None
        };
        self.observation_trace(
            op,
            TraceKind::RpcResponse,
            json!({
                "method":method,
                "size":raw.size,
                "decoded_form":raw.decoded_form,
                "artifact":artifact,
                "body":artifact.is_none().then_some(raw.body.as_str()),
            "body_preview":artifact.as_ref().map(|_|raw.body.chars().take(512).collect::<String>()),
            }),
        )
        .await
    }
    pub(super) async fn observation_trace(
        &self,
        op: OperationId,
        kind: TraceKind,
        detail: Value,
    ) -> Result<(), StructuredError> {
        let receipt = self
            .inner
            .store
            .append_entries(op, vec![NewEntry::new(now_ms(), kind, detail)])
            .await
            .map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        Ok(())
    }
    async fn settle_observation(
        &self,
        op: OperationId,
        outcome: Result<(), StructuredError>,
    ) -> Result<(), StructuredError> {
        let record = self.get_observation(op).await?;
        if !matches!(
            record.state,
            OperationState::Running | OperationState::CancelRequested
        ) {
            return Ok(());
        }
        let mut cp = checkpoint(&record)?;
        let transition = if let Err(error) = outcome {
            cp.stop_reason = Some(
                match error.code {
                    ErrorCode::ReorganizationDetected => "reorganization",
                    ErrorCode::ResponseTooLarge => match error
                        .detail
                        .get("observation_limit")
                        .and_then(Value::as_str)
                    {
                        Some("events") => "event_limit",
                        Some("checkpoint") => "record_limit",
                        _ => "read_error",
                    },
                    _ => "read_error",
                }
                .into(),
            );
            cp.last_error = Some(error);
            Transition::Interrupt
        } else if record.state == OperationState::CancelRequested {
            cp.stop_reason = Some("paused".into());
            Transition::CancelConfirmed
        } else {
            cp.stop_reason = Some("budget_exhausted".into());
            Transition::Succeed
        };
        self.observation_commit(&record, transition, &cp).await?;
        Ok(())
    }
}

fn reorganization() -> StructuredError {
    StructuredError::new(
        ErrorCode::ReorganizationDetected,
        "block checkpoint changed; start a new observation for the reorganized range",
    )
}
pub(crate) fn observation_plan(
    record: &OperationRecord,
) -> Result<ObservationPlan, StructuredError> {
    if !is_observation(record) || record.effect_class != EffectClass::Read {
        return Err(invalid_request("operation is not an event observation"));
    }
    let plan: ObservationPlan = serde_json::from_value(record.plan_snapshot.clone())
        .map_err(|_| invalid_request("stored observation plan is invalid"))?;
    let encoded = serde_json::to_string(&plan)
        .map_err(|_| invalid_request("stored observation plan cannot be encoded"))?;
    if digest_hex(&encoded) != record.plan_digest {
        return Err(StructuredError::new(
            ErrorCode::Storage,
            "observation plan failed digest verification",
        ));
    }
    if plan
        .continuation
        .as_ref()
        .map(|source| source.source_operation_id)
        != record.source_operation_id
    {
        return Err(StructuredError::new(
            ErrorCode::Storage,
            "observation continuation link failed verification",
        ));
    }
    plan.validate()?;
    Ok(plan)
}
pub fn checkpoint(record: &OperationRecord) -> Result<ObservationCheckpoint, StructuredError> {
    match &record.result {
        None => Ok(ObservationCheckpoint::default()),
        Some(result)
            if result.kind == ReadKind::Observation && result.value.len() <= CHECKPOINT_BYTES =>
        {
            serde_json::from_str(&result.value).map_err(|_| {
                StructuredError::new(
                    ErrorCode::Storage,
                    "stored observation checkpoint is invalid",
                )
            })
        }
        _ => Err(StructuredError::new(
            ErrorCode::Storage,
            "observation contains an invalid result",
        )),
    }
}

fn validate_checkpoint(
    plan: &ObservationPlan,
    cp: &ObservationCheckpoint,
) -> Result<(), StructuredError> {
    let invalid = || {
        StructuredError::new(
            ErrorCode::Storage,
            "stored observation checkpoint failed bounds verification",
        )
    };
    if cp.polls_used > plan.max_polls || cp.logs.len() > plan.max_events as usize {
        return Err(invalid());
    }
    let next = cp
        .next_block
        .as_deref()
        .map(block_number)
        .transpose()
        .map_err(|_| invalid())?;
    match (&cp.last_block, &cp.last_block_hash) {
        (Some(last), Some(last_hash)) => {
            let last = block_number(last).map_err(|_| invalid())?;
            if last.checked_add(1) != next || hash(&json!(last_hash)).is_err() {
                return Err(invalid());
            }
        }
        (None, None) => {}
        _ => return Err(invalid()),
    }
    let start = plan.from_block.as_deref().map(block_number).transpose()?;
    let mut seen = std::collections::HashSet::new();
    for log in &cp.logs {
        let block = block_number(&log.block_number).map_err(|_| invalid())?;
        let index = block_number(&log.log_index).map_err(|_| invalid())?;
        if next.is_none_or(|n| block >= n)
            || start.is_some_and(|n| block < n)
            || hash(&json!(log.block_hash)).is_err()
            || hash(&json!(log.transaction_hash)).is_err()
            || log.id != format!("{}:{}", log.block_hash, index)
            || !seen.insert(&log.id)
            || !plan.events.contains(&log.signature)
        {
            return Err(invalid());
        }
    }
    Ok(())
}

// A crash between continuation claim and launch must retain the inherited
// cursor and consumed budget. Recovery installs it before declaring Dormant.
pub(super) async fn recovery_checkpoint(
    store: &dyn crate::ports::records::RecordsPort,
    record: &OperationRecord,
) -> Result<Option<ReadResult>, StructuredError> {
    if !is_observation(record) || record.result.is_some() {
        return Ok(None);
    }
    let plan = observation_plan(record)?;
    let Some(source) = plan.continuation else {
        return Ok(None);
    };
    let source_record = store
        .get_record(source.source_operation_id)
        .await
        .map_err(storage_error)?
        .ok_or_else(|| {
            StructuredError::new(
                ErrorCode::Storage,
                "observation continuation source missing",
            )
        })?;
    let source_plan = observation_plan(&source_record)?;
    let cp = checkpoint(&source_record)?;
    validate_checkpoint(&source_plan, &cp)?;
    let encoded = serde_json::to_string(&cp)
        .map_err(|_| invalid_request("source checkpoint cannot be encoded"))?;
    if source_record.state != OperationState::Dormant
        || digest_hex(&encoded) != source.checkpoint_digest
    {
        return Err(StructuredError::new(
            ErrorCode::Storage,
            "continuation checkpoint failed recovery verification",
        ));
    }
    Ok(Some(ReadResult {
        kind: ReadKind::Observation,
        value: encoded,
        raw_size: 0,
        artifact: None,
    }))
}
