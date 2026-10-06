//! Finite Explorer reads share journal/cancellation/capacity with chain reads.
use super::{Engine, now_ms, storage_error};
use crate::{
    domain::{
        connection::ConnectionFamily,
        error::{ErrorCode, StructuredError, error, invalid_request},
        explorer::{ExplorerPlan, StartExplorerRequest},
        operation::{
            AdapterKind, EffectClass, OperationId, OperationRecord, OperationState, ReadKind,
            ReadResult, Transition, advance,
        },
        plan::digest_hex,
        trace::TraceKind,
    },
    ports::{
        chain::{ChainCallError, ReadEvidence, structured_error},
        explorer::ExplorerConnection,
        records::{ClaimRequest, NewEntry, RecordPatchFields},
    },
};
use serde_json::json;
impl Engine {
    pub async fn start_explorer_read(
        &self,
        request: StartExplorerRequest,
    ) -> Result<OperationRecord, StructuredError> {
        let plan = request.validate()?;
        let snapshot = serde_json::to_value(&plan)
            .map_err(|_| invalid_request("Explorer plan serialization failed"))?;
        let canonical = serde_json::to_string(&plan)
            .map_err(|_| invalid_request("Explorer plan serialization failed"))?;
        let digest = digest_hex(&canonical);
        // Replays remain inspectable after credentials expire; they never issue HTTP again.
        if let Some(existing) = self
            .inner
            .store
            .get_by_request_id(request.request_id.trim())
            .await
            .map_err(storage_error)?
        {
            if existing.plan_digest != digest {
                return Err(invalid_request_conflict());
            }
            return Ok(existing);
        }
        let credential = self
            .profile_credential(ConnectionFamily::Explorer, &plan.endpoint, None)
            .await?;
        if let Some(secret) = &credential
            && (canonical.contains(secret.expose())
                || request.request_id.contains(secret.expose())
                || super::preparations::public_input_conflicts(
                    &snapshot,
                    &[secret.expose().to_string()],
                    0,
                ))
        {
            return Err(invalid_request(
                "public Explorer input conflicts with connection credential",
            ));
        }
        let claimed = self
            .inner
            .store
            .claim_and_create(ClaimRequest {
                now_ms: now_ms(),
                request_id: request.request_id.trim().into(),
                plan_digest: digest.clone(),
                plan_snapshot: snapshot,
                adapter_kind: AdapterKind::Explorer,
                effect_class: EffectClass::Read,
                source_operation_id: None,
                first_entries: vec![
                    NewEntry::new(
                        now_ms(),
                        TraceKind::PlanPrepared,
                        json!({
                            "digest": digest, "source": "explorer", "endpoint": plan.endpoint,
                            "requested_chain_id": plan.chain_id,
                        }),
                    ),
                    NewEntry::new(
                        now_ms(),
                        TraceKind::RequestClaimed,
                        json!({ "request_id": request.request_id.trim() }),
                    ),
                ],
            })
            .await
            .map_err(storage_error)?;
        if claimed.existed {
            if claimed.record.plan_digest != digest {
                return Err(invalid_request_conflict());
            }
            return Ok(claimed.record);
        }
        let op = claimed.record.id;
        self.publish(op, claimed.last_seq, claimed.record.state);
        let permit = self.inner.execution_slots.clone().try_acquire_owned().ok();
        if permit.is_none() || self.inner.explorer.is_none() {
            if self
                .explorer_commit(op, Transition::Start, RecordPatchFields::default(), vec![])
                .await?
            {
                let failure = error(
                    ErrorCode::Unsupported,
                    if self.inner.explorer.is_none() {
                        "Explorer adapter is unavailable"
                    } else {
                        "concurrent operation capacity reached"
                    },
                    json!({"limit": self.config.max_concurrent_operations}),
                );
                self.explorer_commit(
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
            return self
                .inner
                .store
                .get_record(op)
                .await
                .map_err(storage_error)?
                .ok_or_else(|| invalid_request("Explorer record disappeared"));
        }
        let permit =
            permit.ok_or_else(|| invalid_request("Explorer execution slot disappeared"))?;
        let (sender, cancel) = tokio::sync::watch::channel(false);
        self.inner.cancels.lock().await.insert(op, sender);
        let engine = self.clone();
        let connection = ExplorerConnection {
            credential: credential.map(|secret| secret.expose().to_string()),
        };
        self.register_job(tokio::spawn(async move {
            let _permit = permit;
            let result = engine.run_explorer(op, plan, connection, cancel).await;
            engine.inner.cancels.lock().await.remove(&op);
            // Persistence failures deliberately remain recoverable as Interrupted.
            let _ = result;
        }))
        .await;
        Ok(claimed.record)
    }
    async fn explorer_commit(
        &self,
        op: OperationId,
        transition: Transition,
        fields: RecordPatchFields,
        entries: Vec<NewEntry>,
    ) -> Result<bool, StructuredError> {
        for _ in 0..4 {
            let current = self
                .inner
                .store
                .get_record(op)
                .await
                .map_err(storage_error)?
                .ok_or_else(|| invalid_request("Explorer operation disappeared"))?;
            if current.state.is_terminal() {
                return Ok(false);
            }
            if transition == Transition::Start && current.state != OperationState::Prepared {
                return Ok(false);
            }
            let target = advance(current.state, transition)?;
            let mut entries = entries.clone();
            if current.state == OperationState::CancelRequested
                && matches!(transition, Transition::Succeed | Transition::Fail)
            {
                entries.push(NewEntry::new(
                    now_ms(),
                    TraceKind::CancelRace,
                    json!({"note":"definite Explorer outcome wins pending cancellation"}),
                ));
            }
            entries.push(NewEntry::new(
                now_ms(),
                TraceKind::StateChanged,
                json!({"from":current.state.as_str(),"to":target.as_str()}),
            ));
            let receipt = self
                .inner
                .store
                .commit_transition(op, current.state, target, fields.clone(), entries)
                .await
                .map_err(storage_error)?;
            if receipt.applied {
                self.publish(op, receipt.last_seq, target);
                return Ok(true);
            }
        }
        Err(invalid_request("Explorer state guard changed repeatedly"))
    }
    async fn run_explorer(
        &self,
        op: OperationId,
        plan: ExplorerPlan,
        connection: ExplorerConnection,
        mut cancel: tokio::sync::watch::Receiver<bool>,
    ) -> Result<(), StructuredError> {
        if !self
            .explorer_commit(op, Transition::Start, RecordPatchFields::default(), vec![])
            .await?
        {
            return Ok(());
        }
        let port = self
            .inner
            .explorer
            .as_ref()
            .ok_or_else(|| invalid_request("Explorer adapter disappeared"))?;
        let started = std::time::Instant::now();
        let receipt = self
            .inner
            .store
            .append_entries(
                op,
                vec![NewEntry::new(
                    now_ms(),
                    TraceKind::ApiRequest,
                    json!({
                        "endpoint": plan.endpoint, "query": plan.query, "address": plan.address,
                        "requested_chain_id": plan.chain_id, "source": "explorer",
                    }),
                )],
            )
            .await
            .map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        let mut work = std::pin::pin!(tokio::time::timeout(
            self.config.read_timeout,
            port.read(
                &plan,
                connection,
                self.config.read_timeout,
                self.config.max_response_bytes
            )
        ));
        let outcome = tokio::select! {biased;
         result=&mut work=>Some(result),
         _=cancel.changed()=>tokio::time::timeout(self.config.cancel_grace,&mut work).await.ok(),
        };
        let Some(outcome) = outcome else {
            self.explorer_commit(
                op,
                Transition::CancelConfirmed,
                RecordPatchFields::default(),
                vec![],
            )
            .await?;
            return Ok(());
        };
        let outcome: Result<ReadEvidence, ChainCallError> = outcome.unwrap_or({
            Err(ChainCallError::Timeout {
                after_ms: self.config.read_timeout.as_millis() as u64,
            })
        });
        match outcome {
            Ok(read) => {
                let artifact = if read.raw.body.len() as u64 > self.config.large_result_bytes {
                    Some(
                        self.inner
                            .store
                            .store_artifact(
                                op,
                                "explorer_response".into(),
                                read.raw.body.as_bytes().to_vec(),
                            )
                            .await
                            .map_err(storage_error)?,
                    )
                } else {
                    None
                };
                let mut entries = vec![NewEntry::new(
                    now_ms(),
                    TraceKind::ApiResponse,
                    json!({"source":"explorer","duration_ms":started.elapsed().as_millis() as u64,"raw_size":read.raw.size,"decoded_form":read.raw.decoded_form,"preview":read.raw.body.chars().take(512).collect::<String>()}),
                )];
                if let Some(artifact) = &artifact {
                    entries.push(NewEntry::new(
                        now_ms(),
                        TraceKind::ArtifactStored,
                        json!({"artifact":artifact}),
                    ));
                }
                self.explorer_commit(
                    op,
                    Transition::Succeed,
                    RecordPatchFields {
                        result: Some(ReadResult {
                            kind: ReadKind::Explorer,
                            value: read.value,
                            raw_size: read.raw.size,
                            artifact,
                        }),
                        ..Default::default()
                    },
                    entries,
                )
                .await?;
            }
            Err(failure) => {
                let mut error = structured_error(&failure);
                for source in &mut error.sources {
                    source.origin = "explorer".into();
                }
                match failure {
                    ChainCallError::Malformed { .. } => {
                        error.message = "Explorer response could not be decoded".into()
                    }
                    ChainCallError::TooLarge { .. } => {
                        error.message = "Explorer response exceeded the size limit".into()
                    }
                    _ => {}
                }
                if let ChainCallError::Transport {
                    kind: "explorer_rejected",
                    note,
                    ..
                } = &failure
                {
                    error = crate::domain::error::error(
                        ErrorCode::ExplorerRejected,
                        "Explorer service rejected the query",
                        json!({"message":note}),
                    )
                    .with_source("explorer", "API status rejected");
                }
                let raw = match &failure {
                    ChainCallError::Malformed { raw, .. } => Some(raw.as_str()),
                    ChainCallError::Transport { note, .. } => Some(note.as_str()),
                    ChainCallError::Rpc { raw, .. } => raw.as_deref(),
                    _ => None,
                };
                let mut entries = vec![NewEntry::new(
                    now_ms(),
                    TraceKind::ApiError,
                    json!({
                        "error": error, "duration_ms": started.elapsed().as_millis() as u64,
                        "preview": raw.map(|body| body.chars().take(512).collect::<String>()),
                    }),
                )];
                if let ChainCallError::Timeout { after_ms } = failure {
                    entries.push(NewEntry::new(
                        now_ms(),
                        TraceKind::Timeout,
                        json!({ "after_ms": after_ms }),
                    ));
                }
                if let Some(raw) =
                    raw.filter(|body| body.len() as u64 > self.config.large_result_bytes)
                {
                    let artifact = self
                        .inner
                        .store
                        .store_artifact(
                            op,
                            "explorer_error_response".into(),
                            raw.as_bytes().to_vec(),
                        )
                        .await
                        .map_err(storage_error)?;
                    entries.push(NewEntry::new(
                        now_ms(),
                        TraceKind::ArtifactStored,
                        json!({ "artifact": artifact }),
                    ));
                }
                self.explorer_commit(
                    op,
                    Transition::Fail,
                    RecordPatchFields {
                        error: Some(error),
                        ..Default::default()
                    },
                    entries,
                )
                .await?;
            }
        }
        Ok(())
    }
}
fn invalid_request_conflict() -> StructuredError {
    error(
        ErrorCode::RequestIdConflict,
        "request id already belongs to a different prepared plan",
        json!(null),
    )
}
