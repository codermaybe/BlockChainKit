//! Console orchestration through existing connection, chain, record and artifact ports.
use super::{Engine, now_ms, storage_error};
use crate::{
    domain::{
        connection::{ConnectionFamily, ConnectionProfile, canonical_profile},
        error::{ErrorCode, StructuredError, invalid_request},
        operation::{
            AdapterKind, ArtifactRef, EffectClass, OperationId, OperationRecord, OperationState,
            ReadKind, ReadResult, Transition,
        },
        plan::{digest_hex, normalize_network},
        rpc_console::{
            DescribeRpcConsoleRequest, RpcConsolePlan, RpcConsoleResult, StartRpcConsoleRequest,
            advance_console, describe,
        },
        trace::TraceKind,
    },
    ports::{
        chain::{ChainAdapterConfig, ChainCallError, RawResponse, structured_error},
        records::{ClaimRequest, NewEntry, RecordPatchFields},
    },
};
use serde_json::{Value, json};
use std::{
    future::Future,
    time::{Duration, Instant},
};
use tokio::sync::watch;

impl Engine {
    pub async fn start_dev_node_action(
        &self,
        request: crate::domain::rpc_console::StartDevNodeRequest,
    ) -> Result<OperationRecord, StructuredError> {
        if !request.confirmed {
            return Err(invalid_request(
                "Click the labelled development action to authorize this request",
            ));
        }
        crate::adapters::rpc_console_tools::validate_dev_connection(
            &request.endpoint,
            &request.expected_network,
        )?;
        let description = crate::adapters::rpc_console_tools::dev_node_request(request.action)?;
        self.start_rpc_console(StartRpcConsoleRequest {
            request_id: request.request_id,
            endpoint: request.endpoint,
            credential_ref: None,
            expected_network: request.expected_network,
            method: description.method,
            params_json: description.params_json,
            confirmed: true,
        })
        .await
    }

    /// Session-local references to durable records; returning here never executes them.
    pub async fn recent_rpc_console(&self) -> Result<Vec<OperationRecord>, StructuredError> {
        let ids = self.inner.console_recent.lock().await.clone();
        let mut records = Vec::new();
        for id in ids {
            if let Some(record) = self.get_operation(id).await? {
                records.push(record);
            }
        }
        Ok(records)
    }
    async fn remember_console(&self, id: OperationId) {
        let mut recent = self.inner.console_recent.lock().await;
        recent.retain(|existing| *existing != id);
        recent.insert(0, id);
        recent.truncate(15);
    }

