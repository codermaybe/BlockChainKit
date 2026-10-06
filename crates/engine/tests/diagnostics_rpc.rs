mod common;
use common::*;
use engine::domain::operation::OperationState;
use engine::domain::read_batch::{ReadAsset, StartReadBatchRequest};
use engine::interface::read_batch_dto;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
struct Stub {
    url: String,
    requests: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Stub {
    fn new(chain: &str, bad_block: bool, reject_fee: bool) -> Self {
        Self::with_hold(chain, bad_block, reject_fee, false)
    }
    fn with_hold(chain: &str, bad_block: bool, reject_fee: bool, hold_block: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(vec![]));
        let (stopped, seen, network) = (stop.clone(), requests.clone(), chain.to_string());
        let worker = std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                let Ok((mut socket, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                };
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut bytes = vec![];
                let request = loop {
                    let mut chunk = [0; 4096];
                    let n = socket.read(&mut chunk).unwrap();
                    assert!(n > 0 && bytes.len() < 1024 * 1024);
                    bytes.extend_from_slice(&chunk[..n]);
                    if let Some(at) = bytes.windows(4).position(|p| p == b"\r\n\r\n") {
                        let header = String::from_utf8_lossy(&bytes[..at]).to_ascii_lowercase();
                        let len = header
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .unwrap()
                            .trim()
                            .parse::<usize>()
                            .unwrap();
                        if bytes.len() >= at + 4 + len {
                            break serde_json::from_slice::<Value>(&bytes[at + 4..at + 4 + len])
                                .unwrap();
                        }
                    }
                };
                seen.lock().unwrap().push(request.clone());
                let method = request["method"].as_str().unwrap();
                if hold_block && method == "eth_getBlockByNumber" {
                    while !stopped.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                }
                let result = match method {
                    "eth_chainId" => json!(network),
                    "eth_getBlockByNumber" => {
                        if bad_block {
                            json!({"number":"0x1"})
                        } else {
                            json!({"number":"0x20000000000001","hash":format!("0x{}","ab".repeat(32)),"timestamp":"0xffffffffffffffff","gasLimit":"0x2000000000000001","transactions":[format!("0x{}","cd".repeat(32))]})
                        }
                    }
                    "eth_gasPrice" | "eth_getBalance" => json!("0x20000000000001"),
                    "eth_maxPriorityFeePerGas" => json!("0x1"),
                    "eth_getTransactionCount" => json!("0xffffffffffffffff"),
                    _ => panic!("unexpected RPC"),
                };
                let body = if reject_fee && method == "eth_maxPriorityFeePerGas" {
                    json!({"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"unsupported"}})
                } else {
                    json!({"jsonrpc":"2.0","id":1,"result":result})
                }
                .to_string();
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
}
impl Drop for Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.worker.take().unwrap().join().unwrap();
    }
}
fn request(url: &str, id: &str, account: bool) -> StartReadBatchRequest {
    StartReadBatchRequest {
        request_id: id.into(),
        endpoint: url.into(),
        credential_ref: None,
        expected_network: "0x100000001".into(),
        addresses: if account {
            vec![format!("0x{:040x}", 2)]
        } else {
            vec![]
        },
        asset: if account {
            ReadAsset::AccountInspection
        } else {
            ReadAsset::NetworkData
        },
        concurrency: 1,
    }
}
#[tokio::test]
async fn real_network_and_account_reads_preserve_exact_values_and_replay_without_io() {
    let stub = Stub::new("0x100000001", false, false);
    let dir = TempDir::new("diagnostic-rpc");
    let engine = open_engine(
        open_store(dir.path()).await,
        config_with(1024, Duration::from_secs(2)),
    )
    .await;
    let batch = engine
        .start_read_batch(request(&stub.url, "network", false))
        .await
        .unwrap();
    until_state(&engine, batch.operation.id, OperationState::Succeeded).await;
    let dto = read_batch_dto(&engine.get_read_batch(batch.operation.id).await.unwrap()).unwrap();
    let rows = dto.diagnostics.unwrap();
    assert_eq!(rows[0].values[0].value, "9007199254740993");
    assert_eq!(rows[0].values[2].value, "18446744073709551615");
    assert_eq!(rows[0].values[3].value, "2305843009213693953");
    assert_eq!(rows[0].values[3].unit, "gas");
    assert_eq!(rows[1].values[0].value, "9007199.254740993");
    assert_eq!(rows[2].values[0].value, "0.000000001");
    let before = stub.requests.lock().unwrap().len();
    assert_eq!(before, 6);
    assert_eq!(
        engine
            .start_read_batch(request(&stub.url, "network", false))
            .await
            .unwrap()
            .operation
            .id,
        batch.operation.id
    );
    assert_eq!(stub.requests.lock().unwrap().len(), before);
    assert!(
        stub.requests
            .lock()
            .unwrap()
            .iter()
            .any(|r| r["method"] == "eth_getBlockByNumber"
                && r["params"] == json!(["latest", false]))
    );
    let batch = engine
        .start_read_batch(request(&stub.url, "account", true))
        .await
        .unwrap();
    until_state(&engine, batch.operation.id, OperationState::Succeeded).await;
    let dto = read_batch_dto(&engine.get_read_batch(batch.operation.id).await.unwrap()).unwrap();
    let rows = dto.diagnostics.unwrap();
    assert_eq!(rows[0].values[0].value, "0.009007199254740993");
    assert_eq!(rows[1].values[0].value, "18446744073709551615");
    engine.wait_for_idle().await.unwrap();
}
#[tokio::test]
async fn malformed_or_unsupported_reads_remain_failed_without_fabricating_zeroes() {
    for (bad_block, reject_fee) in [(true, false), (false, true)] {
        let stub = Stub::new("0x100000001", bad_block, reject_fee);
        let dir = TempDir::new("diagnostic-malformed");
        let engine = open_engine(
            open_store(dir.path()).await,
            config_with(1024, Duration::from_secs(2)),
        )
        .await;
        let batch = engine
            .start_read_batch(request(&stub.url, "failed-network", false))
            .await
            .unwrap();
        until_state(&engine, batch.operation.id, OperationState::Failed).await;
        let dto =
            read_batch_dto(&engine.get_read_batch(batch.operation.id).await.unwrap()).unwrap();
        let rows = dto.diagnostics.unwrap();
        let failed = &rows[if bad_block { 0 } else { 2 }];
        assert!(failed.values.is_empty());
        assert!(failed.error.is_some());
        assert_eq!(rows[1].state, "succeeded");
        engine.wait_for_idle().await.unwrap();
    }
}
#[tokio::test]
async fn wrong_network_blocks_every_data_read_and_recovery_retains_the_group() {
    let stub = Stub::new("0x2", false, false);
    let dir = TempDir::new("diagnostic-network");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store.clone(), config_with(1024, Duration::from_secs(2))).await;
    let batch = engine
        .start_read_batch(request(&stub.url, "mismatch", false))
        .await
        .unwrap();
    until_state(&engine, batch.operation.id, OperationState::Failed).await;
    assert!(
        stub.requests
            .lock()
            .unwrap()
            .iter()
            .all(|r| r["method"] == "eth_chainId")
    );
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    drop(store);
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    let dto = read_batch_dto(&engine.get_read_batch(batch.operation.id).await.unwrap()).unwrap();
    assert_eq!(dto.diagnostics.unwrap().len(), 3);
}

#[tokio::test]
async fn cancelling_a_fixed_diagnostic_group_stops_queued_calls_and_preserves_restart_state() {
    let stub = Stub::with_hold("0x100000001", false, false, true);
    let dir = TempDir::new("diagnostic-cancel");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store.clone(), config_with(1024, Duration::from_secs(2))).await;
    let batch = engine
        .start_read_batch(request(&stub.url, "cancel", false))
        .await
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while stub.requests.lock().unwrap().len() < 2 {
        assert!(std::time::Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    engine.cancel(batch.operation.id).await.unwrap();
    until_state(&engine, batch.operation.id, OperationState::Cancelled).await;
    engine.wait_for_idle().await.unwrap();
    assert_eq!(stub.requests.lock().unwrap().len(), 2);
    drop(engine);
    drop(store);
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    let record = engine.get_read_batch(batch.operation.id).await.unwrap();
    assert!(
        record
            .children
            .iter()
            .all(|row| row.state == OperationState::Cancelled)
    );
    assert_eq!(
        engine
            .start_read_batch(request(&stub.url, "cancel", false))
            .await
            .unwrap()
            .operation
            .id,
        batch.operation.id
    );
    assert_eq!(stub.requests.lock().unwrap().len(), 2);
}
#[tokio::test]
async fn diagnostic_quantity_credential_collisions_never_enter_records_or_artifacts() {
    use engine::domain::connection::{
        BindConnectionCredentialRequest, ConnectionFamily, ConnectionProfile,
    };
    let stub = Stub::new("0x100000001", false, false);
    let dir = TempDir::new("diagnostic-secret");
    let engine = open_engine(
        open_store(dir.path()).await,
        config_with(1, Duration::from_secs(2)),
    )
    .await;
    let endpoint = format!("{}?api-key={{credential}}", stub.url);
    let secret = "9007199254740993";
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
    let batch = engine
        .start_read_batch(request(&endpoint, "credential-safe", false))
        .await
        .unwrap();
    until_state(&engine, batch.operation.id, OperationState::Failed).await;
    engine.wait_for_idle().await.unwrap();
    let batch = engine.get_read_batch(batch.operation.id).await.unwrap();
    assert_eq!(batch.children[1].state, OperationState::Failed);
    for record in std::iter::once(&batch.operation).chain(batch.children.iter()) {
        assert!(!serde_json::to_string(record).unwrap().contains(secret));
        assert!(
            !serde_json::to_string(&engine.trace_page(record.id, None, 500).await.unwrap())
                .unwrap()
                .contains(secret)
        );
    }
    fn scan(path: &std::path::Path, secret: &[u8]) {
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                scan(&path, secret);
            } else {
                let bytes = std::fs::read(path).unwrap();
                assert!(!bytes.windows(secret.len()).any(|window| window == secret));
            }
        }
    }
    scan(dir.path(), secret.as_bytes());
}
