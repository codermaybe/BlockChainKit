//! Real HTTP adapter and real signing against an isolated loopback JSON-RPC stub.
mod common;
use common::*;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use engine::adapters::credentials::SessionCredentialVault;
use engine::adapters::factory::DefaultChainFactory;
use engine::adapters::transactions::EvmTransactions;
use engine::domain::operation::OperationState;
use engine::domain::write::{ExecuteWriteRequest, PrepareWriteRequest, WriteIntent};
use engine::engine::Engine;
use serde_json::{Value, json};

struct EstimatePause {
    entered: tokio::sync::oneshot::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}

struct RpcStub {
    url: String,
    stopped: Arc<AtomicBool>,
    broadcasts: Arc<AtomicUsize>,
    receipts: Arc<AtomicBool>,
    rejected_broadcast_response: Arc<AtomicBool>,
    latest_nonce: Arc<AtomicUsize>,
    account_code: Arc<std::sync::Mutex<String>>,
    requests: Arc<std::sync::Mutex<Vec<Value>>>,
    estimate_pause: Arc<std::sync::Mutex<Option<EstimatePause>>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl RpcStub {
    fn new() -> Self {
        Self::with_balances(u128::MAX, 1_000_000_000_000)
    }
    fn with_balances(native_balance: u128, token_balance: u64) -> Self {
        Self::with_fault(native_balance, token_balance, false)
    }
    fn with_fault(native_balance: u128, token_balance: u64, revert_estimate: bool) -> Self {
        Self::with_options(native_balance, token_balance, revert_estimate, 0)
    }
    fn with_options(
        native_balance: u128,
        token_balance: u64,
        revert_estimate: bool,
        estimate_delay_ms: u64,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stopped = Arc::new(AtomicBool::new(false));
        let broadcasts = Arc::new(AtomicUsize::new(0));
        let receipts = Arc::new(AtomicBool::new(true));
        let rejected_broadcast_response = Arc::new(AtomicBool::new(false));
        let rejected_response = rejected_broadcast_response.clone();
        let latest_nonce = Arc::new(AtomicUsize::new(0));
        let account_code = Arc::new(std::sync::Mutex::new("0x".to_string()));
        let (confirmed, mined_nonce, code) =
            (receipts.clone(), latest_nonce.clone(), account_code.clone());
        let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
        let estimate_pause = Arc::new(std::sync::Mutex::new(None::<EstimatePause>));
        let pause = estimate_pause.clone();
        let (stop, sent, seen) = (stopped.clone(), broadcasts.clone(), requests.clone());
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
                let (body_start, body_size) = loop {
                    let mut chunk = [0; 4096];
                    let read = socket.read(&mut chunk).unwrap();
                    assert!(read > 0 && bytes.len() < 1024 * 1024);
                    bytes.extend_from_slice(&chunk[..read]);
                    if let Some(at) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
                        let header = String::from_utf8_lossy(&bytes[..at]).to_ascii_lowercase();
                        let size = header
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .unwrap()
                            .trim()
                            .parse::<usize>()
                            .unwrap();
                        break (at + 4, size);
                    }
                };
                while bytes.len() < body_start + body_size {
                    let mut chunk = [0; 4096];
                    let read = socket.read(&mut chunk).unwrap();
                    assert!(read > 0);
                    bytes.extend_from_slice(&chunk[..read]);
                }
                let request: Value =
                    serde_json::from_slice(&bytes[body_start..body_start + body_size]).unwrap();
                seen.lock().unwrap().push(request.clone());
                let result = match request["method"].as_str().unwrap() {
                    "eth_chainId" => json!("0x1"),
                    "eth_getTransactionCount" => {
                        json!(format!(
                            "0x{:x}",
                            if request["params"][1] == "latest" {
                                mined_nonce.load(Ordering::SeqCst)
                            } else {
                                sent.load(Ordering::SeqCst)
                            }
                        ))
                    }
                    "eth_getCode" => json!(code.lock().unwrap().clone()),
                    "eth_gasPrice" => json!("0x77359400"),
                    "eth_getBlockByNumber" => json!({ "baseFeePerGas": "0x3b9aca00" }),
                    "eth_estimateGas" => json!("0x5208"),
                    "eth_getBalance" => json!(format!("0x{native_balance:x}")),
                    "eth_call" => json!(format!(
                        "0x{:064x}",
                        if request["params"][0]["data"]
                            .as_str()
                            .unwrap()
                            .starts_with("0x70a08231")
                        {
                            token_balance
                        } else {
                            6
                        }
                    )),
                    "eth_sendRawTransaction" => {
                        sent.fetch_add(1, Ordering::SeqCst);
                        let raw = hex::decode(
                            request["params"][0]
                                .as_str()
                                .unwrap()
                                .trim_start_matches("0x"),
                        )
                        .unwrap();
                        json!(format!(
                            "0x{}",
                            hex::encode(alloy_primitives::keccak256(&raw))
                        ))
                    }
                    "eth_getTransactionReceipt" => {
                        if confirmed.load(Ordering::SeqCst) {
                            json!({ "transactionHash": request["params"][0], "status": "0x1" })
                        } else {
                            Value::Null
                        }
                    }
                    method => panic!("unexpected RPC method {method}"),
                };
                if request["method"] == "eth_estimateGas" {
                    let next = pause.lock().unwrap().take();
                    if let Some(next) = next {
                        let _ = next.entered.send(());
                        let _ = next.release.recv_timeout(Duration::from_secs(2));
                    }
                    std::thread::sleep(Duration::from_millis(estimate_delay_ms));
                }
                let response = if rejected_response.load(Ordering::SeqCst)
                    && request["method"] == "eth_sendRawTransaction"
                {
                    json!({"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"upstream submission outcome unavailable"}}).to_string()
                } else if revert_estimate && request["method"] == "eth_estimateGas" {
                    json!({"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"execution reverted","data":format!("0x{}","ab".repeat(4000))}}).to_string()
                } else {
                    json!({"jsonrpc":"2.0","id":1,"result":result}).to_string()
                };
                let _ = write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response.len(),
                    response
                );
            }
        });
        Self {
            url,
            stopped,
            broadcasts,
            receipts,
            rejected_broadcast_response,
            latest_nonce,
            account_code,
            requests,
            estimate_pause,
            worker: Some(worker),
        }
    }

