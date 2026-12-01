//! Offline tests of one selected ABI, strict evidence, and durable debug operations.
mod common;
use common::*;
use engine::{
    adapters::{
        abi_files::LocalAbiFiles, credentials::SessionCredentialVault,
        factory::DefaultChainFactory, store::SqliteStore,
    },
    domain::{
        abi_directory::{ReadDirectoryAbiRequest, ScanAbiDirectoryRequest},
        error::ErrorCode,
        operation::OperationState,
        transaction_debug::StartTransactionDebugRequest,
    },
    engine::{Engine, EngineConfig, ExternalServices},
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
fn envelope(value: Value) -> String {
    json!({"jsonrpc":"2.0","id":1,"result":value}).to_string()
}
fn hash(n: u32) -> String {
    format!("0x{n:064x}")
}
const FOCUS: &str = "0x1111111111111111111111111111111111111111";
const ABI: &str = r#"["function inspect(uint256 amount)","event Changed(address indexed owner,uint256 amount)","error Denied(address caller,uint256 required)"]"#;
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

fn input() -> String {
    engine::adapters::evm_abi::encode_contract_call(
        ABI,
        "inspect(uint256)",
        &[u128::MAX.to_string()],
    )
    .unwrap()
}
fn transaction(mined: bool) -> Value {
    json!({"hash":hash(1),"from":"0x2222222222222222222222222222222222222222","to":FOCUS,"nonce":"0x1","value":"0x0","gas":"0x186a0","gasPrice":"0x1","input":input(),"blockNumber":mined.then_some("0x10"),"blockHash":mined.then(||hash(2)),"transactionIndex":mined.then_some("0x0")})
}
fn log(index: u32) -> Value {
    json!({"address":FOCUS,"logIndex":format!("0x{index:x}"),"blockHash":hash(2),"blockNumber":"0x10","transactionHash":hash(1),"transactionIndex":"0x0","topics":[format!("{:#x}",alloy_primitives::keccak256("Changed(address,uint256)")),format!("0x{:064x}",3)],"data":format!("0x{:064x}",u128::MAX),"removed":false})
}
fn receipt(success: bool, logs: Value) -> Value {
    json!({"transactionHash":hash(1),"blockNumber":"0x10","blockHash":hash(2),"transactionIndex":"0x0","status":if success {"0x1"}else{"0x0"},"gasUsed":"0x5208","effectiveGasPrice":"0x1","contractAddress":null,"logs":logs})
}
fn trace(output: &str) -> Value {
    json!({"type":"CALL","from":"0x2222222222222222222222222222222222222222","to":FOCUS,"input":input(),"value":"0x0","error":"execution reverted","output":output})
}
fn serve(tx: Value, receipt: Value, trace: Value) -> Stub {
    Stub::new(move |req| {
        envelope(match req["method"].as_str().unwrap() {
            "eth_chainId" => json!("0x1"),
            "eth_getTransactionByHash" => tx.clone(),
            "eth_getTransactionReceipt" => receipt.clone(),
            "debug_traceTransaction" => trace.clone(),
            other => panic!("unexpected {other}"),
        })
    })
}
async fn open(root: &std::path::Path, config: EngineConfig) -> Arc<Engine> {
    Engine::open_with_services(
        Arc::new(SqliteStore::open(root).unwrap()),
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(128, 16384)),
        ExternalServices {
            abi_files: Some(Arc::new(LocalAbiFiles)),
            ..ExternalServices::default()
        },
        config,
    )
    .await
    .unwrap()
}
async fn request(
    engine: &Engine,
    files: &std::path::Path,
    endpoint: &str,
    trace: bool,
) -> StartTransactionDebugRequest {
    std::fs::write(files.join("Token.json"), ABI).unwrap();
    let scan = engine
        .scan_abi_directory(ScanAbiDirectoryRequest {
            root: files.to_str().unwrap().into(),
        })
        .await
        .unwrap();
    StartTransactionDebugRequest {
        request_id: "debug-one".into(),
        endpoint: endpoint.into(),
        credential_ref: None,
        expected_network: "0x1".into(),
        hash: hash(1),
        focus_address: FOCUS.into(),
        abi: ReadDirectoryAbiRequest {
            scan_id: scan.scan_id,
            relative_path: scan.entries[0].relative_path.clone(),
            expected_file_digest: scan.entries[0].file_digest.clone(),
        }
        .into(),
        trace,
        bindings: vec![],
    }
}
async fn result(
    engine: &Engine,
    request: StartTransactionDebugRequest,
) -> (engine::domain::operation::OperationRecord, Value) {
    let started = engine.start_transaction_debug(request).await.unwrap();
    let done = until_terminal(engine, started.id).await;
    assert_eq!(done.state, OperationState::Succeeded, "{:?}", done.error);
    let typed = engine::interface::operation_dto(&done)
        .result
        .unwrap()
        .transaction_debug
        .unwrap();
    let result = serde_json::to_value(typed).unwrap();
    (done, result)
}

