//! Offline loopback checks of typed transaction facts and their durable evidence.
mod common;
use common::*;
use engine::domain::{
    error::ErrorCode,
    operation::OperationState,
    plan::{RawAdapterSpec, RawMethod},
};
use engine::engine::StartRequest;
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

fn request(endpoint: &str) -> StartRequest {
    StartRequest {
        request_id: "inspect".into(),
        adapter: RawAdapterSpec::JsonRpc {
            endpoint: endpoint.into(),
            credential_ref: None,
        },
        method: RawMethod::TransactionInspection { hash: hash(1) },
        expected_network: Some("0x1".into()),
        source_operation_id: None,
    }
}
fn transaction(mined: bool) -> Value {
    json!({"hash":hash(1),"from":"0x1111111111111111111111111111111111111111","to":null,"nonce":"0x20000000000001","value":"0xffffffffffffffffffffffffffffffff","gas":"0x5208","gasPrice":"0x5","input":"0x","type":"0x2","blockNumber":mined.then_some("0x20000000000001"),"blockHash":mined.then(||hash(2)),"transactionIndex":mined.then_some("0x0")})
}
fn receipt(success: bool) -> Value {
    json!({"transactionHash":hash(1),"blockNumber":"0x20000000000001","blockHash":hash(2),"transactionIndex":"0x0","status":if success {"0x1"} else {"0x0"},"gasUsed":"0x5208","effectiveGasPrice":"0x5","contractAddress":"0x2222222222222222222222222222222222222222"})
}
fn serve(tx: Value, receipt: Value) -> Stub {
    Stub::new(move |req| {
        envelope(match req["method"].as_str().unwrap() {
            "eth_chainId" => json!("0x1"),
            "eth_getTransactionByHash" => tx.clone(),
            "eth_getTransactionReceipt" => receipt.clone(),
            other => panic!("unexpected {other}"),
        })
    })
}
#[tokio::test]
async fn exact_not_found_pending_and_mined_facts_survive_restart_and_replay() {
    for (tx, receipt, expected) in [
        (Value::Null, Value::Null, "not_found"),
        (transaction(false), Value::Null, "pending"),
        (transaction(true), Value::Null, "mined"),
        (transaction(true), receipt(false), "mined"),
        (transaction(true), receipt(true), "mined"),
    ] {
        let stub = serve(tx, receipt);
        let dir = TempDir::new("transaction-facts");
        let store = open_store(dir.path()).await;
        let engine = open_engine(store.clone(), config_with(1, Duration::from_secs(2))).await;
        let start = engine
            .start_account_inspection(request(&stub.url))
            .await
            .unwrap();
        let done = until_terminal(&engine, start.id).await;
        assert_eq!(done.state, OperationState::Succeeded, "{:?}", done.error);
        let dto = engine::interface::operation_dto(&done);
        let facts = dto.result.unwrap().transaction_inspection.unwrap();
        assert_eq!(serde_json::to_value(&facts).unwrap()["state"], expected);
        if let Some(tx) = facts.transaction {
            assert_eq!(tx.nonce, "9007199254740993");
            assert_eq!(tx.value, "340282366920938463463374607431768211455");
        }
        assert!(
            engine
                .trace_page(done.id, None, 100)
                .await
                .unwrap()
                .unwrap()
                .entries
                .iter()
                .filter(|e| e.kind == engine::domain::trace::TraceKind::ArtifactStored)
                .count()
                >= 2
        );
        engine.wait_for_idle().await.unwrap();
        drop(engine);
        let engine = open_engine(store, fast_config()).await;
        assert_eq!(
            engine
                .start_account_inspection(request(&stub.url))
                .await
                .unwrap()
                .id,
            done.id
        );
        assert_eq!(stub.count(), 3);
    }
}
#[tokio::test]
async fn mismatched_hash_or_block_or_receipt_race_fails_without_guessing() {
    let mut wrong_hash = transaction(true);
    wrong_hash["hash"] = json!(hash(9));
    let mut wrong_block = receipt(true);
    wrong_block["blockHash"] = json!(hash(9));
    let mut missing_block = transaction(false);
    missing_block.as_object_mut().unwrap().remove("blockNumber");
    let mut unsafe_number = transaction(false);
    unsafe_number["nonce"] = json!(9007199254740993u64);
    for (tx, receipt) in [
        (wrong_hash, receipt(true)),
        (transaction(true), wrong_block),
        (transaction(false), receipt(true)),
        (Value::Null, receipt(true)),
        (unsafe_number, Value::Null),
        (missing_block, Value::Null),
    ] {
        let stub = serve(tx, receipt);
        let dir = TempDir::new("transaction-invalid");
        let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
        let start = engine
            .start_account_inspection(request(&stub.url))
            .await
            .unwrap();
        let done = until_terminal(&engine, start.id).await;
        assert_eq!(done.state, OperationState::Failed);
        assert_eq!(done.error.unwrap().code, ErrorCode::MalformedResponse);
        assert!(done.result.is_none());
        assert_eq!(stub.count(), 3);
    }
}
#[tokio::test]
async fn typed_decimal_collision_is_rejected_before_result_persistence() {
    use engine::domain::connection::{
        BindConnectionCredentialRequest, ConnectionFamily, ConnectionProfile,
    };
    let mut tx = transaction(false);
    tx["nonce"] = json!("0x123456789abc");
    let secret = "20015998343868";
    let stub = serve(tx, Value::Null);
    let dir = TempDir::new("transaction-credential");
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    let endpoint = format!("{}?key={{credential}}", stub.url);
    engine
        .bind_connection_credential(BindConnectionCredentialRequest {
            profile: ConnectionProfile {
                family: ConnectionFamily::EvmRpc,
                endpoint: endpoint.clone(),
            },
            credential: secret.into(),
        })
        .await
        .unwrap();
    let start = engine
        .start_account_inspection(request(&endpoint))
        .await
        .unwrap();
    let done = until_terminal(&engine, start.id).await;
    assert_eq!(done.state, OperationState::Failed);
    assert_eq!(done.error.unwrap().code, ErrorCode::MalformedResponse);
    assert!(done.result.is_none());
    assert!(
        !serde_json::to_string(&engine.trace_page(start.id, None, 100).await.unwrap())
            .unwrap()
            .contains(secret)
    );
}
#[tokio::test]
async fn cancelling_receipt_wait_retains_transaction_evidence_without_retry() {
    let stub = Stub::new(|req| {
        envelope(match req["method"].as_str().unwrap() {
            "eth_chainId" => json!("0x1"),
            "eth_getTransactionByHash" => transaction(false),
            "eth_getTransactionReceipt" => {
                std::thread::sleep(Duration::from_millis(200));
                Value::Null
            }
            _ => panic!("unexpected"),
        })
    });
    let dir = TempDir::new("transaction-cancel");
    let mut cfg = config_with(1, Duration::from_secs(1));
    cfg.cancel_grace = Duration::from_millis(5);
    let engine = open_engine(open_store(dir.path()).await, cfg).await;
    let start = engine
        .start_account_inspection(request(&stub.url))
        .await
        .unwrap();
    while stub.count() < 3 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    engine.cancel(start.id).await.unwrap();
    let done = until_terminal(&engine, start.id).await;
    assert_eq!(done.state, OperationState::Cancelled);
    assert!(done.result.is_none());
    engine.wait_for_idle().await.unwrap();
    assert_eq!(stub.count(), 3);
    assert!(
        engine
            .trace_page(done.id, None, 100)
            .await
            .unwrap()
            .unwrap()
            .entries
            .iter()
            .any(|e| e.kind == engine::domain::trace::TraceKind::ArtifactStored)
    );
}
