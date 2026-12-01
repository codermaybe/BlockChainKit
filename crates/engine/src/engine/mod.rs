//! The engine: sole authority for state transitions, idempotency,
//! cancellation, recovery, and diagnostic evidence. It reaches the outside
//! world only through the ports (code-constraints §2, §3).

mod abi_directory;
mod artifacts;
mod batches;
mod connections;
mod executor;
mod explorer;
mod finite;
mod observations;
mod pending;
mod preparations;
mod read_batches;
mod rpc_console;
mod signatures;
mod solana_inspection;
mod transaction_debug;
mod transaction_rescue;
mod transaction_trace;
mod writes;
mod debug_simulation;
mod power_tools;

use std::collections::HashMap;
use std::time::Duration;

pub use artifacts::{ArtifactEncoding, ArtifactPage};

use serde_json::json;
use tokio::sync::{Mutex, Semaphore, broadcast, watch};

use crate::domain::error::{ErrorCode, StructuredError, error};
use crate::domain::operation::{
    AdapterKind, EffectClass, OperationId, OperationRecord, OperationState, Transition, advance,
};
use crate::domain::plan::{
    PreparedPlan, RawAdapterSpec, RawMethod, Scenario, digest_hex, plan_value,
};
use crate::domain::trace::{TraceKind, TracePage};
use crate::ports::chain::{ChainAdapterConfig, ChainFactory};
use crate::ports::credentials::{CredentialError, CredentialVault};
use crate::ports::records::{ClaimRequest, NewEntry, RecordPatchFields, RecordsPort, StorageError};

/// Bounds for engine-owned queues, pages, and timeouts. Every value is
/// explicit; nothing may grow unbounded (code-constraints §3).
#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub read_timeout: Duration,
    /// After a cancel is requested, the in-flight request gets this bounded
    /// final window to report a decided outcome (a decided result wins and
    /// the race is journalled). Beyond it the read is abandoned as
    /// Cancelled. Must stay well below `read_timeout`.
    pub cancel_grace: Duration,
    /// Raw responses larger than this become Managed Artifacts.
    pub large_result_bytes: u64,
    /// Maximum HTTP response bytes accepted from a remote node before JSON
    /// decoding. This is independent of the lower artifact threshold.
    pub max_response_bytes: u64,
    /// Maximum number of external reads executing at once. Operations above
    /// the limit fail deterministically instead of creating an unbounded task
    /// backlog.
    pub max_concurrent_operations: usize,
    pub trace_page_max: u32,
    pub list_page_max: u32,
    pub event_capacity: usize,
}

impl EngineConfig {
    /// Defaults for the prototype; tests override for determinism.
    pub fn prototype() -> Self {
        Self {
            read_timeout: Duration::from_secs(10),
            cancel_grace: Duration::from_millis(500),
            large_result_bytes: 4096,
            max_response_bytes: 1_048_576,
            max_concurrent_operations: 16,
            trace_page_max: 500,
            list_page_max: 200,
            event_capacity: 256,
        }
    }
}

/// Notification published after every committed journal write. Events are
/// bounded, lossy notifications; the durable journal is authoritative and
/// clients rebuild from snapshots + sequence cursors after any loss.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineEvent {
    pub operation: OperationId,
    pub seq: i64,
    pub state: OperationState,
}

/// Outcome of a cancellation request (phase-01 §6: cancel is a request, not
/// a guarantee).
#[derive(Debug, Clone, PartialEq)]
pub enum CancelOutcome {
    TooLate(OperationRecord),
    /// The record moved to `Cancelled` (was Prepared) or `CancelRequested`
    /// (was Running).
    Applied(OperationRecord),
    AlreadyRequested(OperationRecord),
    /// The record already held a definite terminal outcome; the race is
    /// journalled, the outcome stands.
    AlreadyTerminal(OperationRecord),
}