#[tokio::test]
async fn input_individual_logs_and_frozen_abi_survive_file_change_and_restart() {
    let mut unknown = log(1);
    unknown["topics"][0] = json!(hash(99));
    let mut foreign = log(2);
    foreign["address"] = json!("0x4444444444444444444444444444444444444444");
    let mut malformed = log(3);
    malformed["data"] = json!("0xzz");
    let mut inconsistent = log(4);
    inconsistent["transactionHash"] = json!(hash(7));
    let logs = json!([
        log(0),
        unknown,
        foreign,
        malformed,
        inconsistent,
        log(5),
        log(5)
    ]);
    let stub = serve(transaction(true), receipt(false, logs.clone()), Value::Null);
    let data = TempDir::new("debug-data");
    let files = TempDir::new("debug-files");
    let engine = open(data.path(), config_with(1, Duration::from_secs(2))).await;
    let req = request(&engine, files.path(), &stub.url, false).await;
    let (done, value) = result(&engine, req.clone()).await;
    assert_eq!(
        value["input"]["decoded"]["parameters"][0]["value"],
        u128::MAX.to_string()
    );
    assert_eq!(value["events"][0]["decode"]["status"], "decoded");
    for (index, kind) in [
        (1, "unknown_selector"),
        (2, "address_mismatch"),
        (3, "malformed_data"),
        (4, "malformed_log"),
        (5, "malformed_log"),
        (6, "malformed_log"),
    ] {
        assert_eq!(value["events"][index]["decode"]["error"]["kind"], kind);
        assert_eq!(value["events"][index]["raw"], logs[index]);
    }
    assert_eq!(value["error"]["status"], "not_requested");
    assert!(
        done.plan_snapshot
            .to_string()
            .contains("inspect(uint256 amount)")
    );
    assert_eq!(stub.count(), 3);
    std::fs::write(files.path().join("Token.json"), "[]").unwrap();
    engine
        .scan_abi_directory(ScanAbiDirectoryRequest {
            root: files.path().to_str().unwrap().into(),
        })
        .await
        .unwrap();
    assert_eq!(
        engine
            .start_transaction_debug(req.clone())
            .await
            .unwrap()
            .id,
        done.id
    );
    let mut conflict = req.clone();
    conflict.trace = true;
    assert_eq!(
        engine
            .start_transaction_debug(conflict)
            .await
            .unwrap_err()
            .code,
        ErrorCode::RequestIdConflict
    );
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let engine = open(data.path(), fast_config()).await;
    assert_eq!(
        engine.start_transaction_debug(req).await.unwrap().result,
        done.result
    );
    assert_eq!(stub.count(), 3);
    let evidence = engine
        .trace_page(done.id, None, 100)
        .await
        .unwrap()
        .unwrap();
    assert!(
        evidence
            .entries
            .iter()
            .filter(|e| e.kind == engine::domain::trace::TraceKind::ArtifactStored)
            .count()
            >= 2
    );
}

