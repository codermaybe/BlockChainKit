//! Real bounded HTTP + durable Console lifecycle exercised only on loopback.
mod common;
use common::*;
use engine::{
    adapters::store::SqliteStore,
    domain::{
        error::ErrorCode,
        operation::{EffectClass, OperationState},
        rpc_console::{DescribeRpcConsoleRequest, StartRpcConsoleRequest, describe},
    },
    ports::records::RecordsPort,
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
struct Stub {
    url: String,
    requests: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Stub {
    fn new(reply: impl Fn(&Value) -> String + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, stopped) = (requests.clone(), stop.clone());
        let worker = std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                let Ok((mut socket, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                };
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut bytes = Vec::new();
                let request = loop {
                    let mut chunk = [0; 4096];
                    let count = socket.read(&mut chunk).unwrap();
                    assert!(count > 0 && bytes.len() < 2 * 1024 * 1024);
                    bytes.extend_from_slice(&chunk[..count]);
                    if let Some(at) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                        let header = String::from_utf8_lossy(&bytes[..at]).to_ascii_lowercase();
                        let length = header
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .unwrap()
                            .trim()
                            .parse::<usize>()
                            .unwrap();
                        if bytes.len() >= at + 4 + length {
                            break serde_json::from_slice::<Value>(&bytes[at + 4..at + 4 + length])
                                .unwrap();
                        }
                    }
                };
                seen.lock().unwrap().push(request.clone());
                let body = reply(&request);
                let _ = write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            }
        });
        Self {
            url,
            requests,
            stop,
            worker: Some(worker),
        }
    }
    fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}
impl Drop for Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.worker.take().unwrap().join().unwrap();
    }
}

fn request(endpoint: &str, method: &str, params: &str) -> StartRpcConsoleRequest {
    StartRpcConsoleRequest {
        request_id: "console-one".into(),
        endpoint: endpoint.into(),
        credential_ref: None,
        expected_network: "0x1".into(),
        method: method.into(),
        params_json: params.into(),
        confirmed: false,
    }
}
fn response(value: Value) -> String {
    json!({"jsonrpc":"2.0","id":1,"result":value}).to_string()
}
fn desc(
    method: &str,
    params: &str,
) -> Result<
    engine::domain::rpc_console::RpcConsoleDescription,
    engine::domain::error::StructuredError,
> {
    describe(DescribeRpcConsoleRequest {
        method: method.into(),
        params_json: params.into(),
    })
}

#[test]
fn classification_is_conservative_and_parameters_remain_exact() {
    assert_eq!(
        desc("eth_feeHistory", "[]").unwrap().effect_class,
        EffectClass::Read
    );
    assert_eq!(
        desc("anvil_setBalance", "[]").unwrap().effect_class,
        EffectClass::NodeAdministration
    );
    assert!(
        desc("vendor_getAnything", "[]")
            .unwrap()
            .requires_confirmation
    );
    assert!(
        desc("evm_mine_detailed", "[]")
            .unwrap()
            .requires_confirmation
    );
    assert_eq!(
        desc("vendor_getAnything", "[]").unwrap().effect_class,
        EffectClass::Unknown
    );
    for method in [
        "eth_sendRawTransaction",
        "eth_sendTransaction",
        "eth_signTypedData_v4",
        "personal_importRawKey",
        "wallet_sendCalls",
        "anvil_dumpState",
        "anvil_sendUnsignedTransaction",
        "vendor_sendRawTransaction",
    ] {
        assert!(desc(method, "[]").is_err(), "{method}");
    }
    for (method, params) in [
        ("eth_getBalance", "{}"),
        ("bad method", "[]"),
        ("eth_call", "[NaN]"),
    ] {
        assert!(desc(method, params).is_err());
    }
    assert!(desc("eth_call", &format!("[\"{}\"]", "x".repeat(65536))).is_err());
    assert!(
        desc("eth_feeHistory", "[18446744073709551617]")
            .unwrap()
            .params_json
            .contains("18446744073709551617")
    );
}

