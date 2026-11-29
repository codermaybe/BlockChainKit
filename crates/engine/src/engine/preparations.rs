//! Durable read-only quoting, followed by a separate immutable write record.
use super::{Engine, now_ms, storage_error, writes::WriteRuntime};
use crate::{
    domain::{
        batch::{BatchKind, BatchPlan, PrepareBatchRequest, validate_intents},
        error::{ErrorCode, StructuredError, invalid_request},
        operation::{
            AdapterKind, EffectClass, OperationId, OperationRecord, OperationState, ReadKind,
            ReadResult, Transition, advance,
        },
        plan::{digest_hex, normalize_network},
        preparation::{PreparationKind, PreparationMode, PreparationPlan, PreparedWriteRef},
        trace::TraceKind,
        write::{PrepareWriteRequest, SessionIdentity, TransactionPlan, WritePlan},
    },
    ports::{
        records::{ClaimRequest, NewEntry, RecordPatchFields},
        transactions::{TransactionPort, WriteConnection},
    },
};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use tokio::sync::watch;

struct PreparationInput {
    request_id: String,
    endpoint: String,
    credential_ref: Option<String>,
    identity_ref: String,
    expected: String,
    intents: Vec<crate::domain::write::WriteIntent>,
    mode: PreparationMode,
}
struct PreparationExecution {
    op: OperationId,
    plan: PreparationPlan,
    identity: SessionIdentity,
    connection: WriteConnection,
    preparation_slot: Arc<tokio::sync::OwnedSemaphorePermit>,
    cancel: watch::Receiver<bool>,
}
enum QuoteOutcome {
    Complete(Vec<TransactionPlan>),
    Failed(StructuredError),
    Cancelled,
}
impl Engine {
    /// The command returns a durable read Operation before any quote RPC begins.
    pub async fn start_write_preparation(
        self: &Arc<Self>,
        request: PrepareWriteRequest,
    ) -> Result<OperationRecord, StructuredError> {
        self.admit_preparation(PreparationInput {
            request_id: request.request_id,
            endpoint: request.endpoint,
            credential_ref: request.credential_ref,
            identity_ref: request.identity_ref,
            expected: request.expected_network,
            intents: vec![request.intent],
            mode: PreparationMode::Single,
        })
        .await
    }
    pub async fn start_batch_preparation(
        self: &Arc<Self>,
        request: PrepareBatchRequest,
    ) -> Result<OperationRecord, StructuredError> {
        validate_intents(&request.intents)?;
        self.admit_preparation(PreparationInput {
            request_id: request.request_id,
            endpoint: request.endpoint,
            credential_ref: request.credential_ref,
            identity_ref: request.identity_ref,
            expected: request.expected_network,
            intents: request.intents,
            mode: PreparationMode::Batch,
        })
        .await
    }
    async fn admit_preparation(
        self: &Arc<Self>,
        input: PreparationInput,
    ) -> Result<OperationRecord, StructuredError> {
        let PreparationInput {
            request_id,
            endpoint,
            credential_ref,
            identity_ref,
            expected,
            intents,
            mode,
        } = input;
        if request_id.trim().is_empty()
            || request_id.len() > 128
            || identity_ref.len() > 128
            || credential_ref.as_ref().is_some_and(|s| s.len() > 128)
        {
            return Err(invalid_request(
                "write preparation identifiers exceed limits",
            ));
        }
        if mode == PreparationMode::Batch
            && intents.iter().any(|intent| {
                matches!(
                    intent,
                    crate::domain::write::WriteIntent::ReplaceTransaction { .. }
                        | crate::domain::write::WriteIntent::ReplaceObservedTransaction { .. }
                )
            })
        {
            return Err(invalid_request(
                "transaction replacements require an independent operation",
            ));
        }
        let expected = normalize_network(&expected)?;
        let port = self.transactions()?;
        let identity = port.identity(&identity_ref).await?;
        let (endpoint, connection) = self
            .write_connection(&endpoint, credential_ref.as_deref())
            .await?;
        let intent_json = match mode {
            PreparationMode::Single => json!([endpoint, identity.address, expected, intents[0]]),
            PreparationMode::Batch => json!([endpoint, identity.address, expected, intents]),
        }
        .to_string();
        if intent_json.len() > 1024 * 1024 {
            return Err(invalid_request("write input exceeds its payload limit"));
        }
        if public_input_conflicts(
            &serde_json::from_str(&intent_json)
                .map_err(|_| invalid_request("public intent cannot be decoded"))?,
            &connection.redactions,
            0,
        ) || connection.redactions.iter().any(|secret| {
            !secret.is_empty() && (intent_json.contains(secret) || request_id.contains(secret))
        }) {
            return Err(invalid_request(
                "public write input conflicts with connection credential",
            ));
        }
        let intent_digest = digest_hex(&intent_json);
        let plan = PreparationPlan {
            kind: PreparationKind::EvmWritePreparation,
            mode,
            write_request_id: request_id.clone(),
            endpoint,
            expected_network: expected,
            from: identity.address.clone(),
            intents,
            intent_digest,
        };
        let digest = digest_hex(
            &serde_json::to_string(&plan)
                .map_err(|_| invalid_request("preparation plan cannot be encoded"))?,
        );
        let _gate = self.inner.write_preparation_gate.lock().await;
        if let Some(existing) = self
            .inner
            .store
            .get_by_request_id(&request_id)
            .await
            .map_err(storage_error)?
        {
            let matches = existing.effect_class == EffectClass::Broadcast
                && existing.plan_snapshot["intent_digest"].as_str()
                    == Some(plan.intent_digest.as_str())
                && (crate::domain::batch::is_write_batch(&existing)
                    == (plan.mode == PreparationMode::Batch));
            if !matches {
                return Err(StructuredError::new(
                    ErrorCode::RequestIdConflict,
                    "request id belongs to a different immutable intent",
                ));
            }
            return match existing.source_operation_id {
                Some(source) => self.preparation_record(source).await,
                None => Ok(existing),
            };
        }
        let claimed = self
            .inner
            .store
            .claim_and_create(ClaimRequest {
                now_ms: now_ms(),
                request_id: format!("write-preparation-{}", digest_hex(&request_id)),
                plan_digest: digest.clone(),
                plan_snapshot: serde_json::to_value(&plan)
                    .map_err(|_| invalid_request("preparation snapshot cannot be encoded"))?,
                adapter_kind: AdapterKind::JsonRpc,
                effect_class: EffectClass::Read,
                source_operation_id: None,
                first_entries: vec![
                    NewEntry::new(
                        now_ms(),
                        TraceKind::PlanPrepared,
                        json!({"digest":digest,"stage":"quote","mode":plan.mode}),
                    ),
                    NewEntry::new(
                        now_ms(),
                        TraceKind::RequestClaimed,
                        json!({"request_id":request_id}),
                    ),
                ],
            })
            .await
            .map_err(storage_error)?;
        if claimed.record.plan_digest != digest {
            return Err(StructuredError::new(
                ErrorCode::RequestIdConflict,
                "preparation request id belongs to a different public context",
            ));
        }
        if claimed.existed {
            return self.preparation_record(claimed.record.id).await;
        }
        let op = claimed.record.id;
        self.publish(op, claimed.last_seq, claimed.record.state);
        let permit = self.inner.execution_slots.clone().try_acquire_owned().ok();
        self.inner
            .write_runtime
            .lock()
            .await
            .retain(|_, runtime| runtime.valid_until_ms > now_ms());
        let slots = if plan.mode == PreparationMode::Batch {
            plan.intents.len() as u32 + 1
        } else {
            1
        };
        let preparation_slot = self
            .inner
            .prepared_write_slots
            .clone()
            .try_acquire_many_owned(slots)
            .ok();
        if permit.is_none() || preparation_slot.is_none() {
            self.preparation_transition(
                op,
                OperationState::Prepared,
                Transition::Start,
                None,
                None,
            )
            .await?;
            self.preparation_transition(
                op,
                OperationState::Running,
                Transition::Fail,
                None,
                Some(StructuredError::new(
                    ErrorCode::Unsupported,
                    "write preparation capacity has been reached",
                )),
            )
            .await?;
            return self.preparation_record(op).await;
        }
        let permit = permit.ok_or_else(|| invalid_request("quote reservation disappeared"))?;
        let preparation_slot = Arc::new(
            preparation_slot
                .ok_or_else(|| invalid_request("prepared write reservation disappeared"))?,
        );
        let (sender, cancel) = watch::channel(false);
        self.inner.cancels.lock().await.insert(op, sender);
        let engine = self.clone();
        self.register_job(tokio::spawn(async move {
            let _permit = permit;
            if let Err(error) = engine
                .run_preparation(
                    PreparationExecution {
                        op,
                        plan,
                        identity,
                        connection,
                        preparation_slot,
                        cancel,
                    },
                    identity_ref,
                    port,
                )
                .await
            {
                eprintln!(
                    "event=write_preparation_stopped operation={} code={:?}",
                    op.0, error.code
                );
            }
            engine.inner.cancels.lock().await.remove(&op);
        }))
        .await;
        self.preparation_record(op).await
    }
    async fn run_preparation(
        &self,
        execution: PreparationExecution,
        identity_ref: String,
        port: Arc<dyn TransactionPort>,
    ) -> Result<(), StructuredError> {
        let PreparationExecution {
            op,
            plan,
            identity,
            connection,
            preparation_slot,
            mut cancel,
        } = execution;
        if !self
            .preparation_transition(op, OperationState::Prepared, Transition::Start, None, None)
            .await?
        {
            return Ok(());
        }
        let traced = self.traced_connection(&connection, op, "quote");
        let work = async {
            match plan.mode {
                PreparationMode::Single => {
                    let transaction = if matches!(
                        plan.intents[0],
                        crate::domain::write::WriteIntent::ReplaceTransaction { .. }
                    ) {
                        self.quote_replacement(&traced, &identity, &plan).await?
                    } else if matches!(
                        plan.intents[0],
                        crate::domain::write::WriteIntent::ReplaceObservedTransaction { .. }
                    ) {
                        self.quote_observed_replacement(&traced, &identity, &plan)
                            .await?
                    } else {
                        port.prepare(&traced, &identity, &plan.expected_network, &plan.intents[0])
                            .await?
                    };
                    Ok(vec![transaction])
                }
                PreparationMode::Batch => {
                    port.prepare_batch(&traced, &identity, &plan.expected_network, &plan.intents)
                        .await
                }
            }
        };
        let timed = tokio::time::timeout(self.config.read_timeout * 12, work);
        tokio::pin!(timed);
        let map = |result: Result<
            Result<Vec<TransactionPlan>, StructuredError>,
            tokio::time::error::Elapsed,
        >| match result {
            Ok(Ok(plans)) => QuoteOutcome::Complete(plans),
            Ok(Err(error)) => QuoteOutcome::Failed(error),
            Err(_) => QuoteOutcome::Failed(StructuredError::new(
                ErrorCode::RequestTimeout,
                "write preparation exceeded its time limit",
            )),
        };
        let outcome = if *cancel.borrow() {
            QuoteOutcome::Cancelled
        } else {
            tokio::select! {
                result=&mut timed=>map(result),
                _=cancel.changed()=>match tokio::time::timeout(self.config.cancel_grace,&mut timed).await {Ok(result)=>map(result),Err(_)=>QuoteOutcome::Cancelled},
            }
        };
        match outcome {
            QuoteOutcome::Complete(transactions) => {
                if let Err(error) = self
                    .freeze_preparation(
                        op,
                        &plan,
                        transactions,
                        WriteRuntime {
                            connection,
                            identity_ref,
                            valid_until_ms: now_ms() + 300000,
                            _preparation_slot: preparation_slot,
                        },
                    )
                    .await
                {
                    self.finish_preparation_error(op, error).await?;
                }
            }
            QuoteOutcome::Failed(error) => self.finish_preparation_error(op, error).await?,
            QuoteOutcome::Cancelled => {
                let record = self.preparation_record(op).await?;
                if record.state == OperationState::CancelRequested {
                    self.preparation_transition(
                        op,
                        record.state,
                        Transition::CancelConfirmed,
                        None,
                        None,
                    )
                    .await?;
                }
            }
        }
        Ok(())
    }
    async fn freeze_preparation(
        &self,
        op: OperationId,
        plan: &PreparationPlan,
        transactions: Vec<TransactionPlan>,
        runtime: WriteRuntime,
    ) -> Result<(), StructuredError> {
        if transactions.len() != plan.intents.len() {
            return Err(invalid_request(
                "quote returned an incorrect number of plans",
            ));
        }
        let _authorization = self.inner.write_authorization_gate.lock().await;
        let record = self.preparation_record(op).await?;
        if record.state.is_terminal() {
            return Ok(());
        }
        let now = now_ms();
        let expiry = runtime.valid_until_ms;
        let write = match plan.mode {
            PreparationMode::Single => {
                let transaction = transactions
                    .into_iter()
                    .next()
                    .ok_or_else(|| invalid_request("quote has no transaction"))?;
                let frozen = WritePlan {
                    batch_request_id: None,
                    endpoint: plan.endpoint.clone(),
                    intent_digest: plan.intent_digest.clone(),
                    intent: plan.intents[0].clone(),
                    transaction,
                    valid_until_ms: expiry,
                };
                let claimed = self
                    .inner
                    .store
                    .claim_and_create(frozen_claim(
                        plan.write_request_id.clone(),
                        &frozen,
                        Some(op),
                        now,
                    )?)
                    .await
                    .map_err(storage_error)?;
                if claimed.existed {
                    return Err(StructuredError::new(
                        ErrorCode::RequestIdConflict,
                        "write id was claimed while quoting",
                    ));
                }
                claimed.record
            }
            PreparationMode::Batch => {
                let children = plan
                    .intents
                    .iter()
                    .cloned()
                    .zip(transactions)
                    .map(|(intent, transaction)| WritePlan {
                        batch_request_id: Some(plan.write_request_id.clone()),
                        endpoint: plan.endpoint.clone(),
                        intent_digest: digest_hex(
                            &json!([plan.endpoint, plan.from, plan.expected_network, intent])
                                .to_string(),
                        ),
                        intent,
                        transaction,
                        valid_until_ms: expiry,
                    })
                    .collect::<Vec<_>>();
                let batch = BatchPlan {
                    kind: BatchKind::EvmWriteBatch,
                    intent_digest: plan.intent_digest.clone(),
                    children,
                    valid_until_ms: expiry,
                };
                let parent = frozen_claim(plan.write_request_id.clone(), &batch, Some(op), now)?;
                let children = batch
                    .children
                    .iter()
                    .map(|child| frozen_claim("child".into(), child, None, now))
                    .collect::<Result<Vec<_>, _>>()?;
                let claimed = self
                    .inner
                    .store
                    .claim_batch(parent, children)
                    .await
                    .map_err(storage_error)?;
                if claimed.parent.existed {
                    return Err(StructuredError::new(
                        ErrorCode::RequestIdConflict,
                        "batch id was claimed while quoting",
                    ));
                }
                for child in &claimed.children {
                    self.publish(child.id, child.last_event_seq, child.state);
                }
                claimed.parent.record
            }
        };
        let reference = PreparedWriteRef {
            operation_id: write.id.0,
            plan_digest: write.plan_digest.clone(),
        };
        let result = ReadResult {
            kind: ReadKind::WritePreparation,
            value: serde_json::to_string(&reference)
                .map_err(|_| invalid_request("prepared reference cannot be encoded"))?,
            raw_size: 0,
            artifact: None,
        };
        let target = advance(record.state, Transition::Succeed)?;
        let mut entries = vec![NewEntry::new(
            now_ms(),
            TraceKind::StateChanged,
            json!({
                "from":record.state,"to":target,"prepared_operation_id":write.id.0,"digest":write.plan_digest,
            }),
        )];
        if record.state == OperationState::CancelRequested {
            entries.push(NewEntry::new(
                now_ms(),
                TraceKind::CancelRace,
                json!({
                    "stage":"quote","definite_result":"prepared_write","operation_id":write.id.0,
                }),
            ));
        }
        let receipt = self
            .inner
            .store
            .commit_transition(
                op,
                record.state,
                target,
                RecordPatchFields {
                    result: Some(result),
                    observed_chain_id: Some(plan.expected_network.clone()),
                    ..RecordPatchFields::default()
                },
                entries,
            )
            .await
            .map_err(storage_error)?;
        if receipt.applied {
            self.inner
                .write_runtime
                .lock()
                .await
                .insert(write.id, runtime);
        } else {
            self.cancel_single(write.id).await?;
            if receipt.record.state == OperationState::CancelRequested {
                self.preparation_transition(
                    op,
                    OperationState::CancelRequested,
                    Transition::CancelConfirmed,
                    None,
                    None,
                )
                .await?;
            }
        }
        let current_write = self.write_record(write.id).await?;
        let current_preparation = self.preparation_record(op).await?;
        self.publish(write.id, current_write.last_event_seq, current_write.state);
        self.publish(
            op,
            current_preparation.last_event_seq,
            current_preparation.state,
        );
        Ok(())
    }
    async fn finish_preparation_error(
        &self,
        op: OperationId,
        mut error: StructuredError,
    ) -> Result<(), StructuredError> {
        if !error.detail.is_object() {
            error.detail = json!({"cause_detail":error.detail});
        }
        error.detail["preparation_operation_id"] = json!(op.0);
        for _ in 0..4 {
            let record = self.preparation_record(op).await?;
            if record.state.is_terminal() {
                return Ok(());
            }
            let (transition, failure) = if record.state == OperationState::CancelRequested
                && error.code == ErrorCode::InvalidTransition
            {
                (Transition::CancelConfirmed, None)
            } else {
                (Transition::Fail, Some(error.clone()))
            };
            if self
                .preparation_transition(op, record.state, transition, None, failure)
                .await?
            {
                return Ok(());
            }
        }
        Err(StructuredError::new(
            ErrorCode::Storage,
            "quote settlement lost every state guard race",
        ))
    }
    async fn preparation_transition(
        &self,
        op: OperationId,
        from: OperationState,
        transition: Transition,
        result: Option<ReadResult>,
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
                    result,
                    error,
                    ..RecordPatchFields::default()
                },
                vec![NewEntry::new(
                    now_ms(),
                    TraceKind::StateChanged,
                    json!({"from":from,"to":target,"stage":"quote"}),
                )],
            )
            .await
            .map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        Ok(receipt.applied)
    }
    pub(super) async fn preparation_record(
        &self,
        op: OperationId,
    ) -> Result<OperationRecord, StructuredError> {
        let record = self.get_operation(op).await?.ok_or_else(|| {
            StructuredError::new(ErrorCode::UnknownOperation, "preparation record missing")
        })?;
        let plan: PreparationPlan = serde_json::from_value(record.plan_snapshot.clone())
            .map_err(|_| invalid_request("record is not a write preparation"))?;
        let encoded = serde_json::to_string(&plan)
            .map_err(|_| invalid_request("preparation plan cannot be encoded"))?;
        if record.effect_class != EffectClass::Read || digest_hex(&encoded) != record.plan_digest {
            return Err(StructuredError::new(
                ErrorCode::Storage,
                "preparation failed frozen intent verification",
            ));
        }
        Ok(record)
    }
    pub(super) async fn await_prepared_write(
        &self,
        preparation: OperationRecord,
    ) -> Result<OperationRecord, StructuredError> {
        if preparation.effect_class == EffectClass::Broadcast {
            return Ok(preparation);
        }
        let op = preparation.id;
        let mut events = self.subscribe();
        let work = async {
            let preparation = loop {
                let record = self.preparation_record(op).await?;
                if record.state.is_terminal() {
                    break record;
                }
                tokio::select! {_=events.recv()=>{},_=tokio::time::sleep(Duration::from_millis(100))=>{}}
            };
            if let Some(error) = preparation.error {
                return Err(error);
            }
            if preparation.state != OperationState::Succeeded {
                return Err(StructuredError::new(
                    ErrorCode::InvalidTransition,
                    "quote stopped without creating an executable write",
                )
                .with_detail(json!({"preparation_operation_id":op.0})));
            }
            let reference: PreparedWriteRef = serde_json::from_str(
                &preparation
                    .result
                    .ok_or_else(|| invalid_request("completed quote has no reference"))?
                    .value,
            )
            .map_err(|_| invalid_request("quote reference is invalid"))?;
            let write = self
                .write_record(OperationId(reference.operation_id))
                .await?;
            if write.source_operation_id != Some(op) || write.plan_digest != reference.plan_digest {
                return Err(StructuredError::new(
                    ErrorCode::Storage,
                    "quoted write link failed verification",
                ));
            }
            Ok(write)
        };
        tokio::time::timeout(self.config.read_timeout * 12 + Duration::from_secs(2), work)
            .await
            .map_err(|_| {
                StructuredError::new(
                    ErrorCode::Storage,
                    "preparation has no settled durable outcome; inspect its record",
                )
                .with_detail(json!({"preparation_operation_id":op.0}))
            })?
    }
}
fn frozen_claim(
    request_id: String,
    plan: &impl serde::Serialize,
    source_operation_id: Option<OperationId>,
    now: i64,
) -> Result<ClaimRequest, StructuredError> {
    let encoded = serde_json::to_string(plan)
        .map_err(|_| invalid_request("frozen write cannot be encoded"))?;
    let digest = digest_hex(&encoded);
    Ok(ClaimRequest {
        now_ms: now,
        request_id,
        plan_digest: digest.clone(),
        plan_snapshot: serde_json::to_value(plan)
            .map_err(|_| invalid_request("write snapshot cannot be encoded"))?,
        adapter_kind: AdapterKind::JsonRpc,
        effect_class: EffectClass::Broadcast,
        source_operation_id,
        first_entries: vec![NewEntry::new(
            now,
            TraceKind::PlanPrepared,
            json!({"digest":digest,"source_operation_id":source_operation_id}),
        )],
    })
}

