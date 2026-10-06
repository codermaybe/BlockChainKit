//! Durable generic reads against a loopback-only server. No public RPC calls.
mod common;
use common::*;
use engine::domain::error::ErrorCode;
use engine::domain::operation::{OperationState, ReadKind};
use engine::domain::plan::{RawAdapterSpec, RawMethod};
use engine::engine::StartRequest;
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
    stopped: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Stub {
    fn new(reply: impl Fn(&Value) -> String + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stopped = Arc::new(AtomicBool::new(false));
        let (seen, stop) = (requests.clone(), stopped.clone());
        let worker = std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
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
                let body = if request["method"] == "eth_chainId" {
                    r#"{"jsonrpc":"2.0","id":1,"result":"0x1"}"#.to_string()
                } else {
                    reply(&request)
                };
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
            stopped,
            worker: Some(worker),
        }
    }
    fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}
impl Drop for Stub {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.worker.take().unwrap().join().unwrap();
    }
}
fn request(id: &str, endpoint: &str, method: &str, params: Value) -> StartRequest {
    StartRequest {
        request_id: id.into(),
        adapter: RawAdapterSpec::JsonRpc {
            endpoint: endpoint.into(),
            credential_ref: None,
        },
        method: RawMethod::RpcRead {
            method: method.into(),
            params,
        },
        expected_network: Some("0x1".into()),
        source_operation_id: None,
    }
}

#[tokio::test]
async fn preserves_json_shapes_exact_numbers_and_reloads_without_reissuing_reads() {
    let stub = Stub::new(|request| {
        match request["method"].as_str().unwrap() {
            "eth_getBlockByNumber" => r#"{"jsonrpc":"2.0","id":1,"result":{"number":"0x123","large":184467440737095516170,"transactions":[]}}"#.into(),
            "eth_getLogs" => r#"{"jsonrpc":"2.0","id":1,"result":[{"data":"0x","topics":[]}]}"#.into(),
            "eth_getTransactionReceipt" => r#"{"jsonrpc":"2.0","id":1,"result":null}"#.into(),
            method => panic!("unexpected {method}"),
        }
    });
    let dir = TempDir::new("rpc-shapes");
    let engine = open_engine(
        open_store(dir.path()).await,
        config_with(128, Duration::from_secs(2)),
    )
    .await;
    let mut completed = Vec::new();
    for (id, method, params) in [
        ("block", "eth_getBlockByNumber", json!(["latest", true])),
        (
            "logs",
            "eth_getLogs",
            json!([{"fromBlock":"0x1","toBlock":"0x2"}]),
        ),
        ("receipt", "eth_getTransactionReceipt", json!(["hash"])),
    ] {
        let started = engine
            .start_account_inspection(request(id, &stub.url, method, params.clone()))
            .await
            .unwrap();
        let done = until_terminal(&engine, started.id).await;
        assert_eq!(done.state, OperationState::Succeeded);
        assert_eq!(done.result.as_ref().unwrap().kind, ReadKind::RpcRead);
        assert_eq!(done.observed_chain_id.as_deref(), Some("0x1"));
        let page = engine
            .trace_page(done.id, None, 100)
            .await
            .unwrap()
            .unwrap();
        assert!(
            page.entries
                .iter()
                .any(|entry| entry.detail["method"] == method && entry.detail["params"] == params)
        );
        let replay = engine
            .start_account_inspection(request(id, &stub.url, method, params))
            .await
            .unwrap();
        assert_eq!(replay.id, done.id);
        completed.push(done);
    }
    assert!(
        completed[0]
            .result
            .as_ref()
            .unwrap()
            .value
            .contains("184467440737095516170")
    );
    assert!(completed[1].result.as_ref().unwrap().value.starts_with('['));
    assert_eq!(completed[2].result.as_ref().unwrap().value, "null");
    assert_eq!(stub.count(), 6);
    let conflict = engine
        .start_account_inspection(request(
            "block",
            &stub.url,
            "eth_getBlockByNumber",
            json!(["earliest", true]),
        ))
        .await
        .unwrap_err();
    assert_eq!(conflict.code, ErrorCode::RequestIdConflict);
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let reopened = open_engine(open_store(dir.path()).await, fast_config()).await;
    for record in completed {
        assert_eq!(
            reopened.get_operation(record.id).await.unwrap().unwrap(),
            record
        );
    }
    assert_eq!(stub.count(), 6);
}

#[tokio::test]
async fn denies_effectful_unknown_and_unbounded_inputs_before_claim_or_network() {
    let dir = TempDir::new("rpc-deny");
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    for method in [
        "eth_sendRawTransaction",
        "eth_sendTransaction",
        "personal_unlockAccount",
        "admin_addPeer",
        "unknown",
    ] {
        let rejected = engine
            .start_account_inspection(request(method, "http://unused.invalid", method, json!([])))
            .await
            .unwrap_err();
        assert_eq!(rejected.code, ErrorCode::Unsupported);
    }
    for params in [json!({}), json!(["x".repeat(1024 * 1024)])] {
        let rejected = engine
            .start_account_inspection(request(
                "invalid",
                "http://unused.invalid",
                "eth_getLogs",
                params,
            ))
            .await
            .unwrap_err();
        assert_eq!(rejected.code, ErrorCode::InvalidRequest);
    }
    assert!(engine.list_operations(None, 100).await.unwrap().is_empty());
}