#[tokio::test]
async fn reads_preserve_wire_evidence_exact_numbers_and_idempotency_across_restart() {
    let stub = Stub::new(|req| {
        if req["method"] == "eth_chainId" {
            response(json!("0x1"))
        } else {
            r#"{"jsonrpc":"2.0","id":1,"result":{"large":18446744073709551617}}"#.into()
        }
    });
    let dir = TempDir::new("console-read");
    let engine = open_engine(
        open_store(dir.path()).await,
        config_with(4096, Duration::from_secs(2)),
    )
    .await;
    let req = request(&stub.url, "eth_feeHistory", "[18446744073709551617]");
    let (a, b) = tokio::join!(
        engine.start_rpc_console(req.clone()),
        engine.start_rpc_console(req.clone())
    );
    let a = a.unwrap();
    assert_eq!(a.id, b.unwrap().id);
    let done = until_terminal(&engine, a.id).await;
    assert_eq!(done.state, OperationState::Succeeded);
    assert!(
        done.result
            .as_ref()
            .unwrap()
            .value
            .contains("18446744073709551617")
    );
    assert_eq!(stub.count(), 2);
    assert!(
        stub.requests.lock().unwrap()[1]["params"]
            .to_string()
            .contains("18446744073709551617")
    );
    let mut conflict = req.clone();
    conflict.params_json = "[]".into();
    assert_eq!(
        engine.start_rpc_console(conflict).await.unwrap_err().code,
        ErrorCode::RequestIdConflict
    );
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    assert_eq!(engine.start_rpc_console(req).await.unwrap().id, done.id);
    assert_eq!(stub.count(), 2);
}

#[tokio::test]
async fn unsafe_methods_require_confirmation_and_wrong_identity_blocks_dispatch() {
    let stub = Stub::new(|_| response(json!("0x1")));
    let dir = TempDir::new("console-gates");
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    let mut req = request(&stub.url, "anvil_setBalance", "[]");
    assert_eq!(
        engine
            .start_rpc_console(req.clone())
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidRequest
    );
    assert_eq!(stub.count(), 0);
    req.confirmed = true;
    req.expected_network = "0x2".into();
    let start = engine.start_rpc_console(req).await.unwrap();
    let done = until_terminal(&engine, start.id).await;
    assert_eq!(done.error.unwrap().code, ErrorCode::IdentityMismatch);
    assert_eq!(stub.count(), 1);
}

#[tokio::test]
async fn effects_timeout_and_node_errors_remain_indeterminate_without_reexecution() {
    for rpc_error in [false, true] {
        let stub = Stub::new(move |req| {
            if req["method"] == "eth_chainId" {
                return response(json!("0x1"));
            }
            if rpc_error {
                return r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"partial failure"}}"#.into();
            }
            std::thread::sleep(Duration::from_millis(180));
            response(Value::Null)
        });
        let dir = TempDir::new("console-indeterminate");
        let engine = open_engine(
            open_store(dir.path()).await,
            config_with(4096, Duration::from_millis(70)),
        )
        .await;
        let mut req = request(&stub.url, "evm_increaseTime", "[1]");
        req.confirmed = true;
        let started = engine.start_rpc_console(req.clone()).await.unwrap();
        let done = until_state(&engine, started.id, OperationState::Indeterminate).await;
        assert_eq!(done.effect_class, EffectClass::NodeAdministration);
        assert_eq!(
            engine.start_rpc_console(req.clone()).await.unwrap().state,
            OperationState::Indeterminate
        );
        assert!(matches!(
            engine.cancel(done.id).await.unwrap(),
            engine::engine::CancelOutcome::TooLate(_)
        ));
        engine.wait_for_idle().await.unwrap();
        drop(engine);
        let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
        assert_eq!(
            engine.start_rpc_console(req).await.unwrap().state,
            OperationState::Indeterminate
        );
        assert_eq!(stub.count(), 2);
    }
}

#[tokio::test]
async fn successful_effect_has_a_durable_dispatch_checkpoint_and_large_response_artifact() {
    let stub = Stub::new(|req| {
        response(if req["method"] == "eth_chainId" {
            json!("0x1")
        } else {
            json!({"value":"x".repeat(9000)})
        })
    });
    let dir = TempDir::new("console-artifact");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store.clone(), config_with(64, Duration::from_secs(2))).await;
    let mut req = request(&stub.url, "vendor_custom", "[]");
    req.confirmed = true;
    let start = engine.start_rpc_console(req).await.unwrap();
    let done = until_terminal(&engine, start.id).await;
    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(done.effect_class, EffectClass::Unknown);
    let result = done.result.unwrap();
    assert!(result.value.len() < 1200);
    let artifact = result.artifact.unwrap();
    assert!(
        store
            .read_artifact(artifact.id)
            .await
            .unwrap()
            .unwrap()
            .1
            .len()
            > 9000
    );
    let trace = engine
        .trace_page(start.id, None, 100)
        .await
        .unwrap()
        .unwrap();
    let intent = trace
        .entries
        .iter()
        .find(|e| e.kind == engine::domain::trace::TraceKind::BroadcastIntent)
        .unwrap();
    let response = trace
        .entries
        .iter()
        .rfind(|e| e.kind == engine::domain::trace::TraceKind::RpcResponse)
        .unwrap();
    assert!(intent.seq < response.seq);
}