pub(super) fn public_input_conflicts(
    value: &serde_json::Value,
    secrets: &[String],
    depth: u8,
) -> bool {
    if depth > 16 {
        return true;
    }
    match value {
        serde_json::Value::String(text) => {
            secrets
                .iter()
                .any(|secret| !secret.is_empty() && text.contains(secret))
                || secrets.iter().any(|secret| {
                    !secret.is_empty()
                        && (hex::decode(text.strip_prefix("0x").unwrap_or(text))
                            .ok()
                            .and_then(|bytes| String::from_utf8(bytes).ok())
                            .is_some_and(|decoded| decoded.contains(secret))
                            || (text.len() <= 128
                                && bs58::decode(text)
                                    .into_vec()
                                    .ok()
                                    .and_then(|bytes| String::from_utf8(bytes).ok())
                                    .is_some_and(|decoded| decoded.contains(secret))))
                })
                || serde_json::from_str::<serde_json::Value>(text)
                    .is_ok_and(|nested| public_input_conflicts(&nested, secrets, depth + 1))
        }
        serde_json::Value::Array(items) => items
            .iter()
            .any(|item| public_input_conflicts(item, secrets, depth + 1)),
        serde_json::Value::Object(fields) => fields.iter().any(|(key, item)| {
            secrets
                .iter()
                .any(|secret| !secret.is_empty() && key.contains(secret))
                || public_input_conflicts(item, secrets, depth + 1)
        }),
        _ => false,
    }
}