    fn pause_next_estimate(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, waiting) = tokio::sync::oneshot::channel();
        let (resume, release) = std::sync::mpsc::channel();
        *self.estimate_pause.lock().unwrap() = Some(EstimatePause { entered, release });
        (waiting, resume)
    }
}

impl Drop for RpcStub {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.worker.take().unwrap().join().unwrap();
    }
}

async fn core(dir: &TempDir) -> Arc<Engine> {
    let config = config_with(4096, Duration::from_secs(2));
    Engine::open_with_transactions(
        open_store(dir.path()).await,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(8, 1024)),
        Some(Arc::new(EvmTransactions::new(
            config.read_timeout,
            config.max_response_bytes,
        ))),
        config,
    )
    .await
    .unwrap()
}

fn transfer_request(
    stub: &RpcStub,
    identity: &str,
    id: &str,
    intent: WriteIntent,
) -> PrepareWriteRequest {
    PrepareWriteRequest {
        request_id: id.into(),
        endpoint: stub.url.clone(),
        credential_ref: None,
        identity_ref: identity.into(),
        expected_network: "0x1".into(),
        intent,
    }
}
fn replacement_intent(
    source: engine::domain::operation::OperationId,
    cancel: bool,
    percent: &str,
) -> WriteIntent {
    WriteIntent::ReplaceTransaction {
        source_operation_id: source.0,
        action: if cancel {
            engine::domain::write::ReplacementAction::Cancel
        } else {
            engine::domain::write::ReplacementAction::SpeedUp
        },
        fee_increase_percent: percent.into(),
    }
}
async fn submit(engine: &Arc<Engine>, record: &engine::domain::operation::OperationRecord) {
    engine
        .execute_write(ExecuteWriteRequest {
            operation_id: record.id.0,
            plan_digest: record.plan_digest.clone(),
            confirmed: true,
        })
        .await
        .unwrap();
    until_state(engine, record.id, OperationState::Submitted).await;
    engine.wait_for_idle().await.unwrap();
}

#[tokio::test]
async fn advanced_transfer_preserves_large_nonce_data_and_exact_fee_overrides_in_signed_bytes() {
    use alloy_consensus::Transaction;
    use alloy_network::eip2718::Decodable2718;
    use engine::domain::write::TransferOptions;
    let stub = RpcStub::new();
    let dir = TempDir::new("advanced-transfer");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let record = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "advanced",
            WriteIntent::AdvancedTransfer {
                to: format!("0x{:040x}", 2),
                amount: "0.000000000000000001".into(),
                options: TransferOptions {
                    nonce: Some("9007199254740993".into()),
                    gas_limit: Some("30000".into()),
                    max_fee_per_gas_gwei: Some("4.000000001".into()),
                    max_priority_fee_per_gas_gwei: Some("1.000000001".into()),
                    data: Some("0xdeadbeef".into()),
                    ..Default::default()
                },
            },
        ))
        .await
        .unwrap();
    assert_eq!(
        record.plan_snapshot["transaction"]["nonce"],
        "9007199254740993"
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 0);
    submit(&engine, &record).await;
    let requests = stub.requests.lock().unwrap();
    let sent = requests
        .iter()
        .find(|request| request["method"] == "eth_sendRawTransaction")
        .unwrap();
    let raw = hex::decode(sent["params"][0].as_str().unwrap().trim_start_matches("0x")).unwrap();
    let tx = alloy_consensus::TxEnvelope::decode_2718(&mut raw.as_slice()).unwrap();
    assert_eq!(tx.nonce(), 9_007_199_254_740_993);
    assert_eq!(tx.gas_limit(), 30_000);
    assert_eq!(tx.value(), alloy_primitives::U256::from(1));
    assert_eq!(tx.input().as_ref(), &[0xde, 0xad, 0xbe, 0xef]);
    assert_eq!(tx.max_fee_per_gas(), 4_000_000_001);
    assert_eq!(tx.max_priority_fee_per_gas(), Some(1_000_000_001));
}

#[tokio::test]
async fn advanced_transfer_rejects_lower_nonce_conflicting_fees_low_gas_and_invalid_data_before_signing()
 {
    use engine::domain::write::TransferOptions;
    let stub = RpcStub::new();
    stub.broadcasts.store(1, Ordering::SeqCst);
    let dir = TempDir::new("advanced-invalid");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let invalid = [
        TransferOptions {
            nonce: Some("0".into()),
            ..Default::default()
        },
        TransferOptions {
            nonce: Some("1e3".into()),
            ..Default::default()
        },
        TransferOptions {
            gas_limit: Some("100".into()),
            ..Default::default()
        },
        TransferOptions {
            gas_price_gwei: Some("2".into()),
            max_fee_per_gas_gwei: Some("4".into()),
            ..Default::default()
        },
        TransferOptions {
            max_fee_per_gas_gwei: Some("2".into()),
            max_priority_fee_per_gas_gwei: Some("3".into()),
            ..Default::default()
        },
        TransferOptions {
            gas_price_gwei: Some("0.0000000001".into()),
            ..Default::default()
        },
        TransferOptions {
            data: Some("0x123".into()),
            ..Default::default()
        },
    ];
    for (index, options) in invalid.into_iter().enumerate() {
        let error = engine
            .prepare_write(transfer_request(
                &stub,
                &identity.reference,
                &format!("invalid-{index}"),
                WriteIntent::AdvancedTransfer {
                    to: format!("0x{:040x}", 2),
                    amount: "1".into(),
                    options,
                },
            ))
            .await
            .unwrap_err();
        assert_eq!(error.code, engine::domain::error::ErrorCode::InvalidRequest);
    }
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 1);
    assert!(
        stub.requests
            .lock()
            .unwrap()
            .iter()
            .all(|request| request["method"] != "eth_sendRawTransaction")
    );
}