#[tokio::test]
async fn trace_runs_for_explicitly_requested_successful_or_failed_mined_receipts() {
    for (tx, receipt, trace_requested, status, count) in [
        (Value::Null, Value::Null, true, "not_needed", 3),
        (transaction(false), Value::Null, true, "not_needed", 3),
        (transaction(true), Value::Null, true, "not_needed", 3),
        (
            transaction(true),
            receipt(true, json!([])),
            true,
            "not_needed",
            4,
        ),
        (
            transaction(true),
            receipt(false, json!([])),
            false,
            "not_requested",
            3,
        ),
        (
            transaction(true),
            receipt(false, json!([])),
            true,
            "decoded",
            4,
        ),
    ] {
        let panic = format!("0x4e487b71{:064x}", 17);
        let mut traced = trace(&panic);
        if receipt["status"] == "0x1" {
            traced.as_object_mut().unwrap().remove("error");
            traced["output"] = json!("0x");
        }
        let stub = serve(tx, receipt, traced);
        let data = TempDir::new("debug-gating-data");
        let files = TempDir::new("debug-gating-files");
        let engine = open(data.path(), config_with(4096, Duration::from_secs(2))).await;
        let req = request(&engine, files.path(), &stub.url, trace_requested).await;
        let (_, value) = result(&engine, req).await;
        assert_eq!(value["error"]["status"], status);
        if count == 4 && status == "not_needed" {
            assert_eq!(value["call_trace"]["root"]["output"]["status"], "decoded");
        }
        assert_eq!(stub.count(), count);
        if count == 4 {
            if status == "decoded" {
                assert_eq!(
                    value["error"]["decode"]["decoded"]["signature"],
                    "Panic(uint256)"
                );
            }
            assert_eq!(
                stub.requests.lock().unwrap()[3]["params"],
                json!([hash(1),{"tracer":"callTracer","timeout":"5s","tracerConfig":{"onlyTopCall":false}}])
            );
        }
    }
}