#[tokio::test]
async fn credential_echo_and_request_collisions_never_reach_disk() {
    let secret = "synthetic-console-session-secret";
    let stub = Stub::new(move |req| {
        response(if req["method"] == "eth_chainId" {
            json!("0x1")
        } else {
            json!({"echo":secret})
        })
    });
    let dir = TempDir::new("console-secret");
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    let mut req = request(
        &format!("{}?apikey={{credential}}", stub.url),
        "eth_blockNumber",
        "[]",
    );
    req.credential_ref = Some(
        engine
            .import_connection_credential(secret.into())
            .await
            .unwrap(),
    );
    let mut collision = req.clone();
    collision.params_json = json!([secret]).to_string();
    assert_eq!(
        engine.start_rpc_console(collision).await.unwrap_err().code,
        ErrorCode::InvalidRequest
    );
    assert_eq!(stub.count(), 0);
    let started = engine.start_rpc_console(req).await.unwrap();
    let done = until_terminal(&engine, started.id).await;
    assert_eq!(done.state, OperationState::Failed);
    assert!(!serde_json::to_string(&done).unwrap().contains(secret));
    assert!(
        !serde_json::to_string(&engine.trace_page(done.id, None, 100).await.unwrap())
            .unwrap()
            .contains(secret)
    );
}

#[tokio::test]
async fn cancellation_before_dispatch_prevents_effect_and_after_dispatch_cannot_recall_it() {
    for before in [true, false] {
        let stub = Stub::new(move |req| {
            if (req["method"] == "eth_chainId") == before {
                std::thread::sleep(Duration::from_millis(100));
            }
            response(if req["method"] == "eth_chainId" {
                json!("0x1")
            } else {
                Value::Null
            })
        });
        let dir = TempDir::new("console-cancel");
        let mut config = config_with(4096, Duration::from_secs(2));
        config.cancel_grace = Duration::from_millis(1);
        let engine = open_engine(open_store(dir.path()).await, config).await;
        let mut req = request(&stub.url, "anvil_setBalance", "[]");
        req.confirmed = true;
        let started = engine.start_rpc_console(req).await.unwrap();
        while stub.count() < if before { 1 } else { 2 } {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let cancel = engine.cancel(started.id).await.unwrap();
        let done = until_terminal(&engine, started.id).await;
        if before {
            assert_eq!(done.state, OperationState::Cancelled);
            assert_eq!(stub.count(), 1);
        } else {
            assert!(matches!(cancel, engine::engine::CancelOutcome::TooLate(_)));
            assert_eq!(done.state, OperationState::Succeeded);
            assert_eq!(stub.count(), 2);
        }
    }
}

#[tokio::test]
async fn recovery_marks_a_dispatched_console_request_uncertain_and_never_executes_it() {
    let dir = TempDir::new("console-recovery");
    drop(SqliteStore::open(dir.path()).unwrap());
    {
        let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
        conn.execute_batch(r#"INSERT INTO operation (id,request_id,plan_digest,plan_snapshot,state,effect_class,adapter_kind,created_at,updated_at,last_event_seq) VALUES (1,'console-crash','digest','{"kind":"rpc_console"}','broadcasting','node_administration','json_rpc',1,1,0);"#).unwrap();
    }
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    assert_eq!(
        engine
            .get_operation(engine::domain::operation::OperationId(1))
            .await
            .unwrap()
            .unwrap()
            .state,
        OperationState::Indeterminate
    );
}

#[test]
fn local_shortcuts_construct_exact_units_and_bounded_arguments() {
    use engine::{
        domain::rpc_console::DevNodeAction, interface::rpc_console::describe_dev_node_action,
    };
    let address = "0x0000000000000000000000000000000000000001".to_string();
    let value = describe_dev_node_action(DevNodeAction::SetBalance {
        address: address.clone(),
        ether: "1.000000000000000001".into(),
    })
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&value.params_json).unwrap(),
        json!([address, "0xde0b6b3a7640001"])
    );
    let slot = describe_dev_node_action(DevNodeAction::SetStorage {
        address,
        slot: "2".into(),
        value: "9007199254740993".into(),
    })
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&slot.params_json).unwrap()[2],
        format!("0x{:064x}", 9007199254740993u64)
    );
    assert!(
        describe_dev_node_action(DevNodeAction::IncreaseTime {
            seconds: "315360001".into()
        })
        .is_err()
    );
    assert!(
        describe_dev_node_action(DevNodeAction::Revert {
            snapshot_id: "-1".into()
        })
        .is_err()
    );
}