#[tokio::test]
async fn persists_rpc_rejections_and_identity_mismatch_with_trace() {
    let stub = Stub::new(|_| {
        r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"read rejected"}}"#.into()
    });
    let dir = TempDir::new("rpc-error");
    let engine = open_engine(
        open_store(dir.path()).await,
        config_with(4096, Duration::from_secs(2)),
    )
    .await;
    let started = engine
        .start_account_inspection(request("reject", &stub.url, "eth_getLogs", json!([])))
        .await
        .unwrap();
    let failed = until_terminal(&engine, started.id).await;
    assert_eq!(failed.error.as_ref().unwrap().code, ErrorCode::RpcRejected);
    assert!(
        engine
            .trace_page(failed.id, None, 100)
            .await
            .unwrap()
            .unwrap()
            .entries
            .iter()
            .any(|entry| entry.kind == engine::domain::trace::TraceKind::RpcError)
    );
    let mut mismatch = request("mismatch", &stub.url, "eth_getLogs", json!([]));
    mismatch.expected_network = Some("0x2".into());
    let started = engine.start_account_inspection(mismatch).await.unwrap();
    assert_eq!(
        until_terminal(&engine, started.id)
            .await
            .error
            .unwrap()
            .code,
        ErrorCode::IdentityMismatch
    );
    assert_eq!(stub.count(), 3); // The mismatched connection never sends its read.
}

#[tokio::test]
async fn generic_reads_obey_response_bounds_and_cooperative_cancellation() {
    let stub = Stub::new(|_| json!({"jsonrpc":"2.0","id":1,"result":"x".repeat(2048)}).to_string());
    let dir = TempDir::new("rpc-bounds");
    let mut config = config_with(64, Duration::from_secs(2));
    config.max_response_bytes = 1024;
    let engine = open_engine(open_store(dir.path()).await, config).await;
    let started = engine
        .start_account_inspection(request("large", &stub.url, "eth_getLogs", json!([])))
        .await
        .unwrap();
    assert_eq!(
        until_terminal(&engine, started.id)
            .await
            .error
            .unwrap()
            .code,
        ErrorCode::ResponseTooLarge
    );
    let started = engine
        .start_account_inspection(fake_request(
            "cancel-read",
            engine::domain::plan::Scenario::Hang {
                chain_id: "0x1".into(),
            },
            RawMethod::RpcRead {
                method: "eth_getLogs".into(),
                params: json!([]),
            },
        ))
        .await
        .unwrap();
    until_state(&engine, started.id, OperationState::Running).await;
    engine.cancel(started.id).await.unwrap();
    let cancelled = until_terminal(&engine, started.id).await;
    assert_eq!(cancelled.state, OperationState::Cancelled);
    assert!(cancelled.result.is_none());
}

#[tokio::test]
async fn credential_echo_in_nested_json_and_typed_quantities_never_reaches_records() {
    let stub = Stub::new(|request| {
        let echoed = match request["params"][0].as_str().unwrap() {
            "nested" => json!({ "events": [{ "data": "prefix TOPSECRET suffix" }] }),
            "key" => json!({ "TOPSECRET": true }),
            "number" => json!({ "value": 12345 }),
            "hex" => json!(["0x3039"]),
            "hex-uppercase" => json!(["0xABCD"]),
            "hex-number" => json!({ "value": 43981 }),
            _ => unreachable!(),
        };
        json!({"jsonrpc":"2.0","id":1,"result":echoed}).to_string()
    });
    let dir = TempDir::new("rpc-echo");
    let engine = open_engine(
        open_store(dir.path()).await,
        config_with(64, Duration::from_secs(2)),
    )
    .await;
    for (mode, secret) in [
        ("nested", "TOPSECRET"),
        ("key", "TOPSECRET"),
        ("number", "12345"),
        ("hex", "12345"),
        ("hex-uppercase", "0xabcd"),
        ("hex-number", "0xABCD"),
    ] {
        let reference = engine
            .import_connection_credential(secret.into())
            .await
            .unwrap();
        let mut input = request(mode, &stub.url, "eth_getLogs", json!([mode]));
        input.adapter = RawAdapterSpec::JsonRpc {
            endpoint: format!("{}/?apikey={{credential}}", stub.url),
            credential_ref: Some(reference),
        };
        let started = engine.start_account_inspection(input).await.unwrap();
        let failed = until_terminal(&engine, started.id).await;
        assert_eq!(
            failed.error.as_ref().unwrap().code,
            ErrorCode::MalformedResponse
        );
        let trace = engine
            .trace_page(failed.id, None, 100)
            .await
            .unwrap()
            .unwrap();
        let evidence = format!(
            "{}{}",
            serde_json::to_string(&failed).unwrap(),
            serde_json::to_string(&trace).unwrap()
        );
        assert!(!evidence.contains(secret));
    }
    engine.wait_for_idle().await.unwrap();
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let bytes = std::fs::read(path).unwrap();
            assert!(!bytes.windows(9).any(|part| part == b"TOPSECRET"));
            assert!(!bytes.windows(5).any(|part| part == b"12345"));
        }
    }
}