#[tokio::test]
async fn replacement_transfers_ownership_only_at_broadcast_and_preserves_both_receipts() {
    use engine::domain::operation::OperationId;
    use engine::ports::records::RecordsPort;
    let stub = RpcStub::new();
    stub.receipts.store(false, Ordering::SeqCst);
    let dir = TempDir::new("replacement-ownership");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let original = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "original",
            WriteIntent::Transfer {
                to: format!("0x{:040x}", 2),
                amount: "1".into(),
            },
        ))
        .await
        .unwrap();
    submit(&engine, &original).await;
    let first = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "first-replacement",
            replacement_intent(original.id, false, "20"),
        ))
        .await
        .unwrap();
    let second = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "second-replacement",
            replacement_intent(original.id, true, "20"),
        ))
        .await
        .unwrap();
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 1);
    assert_eq!(
        first.plan_snapshot["transaction"]["nonce"],
        original.plan_snapshot["transaction"]["nonce"]
    );
    assert_eq!(
        first.plan_snapshot["transaction"]["fees"]["max_fee_per_gas"],
        "3600000000"
    );
    assert_eq!(
        first.plan_snapshot["transaction"]["fees"]["max_priority_fee_per_gas"],
        "1200000000"
    );
    assert_eq!(second.plan_snapshot["transaction"]["to"], identity.address);
    assert_eq!(second.plan_snapshot["transaction"]["value"], "0");
    engine.cancel(first.id).await.unwrap();
    submit(&engine, &second).await;
    let old = engine.get_operation(original.id).await.unwrap().unwrap();
    assert_eq!(old.state, OperationState::Submitted);
    let newer = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "newer",
            replacement_intent(second.id, false, "20"),
        ))
        .await
        .unwrap();
    assert!(
        engine
            .prepare_write(transfer_request(
                &stub,
                &identity.reference,
                "stale",
                replacement_intent(original.id, false, "20")
            ))
            .await
            .is_err()
    );
    submit(&engine, &newer).await;
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 3);
    let trace = engine
        .trace_page(original.id, None, 200)
        .await
        .unwrap()
        .unwrap();
    assert!(
        trace
            .entries
            .iter()
            .any(|entry| entry.detail["replacement_operation_id"] == second.id.0)
    );
    stub.receipts.store(true, Ordering::SeqCst);
    assert_eq!(
        engine
            .reconcile_write(original.id, None)
            .await
            .unwrap()
            .state,
        OperationState::Succeeded
    );
    assert_eq!(
        engine.reconcile_write(newer.id, None).await.unwrap().state,
        OperationState::Succeeded
    );
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let store = open_store(dir.path()).await;
    assert_eq!(
        store.nonce_owner(1, &identity.address, 0).await.unwrap(),
        Some(OperationId(newer.id.0))
    );
}