#[tokio::test]
async fn unavailable_empty_unknown_and_malformed_trace_keep_transaction_and_receipt() {
    for mode in ["rpc_error", "empty", "unknown", "mismatch", "malformed"] {
        let stub = Stub::new(move |req| {
            if req["method"] == "debug_traceTransaction" {
                return match mode {
                    "rpc_error"=>json!({"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"trace disabled","data":{"provider":"offline-stub"}}}).to_string(),
                    "empty"=>envelope(trace("0x")),
                    "unknown"=>envelope(trace("0x12345678")),
                    "mismatch"=>{let mut v=trace("0x12345678");v["input"]=json!("0x");envelope(v)},
                    _=>envelope(json!("not a trace")),
                };
            }
            envelope(match req["method"].as_str().unwrap() {
                "eth_chainId" => json!("0x1"),
                "eth_getTransactionByHash" => transaction(true),
                "eth_getTransactionReceipt" => receipt(false, json!([log(0)])),
                _ => panic!("unexpected"),
            })
        });
        let data = TempDir::new("debug-trace-errors-data");
        let files = TempDir::new("debug-trace-errors-files");
        let engine = open(data.path(), config_with(1, Duration::from_secs(2))).await;
        let req = request(&engine, files.path(), &stub.url, true).await;
        let (done, value) = result(&engine, req).await;
        assert_eq!(value["inspection"]["state"], "mined");
        assert_eq!(value["input"]["status"], "decoded");
        assert_eq!(value["events"][0]["decode"]["status"], "decoded");
        assert_ne!(value["error"]["status"], "decoded");
        assert_eq!(stub.count(), 4);
        if mode == "rpc_error" {
            let journal = engine
                .trace_page(done.id, None, 100)
                .await
                .unwrap()
                .unwrap();
            assert!(
                journal
                    .entries
                    .iter()
                    .any(|e| e.kind == engine::domain::trace::TraceKind::RpcError)
            );
        }
    }
}

#[tokio::test]
async fn different_top_call_target_cannot_use_the_focus_abi_for_input_or_custom_error() {
    let mut tx = transaction(true);
    tx["to"] = json!("0x4444444444444444444444444444444444444444");
    let mut traced = trace("0x12345678");
    traced["to"] = tx["to"].clone();
    let stub = serve(tx, receipt(false, json!([])), traced);
    let data = TempDir::new("debug-address-data");
    let files = TempDir::new("debug-address-files");
    let engine = open(data.path(), config_with(4096, Duration::from_secs(2))).await;
    let req = request(&engine, files.path(), &stub.url, true).await;
    let (_, value) = result(&engine, req).await;
    assert_eq!(value["input"]["error"]["kind"], "address_mismatch");
    assert_eq!(value["error"]["error"]["kind"], "address_mismatch");
}

#[tokio::test]
async fn decoded_credential_collision_cannot_reach_persistent_result_or_trace() {
    use engine::domain::connection::{
        BindConnectionCredentialRequest, ConnectionFamily, ConnectionProfile,
    };
    let mut tx = transaction(true);
    tx["input"] = json!(
        engine::adapters::evm_abi::encode_contract_call(
            ABI,
            "inspect(uint256)",
            &["20015998343868".into()]
        )
        .unwrap()
    );
    let stub = serve(tx, receipt(false, json!([])), Value::Null);
    let data = TempDir::new("debug-secret-data");
    let files = TempDir::new("debug-secret-files");
    let engine = open(data.path(), config_with(4096, Duration::from_secs(2))).await;
    let endpoint = format!("{}?key={{credential}}", stub.url);
    let req = request(&engine, files.path(), &endpoint, false).await;
    engine
        .bind_connection_credential(BindConnectionCredentialRequest {
            profile: ConnectionProfile {
                family: ConnectionFamily::EvmRpc,
                endpoint,
            },
            credential: "20015998343868".into(),
        })
        .await
        .unwrap();
    let start = engine.start_transaction_debug(req).await.unwrap();
    let done = until_terminal(&engine, start.id).await;
    assert_eq!(done.state, OperationState::Failed);
    assert!(done.result.is_none());
    assert!(
        !serde_json::to_string(&engine.trace_page(done.id, None, 100).await.unwrap())
            .unwrap()
            .contains("20015998343868")
    );
    assert!(
        !serde_json::to_string(&done)
            .unwrap()
            .contains("20015998343868")
    );
}

#[tokio::test]
async fn concurrent_duplicate_requests_and_stale_new_selection_cannot_repeat_rpc() {
    let stub = serve(transaction(true), receipt(true, json!([])), Value::Null);
    let data = TempDir::new("debug-id-data");
    let files = TempDir::new("debug-id-files");
    let engine = open(data.path(), config_with(4096, Duration::from_secs(2))).await;
    let req = request(&engine, files.path(), &stub.url, false).await;
    let (a, b) = tokio::join!(
        engine.start_transaction_debug(req.clone()),
        engine.start_transaction_debug(req.clone())
    );
    assert_eq!(a.as_ref().unwrap().id, b.unwrap().id);
    until_terminal(&engine, a.unwrap().id).await;
    assert_eq!(stub.count(), 3);
    engine
        .scan_abi_directory(ScanAbiDirectoryRequest {
            root: files.path().to_str().unwrap().into(),
        })
        .await
        .unwrap();
    let mut stale = req;
    stale.request_id = "new-debug".into();
    assert_eq!(
        engine
            .start_transaction_debug(stale)
            .await
            .unwrap_err()
            .detail["kind"],
        "stale"
    );
    assert_eq!(stub.count(), 3);
}

#[tokio::test]
async fn malformed_input_is_an_individual_error_without_discarding_receipt_logs() {
    let mut tx = transaction(true);
    tx["input"] = json!("0xnot-even-hex");
    let stub = serve(tx, receipt(false, json!([log(0)])), Value::Null);
    let data = TempDir::new("debug-invalid-input-data");
    let files = TempDir::new("debug-invalid-input-files");
    let engine = open(data.path(), config_with(4096, Duration::from_secs(2))).await;
    let req = request(&engine, files.path(), &stub.url, false).await;
    let (_, value) = result(&engine, req).await;
    assert_eq!(value["input"]["error"]["kind"], "malformed_data");
    assert_eq!(value["input"]["raw"], "0xnot-even-hex");
    assert_eq!(
        value["inspection"]["transaction"]["input"],
        "0xnot-even-hex"
    );
    assert_eq!(value["events"][0]["decode"]["status"], "decoded");
}

#[tokio::test]
async fn trace_timeout_retains_earlier_facts_and_cancellation_does_not_retry() {
    for cancel in [false, true] {
        let stub = Stub::new(move |req| {
            envelope(match req["method"].as_str().unwrap() {
                "eth_chainId" => json!("0x1"),
                "eth_getTransactionByHash" => transaction(true),
                "eth_getTransactionReceipt" => receipt(false, json!([log(0)])),
                "debug_traceTransaction" => {
                    std::thread::sleep(Duration::from_millis(300));
                    trace("0x")
                }
                _ => panic!("unexpected"),
            })
        });
        let data = TempDir::new("debug-timeout-data");
        let files = TempDir::new("debug-timeout-files");
        let mut config = config_with(1, Duration::from_millis(100));
        config.cancel_grace = Duration::from_millis(1);
        let engine = open(data.path(), config).await;
        let req = request(&engine, files.path(), &stub.url, true).await;
        let started = engine.start_transaction_debug(req).await.unwrap();
        if cancel {
            while stub.count() < 4 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            engine.cancel(started.id).await.unwrap();
        }
        let done = until_terminal(&engine, started.id).await;
        if cancel {
            assert_eq!(done.state, OperationState::Cancelled);
            assert!(done.result.is_none());
        } else {
            assert_eq!(done.state, OperationState::Succeeded);
            let value: Value = serde_json::from_str(&done.result.unwrap().value).unwrap();
            assert_eq!(value["input"]["status"], "decoded");
            assert_eq!(value["events"][0]["decode"]["status"], "decoded");
            assert_eq!(value["error"]["status"], "unavailable");
        }
        engine.wait_for_idle().await.unwrap();
        assert_eq!(stub.count(), 4);
        assert!(
            engine
                .trace_page(started.id, None, 100)
                .await
                .unwrap()
                .unwrap()
                .entries
                .iter()
                .any(|e| e.kind == engine::domain::trace::TraceKind::ArtifactStored)
        );
    }
}

#[tokio::test]
async fn unsent_call_trace_freezes_exact_overrides_and_abi_then_replays_without_filesystem_reads() {
    use engine::domain::transaction_debug::{
        ContractCallDraft, StartCallDebugRequest, StateOverride, StorageOverride,
    };
    let stub = Stub::new(|req| {
        envelope(match req["method"].as_str().unwrap() {
            "eth_chainId" => json!("0x1"),
            "debug_traceCall" => {
                json!({"type":"CALL","from":req["params"][0]["from"],"to":req["params"][0]["to"],"input":req["params"][0]["data"],"output":"0x","gas":"0x10000","gasUsed":"0x100","value":"0x0"})
            }
            other => panic!("unexpected write or fallback method: {other}"),
        })
    });
    let data = TempDir::new("call-debug-data");
    let files = TempDir::new("call-debug-files");
    let engine = open(data.path(), config_with(4096, Duration::from_secs(2))).await;
    let selection = request(&engine, files.path(), &stub.url, false).await.abi;
    let call = StartCallDebugRequest {
        request_id: "call-debug-one".into(),
        endpoint: stub.url.clone(),
        credential_ref: None,
        expected_network: "0x1".into(),
        abi: selection.clone(),
        bindings: vec![],
        call: ContractCallDraft {
            function: "inspect(uint256)".into(),
            args: vec!["9007199254740993".into()],
            address: FOCUS.into(),
            from: Some(format!("0x{}", "22".repeat(20))),
            block: "9007199254740993".into(),
            value: "0".into(),
            state_overrides: vec![StateOverride {
                address: FOCUS.into(),
                balance: Some("9007199254740993".into()),
                nonce: None,
                code: None,
                state_diff: vec![StorageOverride {
                    slot: "1".into(),
                    value: "2".into(),
                }],
            }],
        },
    };
    let started = engine.start_call_debug(call.clone()).await.unwrap();
    let done = until_terminal(&engine, started.id).await;
    assert_eq!(done.state, OperationState::Succeeded, "{:?}", done.error);
    let result: Value = serde_json::from_str(&done.result.unwrap().value).unwrap();
    assert_eq!(
        result["call_trace"]["root"]["input"]["decoded"]["parameters"][0]["value"],
        "9007199254740993"
    );
    assert_eq!(result["call_trace"]["root"]["output"]["status"], "decoded");
    let requests = stub.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1]["method"], "debug_traceCall");
    assert_eq!(requests[1]["params"][1], "0x20000000000001");
    assert_eq!(
        requests[1]["params"][2]["stateOverrides"][FOCUS]["balance"],
        "0x20000000000001"
    );
    assert_eq!(
        requests[1]["params"][2]["stateOverrides"][FOCUS]["stateDiff"][format!("0x{:064x}", 1)],
        format!("0x{:064x}", 2)
    );
    assert_eq!(
        requests[1]["params"][2]["tracerConfig"]["onlyTopCall"],
        false
    );
    let engine::domain::transaction_debug::DebugAbiInput::Directory(selection) = selection else {
        panic!("directory fixture");
    };
    std::fs::write(files.path().join(&selection.relative_path), "changed").unwrap();
    assert_eq!(
        engine.start_call_debug(call.clone()).await.unwrap().id,
        started.id
    );
    assert_eq!(stub.count(), 2);
    let mut conflict = call;
    conflict.call.state_overrides[0].balance = Some("1".into());
    assert_eq!(
        engine.start_call_debug(conflict).await.unwrap_err().code,
        ErrorCode::RequestIdConflict
    );
}

