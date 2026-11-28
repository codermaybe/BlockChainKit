//! Bounded, node-local pending filters. Allocation handles stay in memory;
//! durable checkpoints retain independently observed transaction hashes.
use super::{CancelOutcome, Engine, now_ms, storage_error};
use crate::domain::{
    error::{ErrorCode, StructuredError, invalid_request},
    observation::{ObservationContinuation, ResumeObservationRequest, advance_observation},
    operation::{
        AdapterKind, EffectClass, OperationId, OperationRecord, OperationState, ReadKind,
        ReadResult, Transition,
    },
    pending::*,
    plan::{digest_hex, normalize_network},
    trace::TraceKind,
    transaction_inspection::transaction_hash,
};
use crate::ports::{
    chain::{ChainAdapterConfig, ChainCallError, ChainPort, PendingFilterCall},
    records::{ClaimRequest, NewEntry, RecordPatchFields, RecordsPort},
};
use serde_json::{Value, json};
use std::{collections::HashSet, sync::Arc, time::Duration};
use tokio::{sync::watch, time::Instant};
const CHECKPOINT_BYTES: usize = 256 * 1024;
const RESPONSE_HASHES: usize = 4096;

impl Engine {
    pub async fn start_pending_transactions(
        self: &Arc<Self>,
        request: StartPendingRequest,
    ) -> Result<OperationRecord, StructuredError> {
        if request.request_id.trim().is_empty()
            || request.request_id.len() > 128
            || request
                .credential_ref
                .as_ref()
                .is_some_and(|s| s.len() > 128)
        {
            return Err(invalid_request(
                "pending observation request exceeds limits",
            ));
        }
        let (endpoint, connection) = self
            .write_connection(&request.endpoint, request.credential_ref.as_deref())
            .await?;
        let plan = PendingPlan {
            kind: PendingKind::EvmPendingTransactions,
            continuation: None,
            endpoint,
            expected_network: normalize_network(&request.expected_network)?,
            poll_interval_ms: request.poll_interval_ms,
            max_duration_ms: request.max_duration_ms,
            max_hashes: request.max_hashes,
        };
        plan.validate()?;
        let encoded = encode(&plan)?;
        if connection
            .redactions
            .iter()
            .any(|s| !s.is_empty() && (encoded.contains(s) || request.request_id.contains(s)))
        {
            return Err(invalid_request(
                "public pending input conflicts with connection credential",
            ));
        }
        let _gate = self.inner.observation_gate.lock().await;
        self.claim_pending(
            request.request_id,
            plan,
            ChainAdapterConfig::JsonRpc {
                endpoint: connection.endpoint,
                redactions: connection.redactions,
            },
        )
        .await
    }
    pub async fn get_pending_transactions(
        &self,
        op: OperationId,
    ) -> Result<OperationRecord, StructuredError> {
        let record = self.get_operation(op).await?.ok_or_else(|| {
            StructuredError::new(ErrorCode::UnknownOperation, "no such pending observation")
        })?;
        let plan = pending_plan(&record)?;
        validate_checkpoint(&plan, &checkpoint(&record)?)?;
        Ok(record)
    }
    pub async fn resume_pending_transactions(
        self: &Arc<Self>,
        request: ResumeObservationRequest,
    ) -> Result<OperationRecord, StructuredError> {
        if request.plan_digest.len() != 64
            || request
                .credential_ref
                .as_ref()
                .is_some_and(|s| s.len() > 128)
        {
            return Err(invalid_request("pending resume request exceeds limits"));
        }
        let _gate = self.inner.observation_gate.lock().await;
        let source = self.get_pending_transactions(request.operation_id).await?;
        let mut plan = pending_plan(&source)?;
        let cp = checkpoint(&source)?;
        if source.state != OperationState::Dormant || source.plan_digest != request.plan_digest {
            return Err(invalid_request(
                "pending resume requires a dormant record and its frozen digest",
            ));
        }
        if cp.elapsed_ms >= plan.max_duration_ms
            || cp.polls_used >= plan.max_polls()
            || cp.hashes.len() >= plan.max_hashes as usize
        {
            return Err(invalid_request(
                "pending observation budget exhausted; start a new observation",
            ));
        }
        let (endpoint, connection) = self
            .write_connection(
                &plan
                    .endpoint
                    .replace("__bk_session_credential__", "{credential}"),
                request.credential_ref.as_deref(),
            )
            .await?;
        if endpoint != plan.endpoint {
            return Err(invalid_request("pending continuation endpoint changed"));
        }
        plan.continuation = Some(ObservationContinuation {
            source_operation_id: source.id,
            checkpoint_digest: digest_hex(&encode(&cp)?),
        });
        let encoded = encode(&plan)?;
        if connection
            .redactions
            .iter()
            .any(|s| !s.is_empty() && encoded.contains(s))
        {
            return Err(invalid_request(
                "pending continuation conflicts with connection credential",
            ));
        }
        self.claim_pending(
            format!("pending-continuation-{}", source.id.0),
            plan,
            ChainAdapterConfig::JsonRpc {
                endpoint: connection.endpoint,
                redactions: connection.redactions,
            },
        )
        .await
    }
    async fn claim_pending(
        self: &Arc<Self>,
        request_id: String,
        plan: PendingPlan,
        adapter: ChainAdapterConfig,
    ) -> Result<OperationRecord, StructuredError> {
        let digest = digest_hex(&encode(&plan)?);
        let source_id = plan.continuation.as_ref().map(|s| s.source_operation_id);
        let claimed = self.inner.store.claim_and_create(ClaimRequest {
            now_ms: now_ms(), request_id, plan_digest: digest.clone(), plan_snapshot: json!(&plan), adapter_kind: AdapterKind::JsonRpc, effect_class: EffectClass::Read, source_operation_id: source_id,
            first_entries: vec![NewEntry::new(now_ms(), TraceKind::PlanPrepared, json!({"digest":digest,"transport":"bounded_http_pending_filter","coverage":"connected_node_only","observation_gap":source_id.is_some()}))],
        }).await.map_err(storage_error)?;
        if claimed.record.plan_digest != digest {
            return Err(StructuredError::new(
                ErrorCode::RequestIdConflict,
                "pending request id belongs to another frozen plan",
            ));
        }
        if claimed.existed {
            return self.get_pending_transactions(claimed.record.id).await;
        }
        self.publish(claimed.record.id, claimed.last_seq, claimed.record.state);
        let mut cp =
            inherited_checkpoint(self.inner.store.as_ref(), &claimed.record, &plan).await?;
        let permit = self.inner.execution_slots.clone().try_acquire_owned().ok();
        let Some(permit) = permit else {
            cp.stop_reason = Some("capacity".into());
            cp.last_error = Some(StructuredError::new(
                ErrorCode::Unsupported,
                "pending observation capacity unavailable; resume explicitly",
            ));
            self.pending_commit(&claimed.record, Transition::Interrupt, &cp)
                .await?;
            return self.get_pending_transactions(claimed.record.id).await;
        };
        cp.stop_reason = None;
        cp.last_error = None;
        cp.cleanup_error = None;
        cp.filter_cleanup = FilterCleanup::NotCreated;
        cp.active_since_ms = Some(now_ms());
        if !self
            .pending_commit(&claimed.record, Transition::Start, &cp)
            .await?
        {
            return self.get_pending_transactions(claimed.record.id).await;
        }
        let (sender, receiver) = watch::channel(false);
        let op = claimed.record.id;
        self.inner.cancels.lock().await.insert(op, sender);
        let engine = self.clone();
        self.register_job(tokio::spawn(async move {
            let _permit = permit;
            let outcome = engine
                .run_pending(op, &plan, adapter, receiver, &mut cp)
                .await;
            charge_elapsed(&mut cp, plan.max_duration_ms);
            cp.active_since_ms = None;
            let _gate = engine.inner.observation_gate.lock().await;
            if let Err(error) = engine.settle_pending(op, cp, outcome).await {
                eprintln!(
                    "event=pending_executor_stopped operation={} code={:?}",
                    op.0, error.code
                );
            }
            engine.inner.cancels.lock().await.remove(&op);
        }))
        .await;
        self.get_pending_transactions(op).await
    }
    pub(super) async fn stop_pending(
        &self,
        op: OperationId,
    ) -> Result<CancelOutcome, StructuredError> {
        let _gate = self.inner.observation_gate.lock().await;
        let record = self.get_pending_transactions(op).await?;
        match record.state {
            OperationState::Prepared => {
                let mut cp = checkpoint(&record)?;
                cp.stop_reason = Some("paused".into());
                self.pending_commit(&record, Transition::CancelConfirmed, &cp)
                    .await?;
                Ok(CancelOutcome::Applied(
                    self.get_pending_transactions(op).await?,
                ))
            }
            OperationState::Running => {
                self.pending_commit(&record, Transition::CancelRequested, &checkpoint(&record)?)
                    .await?;
                if let Some(sender) = self.inner.cancels.lock().await.get(&op) {
                    let _ = sender.send(true);
                }
                Ok(CancelOutcome::Applied(
                    self.get_pending_transactions(op).await?,
                ))
            }
            OperationState::CancelRequested => Ok(CancelOutcome::AlreadyRequested(record)),
            _ => Ok(CancelOutcome::AlreadyTerminal(record)),
        }
    }
    async fn pending_commit(
        &self,
        record: &OperationRecord,
        transition: Transition,
        cp: &PendingCheckpoint,
    ) -> Result<bool, StructuredError> {
        let target = advance_observation(record.state, transition)?;
        let value = encode(cp)?;
        if value.len() > CHECKPOINT_BYTES {
            return Err(StructuredError::new(
                ErrorCode::ResponseTooLarge,
                "pending checkpoint exceeds record budget",
            ));
        }
        let receipt = self.inner.store.commit_transition(record.id, record.state, target, RecordPatchFields { result: Some(ReadResult { kind: ReadKind::PendingObservation, value, raw_size: 0, artifact: None }), ..RecordPatchFields::default() }, vec![
            NewEntry::new(now_ms(), TraceKind::Checkpoint, json!({"hashes":cp.hashes.len(),"polls_used":cp.polls_used,"elapsed_ms":cp.elapsed_ms,"stop_reason":cp.stop_reason,"observation_gap":cp.observation_gap,"filter_cleanup":cp.filter_cleanup})),
            NewEntry::new(now_ms(), TraceKind::StateChanged, json!({"from":record.state,"to":target})),
        ]).await.map_err(storage_error)?;
        self.publish(record.id, receipt.last_seq, receipt.record.state);
        Ok(receipt.applied)
    }
    async fn pending_checkpoint(
        &self,
        op: OperationId,
        cp: &PendingCheckpoint,
    ) -> Result<bool, StructuredError> {
        let _gate = self.inner.observation_gate.lock().await;
        let record = self.get_pending_transactions(op).await?;
        if record.state != OperationState::Running {
            return Ok(false);
        }
        self.pending_commit(&record, Transition::Checkpoint, cp)
            .await
    }
    async fn run_pending(
        &self,
        op: OperationId,
        plan: &PendingPlan,
        adapter: ChainAdapterConfig,
        mut cancel: watch::Receiver<bool>,
        cp: &mut PendingCheckpoint,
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
        let deadline = Instant::now()
            + Duration::from_millis(u64::from(
                plan.max_duration_ms.saturating_sub(cp.elapsed_ms),
            ));
        let mut filter_id = None;
        let outcome = self
            .pending_session(
                op,
                plan,
                chain.as_ref(),
                &mut cancel,
                cp,
                deadline,
                &mut filter_id,
            )
            .await;
        // Cleanup has its own bounded read timeout, even after the observation budget expires.
        if let Some(filter_id) = filter_id {
            match self
                .pending_call(
                    op,
                    chain.as_ref(),
                    PendingFilterCall::Uninstall { filter_id },
                    self.config.read_timeout,
                )
                .await
            {
                Ok(Value::Bool(true)) => cp.filter_cleanup = FilterCleanup::Released,
                Ok(_) => {
                    cp.filter_cleanup = FilterCleanup::Uncertain;
                    cp.cleanup_error = Some(StructuredError::new(
                        ErrorCode::MalformedResponse,
                        "node did not confirm pending filter release",
                    ));
                }
                Err(error) => {
                    cp.filter_cleanup = FilterCleanup::Uncertain;
                    cp.cleanup_error = Some(error);
                }
            }
        }
        outcome
    }
    #[allow(clippy::too_many_arguments)]
    async fn pending_session(
        &self,
        op: OperationId,
        plan: &PendingPlan,
        chain: &dyn ChainPort,
        cancel: &mut watch::Receiver<bool>,
        cp: &mut PendingCheckpoint,
        deadline: Instant,
        filter_id: &mut Option<String>,
    ) -> Result<(), StructuredError> {
        if !self
            .pending_identity(op, plan, chain, cancel, deadline)
            .await?
        {
            return Ok(());
        }
        cp.filter_cleanup = FilterCleanup::Uncertain;
        charge_elapsed(cp, plan.max_duration_ms);
        if !self.pending_checkpoint(op, cp).await? {
            return Ok(());
        }
        // Do not drop filter creation on cancel: retain a returned handle and release it.
        let created = self
            .pending_call(
                op,
                chain,
                PendingFilterCall::Create,
                self.config
                    .read_timeout
                    .min(deadline.saturating_duration_since(Instant::now())),
            )
            .await;
        let created = match created {
            Ok(value) => value,
            Err(error) => {
                if matches!(error.code, ErrorCode::RpcRejected | ErrorCode::Unsupported) {
                    cp.filter_cleanup = FilterCleanup::NotCreated;
                }
                return Err(error);
            }
        };
        let id = created
            .as_str()
            .filter(|id| valid_filter_id(id))
            .ok_or_else(|| {
                StructuredError::new(
                    ErrorCode::MalformedResponse,
                    "node returned an invalid pending filter identifier",
                )
            })?;
        *filter_id = Some(id.into());
        cp.filter_cleanup = FilterCleanup::Active;
        if !self.pending_checkpoint(op, cp).await? {
            return Ok(());
        }
        loop {
            if *cancel.borrow()
                || Instant::now() >= deadline
                || cp.polls_used >= plan.max_polls()
                || cp.hashes.len() >= plan.max_hashes as usize
            {
                return Ok(());
            }
            cp.polls_used += 1;
            charge_elapsed(cp, plan.max_duration_ms);
            if !self.pending_checkpoint(op, cp).await? {
                return Ok(());
            }
            if !self
                .pending_identity(op, plan, chain, cancel, deadline)
                .await?
            {
                return Ok(());
            }
            let timeout = self
                .config
                .read_timeout
                .min(deadline.saturating_duration_since(Instant::now()));
            let value = tokio::select! {
                _ = cancel.changed() => return Ok(()),
                _ = tokio::time::sleep_until(deadline) => return Ok(()),
                value = self.pending_call(op, chain, PendingFilterCall::Changes { filter_id: id.into() }, timeout) => value?,
            };
            let values = value.as_array().ok_or_else(|| {
                StructuredError::new(
                    ErrorCode::MalformedResponse,
                    "pending filter changes must be an array of hashes",
                )
            })?;
            if values.len() > RESPONSE_HASHES {
                return Err(StructuredError::new(
                    ErrorCode::ResponseTooLarge,
                    "pending response exceeds 4096 hash entries",
                ));
            }
            let mut seen: HashSet<String> =
                cp.hashes.iter().map(|entry| entry.hash.clone()).collect();
            let mut additions = Vec::new();
            for value in values {
                let hash = value
                    .as_str()
                    .ok_or_else(|| {
                        StructuredError::new(
                            ErrorCode::MalformedResponse,
                            "pending filter returned a non-hash entry",
                        )
                    })
                    .and_then(transaction_hash)?;
                chain
                    .validate_decoded_value(&hash)
                    .map_err(|e| super::executor::chain_error_to_structured(&e))?;
                if seen.insert(hash.clone())
                    && cp.hashes.len() + additions.len() < plan.max_hashes as usize
                {
                    additions.push(PendingHash {
                        hash,
                        observed_at_ms: now_ms(),
                    });
                }
            }
            let mut candidate = cp.clone();
            candidate.hashes.extend(additions);
            charge_elapsed(&mut candidate, plan.max_duration_ms);
            if !self.pending_checkpoint(op, &candidate).await? {
                return Ok(());
            }
            *cp = candidate;
            if cp.hashes.len() >= plan.max_hashes as usize {
                return Ok(());
            }
            tokio::select! { _ = cancel.changed() => return Ok(()), _ = tokio::time::sleep_until(deadline) => return Ok(()), _ = tokio::time::sleep(Duration::from_millis(u64::from(plan.poll_interval_ms))) => {} }
        }
    }
    // The configured endpoint can change networks between polls. Each batch
    // needs a fresh identity check before any new hashes may enter its checkpoint.
    async fn pending_identity(
        &self,
        op: OperationId,
        plan: &PendingPlan,
        chain: &dyn ChainPort,
        cancel: &mut watch::Receiver<bool>,
        deadline: Instant,
    ) -> Result<bool, StructuredError> {
        if *cancel.borrow() || Instant::now() >= deadline {
            return Ok(false);
        }
        self.observation_trace(op, TraceKind::RpcRequest, json!({"method":"eth_chainId"}))
            .await?;
        let timeout = self
            .config
            .read_timeout
            .min(deadline.saturating_duration_since(Instant::now()));
        let identity = tokio::select! {
            _ = cancel.changed() => return Ok(false),
            result = tokio::time::timeout(timeout, chain.probe_identity()) => result.unwrap_or(Err(ChainCallError::Timeout { after_ms: timeout.as_millis() as u64 })),
        };
        let identity = match identity {
            Ok(identity) => identity,
            Err(error) => return Err(self.observation_failure(op, "eth_chainId", error).await?),
        };
        self.observation_evidence(op, "eth_chainId", &identity.raw)
            .await?;
        if identity.chain_id != plan.expected_network {
            self.observation_trace(
                op,
                TraceKind::IdentityProbed,
                json!({
                    "matches": false,
                    "expected": plan.expected_network,
                    "observed": identity.chain_id,
                }),
            )
            .await?;
            return Err(StructuredError::new(
                ErrorCode::IdentityMismatch,
                "pending observation network identity differs from frozen plan",
            ));
        }
        {
            let _gate = self.inner.observation_gate.lock().await;
            let record = self.get_pending_transactions(op).await?;
            if record.state != OperationState::Running {
                return Ok(false);
            }
            let receipt = self
                .inner
                .store
                .commit_transition(
                    op,
                    OperationState::Running,
                    OperationState::Running,
                    RecordPatchFields {
                        observed_chain_id: Some(identity.chain_id),
                        ..RecordPatchFields::default()
                    },
                    vec![NewEntry::new(
                        now_ms(),
                        TraceKind::IdentityProbed,
                        json!({"matches":true,"expected":plan.expected_network}),
                    )],
                )
                .await
                .map_err(storage_error)?;
            self.publish(op, receipt.last_seq, receipt.record.state);
        }
        Ok(!*cancel.borrow() && Instant::now() < deadline)
    }
    async fn pending_call(
        &self,
        op: OperationId,
        chain: &dyn ChainPort,
        call: PendingFilterCall,
        timeout: Duration,
    ) -> Result<Value, StructuredError> {
        let method = call.rpc_method();
        let filter_id = match &call {
            PendingFilterCall::Create => None,
            PendingFilterCall::Changes { filter_id }
            | PendingFilterCall::Uninstall { filter_id } => Some(filter_id.clone()),
        };
        // Never persist allocation return values or subsequent filter-handle parameters.
        // A separately observed transaction hash can legitimately have identical bytes.
        self.observation_trace(
            op,
            TraceKind::RpcRequest,
            json!({"method":method,"filter_identifier":"ephemeral"}),
        )
        .await?;
        let result = tokio::time::timeout(timeout, chain.pending_filter(call))
            .await
            .unwrap_or(Err(ChainCallError::Timeout {
                after_ms: timeout.as_millis() as u64,
            }));
        match result {
            Ok(mut evidence) => {
                if evidence.raw.size > self.config.max_response_bytes
                    || evidence.value.len() as u64 > self.config.max_response_bytes
                {
                    return Err(StructuredError::new(
                        ErrorCode::ResponseTooLarge,
                        "pending response exceeds byte budget",
                    ));
                }
                if let Some(id) = &filter_id {
                    let literal = json!(id).to_string();
                    if evidence.raw.body.contains(&literal) {
                        evidence.raw.body = evidence
                            .raw
                            .body
                            .replace(&literal, "\"[ephemeral filter identifier omitted]\"");
                        evidence.raw.decoded_form = true;
                    }
                }
                chain
                    .validate_decoded_value(&evidence.value)
                    .map_err(|e| super::executor::chain_error_to_structured(&e))?;
                if method == "eth_newPendingTransactionFilter" {
                    evidence.raw.body = "[ephemeral filter identifier omitted]".into();
                    evidence.raw.decoded_form = true;
                }
                self.observation_evidence(op, method, &evidence.raw).await?;
                serde_json::from_str(&evidence.value).map_err(|_| {
                    StructuredError::new(
                        ErrorCode::MalformedResponse,
                        "pending response is invalid JSON",
                    )
                })
            }
            Err(error) => Err(self
                .observation_failure(op, method, omit_filter(error, filter_id.as_deref()))
                .await?),
        }
    }
    async fn settle_pending(
        &self,
        op: OperationId,
        mut cp: PendingCheckpoint,
        outcome: Result<(), StructuredError>,
    ) -> Result<(), StructuredError> {
        let record = self.get_pending_transactions(op).await?;
        if !matches!(
            record.state,
            OperationState::Running | OperationState::CancelRequested
        ) {
            return Ok(());
        }
        let transition = if let Err(error) = outcome {
            cp.stop_reason = Some("read_error".into());
            cp.last_error = Some(error);
            cp.observation_gap = true;
            Transition::Interrupt
        } else if record.state == OperationState::CancelRequested {
            cp.stop_reason = Some("paused".into());
            cp.observation_gap = true;
            Transition::CancelConfirmed
        } else {
            let plan = pending_plan(&record)?;
            cp.stop_reason = Some(
                if cp.hashes.len() >= plan.max_hashes as usize {
                    "hash_limit"
                } else {
                    "time_limit"
                }
                .into(),
            );
            Transition::Succeed
        };
        self.pending_commit(&record, transition, &cp).await?;
        Ok(())
    }
}
fn valid_filter_id(value: &str) -> bool {
    value.starts_with("0x")
        && (3..=66).contains(&value.len())
        && value[2..].bytes().all(|b| b.is_ascii_hexdigit())
}
fn encode<T: serde::Serialize>(value: &T) -> Result<String, StructuredError> {
    serde_json::to_string(value).map_err(|_| invalid_request("pending data cannot be encoded"))
}
fn charge_elapsed(cp: &mut PendingCheckpoint, max: u32) {
    if let Some(start) = cp.active_since_ms {
        let now = now_ms();
        cp.elapsed_ms = u64::from(cp.elapsed_ms)
            .saturating_add(now.saturating_sub(start).max(0) as u64)
            .min(u64::from(max)) as u32;
        cp.active_since_ms = Some(now);
    }
}
pub(super) fn pending_plan(record: &OperationRecord) -> Result<PendingPlan, StructuredError> {
    if !is_pending(record) || record.effect_class != EffectClass::Read {
        return Err(invalid_request("operation is not a pending observation"));
    }
    let plan: PendingPlan = serde_json::from_value(record.plan_snapshot.clone())
        .map_err(|_| invalid_request("stored pending plan invalid"))?;
    if digest_hex(&encode(&plan)?) != record.plan_digest
        || plan.continuation.as_ref().map(|s| s.source_operation_id) != record.source_operation_id
    {
        return Err(StructuredError::new(
            ErrorCode::Storage,
            "pending plan digest or continuation verification failed",
        ));
    }
    plan.validate()?;
    Ok(plan)
}
pub(crate) fn checkpoint(record: &OperationRecord) -> Result<PendingCheckpoint, StructuredError> {
    match &record.result {
        None => Ok(PendingCheckpoint::default()),
        Some(result)
            if result.kind == ReadKind::PendingObservation
                && result.value.len() <= CHECKPOINT_BYTES =>
        {
            serde_json::from_str(&result.value).map_err(|_| {
                StructuredError::new(ErrorCode::Storage, "stored pending checkpoint invalid")
            })
        }
        _ => Err(StructuredError::new(
            ErrorCode::Storage,
            "pending observation result kind invalid",
        )),
    }
}
fn validate_checkpoint(plan: &PendingPlan, cp: &PendingCheckpoint) -> Result<(), StructuredError> {
    let mut seen = HashSet::new();
    if cp.elapsed_ms > plan.max_duration_ms
        || cp.polls_used > plan.max_polls()
        || cp.hashes.len() > plan.max_hashes as usize
        || cp
            .hashes
            .iter()
            .any(|h| transaction_hash(&h.hash).is_err() || !seen.insert(&h.hash))
    {
        return Err(StructuredError::new(
            ErrorCode::Storage,
            "pending checkpoint failed bounds verification",
        ));
    }
    Ok(())
}
async fn inherited_checkpoint(
    store: &dyn RecordsPort,
    record: &OperationRecord,
    plan: &PendingPlan,
) -> Result<PendingCheckpoint, StructuredError> {
    if record.result.is_some() {
        return checkpoint(record);
    }
    let Some(source) = &plan.continuation else {
        return Ok(PendingCheckpoint::default());
    };
    let parent = store
        .get_record(source.source_operation_id)
        .await
        .map_err(storage_error)?
        .ok_or_else(|| {
            StructuredError::new(ErrorCode::Storage, "pending continuation source missing")
        })?;
    let source_plan = pending_plan(&parent)?;
    let mut cp = checkpoint(&parent)?;
    validate_checkpoint(&source_plan, &cp)?;
    if parent.state != OperationState::Dormant
        || digest_hex(&encode(&cp)?) != source.checkpoint_digest
    {
        return Err(StructuredError::new(
            ErrorCode::Storage,
            "pending continuation checkpoint changed",
        ));
    }
    cp.observation_gap = true;
    Ok(cp)
}
pub(super) async fn recovery_checkpoint(
    store: &dyn RecordsPort,
    record: &OperationRecord,
) -> Result<Option<ReadResult>, StructuredError> {
    if !is_pending(record) {
        return Ok(None);
    }
    let plan = pending_plan(record)?;
    let mut cp = inherited_checkpoint(store, record, &plan).await?;
    validate_checkpoint(&plan, &cp)?;
    charge_elapsed(&mut cp, plan.max_duration_ms);
    cp.active_since_ms = None;
    if cp.filter_cleanup == FilterCleanup::Active {
        cp.filter_cleanup = FilterCleanup::Uncertain;
    }
    cp.observation_gap = true;
    cp.stop_reason = Some("recovery_interrupted".into());
    Ok(Some(ReadResult {
        kind: ReadKind::PendingObservation,
        value: encode(&cp)?,
        raw_size: 0,
        artifact: None,
    }))
}

fn omit_filter(mut error: ChainCallError, filter: Option<&str>) -> ChainCallError {
    let Some(filter) = filter else {
        return error;
    };
    let scrub = |s: &mut String| {
        *s = s.replace(filter, "[ephemeral filter identifier omitted]");
    };
    match &mut error {
        ChainCallError::Rpc {
            message, data, raw, ..
        } => {
            scrub(message);
            if let Some(value) = data {
                let mut encoded = value.to_string();
                scrub(&mut encoded);
                *value = serde_json::from_str(&encoded).unwrap_or(Value::Null);
            }
            if let Some(body) = raw {
                scrub(body);
            }
        }
        ChainCallError::Malformed { reason, raw } => {
            scrub(reason);
            scrub(raw);
        }
        ChainCallError::Transport { note, .. } => scrub(note),
        ChainCallError::Internal { reason } => scrub(reason),
        _ => {}
    }
    error
}
