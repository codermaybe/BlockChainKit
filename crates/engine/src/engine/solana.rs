//! Native Solana read coordination: atomic frozen batches and independent Finite children.
use super::{CancelOutcome, Engine, now_ms, storage_error};
use crate::domain::operation::ArtifactRef;
use crate::{
    domain::{
        batch::BatchRecord,
        connection::{ConnectionFamily, ConnectionProfile, canonical_profile},
        error::{ErrorCode, StructuredError, error, invalid_request},
        operation::{
            AdapterKind, EffectClass, OperationId, OperationRecord, OperationState, ReadKind,
            ReadResult, Transition,
        },
        plan::digest_hex,
        solana::{
            MintMetadata, SolanaAsset, SolanaBatchPlan, SolanaChildPlan, SolanaRead,
            SolanaReadValue, StartSolanaBatchRequest, is_solana_batch,
        },
        trace::TraceKind,
    },
    ports::{
        chain::{ChainCallError, structured_error},
        records::{ClaimRequest, NewEntry, RecordPatchFields},
        solana::{SolanaCall, SolanaConnection, SolanaPort, SolanaValue},
    },
};
use serde_json::json;
use tokio::{sync::watch, task::JoinSet};
struct BatchExecution {
    op: OperationId,
    plan: SolanaBatchPlan,
    children: Vec<OperationRecord>,
    connection: SolanaConnection,
    _reservation: tokio::sync::OwnedSemaphorePermit,
    cancel: watch::Receiver<bool>,
}
impl Engine {
    pub async fn start_solana_batch(
        &self,
        request: StartSolanaBatchRequest,
    ) -> Result<BatchRecord, StructuredError> {
        let profile = canonical_profile(&ConnectionProfile {
            family: ConnectionFamily::SolanaRpc,
            endpoint: request.endpoint.clone(),
        })?;
        let plan = request.validate(profile.endpoint)?;
        let parent = claim(request.request_id.trim().into(), &plan)?;
        if let Some(existing) = self
            .inner
            .store
            .get_by_request_id(&parent.request_id)
            .await
            .map_err(storage_error)?
        {
            if existing.plan_digest != parent.plan_digest {
                return Err(conflict());
            }
            return self.get_solana_batch(existing.id).await;
        }
        let prepared = self
            .connection_endpoint(ConnectionFamily::SolanaRpc, &request.endpoint, None)
            .await?;
        if super::preparations::public_input_conflicts(
            &parent.plan_snapshot,
            &prepared.redactions,
            0,
        ) || prepared
            .redactions
            .iter()
            .any(|key| !key.is_empty() && request.request_id.contains(key))
        {
            return Err(invalid_request(
                "public Solana plan conflicts with connection credential",
            ));
        }
        let children = plan
            .children
            .iter()
            .map(|child| claim("child".into(), child))
            .collect::<Result<Vec<_>, _>>()?;
        let claimed = self
            .inner
            .store
            .claim_batch(parent.clone(), children)
            .await
            .map_err(storage_error)?;
        if claimed.parent.record.plan_digest != parent.plan_digest {
            return Err(conflict());
        }
        if claimed.parent.existed {
            return self.get_solana_batch(claimed.parent.record.id).await;
        }
        let op = claimed.parent.record.id;
        for record in std::iter::once(&claimed.parent.record).chain(&claimed.children) {
            self.publish(record.id, record.last_event_seq, record.state);
        }
        let reservation = self
            .inner
            .execution_slots
            .clone()
            .try_acquire_many_owned(u32::from(plan.concurrency))
            .ok();
        if reservation.is_none() || self.inner.solana.is_none() {
            if self
                .finite_transition(op, Transition::Start, RecordPatchFields::default(), vec![])
                .await?
            {
                self.stop_solana_children(op).await?;
                self.finite_transition(
                    op,
                    Transition::Fail,
                    RecordPatchFields {
                        error: Some(error(
                            ErrorCode::Unsupported,
                            "Solana adapter unavailable or execution capacity exceeded",
                            json!({"limit":self.config.max_concurrent_operations}),
                        )),
                        ..Default::default()
                    },
                    vec![],
                )
                .await?;
            }
            return self.get_solana_batch(op).await;
        }
        let reservation =
            reservation.ok_or_else(|| invalid_request("Solana reservation disappeared"))?;
        let (sender, cancel) = watch::channel(false);
        self.inner.cancels.lock().await.insert(op, sender);
        let engine = self.clone();
        self.register_job(tokio::spawn(async move {
            let result = engine
                .run_solana_batch(BatchExecution {
                    op,
                    plan,
                    children: claimed.children,
                    connection: SolanaConnection {
                        endpoint: prepared.raw,
                        redactions: prepared.redactions,
                    },
                    _reservation: reservation,
                    cancel,
                })
                .await;
            if let Err(failure) = result {
                eprintln!(
                    "event=solana_executor_stopped operation={} code={:?}",
                    op.0, failure.code
                );
            }
            let children = engine
                .inner
                .store
                .batch_children(op)
                .await
                .unwrap_or_default();
            let mut cancels = engine.inner.cancels.lock().await;
            cancels.remove(&op);
            for child in children {
                cancels.remove(&child.id);
            }
        }))
        .await;
        self.get_solana_batch(op).await
    }
    pub async fn get_solana_batch(&self, op: OperationId) -> Result<BatchRecord, StructuredError> {
        let operation = self
            .get_operation(op)
            .await?
            .ok_or_else(|| invalid_request("Solana batch does not exist"))?;
        if !is_solana_batch(&operation)
            || operation.effect_class != EffectClass::Read
            || operation.adapter_kind != AdapterKind::Solana
        {
            return Err(invalid_request("record is not a Solana read batch"));
        }
        let plan: SolanaBatchPlan = serde_json::from_value(operation.plan_snapshot.clone())
            .map_err(|_| invalid_request("Solana batch plan cannot be decoded"))?;
        let verified = StartSolanaBatchRequest {
            request_id: operation.request_id.clone(),
            endpoint: plan.endpoint.clone(),
            expected_genesis_hash: plan.expected_genesis_hash.clone(),
            addresses: plan.addresses.clone(),
            asset: plan.asset.clone(),
            concurrency: plan.concurrency,
        }
        .validate(plan.endpoint.clone())?;
        let encoded = serde_json::to_string(&plan)
            .map_err(|_| invalid_request("Solana plan cannot be encoded"))?;
        let children = self
            .inner
            .store
            .batch_children(op)
            .await
            .map_err(storage_error)?;
        if plan != verified
            || digest_hex(&encoded) != operation.plan_digest
            || children.len() != plan.children.len()
        {
            return Err(error(
                ErrorCode::Storage,
                "Solana batch failed frozen plan verification",
                json!(null),
            ));
        }
        for (child, frozen) in children.iter().zip(&plan.children) {
            let expected = claim("child".into(), frozen)?;
            if child.effect_class != EffectClass::Read
                || child.adapter_kind != AdapterKind::Solana
                || child.plan_digest != expected.plan_digest
                || child.plan_snapshot != expected.plan_snapshot
            {
                return Err(error(
                    ErrorCode::Storage,
                    "Solana child failed frozen plan verification",
                    json!(null),
                ));
            }
        }
        Ok(BatchRecord {
            operation,
            children,
        })
    }
    pub(super) async fn cancel_solana_batch(
        &self,
        op: OperationId,
    ) -> Result<CancelOutcome, StructuredError> {
        let outcome = self.cancel_single(op).await?;
        self.stop_solana_children(op).await?;
        Ok(outcome)
    }
    async fn stop_solana_children(&self, op: OperationId) -> Result<(), StructuredError> {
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
    async fn run_solana_batch(&self, execution: BatchExecution) -> Result<(), StructuredError> {
        let BatchExecution {
            op,
            plan,
            children,
            connection,
            _reservation,
            mut cancel,
        } = execution;
        if !self
            .finite_transition(op, Transition::Start, RecordPatchFields::default(), vec![])
            .await?
        {
            self.stop_solana_children(op).await?;
            return Ok(());
        }
        let mut metadata = None;
        let mut cursor = 0;
        if matches!(plan.asset, SolanaAsset::Spl { .. }) {
            self.solana_child(
                children[0].id,
                plan.children[0].clone(),
                connection.clone(),
                None,
            )
            .await?;
            cursor = 1;
            let child = self
                .get_operation(children[0].id)
                .await?
                .ok_or_else(|| invalid_request("mint operation disappeared"))?;
            if let Some(result) = child.result
                && child.state == OperationState::Succeeded
                && let Ok(SolanaReadValue::Mint { metadata: mint, .. }) =
                    serde_json::from_str(&result.value)
            {
                metadata = Some(mint);
            }
            if metadata.is_none() {
                self.stop_solana_children(op).await?;
                return self.finish_solana_batch(op).await;
            }
        }
        let mut jobs = JoinSet::new();
        loop {
            if self
                .get_operation(op)
                .await?
                .is_none_or(|parent| parent.state != OperationState::Running)
            {
                self.stop_solana_children(op).await?;
                cursor = children.len();
            }
            while cursor < children.len() && jobs.len() < usize::from(plan.concurrency) {
                if self
                    .get_operation(op)
                    .await?
                    .is_none_or(|parent| parent.state != OperationState::Running)
                {
                    break;
                }
                let index = cursor;
                cursor += 1;
                let engine = self.clone();
                let child_plan = plan.children[index].clone();
                let child = children[index].id;
                let connection = connection.clone();
                let metadata = metadata.clone();
                jobs.spawn(async move {
                    engine
                        .solana_child(child, child_plan, connection, metadata)
                        .await
                });
            }
            if cursor == children.len() && jobs.is_empty() {
                break;
            }
            tokio::select! { result=jobs.join_next(),if !jobs.is_empty()=>{if let Some(result)=result {result.map_err(|_|error(ErrorCode::Storage,"Solana child executor stopped",json!(null)))??;}},changed=cancel.changed()=>{if changed.is_ok()&&*cancel.borrow() {self.stop_solana_children(op).await?;cursor=children.len();}} }
        }
        self.finish_solana_batch(op).await
    }
    async fn finish_solana_batch(&self, op: OperationId) -> Result<(), StructuredError> {
        let batch = self.get_solana_batch(op).await?;
        if batch.operation.state.is_terminal() {
            return Ok(());
        }
        if batch
            .children
            .iter()
            .any(|child| !child.state.is_terminal())
        {
            return Err(error(
                ErrorCode::Storage,
                "Solana batch left unfinished children",
                json!(null),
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
        let failure = batch.children.iter().find_map(|child| child.error.clone());
        self.finite_transition(
            op,
            transition,
            RecordPatchFields {
                error: failure,
                ..Default::default()
            },
            vec![],
        )
        .await?;
        Ok(())
    }
    async fn solana_child(
        &self,
        op: OperationId,
        plan: SolanaChildPlan,
        connection: SolanaConnection,
        metadata: Option<MintMetadata>,
    ) -> Result<(), StructuredError> {
        let (sender, mut cancel) = watch::channel(false);
        self.inner.cancels.lock().await.insert(op, sender);
        let outcome = self
            .run_solana_child(op, plan, connection, metadata, &mut cancel)
            .await;
        self.inner.cancels.lock().await.remove(&op);
        outcome
    }
    async fn run_solana_child(
        &self,
        op: OperationId,
        plan: SolanaChildPlan,
        connection: SolanaConnection,
        metadata: Option<MintMetadata>,
        cancel: &mut watch::Receiver<bool>,
    ) -> Result<(), StructuredError> {
        if !self
            .finite_transition(op, Transition::Start, RecordPatchFields::default(), vec![])
            .await?
        {
            return Ok(());
        }
        let factory = self
            .inner
            .solana
            .as_ref()
            .ok_or_else(|| invalid_request("Solana factory disappeared"))?;
        let port = match factory.create(
            connection,
            self.config.read_timeout,
            self.config.max_response_bytes,
        ) {
            Ok(port) => port,
            Err(failure) => {
                self.finite_transition(
                    op,
                    Transition::Fail,
                    RecordPatchFields {
                        error: Some(structured_error(&failure)),
                        ..Default::default()
                    },
                    vec![],
                )
                .await?;
                return Ok(());
            }
        };
        let mut work = std::pin::pin!(self.solana_work(op, &plan, port.as_ref(), metadata));
        let outcome = tokio::select! {biased;outcome=&mut work=>Some(outcome),_=cancel.changed()=>tokio::time::timeout(self.config.cancel_grace,&mut work).await.ok()};
        match outcome {
            Some(Ok((value, raw_size, artifact))) => {
                let value = serde_json::to_string(&value)
                    .map_err(|_| invalid_request("Solana result cannot be encoded"))?;
                self.finite_transition(
                    op,
                    Transition::Succeed,
                    RecordPatchFields {
                        result: Some(ReadResult {
                            kind: ReadKind::Solana,
                            value,
                            raw_size,
                            artifact,
                        }),
                        ..Default::default()
                    },
                    vec![],
                )
                .await?;
            }
            Some(Err(failure)) if failure.code == ErrorCode::Storage => return Err(failure),
            None
            | Some(Err(StructuredError {
                code: ErrorCode::InvalidTransition,
                ..
            })) => {
                self.finite_transition(
                    op,
                    Transition::CancelConfirmed,
                    RecordPatchFields::default(),
                    vec![],
                )
                .await?;
            }
            Some(Err(failure)) => {
                self.finite_transition(
                    op,
                    Transition::Fail,
                    RecordPatchFields {
                        error: Some(failure),
                        ..Default::default()
                    },
                    vec![],
                )
                .await?;
            }
        }
        Ok(())
    }
    async fn solana_work(
        &self,
        op: OperationId,
        plan: &SolanaChildPlan,
        port: &dyn SolanaPort,
        metadata: Option<MintMetadata>,
    ) -> Result<(SolanaReadValue, u64, Option<ArtifactRef>), StructuredError> {
        let (SolanaValue::Genesis(genesis), _, _) =
            self.solana_rpc(op, port, SolanaCall::Genesis).await?
        else {
            return Err(invalid_request("Solana port returned no genesis"));
        };
        let matches = genesis == plan.expected_genesis_hash;
        let receipt=self.inner.store.append_entries(op,vec![NewEntry::new(now_ms(),TraceKind::IdentityProbed,json!({"protocol_family":"solana","observed_genesis_hash":genesis,"expected_genesis_hash":plan.expected_genesis_hash,"matches":matches}))]).await.map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        if !matches {
            return Err(error(
                ErrorCode::IdentityMismatch,
                "observed Solana genesis differs from the frozen expected network",
                json!({"observed_genesis_hash":genesis,"expected_genesis_hash":plan.expected_genesis_hash}),
            ));
        }
        match &plan.read {
            SolanaRead::Mint { mint } => {
                let (SolanaValue::Mint(metadata), size, artifact) = self
                    .solana_rpc(op, port, SolanaCall::Mint { mint: mint.clone() })
                    .await?
                else {
                    return Err(invalid_request("Solana port returned no mint metadata"));
                };
                Ok((
                    SolanaReadValue::Mint {
                        genesis_hash: genesis,
                        metadata,
                    },
                    size,
                    artifact,
                ))
            }
            SolanaRead::Balance { owner } => {
                let decimals = if matches!(plan.asset, SolanaAsset::Sol) {
                    9
                } else {
                    metadata
                        .as_ref()
                        .ok_or_else(|| invalid_request("verified SPL metadata unavailable"))?
                        .decimals
                };
                let call = match metadata {
                    Some(metadata) => SolanaCall::TokenAccounts {
                        owner: owner.clone(),
                        metadata,
                    },
                    None => SolanaCall::Balance {
                        owner: owner.clone(),
                    },
                };
                let (
                    SolanaValue::Balance {
                        slot,
                        amount,
                        account_count,
                        program,
                    },
                    size,
                    artifact,
                ) = self.solana_rpc(op, port, call).await?
                else {
                    return Err(invalid_request("Solana port returned no balance"));
                };
                Ok((
                    SolanaReadValue::Balance {
                        genesis_hash: genesis,
                        slot,
                        amount,
                        decimals,
                        account_count,
                        program,
                    },
                    size,
                    artifact,
                ))
            }
        }
    }
    pub(super) async fn solana_rpc(
        &self,
        op: OperationId,
        port: &dyn SolanaPort,
        call: SolanaCall,
    ) -> Result<(SolanaValue, u64, Option<ArtifactRef>), StructuredError> {
        if self
            .get_operation(op)
            .await?
            .is_none_or(|record| record.state != OperationState::Running)
        {
            return Err(error(
                ErrorCode::InvalidTransition,
                "Solana read stopped before the next RPC",
                json!(null),
            ));
        }
        let method = call.method();
        let receipt = self
            .inner
            .store
            .append_entries(
                op,
                vec![NewEntry::new(
                    now_ms(),
                    TraceKind::RpcRequest,
                    json!({"method":method,"params":call.params(),"protocol_family":"solana"}),
                )],
            )
            .await
            .map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        let started = std::time::Instant::now();
        let result = tokio::time::timeout(self.config.read_timeout, port.read(call))
            .await
            .unwrap_or(Err(ChainCallError::Timeout {
                after_ms: self.config.read_timeout.as_millis() as u64,
            }));
        let (value, size, body, entry) = match result {
            Ok(evidence) => (
                Ok(evidence.value),
                evidence.raw.size,
                Some(evidence.raw.body.clone()),
                NewEntry::new(
                    now_ms(),
                    TraceKind::RpcResponse,
                    json!({"method":method,"elapsed_ms":started.elapsed().as_millis() as u64,"size":evidence.raw.size,"decoded_form":evidence.raw.decoded_form,"preview":evidence.raw.body.chars().take(512).collect::<String>()}),
                ),
            ),
            Err(failure) => {
                let mut error = structured_error(&failure);
                if matches!(
                    failure,
                    ChainCallError::Transport {
                        kind: "unsupported_token_program",
                        ..
                    }
                ) {
                    error = crate::domain::error::error(
                        ErrorCode::Unsupported,
                        "mint belongs to an unsupported token program",
                        json!(null),
                    )
                    .with_source("solana_rpc", "unsupported mint owner program");
                }
                for source in &mut error.sources {
                    source.origin = "solana_rpc".into();
                }
                let mut entry = super::executor::evidence_for_failure(
                    "solana_read",
                    &failure,
                    self.config.large_result_bytes,
                );
                entry.detail["method"] = json!(method);
                entry.detail["elapsed_ms"] = json!(started.elapsed().as_millis() as u64);
                (
                    Err(error),
                    0,
                    super::executor::failure_raw(&failure).map(str::to_string),
                    entry,
                )
            }
        };
        let mut entries = vec![entry];
        let mut result_artifact = None;
        if let Some(body) = body.filter(|body| body.len() as u64 > self.config.large_result_bytes) {
            let artifact = self
                .inner
                .store
                .store_artifact(op, "solana_rpc_response".into(), body.as_bytes().to_vec())
                .await
                .map_err(storage_error)?;
            result_artifact = Some(artifact.clone());
            entries.push(NewEntry::new(
                now_ms(),
                TraceKind::ArtifactStored,
                json!({"artifact":artifact}),
            ));
        }
        let receipt = self
            .inner
            .store
            .append_entries(op, entries)
            .await
            .map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        value.map(|value| (value, size, result_artifact))
    }
}
fn claim(
    request_id: String,
    plan: &impl serde::Serialize,
) -> Result<ClaimRequest, StructuredError> {
    let encoded = serde_json::to_string(plan)
        .map_err(|_| invalid_request("Solana plan cannot be encoded"))?;
    let digest = digest_hex(&encoded);
    Ok(ClaimRequest {
        now_ms: now_ms(),
        request_id,
        plan_digest: digest.clone(),
        plan_snapshot: serde_json::to_value(plan)
            .map_err(|_| invalid_request("Solana plan cannot be encoded"))?,
        adapter_kind: AdapterKind::Solana,
        effect_class: EffectClass::Read,
        source_operation_id: None,
        first_entries: vec![NewEntry::new(
            now_ms(),
            TraceKind::PlanPrepared,
            json!({"digest":digest,"protocol_family":"solana"}),
        )],
    })
}
fn conflict() -> StructuredError {
    error(
        ErrorCode::RequestIdConflict,
        "request id belongs to a different frozen Solana batch",
        json!(null),
    )
}