#[tokio::test]
async fn replacement_rechecks_receipts_nonce_fees_and_delegated_self_calls_without_broadcasting() {
    let stub = RpcStub::new();
    stub.receipts.store(false, Ordering::SeqCst);
    let dir = TempDir::new("replacement-revalidation");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let original = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "original",
            WriteIntent::Transfer {
                to: format!("0x{:040x}", 2),
                amount: "1".into(),
            },
        ))
        .await
        .unwrap();
    submit(&engine, &original).await;
    assert!(
        engine
            .prepare_write(transfer_request(
                &stub,
                &identity.reference,
                "low-fee",
                replacement_intent(original.id, false, "12")
            ))
            .await
            .is_err()
    );
    *stub.account_code.lock().unwrap() = format!("0xef0100{}", "11".repeat(20));
    assert!(
        engine
            .prepare_write(transfer_request(
                &stub,
                &identity.reference,
                "delegated-cancel",
                replacement_intent(original.id, true, "20")
            ))
            .await
            .is_err()
    );
    *stub.account_code.lock().unwrap() = "0x".into();
    let prepared = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "will-mine",
            replacement_intent(original.id, false, "20"),
        ))
        .await
        .unwrap();
    stub.receipts.store(true, Ordering::SeqCst);
    engine
        .execute_write(ExecuteWriteRequest {
            operation_id: prepared.id.0,
            plan_digest: prepared.plan_digest,
            confirmed: true,
        })
        .await
        .unwrap();
    until_state(&engine, prepared.id, OperationState::Failed).await;
    engine.wait_for_idle().await.unwrap();
    stub.receipts.store(false, Ordering::SeqCst);
    stub.latest_nonce.store(1, Ordering::SeqCst);
    assert!(
        engine
            .prepare_write(transfer_request(
                &stub,
                &identity.reference,
                "used-nonce",
                replacement_intent(original.id, false, "20")
            ))
            .await
            .is_err()
    );
    stub.latest_nonce.store(0, Ordering::SeqCst);
    let after_failure = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "still-owned",
            replacement_intent(original.id, false, "20"),
        ))
        .await
        .unwrap();
    assert_eq!(after_failure.state, OperationState::Prepared);
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn replacement_error_response_keeps_new_nonce_owner_through_restart_without_rebroadcasting() {
    let stub = RpcStub::new();
    stub.receipts.store(false, Ordering::SeqCst);
    let dir = TempDir::new("replacement-response-loss");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let original = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "original",
            WriteIntent::Transfer {
                to: format!("0x{:040x}", 2),
                amount: "1".into(),
            },
        ))
        .await
        .unwrap();
    submit(&engine, &original).await;
    let replacement = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "replacement",
            replacement_intent(original.id, false, "20"),
        ))
        .await
        .unwrap();
    stub.rejected_broadcast_response
        .store(true, Ordering::SeqCst);
    engine
        .execute_write(ExecuteWriteRequest {
            operation_id: replacement.id.0,
            plan_digest: replacement.plan_digest,
            confirmed: true,
        })
        .await
        .unwrap();
    until_state(&engine, replacement.id, OperationState::Indeterminate).await;
    engine.wait_for_idle().await.unwrap();
    assert!(
        engine
            .prepare_write(transfer_request(
                &stub,
                &identity.reference,
                "old-source",
                replacement_intent(original.id, false, "20")
            ))
            .await
            .is_err()
    );
    drop(engine);
    let engine = core(&dir).await;
    assert_eq!(
        engine
            .get_operation(replacement.id)
            .await
            .unwrap()
            .unwrap()
            .state,
        OperationState::Indeterminate
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 2);
    stub.receipts.store(true, Ordering::SeqCst);
    assert_eq!(
        engine
            .reconcile_write(replacement.id, None)
            .await
            .unwrap()
            .state,
        OperationState::Succeeded
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn atomic_replacement_claim_refuses_a_source_that_settled_after_validation() {
    use engine::domain::trace::TraceKind;
    use engine::ports::records::{
        NonceClaim, RecordPatchFields, RecordsPort, ReplacementClaim, StorageError,
    };
    let stub = RpcStub::new();
    stub.receipts.store(false, Ordering::SeqCst);
    let dir = TempDir::new("replacement-atomic-guard");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let original = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "original",
            WriteIntent::Transfer {
                to: format!("0x{:040x}", 2),
                amount: "1".into(),
            },
        ))
        .await
        .unwrap();
    submit(&engine, &original).await;
    let replacement = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "replacement",
            replacement_intent(original.id, false, "20"),
        ))
        .await
        .unwrap();
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let store = open_store(dir.path()).await;
    let source = store.get_record(original.id).await.unwrap().unwrap();
    store
        .commit_transition(
            replacement.id,
            OperationState::Prepared,
            OperationState::Running,
            RecordPatchFields::default(),
            vec![],
        )
        .await
        .unwrap();
    store
        .commit_transition(
            original.id,
            OperationState::Submitted,
            OperationState::Succeeded,
            RecordPatchFields::default(),
            vec![],
        )
        .await
        .unwrap();
    let old_trace = store.trace_page(original.id, None, 200).await.unwrap();
    let error = store
        .commit_transition(
            replacement.id,
            OperationState::Running,
            OperationState::Broadcasting,
            RecordPatchFields {
                nonce_claim: Some(NonceClaim {
                    chain_id: 1,
                    address: identity.address.clone(),
                    nonce: 0,
                    count: 1,
                    replaces: Some(ReplacementClaim {
                        operation_id: original.id,
                        plan_digest: original.plan_digest,
                        transaction_hash: source.result.unwrap().value,
                    }),
                }),
                ..Default::default()
            },
            vec![engine::ports::records::NewEntry::new(
                1,
                TraceKind::BroadcastIntent,
                json!({"test": "must-roll-back"}),
            )],
        )
        .await
        .unwrap_err();
    assert_eq!(error, StorageError::NonceConflict);
    assert_eq!(
        store.nonce_owner(1, &identity.address, 0).await.unwrap(),
        Some(original.id)
    );
    assert_eq!(
        store
            .get_record(replacement.id)
            .await
            .unwrap()
            .unwrap()
            .state,
        OperationState::Running
    );
    assert_eq!(
        store.trace_page(original.id, None, 200).await.unwrap(),
        old_trace
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn concurrent_replacement_authorizations_allow_only_one_new_broadcast() {
    let stub = RpcStub::new();
    stub.receipts.store(false, Ordering::SeqCst);
    let dir = TempDir::new("replacement-concurrency");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let original = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "original",
            WriteIntent::Transfer {
                to: format!("0x{:040x}", 2),
                amount: "1".into(),
            },
        ))
        .await
        .unwrap();
    submit(&engine, &original).await;
    let first = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "first",
            replacement_intent(original.id, false, "20"),
        ))
        .await
        .unwrap();
    let second = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "second",
            replacement_intent(original.id, true, "20"),
        ))
        .await
        .unwrap();
    let authorize = |record: &engine::domain::operation::OperationRecord| ExecuteWriteRequest {
        operation_id: record.id.0,
        plan_digest: record.plan_digest.clone(),
        confirmed: true,
    };
    let (a, b) = tokio::join!(
        engine.execute_write(authorize(&first)),
        engine.execute_write(authorize(&second))
    );
    a.unwrap();
    b.unwrap();
    engine.wait_for_idle().await.unwrap();
    let states = [
        engine.get_operation(first.id).await.unwrap().unwrap().state,
        engine
            .get_operation(second.id)
            .await
            .unwrap()
            .unwrap()
            .state,
    ];
    assert_eq!(
        states
            .iter()
            .filter(|state| **state == OperationState::Submitted)
            .count(),
        1
    );
    assert_eq!(
        states
            .iter()
            .filter(|state| **state == OperationState::Failed)
            .count(),
        1
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn cancellation_requotes_plain_transfer_gas_instead_of_requiring_the_original_contract_budget()
 {
    let stub = RpcStub::new();
    stub.receipts.store(false, Ordering::SeqCst);
    let dir = TempDir::new("replacement-cancel-gas");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let original = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "original-high-gas",
            WriteIntent::AdvancedTransfer {
                to: format!("0x{:040x}", 2),
                amount: "0".into(),
                options: engine::domain::write::TransferOptions {
                    gas_limit: Some("1000000".into()),
                    data: Some("0xdeadbeef".into()),
                    ..Default::default()
                },
            },
        ))
        .await
        .unwrap();
    submit(&engine, &original).await;
    let speedup = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "speedup",
            replacement_intent(original.id, false, "20"),
        ))
        .await
        .unwrap();
    let cancellation = engine
        .prepare_write(transfer_request(
            &stub,
            &identity.reference,
            "cancel",
            replacement_intent(original.id, true, "20"),
        ))
        .await
        .unwrap();
    assert_eq!(speedup.plan_snapshot["transaction"]["gas_limit"], "1000000");
    assert_eq!(speedup.plan_snapshot["transaction"]["input"], "0xdeadbeef");
    assert_eq!(
        cancellation.plan_snapshot["transaction"]["gas_limit"],
        "25200"
    );
    assert_eq!(cancellation.plan_snapshot["transaction"]["input"], "0x");
    submit(&engine, &cancellation).await;
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn native_batch_uses_consecutive_signed_nonces_and_reconciles_children_independently() {
    let stub = RpcStub::new();
    let dir = TempDir::new("real-batch");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let request = engine::domain::batch::PrepareBatchRequest {
        request_id: "real-batch".into(),
        endpoint: stub.url.clone(),
        credential_ref: None,
        identity_ref: identity.reference,
        expected_network: "0x1".into(),
        intents: (2..4)
            .map(|index| WriteIntent::Transfer {
                to: format!("0x{index:040x}"),
                amount: "0.000000000000000001".into(),
            })
            .collect(),
    };
    let batch = engine.prepare_write_batch(request).await.unwrap();
    engine
        .execute_write_batch(ExecuteWriteRequest {
            operation_id: batch.operation.id.0,
            plan_digest: batch.operation.plan_digest,
            confirmed: true,
        })
        .await
        .unwrap();
    until_state(&engine, batch.operation.id, OperationState::Submitted).await;
    engine.wait_for_idle().await.unwrap();
    let sent = stub
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|request| request["method"] == "eth_sendRawTransaction")
        .cloned()
        .collect::<Vec<_>>();
    use alloy_consensus::Transaction;
    use alloy_network::eip2718::Decodable2718;
    let nonces = sent
        .iter()
        .map(|request| {
            let raw = hex::decode(
                request["params"][0]
                    .as_str()
                    .unwrap()
                    .trim_start_matches("0x"),
            )
            .unwrap();
            let signed = alloy_consensus::TxEnvelope::decode_2718(&mut raw.as_slice()).unwrap();
            assert_eq!(signed.value(), alloy_primitives::U256::from(1));
            signed.nonce()
        })
        .collect::<Vec<_>>();
    assert_eq!(nonces, vec![0, 1]);
    let done = engine
        .reconcile_write_batch(batch.operation.id, None)
        .await
        .unwrap();
    assert_eq!(done.operation.state, OperationState::Succeeded);
    assert_ne!(
        done.children[0].result.as_ref().unwrap().value,
        done.children[1].result.as_ref().unwrap().value
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 2);
    let records = serde_json::to_string(&engine.list_operations(None, 100).await.unwrap()).unwrap();
    assert!(!records.contains(&format!("{:064x}", 1)));
}

