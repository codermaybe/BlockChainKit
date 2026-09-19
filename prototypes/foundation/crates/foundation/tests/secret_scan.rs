//! Credential absence: a separately supplied Session Credential is injected
//! into the runtime endpoint but must never appear in database, artifacts,
//! journal, records, or a malicious node's echoed error evidence.

mod common;

use common::*;
use foundation::domain::error::ErrorCode;
use foundation::domain::plan::{RawAdapterSpec, RawMethod};
use foundation::engine::StartRequest;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

/// Minimal one-shot HTTP server answering one JSON-RPC chainId request.
fn spawn_stub(response_body: String) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let handle = std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        // Read until the full request (headers + content-length body) arrives.
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&buf[..pos]).to_ascii_lowercase();
                        let body_len = headers
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok());
                        if body_len.is_some_and(|len| buf.len() >= pos + 4 + len) {
                            break;
                        }
                    }
                }
                Err(_) => break,
            }
        }
        let body = response_body.as_bytes();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.write_all(body);
    });
    (format!("http://127.0.0.1:{port}"), handle)
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn credentials_never_reach_persistence_or_evidence() {
    let (base, server) = spawn_stub("{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":\"0x7b\"}".into());
    let dir = TempDir::new("secret-scan");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, config_with(4096, Duration::from_secs(5))).await;
    let credential_ref = engine
        .import_connection_credential("TOPSECRET".into())
        .await
        .expect("import credential");

    let request = StartRequest {
        request_id: "s1".into(),
        adapter: RawAdapterSpec::JsonRpc {
            endpoint: format!("{base}/rpc?apikey={{credential}}&block=1"),
            credential_ref: Some(credential_ref),
        },
        method: RawMethod::ChainId,
        expected_network: None,
        source_operation_id: None,
    };

    let record = engine
        .start_account_inspection(request)
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(
        done.state,
        foundation::domain::operation::OperationState::Succeeded
    );
    assert_eq!(done.observed_chain_id.as_deref(), Some("0x7b"));
    server.join().expect("stub served");

    // Active scan: every durable byte the store owns is searched for the
    // credential material.
    let secrets: [&str; 1] = ["TOPSECRET"];
    let mut scanned_files = 0;
    for entry in std::fs::read_dir(dir.path()).expect("data dir") {
        let path = entry.expect("entry").path();
        if !path.is_file() {
            continue;
        }
        let bytes = std::fs::read(&path).expect("read file");
        scanned_files += 1;
        for secret in secrets {
            assert!(
                find_subsequence(&bytes, secret.as_bytes()).is_none(),
                "credential material {secret:?} leaked into {}",
                path.display()
            );
        }
    }
    let artifacts_dir = dir.path().join("artifacts");
    if artifacts_dir.is_dir() {
        for entry in std::fs::read_dir(&artifacts_dir).expect("artifacts dir") {
            let path = entry.expect("entry").path();
            let bytes = std::fs::read(&path).expect("read artifact");
            scanned_files += 1;
            for secret in secrets {
                assert!(
                    find_subsequence(&bytes, secret.as_bytes()).is_none(),
                    "credential material {secret:?} leaked into artifact {}",
                    path.display()
                );
            }
        }
    }
    assert!(
        scanned_files >= 1,
        "the scan must actually read durable files"
    );

    // The journal still shows a diagnosable, fingerprinted endpoint.
    let page = engine
        .trace_page(record.id, None, 500)
        .await
        .expect("trace")
        .expect("page");
    let plan_entry = page
        .entries
        .iter()
        .find(|e| e.kind.as_str() == "plan_prepared")
        .expect("plan_prepared entry");
    let endpoint = plan_entry
        .detail
        .get("endpoint")
        .and_then(|v| v.as_str())
        .expect("endpoint detail");
    assert!(
        endpoint.contains("cred-"),
        "fingerprint markers must be visible: {endpoint}"
    );
    assert!(
        endpoint.contains("block=1"),
        "non-credential params stay visible: {endpoint}"
    );
    assert!(
        endpoint.contains("127.0.0.1"),
        "the host stays visible: {endpoint}"
    );
    for secret in secrets {
        assert!(
            !endpoint.contains(secret),
            "endpoint detail leaked {secret}: {endpoint}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn malicious_node_credential_echo_is_scrubbed_before_persistence() {
    let secret = "ECHOED_\"\\_SESSION_TOKEN";
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "error": { "code": -32000, "message": format!("token {secret}"), "data": secret },
    })
    .to_string();
    let (base, server) = spawn_stub(body);
    let dir = TempDir::new("secret-echo");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, config_with(4096, Duration::from_secs(5))).await;
    let credential_ref = engine
        .import_connection_credential(secret.into())
        .await
        .expect("import credential");

    let record = engine
        .start_account_inspection(StartRequest {
            request_id: "echo-1".into(),
            adapter: RawAdapterSpec::JsonRpc {
                endpoint: format!("{base}/{{credential}}"),
                credential_ref: Some(credential_ref),
            },
            method: RawMethod::ChainId,
            expected_network: None,
            source_operation_id: None,
        })
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(
        done.state,
        foundation::domain::operation::OperationState::Failed
    );
    server.join().expect("stub served");

    let json_literal = serde_json::to_string(secret).expect("escape secret");
    let escaped_secret = json_literal
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .expect("json string quotes");

    for entry in std::fs::read_dir(dir.path()).expect("data dir") {
        let path = entry.expect("entry").path();
        if path.is_file() {
            let bytes = std::fs::read(&path).expect("read durable file");
            assert!(
                find_subsequence(&bytes, secret.as_bytes()).is_none(),
                "echoed credential leaked into {}",
                path.display()
            );
            assert!(
                find_subsequence(&bytes, escaped_secret.as_bytes()).is_none(),
                "reversibly escaped credential leaked into {}",
                path.display()
            );
        }
    }
    let page = engine
        .trace_page(record.id, None, 500)
        .await
        .expect("trace")
        .expect("page");
    let serialized = serde_json::to_string(&page).expect("trace json");
    assert!(!serialized.contains(secret));
    assert!(!serialized.contains(escaped_secret));
    assert!(serialized.contains("credential-redacted"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn malformed_reversibly_encoded_credential_is_never_persisted() {
    let secret = "SECRETX";
    let encoded = r"\u0053\u0045\u0043\u0052\u0045\u0054\u0058";
    let (base, server) = spawn_stub(format!(r#"{{"broken":"{encoded}""#));
    let dir = TempDir::new("secret-encoded");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, config_with(4096, Duration::from_secs(5))).await;
    let credential_ref = engine
        .import_connection_credential(secret.into())
        .await
        .expect("import credential");

    let record = engine
        .start_account_inspection(StartRequest {
            request_id: "encoded-1".into(),
            adapter: RawAdapterSpec::JsonRpc {
                endpoint: format!("{base}/{{credential}}"),
                credential_ref: Some(credential_ref),
            },
            method: RawMethod::ChainId,
            expected_network: None,
            source_operation_id: None,
        })
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(
        done.state,
        foundation::domain::operation::OperationState::Failed
    );
    server.join().expect("stub served");

    for entry in std::fs::read_dir(dir.path()).expect("data dir") {
        let path = entry.expect("entry").path();
        if path.is_file() {
            let bytes = std::fs::read(&path).expect("read durable file");
            for forbidden in [secret, encoded] {
                assert!(
                    find_subsequence(&bytes, forbidden.as_bytes()).is_none(),
                    "reversible credential form {forbidden:?} leaked into {}",
                    path.display()
                );
            }
        }
    }
    let page = engine
        .trace_page(record.id, None, 500)
        .await
        .expect("trace")
        .expect("page");
    let serialized = serde_json::to_string(&page).expect("trace json");
    assert!(!serialized.contains(secret));
    assert!(!serialized.contains(encoded));
    assert!(serialized.contains("credential-redacted"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn typed_quantity_echo_of_credential_is_rejected_before_persistence() {
    let secret = "0x00007B";
    let (base, server) = spawn_stub(r#"{"jsonrpc":"2.0","id":1,"result":"0x7b"}"#.into());
    let dir = TempDir::new("secret-typed-result");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, config_with(4096, Duration::from_secs(5))).await;
    let credential_ref = engine
        .import_connection_credential(secret.into())
        .await
        .expect("import credential");

    let record = engine
        .start_account_inspection(StartRequest {
            request_id: "typed-result-1".into(),
            adapter: RawAdapterSpec::JsonRpc {
                endpoint: format!("{base}/{{credential}}"),
                credential_ref: Some(credential_ref),
            },
            method: RawMethod::ChainId,
            expected_network: None,
            source_operation_id: None,
        })
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(
        done.state,
        foundation::domain::operation::OperationState::Failed
    );
    assert_eq!(done.observed_chain_id, None);
    server.join().expect("stub served");

    let database = std::fs::read(dir.path().join("records.db")).expect("read database");
    assert!(
        find_subsequence(&database, secret.as_bytes()).is_none(),
        "typed credential representation leaked"
    );
    let page = engine
        .trace_page(record.id, None, 500)
        .await
        .expect("trace")
        .expect("page");
    let serialized = serde_json::to_string(&page).expect("trace json");
    assert!(!serialized.contains("\"0x7b\""));
    assert!(!serialized.contains("\"123\""));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn numeric_rpc_error_code_does_not_echo_a_credential() {
    let secret = "-32000";
    let body = r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"failure"}}"#;
    let (base, server) = spawn_stub(body.into());
    let dir = TempDir::new("secret-typed-code");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, config_with(4096, Duration::from_secs(5))).await;
    let credential_ref = engine
        .import_connection_credential(secret.into())
        .await
        .expect("import credential");

    let record = engine
        .start_account_inspection(StartRequest {
            request_id: "typed-code-1".into(),
            adapter: RawAdapterSpec::JsonRpc {
                endpoint: format!("{base}/{{credential}}"),
                credential_ref: Some(credential_ref),
            },
            method: RawMethod::ChainId,
            expected_network: None,
            source_operation_id: None,
        })
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(
        done.state,
        foundation::domain::operation::OperationState::Failed
    );
    server.join().expect("stub served");

    let database = std::fs::read(dir.path().join("records.db")).expect("read database");
    assert!(
        find_subsequence(&database, secret.as_bytes()).is_none(),
        "node-derived numeric credential leaked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_adapter_rejects_a_response_larger_than_its_hard_limit() {
    let body = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":\"0x{}\"}}",
        "ab".repeat(128)
    );
    let (base, server) = spawn_stub(body);
    let dir = TempDir::new("response-limit");
    let store = open_store(dir.path()).await;
    let mut config = config_with(4096, Duration::from_secs(5));
    config.max_response_bytes = 64;
    let engine = open_engine(store, config).await;

    let record = engine
        .start_account_inspection(StartRequest {
            request_id: "limit-1".into(),
            adapter: RawAdapterSpec::JsonRpc {
                endpoint: base,
                credential_ref: None,
            },
            method: RawMethod::ChainId,
            expected_network: None,
            source_operation_id: None,
        })
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    server.join().expect("stub served");

    assert_eq!(
        done.state,
        foundation::domain::operation::OperationState::Failed
    );
    let error = done.error.expect("structured error");
    assert_eq!(error.code, ErrorCode::ResponseTooLarge);
    assert_eq!(
        error.detail.get("limit").and_then(|value| value.as_u64()),
        Some(64)
    );
}
