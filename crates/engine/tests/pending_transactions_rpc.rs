//! Offline loopback checks of typed transaction facts and their durable evidence.
mod common;
use common::*;
use engine::domain::{
    connection::{BindConnectionCredentialRequest, ConnectionFamily, ConnectionProfile},
    error::ErrorCode,
    operation::OperationState,
    pending::{FilterCleanup, PendingCheckpoint, StartPendingRequest},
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

fn request(endpoint: &str) -> StartPendingRequest {
    StartPendingRequest {
        request_id: "pending".into(),
        endpoint: endpoint.into(),
        credential_ref: None,
        expected_network: "0x1".into(),
        poll_interval_ms: 1000,
        max_duration_ms: 1000,
        max_hashes: 1,
    }
}
fn cp(record: &engine::domain::operation::OperationRecord) -> PendingCheckpoint {
    serde_json::from_str(&record.result.as_ref().unwrap().value).unwrap()
}
async fn done(
    engine: &engine::engine::Engine,
    id: engine::domain::operation::OperationId,
) -> engine::domain::operation::OperationRecord {
    until(engine, id, |r| {
        r.state.is_terminal() || r.state == OperationState::Dormant
    })
    .await
}
fn serve(value: Value) -> Stub {
    Stub::new(move |r| {
        envelope(match r["method"].as_str().unwrap() {
            "eth_chainId" => json!("0x1"),
            "eth_newPendingTransactionFilter" => json!("0xcafef00d"),
            "eth_getFilterChanges" => value.clone(),
            "eth_uninstallFilter" => json!(true),
            other => panic!("unexpected {other}"),
        })
    })
}
#[tokio::test]
async fn actual_http_methods_are_owned_by_pending_lifecycle_and_cleanup_on_count() {
    let stub = serve(json!([hash(1)]));
    let dir = TempDir::new("pending-http");
    let engine = open_engine(
        open_store(dir.path()).await,
        config_with(1, Duration::from_secs(2)),
    )
    .await;
    let start = engine
        .start_pending_transactions(request(&stub.url))
        .await
        .unwrap();
    let record = done(&engine, start.id).await;
    assert_eq!(record.state, OperationState::Succeeded);
    assert_eq!(cp(&record).filter_cleanup, FilterCleanup::Released);
    assert_eq!(cp(&record).hashes[0].hash, hash(1));
    assert_eq!(stub.count(), 5);
    assert!(
        !serde_json::to_string(&engine.trace_page(start.id, None, 100).await.unwrap())
            .unwrap()
            .contains("cafef00d")
    );
}
#[tokio::test]
async fn http_body_limit_releases_filter_without_fallback_or_retry() {
    let stub = serve(json!(vec![hash(1); 20]));
    let dir = TempDir::new("pending-http-size");
    let mut config = fast_config();
    config.max_response_bytes = 512;
    let engine = open_engine(open_store(dir.path()).await, config).await;
    let start = engine
        .start_pending_transactions(request(&stub.url))
        .await
        .unwrap();
    let record = done(&engine, start.id).await;
    assert_eq!(record.state, OperationState::Dormant);
    assert_eq!(
        cp(&record).last_error.unwrap().code,
        ErrorCode::ResponseTooLarge
    );
    assert_eq!(cp(&record).filter_cleanup, FilterCleanup::Released);
    assert_eq!(stub.count(), 5);
}
#[tokio::test]
async fn encoded_credential_in_hash_is_never_persisted_and_filter_is_released() {
    let secret = "pending-credential-123456";
    let mut bytes = secret.as_bytes().to_vec();
    bytes.resize(32, 0);
    let returned = format!("0x{}", hex::encode(bytes));
    let stub = serve(json!([returned]));
    let dir = TempDir::new("pending-http-credential");
    let engine = open_engine(
        open_store(dir.path()).await,
        config_with(1, Duration::from_secs(2)),
    )
    .await;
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
        .start_pending_transactions(request(&endpoint))
        .await
        .unwrap();
    let record = done(&engine, start.id).await;
    assert_eq!(record.state, OperationState::Dormant);
    assert_eq!(
        cp(&record).last_error.unwrap().code,
        ErrorCode::MalformedResponse
    );
    assert_eq!(cp(&record).filter_cleanup, FilterCleanup::Released);
    assert!(cp(&record).hashes.is_empty());
    assert_eq!(stub.count(), 5);
    engine.wait_for_idle().await.unwrap();
    scan(dir.path(), secret.as_bytes());
    scan(dir.path(), returned.as_bytes());
}
fn scan(path: &std::path::Path, needle: &[u8]) {
    for entry in std::fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            scan(&path, needle)
        } else {
            let data = std::fs::read(path).unwrap();
            assert!(!data.windows(needle.len()).any(|s| s == needle));
        }
    }
}