#[tokio::test]
async fn batch_budget_checks_the_sum_of_values_fees_and_token_amounts_before_authorization() {
    for scenario in ["native-value", "fees", "token"] {
        let token = scenario == "token";
        let stub = RpcStub::with_balances(
            match scenario {
                "token" => u128::MAX,
                "fees" => 100_000_000_000_000,
                _ => 1_500_000_000_000_000_000,
            },
            1_500_000,
        );
        let dir = TempDir::new("batch-budget");
        let engine = core(&dir).await;
        let identity = engine
            .import_session_identity(format!("{:064x}", 1))
            .await
            .unwrap();
        let intents = (2..4)
            .map(|index| {
                let to = format!("0x{index:040x}");
                if token {
                    WriteIntent::TokenTransfer {
                        token: format!("0x{:040x}", 10),
                        to,
                        amount: "1".into(),
                    }
                } else {
                    WriteIntent::Transfer {
                        to,
                        amount: if scenario == "fees" {
                            "0.000000000000000001"
                        } else {
                            "1"
                        }
                        .into(),
                    }
                }
            })
            .collect();
        let error = engine
            .prepare_write_batch(engine::domain::batch::PrepareBatchRequest {
                request_id: "budget".into(),
                endpoint: stub.url.clone(),
                credential_ref: None,
                identity_ref: identity.reference,
                expected_network: "0x1".into(),
                intents,
            })
            .await
            .err()
            .unwrap();
        assert_eq!(error.code, engine::domain::error::ErrorCode::InvalidRequest);
        let records = engine.list_operations(None, 100).await.unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state, OperationState::Failed);
        assert_eq!(
            records[0].effect_class,
            engine::domain::operation::EffectClass::Read
        );
        assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn erc20_batch_encodes_exact_amounts_in_native_core_and_broadcasts_independent_transactions()
{
    let stub = RpcStub::new();
    let dir = TempDir::new("real-token-batch");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let batch = engine
        .prepare_write_batch(engine::domain::batch::PrepareBatchRequest {
            request_id: "tokens".into(),
            endpoint: stub.url.clone(),
            credential_ref: None,
            identity_ref: identity.reference,
            expected_network: "0x1".into(),
            intents: ["1.25", "2.5"]
                .into_iter()
                .enumerate()
                .map(|(index, amount)| WriteIntent::TokenTransfer {
                    token: format!("0x{:040x}", 10),
                    to: format!("0x{:040x}", index + 2),
                    amount: amount.into(),
                })
                .collect(),
        })
        .await
        .unwrap();
    assert_eq!(
        batch.children[0].plan_snapshot["transaction"]["input"]
            .as_str()
            .unwrap(),
        format!("0xa9059cbb{:064x}{:064x}", 2, 1_250_000)
    );
    assert_eq!(
        batch.children[1].plan_snapshot["transaction"]["input"]
            .as_str()
            .unwrap(),
        format!("0xa9059cbb{:064x}{:064x}", 3, 2_500_000)
    );
    engine
        .execute_write_batch(ExecuteWriteRequest {
            operation_id: batch.operation.id.0,
            plan_digest: batch.operation.plan_digest,
            confirmed: true,
        })
        .await
        .unwrap();
    until_state(&engine, batch.operation.id, OperationState::Submitted).await;
    engine.wait_for_idle().await.unwrap();
    let done = engine
        .reconcile_write_batch(batch.operation.id, None)
        .await
        .unwrap();
    assert_eq!(done.operation.state, OperationState::Succeeded);
    assert!(
        done.children
            .iter()
            .all(|child| child.plan_snapshot["transaction"]["value"] == "0")
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn native_quote_sign_broadcast_and_receipt_keep_secret_out_of_every_record() {
    let stub = RpcStub::new();
    let dir = TempDir::new("real-write");
    let engine = core(&dir).await;
    // Public deterministic test scalar; never a real wallet or external node.
    let secret = format!("0x{:064x}", 1);
    let identity = engine
        .import_session_identity(secret.clone())
        .await
        .unwrap();
    assert_eq!(
        engine
            .import_session_identity(secret.clone())
            .await
            .unwrap()
            .reference,
        identity.reference
    );
    let prepared = engine
        .prepare_write(PrepareWriteRequest {
            request_id: "real-write".into(),
            endpoint: stub.url.clone(),
            credential_ref: None,
            identity_ref: identity.reference.clone(),
            expected_network: "0x1".into(),
            intent: WriteIntent::Transfer {
                to: format!("0x{}", "2".repeat(40)),
                amount: "1.000000000000000001".into(),
            },
        })
        .await
        .unwrap();
    let tx = &prepared.plan_snapshot["transaction"];
    assert_eq!(tx["value"], "1000000000000000001");
    assert_eq!(tx["fees"]["max_fee_per_gas"], "3000000000");
    assert_eq!(tx["gas_limit"], "25200");
    engine
        .execute_write(ExecuteWriteRequest {
            operation_id: prepared.id.0,
            plan_digest: prepared.plan_digest.clone(),
            confirmed: true,
        })
        .await
        .unwrap();
    until(&engine, prepared.id, |record| {
        record.state == OperationState::Submitted
    })
    .await;
    let confirmed = engine.reconcile_write(prepared.id, None).await.unwrap();
    assert_eq!(confirmed.state, OperationState::Succeeded);
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 1);
    {
        use alloy_consensus::{Transaction, TxEnvelope};
        use alloy_network::eip2718::Decodable2718;
        let seen = stub.requests.lock().unwrap();
        let submission = seen
            .iter()
            .find(|request| request["method"] == "eth_sendRawTransaction")
            .unwrap();
        let raw = hex::decode(
            submission["params"][0]
                .as_str()
                .unwrap()
                .trim_start_matches("0x"),
        )
        .unwrap();
        let envelope = TxEnvelope::decode_2718(&mut raw.as_slice()).unwrap();
        assert_eq!(envelope.chain_id(), Some(1));
        assert_eq!(envelope.nonce(), 0);
        assert_eq!(envelope.gas_limit(), 25200);
        assert_eq!(envelope.max_fee_per_gas(), 3_000_000_000);
        assert_eq!(envelope.value().to_string(), "1000000000000000001");
    }
    let trace = engine
        .trace_page(prepared.id, None, 100)
        .await
        .unwrap()
        .unwrap();
    assert!(!serde_json::to_string(&confirmed).unwrap().contains(&secret));
    assert!(!serde_json::to_string(&trace).unwrap().contains(&secret));
    assert!(
        !serde_json::to_string(&*stub.requests.lock().unwrap())
            .unwrap()
            .contains(&secret)
    );
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            assert!(!String::from_utf8_lossy(&std::fs::read(path).unwrap()).contains(&secret));
        }
    }
    engine
        .revoke_session_identity(&identity.reference)
        .await
        .unwrap();
}