/// Validated-by-the-engine start request. Validation happens here, not in
/// the transport layer.
pub struct StartRequest {
    pub request_id: String,
    pub adapter: RawAdapterSpec,
    pub method: RawMethod,
    pub expected_network: Option<String>,
    /// Retry link: the Operation this one deliberately replaces. Retries are
    /// always new Operations; nothing is resumed.
    pub source_operation_id: Option<OperationId>,
}

#[derive(Default)]
pub struct ExternalServices {
    pub abi_files: Option<Arc<dyn crate::ports::abi_files::AbiFilesPort>>,
    pub transactions: Option<Arc<dyn crate::ports::transactions::TransactionPort>>,
    pub explorer: Option<Arc<dyn crate::ports::explorer::ExplorerPort>>,
    pub solana: Option<Arc<dyn crate::ports::solana::SolanaFactory>>,
}

struct Inner {
    console_recent: Mutex<Vec<OperationId>>,
    signature_runtime: Mutex<HashMap<OperationId, signatures::SignatureRuntime>>,
    signature_gate: Mutex<()>,
    power_tools: Arc<crate::adapters::power_tools::PowerToolsState>,
    power_tools_gate: Mutex<()>,
    abi_files: Option<Arc<dyn crate::ports::abi_files::AbiFilesPort>>,
    abi_file_slots: Arc<Semaphore>,
    abi_directory: Mutex<abi_directory::DirectoryState>,
    store: Arc<dyn RecordsPort>,
    chain_factory: Arc<dyn ChainFactory>,
    credentials: Arc<dyn CredentialVault>,
    connection_bindings: Mutex<
        HashMap<(crate::domain::connection::ConnectionFamily, String), connections::SessionBinding>,
    >,
    connection_revision: std::sync::atomic::AtomicU64,
    execution_slots: Arc<Semaphore>,
    artifact_read_slots: Arc<Semaphore>,
    events: broadcast::Sender<EngineEvent>,
    cancels: Mutex<HashMap<OperationId, watch::Sender<bool>>>,
    jobs: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    transactions: Option<Arc<dyn crate::ports::transactions::TransactionPort>>,
    explorer: Option<Arc<dyn crate::ports::explorer::ExplorerPort>>,
    solana: Option<Arc<dyn crate::ports::solana::SolanaFactory>>,
    write_runtime: Mutex<HashMap<OperationId, writes::WriteRuntime>>,
    write_gate: Mutex<()>,
    observation_gate: Mutex<()>,
    write_preparation_gate: Mutex<()>,
    write_authorization_gate: Mutex<()>,
    reconciliations: std::sync::Mutex<std::collections::HashSet<OperationId>>,
    prepared_write_slots: Arc<Semaphore>,
}

use std::sync::Arc;

#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
    pub config: EngineConfig,
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Public wrapper so the Tauri shell can map storage startup failures
/// (Locked, SchemaTooNew, ...) into structured DTOs without touching ports.
pub fn storage_error(err: StorageError) -> StructuredError {
    if matches!(err, StorageError::NonceConflict) {
        return StructuredError::new(
            ErrorCode::NonceConflict,
            "sender nonce already belongs to another submitted operation; reconcile that operation before preparing another write",
        );
    }
    let kind = match &err {
        StorageError::Locked => "locked",
        StorageError::NonceConflict => "nonce_conflict",
        StorageError::Corrupt { .. } => "corrupt",
        StorageError::SchemaTooNew { .. } => "schema_too_new",
        StorageError::Sqlite { .. } => "sqlite",
        StorageError::Io { .. } => "io",
        StorageError::InvalidData { .. } => "invalid_data",
    };
    StructuredError::new(ErrorCode::Storage, "persistence layer failed")
        .with_detail(json!({ "kind": kind }))
        .with_source("storage", err.to_string())
}

fn credential_error(err: CredentialError) -> StructuredError {
    let kind = match err {
        CredentialError::Empty => "empty",
        CredentialError::TooLarge => "too_large",
        CredentialError::Capacity => "capacity",
        CredentialError::Unknown => "unknown_or_expired",
    };
    error(
        ErrorCode::InvalidRequest,
        "connection credential could not be used",
        json!({ "kind": kind }),
    )
}

