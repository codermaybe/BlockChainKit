//! One-shot inspection reuses Solana identity, evidence and finite transitions.
use super::{Engine, now_ms, storage_error};
use crate::{
    domain::{
        connection::{ConnectionFamily, ConnectionProfile, canonical_profile},
        error::{ErrorCode, StructuredError, invalid_request},
        operation::{
            AdapterKind, EffectClass, OperationId, OperationRecord, ReadKind, ReadResult,
            Transition,
        },
        plan::digest_hex,
        solana::base58_32,
        solana_inspection::{
            SolanaInspectionPlan, SolanaInspectionQuery, StartSolanaInspectionRequest,
        },
        trace::TraceKind,
    },
    ports::{
        chain::structured_error,
        records::{ClaimRequest, NewEntry, RecordPatchFields},
        solana::{SolanaCall, SolanaConnection, SolanaPort, SolanaValue},
    },
};
use serde_json::json;
use std::sync::Arc;
use tokio::sync::watch;

impl Engine {
    pub async fn start_solana_inspection(
        self: &Arc<Self>,
        request: StartSolanaInspectionRequest,
    ) -> Result<OperationRecord, StructuredError> {
        if request.request_id.trim().is_empty() || request.request_id.len() > 128 {
            return Err(invalid_request("request id must contain 1..=128 bytes"));
        }
        let profile = canonical_profile(&ConnectionProfile {
            family: ConnectionFamily::SolanaRpc,
            endpoint: request.endpoint.clone(),
        })?;
        let plan = SolanaInspectionPlan {
            kind: "solana_inspection".into(),
            endpoint: profile.endpoint,
            expected_genesis_hash: base58_32(&request.expected_genesis_hash)?,
            query: request.query.validated()?,
        };
        let snapshot = serde_json::to_value(&plan)
            .map_err(|_| invalid_request("cannot serialize Solana inspection"))?;
        let digest = digest_hex(
            &serde_json::to_string(&snapshot)
                .map_err(|_| invalid_request("cannot serialize Solana inspection"))?,
        );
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
                    "request id belongs to another plan",
                ));
            }
            return Ok(existing);
        }
        let prepared = self
            .connection_endpoint(ConnectionFamily::SolanaRpc, &request.endpoint, None)
            .await?;
        if super::preparations::public_input_conflicts(&snapshot, &prepared.redactions, 0)
            || prepared
                .redactions
                .iter()
                .any(|key| !key.is_empty() && request.request_id.contains(key))
        {
            return Err(invalid_request(
                "public inspection conflicts with connection credential",
            ));
        }
        let claimed = self
            .inner
            .store
            .claim_and_create(ClaimRequest {
                request_id: request.request_id,
                plan_digest: digest.clone(),
                plan_snapshot: snapshot,
                adapter_kind: AdapterKind::Solana,
                effect_class: EffectClass::Read,
                now_ms: now_ms(),
                source_operation_id: None,
                first_entries: vec![NewEntry::new(
                    now_ms(),
                    TraceKind::PlanPrepared,
                    json!({"kind":"solana_inspection","plan_digest":digest}),
                )],
            })
            .await
            .map_err(storage_error)?;
        if claimed.record.plan_digest != digest {
            return Err(StructuredError::new(
                ErrorCode::RequestIdConflict,
                "request id belongs to another plan",
            ));
        }
        if claimed.existed {
            return Ok(claimed.record);
        }
        let op = claimed.record.id;
        self.publish(op, claimed.last_seq, claimed.record.state);
        let reservation = self.inner.execution_slots.clone().try_acquire_owned().ok();
        if reservation.is_none() || self.inner.solana.is_none() {
            self.finite_transition(op, Transition::Start, RecordPatchFields::default(), vec![])
                .await?;
            self.finite_transition(
                op,
                Transition::Fail,
                RecordPatchFields {
                    error: Some(StructuredError::new(
                        ErrorCode::Unsupported,
                        "Solana adapter unavailable or execution capacity exceeded",
                    )),
                    ..Default::default()
                },
                vec![],
            )
            .await?;
            return self
                .get_operation(op)
                .await?
                .ok_or_else(|| invalid_request("inspection disappeared"));
        }
        let (sender, mut cancel) = watch::channel(false);
        self.inner.cancels.lock().await.insert(op, sender);
        let engine = self.clone();
        self.register_job(tokio::spawn(async move {
            let _reservation = reservation;
            let outcome = engine
                .run_solana_inspection(
                    op,
                    &plan,
                    SolanaConnection {
                        endpoint: prepared.raw,
                        redactions: prepared.redactions,
                    },
                    &mut cancel,
                )
                .await;
            engine.inner.cancels.lock().await.remove(&op);
            if let Err(error) = outcome {
                let _ = engine
                    .finite_transition(
                        op,
                        Transition::Fail,
                        RecordPatchFields {
                            error: Some(error),
                            ..Default::default()
                        },
                        vec![],
                    )
                    .await;
            }
        }))
        .await;
        Ok(claimed.record)
    }

    async fn run_solana_inspection(
        &self,
        op: OperationId,
        plan: &SolanaInspectionPlan,
        connection: SolanaConnection,
        cancel: &mut watch::Receiver<bool>,
    ) -> Result<(), StructuredError> {
        if !self
            .finite_transition(op, Transition::Start, RecordPatchFields::default(), vec![])
            .await?
        {
            return Ok(());
        }
        let port = self
            .inner
            .solana
            .as_ref()
            .ok_or_else(|| invalid_request("Solana adapter unavailable"))?
            .create(
                connection,
                self.config.read_timeout,
                self.config.max_response_bytes,
            )
            .map_err(|error| structured_error(&error))?;
        let work = self.solana_inspection_work(op, plan, port.as_ref());
        tokio::pin!(work);
        let result = tokio::select! { biased; value=&mut work => Some(value), _=cancel.changed() => tokio::time::timeout(self.config.cancel_grace, &mut work).await.ok() };
        let (transition, fields) = match result {
            Some(Ok(result)) => (
                Transition::Succeed,
                RecordPatchFields {
                    result: Some(result),
                    ..Default::default()
                },
            ),
            None
            | Some(Err(StructuredError {
                code: ErrorCode::InvalidTransition,
                ..
            })) => (Transition::CancelConfirmed, RecordPatchFields::default()),
            Some(Err(error)) => (
                Transition::Fail,
                RecordPatchFields {
                    error: Some(error),
                    ..Default::default()
                },
            ),
        };
        self.finite_transition(op, transition, fields, vec![])
            .await?;
        Ok(())
    }

    async fn solana_inspection_work(
        &self,
        op: OperationId,
        plan: &SolanaInspectionPlan,
        port: &dyn SolanaPort,
    ) -> Result<ReadResult, StructuredError> {
        let (SolanaValue::Genesis(genesis), _, _) =
            self.solana_rpc(op, port, SolanaCall::Genesis).await?
        else {
            return Err(invalid_request("Solana port returned no genesis"));
        };
        let matches = genesis == plan.expected_genesis_hash;
        let receipt = self.inner.store.append_entries(op, vec![NewEntry::new(now_ms(), TraceKind::IdentityProbed, json!({"protocol_family":"solana","observed_genesis_hash":genesis,"expected_genesis_hash":plan.expected_genesis_hash,"matches":matches}))]).await.map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        if !matches {
            return Err(StructuredError::new(
                ErrorCode::IdentityMismatch,
                "observed Solana genesis differs from the selected network",
            ));
        }
        let mut status = None;
        let call = match &plan.query {
            SolanaInspectionQuery::Account { pubkey } => SolanaCall::InspectAccount {
                pubkey: pubkey.clone(),
            },
            SolanaInspectionQuery::Transaction { signature } => {
                let (SolanaValue::Inspection(value), _, _) = self
                    .solana_rpc(
                        op,
                        port,
                        SolanaCall::SignatureStatus {
                            signature: signature.clone(),
                        },
                    )
                    .await?
                else {
                    return Err(invalid_request("missing signature status"));
                };
                status = Some(value);
                SolanaCall::InspectTransaction {
                    signature: signature.clone(),
                }
            }
        };
        let (SolanaValue::Inspection(mut value), size, artifact) =
            self.solana_rpc(op, port, call).await?
        else {
            return Err(invalid_request("missing Solana inspection result"));
        };
        value["genesis_hash"] = json!(genesis);
        if let Some(status) = status {
            value["status"] = status;
        }
        Ok(ReadResult {
            kind: ReadKind::Solana,
            value: value.to_string(),
            raw_size: size,
            artifact,
        })
    }
}
