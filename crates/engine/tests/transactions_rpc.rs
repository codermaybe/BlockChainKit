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

struct RpcStub {
    url: String,
    stopped: Arc<AtomicBool>,
    broadcasts: Arc<AtomicUsize>,
    requests: Arc<std::sync::Mutex<Vec<Value>>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl RpcStub {
    fn new() -> Self {
        Self::with_balances(u128::MAX, 1_000_000_000_000)
    }
    fn with_balances(native_balance: u128, token_balance: u64) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stopped = Arc::new(AtomicBool::new(false));
        let broadcasts = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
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
                        json!(format!("0x{:x}", sent.load(Ordering::SeqCst)))
                    }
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
                        json!({ "transactionHash": request["params"][0], "status": "0x1" })
                    }
                    method => panic!("unexpected RPC method {method}"),
                };
                let response = json!({ "jsonrpc": "2.0", "id": 1, "result": result }).to_string();
                write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", response.len(), response).unwrap();
            }
        });
        Self {
            url,
            stopped,
            broadcasts,
            requests,
            worker: Some(worker),
        }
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
        assert!(engine.list_operations(None, 100).await.unwrap().is_empty());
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
    assert!(engine.list_operations(None, 10).await.unwrap().is_empty());
    assert_eq!(stub.broadcasts.load(Ordering::SeqCst), 0);
}