#[test]
fn response_annotations_keep_large_json_numbers_hex_and_paths_exact() {
    use engine::{
        domain::rpc_console::InspectRpcJsonRequest, interface::rpc_console::inspect_rpc_json,
    };
    let result = inspect_rpc_json(InspectRpcJsonRequest {
        json: r#"{"amount":9007199254740993,"a.b":["0x12a05f200","0xzz"]}"#.into(),
    })
    .unwrap();
    assert!(result.formatted_json.contains("9007199254740993"));
    assert_eq!(
        result
            .segments
            .iter()
            .map(|part| part.text.as_str())
            .collect::<String>(),
        result.formatted_json
    );
    let hex = result
        .segments
        .iter()
        .find(|part| part.decimal.is_some())
        .unwrap();
    assert_eq!(hex.decimal.as_deref(), Some("5000000000"));
    assert_eq!(hex.path.as_deref(), Some("$[\"a.b\"][0]"));
    assert!(
        inspect_rpc_json(InspectRpcJsonRequest {
            json: "x".repeat(256 * 1024 + 1)
        })
        .is_err()
    );
}

#[tokio::test]
async fn typed_dev_actions_require_loopback_local_identity_and_one_explicit_authorization() {
    use engine::domain::rpc_console::{DevNodeAction, StartDevNodeRequest};
    let stub = Stub::new(|req| {
        response(if req["method"] == "eth_chainId" {
            json!("0x7a69")
        } else {
            json!("0x1")
        })
    });
    let dir = TempDir::new("dev-node");
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    let mut request = StartDevNodeRequest {
        request_id: "dev-snapshot-once".into(),
        endpoint: stub.url.clone(),
        expected_network: "0x7a69".into(),
        action: DevNodeAction::Snapshot,
        confirmed: false,
    };
    assert!(engine.start_dev_node_action(request.clone()).await.is_err());
    request.confirmed = true;
    request.expected_network = "0x1".into();
    assert!(engine.start_dev_node_action(request.clone()).await.is_err());
    request.expected_network = "0x7a69".into();
    for endpoint in [
        "https://example.invalid",
        "http://localhost.evil.invalid",
        "http://127.0.0.1:1/?token=value",
        "http://user@127.0.0.1:1",
    ] {
        request.endpoint = endpoint.into();
        assert!(engine.start_dev_node_action(request.clone()).await.is_err());
    }
    assert_eq!(stub.count(), 0);
    request.endpoint = stub.url.clone();
    let started = engine.start_dev_node_action(request.clone()).await.unwrap();
    assert_eq!(
        until_terminal(&engine, started.id).await.state,
        OperationState::Succeeded
    );
    assert_eq!(
        engine.start_dev_node_action(request).await.unwrap().id,
        started.id
    );
    assert_eq!(stub.count(), 2);
    assert_eq!(engine.recent_rpc_console().await.unwrap().len(), 1);
}

#[tokio::test]
async fn console_session_history_is_bounded_and_reopen_does_not_replay() {
    let stub = Stub::new(|req| {
        response(if req["method"] == "eth_chainId" {
            json!("0x1")
        } else {
            json!("0x2")
        })
    });
    let dir = TempDir::new("console-recent");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store.clone(), fast_config()).await;
    for index in 0..17 {
        let mut input = request(&stub.url, "eth_blockNumber", "[]");
        input.request_id = format!("history-{index}");
        let record = engine.start_rpc_console(input).await.unwrap();
        until_terminal(&engine, record.id).await;
    }
    let history = engine.recent_rpc_console().await.unwrap();
    assert_eq!(history.len(), 15);
    assert_eq!(history[0].request_id, "history-16");
    assert_eq!(history[14].request_id, "history-2");
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let reopened = open_engine(store, fast_config()).await;
    assert!(reopened.recent_rpc_console().await.unwrap().is_empty());
    assert_eq!(stub.count(), 34);
}

