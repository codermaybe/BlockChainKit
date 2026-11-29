//! Local signature plans use the finite lifecycle and durable request claims.
use super::{CancelOutcome, Engine, now_ms, storage_error};
use crate::domain::{
    error::{ErrorCode, StructuredError, invalid_request},
    operation::{
        AdapterKind, EffectClass, OperationId, OperationRecord, OperationState, ReadKind,
        ReadResult, Transition, advance,
    },
    plan::digest_hex,
    signatures::*,
    trace::TraceKind,
};
use crate::ports::records::{ClaimRequest, NewEntry, RecordPatchFields};
use serde_json::json;

pub(super) struct SignatureRuntime {
    identity_ref: String,
    valid_until_ms: i64,
}

fn decode(record: &OperationRecord) -> Result<SignaturePlan, StructuredError> {
    if record.effect_class != EffectClass::Sign || record.adapter_kind != AdapterKind::Local {
        return Err(invalid_request("operation is not a local signature plan"));
    }
    let plan: SignaturePlan = serde_json::from_value(record.plan_snapshot.clone())
        .map_err(|_| invalid_request("signature plan is invalid"))?;
    if plan.kind != "evm_message_signature"
        || digest_hex(&record.plan_snapshot.to_string()) != record.plan_digest
    {
        return Err(invalid_request("signature plan integrity failed"));
    }
    Ok(plan)
}

impl Engine {
    pub async fn prepare_message_signature(
        &self,
        request: PrepareSignatureRequest,
    ) -> Result<OperationRecord, StructuredError> {
        // UUID claims cannot accidentally contain a supplied private key.
        if uuid::Uuid::parse_str(&request.request_id).is_err() || request.request_id.len() != 36 {
            return Err(invalid_request(
                "signature request_id must be a canonical UUID",
            ));
        }
        let _gate = self.inner.signature_gate.lock().await;
        let port = self.transactions()?;
        let identity = port.identity(&request.identity_ref).await?;
        let preview = port
            .preview_message(&request.identity_ref, &request.intent)
            .await?;
        if let Some(existing) = self
            .inner
            .store
            .get_by_request_id(&request.request_id)
            .await
            .map_err(storage_error)?
        {
            let original = decode(&existing)?;
            if original.sender != identity.address || original.preview != preview {
                return Err(StructuredError::new(
                    ErrorCode::RequestIdConflict,
                    "signature request id already belongs to a different reviewed message",
                ));
            }
            return Ok(existing);
        }
        let now = now_ms();
        let mut runtime = self.inner.signature_runtime.lock().await;
        runtime.retain(|_, item| item.valid_until_ms > now);
        if runtime.len() >= 128 {
            return Err(invalid_request(
                "prepared signature capacity reached; cancel unused plans",
            ));
        }
        let plan = SignaturePlan {
            kind: "evm_message_signature".into(),
            sender: identity.address,
            preview,
            valid_until_ms: now + 300_000,
        };
        let snapshot = serde_json::to_value(&plan)
            .map_err(|_| invalid_request("signature plan cannot be represented"))?;
        let digest = digest_hex(&snapshot.to_string());
        let claimed = self.inner.store.claim_and_create(ClaimRequest {
            now_ms: now, request_id: request.request_id, plan_digest: digest.clone(), plan_snapshot: snapshot,
            adapter_kind: AdapterKind::Local, effect_class: EffectClass::Sign, source_operation_id: None,
            first_entries: vec![NewEntry::new(now, TraceKind::PlanPrepared, json!({"digest":digest,"sender":plan.sender,"signing_digest":plan.preview.signing_digest,"executable_authorization":true}))],
        }).await.map_err(storage_error)?;
        if !claimed.existed {
            runtime.insert(
                claimed.record.id,
                SignatureRuntime {
                    identity_ref: request.identity_ref,
                    valid_until_ms: plan.valid_until_ms,
                },
            );
            self.publish(claimed.record.id, claimed.last_seq, claimed.record.state);
        }
        Ok(claimed.record)
    }

    async fn signature_record(&self, id: OperationId) -> Result<OperationRecord, StructuredError> {
        let record = self
            .inner
            .store
            .get_record(id)
            .await
            .map_err(storage_error)?
            .ok_or_else(|| invalid_request("signature operation was not found"))?;
        decode(&record)?;
        Ok(record)
    }