#[tokio::test]
async fn forgetting_a_shared_identity_invalidates_existing_plans_without_broadcasting() {
    let stub = RpcStub::new();
    let dir = TempDir::new("forget-before-signing");
    let engine = core(&dir).await;
    let secret = format!("{:064x}", 1);
    let identity = engine
        .import_session_identity(secret.clone())
        .await
        .unwrap();
    let shared = engine
        .import_session_identity(secret.clone())
        .await
        .unwrap();
    assert_eq!(identity.reference, shared.reference);
    let prepared = engine
        .prepare_write(PrepareWriteRequest {
            request_id: "forget-existing-plan".into(),
            endpoint: stub.url.clone(),
            credential_ref: None,
            identity_ref: shared.reference.clone(),
            expected_network: "0x1".into(),
            intent: WriteIntent::Transfer {
                to: format!("0x{}", "2".repeat(40)),
                amount: "1".into(),
            },
        })
        .await
        .unwrap();

    engine
        .revoke_session_identity(&identity.reference)
        .await
        .unwrap();
    let stored = engine.get_operation(prepared.id).await.unwrap().unwrap();
    assert_eq!(stored.state, OperationState::Prepared);
    assert_eq!(stored.plan_digest, prepared.plan_digest);
    // Re-importing the same public address must not resurrect an old plan's
    // revoked reference, including when another view still displays the plan.
    let replacement = engine.import_session_identity(secret).await.unwrap();
    assert_eq!(replacement.address, identity.address);
    assert_ne!(replacement.reference, identity.reference);
    let authorization = ExecuteWriteRequest {
        operation_id: prepared.id.0,
        plan_digest: prepared.plan_digest.clone(),
        confirmed: true,
    };
    engine.execute_write(authorization.clone()).await.unwrap();
    let failed = until(&engine, prepared.id, |record| {
        record.state == OperationState::Failed
    })
    .await;
    assert_eq!(
        failed.error.unwrap().code,
        engine::domain::error::ErrorCode::InvalidRequest
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 0);
    let repeated = engine.execute_write(authorization).await.unwrap();
    assert_eq!(repeated.state, OperationState::Failed);
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 0);
    engine.wait_for_idle().await.unwrap();
}