impl Engine {
    /// Open the engine, running startup recovery: every non-terminal record
    /// becomes `Interrupted`. Safe work is never resumed automatically
    /// (phase-01 §2; ADR-0003 semantics for reads in this phase).
    pub async fn open(
        store: Arc<dyn RecordsPort>,
        chain_factory: Arc<dyn ChainFactory>,
        credentials: Arc<dyn CredentialVault>,
        config: EngineConfig,
    ) -> Result<Arc<Engine>, StructuredError> {
        Self::open_with_transactions(store, chain_factory, credentials, None, config).await
    }

    pub async fn open_with_transactions(
        store: Arc<dyn RecordsPort>,
        chain_factory: Arc<dyn ChainFactory>,
        credentials: Arc<dyn CredentialVault>,
        transactions: Option<Arc<dyn crate::ports::transactions::TransactionPort>>,
        config: EngineConfig,
    ) -> Result<Arc<Engine>, StructuredError> {
        Self::open_with_services(
            store,
            chain_factory,
            credentials,
            ExternalServices {
                abi_files: None,
                transactions,
                explorer: None,
                solana: None,
            },
            config,
        )
        .await
    }
    pub async fn open_with_services(
        store: Arc<dyn RecordsPort>,
        chain_factory: Arc<dyn ChainFactory>,
        credentials: Arc<dyn CredentialVault>,
        services: ExternalServices,
        config: EngineConfig,
    ) -> Result<Arc<Engine>, StructuredError> {
        let recovery_candidates = store.nonterminal_records().await.map_err(storage_error)?;
        for record in recovery_candidates {
            let transition = if matches!(
                record.state,
                OperationState::Broadcasting | OperationState::Submitted
            ) {
                Transition::Unknown
            } else {
                Transition::Interrupt
            };
            let target = if crate::domain::observation::is_observation(&record)
                || crate::domain::pending::is_pending(&record)
            {
                crate::domain::observation::advance_observation(record.state, transition)?
            } else if crate::domain::rpc_console::is_rpc_console(&record) {
                crate::domain::rpc_console::advance_console(record.state, transition)?
            } else if crate::domain::batch::is_write_batch(&record) {
                crate::domain::batch::advance_batch(record.state, transition)?
            } else if record.effect_class == EffectClass::Broadcast {
                crate::domain::operation::advance_write(record.state, transition)?
            } else {
                advance(record.state, transition)?
            };
            let now = now_ms();
            let receipt = store
                .commit_transition(
                    record.id,
                    record.state,
                    target,
                    RecordPatchFields {
                        result: if crate::domain::pending::is_pending(&record) {
                            pending::recovery_checkpoint(store.as_ref(), &record).await?
                        } else {
                            observations::recovery_checkpoint(store.as_ref(), &record).await?
                        },
                        ..RecordPatchFields::default()
                    },
                    vec![
                        NewEntry::new(
                            now,
                            TraceKind::RecoveryInterrupted,
                            json!({ "previous_state": record.state.as_str() }),
                        ),
                        NewEntry::new(
                            now,
                            TraceKind::StateChanged,
                            json!({ "from": record.state.as_str(), "to": target.as_str() }),
                        ),
                    ],
                )
                .await
                .map_err(storage_error)?;
            if !receipt.applied {
                return Err(error(
                    ErrorCode::Storage,
                    "startup recovery lost an unexpected state guard",
                    json!({ "operation_id": record.id.0 }),
                ));
            }
        }
        let (events, _) = broadcast::channel(config.event_capacity.max(4));
        Ok(Arc::new(Engine {
            inner: Arc::new(Inner {
                console_recent: Mutex::new(Vec::new()),
                signature_runtime: Mutex::new(HashMap::new()),
                signature_gate: Mutex::new(()),
                power_tools: Arc::new(crate::adapters::power_tools::PowerToolsState::default()),
                power_tools_gate: Mutex::new(()),
                abi_files: services.abi_files,
                abi_file_slots: Arc::new(Semaphore::new(2)),
                abi_directory: Mutex::new(abi_directory::DirectoryState::default()),
                store,
                chain_factory,
                credentials,
                connection_bindings: Mutex::new(HashMap::new()),
                connection_revision: std::sync::atomic::AtomicU64::new(0),
                execution_slots: Arc::new(Semaphore::new(config.max_concurrent_operations.max(1))),
                artifact_read_slots: Arc::new(Semaphore::new(2)),
                events,
                cancels: Mutex::new(HashMap::new()),
                jobs: Mutex::new(Vec::new()),
                transactions: services.transactions,
                explorer: services.explorer,
                solana: services.solana,
                write_runtime: Mutex::new(HashMap::new()),
                write_gate: Mutex::new(()),
                observation_gate: Mutex::new(()),
                write_preparation_gate: Mutex::new(()),
                write_authorization_gate: Mutex::new(()),
                reconciliations: std::sync::Mutex::new(std::collections::HashSet::new()),
                prepared_write_slots: Arc::new(Semaphore::new(128)),
            }),
            config,
        }))
    }

