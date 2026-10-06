//! Durable bounded observations through a controlled chain port.
mod common;
use async_trait::async_trait;
use common::*;
use engine::{
    adapters::credentials::SessionCredentialVault,
    domain::{
        error::ErrorCode,
        observation::{ObservationCheckpoint, ResumeObservationRequest, StartObservationRequest},
        operation::{OperationRecord, OperationState},
        plan::RpcReadMethod,
    },
    engine::{Engine, EngineConfig},
    ports::chain::*,
};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

const ADDRESS: &str = "0x0000000000000000000000000000000000000001";
#[derive(Default)]
struct Calls {
    tip: AtomicU64,
    reads: Mutex<Vec<(RpcReadMethod, Value)>>,
    changed: AtomicBool,
    fail_logs: AtomicBool,
    hang: AtomicBool,
    crash: AtomicBool,
    active: AtomicUsize,
    peak: AtomicUsize,
    payload_len: AtomicUsize,
}
struct Factory(Arc<Calls>);
struct Chain(Arc<Calls>);
struct Active(Arc<Calls>);
impl Drop for Active {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::SeqCst);
    }
}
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
fn block_hash(block: u64, changed: bool) -> String {
    format!("0x{:064x}", block + if changed { 1000000 } else { 0 })
}
fn log(block: u64) -> Value {
    json!({"address":ADDRESS,"blockNumber":format!("0x{block:x}"),"blockHash":block_hash(block, false),"transactionHash":format!("0x{:064x}",9),"logIndex":"0x0","topics":[format!("{:#x}",alloy_primitives::keccak256("Changed(uint256)"))],"data":format!("0x{:064x}",u128::MAX),"removed":false})
}
#[async_trait]
impl ChainPort for Chain {
    async fn probe_identity(&self) -> Result<IdentityObservation, ChainCallError> {
        Ok(IdentityObservation {
            chain_id: "0x1".into(),
            raw: raw(&json!("0x1")),
        })
    }
    async fn read(&self, call: ReadCall) -> Result<ReadEvidence, ChainCallError> {
        let ReadCall::RpcRead { method, params } = call else {
            panic!("unexpected read")
        };
        self.0.reads.lock().unwrap().push((method, params.clone()));
        let active = self.0.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.0.peak.fetch_max(active, Ordering::SeqCst);
        let _active = Active(self.0.clone());
        if self.0.crash.load(Ordering::SeqCst) && method == RpcReadMethod::Logs {
            std::process::exit(0);
        }
        if self.0.hang.load(Ordering::SeqCst) && method == RpcReadMethod::Logs {
            std::future::pending::<()>().await;
        }
        let value = match method {
            RpcReadMethod::BlockNumber => {
                json!(format!("0x{:x}", self.0.tip.load(Ordering::SeqCst)))
            }
            RpcReadMethod::BlockByNumber => {
                json!({"number":params[0],"hash":block_hash(u64::from_str_radix(params[0].as_str().unwrap().trim_start_matches("0x"),16).unwrap(), self.0.changed.load(Ordering::SeqCst))})
            }
            RpcReadMethod::Logs => {
                if self.0.fail_logs.swap(false, Ordering::SeqCst) {
                    return Err(ChainCallError::Rpc {
                        code: -32000,
                        message: "temporary refusal".into(),
                        data: None,
                        raw: None,
                    });
                }
                let from = u64::from_str_radix(
                    params[0]["fromBlock"]
                        .as_str()
                        .unwrap()
                        .trim_start_matches("0x"),
                    16,
                )
                .unwrap();
                let to = u64::from_str_radix(
                    params[0]["toBlock"]
                        .as_str()
                        .unwrap()
                        .trim_start_matches("0x"),
                    16,
                )
                .unwrap();
                json!(
                    (from..=to)
                        .map(|block| {
                            let size = self.0.payload_len.load(Ordering::SeqCst);
                            if size == 0 {
                                return log(block);
                            }
                            let mut value = log(block);
                            value["topics"] = json!([format!(
                                "{:#x}",
                                alloy_primitives::keccak256("Notice(string)")
                            )]);
                            let body = hex::encode("a".repeat(size));
                            let padding = (64 - body.len() % 64) % 64;
                            value["data"] = json!(format!(
                                "0x{:064x}{:064x}{}{}",
                                32,
                                size,
                                body,
                                "0".repeat(padding)
                            ));
                            value
                        })
                        .collect::<Vec<_>>()
                )
            }
            _ => panic!("unexpected RPC"),
        };
        Ok(ReadEvidence {
            value: value.to_string(),
            raw: raw(&value),
        })
    }
}
fn request(id: &str) -> StartObservationRequest {
    StartObservationRequest {
        request_id: id.into(),
        endpoint: "http://rpc.test".into(),
        credential_ref: None,
        expected_network: "0x1".into(),
        address: ADDRESS.into(),
        abi: r#"["event Changed(uint256 value)"]"#.into(),
        events: vec!["Changed(uint256)".into()],
        from_block: None,
        poll_interval_ms: 1000,
        max_polls: 3,
        block_span: 2,
        max_events: 10,
    }
}
fn cp(record: &OperationRecord) -> ObservationCheckpoint {
    serde_json::from_str(&record.result.as_ref().unwrap().value).unwrap()
}
async fn open(store: Arc<engine::adapters::store::SqliteStore>, calls: Arc<Calls>) -> Arc<Engine> {
    Engine::open(
        store,
        Arc::new(Factory(calls)),
        Arc::new(SessionCredentialVault::bounded(128, 16384)),
        EngineConfig::prototype(),
    )
    .await
    .unwrap()
}
async fn await_cursor(
    engine: &Engine,
    id: engine::domain::operation::OperationId,
    next: &str,
) -> OperationRecord {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let r = engine.get_observation(id).await.unwrap();
            if cp(&r).next_block.as_deref() == Some(next) && !cp(&r).logs.is_empty() {
                return r;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}
#[tokio::test]
async fn pause_resume_keeps_cursor_and_budget_and_does_not_overlap_or_replay() {
    let dir = TempDir::new("observation-resume");
    let calls = Arc::new(Calls::default());
    calls.tip.store(16, Ordering::SeqCst);
    let e = open(open_store(dir.path()).await, calls.clone()).await;
    let r = e.start_observation(request("one")).await.unwrap();
    await_cursor(&e, r.id, "17").await;
    e.cancel(r.id).await.unwrap();
    e.wait_for_idle().await.unwrap();
    let paused = e.get_observation(r.id).await.unwrap();
    assert_eq!(paused.state, OperationState::Dormant);
    assert_eq!(cp(&paused).logs.len(), 1);
    assert_eq!(cp(&paused).polls_used, 1);
    let count = calls.reads.lock().unwrap().len();
    e.start_observation(request("one")).await.unwrap();
    assert_eq!(calls.reads.lock().unwrap().len(), count);
    let mut different = request("one");
    different.max_polls = 2;
    assert_eq!(
        e.start_observation(different).await.unwrap_err().code,
        ErrorCode::RequestIdConflict
    );
    calls.tip.store(18, Ordering::SeqCst);
    let resume = ResumeObservationRequest {
        operation_id: r.id,
        plan_digest: r.plan_digest,
        credential_ref: None,
    };
    let (first, second) = tokio::join!(
        e.resume_observation(resume.clone()),
        e.resume_observation(resume)
    );
    let continued = first.unwrap();
    assert_eq!(continued.id, second.unwrap().id);
    assert_ne!(continued.id, r.id);
    assert_eq!(continued.source_operation_id, Some(r.id));
    e.wait_for_idle().await.unwrap();
    assert_eq!(e.get_observation(r.id).await.unwrap(), paused);
    let done = e.get_observation(continued.id).await.unwrap();
    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(cp(&done).next_block.as_deref(), Some("19"));
    assert_eq!(cp(&done).polls_used, 3);
    assert_eq!(cp(&done).logs.len(), 3);
    assert_eq!(
        cp(&done).logs[0].args,
        json!([u128::MAX.to_string()]).as_array().unwrap().clone()
    );
    assert_eq!(calls.peak.load(Ordering::SeqCst), 1);
    let ranges = calls
        .reads
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, _)| *m == RpcReadMethod::Logs)
        .map(|(_, p)| p[0]["fromBlock"].clone())
        .collect::<Vec<_>>();
    assert_eq!(ranges, vec![json!("0x10"), json!("0x11")]);
}
#[tokio::test]
async fn read_failure_preserves_anchor_and_explicit_resume_reads_same_range() {
    let dir = TempDir::new("observation-failure");
    let calls = Arc::new(Calls::default());
    calls.tip.store(9007199254740993, Ordering::SeqCst);
    calls.fail_logs.store(true, Ordering::SeqCst);
    let e = open(open_store(dir.path()).await, calls.clone()).await;
    let mut req = request("failure");
    req.max_polls = 2;
    let r = e.start_observation(req).await.unwrap();
    e.wait_for_idle().await.unwrap();
    let failed = e.get_observation(r.id).await.unwrap();
    assert_eq!(failed.state, OperationState::Dormant);
    assert_eq!(cp(&failed).next_block.as_deref(), Some("9007199254740993"));
    assert!(cp(&failed).logs.is_empty());
    assert_eq!(cp(&failed).last_error.unwrap().code, ErrorCode::RpcRejected);
    let continued = e
        .resume_observation(ResumeObservationRequest {
            operation_id: r.id,
            plan_digest: r.plan_digest,
            credential_ref: None,
        })
        .await
        .unwrap();
    e.wait_for_idle().await.unwrap();
    let done = e.get_observation(continued.id).await.unwrap();
    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(cp(&done).logs[0].block_number, "9007199254740993");
    assert!(cp(&done).last_error.is_none());
}
#[tokio::test]
async fn reorganized_checkpoint_stops_before_more_logs_and_requires_new_operation() {
    let dir = TempDir::new("observation-reorg");
    let calls = Arc::new(Calls::default());
    calls.tip.store(16, Ordering::SeqCst);
    let e = open(open_store(dir.path()).await, calls.clone()).await;
    let r = e.start_observation(request("reorg")).await.unwrap();
    await_cursor(&e, r.id, "17").await;
    e.cancel(r.id).await.unwrap();
    e.wait_for_idle().await.unwrap();
    calls.changed.store(true, Ordering::SeqCst);
    calls.tip.store(17, Ordering::SeqCst);
    let continued = e
        .resume_observation(ResumeObservationRequest {
            operation_id: r.id,
            plan_digest: r.plan_digest.clone(),
            credential_ref: None,
        })
        .await
        .unwrap();
    e.wait_for_idle().await.unwrap();
    let stopped = e.get_observation(continued.id).await.unwrap();
    assert_eq!(stopped.state, OperationState::Dormant);
    assert_eq!(cp(&stopped).stop_reason.as_deref(), Some("reorganization"));
    assert_eq!(cp(&stopped).next_block.as_deref(), Some("17"));
    assert_eq!(
        calls
            .reads
            .lock()
            .unwrap()
            .iter()
            .filter(|(m, _)| *m == RpcReadMethod::Logs)
            .count(),
        1
    );
    assert!(
        e.resume_observation(ResumeObservationRequest {
            operation_id: stopped.id,
            plan_digest: stopped.plan_digest,
            credential_ref: None
        })
        .await
        .is_err()
    );
}
#[tokio::test]
async fn pause_abandons_hanging_read_and_keeps_committed_anchor() {
    let dir = TempDir::new("observation-cancel");
    let calls = Arc::new(Calls::default());
    calls.tip.store(16, Ordering::SeqCst);
    calls.hang.store(true, Ordering::SeqCst);
    let e = open(open_store(dir.path()).await, calls.clone()).await;
    let r = e.start_observation(request("cancel")).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !calls
            .reads
            .lock()
            .unwrap()
            .iter()
            .any(|(m, _)| *m == RpcReadMethod::Logs)
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    e.cancel(r.id).await.unwrap();
    e.wait_for_idle().await.unwrap();
    let stopped = e.get_observation(r.id).await.unwrap();
    assert_eq!(stopped.state, OperationState::Dormant);
    assert_eq!(cp(&stopped).next_block.as_deref(), Some("16"));
    assert!(cp(&stopped).logs.is_empty());
    assert_eq!(calls.active.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn event_overflow_keeps_cursor_and_invalid_filters_do_not_execute() {
    let dir = TempDir::new("observation-limits");
    let calls = Arc::new(Calls::default());
    calls.tip.store(16, Ordering::SeqCst);
    let e = open(open_store(dir.path()).await, calls.clone()).await;
    for modify in [0, 1, 2, 3] {
        let mut req = request("invalid");
        match modify {
            0 => req.max_polls = 0,
            1 => req.poll_interval_ms = 999,
            2 => req.events = vec!["Unknown()".into()],
            _ => req.from_block = Some("18446744073709551616".into()),
        };
        assert!(e.start_observation(req).await.is_err());
    }
    assert!(calls.reads.lock().unwrap().is_empty());
    let mut req = request("overflow");
    req.from_block = Some("15".into());
    req.max_events = 1;
    let r = e.start_observation(req).await.unwrap();
    e.wait_for_idle().await.unwrap();
    let stopped = e.get_observation(r.id).await.unwrap();
    assert_eq!(stopped.state, OperationState::Dormant);
    assert_eq!(cp(&stopped).next_block.as_deref(), Some("15"));
    assert!(cp(&stopped).logs.is_empty());
    assert_eq!(cp(&stopped).stop_reason.as_deref(), Some("event_limit"));
}
#[tokio::test]
async fn crash_recovers_dormant_without_a_request_then_resumes_committed_anchor() {
    let dir = TempDir::new("observation-crash");
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "crash_child"])
        .env("BK_OBSERVATION_CRASH_DIR", dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    let calls = Arc::new(Calls::default());
    calls.tip.store(17, Ordering::SeqCst);
    let e = open(open_store(dir.path()).await, calls.clone()).await;
    let r = e.list_operations(None, 5).await.unwrap().remove(0);
    assert_eq!(r.state, OperationState::Dormant);
    assert_eq!(cp(&r).next_block.as_deref(), Some("16"));
    assert_eq!(cp(&r).polls_used, 1);
    assert!(calls.reads.lock().unwrap().is_empty());
    let continued = e
        .resume_observation(ResumeObservationRequest {
            operation_id: r.id,
            plan_digest: r.plan_digest,
            credential_ref: None,
        })
        .await
        .unwrap();
    e.wait_for_idle().await.unwrap();
    let done = e.get_observation(continued.id).await.unwrap();
    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(cp(&done).logs.len(), 2);
    assert_eq!(cp(&done).next_block.as_deref(), Some("18"));
}
#[tokio::test]
#[ignore = "subprocess fixture; invoked by crash recovery test"]
async fn crash_child() {
    let path = std::path::PathBuf::from(std::env::var_os("BK_OBSERVATION_CRASH_DIR").unwrap());
    let calls = Arc::new(Calls::default());
    calls.tip.store(16, Ordering::SeqCst);
    calls.crash.store(true, Ordering::SeqCst);
    let e = open(open_store(&path).await, calls).await;
    let mut req = request("crash");
    req.max_polls = 2;
    e.start_observation(req).await.unwrap();
    e.wait_for_idle().await.unwrap();
    panic!("crash stub was not reached");
}

#[tokio::test]
async fn global_capacity_is_reserved_without_queueing_and_timeout_remains_bounded() {
    let dir = TempDir::new("observation-capacity");
    let calls = Arc::new(Calls::default());
    calls.tip.store(16, Ordering::SeqCst);
    calls.hang.store(true, Ordering::SeqCst);
    let e = Engine::open(
        open_store(dir.path()).await,
        Arc::new(Factory(calls.clone())),
        Arc::new(SessionCredentialVault::bounded(128, 16384)),
        EngineConfig {
            max_concurrent_operations: 1,
            ..fast_config()
        },
    )
    .await
    .unwrap();
    let first = e.start_observation(request("capacity-one")).await.unwrap();
    let second = e.start_observation(request("capacity-two")).await.unwrap();
    assert_eq!(second.state, OperationState::Dormant);
    assert_eq!(cp(&second).polls_used, 0);
    assert_eq!(cp(&second).stop_reason.as_deref(), Some("capacity"));
    e.wait_for_idle().await.unwrap();
    let timed = e.get_observation(first.id).await.unwrap();
    assert_eq!(timed.state, OperationState::Dormant);
    assert_eq!(
        cp(&timed).last_error.unwrap().code,
        ErrorCode::RequestTimeout
    );
    assert_eq!(cp(&timed).next_block.as_deref(), Some("16"));
    assert_eq!(calls.active.load(Ordering::SeqCst), 0);
    calls.hang.store(false, Ordering::SeqCst);
    let continued = e
        .resume_observation(ResumeObservationRequest {
            operation_id: second.id,
            plan_digest: second.plan_digest,
            credential_ref: None,
        })
        .await
        .unwrap();
    await_cursor(&e, continued.id, "17").await;
    e.cancel(continued.id).await.unwrap();
    e.wait_for_idle().await.unwrap();
    assert_eq!(
        e.get_observation(continued.id).await.unwrap().state,
        OperationState::Dormant
    );
}

#[tokio::test]
async fn crash_between_linked_claim_and_launch_preserves_inherited_cursor_and_budget() {
    use engine::{
        domain::{
            observation::{ObservationContinuation, ObservationPlan},
            operation::{AdapterKind, EffectClass},
            plan::digest_hex,
        },
        ports::records::{ClaimRequest, RecordsPort},
    };
    let dir = TempDir::new("observation-claimed-continuation");
    let calls = Arc::new(Calls::default());
    calls.tip.store(16, Ordering::SeqCst);
    let store = open_store(dir.path()).await;
    let e = open(store.clone(), calls).await;
    let source = e.start_observation(request("claim-source")).await.unwrap();
    await_cursor(&e, source.id, "17").await;
    e.cancel(source.id).await.unwrap();
    e.wait_for_idle().await.unwrap();
    let source = e.get_observation(source.id).await.unwrap();
    let mut plan: ObservationPlan = serde_json::from_value(source.plan_snapshot.clone()).unwrap();
    plan.continuation = Some(ObservationContinuation {
        source_operation_id: source.id,
        checkpoint_digest: digest_hex(&serde_json::to_string(&cp(&source)).unwrap()),
    });
    let encoded = serde_json::to_string(&plan).unwrap();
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
    drop(e);
    drop(store);
    let calls = Arc::new(Calls::default());
    calls.tip.store(17, Ordering::SeqCst);
    let e = open(open_store(dir.path()).await, calls.clone()).await;
    let dormant = e.get_observation(child.id).await.unwrap();
    assert_eq!(dormant.state, OperationState::Dormant);
    assert_eq!(cp(&dormant), cp(&source));
    assert!(calls.reads.lock().unwrap().is_empty());
    let next = e
        .resume_observation(ResumeObservationRequest {
            operation_id: dormant.id,
            plan_digest: dormant.plan_digest,
            credential_ref: None,
        })
        .await
        .unwrap();
    e.wait_for_idle().await.unwrap();
    let done = e.get_observation(next.id).await.unwrap();
    assert_eq!(done.source_operation_id, Some(child.id));
    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(cp(&done).polls_used, 3);
    assert_eq!(cp(&done).logs.len(), 2);
    assert_eq!(cp(&done).next_block.as_deref(), Some("18"));
}

#[tokio::test]
async fn checkpoint_size_limit_preserves_prior_events_and_leaves_space_for_failure() {
    let dir = TempDir::new("observation-checkpoint-limit");
    let calls = Arc::new(Calls::default());
    calls.tip.store(2, Ordering::SeqCst);
    calls.payload_len.store(250000, Ordering::SeqCst);
    let e = open(open_store(dir.path()).await, calls.clone()).await;
    let mut req = request("large-events");
    req.from_block = Some("1".into());
    req.abi = r#"["event Notice(string value)"]"#.into();
    req.events = vec!["Notice(string)".into()];
    let r = e.start_observation(req).await.unwrap();
    await_cursor(&e, r.id, "3").await;
    calls.tip.store(3, Ordering::SeqCst);
    e.wait_for_idle().await.unwrap();
    let done = e.get_observation(r.id).await.unwrap();
    assert_eq!(done.state, OperationState::Dormant);
    assert_eq!(cp(&done).stop_reason.as_deref(), Some("record_limit"));
    assert_eq!(cp(&done).logs.len(), 2);
    assert_eq!(cp(&done).next_block.as_deref(), Some("3"));
    assert_eq!(
        cp(&done).last_error.unwrap().code,
        ErrorCode::ResponseTooLarge
    );
    assert!(done.result.unwrap().value.len() <= 512 * 1024);
}
