//! Vanity history records public search parameters/outcomes, never key material.
use super::{Engine, now_ms, storage_error};
use crate::{
    domain::{
        error::{ErrorCode, StructuredError, invalid_request},
        operation::{AdapterKind, EffectClass, OperationId, ReadKind, ReadResult, Transition},
        plan::digest_hex,
        power_tools::{VanityProgress, VanityRequest, VanityStarted},
        trace::TraceKind,
    },
    ports::records::{ClaimRequest, NewEntry, RecordPatchFields},
};
use serde_json::json;
use std::time::Duration;
use tokio::sync::watch;

impl Engine {
    /// Starts bounded native CPU work only after a non-secret Operation is durable.
    /// The job id is the Operation id; private output exists in session memory only.
    pub async fn start_vanity(
        &self,
        request: VanityRequest,
    ) -> Result<VanityStarted, StructuredError> {
        let _gate = self.inner.power_tools_gate.lock().await;
        if request.request_id.len() != 36
            || uuid::Uuid::parse_str(&request.request_id)
                .map(|id| id.to_string() != request.request_id)
                .unwrap_or(true)
        {
            return Err(invalid_request(
                "vanity request_id must be a canonical UUID",
            ));
        }
        self.inner.power_tools.validate(&request)?;
        let snapshot = json!({"kind":"eoa_vanity_search","version":1,"prefix":request.prefix.to_ascii_lowercase(),"suffix":request.suffix.to_ascii_lowercase(),"workers":request.workers,"max_attempts":request.max_attempts,"timeout_seconds":request.timeout_seconds});
        let digest = digest_hex(&snapshot.to_string());
        if let Some(existing) = self
            .inner
            .store
            .get_by_request_id(&request.request_id)
            .await
            .map_err(storage_error)?
        {
            if existing.plan_digest != digest {
                return Err(StructuredError::new(
                    ErrorCode::RequestIdConflict,
                    "vanity request id already belongs to different search parameters",
                ));
            }
            return Ok(VanityStarted {
                job_id: existing.id.0.to_string(),
            });
        }
        self.inner.power_tools.check_capacity()?;
        let now = now_ms();
        let claimed = self.inner.store.claim_and_create(ClaimRequest {
            now_ms: now, request_id: request.request_id.clone(), plan_digest: digest.clone(), plan_snapshot: snapshot,
            adapter_kind: AdapterKind::Local, effect_class: EffectClass::Read, source_operation_id: None,
            first_entries: vec![NewEntry::new(now, TraceKind::PlanPrepared, json!({"digest":digest,"kind":"eoa_vanity_search","private_result":"session_only"}))],
        }).await.map_err(storage_error)?;
        if claimed.existed {
            if claimed.record.plan_digest != digest {
                return Err(StructuredError::new(
                    ErrorCode::RequestIdConflict,
                    "vanity request id already belongs to different search parameters",
                ));
            }
            return Ok(VanityStarted {
                job_id: claimed.record.id.0.to_string(),
            });
        }
        let id = claimed.record.id;
        self.publish(id, claimed.last_seq, claimed.record.state);
        let (sender, receiver) = watch::channel(false);
        self.inner.cancels.lock().await.insert(id, sender);
        if !self
            .finite_transition(id, Transition::Start, RecordPatchFields::default(), vec![])
            .await?
        {
            self.inner.cancels.lock().await.remove(&id);
            return Err(invalid_request(
                "vanity operation was cancelled before starting",
            ));
        }
        let job_id = id.0.to_string();
        if let Err(error) = self.inner.power_tools.start(job_id.clone(), request) {
            self.inner.cancels.lock().await.remove(&id);
            self.finite_transition(
                id,
                Transition::Fail,
                RecordPatchFields {
                    error: Some(error.clone()),
                    ..Default::default()
                },
                vec![],
            )
            .await?;
            return Err(error);
        }
        let engine = self.clone();
        let monitor_id = job_id.clone();
        self.register_job(tokio::spawn(async move {
            if let Err(error) = engine.monitor_vanity(id, receiver).await {
                engine
                    .inner
                    .power_tools
                    .publication_failed(&monitor_id, error);
            }
            engine.inner.cancels.lock().await.remove(&id);
        }))
        .await;
        Ok(VanityStarted { job_id })
    }

    async fn monitor_vanity(
        &self,
        id: OperationId,
        cancel: watch::Receiver<bool>,
    ) -> Result<(), StructuredError> {
        let job_id = id.0.to_string();
        loop {
            if *cancel.borrow() {
                self.inner.power_tools.cancel(&job_id)?;
            }
            let summary = self.inner.power_tools.summary(&job_id)?;
            if summary.status != "running" {
                let metadata = json!({"kind":"eoa_vanity_search","status":summary.status,"attempts":summary.attempts.to_string(),"elapsed_ms":summary.elapsed_ms,"address":summary.address,"private_result":"session_only_expires_after_300_seconds"}).to_string();
                let transition = match summary.status {
                    "cancelled" => Transition::CancelConfirmed,
                    "failed" => Transition::Fail,
                    _ => Transition::Succeed,
                };
                self.finite_transition(
                    id,
                    transition,
                    RecordPatchFields {
                        result: Some(ReadResult {
                            kind: ReadKind::Diagnostic,
                            raw_size: metadata.len() as u64,
                            value: metadata,
                            artifact: None,
                        }),
                        error: summary.error.map(|message| invalid_request(&message)),
                        ..Default::default()
                    },
                    vec![],
                )
                .await?;
                let record = self
                    .inner
                    .store
                    .get_record(id)
                    .await
                    .map_err(storage_error)?
                    .ok_or_else(|| invalid_request("vanity operation disappeared"))?;
                if !record.state.is_terminal() {
                    return Err(invalid_request("vanity result was not committed"));
                }
                self.inner.power_tools.publish(&job_id)?;
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Sensitive results are never rebuilt from history after process restart.
    pub fn poll_vanity(&self, job_id: &str) -> Result<VanityProgress, StructuredError> {
        self.inner.power_tools.poll(job_id)
    }

    pub async fn cancel_vanity(&self, job_id: &str) -> Result<VanityProgress, StructuredError> {
        if job_id.is_empty()
            || job_id.len() > 20
            || !job_id.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(invalid_request("invalid vanity job id"));
        }
        let number: i64 = job_id
            .parse()
            .map_err(|_| invalid_request("invalid vanity job id"))?;
        let record = self
            .inner
            .store
            .get_record(OperationId(number))
            .await
            .map_err(storage_error)?
            .ok_or_else(|| invalid_request("vanity operation not found"))?;
        if record
            .plan_snapshot
            .get("kind")
            .and_then(serde_json::Value::as_str)
            != Some("eoa_vanity_search")
        {
            return Err(invalid_request("operation is not a vanity search"));
        }
        if !record.state.is_terminal() {
            self.cancel_single(record.id).await?;
            self.inner.power_tools.cancel(job_id)?;
        }
        self.poll_vanity(job_id)
    }
}