    pub fn subscribe(&self) -> broadcast::Receiver<EngineEvent> {
        self.inner.events.subscribe()
    }

    pub(super) async fn register_job(&self, job: tokio::task::JoinHandle<()>) {
        let mut jobs = self.inner.jobs.lock().await;
        jobs.retain(|job| !job.is_finished());
        jobs.push(job);
    }

    /// Drain the jobs registered so far after producers have stopped. A terminal
    /// snapshot may precede executor teardown; this establishes resource hand-off.
    /// It never retries, resumes, cancels, or broadcasts an Operation.
    pub async fn wait_for_idle(&self) -> Result<(), StructuredError> {
        let jobs = std::mem::take(&mut *self.inner.jobs.lock().await);
        for job in jobs {
            job.await.map_err(|_| {
                StructuredError::new(
                    ErrorCode::Storage,
                    "operation executor stopped unexpectedly",
                )
            })?;
        }
        Ok(())
    }

    /// Import a Connection Credential into Native Core session memory and
    /// return an opaque reference safe to carry through ordinary IPC DTOs.
    pub async fn import_connection_credential(
        &self,
        credential: String,
    ) -> Result<String, StructuredError> {
        self.inner
            .credentials
            .import(credential)
            .await
            .map_err(credential_error)
    }

    pub async fn revoke_connection_credential(
        &self,
        reference: &str,
    ) -> Result<(), StructuredError> {
        let mut bindings = self.inner.connection_bindings.lock().await;
        bindings.retain(|_, binding| binding.reference != reference);
        self.inner
            .connection_revision
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.inner
            .credentials
            .revoke(reference)
            .await
            .map_err(credential_error)
    }

    /// Start (or idempotently return) one Finite account-inspection Operation.
    ///
    /// A repeated `request_id` returns the existing Operation unchanged; a
    /// repeated id with a different plan is a [`ErrorCode::RequestIdConflict`]
    /// error. Transport idempotency lives here, never in UI debounce.
    pub async fn start_account_inspection(
        &self,
        request: StartRequest,
    ) -> Result<OperationRecord, StructuredError> {
        let method = request.method.clone().validate()?;
        self.start_inspection(request, method).await
    }

