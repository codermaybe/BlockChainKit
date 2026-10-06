//! Real JSON-RPC/ABI adapter coverage; all sockets are temporary loopback stubs.
mod common;
use common::*;
use engine::domain::{
    error::ErrorCode,
    operation::OperationState,
    read_batch::{ReadAsset, StartReadBatchRequest},
};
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
    stop: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<Value>>>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Stub {
    fn new(symbol: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (shutdown, seen, name) = (stop.clone(), requests.clone(), symbol.to_string());
        let worker = std::thread::spawn(move || {
            while !shutdown.load(Ordering::SeqCst) {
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
                    let size = socket.read(&mut chunk).unwrap();
                    assert!(size > 0 && bytes.len() < 1024 * 1024);
                    bytes.extend_from_slice(&chunk[..size]);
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
                let value = match request["method"].as_str().unwrap() {
                    "eth_chainId" => json!("0x100000001"),
                    "eth_getBalance" => json!("0xde0b6b3a7640001"),
                    "eth_call" => {
                        let data = request["params"][0]["data"].as_str().unwrap();
                        json!(if data.starts_with("0x95d89b41") {
                            format!(
                                "0x{:064x}{:064x}{:0<64}",
                                32,
                                name.len(),
                                hex::encode(name.as_bytes())
                            )
                        } else if data.starts_with("0x313ce567") {
                            format!("0x{:064x}", 6)
                        } else {
                            format!("0x{:064x}", 1_250_000)
                        })
                    }
                    method => panic!("unexpected method {method}"),
                };
                let body = json!({"jsonrpc":"2.0","id":1,"result":value}).to_string();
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
            stop,
            requests,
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
fn request(endpoint: &str, token: bool) -> StartReadBatchRequest {
    StartReadBatchRequest {
        request_id: "http-batch".into(),
        endpoint: endpoint.into(),
        credential_ref: None,
        expected_network: "0x100000001".into(),
        addresses: (2..4).map(|index| format!("0x{index:040x}")).collect(),
        asset: if token {
            ReadAsset::Erc20 {
                token: format!("0x{:040x}", 100),
            }
        } else {
            ReadAsset::Native
        },
        concurrency: 2,
    }
}

#[tokio::test]
async fn real_adapter_preserves_network_u64_and_exact_native_and_token_values() {
    for token in [false, true] {
        let stub = Stub::new("TOK");
        let dir = TempDir::new("read-batch-http");
        let engine = open_engine(
            open_store(dir.path()).await,
            config_with(4096, Duration::from_secs(2)),
        )
        .await;
        let batch = engine
            .start_read_batch(request(&stub.url, token))
            .await
            .unwrap();
        until_terminal(&engine, batch.operation.id).await;
        engine.wait_for_idle().await.unwrap();
        let dto = engine::interface::read_batch_dto(
            &engine.get_read_batch(batch.operation.id).await.unwrap(),
        )
        .unwrap();
        assert_eq!(dto.operation.state, "succeeded");
        assert_eq!(
            dto.rows[0].display_value.as_deref(),
            Some(if token {
                "1.25"
            } else {
                "1.000000000000000001"
            })
        );
        assert!(
            dto.children
                .iter()
                .all(|child| child.observed_chain_id.as_deref() == Some("0x100000001"))
        );
        let before = stub.requests.lock().unwrap().len();
        engine
            .start_read_batch(request(&stub.url, token))
            .await
            .unwrap();
        assert_eq!(stub.requests.lock().unwrap().len(), before);
    }
}

#[tokio::test]
async fn abi_encoded_connection_credential_is_rejected_after_decoding_before_any_persistence() {
    let secret = "CONNECTION_SECRET_42";
    let encoded = hex::encode(secret.as_bytes());
    let stub = Stub::new(secret);
    let dir = TempDir::new("read-batch-abi-echo");
    let engine = open_engine(
        open_store(dir.path()).await,
        config_with(64, Duration::from_secs(2)),
    )
    .await;
    let reference = engine
        .import_connection_credential(secret.into())
        .await
        .unwrap();
    let mut input = request(&format!("{}/?apikey={{credential}}", stub.url), true);
    input.credential_ref = Some(reference);
    let batch = engine.start_read_batch(input).await.unwrap();
    until_terminal(&engine, batch.operation.id).await;
    engine.wait_for_idle().await.unwrap();
    let done = engine.get_read_batch(batch.operation.id).await.unwrap();
    assert_eq!(done.operation.state, OperationState::Failed);
    assert_eq!(
        done.children[0].error.as_ref().unwrap().code,
        ErrorCode::MalformedResponse
    );
    let dto = engine::interface::read_batch_dto(&done).unwrap();
    assert_eq!(dto.symbol, None);
    assert_eq!(dto.rows[0].display_value.as_deref(), Some("1.25"));
    for record in engine.list_operations(None, 100).await.unwrap() {
        let trace = engine
            .trace_page(record.id, None, 100)
            .await
            .unwrap()
            .unwrap();
        let serialized = format!(
            "{}{}",
            serde_json::to_string(&record).unwrap(),
            serde_json::to_string(&trace).unwrap()
        );
        assert!(!serialized.contains(secret) && !serialized.contains(&encoded));
    }
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let bytes = std::fs::read(path).unwrap();
            assert!(
                !bytes
                    .windows(secret.len())
                    .any(|part| part == secret.as_bytes())
            );
            assert!(
                !bytes
                    .windows(encoded.len())
                    .any(|part| part == encoded.as_bytes())
            );
        }
    }
    if dir.path().join("artifacts").is_dir() {
        for entry in std::fs::read_dir(dir.path().join("artifacts")).unwrap() {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap();
            assert!(
                !bytes
                    .windows(encoded.len())
                    .any(|part| part == encoded.as_bytes())
            );
        }
    }
}
