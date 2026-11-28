//! Offline, loopback-only checks of the public finite-operation entry point.
mod common;
use common::*;
use engine::domain::delegation::{DelegationObservation, DelegationState};
use engine::domain::error::ErrorCode;
use engine::domain::operation::{OperationState, ReadKind};
use engine::domain::plan::{Address, RawAdapterSpec, RawMethod};
use engine::domain::trace::TraceKind;
use engine::engine::StartRequest;
use engine::ports::records::RecordsPort;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

const ACCOUNT: &str = "0x1111111111111111111111111111111111111111";
const DELEGATE: &str = "0x2222222222222222222222222222222222222222";

fn block() -> Value {
    json!({"number":"0x20000000000001","hash":format!("0x{}", "ab".repeat(32))})
}
fn envelope(value: Value) -> String {
    json!({"jsonrpc":"2.0","id":1,"result":value}).to_string()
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
    fn for_code(code: String) -> Self {
        Self::new(move |request| {
            envelope(match request["method"].as_str().unwrap() {
                "eth_chainId" => json!("0x1"),
                "eth_getBlockByNumber" => block(),
                "eth_getCode" => json!(code),
                other => panic!("unexpected {other}"),
            })
        })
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
fn request(endpoint: &str, id: &str) -> StartRequest {
    StartRequest {
        request_id: id.into(),
        adapter: RawAdapterSpec::JsonRpc {
            endpoint: endpoint.into(),
            credential_ref: None,
        },
        method: RawMethod::Delegation {
            address: ACCOUNT.into(),
        },
        expected_network: Some("0x1".into()),
        source_operation_id: None,
    }
}

#[tokio::test]
async fn anchored_states_keep_all_evidence_and_replay_after_restart_without_io() {
    for (code, expected) in [
        ("0x".into(), DelegationState::Empty),
        (
            format!("0xef0100{}", &DELEGATE[2..]),
            DelegationState::Delegated {
                delegate: Address::parse(DELEGATE).unwrap(),
            },
        ),
        (
            "0xef010000".into(),
            DelegationState::OtherCode { code_size: 4 },
        ),
    ] {
        let stub = Stub::for_code(code);
        let dir = TempDir::new("delegation-states");
        let store = open_store(dir.path()).await;
        let engine = open_engine(store.clone(), config_with(1, Duration::from_secs(2))).await;
        let started = engine
            .start_account_inspection(request(&stub.url, "read"))
            .await
            .unwrap();
        let done = until_terminal(&engine, started.id).await;
        assert_eq!(done.state, OperationState::Succeeded, "{:?}", done.error);
        let result = done.result.as_ref().unwrap();
        assert_eq!(result.kind, ReadKind::Delegation);
        let observation: DelegationObservation = serde_json::from_str(&result.value).unwrap();
        assert_eq!(observation.account.as_str(), ACCOUNT);
        assert_eq!(observation.state, expected);
        assert_eq!(observation.block.number, "0x20000000000001");
        assert_eq!(observation.block.hash, block()["hash"].as_str().unwrap());
        let requests = stub.requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 4);
        assert_eq!(requests[1]["params"], json!(["latest", false]));
        assert_eq!(requests[2]["params"], json!([ACCOUNT, "0x20000000000001"]));
        assert_eq!(requests[3]["params"], json!(["0x20000000000001", false]));
        let page = engine
            .trace_page(started.id, None, 100)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            page.entries
                .iter()
                .filter(|entry| entry.kind == TraceKind::RpcResponse)
                .count(),
            4
        );
        let artifacts: Vec<_> = page
            .entries
            .iter()
            .filter(|entry| entry.kind == TraceKind::ArtifactStored)
            .collect();
        assert_eq!(artifacts.len(), 3);
        for artifact in artifacts {
            assert!(
                !store
                    .read_owned_artifact(started.id, artifact.detail["id"].as_i64().unwrap())
                    .await
                    .unwrap()
                    .unwrap()
                    .1
                    .is_empty()
            );
        }
        assert!(result.artifact.is_some());
        let replay = engine
            .start_account_inspection(request(&stub.url, "read"))
            .await
            .unwrap();
        assert_eq!(replay.id, started.id);
        assert_eq!(stub.count(), 4);
        let mut conflict = request(&stub.url, "read");
        conflict.method = RawMethod::Delegation {
            address: DELEGATE.into(),
        };
        assert_eq!(
            engine
                .start_account_inspection(conflict)
                .await
                .unwrap_err()
                .code,
            ErrorCode::RequestIdConflict
        );
        engine.wait_for_idle().await.unwrap();
        drop(engine);
        drop(store);
        let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
        assert_eq!(
            engine
                .get_operation(started.id)
                .await
                .unwrap()
                .unwrap()
                .result,
            done.result
        );
        assert_eq!(
            engine
                .start_account_inspection(request(&stub.url, "read"))
                .await
                .unwrap()
                .id,
            started.id
        );
        assert_eq!(stub.count(), 4);
    }
}