    async fn start_inspection(
        &self,
        request: StartRequest,
        method: crate::domain::plan::InspectionMethod,
    ) -> Result<OperationRecord, StructuredError> {
        let request_id = request.request_id.trim().to_string();
        if request_id.is_empty() || request_id.len() > 128 {
            return Err(error(
                ErrorCode::InvalidRequest,
                "request_id must be 1..=128 characters",
                json!({ "length": request.request_id.len() }),
            ));
        }
        // Expected network identity is optional; when present it is compared
        // with the observed identity before the read stage.
        let expected_network = request
            .expected_network
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .map(crate::domain::plan::normalize_network)
            .transpose()?;

        let (adapter_kind, plan_endpoint, journal_endpoint, runtime_adapter) = match request.adapter
        {
            RawAdapterSpec::Fake { scenario } => {
                scenario.validate()?;
                let scenario_canonical = serde_json::to_string(&scenario).map_err(|_| {
                    error(
                        ErrorCode::InvalidScenario,
                        "fake scenario could not be canonicalized",
                        serde_json::Value::Null,
                    )
                })?;
                let label = format!(
                    "fake://{}?scenario={}",
                    scenario_label(&scenario),
                    digest_hex(&scenario_canonical)
                );
                (
                    AdapterKind::Fake,
                    label.clone(),
                    label,
                    ChainAdapterConfig::Fake { scenario },
                )
            }
            RawAdapterSpec::JsonRpc {
                endpoint,
                credential_ref,
            } => {
                let prepared = self
                    .connection_endpoint(
                        crate::domain::connection::ConnectionFamily::EvmRpc,
                        &endpoint,
                        credential_ref.as_deref(),
                    )
                    .await?;
                (
                    AdapterKind::JsonRpc,
                    prepared.canonical,
                    prepared.display,
                    ChainAdapterConfig::JsonRpc {
                        endpoint: prepared.raw,
                        redactions: prepared.redactions,
                    },
                )
            }
        };

        // The plan digest covers every semantic input: adapter kind,
        // canonical (credential-free) endpoint, method, expected network.
        // Credentials are excluded by design (they are not part of the input
        // snapshot); the journal keeps the fingerprinted display form.
        let plan = PreparedPlan {
            batch_request_id: None,
            adapter_kind,
            endpoint: plan_endpoint,
            method: method.clone(),
            expected_network: expected_network.clone(),
        };
        let canonical = plan.canonical_json()?;
        let digest = digest_hex(&canonical);
        let snapshot = plan_value(&plan)?;
        if let ChainAdapterConfig::JsonRpc { redactions, .. } = &runtime_adapter
            && !redactions.is_empty()
            && preparations::public_input_conflicts(
                &json!({"plan":snapshot,"request_id":request_id}),
                redactions,
                0,
            )
        {
            return Err(crate::domain::error::invalid_request(
                "Prepared plan conflicts with connection credential material",
            ));
        }
        let now = now_ms();
        let mut first_entries = vec![
            NewEntry::new(
                now,
                TraceKind::PlanPrepared,
                json!({ "digest": digest, "endpoint": journal_endpoint, "method": method.rpc_method() }),
            ),
            NewEntry::new(
                now,
                TraceKind::RequestClaimed,
                json!({ "request_id": request_id }),
            ),
        ];
        if let Some(source) = request.source_operation_id {
            first_entries.push(NewEntry::new(
                now,
                TraceKind::RetrySource,
                json!({ "operation_id": source.0 }),
            ));
        }

        let claim = ClaimRequest {
            now_ms: now,
            request_id: request_id.clone(),
            plan_digest: digest.clone(),
            plan_snapshot: snapshot,
            adapter_kind,
            effect_class: EffectClass::Read,
            source_operation_id: request.source_operation_id,
            first_entries,
        };
        let claimed = self
            .inner
            .store
            .claim_and_create(claim)
            .await
            .map_err(storage_error)?;
        if claimed.existed {
            if claimed.record.plan_digest != digest {
                return Err(error(
                    ErrorCode::RequestIdConflict,
                    "request id was already claimed with a different prepared plan",
                    json!({
                        "request_id": request_id,
                        "existing_digest": claimed.record.plan_digest,
                    }),
                ));
            }
            return Ok(claimed.record);
        }

        let execution_permit = match self.inner.execution_slots.clone().try_acquire_owned() {
            Ok(permit) => permit,
            Err(_) => {
                let running_state = advance(OperationState::Prepared, Transition::Start)?;
                let running = self
                    .inner
                    .store
                    .commit_transition(
                        claimed.record.id,
                        OperationState::Prepared,
                        running_state,
                        RecordPatchFields::default(),
                        vec![NewEntry::new(
                            now_ms(),
                            TraceKind::StateChanged,
                            json!({ "from": "prepared", "to": "running" }),
                        )],
                    )
                    .await
                    .map_err(storage_error)?;
                self.publish(claimed.record.id, running.last_seq, running.record.state);
                let capacity_error = error(
                    ErrorCode::Unsupported,
                    "concurrent operation capacity has been reached",
                    json!({ "limit": self.config.max_concurrent_operations.max(1) }),
                );
                let failed_state = advance(OperationState::Running, Transition::Fail)?;
                let failed = self
                    .inner
                    .store
                    .commit_transition(
                        claimed.record.id,
                        OperationState::Running,
                        failed_state,
                        RecordPatchFields {
                            nonce_claim: None,
                            observed_chain_id: None,
                            result: None,
                            error: Some(capacity_error),
                        },
                        vec![NewEntry::new(
                            now_ms(),
                            TraceKind::StateChanged,
                            json!({ "from": "running", "to": "failed", "reason": "capacity" }),
                        )],
                    )
                    .await
                    .map_err(storage_error)?;
                self.publish(claimed.record.id, failed.last_seq, failed.record.state);
                return Ok(failed.record);
            }
        };

        let (cancel_tx, cancel_rx) = watch::channel(false);
        self.inner
            .cancels
            .lock()
            .await
            .insert(claimed.record.id, cancel_tx);
        let response_limit = if matches!(
            method,
            crate::domain::plan::InspectionMethod::TransactionDebug { .. }
                | crate::domain::plan::InspectionMethod::CallDebug { .. }
                | crate::domain::plan::InspectionMethod::TransactionRescue { .. }
        ) {
            self.config
                .max_response_bytes
                .min(crate::adapters::transaction_debug::MAX_RESULT_BYTES as u64)
        } else {
            self.config.max_response_bytes
        };
        let task = executor::ExecutorTask {
            inner: self.inner.clone(),
            op: claimed.record.id,
            adapter: runtime_adapter,
            method,
            expected_network,
            endpoint_display: journal_endpoint,
            cancel: cancel_rx,
            read_timeout: self.config.read_timeout,
            cancel_grace: self.config.cancel_grace,
            large_result_bytes: self.config.large_result_bytes,
            max_response_bytes: response_limit,
            _execution_permit: Arc::new(execution_permit),
        };
        self.register_job(tokio::spawn(task.run())).await;
        self.publish(
            claimed.record.id,
            claimed.last_seq,
            OperationState::Prepared,
        );
        Ok(claimed.record)
    }