#[tokio::test]
async fn forgetting_during_authorized_validation_prevents_signing_and_broadcasting() {
    let stub = RpcStub::new();
    let dir = TempDir::new("forget-during-validation");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let prepared = engine
        .prepare_write(PrepareWriteRequest {
            request_id: "forget-validating-plan".into(),
            endpoint: stub.url.clone(),
            credential_ref: None,
            identity_ref: identity.reference.clone(),
            expected_network: "0x1".into(),
            intent: WriteIntent::Transfer {
                to: format!("0x{}", "2".repeat(40)),
                amount: "1".into(),
            },
        })
        .await
        .unwrap();
    let (validating, resume) = stub.pause_next_estimate();
    engine
        .execute_write(ExecuteWriteRequest {
            operation_id: prepared.id.0,
            plan_digest: prepared.plan_digest,
            confirmed: true,
        })
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), validating)
        .await
        .unwrap()
        .unwrap();
    engine
        .revoke_session_identity(&identity.reference)
        .await
        .unwrap();
    resume.send(()).unwrap();
    let failed = until(&engine, prepared.id, |record| {
        record.state == OperationState::Failed
    })
    .await;
    assert_eq!(
        failed.error.unwrap().code,
        engine::domain::error::ErrorCode::InvalidRequest
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 0);
    engine.wait_for_idle().await.unwrap();
}

#[tokio::test]
async fn forgetting_after_submission_preserves_receipt_reconciliation_and_does_not_rebroadcast() {
    let stub = RpcStub::new();
    let dir = TempDir::new("forget-after-submission");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let prepared = engine
        .prepare_write(PrepareWriteRequest {
            request_id: "forget-submitted-plan".into(),
            endpoint: stub.url.clone(),
            credential_ref: None,
            identity_ref: identity.reference.clone(),
            expected_network: "0x1".into(),
            intent: WriteIntent::Transfer {
                to: format!("0x{}", "2".repeat(40)),
                amount: "1".into(),
            },
        })
        .await
        .unwrap();
    let authorization = ExecuteWriteRequest {
        operation_id: prepared.id.0,
        plan_digest: prepared.plan_digest.clone(),
        confirmed: true,
    };
    engine.execute_write(authorization.clone()).await.unwrap();
    let submitted = until(&engine, prepared.id, |record| {
        record.state == OperationState::Submitted
    })
    .await;
    engine
        .revoke_session_identity(&identity.reference)
        .await
        .unwrap();
    engine
        .revoke_session_identity(&identity.reference)
        .await
        .unwrap();
    let kept = engine.get_operation(prepared.id).await.unwrap().unwrap();
    assert_eq!(kept.state, OperationState::Submitted);
    assert_eq!(kept.result, submitted.result);
    let confirmed = engine.reconcile_write(prepared.id, None).await.unwrap();
    assert_eq!(confirmed.state, OperationState::Succeeded);
    assert_eq!(confirmed.result, submitted.result);
    let repeated = engine.execute_write(authorization).await.unwrap();
    assert_eq!(repeated.state, OperationState::Succeeded);
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 1);
    engine.wait_for_idle().await.unwrap();
}