    pub async fn start_rpc_console(
        &self,
        request: StartRpcConsoleRequest,
    ) -> Result<OperationRecord, StructuredError> {
        let request_id = request.request_id.trim();
        if request_id.is_empty() || request_id.len() > 128 {
            return Err(invalid_request("request_id must be 1..=128 characters"));
        }
        let description = describe(DescribeRpcConsoleRequest {
            method: request.method,
            params_json: request.params_json,
        })?;
        if description.requires_confirmation && !request.confirmed {
            return Err(invalid_request(
                "This RPC method may change node state; explicit confirmation of the exact request is required",
            ));
        }
        let profile = canonical_profile(&ConnectionProfile {
            family: ConnectionFamily::EvmRpc,
            endpoint: request.endpoint,
        })?;
        let plan = RpcConsolePlan {
            kind: "rpc_console".into(),
            endpoint: profile.endpoint.clone(),
            expected_network: normalize_network(&request.expected_network)?,
            request: description,
        };
        let snapshot = serde_json::to_value(&plan)
            .map_err(|_| invalid_request("Console plan cannot be represented"))?;
        let digest = digest_hex(&snapshot.to_string());
        if let Some(existing) = self
            .inner
            .store
            .get_by_request_id(request_id)
            .await
            .map_err(storage_error)?
        {
            let existing = console_existing(existing, &digest)?;
            self.remember_console(existing.id).await;
            return Ok(existing);
        }
        let endpoint = self
            .connection_endpoint(
                ConnectionFamily::EvmRpc,
                &profile.endpoint,
                request.credential_ref.as_deref(),
            )
            .await?;
        if super::preparations::public_input_conflicts(
            &json!({"plan":snapshot,"request_id":request_id}),
            &endpoint.redactions,
            0,
        ) {
            return Err(invalid_request(
                "Console request conflicts with connection credential material",
            ));
        }
        let permit = self
            .inner
            .execution_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| {
                StructuredError::new(
                    ErrorCode::Unsupported,
                    "Concurrent operation capacity has been reached",
                )
            })?;
        let now = now_ms();
        let claimed = self.inner.store.claim_and_create(ClaimRequest {
            now_ms: now, request_id: request_id.into(), plan_digest: digest.clone(), plan_snapshot: snapshot,
            adapter_kind: AdapterKind::JsonRpc, effect_class: plan.request.effect_class, source_operation_id: None,
            first_entries: vec![
                NewEntry::new(now, TraceKind::PlanPrepared, json!({"digest":digest,"endpoint":endpoint.display,"method":plan.request.method,"effect_class":plan.request.effect_class,"confirmed":request.confirmed})),
                NewEntry::new(now, TraceKind::RequestClaimed, json!({"request_id":request_id})),
            ],
        }).await.map_err(storage_error)?;
        if claimed.existed {
            let existing = console_existing(claimed.record, &digest)?;
            self.remember_console(existing.id).await;
            return Ok(existing);
        }
        self.remember_console(claimed.record.id).await;
        let op = claimed.record.id;
        let adapter = ChainAdapterConfig::JsonRpc {
            endpoint: endpoint.raw,
            redactions: endpoint.redactions,
        };
        let (sender, receiver) = watch::channel(false);
        self.inner.cancels.lock().await.insert(op, sender);
        self.publish(op, claimed.last_seq, claimed.record.state);
        let engine = self.clone();
        self.register_job(tokio::spawn(async move {
            let _permit = permit;
            let _ = engine.execute_console(op, plan, adapter, receiver).await;
            engine.inner.cancels.lock().await.remove(&op);
        }))
        .await;
        Ok(claimed.record)
    }

    async fn console_transition(
        &self,
        op: OperationId,
        from: OperationState,
        transition: Transition,
        fields: RecordPatchFields,
        mut entries: Vec<NewEntry>,
    ) -> Result<bool, StructuredError> {
        let to = advance_console(from, transition)?;
        entries.push(NewEntry::new(
            now_ms(),
            TraceKind::StateChanged,
            json!({"from":from.as_str(),"to":to.as_str()}),
        ));
        let receipt = self
            .inner
            .store
            .commit_transition(op, from, to, fields, entries)
            .await
            .map_err(storage_error)?;
        if receipt.applied {
            self.publish(op, receipt.last_seq, to);
        }
        Ok(receipt.applied)
    }

    async fn console_evidence(
        &self,
        op: OperationId,
        stage: &str,
        raw: &RawResponse,
    ) -> Result<Option<ArtifactRef>, StructuredError> {
        let artifact = if raw.body.len() as u64 > self.config.large_result_bytes {
            Some(
                self.inner
                    .store
                    .store_artifact(
                        op,
                        "rpc_console_response".into(),
                        raw.body.as_bytes().to_vec(),
                    )
                    .await
                    .map_err(storage_error)?,
            )
        } else {
            None
        };
        let mut entries = vec![NewEntry::new(
            now_ms(),
            TraceKind::RpcResponse,
            json!({
                "stage":stage,"size":raw.size,"decoded_form":raw.decoded_form,"artifact":artifact,
                "body":artifact.is_none().then_some(&raw.body),"preview":raw.body.chars().take(512).collect::<String>(),
            }),
        )];
        if let Some(artifact) = &artifact {
            entries.push(NewEntry::new(
                now_ms(),
                TraceKind::ArtifactStored,
                json!(artifact),
            ));
        }
        let receipt = self
            .inner
            .store
            .append_entries(op, entries)
            .await
            .map_err(storage_error)?;
        self.publish(op, receipt.last_seq, receipt.record.state);
        Ok(artifact)
    }

    async fn console_failure(
        &self,
        op: OperationId,
        error: ChainCallError,
        dispatched_effect: bool,
        elapsed_ms: u64,
    ) -> Result<(), StructuredError> {
        let raw = match &error {
            ChainCallError::Rpc { raw, .. } => raw.clone(),
            ChainCallError::Malformed { raw, .. } => Some(raw.clone()),
            ChainCallError::Transport { note, .. } => Some(note.clone()),
            _ => None,
        };
        let mut artifact = None;
        if let Some(body) = &raw {
            artifact = self
                .console_evidence(
                    op,
                    "error",
                    &RawResponse {
                        body: body.clone(),
                        size: body.len() as u64,
                        decoded_form: true,
                    },
                )
                .await?;
        }
        let structured = structured_error(&error);
        let value = RpcConsoleResult {
            elapsed_ms,
            response_bytes: raw.as_ref().map_or(0, |s| s.len() as u64),
            response_json: if artifact.is_none() {
                raw.clone()
            } else {
                None
            },
            response_preview: raw.as_deref().unwrap_or("").chars().take(512).collect(),
            decoded_form: true,
        };
        let fields = RecordPatchFields {
            error: Some(structured.clone()),
            result: Some(ReadResult {
                kind: ReadKind::RpcRead,
                value: serde_json::to_string(&value)
                    .map_err(|_| invalid_request("Console result cannot be represented"))?,
                raw_size: value.response_bytes,
                artifact,
            }),
            ..RecordPatchFields::default()
        };
        let entries = vec![NewEntry::new(
            now_ms(),
            TraceKind::RpcError,
            json!({"error":structured,"elapsed_ms":elapsed_ms,"outcome_uncertain":dispatched_effect}),
        )];
        if dispatched_effect {
            self.console_transition(
                op,
                OperationState::Broadcasting,
                Transition::Unknown,
                fields,
                entries,
            )
            .await?;
        } else {
            self.finite_transition(op, Transition::Fail, fields, entries)
                .await?;
        }
        Ok(())
    }

    async fn execute_console(
        &self,
        op: OperationId,
        plan: RpcConsolePlan,
        adapter: ChainAdapterConfig,
        mut cancel: watch::Receiver<bool>,
    ) -> Result<(), StructuredError> {
        if !self
            .finite_transition(op, Transition::Start, RecordPatchFields::default(), vec![])
            .await?
        {
            return Ok(());
        }
        let chain = match self.inner.chain_factory.create(
            adapter,
            self.config.read_timeout,
            self.config.max_response_bytes,
        ) {
            Ok(chain) => chain,
            Err(error) => return self.console_failure(op, error, false, 0).await,
        };
        self.inner
            .store
            .append_entries(
                op,
                vec![NewEntry::new(
                    now_ms(),
                    TraceKind::RpcRequest,
                    json!({"stage":"identity","method":"eth_chainId","params":[]}),
                )],
            )
            .await
            .map_err(storage_error)?;
        let started = Instant::now();
        let observation = match console_wait(
            chain.probe_identity(),
            &mut cancel,
            self.config.read_timeout,
            self.config.cancel_grace,
        )
        .await
        {
            Some(Ok(value)) => value,
            Some(Err(error)) => {
                return self
                    .console_failure(op, error, false, elapsed(started))
                    .await;
            }
            None => {
                self.finite_transition(
                    op,
                    Transition::CancelConfirmed,
                    RecordPatchFields::default(),
                    vec![],
                )
                .await?;
                return Ok(());
            }
        };
        self.console_evidence(op, "identity", &observation.raw)
            .await?;
        if observation.chain_id != plan.expected_network {
            self.finite_transition(op, Transition::Fail, RecordPatchFields {
                observed_chain_id:Some(observation.chain_id.clone()),
                error:Some(StructuredError::new(ErrorCode::IdentityMismatch, "Observed network differs from the selected network").with_detail(json!({"expected":plan.expected_network,"observed":observation.chain_id}))),
                ..RecordPatchFields::default()
            }, vec![]).await?;
            return Ok(());
        }
        let params: Value = serde_json::from_str(&plan.request.params_json)
            .map_err(|_| invalid_request("Stored Console parameters cannot be decoded"))?;
        let request_entry = NewEntry::new(
            now_ms(),
            TraceKind::RpcRequest,
            json!({"stage":"console","method":plan.request.method,"params":params}),
        );
        let has_effect = plan.request.effect_class != EffectClass::Read;
        if has_effect {
            if !self.console_transition(op, OperationState::Running, Transition::BeginBroadcast,
                RecordPatchFields { observed_chain_id:Some(observation.chain_id.clone()), ..RecordPatchFields::default() },
                vec![NewEntry::new(now_ms(), TraceKind::BroadcastIntent, json!({"method":plan.request.method,"effect_class":plan.request.effect_class})),request_entry]).await? {
                // A cancellation can win between the identity response and dispatch.
                if self.get_operation(op).await?.is_some_and(|r| r.state == OperationState::CancelRequested) {
                    self.finite_transition(op, Transition::CancelConfirmed, RecordPatchFields::default(), vec![]).await?;
                }
                return Ok(());
            }
        } else {
            if *cancel.borrow() {
                self.finite_transition(
                    op,
                    Transition::CancelConfirmed,
                    RecordPatchFields::default(),
                    vec![],
                )
                .await?;
                return Ok(());
            }
            self.inner
                .store
                .append_entries(op, vec![request_entry])
                .await
                .map_err(storage_error)?;
        }
        let started = Instant::now();
        let result = if has_effect {
            Some(
                timed(
                    chain.console_call(&plan.request.method, params),
                    self.config.read_timeout,
                )
                .await,
            )
        } else {
            console_wait(
                chain.console_call(&plan.request.method, params),
                &mut cancel,
                self.config.read_timeout,
                self.config.cancel_grace,
            )
            .await
        };
        let raw = match result {
            Some(Ok(value)) => value.raw,
            Some(Err(error)) => {
                return self
                    .console_failure(op, error, has_effect, elapsed(started))
                    .await;
            }
            None => {
                self.finite_transition(
                    op,
                    Transition::CancelConfirmed,
                    RecordPatchFields::default(),
                    vec![],
                )
                .await?;
                return Ok(());
            }
        };
        let duration = elapsed(started);
        let artifact = self.console_evidence(op, "console", &raw).await?;
        let pretty = if artifact.is_none() {
            Some(
                serde_json::from_str::<Value>(&raw.body)
                    .and_then(|value| serde_json::to_string_pretty(&value))
                    .unwrap_or_else(|_| raw.body.clone()),
            )
        } else {
            None
        };
        let result = RpcConsoleResult {
            elapsed_ms: duration,
            response_bytes: raw.size,
            response_json: pretty,
            response_preview: raw.body.chars().take(512).collect(),
            decoded_form: raw.decoded_form,
        };
        let fields = RecordPatchFields {
            observed_chain_id: Some(observation.chain_id),
            result: Some(ReadResult {
                kind: ReadKind::RpcRead,
                value: serde_json::to_string(&result)
                    .map_err(|_| invalid_request("Console result cannot be represented"))?,
                raw_size: raw.size,
                artifact,
            }),
            ..RecordPatchFields::default()
        };
        let entries = vec![NewEntry::new(
            now_ms(),
            TraceKind::Checkpoint,
            json!({"elapsed_ms":duration}),
        )];
        if has_effect {
            self.console_transition(
                op,
                OperationState::Broadcasting,
                Transition::Succeed,
                fields,
                entries,
            )
            .await?;
        } else {
            self.finite_transition(op, Transition::Succeed, fields, entries)
                .await?;
        }
        Ok(())
    }
}