#[tokio::test]
async fn changed_hash_number_or_missing_verification_never_establishes_state() {
    for last in [
        json!({"number":"0x20000000000001","hash":format!("0x{}", "cd".repeat(32))}),
        json!({"number":"0x20000000000002","hash":block()["hash"]}),
        Value::Null,
    ] {
        let stub = Stub::new(move |request| {
            envelope(match request["method"].as_str().unwrap() {
                "eth_chainId" => json!("0x1"),
                "eth_getCode" => json!("0x"),
                "eth_getBlockByNumber" if request["params"][0] == "latest" => block(),
                "eth_getBlockByNumber" => last.clone(),
                _ => unreachable!(),
            })
        });
        let dir = TempDir::new("delegation-reorg");
        let engine = open_engine(
            open_store(dir.path()).await,
            config_with(4096, Duration::from_secs(2)),
        )
        .await;
        let started = engine
            .start_account_inspection(request(&stub.url, "read"))
            .await
            .unwrap();
        let done = until_terminal(&engine, started.id).await;
        assert_eq!(done.state, OperationState::Failed);
        assert_eq!(done.error.unwrap().code, ErrorCode::MalformedResponse);
        assert!(done.result.is_none());
        assert_eq!(stub.count(), 4);
        let page = engine
            .trace_page(started.id, None, 100)
            .await
            .unwrap()
            .unwrap();
        assert!(
            page.entries
                .iter()
                .any(|entry| entry.kind == TraceKind::RpcResponse
                    && entry.detail["method"] == "eth_getCode")
        );
    }
}

#[tokio::test]
async fn malformed_block_and_code_fail_without_fabricating_empty_state() {
    for (initial, code, count) in [
        (Value::Null, json!("0x"), 2),
        (json!({"number":"0x1","hash":null}), json!("0x"), 2),
        (block(), json!("0x0"), 3),
        (block(), json!("0xgg"), 3),
        (block(), Value::Null, 3),
    ] {
        let stub = Stub::new(move |request| {
            envelope(match request["method"].as_str().unwrap() {
                "eth_chainId" => json!("0x1"),
                "eth_getBlockByNumber" => initial.clone(),
                "eth_getCode" => code.clone(),
                _ => unreachable!(),
            })
        });
        let dir = TempDir::new("delegation-malformed");
        let engine = open_engine(
            open_store(dir.path()).await,
            config_with(1024, Duration::from_secs(2)),
        )
        .await;
        let started = engine
            .start_account_inspection(request(&stub.url, "read"))
            .await
            .unwrap();
        let done = until_terminal(&engine, started.id).await;
        assert_eq!(done.state, OperationState::Failed);
        assert_eq!(done.error.unwrap().code, ErrorCode::MalformedResponse);
        assert!(done.result.is_none());
        assert_eq!(stub.count(), count);
    }
}

#[tokio::test]
async fn mismatched_network_blocks_the_whole_delegation_sequence() {
    let stub = Stub::new(|_| envelope(json!("0x2")));
    let dir = TempDir::new("delegation-network");
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    let started = engine
        .start_account_inspection(request(&stub.url, "read"))
        .await
        .unwrap();
    let done = until_terminal(&engine, started.id).await;
    assert_eq!(done.error.unwrap().code, ErrorCode::IdentityMismatch);
    assert_eq!(stub.count(), 1);
}