#[tokio::test]
async fn token_precision_is_queried_and_abi_encoded_in_native_core() {
    let stub = RpcStub::new();
    let dir = TempDir::new("token-quote");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("0x{:064x}", 1))
        .await
        .unwrap();
    let record = engine
        .prepare_write(PrepareWriteRequest {
            request_id: "token-quote".into(),
            endpoint: stub.url.clone(),
            credential_ref: None,
            identity_ref: identity.reference,
            expected_network: "0x1".into(),
            intent: WriteIntent::TokenTransfer {
                token: format!("0x{}", "3".repeat(40)),
                to: format!("0x{}", "2".repeat(40)),
                amount: "1.234567".into(),
            },
        })
        .await
        .unwrap();
    let input = record.plan_snapshot["transaction"]["input"]
        .as_str()
        .unwrap();
    assert!(input.starts_with("0xa9059cbb"));
    assert!(input.ends_with(&format!("{:064x}", 1_234_567)));
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn credential_echo_in_a_typed_fee_is_rejected_before_persistence() {
    let stub = RpcStub::new();
    let dir = TempDir::new("write-credential");
    let engine = core(&dir).await;
    let identity = engine
        .import_session_identity(format!("0x{:064x}", 1))
        .await
        .unwrap();
    let credential_ref = engine
        .import_connection_credential("2000000000".into())
        .await
        .unwrap();
    let result = engine
        .prepare_write(PrepareWriteRequest {
            request_id: "credential-quote".into(),
            endpoint: format!("{}?apikey={{credential}}", stub.url),
            credential_ref: Some(credential_ref),
            identity_ref: identity.reference,
            expected_network: "0x1".into(),
            intent: WriteIntent::Transfer {
                to: format!("0x{}", "2".repeat(40)),
                amount: "1".into(),
            },
        })
        .await;
    assert!(result.is_err());
    let records = engine.list_operations(None, 10).await.unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].state, OperationState::Failed);
    assert_eq!(
        records[0].effect_class,
        engine::domain::operation::EffectClass::Read
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn quote_and_validation_journal_each_real_rpc_and_link_the_frozen_write() {
    use engine::domain::{
        operation::{EffectClass, ReadKind},
        trace::TraceKind,
    };
    let stub = RpcStub::new();
    let dir = TempDir::new("quote-rpc-trace");
    let e = core(&dir).await;
    let identity = e
        .import_session_identity(format!("0x{:064x}", 1))
        .await
        .unwrap();
    let r = e
        .prepare_write(PrepareWriteRequest {
            request_id: "trace-quote".into(),
            endpoint: stub.url.clone(),
            credential_ref: None,
            identity_ref: identity.reference,
            expected_network: "0x1".into(),
            intent: WriteIntent::Transfer {
                to: format!("0x{}", "2".repeat(40)),
                amount: "1".into(),
            },
        })
        .await
        .unwrap();
    let prep = e
        .get_operation(r.source_operation_id.unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(prep.effect_class, EffectClass::Read);
    assert_eq!(prep.state, OperationState::Succeeded);
    assert_eq!(
        prep.result.as_ref().unwrap().kind,
        ReadKind::WritePreparation
    );
    let reference: Value = serde_json::from_str(&prep.result.unwrap().value).unwrap();
    assert_eq!(reference["operation_id"], r.id.0);
    assert_eq!(reference["plan_digest"], r.plan_digest);
    let trace = e.trace_page(prep.id, None, 200).await.unwrap().unwrap();
    let sent = stub.requests.lock().unwrap().clone();
    let requests = trace
        .entries
        .iter()
        .filter(|entry| entry.kind == TraceKind::RpcRequest)
        .collect::<Vec<_>>();
    let responses = trace
        .entries
        .iter()
        .filter(|entry| entry.kind == TraceKind::RpcResponse)
        .collect::<Vec<_>>();
    assert_eq!(requests.len(), sent.len());
    assert_eq!(responses.len(), sent.len());
    for (entry, request) in requests.iter().zip(sent) {
        assert_eq!(entry.detail["stage"], "quote");
        assert_eq!(entry.detail["method"], request["method"]);
        assert_eq!(entry.detail["params"], request["params"]);
    }
    assert!(
        responses
            .iter()
            .all(|entry| entry.detail["elapsed_ms"].is_u64() && entry.detail["body"].is_string())
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 0);
    e.execute_write(ExecuteWriteRequest {
        operation_id: r.id.0,
        plan_digest: r.plan_digest,
        confirmed: true,
    })
    .await
    .unwrap();
    until_state(&e, r.id, OperationState::Submitted).await;
    e.wait_for_idle().await.unwrap();
    let trace = e.trace_page(r.id, None, 200).await.unwrap().unwrap();
    assert!(
        trace
            .entries
            .iter()
            .any(|entry| entry.kind == TraceKind::RpcRequest
                && entry.detail["stage"] == "validation"
                && entry.detail["method"] == "eth_getBalance")
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn reverted_estimation_preserves_sources_and_complete_artifact_without_a_write() {
    use engine::{
        domain::{error::ErrorCode, operation::ArtifactRef, trace::TraceKind},
        ports::records::RecordsPort,
    };
    let stub = RpcStub::with_fault(u128::MAX, 1000000000000, true);
    let dir = TempDir::new("quote-revert-artifact");
    let e = core(&dir).await;
    let identity = e
        .import_session_identity(format!("0x{:064x}", 1))
        .await
        .unwrap();
    let error = e
        .prepare_write(PrepareWriteRequest {
            request_id: "reverted-quote".into(),
            endpoint: stub.url.clone(),
            credential_ref: None,
            identity_ref: identity.reference,
            expected_network: "0x1".into(),
            intent: WriteIntent::Transfer {
                to: format!("0x{}", "2".repeat(40)),
                amount: "1".into(),
            },
        })
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::RpcRejected);
    assert_eq!(error.detail["code"], -32000);
    assert_eq!(error.detail["data"]["truncated"], true);
    assert!(!error.sources.is_empty());
    let records = e.list_operations(None, 10).await.unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].state, OperationState::Failed);
    let trace = e
        .trace_page(records[0].id, None, 100)
        .await
        .unwrap()
        .unwrap();
    let failure = trace
        .entries
        .iter()
        .find(|entry| entry.kind == TraceKind::RpcError)
        .unwrap();
    assert_eq!(failure.detail["method"], "eth_estimateGas");
    assert_eq!(failure.detail["stage"], "quote");
    let artifact: ArtifactRef = serde_json::from_value(failure.detail["artifact"].clone()).unwrap();
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 0);
    e.wait_for_idle().await.unwrap();
    drop(e);
    let store = open_store(dir.path()).await;
    let (_, bytes) = store.read_artifact(artifact.id).await.unwrap().unwrap();
    let raw: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(raw["error"]["data"], format!("0x{}", "ab".repeat(4000)));
}

#[tokio::test]
async fn quote_rpc_timeout_is_classified_and_journaled_before_the_overall_budget() {
    use engine::domain::{error::ErrorCode, trace::TraceKind};
    let stub = RpcStub::with_options(u128::MAX, 1000000000000, false, 300);
    let dir = TempDir::new("quote-rpc-timeout");
    let config = config_with(4096, Duration::from_millis(100));
    let e = Engine::open_with_transactions(
        open_store(dir.path()).await,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(8, 1024)),
        Some(Arc::new(EvmTransactions::new(
            config.read_timeout,
            config.max_response_bytes,
        ))),
        config,
    )
    .await
    .unwrap();
    let identity = e
        .import_session_identity(format!("0x{:064x}", 1))
        .await
        .unwrap();
    let prep = e
        .start_write_preparation(PrepareWriteRequest {
            request_id: "rpc-timeout".into(),
            endpoint: stub.url.clone(),
            credential_ref: None,
            identity_ref: identity.reference,
            expected_network: "0x1".into(),
            intent: WriteIntent::Transfer {
                to: format!("0x{}", "2".repeat(40)),
                amount: "1".into(),
            },
        })
        .await
        .unwrap();
    let failed = until_terminal(&e, prep.id).await;
    assert_eq!(failed.state, OperationState::Failed);
    assert_eq!(failed.error.unwrap().code, ErrorCode::RequestTimeout);
    e.wait_for_idle().await.unwrap();
    let trace = e.trace_page(prep.id, None, 100).await.unwrap().unwrap();
    assert!(
        trace
            .entries
            .iter()
            .any(|entry| entry.kind == TraceKind::Timeout
                && entry.detail["method"] == "eth_estimateGas"
                && entry.detail["elapsed_ms"].as_u64().unwrap() >= 100)
    );
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 0);
}
