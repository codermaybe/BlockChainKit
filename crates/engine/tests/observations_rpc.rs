//! Observation uses the real HTTP/ABI/credential adapter; temporary loopback only.
mod common;
use common::*;
use engine::domain::{
    error::ErrorCode, observation::StartObservationRequest, operation::OperationState,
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
                    "eth_blockNumber" => json!("0x10"),
                    "eth_getBlockByNumber" => {
                        json!({"number":request["params"][0],"hash":format!("0x{:064x}",16)})
                    }
                    "eth_getLogs" => json!([{
                        "address":format!("0x{:040x}",1),"blockNumber":"0x10","blockHash":format!("0x{:064x}",16),
                        "transactionHash":format!("0x{:064x}",9),"logIndex":"0x0","removed":false,
                        "topics":[format!("{:#x}",alloy_primitives::keccak256("Notice(string)"))],
                        "data":format!("0x{:064x}{:064x}{:0<64}",32,name.len(),hex::encode(name.as_bytes()))
                    }]),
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

fn request(endpoint: String) -> StartObservationRequest {
    StartObservationRequest {
        request_id: "http-observation".into(),
        endpoint,
        credential_ref: None,
        expected_network: "0x100000001".into(),
        address: format!("0x{:040x}", 1),
        abi: r#"["event Notice(string value)"]"#.into(),
        events: vec!["Notice(string)".into()],
        from_block: None,
        poll_interval_ms: 1000,
        max_polls: 1,
        block_span: 64,
        max_events: 200,
    }
}
#[tokio::test]
async fn real_rpc_derives_topic_and_persists_decoded_event_and_hash_checkpoint() {
    let stub = Stub::new("hello");
    let dir = TempDir::new("observation-http");
    let e = open_engine(
        open_store(dir.path()).await,
        config_with(64, Duration::from_secs(2)),
    )
    .await;
    let r = e
        .start_observation(request(stub.url.clone()))
        .await
        .unwrap();
    e.wait_for_idle().await.unwrap();
    let done = e.get_observation(r.id).await.unwrap();
    let dto = engine::interface::observation_dto(&done).unwrap();
    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(dto.checkpoint.next_block.as_deref(), Some("17"));
    assert_eq!(dto.checkpoint.logs[0].args, vec![json!("hello")]);
    assert!(dto.checkpoint.last_block_hash.is_some());
    let requests = stub.requests.lock().unwrap();
    let logs = requests
        .iter()
        .find(|r| r["method"] == "eth_getLogs")
        .unwrap();
    assert_eq!(
        logs["params"][0]["topics"],
        json!([[format!(
            "{:#x}",
            alloy_primitives::keccak256("Notice(string)")
        )]])
    );
    assert_eq!(logs["params"][0]["fromBlock"], "0x10");
    assert_eq!(requests.len(), 5);
}
#[tokio::test]
async fn abi_encoded_credential_never_enters_checkpoint_trace_database_or_artifacts() {
    let secret = "CONNECTION_SECRET_42";
    let encoded = hex::encode(secret.as_bytes());
    let stub = Stub::new(secret);
    let dir = TempDir::new("observation-credential");
    let e = open_engine(
        open_store(dir.path()).await,
        config_with(64, Duration::from_secs(2)),
    )
    .await;
    let reference = e.import_connection_credential(secret.into()).await.unwrap();
    let mut input = request(format!("{}/?apikey={{credential}}", stub.url));
    input.credential_ref = Some(reference);
    let r = e.start_observation(input).await.unwrap();
    e.wait_for_idle().await.unwrap();
    let done = e.get_observation(r.id).await.unwrap();
    let dto = engine::interface::observation_dto(&done).unwrap();
    assert_eq!(done.state, OperationState::Dormant);
    assert_eq!(
        dto.checkpoint.last_error.unwrap().code,
        ErrorCode::MalformedResponse
    );
    assert!(dto.checkpoint.logs.is_empty());
    assert_eq!(dto.checkpoint.next_block.as_deref(), Some("16"));
    let trace = e.trace_page(r.id, None, 500).await.unwrap().unwrap();
    let serialized = format!(
        "{}{}",
        serde_json::to_string(&done).unwrap(),
        serde_json::to_string(&trace).unwrap()
    );
    assert!(!serialized.contains(secret) && !serialized.contains(&encoded));
    fn scan(dir: &std::path::Path, secret: &str, encoded: &str) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                scan(&path, secret, encoded);
            } else {
                let bytes = std::fs::read(path).unwrap();
                assert!(!bytes.windows(secret.len()).any(|b| b == secret.as_bytes()));
                assert!(
                    !bytes
                        .windows(encoded.len())
                        .any(|b| b == encoded.as_bytes())
                );
            }
        }
    }
    scan(dir.path(), secret, &encoded);
}