    /// Request cancellation. Cooperative and state-dependent: if a definite
    /// outcome already exists it stands and the race is journalled.
    pub async fn cancel(&self, op: OperationId) -> Result<CancelOutcome, StructuredError> {
        let record = self
            .inner
            .store
            .get_record(op)
            .await
            .map_err(storage_error)?;
        if record.as_ref().is_some_and(|record| {
            record
                .plan_snapshot
                .get("kind")
                .and_then(serde_json::Value::as_str)
                == Some("evm_message_signature")
        }) {
            return self.cancel_signature(op).await;
        }
        if record
            .as_ref()
            .is_some_and(crate::domain::batch::is_write_batch)
        {
            return self.cancel_write_batch(op).await;
        }
        if record
            .as_ref()
            .is_some_and(crate::domain::read_batch::is_read_batch)
        {
            return self.cancel_read_batch(op).await;
        }
        if record
            .as_ref()
            .is_some_and(crate::domain::pending::is_pending)
        {
            return self.stop_pending(op).await;
        }
        if record
            .as_ref()
            .is_some_and(crate::domain::observation::is_observation)
        {
            return self.stop_observation(op).await;
        }
        if record
            .as_ref()
            .is_some_and(crate::domain::solana::is_solana_batch)
        {
            return self.cancel_solana_batch(op).await;
        }
        self.cancel_single(op).await
    }