    async fn signature_transition(
        &self,
        record: &OperationRecord,
        transition: Transition,
        fields: RecordPatchFields,
    ) -> Result<OperationRecord, StructuredError> {
        let next = advance(record.state, transition)?;
        let committed = self
            .inner
            .store
            .commit_transition(
                record.id,
                record.state,
                next,
                fields,
                vec![NewEntry::new(
                    now_ms(),
                    TraceKind::StateChanged,
                    json!({"from":record.state,"to":next}),
                )],
            )
            .await
            .map_err(storage_error)?;
        if committed.applied {
            self.publish(record.id, committed.last_seq, next);
        }
        Ok(committed.record)
    }

    /// Returns a signature only after its result has been committed. Repeated
    /// confirmation reads the existing terminal result and never signs again.
    pub async fn execute_message_signature(
        &self,
        request: ExecuteSignatureRequest,
    ) -> Result<OperationRecord, StructuredError> {
        let _gate = self.inner.signature_gate.lock().await;
        let id = OperationId(request.operation_id);
        let record = self.signature_record(id).await?;
        if record.plan_digest != request.plan_digest || !request.confirmed {
            return Err(invalid_request(
                "explicit confirmation of the exact signature plan is required",
            ));
        }
        if record.state != OperationState::Prepared {
            return Ok(record);
        }
        let plan = decode(&record)?;
        let runtime = self
            .inner
            .signature_runtime
            .lock()
            .await
            .remove(&id)
            .ok_or_else(|| invalid_request("signature session expired; prepare a new plan"))?;
        if runtime.valid_until_ms <= now_ms() || plan.valid_until_ms <= now_ms() {
            return self
                .signature_transition(
                    &record,
                    Transition::CancelConfirmed,
                    RecordPatchFields::default(),
                )
                .await;
        }
        let started = self
            .signature_transition(&record, Transition::Start, RecordPatchFields::default())
            .await?;
        if started.state != OperationState::Running {
            return Ok(started);
        }
        let result = async {
            let port = self.transactions()?;
            if port.identity(&runtime.identity_ref).await?.address != plan.sender {
                return Err(invalid_request(
                    "session identity differs from the reviewed sender",
                ));
            }
            let signed = port
                .sign_message(&runtime.identity_ref, &plan.preview)
                .await?;
            if signed.preview != plan.preview
                || signed.recovered_address != plan.sender
                || signed.matches_expected != Some(true)
            {
                return Err(invalid_request(
                    "signature result differs from the reviewed message or sender",
                ));
            }
            serde_json::to_string(&SignatureOutput::from(signed))
                .map_err(|_| invalid_request("signature result cannot be represented"))
        }
        .await;
        match result {
            Ok(value) => {
                let result = ReadResult {
                    kind: ReadKind::Signature,
                    raw_size: value.len() as u64,
                    value,
                    artifact: None,
                };
                self.signature_transition(
                    &started,
                    Transition::Succeed,
                    RecordPatchFields {
                        result: Some(result),
                        ..Default::default()
                    },
                )
                .await
            }
            Err(error) => {
                self.signature_transition(
                    &started,
                    Transition::Fail,
                    RecordPatchFields {
                        error: Some(error),
                        ..Default::default()
                    },
                )
                .await
            }
        }
    }

    pub(super) async fn cancel_signature(
        &self,
        id: OperationId,
    ) -> Result<CancelOutcome, StructuredError> {
        // This gate is shared with execution: an authorized completed result
        // wins; cancellation can never falsely report a produced signature gone.
        let _gate = self.inner.signature_gate.lock().await;
        let record = self.signature_record(id).await?;
        if record.state == OperationState::Prepared {
            let cancelled = self
                .signature_transition(
                    &record,
                    Transition::CancelConfirmed,
                    RecordPatchFields::default(),
                )
                .await?;
            self.inner.signature_runtime.lock().await.remove(&id);
            Ok(CancelOutcome::Applied(cancelled))
        } else if record.state.is_terminal() {
            Ok(CancelOutcome::AlreadyTerminal(record))
        } else {
            Ok(CancelOutcome::TooLate(record))
        }
    }
}