#[tokio::test]
async fn simulation_projects_owned_large_evidence_without_reexecuting_requests() {
    use engine::domain::debug_simulation::ReadDebugSimulationRequest;
    const ADDRESS: &str = "0x1111111111111111111111111111111111111111";
    let stub = Stub::new(|req| match req["method"].as_str() {
        Some("eth_chainId") => response(json!("0x1")),
        Some("debug_traceCall") => response(json!({
            "pre": {ADDRESS: {"balance":"0x20000000000001", "nonce": 2, "storage":{"0x1":"0x7"}}},
            "post": {ADDRESS: {"balance":"0x20000000000000", "storage":{"0x2":"0x9"}}}
        })),
        _ => panic!("unexpected request"),
    });
    let dir = TempDir::new("simulation-projection");
    let engine = open_engine(open_store(dir.path()).await, config_with(64, Duration::from_secs(2))).await;
    let params = json!([{"to":ADDRESS,"data":"0x","value":"0x0"},"latest",{"tracer":"prestateTracer","tracerConfig":{"diffMode":true,"disableCode":true}}]).to_string();
    let started = engine.start_rpc_console(request(&stub.url, "debug_traceCall", &params)).await.unwrap();
    let done = until_terminal(&engine, started.id).await;
    assert_eq!(done.state, OperationState::Succeeded);
    assert!(done.result.as_ref().unwrap().artifact.is_some());
    let before = stub.count();
    let page = engine.read_debug_simulation(ReadDebugSimulationRequest { operation_id: done.id.0, offset: 0, limit: 1, watches: vec![] }).await.unwrap();
    assert_eq!(page.total_changes, 3);
    assert_eq!(page.changes[0].before.as_deref(), Some("9007199254740993"));
    assert_eq!(page.changes[0].delta.as_deref(), Some("-1"));
    assert_eq!(page.next_offset, Some(1));
    assert!(page.artifact.is_some());
    let page = engine.read_debug_simulation(ReadDebugSimulationRequest { operation_id: done.id.0, offset: 1, limit: 2, watches: vec![] }).await.unwrap();
    assert_eq!(page.changes[0].field, "storage");
    assert_eq!(page.changes[1].field, "storage");
    assert_eq!(page.next_offset, None);
    assert_eq!(stub.count(), before);
    let invalid = engine.read_debug_simulation(ReadDebugSimulationRequest { operation_id: done.id.0 + 100, offset: 0, limit: 1, watches: vec![] }).await.unwrap_err();
    assert_eq!(invalid.code, ErrorCode::UnknownOperation);
}

#[tokio::test]
async fn simulate_v1_is_read_only_and_returns_inner_reverts_as_evidence() {
    use engine::domain::debug_simulation::ReadDebugSimulationRequest;
    let stub = Stub::new(|req| match req["method"].as_str() {
        Some("eth_chainId") => response(json!("0x1")),
        Some("eth_simulateV1") => response(json!([{"calls":[{"status":"0x0","gasUsed":"0x5208","returnData":"0x","error":{"code":3,"message":"reverted","data":"0xdeadbeef"}}]}])),
        _ => panic!("unexpected request"),
    });
    let dir = TempDir::new("simulate-v1-read");
    let engine = open_engine(open_store(dir.path()).await, config_with(4096, Duration::from_secs(2))).await;
    let description = desc("eth_simulateV1", "[]").unwrap();
    assert_eq!(description.effect_class, EffectClass::Read);
    assert!(!description.requires_confirmation);
    let started = engine.start_rpc_console(request(&stub.url,"eth_simulateV1","[]")).await.unwrap();
    let done = until_terminal(&engine, started.id).await;
    let page = engine.read_debug_simulation(ReadDebugSimulationRequest { operation_id: done.id.0, offset: 0, limit: 50, watches: vec![] }).await.unwrap();
    assert_eq!(page.calls[0].status, "failed");
    assert_eq!(page.calls[0].revert_data.as_deref(), Some("0xdeadbeef"));
    assert_eq!(page.calls[0].gas_used, "21000");
}