    pub(super) async fn cancel_single(
        &self,
        op: OperationId,
    ) -> Result<CancelOutcome, StructuredError> {
        for _ in 0..4 {
            let record = self
                .inner
                .store
                .get_record(op)
                .await
                .map_err(storage_error)?
                .ok_or_else(|| {
                    error(
                        ErrorCode::UnknownOperation,
                        "no such operation",
                        json!({ "id": op.0 }),
                    )
                })?;
            match record.state {
                OperationState::Prepared | OperationState::Running => {
                    let transition = if record.state == OperationState::Prepared {
                        Transition::CancelConfirmed
                    } else {
                        Transition::CancelRequested
                    };
                    // Single transition entry: the domain model owns legality.
                    let target = advance(record.state, transition)?;
                    let now = now_ms();
                    let entries = vec![NewEntry::new(
                        now,
                        TraceKind::StateChanged,
                        json!({ "from": record.state.as_str(), "to": target.as_str() }),
                    )];
                    let receipt = self
                        .inner
                        .store
                        .commit_transition(
                            op,
                            record.state,
                            target,
                            RecordPatchFields::default(),
                            entries,
                        )
                        .await
                        .map_err(storage_error)?;
                    if !receipt.applied {
                        continue; // executor raced us; re-read and re-dispatch
                    }
                    if let Some(sender) = self.inner.cancels.lock().await.get(&op) {
                        let _ = sender.send(true);
                    }
                    self.publish(op, receipt.last_seq, target);
                    if target == OperationState::Cancelled {
                        self.inner.write_runtime.lock().await.remove(&op);
                    }
                    return Ok(CancelOutcome::Applied(receipt.record));
                }
                OperationState::CancelRequested => {
                    return Ok(CancelOutcome::AlreadyRequested(record));
                }
                state => {
                    let now = now_ms();
                    let receipt = self
                        .inner
                        .store
                        .append_entries(
                            op,
                            vec![NewEntry::new(
                                now,
                                TraceKind::CancelIgnored,
                                json!({ "state": state.as_str() }),
                            )],
                        )
                        .await
                        .map_err(storage_error)?;
                    self.publish(op, receipt.last_seq, state);
                    return Ok(
                        if matches!(
                            state,
                            OperationState::Broadcasting
                                | OperationState::Submitted
                                | OperationState::Indeterminate
                        ) {
                            CancelOutcome::TooLate(receipt.record)
                        } else {
                            CancelOutcome::AlreadyTerminal(receipt.record)
                        },
                    );
                }
            }
        }
        Err(error(
            ErrorCode::Storage,
            "cancellation lost every guard race; operation state kept changing",
            json!({ "id": op.0 }),
        ))
    }

    pub async fn get_operation(
        &self,
        op: OperationId,
    ) -> Result<Option<OperationRecord>, StructuredError> {
        self.inner.store.get_record(op).await.map_err(storage_error)
    }

    pub async fn list_operations(
        &self,
        after_id: Option<OperationId>,
        limit: u32,
    ) -> Result<Vec<OperationRecord>, StructuredError> {
        let limit = if limit == 0 {
            50
        } else {
            limit.min(self.config.list_page_max)
        };
        self.inner
            .store
            .list_records(after_id, limit)
            .await
            .map_err(storage_error)
    }

    pub async fn trace_page(
        &self,
        op: OperationId,
        after_seq: Option<i64>,
        limit: u32,
    ) -> Result<Option<TracePage>, StructuredError> {
        let limit = if limit == 0 {
            50
        } else {
            limit.min(self.config.trace_page_max)
        };
        self.inner
            .store
            .trace_page(op, after_seq, limit)
            .await
            .map_err(storage_error)
    }

    fn publish(&self, op: OperationId, seq: i64, state: OperationState) {
        // Send errors mean "no subscribers" — the journal remains
        // authoritative, so loss here is safe by design.
        let _ = self.inner.events.send(EngineEvent {
            operation: op,
            seq,
            state,
        });
    }
}

fn scenario_label(scenario: &Scenario) -> &'static str {
    match scenario {
        Scenario::Success { .. } => "success",
        Scenario::RpcError { .. } => "rpc_error",
        Scenario::Malformed { .. } => "malformed",
        Scenario::Hang { .. } => "hang",
    }
}

mod solana;

mod address_book;
mod contract_target;