fn console_existing(
    record: OperationRecord,
    digest: &str,
) -> Result<OperationRecord, StructuredError> {
    if record.plan_digest != digest {
        return Err(StructuredError::new(
            ErrorCode::RequestIdConflict,
            "Request id was already used for different Console inputs",
        ));
    }
    Ok(record)
}
fn elapsed(start: Instant) -> u64 {
    start.elapsed().as_millis().min(u64::MAX as u128) as u64
}
async fn timed<T>(
    work: impl Future<Output = Result<T, ChainCallError>>,
    timeout: Duration,
) -> Result<T, ChainCallError> {
    tokio::time::timeout(timeout, work)
        .await
        .unwrap_or_else(|_| {
            Err(ChainCallError::Timeout {
                after_ms: timeout.as_millis() as u64,
            })
        })
}
async fn console_wait<T>(
    work: impl Future<Output = Result<T, ChainCallError>>,
    cancel: &mut watch::Receiver<bool>,
    timeout: Duration,
    grace: Duration,
) -> Option<Result<T, ChainCallError>> {
    if *cancel.borrow() {
        return None;
    }
    let work = timed(work, timeout);
    tokio::pin!(work);
    tokio::select! {
        biased;
        result = &mut work => Some(result),
        _ = cancel.changed() => tokio::time::timeout(grace,work).await.ok(),
    }
}
