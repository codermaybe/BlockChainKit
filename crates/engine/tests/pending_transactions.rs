//! Offline controlled-port checks, including real process restart without I/O.
mod common;
use async_trait::async_trait;
use common::*;
use engine::{
    adapters::credentials::SessionCredentialVault,
    domain::{
        error::ErrorCode,
        observation::ResumeObservationRequest,
        operation::{OperationId, OperationState},
        pending::{FilterCleanup, PendingCheckpoint, StartPendingRequest},
    },
    engine::Engine,
    ports::chain::*,
};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
#[derive(Default)]
struct Calls {
    calls: Mutex<Vec<String>>,
    created: AtomicUsize,
    changes: AtomicUsize,
    hashes: Mutex<Vec<Value>>,
    unsupported: AtomicBool,
    hang: AtomicBool,
    fail_cleanup: AtomicBool,
    crash: AtomicBool,
    create_delay: AtomicBool,
    changes_delay: AtomicBool,
    bad_identity: AtomicBool,
}
struct Factory(Arc<Calls>);
struct Chain(Arc<Calls>);
impl ChainFactory for Factory {
    fn create(
        &self,
        _: ChainAdapterConfig,
        _: Duration,
        _: u64,
    ) -> Result<Box<dyn ChainPort>, ChainCallError> {
        Ok(Box::new(Chain(self.0.clone())))
    }
}
fn raw(value: &Value) -> RawResponse {
    let body = json!({"jsonrpc":"2.0","id":1,"result":value}).to_string();
    RawResponse {
        size: body.len() as u64,
        body,
        decoded_form: false,
    }
}
fn hash(n: u32) -> String {
    format!("0x{n:064x}")
}
#[async_trait]
impl ChainPort for Chain {
    async fn probe_identity(&self) -> Result<IdentityObservation, ChainCallError> {
        self.0.calls.lock().unwrap().push("eth_chainId".into());
        let value = if self.0.bad_identity.load(Ordering::SeqCst) {
            "0x2"
        } else {
            "0x1"
        };
        Ok(IdentityObservation {
            chain_id: value.into(),
            raw: raw(&json!(value)),
        })
    }
    async fn read(&self, _: ReadCall) -> Result<ReadEvidence, ChainCallError> {
        panic!("pending must not fall back to block or transaction reads")
    }
    async fn pending_filter(
        &self,
        call: PendingFilterCall,
    ) -> Result<ReadEvidence, ChainCallError> {
        self.0.calls.lock().unwrap().push(call.rpc_method().into());
        let value = match call {
            PendingFilterCall::Create => {
                if self.0.unsupported.load(Ordering::SeqCst) {
                    return Err(ChainCallError::Rpc {
                        code: -32601,
                        message: "method not found".into(),
                        data: None,
                        raw: Some("unsupported evidence".into()),
                    });
                }
                let n = self.0.created.fetch_add(1, Ordering::SeqCst) + 1;
                if self.0.create_delay.load(Ordering::SeqCst) {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
                json!(format!("0xcafef00d{n:x}"))
            }
            PendingFilterCall::Changes { .. } => {
                self.0.changes.fetch_add(1, Ordering::SeqCst);
                if self.0.crash.load(Ordering::SeqCst) {
                    std::process::exit(0);
                }
                if self.0.changes_delay.load(Ordering::SeqCst) {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
                if self.0.hang.load(Ordering::SeqCst) {
                    std::future::pending::<()>().await;
                }
                json!(self.0.hashes.lock().unwrap().clone())
            }
            PendingFilterCall::Uninstall { filter_id } => {
                if self.0.fail_cleanup.load(Ordering::SeqCst) {
                    return Err(ChainCallError::Rpc {
                        code: -32000,
                        message: format!("filter {filter_id} gone"),
                        data: Some(json!(filter_id)),
                        raw: Some(format!("filter {filter_id} gone")),
                    });
                }
                json!(true)
            }
        };
        Ok(ReadEvidence {
            value: value.to_string(),
            raw: raw(&value),
        })
    }
}
fn request(id: &str) -> StartPendingRequest {
    StartPendingRequest {
        request_id: id.into(),
        endpoint: "http://127.0.0.1:1".into(),
        credential_ref: None,
        expected_network: "0x1".into(),
        poll_interval_ms: 1000,
        max_duration_ms: 6000,
        max_hashes: 3,
    }
}
async fn open(path: &std::path::Path, calls: &Arc<Calls>) -> Arc<Engine> {
    Engine::open(
        open_store(path).await,
        Arc::new(Factory(calls.clone())),
        Arc::new(SessionCredentialVault::bounded(4, 4096)),
        fast_config(),
    )
    .await
    .unwrap()
}
fn cp(record: &engine::domain::operation::OperationRecord) -> PendingCheckpoint {
    serde_json::from_str(&record.result.as_ref().unwrap().value).unwrap()
}
async fn stopped(engine: &Engine, op: OperationId) -> engine::domain::operation::OperationRecord {
    until(engine, op, |r| {
        r.state.is_terminal() || r.state == OperationState::Dormant
    })
    .await
}
async fn changes(calls: &Calls) {
    for _ in 0..1000 {
        if calls.changes.load(Ordering::SeqCst) > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("changes did not begin");
}
#[tokio::test]
async fn bounded_hashes_deduplicate_release_and_replay_without_io() {
    let dir = TempDir::new("pending-count");
    let calls = Arc::new(Calls::default());
    *calls.hashes.lock().unwrap() = vec![
        json!(hash(1)),
        json!(hash(1).to_uppercase().replacen("0X", "0x", 1)),
        json!(hash(2)),
        json!(hash(3)),
        json!(hash(4)),
    ];
    let engine = open(dir.path(), &calls).await;
    let started = engine
        .start_pending_transactions(request("count"))
        .await
        .unwrap();
    let done = stopped(&engine, started.id).await;
    let checkpoint = cp(&done);
    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(checkpoint.hashes.len(), 3);
    assert_eq!(checkpoint.polls_used, 1);
    assert_eq!(checkpoint.stop_reason.as_deref(), Some("hash_limit"));
    assert_eq!(checkpoint.filter_cleanup, FilterCleanup::Released);
    assert_eq!(
        *calls.calls.lock().unwrap(),
        [
            "eth_chainId",
            "eth_newPendingTransactionFilter",
            "eth_chainId",
            "eth_getFilterChanges",
            "eth_uninstallFilter"
        ]
    );
    let trace =
        serde_json::to_string(&engine.trace_page(done.id, None, 100).await.unwrap()).unwrap();
    assert!(!trace.contains("cafef00d"));
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let engine = open(dir.path(), &calls).await;
    assert_eq!(
        engine
            .start_pending_transactions(request("count"))
            .await
            .unwrap()
            .id,
        done.id
    );
    assert_eq!(calls.calls.lock().unwrap().len(), 5);
}
#[tokio::test]
async fn time_budget_releases_an_empty_filter() {
    let dir = TempDir::new("pending-time");
    let calls = Arc::new(Calls::default());
    let engine = open(dir.path(), &calls).await;
    let mut req = request("time");
    req.max_duration_ms = 1000;
    let started = engine.start_pending_transactions(req).await.unwrap();
    let done = stopped(&engine, started.id).await;
    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(cp(&done).stop_reason.as_deref(), Some("time_limit"));
    assert_eq!(cp(&done).filter_cleanup, FilterCleanup::Released);
    assert!(cp(&done).polls_used <= 2);
    assert!(calls.calls.lock().unwrap().last().unwrap() == "eth_uninstallFilter");
}
#[tokio::test]
async fn pause_during_changes_releases_then_resume_retains_budget_and_marks_gap() {
    let dir = TempDir::new("pending-resume");
    let calls = Arc::new(Calls::default());
    calls.hang.store(true, Ordering::SeqCst);
    let engine = open(dir.path(), &calls).await;
    let started = engine
        .start_pending_transactions(request("pause"))
        .await
        .unwrap();
    changes(&calls).await;
    engine.cancel(started.id).await.unwrap();
    let paused = stopped(&engine, started.id).await;
    assert_eq!(paused.state, OperationState::Dormant);
    assert_eq!(cp(&paused).filter_cleanup, FilterCleanup::Released);
    assert_eq!(cp(&paused).polls_used, 1);
    assert!(cp(&paused).observation_gap);
    calls.hang.store(false, Ordering::SeqCst);
    *calls.hashes.lock().unwrap() = vec![json!(hash(1)), json!(hash(2)), json!(hash(3))];
    let resume = || ResumeObservationRequest {
        operation_id: paused.id,
        plan_digest: paused.plan_digest.clone(),
        credential_ref: None,
    };
    let continued = engine.resume_pending_transactions(resume()).await.unwrap();
    assert_ne!(continued.id, paused.id);
    let done = stopped(&engine, continued.id).await;
    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(cp(&done).polls_used, 2);
    assert!(cp(&done).observation_gap);
    assert_eq!(calls.created.load(Ordering::SeqCst), 2);
    assert_eq!(
        engine
            .resume_pending_transactions(resume())
            .await
            .unwrap()
            .id,
        continued.id
    );
    assert_eq!(calls.created.load(Ordering::SeqCst), 2);
    assert_eq!(
        cp(&engine.get_pending_transactions(paused.id).await.unwrap()),
        cp(&paused)
    );
}
#[tokio::test]
async fn cancellation_while_filter_is_allocating_still_releases_returned_handle() {
    let dir = TempDir::new("pending-create-cancel");
    let calls = Arc::new(Calls::default());
    calls.create_delay.store(true, Ordering::SeqCst);
    let engine = open(dir.path(), &calls).await;
    let started = engine
        .start_pending_transactions(request("allocation"))
        .await
        .unwrap();
    while calls.created.load(Ordering::SeqCst) == 0 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    engine.cancel(started.id).await.unwrap();
    let done = stopped(&engine, started.id).await;
    assert_eq!(done.state, OperationState::Dormant);
    assert_eq!(cp(&done).filter_cleanup, FilterCleanup::Released);
    assert_eq!(calls.changes.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn unsupported_and_wrong_network_never_fall_back() {
    for mismatch in [false, true] {
        let dir = TempDir::new("pending-rejected");
        let calls = Arc::new(Calls::default());
        calls.unsupported.store(true, Ordering::SeqCst);
        calls.bad_identity.store(mismatch, Ordering::SeqCst);
        let engine = open(dir.path(), &calls).await;
        let started = engine
            .start_pending_transactions(request("unsupported"))
            .await
            .unwrap();
        let done = stopped(&engine, started.id).await;
        assert_eq!(done.state, OperationState::Dormant);
        assert_eq!(
            cp(&done).last_error.unwrap().code,
            if mismatch {
                ErrorCode::IdentityMismatch
            } else {
                ErrorCode::RpcRejected
            }
        );
        assert_eq!(cp(&done).filter_cleanup, FilterCleanup::NotCreated);
        assert_eq!(
            calls.calls.lock().unwrap().len(),
            if mismatch { 1 } else { 2 }
        );
    }
}
#[tokio::test]
async fn malformed_and_overlarge_arrays_release_and_cleanup_uncertainty_is_visible() {
    for data in [vec![json!({"hash":hash(1)})], vec![json!(hash(1)); 4097]] {
        let dir = TempDir::new("pending-malformed");
        let calls = Arc::new(Calls::default());
        *calls.hashes.lock().unwrap() = data;
        calls.fail_cleanup.store(true, Ordering::SeqCst);
        let engine = open(dir.path(), &calls).await;
        let started = engine
            .start_pending_transactions(request("bad"))
            .await
            .unwrap();
        let done = stopped(&engine, started.id).await;
        assert_eq!(done.state, OperationState::Dormant);
        assert!(cp(&done).last_error.is_some());
        assert!(cp(&done).hashes.is_empty());
        assert_eq!(cp(&done).filter_cleanup, FilterCleanup::Uncertain);
        assert!(cp(&done).cleanup_error.is_some());
        assert!(
            !serde_json::to_string(&engine.trace_page(done.id, None, 100).await.unwrap())
                .unwrap()
                .contains("cafef00d")
        );
    }
}
#[tokio::test]
async fn crash_recovers_dormant_without_restarting_filter() {
    let dir = TempDir::new("pending-crash");
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "pending_crash_child"])
        .env("PENDING_CRASH_ROOT", dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    let calls = Arc::new(Calls::default());
    let engine = open(dir.path(), &calls).await;
    let record = engine
        .get_pending_transactions(OperationId(1))
        .await
        .unwrap();
    assert_eq!(record.state, OperationState::Dormant);
    let checkpoint = cp(&record);
    assert_eq!(checkpoint.polls_used, 1);
    assert!(checkpoint.observation_gap);
    assert_eq!(checkpoint.filter_cleanup, FilterCleanup::Uncertain);
    assert!(checkpoint.active_since_ms.is_none());
    assert!(calls.calls.lock().unwrap().is_empty());
    *calls.hashes.lock().unwrap() = vec![json!(hash(1)), json!(hash(2)), json!(hash(3))];
    let continued = engine
        .resume_pending_transactions(ResumeObservationRequest {
            operation_id: record.id,
            plan_digest: record.plan_digest,
            credential_ref: None,
        })
        .await
        .unwrap();
    let done = stopped(&engine, continued.id).await;
    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(cp(&done).polls_used, 2);
    assert_eq!(calls.created.load(Ordering::SeqCst), 1);
}
#[tokio::test]
#[ignore = "process-crash fixture"]
async fn pending_crash_child() {
    let path = std::path::PathBuf::from(std::env::var_os("PENDING_CRASH_ROOT").unwrap());
    let calls = Arc::new(Calls::default());
    calls.crash.store(true, Ordering::SeqCst);
    let engine = open(&path, &calls).await;
    engine
        .start_pending_transactions(request("crash"))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    panic!("crash not reached");
}

#[tokio::test]
async fn late_hash_response_after_cancel_never_enters_stopped_checkpoint() {
    let dir = TempDir::new("pending-late");
    let calls = Arc::new(Calls::default());
    calls.changes_delay.store(true, Ordering::SeqCst);
    *calls.hashes.lock().unwrap() = vec![json!(hash(1))];
    let engine = open(dir.path(), &calls).await;
    let started = engine
        .start_pending_transactions(request("late"))
        .await
        .unwrap();
    changes(&calls).await;
    engine.cancel(started.id).await.unwrap();
    let done = stopped(&engine, started.id).await;
    assert_eq!(done.state, OperationState::Dormant);
    assert!(cp(&done).hashes.is_empty());
    assert_eq!(cp(&done).filter_cleanup, FilterCleanup::Released);
    engine.wait_for_idle().await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        cp(&engine.get_pending_transactions(done.id).await.unwrap()),
        cp(&done)
    );
}
#[tokio::test]
async fn crash_between_continuation_claim_and_launch_preserves_budget_and_hashes() {
    use engine::{
        domain::{
            observation::ObservationContinuation,
            operation::{AdapterKind, EffectClass},
            pending::PendingPlan,
            plan::digest_hex,
        },
        ports::records::{ClaimRequest, RecordsPort},
    };
    let dir = TempDir::new("pending-claim-recovery");
    let calls = Arc::new(Calls::default());
    *calls.hashes.lock().unwrap() = vec![json!(hash(1))];
    let engine = open(dir.path(), &calls).await;
    let source = engine
        .start_pending_transactions(request("source"))
        .await
        .unwrap();
    until(&engine, source.id, |r| {
        r.result.is_some() && cp(r).hashes.len() == 1
    })
    .await;
    engine.cancel(source.id).await.unwrap();
    let source = stopped(&engine, source.id).await;
    engine.wait_for_idle().await.unwrap();
    let source_cp = cp(&source);
    let mut plan: PendingPlan = serde_json::from_value(source.plan_snapshot.clone()).unwrap();
    plan.continuation = Some(ObservationContinuation {
        source_operation_id: source.id,
        checkpoint_digest: digest_hex(&serde_json::to_string(&source_cp).unwrap()),
    });
    let encoded = serde_json::to_string(&plan).unwrap();
    drop(engine);
    let store = open_store(dir.path()).await;
    let child = store
        .claim_and_create(ClaimRequest {
            now_ms: 1,
            request_id: "claim-only".into(),
            plan_digest: digest_hex(&encoded),
            plan_snapshot: serde_json::to_value(plan).unwrap(),
            adapter_kind: AdapterKind::JsonRpc,
            effect_class: EffectClass::Read,
            source_operation_id: Some(source.id),
            first_entries: vec![],
        })
        .await
        .unwrap()
        .record;
    drop(store);
    let calls = Arc::new(Calls::default());
    let engine = open(dir.path(), &calls).await;
    let dormant = engine.get_pending_transactions(child.id).await.unwrap();
    let checkpoint = cp(&dormant);
    assert_eq!(dormant.state, OperationState::Dormant);
    assert_eq!(checkpoint.hashes, source_cp.hashes);
    assert_eq!(checkpoint.polls_used, source_cp.polls_used);
    assert_eq!(checkpoint.elapsed_ms, source_cp.elapsed_ms);
    assert!(checkpoint.observation_gap);
    assert!(calls.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn network_change_between_polls_preserves_prior_hashes_and_releases_filter() {
    let dir = TempDir::new("pending-network-change");
    let calls = Arc::new(Calls::default());
    *calls.hashes.lock().unwrap() = vec![json!(hash(1))];
    let engine = open(dir.path(), &calls).await;
    let started = engine
        .start_pending_transactions(request("network-change"))
        .await
        .unwrap();
    let committed = until(&engine, started.id, |record| {
        record.result.is_some() && cp(record).hashes.len() == 1
    })
    .await;
    calls.bad_identity.store(true, Ordering::SeqCst);
    *calls.hashes.lock().unwrap() = vec![json!(hash(2))];
    let done = stopped(&engine, started.id).await;
    let checkpoint = cp(&done);
    assert_eq!(done.state, OperationState::Dormant);
    assert_eq!(
        checkpoint.last_error.as_ref().unwrap().code,
        ErrorCode::IdentityMismatch
    );
    assert_eq!(checkpoint.hashes, cp(&committed).hashes);
    assert_eq!(checkpoint.polls_used, 2);
    assert_eq!(checkpoint.filter_cleanup, FilterCleanup::Released);
    assert!(checkpoint.observation_gap);
    assert_eq!(calls.changes.load(Ordering::SeqCst), 1);
    assert_eq!(calls.created.load(Ordering::SeqCst), 1);
    assert_eq!(
        *calls.calls.lock().unwrap(),
        [
            "eth_chainId",
            "eth_newPendingTransactionFilter",
            "eth_chainId",
            "eth_getFilterChanges",
            "eth_chainId",
            "eth_uninstallFilter",
        ]
    );
    let trace = engine
        .trace_page(done.id, None, 100)
        .await
        .unwrap()
        .unwrap();
    assert!(trace.entries.iter().any(|entry| entry.kind
        == engine::domain::trace::TraceKind::IdentityProbed
        && entry.detail["matches"] == false));
}
