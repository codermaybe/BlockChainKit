//! Offline GET evidence, credential isolation, finite lifecycle and recovery.
mod common;
use common::*;
use engine::{
    adapters::{
        credentials::SessionCredentialVault, explorer::EtherscanExplorer,
        factory::DefaultChainFactory,
    },
    domain::{
        connection::{BindConnectionCredentialRequest, ConnectionFamily, ConnectionProfile},
        error::ErrorCode,
        explorer::{ExplorerQuery, StartExplorerRequest},
        operation::{OperationState, ReadKind},
        trace::TraceKind,
    },
    engine::{Engine, EngineConfig, ExternalServices},
    ports::{
        chain::{ChainCallError, RawResponse, ReadEvidence},
        explorer::{ExplorerConnection, ExplorerPort},
        records::RecordsPort,
    },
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
const ADDRESS: &str = "0x1111111111111111111111111111111111111111";
const SECRET: &str = "fixture-session-connection-secret";
struct Stub {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Stub {
    fn new(body: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/v2/api", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(vec![]));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, stopped) = (requests.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                let Ok((mut socket, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                };
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut bytes = vec![];
                loop {
                    let mut chunk = [0; 2048];
                    let n = socket.read(&mut chunk).unwrap();
                    assert!(n > 0 && bytes.len() < 16384);
                    bytes.extend_from_slice(&chunk[..n]);
                    if bytes.windows(4).any(|p| p == b"\r\n\r\n") {
                        break;
                    }
                }
                seen.lock().unwrap().push(
                    String::from_utf8(bytes)
                        .unwrap()
                        .lines()
                        .next()
                        .unwrap()
                        .to_string(),
                );
                let _ = write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            }
        });
        Self {
            url,
            requests,
            stop,
            thread: Some(thread),
        }
    }
}
impl Drop for Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.thread.take().unwrap().join().unwrap();
    }
}
fn profile(endpoint: &str) -> ConnectionProfile {
    ConnectionProfile {
        family: ConnectionFamily::Explorer,
        endpoint: endpoint.into(),
    }
}
fn request(id: &str, endpoint: &str, query: ExplorerQuery) -> StartExplorerRequest {
    StartExplorerRequest {
        request_id: id.into(),
        endpoint: endpoint.into(),
        chain_id: "11155111".into(),
        address: ADDRESS.into(),
        query,
    }
}
async fn open(dir: &TempDir, port: Arc<dyn ExplorerPort>, config: EngineConfig) -> Arc<Engine> {
    Engine::open_with_services(
        open_store(dir.path()).await,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(128, 16 * 1024)),
        ExternalServices {
            abi_files: None,
            transactions: None,
            explorer: Some(port),
            solana: None,
        },
        config,
    )
    .await
    .unwrap()
}
async fn bind(engine: &Engine, endpoint: &str, secret: &str) {
    engine
        .bind_connection_credential(BindConnectionCredentialRequest {
            profile: profile(endpoint),
            credential: secret.into(),
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn native_v2_preserves_exact_balance_provenance_and_replays_without_http_or_credentials() {
    let stub = Stub::new(
        json!({"status":"1","message":"OK","result":"184467440737095516170000"}).to_string(),
    );
    let dir = TempDir::new("explorer-balance");
    let engine = open(
        &dir,
        Arc::new(EtherscanExplorer),
        config_with(8, Duration::from_secs(2)),
    )
    .await;
    bind(&engine, &stub.url, SECRET).await;
    let started = engine
        .start_explorer_read(request("balance", &stub.url, ExplorerQuery::Balance))
        .await
        .unwrap();
    let done = until_terminal(&engine, started.id).await;
    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(done.observed_chain_id, None);
    assert_eq!(done.result.as_ref().unwrap().kind, ReadKind::Explorer);
    assert_eq!(
        serde_json::from_str::<Value>(&done.result.as_ref().unwrap().value).unwrap()["amount"],
        "184467440737095516170000"
    );
    let wire = stub.requests.lock().unwrap()[0].clone();
    assert!(wire.starts_with("GET /v2/api?"));
    let url = url::Url::parse(&format!(
        "http://stub{}",
        wire.split_whitespace().nth(1).unwrap()
    ))
    .unwrap();
    let params: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(params["chainid"], "11155111");
    assert_eq!(params["apikey"], SECRET);
    assert_eq!(params["action"], "balance");
    let trace = engine
        .trace_page(done.id, None, 100)
        .await
        .unwrap()
        .unwrap();
    assert!(
        trace
            .entries
            .iter()
            .any(|e| e.kind == TraceKind::ApiRequest)
    );
    assert!(
        !trace
            .entries
            .iter()
            .any(|e| e.kind == TraceKind::IdentityProbed)
    );
    assert!(!serde_json::to_string(&done).unwrap().contains(SECRET));
    assert!(!serde_json::to_string(&trace).unwrap().contains(SECRET));
    engine
        .forget_connection_credential(profile(&stub.url))
        .await
        .unwrap();
    assert_eq!(
        engine
            .start_explorer_read(request("balance", &stub.url, ExplorerQuery::Balance))
            .await
            .unwrap(),
        done
    );
    let mut conflict = request("balance", &stub.url, ExplorerQuery::Balance);
    conflict.chain_id = "1".into();
    assert_eq!(
        engine.start_explorer_read(conflict).await.unwrap_err().code,
        ErrorCode::RequestIdConflict
    );
    assert_eq!(stub.requests.lock().unwrap().len(), 1);
    let id = done.id;
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let engine = open(&dir, Arc::new(EtherscanExplorer), fast_config()).await;
    assert!(
        !engine
            .connection_status(profile(&stub.url))
            .await
            .unwrap()
            .has_credential
    );
    assert_eq!(engine.get_operation(id).await.unwrap().unwrap(), done);
    assert_eq!(stub.requests.lock().unwrap().len(), 1);
}
#[tokio::test]
async fn empty_history_is_success_but_quota_failure_is_durable_rejection() {
    for (label, body, state, code) in [
        (
            "empty",
            json!({"status":"0","message":"No transactions found","result":[]}),
            OperationState::Succeeded,
            None,
        ),
        (
            "quota",
            json!({"status":"0","message":"NOTOK","result":"Max rate limit reached"}),
            OperationState::Failed,
            Some(ErrorCode::ExplorerRejected),
        ),
        (
            "false-empty",
            json!({"status":"0","message":"NOTOK","result":[]}),
            OperationState::Failed,
            Some(ErrorCode::ExplorerRejected),
        ),
    ] {
        let stub = Stub::new(body.to_string());
        let dir = TempDir::new(label);
        let engine = open(
            &dir,
            Arc::new(EtherscanExplorer),
            config_with(4096, Duration::from_secs(2)),
        )
        .await;
        let started = engine
            .start_explorer_read(request(
                label,
                &stub.url,
                ExplorerQuery::Transactions { page: 1, limit: 10 },
            ))
            .await
            .unwrap();
        let done = until_terminal(&engine, started.id).await;
        assert_eq!(done.state, state);
        assert_eq!(done.error.map(|e| e.code), code);
        assert_eq!(stub.requests.lock().unwrap().len(), 1);
        engine.wait_for_idle().await.unwrap();
    }
}
#[tokio::test]
async fn rejects_plaintext_hex_numeric_and_normalized_secret_echoes_before_storage() {
    for (label, secret, result) in [
        ("text", SECRET, json!(SECRET)),
        ("hex", SECRET, json!(format!("0x{}", hex::encode(SECRET)))),
        (
            "decimal",
            "000184467440737095516170",
            json!("184467440737095516170"),
        ),
    ] {
        let stub = Stub::new(json!({"status":"1","message":"OK","result":result}).to_string());
        let dir = TempDir::new(label);
        let engine = open(
            &dir,
            Arc::new(EtherscanExplorer),
            config_with(1, Duration::from_secs(2)),
        )
        .await;
        bind(&engine, &stub.url, secret).await;
        let started = engine
            .start_explorer_read(request(label, &stub.url, ExplorerQuery::Balance))
            .await
            .unwrap();
        let done = until_terminal(&engine, started.id).await;
        assert_eq!(done.state, OperationState::Failed);
        assert_eq!(
            done.error.as_ref().unwrap().code,
            ErrorCode::MalformedResponse
        );
        engine.wait_for_idle().await.unwrap();
        drop(engine);
        let bytes = std::fs::read(dir.path().join("records.db")).unwrap();
        assert!(
            !bytes
                .windows(secret.len())
                .any(|part| part == secret.as_bytes())
        );
        let hex = hex::encode(secret);
        assert!(!bytes.windows(hex.len()).any(|part| part == hex.as_bytes()));
    }
}
#[tokio::test]
async fn bounded_history_rejects_foreign_transactions_and_invalid_limits_before_http() {
    let tx = json!({"hash":format!("0x{}","a".repeat(64)),"timeStamp":"1710000000","from":ADDRESS,"to":"","value":"999999999999999999999999","isError":"0"});
    let mut foreign = tx.clone();
    foreign["from"] = json!("0x2222222222222222222222222222222222222222");
    for (label, rows, state) in [
        ("valid", vec![tx.clone()], OperationState::Succeeded),
        ("foreign", vec![foreign], OperationState::Failed),
    ] {
        let stub = Stub::new(json!({"status":"1","message":"OK","result":rows}).to_string());
        let dir = TempDir::new(label);
        let engine = open(
            &dir,
            Arc::new(EtherscanExplorer),
            config_with(4096, Duration::from_secs(2)),
        )
        .await;
        assert!(
            engine
                .start_explorer_read(request(
                    "invalid",
                    &stub.url,
                    ExplorerQuery::Transactions {
                        page: 1,
                        limit: 501
                    }
                ))
                .await
                .is_err()
        );
        assert_eq!(stub.requests.lock().unwrap().len(), 0);
        let started = engine
            .start_explorer_read(request(
                label,
                &stub.url,
                ExplorerQuery::Transactions { page: 1, limit: 1 },
            ))
            .await
            .unwrap();
        assert_eq!(until_terminal(&engine, started.id).await.state, state);
        engine.wait_for_idle().await.unwrap();
    }
}
struct Controlled {
    entered: tokio::sync::Notify,
    release: tokio::sync::Semaphore,
}
#[async_trait::async_trait]
impl ExplorerPort for Controlled {
    async fn read(
        &self,
        _: &engine::domain::explorer::ExplorerPlan,
        _: ExplorerConnection,
        _: Duration,
        _: u64,
    ) -> Result<ReadEvidence, ChainCallError> {
        self.entered.notify_one();
        let _permit = self.release.acquire().await.unwrap();
        Ok(ReadEvidence {
            value: json!({"kind":"balance","amount":"1"}).to_string(),
            raw: RawResponse {
                body: "{}".into(),
                size: 2,
                decoded_form: false,
            },
        })
    }
}
#[tokio::test]
async fn pending_cancel_has_a_bounded_grace_but_definite_result_wins() {
    for late in [false, true] {
        let dir = TempDir::new("explorer-cancel");
        let port = Arc::new(Controlled {
            entered: tokio::sync::Notify::new(),
            release: tokio::sync::Semaphore::new(0),
        });
        let engine = open(&dir, port.clone(), fast_config()).await;
        let started = engine
            .start_explorer_read(request(
                "cancel",
                "https://explorer.example/v2/api",
                ExplorerQuery::Balance,
            ))
            .await
            .unwrap();
        port.entered.notified().await;
        engine.cancel(started.id).await.unwrap();
        if late {
            port.release.add_permits(1);
        }
        let done = until_terminal(&engine, started.id).await;
        assert_eq!(
            done.state,
            if late {
                OperationState::Succeeded
            } else {
                OperationState::Cancelled
            }
        );
        let trace = engine
            .trace_page(done.id, None, 100)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            trace
                .entries
                .iter()
                .any(|e| e.kind == TraceKind::CancelRace),
            late
        );
        engine.wait_for_idle().await.unwrap();
    }
}
#[tokio::test]
async fn explicit_timeout_and_saturation_are_durable_failures() {
    let dir = TempDir::new("explorer-timeout");
    let port = Arc::new(Controlled {
        entered: tokio::sync::Notify::new(),
        release: tokio::sync::Semaphore::new(0),
    });
    let mut config = fast_config();
    config.max_concurrent_operations = 1;
    let engine = open(&dir, port.clone(), config).await;
    let first = engine
        .start_explorer_read(request(
            "first",
            "https://explorer.example/v2/api",
            ExplorerQuery::Balance,
        ))
        .await
        .unwrap();
    port.entered.notified().await;
    let second = engine
        .start_explorer_read(request(
            "second",
            "https://explorer.example/v2/api",
            ExplorerQuery::Balance,
        ))
        .await
        .unwrap();
    assert_eq!(
        until_terminal(&engine, second.id).await.error.unwrap().code,
        ErrorCode::Unsupported
    );
    assert_eq!(
        until_terminal(&engine, first.id).await.error.unwrap().code,
        ErrorCode::RequestTimeout
    );
    engine.wait_for_idle().await.unwrap();
}
#[tokio::test]
async fn recovery_interrupts_an_existing_explorer_record_without_http() {
    let dir = TempDir::new("explorer-recovery");
    let store = open_store(dir.path()).await;
    let request = request(
        "recover",
        "https://explorer.example/v2/api",
        ExplorerQuery::Balance,
    );
    let plan = request.validate().unwrap();
    let digest = engine::domain::plan::digest_hex(&serde_json::to_string(&plan).unwrap());
    let claimed = store
        .claim_and_create(engine::ports::records::ClaimRequest {
            now_ms: 1,
            request_id: request.request_id,
            plan_digest: digest,
            plan_snapshot: serde_json::to_value(plan).unwrap(),
            adapter_kind: engine::domain::operation::AdapterKind::Explorer,
            effect_class: engine::domain::operation::EffectClass::Read,
            source_operation_id: None,
            first_entries: vec![],
        })
        .await
        .unwrap();
    drop(store);
    let engine = open(&dir, Arc::new(EtherscanExplorer), fast_config()).await;
    assert_eq!(
        engine
            .get_operation(claimed.record.id)
            .await
            .unwrap()
            .unwrap()
            .state,
        OperationState::Interrupted
    );
}

#[tokio::test]
async fn rejects_malformed_typed_balances_and_oversized_bodies_without_guessing() {
    for (label, body, limit, code) in [
        ("number", json!({"status":"1","result":18446744073709551615_u64}).to_string(), 4096, ErrorCode::MalformedResponse),
        ("overflow", json!({"status":"1","result":"999999999999999999999999999999999999999999999999999999999999999999999999999999"}).to_string(), 4096, ErrorCode::MalformedResponse),
        ("invalid-json", "not json".into(), 4096, ErrorCode::MalformedResponse),
        ("too-large", "x".repeat(4097), 4096, ErrorCode::ResponseTooLarge),
    ] {
        let stub = Stub::new(body);
        let dir = TempDir::new(label);
        let mut config = config_with(64, Duration::from_secs(2));
        config.max_response_bytes = limit;
        let engine = open(&dir, Arc::new(EtherscanExplorer), config).await;
        let started = engine.start_explorer_read(request(label, &stub.url, ExplorerQuery::Balance)).await.unwrap();
        let done = until_terminal(&engine, started.id).await;
        assert_eq!(done.state, OperationState::Failed);
        assert_eq!(done.error.unwrap().code, code);
        engine.wait_for_idle().await.unwrap();
    }
}