#[tokio::test]
async fn unsupported_trace_call_retains_rpc_error_without_retry_or_sending() {
    use engine::domain::transaction_debug::{ContractCallDraft, StartCallDebugRequest};
    let stub = Stub::new(|req| {
        match req["method"].as_str().unwrap() {
        "eth_chainId"=>envelope(json!("0x1")),
        "debug_traceCall"=>json!({"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"traceCall unavailable"}}).to_string(),
        other=>panic!("unexpected fallback: {other}"),
    }
    });
    let data = TempDir::new("call-debug-unavailable-data");
    let files = TempDir::new("call-debug-unavailable-files");
    let engine = open(data.path(), config_with(4096, Duration::from_secs(2))).await;
    let selection = request(&engine, files.path(), &stub.url, false).await.abi;
    let call = StartCallDebugRequest {
        request_id: "call-debug-unavailable".into(),
        endpoint: stub.url.clone(),
        credential_ref: None,
        expected_network: "0x1".into(),
        abi: selection,
        bindings: vec![],
        call: ContractCallDraft {
            function: "inspect(uint256)".into(),
            args: vec!["1".into()],
            address: FOCUS.into(),
            from: None,
            block: "latest".into(),
            value: "0".into(),
            state_overrides: vec![],
        },
    };
    let started = engine.start_call_debug(call).await.unwrap();
    let done = until_terminal(&engine, started.id).await;
    assert_eq!(done.state, OperationState::Succeeded);
    let result: Value = serde_json::from_str(&done.result.unwrap().value).unwrap();
    assert_eq!(result["call_trace"]["error"]["kind"], "trace_rpc_error");
    assert_eq!(stub.count(), 2);
    let trace = engine
        .trace_page(done.id, None, 100)
        .await
        .unwrap()
        .unwrap();
    assert!(
        trace
            .entries
            .iter()
            .any(|entry| entry.kind == engine::domain::trace::TraceKind::RpcError)
    );
}

#[tokio::test]
async fn deployment_selection_revalidates_chain_and_source_digest_without_saving_targets() {
    use engine::domain::abi_directory::ReadDirectoryDeploymentRequest;
    let data = TempDir::new("deployments-data");
    let files = TempDir::new("deployments-files");
    let engine = open(data.path(), config_with(4096, Duration::from_secs(2))).await;
    std::fs::write(
        files.path().join("Vault.json"),
        json!({"abi":[],"contractName":"Vault"}).to_string(),
    )
    .unwrap();
    let relative = "run-latest.json";
    let path = files.path().join(relative);
    std::fs::write(&path,json!({"chain":1,"transactions":[{"transactionType":"CREATE","contractName":"Vault","contractAddress":FOCUS}]}).to_string()).unwrap();
    let scan = engine
        .scan_abi_directory(ScanAbiDirectoryRequest {
            root: files.path().to_str().unwrap().into(),
        })
        .await
        .unwrap();
    assert_eq!(scan.deployments.len(), 1);
    assert_eq!(scan.deployments[0].abi_paths, vec!["Vault.json"]);
    let request = ReadDirectoryDeploymentRequest {
        scan_id: scan.scan_id,
        relative_path: relative.into(),
        expected_file_digest: scan.deployments[0].file_digest.clone(),
        address: FOCUS.into(),
        expected_network: "0x2".into(),
    };
    assert!(engine.read_directory_deployment(request).await.is_err());
    let request = ReadDirectoryDeploymentRequest {
        scan_id: scan.deployments[0].file_digest.clone(),
        relative_path: relative.into(),
        expected_file_digest: scan.deployments[0].file_digest.clone(),
        address: FOCUS.into(),
        expected_network: "0x1".into(),
    };
    assert!(engine.read_directory_deployment(request).await.is_err());
    let scan = engine
        .scan_abi_directory(ScanAbiDirectoryRequest {
            root: files.path().to_str().unwrap().into(),
        })
        .await
        .unwrap();
    let request = ReadDirectoryDeploymentRequest {
        scan_id: scan.scan_id,
        relative_path: relative.into(),
        expected_file_digest: scan.deployments[0].file_digest.clone(),
        address: FOCUS.into(),
        expected_network: "0x1".into(),
    };
    assert_eq!(
        engine
            .read_directory_deployment(request.clone())
            .await
            .unwrap()
            .address,
        FOCUS
    );
    std::fs::write(&path, "{}").unwrap();
    assert!(engine.read_directory_deployment(request).await.is_err());
}

#[tokio::test]
async fn transaction_trace_rejects_mismatched_value_but_retains_the_raw_tree() {
    let mut traced = trace("0x12345678");
    traced["value"] = json!("0x1");
    let stub = serve(transaction(true), receipt(false, json!([])), traced);
    let data = TempDir::new("debug-value-mismatch-data");
    let files = TempDir::new("debug-value-mismatch-files");
    let engine = open(data.path(), config_with(4096, Duration::from_secs(2))).await;
    let req = request(&engine, files.path(), &stub.url, true).await;
    let (_, value) = result(&engine, req).await;
    assert_eq!(value["call_trace"]["error"]["kind"], "malformed_trace");
    assert!(value["call_trace"]["root"].is_null());
    assert_eq!(value["call_trace"]["raw"]["value"], "0x1");
    assert_eq!(value["inspection"]["transaction"]["value"], "0");
}

#[tokio::test]
async fn inline_abi_analyzes_and_traces_without_a_directory_snapshot() {
    use engine::domain::transaction_debug::{
        ContractCallDraft, DebugAbiInput, InlineDebugAbi, StartCallDebugRequest,
    };
    let stub = serve(transaction(true), receipt(true, json!([])), Value::Null);
    let data = TempDir::new("inline-debug-data");
    let engine = open(data.path(), config_with(4096, Duration::from_secs(2))).await;
    let abi = DebugAbiInput::Inline(InlineDebugAbi { abi: ABI.into() });
    let request = StartTransactionDebugRequest {
        request_id: "inline-debug".into(),
        endpoint: stub.url.clone(),
        credential_ref: None,
        expected_network: "0x1".into(),
        hash: hash(1),
        focus_address: FOCUS.into(),
        abi: abi.clone(),
        trace: false,
        bindings: vec![],
    };
    let (done, value) = result(&engine, request.clone()).await;
    assert_eq!(value["input"]["status"], "decoded");
    assert!(value["abi_source"].is_null());
    assert!(done.plan_snapshot["method"]["abi"]["source"].is_null());
    let mut invalid = request;
    invalid.request_id = "inline-invalid".into();
    invalid.abi = DebugAbiInput::Inline(InlineDebugAbi {
        abi: "invalid".into(),
    });
    assert!(engine.start_transaction_debug(invalid).await.is_err());
    assert_eq!(stub.count(), 3);
    let trace_stub = Stub::new(|req| {
        envelope(match req["method"].as_str().unwrap() {
            "eth_chainId" => json!("0x1"),
            "debug_traceCall" => {
                json!({"type":"CALL","from":"0x2222222222222222222222222222222222222222","to":FOCUS,"input":req["params"][0]["data"],"output":"0x","gas":"0x10000","gasUsed":"0x100","value":"0x0"})
            }
            other => panic!("unexpected {other}"),
        })
    });
    let started = engine
        .start_call_debug(StartCallDebugRequest {
            request_id: "inline-call".into(),
            endpoint: trace_stub.url.clone(),
            credential_ref: None,
            expected_network: "0x1".into(),
            abi,
            bindings: vec![],
            call: ContractCallDraft {
                function: "inspect(uint256)".into(),
                args: vec!["9007199254740993".into()],
                address: FOCUS.into(),
                from: None,
                block: "latest".into(),
                value: "0".into(),
                state_overrides: vec![],
            },
        })
        .await
        .unwrap();
    let completed = until_terminal(&engine, started.id).await;
    assert_eq!(completed.state, OperationState::Succeeded);
    let value: Value = serde_json::from_str(&completed.result.unwrap().value).unwrap();
    assert!(value["abi_source"].is_null());
    assert_eq!(value["call_trace"]["root"]["input"]["status"], "decoded");
    assert_eq!(trace_stub.count(), 2);
}