#[tokio::test]
async fn timeout_and_cancel_preserve_completed_evidence_and_never_retry() {
    for cancel in [false, true] {
        let stub = Stub::new(move |request| {
            envelope(match request["method"].as_str().unwrap() {
                "eth_chainId" => json!("0x1"),
                "eth_getBlockByNumber" => block(),
                "eth_getCode" => {
                    std::thread::sleep(Duration::from_millis(250));
                    json!("0x")
                }
                _ => unreachable!(),
            })
        });
        let dir = TempDir::new("delegation-stop");
        let mut config = config_with(1, Duration::from_millis(100));
        config.cancel_grace = Duration::from_millis(5);
        let engine = open_engine(open_store(dir.path()).await, config).await;
        let started = engine
            .start_account_inspection(request(&stub.url, "read"))
            .await
            .unwrap();
        if cancel {
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while stub.count() < 3 {
                assert!(std::time::Instant::now() < deadline);
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            engine.cancel(started.id).await.unwrap();
        }
        let done = until_terminal(&engine, started.id).await;
        assert_eq!(
            done.state,
            if cancel {
                OperationState::Cancelled
            } else {
                OperationState::Failed
            }
        );
        if !cancel {
            assert_eq!(done.error.unwrap().code, ErrorCode::RequestTimeout);
        }
        assert!(done.result.is_none());
        let page = engine
            .trace_page(started.id, None, 100)
            .await
            .unwrap()
            .unwrap();
        assert!(
            page.entries
                .iter()
                .any(|entry| entry.kind == TraceKind::ArtifactStored)
        );
        engine.wait_for_idle().await.unwrap();
        assert_eq!(stub.count(), 3);
        engine
            .start_account_inspection(request(&stub.url, "read"))
            .await
            .unwrap();
        assert_eq!(stub.count(), 3);
    }
}

#[tokio::test]
async fn oversized_code_response_is_bounded_without_retry() {
    let stub = Stub::for_code(format!("0x{}", "ab".repeat(1024)));
    let dir = TempDir::new("delegation-size");
    let mut config = config_with(100, Duration::from_secs(2));
    config.max_response_bytes = 512;
    let engine = open_engine(open_store(dir.path()).await, config).await;
    let started = engine
        .start_account_inspection(request(&stub.url, "read"))
        .await
        .unwrap();
    let done = until_terminal(&engine, started.id).await;
    assert_eq!(done.error.unwrap().code, ErrorCode::ResponseTooLarge);
    assert!(done.result.is_none());
    assert_eq!(stub.count(), 3);
}

#[tokio::test]
async fn derived_delegate_and_code_size_credential_collisions_never_persist() {
    use engine::domain::connection::{
        BindConnectionCredentialRequest, ConnectionFamily, ConnectionProfile,
    };
    for (secret, code) in [
        ("ab".repeat(20), format!("0xef0100{}", "AB".repeat(20))),
        (
            "secret-for-rpc-12345".to_string(),
            format!("0xef0100{}", hex::encode("secret-for-rpc-12345")),
        ),
        ("23".to_string(), format!("0x{}", "12".repeat(23))),
    ] {
        let stub = Stub::for_code(code);
        let dir = TempDir::new("delegation-credential");
        let engine = open_engine(
            open_store(dir.path()).await,
            config_with(1, Duration::from_secs(2)),
        )
        .await;
        let endpoint = format!("{}?api-key={{credential}}", stub.url);
        engine
            .bind_connection_credential(BindConnectionCredentialRequest {
                profile: ConnectionProfile {
                    family: ConnectionFamily::EvmRpc,
                    endpoint: endpoint.clone(),
                },
                credential: secret.clone(),
            })
            .await
            .unwrap();
        let started = engine
            .start_account_inspection(request(&endpoint, "read"))
            .await
            .unwrap();
        let done = until_terminal(&engine, started.id).await;
        assert_eq!(done.state, OperationState::Failed);
        assert!(done.result.is_none());
        assert_eq!(
            done.error.as_ref().unwrap().code,
            ErrorCode::MalformedResponse
        );
        let record = serde_json::to_string(&done).unwrap();
        let trace = serde_json::to_string(&engine.trace_page(started.id, None, 100).await.unwrap())
            .unwrap();
        // A two-digit credential may coincide with timestamps or IDs; assert
        // its protocol projection is absent, then scan long markers bytewise.
        assert!(!record.contains("code_size"));
        assert!(!trace.contains("code_size"));
        engine.wait_for_idle().await.unwrap();
        if secret.len() >= 16 {
            assert!(!record.contains(&secret));
            assert!(!trace.contains(&secret));
            scan(dir.path(), secret.as_bytes());
        }
    }
}

fn scan(path: &std::path::Path, secret: &[u8]) {
    for entry in std::fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            scan(&path, secret);
        } else {
            let bytes = std::fs::read(&path).unwrap();
            assert!(!bytes.windows(secret.len()).any(|window| window == secret));
        }
    }
}
