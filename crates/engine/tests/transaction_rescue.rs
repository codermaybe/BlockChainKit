//! Public lifecycle over isolated HTTP RPC and locally generated throwaway signatures.
mod common;
use alloy_consensus::{SignableTransaction, TxEnvelope};
use alloy_network::{NetworkTransactionBuilder, TransactionBuilder, eip2718::Decodable2718};
use alloy_primitives::{Address, Bytes, U256};
use alloy_rpc_types_eth::TransactionRequest;
use alloy_signer::Signer;
use alloy_signer_local::PrivateKeySigner;
use common::*;
use engine::{
    adapters::{
        credentials::SessionCredentialVault, factory::DefaultChainFactory, store::SqliteStore,
        transactions::EvmTransactions,
    },
    domain::{
        error::ErrorCode,
        operation::{OperationRecord, OperationState},
        transaction_rescue::{
            RescuePreview, RescueQuery, StartTransactionRescueRequest, TransactionRescue,
            TransactionSource,
        },
        write::{
            ExecuteWriteRequest, PrepareWriteRequest, ReplacementAction, SessionIdentity,
            TransactionFees, WriteIntent,
        },
    },
    engine::{Engine, ExternalServices},
    ports::records::RecordsPort,
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
fn hash(n: u64) -> String {
    format!("0x{n:064x}")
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
}
impl Drop for Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.worker.take().unwrap().join().unwrap();
    }
}

async fn signed(signer: &PrivateKeySigner, ty: u8, nonce: u64, access: bool) -> Value {
    let mut request = TransactionRequest::default()
        .with_chain_id(1)
        .with_nonce(nonce)
        .with_gas_limit(80000)
        .with_to(Address::repeat_byte(7))
        .with_value(U256::from(19))
        .with_input(Bytes::from(vec![0x12, 0x34, 0x56, 0x78]));
    request.transaction_type = Some(ty);
    if ty == 2 {
        request = request
            .with_max_fee_per_gas(2_000_000_000)
            .with_max_priority_fee_per_gas(1_000_000_000);
    } else {
        request = request.with_gas_price(2_000_000_000);
    }
    if ty != 0 {
        request.access_list=Some(serde_json::from_value(if access{json!([{ "address":format!("{:#x}",Address::repeat_byte(8)),"storageKeys":[hash(2),hash(1),hash(2)]},{"address":format!("{:#x}",Address::repeat_byte(8)),"storageKeys":[]}])}else{json!([])}).unwrap());
    }
    let unsigned = request.clone().build_unsigned().unwrap();
    let signature = signer.sign_hash(&unsigned.signature_hash()).await.unwrap();
    let signed = unsigned.into_envelope(signature);
    let mut rpc = serde_json::to_value(request).unwrap();
    rpc["from"] = json!(format!("{:#x}", signer.address()));
    rpc["hash"] = json!(format!("{:#x}", signed.tx_hash()));
    rpc["input"] = rpc
        .get("input")
        .cloned()
        .or_else(|| rpc.get("data").cloned())
        .unwrap_or(json!("0x"));
    rpc.as_object_mut().unwrap().remove("data");
    rpc["r"] = json!(format!("{:#x}", signature.r()));
    rpc["s"] = json!(format!("{:#x}", signature.s()));
    rpc["v"] = json!(format!(
        "0x{:x}",
        u64::from(signature.v()) + if ty == 0 { 37 } else { 0 }
    ));
    rpc["blockNumber"] = Value::Null;
    rpc["blockHash"] = Value::Null;
    rpc["transactionIndex"] = Value::Null;
    rpc
}
#[derive(Default)]
struct Node {
    tx: Mutex<Value>,
    pool: Mutex<Option<Value>>,
    mined: AtomicBool,
    latest: AtomicUsize,
    broadcasts: Mutex<Vec<TxEnvelope>>,
    call_error: AtomicBool,
    estimate_error: AtomicBool,
    reject_broadcast: AtomicBool,
    code: Mutex<String>,
    delay_estimate: AtomicBool,
    estimate_entered: AtomicBool,
}
impl Node {
    fn new(tx: Value) -> Arc<Self> {
        Arc::new(Self {
            tx: Mutex::new(tx),
            code: Mutex::new("0x".into()),
            ..Self::default()
        })
    }
    fn serve(self: &Arc<Self>) -> Stub {
        let state = self.clone();
        Stub::new(move |r| {
            let method = r["method"].as_str().unwrap();
            let rejected = |code: i64, message: &str| {
                json!({"jsonrpc":"2.0","id":r["id"],"error":{"code":code,"message":message,"data":"0xdeadbeef"}}).to_string()
            };
            if method == "txpool_contentFrom" {
                return match state.pool.lock().unwrap().clone() {
                    Some(v) => envelope(v),
                    None => rejected(-32601, "method unavailable"),
                };
            }
            if method == "eth_call" && state.call_error.load(Ordering::SeqCst) {
                return rejected(-32000, "execution reverted");
            }
            if method == "eth_estimateGas" {
                state.estimate_entered.store(true, Ordering::SeqCst);
                if state.delay_estimate.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                if state.estimate_error.load(Ordering::SeqCst) {
                    return rejected(-32000, "estimate reverted");
                }
            }
            let value = match method {
                "eth_chainId" => json!("0x1"),
                "eth_getTransactionByHash" => state.tx.lock().unwrap().clone(),
                "eth_getTransactionReceipt" => {
                    if state.mined.load(Ordering::SeqCst) {
                        json!({"transactionHash":r["params"][0],"status":"0x1","blockNumber":"0x10","blockHash":hash(99),"transactionIndex":"0x0","gasUsed":"0x5208","logs":[]})
                    } else {
                        Value::Null
                    }
                }
                "eth_getBlockByNumber" => {
                    json!({"number":"0x10","hash":hash(99),"baseFeePerGas":"0x1"})
                }
                "eth_getTransactionCount" => json!(format!(
                    "0x{:x}",
                    if r["params"][1] == "pending" {
                        11
                    } else {
                        state.latest.load(Ordering::SeqCst)
                    }
                )),
                "eth_getBalance" => json!("0xffffffffffffffffffffffffffffffff"),
                "eth_getCode" => json!(state.code.lock().unwrap().clone()),
                "eth_estimateGas" => json!("0x7530"),
                "eth_call" => json!("0x1234"),
                "eth_gasPrice" => json!("0x77359400"),
                "eth_sendRawTransaction" => {
                    let raw =
                        hex::decode(r["params"][0].as_str().unwrap().trim_start_matches("0x"))
                            .unwrap();
                    let tx = TxEnvelope::decode_2718(&mut raw.as_slice()).unwrap();
                    let hash = format!("{:#x}", tx.tx_hash());
                    state.broadcasts.lock().unwrap().push(tx);
                    if state.reject_broadcast.load(Ordering::SeqCst) {
                        return rejected(-32000, "response lost");
                    }
                    json!(hash)
                }
                _ => panic!("unexpected method {method}"),
            };
            envelope(value)
        })
    }
}
async fn open(dir: &TempDir) -> (Arc<Engine>, Arc<SqliteStore>) {
    let store = Arc::new(SqliteStore::open(dir.path()).unwrap());
    let config = config_with(256, Duration::from_secs(2));
    let engine = Engine::open_with_services(
        store.clone(),
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(128, 16384)),
        ExternalServices {
            transactions: Some(Arc::new(EvmTransactions::new(
                config.read_timeout,
                config.max_response_bytes,
            ))),
            ..ExternalServices::default()
        },
        config,
    )
    .await
    .unwrap();
    (engine, store)
}
async fn query(engine: &Engine, url: &str, query: RescueQuery) -> OperationRecord {
    let record = engine
        .start_transaction_rescue(StartTransactionRescueRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            endpoint: url.into(),
            credential_ref: None,
            expected_network: "0x1".into(),
            query,
        })
        .await
        .unwrap();
    until_terminal(engine, record.id).await
}
async fn source(engine: &Engine, url: &str, tx: &Value) -> (OperationRecord, TransactionSource) {
    let record = query(
        engine,
        url,
        RescueQuery::Source {
            hash: tx["hash"].as_str().unwrap().into(),
        },
    )
    .await;
    assert_eq!(
        record.state,
        OperationState::Succeeded,
        "{:?}",
        record.error
    );
    let TransactionRescue::Source { source } = engine::interface::operation_dto(&record)
        .result
        .unwrap()
        .transaction_rescue
        .unwrap()
    else {
        panic!("source")
    };
    (record, *source)
}
async fn preview(
    engine: &Engine,
    url: &str,
    record: &OperationRecord,
    source: &TransactionSource,
    action: ReplacementAction,
    gas: Option<&str>,
    block: &str,
) -> (OperationRecord, RescuePreview) {
    let record = query(
        engine,
        url,
        RescueQuery::Preview {
            source_operation_id: record.id.0,
            source_digest: source.digest.clone(),
            action,
            fees: source.suggested_fees.clone(),
            gas_limit: gas.map(str::to_string),
            block: block.into(),
        },
    )
    .await;
    assert_eq!(
        record.state,
        OperationState::Succeeded,
        "{:?}",
        record.error
    );
    let TransactionRescue::Preview { preview } =
        serde_json::from_str(&record.result.as_ref().unwrap().value).unwrap()
    else {
        panic!("preview")
    };
    (record, *preview)
}
async fn prepare(
    engine: &Engine,
    url: &str,
    identity: &SessionIdentity,
    record: &OperationRecord,
    preview: &RescuePreview,
) -> Result<OperationRecord, engine::domain::error::StructuredError> {
    engine
        .prepare_write(PrepareWriteRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            endpoint: url.into(),
            credential_ref: None,
            identity_ref: identity.reference.clone(),
            expected_network: "0x1".into(),
            intent: WriteIntent::ReplaceObservedTransaction {
                preview_operation_id: record.id.0,
                preview_digest: preview.digest.clone(),
            },
        })
        .await
}
async fn execute(engine: &Arc<Engine>, record: &OperationRecord) -> OperationRecord {
    engine
        .execute_write(ExecuteWriteRequest {
            operation_id: record.id.0,
            plan_digest: record.plan_digest.clone(),
            confirmed: true,
        })
        .await
        .unwrap();
    until(engine, record.id, |r| {
        matches!(
            r.state,
            OperationState::Submitted | OperationState::Indeterminate | OperationState::Failed
        )
    })
    .await
}

#[tokio::test]
async fn unsigned_preview_preserves_all_envelopes_then_signs_exact_reviewed_candidate() {
    for ty in 0..=2 {
        let signer = PrivateKeySigner::random();
        let tx = signed(&signer, ty, 9, true).await;
        let node = Node::new(tx.clone());
        let stub = node.serve();
        let dir = TempDir::new("rescue-envelope");
        let (engine, store) = open(&dir).await;
        let (record, original) = source(&engine, &stub.url, &tx).await;
        assert_eq!(
            original
                .transaction
                .envelope
                .as_ref()
                .unwrap()
                .transaction_type,
            ty
        );
        assert_eq!(original.latest_nonce, "0");
        assert_eq!(original.block.number.as_deref(), Some("16"));
        assert!(
            store
                .nonce_owner(1, &original.transaction.from, 9)
                .await
                .unwrap()
                .is_none()
        );
        let (sim_record, sim) = preview(
            &engine,
            &stub.url,
            &record,
            &original,
            ReplacementAction::SpeedUp,
            Some("90000"),
            "latest",
        )
        .await;
        assert!(sim.ready);
        assert_eq!(sim.transaction.gas_limit, 90000);
        let calls = stub.requests.lock().unwrap().clone();
        for req in calls
            .iter()
            .filter(|r| matches!(r["method"].as_str(), Some("eth_call" | "eth_estimateGas")))
        {
            assert_eq!(req["params"][1], "0x10");
            assert_eq!(req["params"][0]["gas"], "0x15f90");
            assert_eq!(req["params"][0]["nonce"], "0x9");
            assert_eq!(req["params"][0]["data"], tx["input"]);
            if ty != 0 {
                assert_eq!(req["params"][0]["accessList"], tx["accessList"]);
            }
        }
        assert!(node.broadcasts.lock().unwrap().is_empty());
        let identity = engine
            .import_session_identity(format!("{:x}", signer.to_bytes()))
            .await
            .unwrap();
        let write = prepare(&engine, &stub.url, &identity, &sim_record, &sim)
            .await
            .unwrap();
        if ty == 2
            && let Ok(path) = std::env::var("BLOCKCHAINKIT_RESCUE_DTO_PATH")
        {
            std::fs::write(path,serde_json::to_vec_pretty(&json!({"source":engine::interface::operation_dto(&record),"preview":engine::interface::operation_dto(&sim_record),"prepared":engine::interface::operation_dto(&write)})).unwrap()).unwrap();
        }
        let final_record = execute(&engine, &write).await;
        assert_eq!(
            final_record.state,
            OperationState::Submitted,
            "{:?}",
            final_record.error
        );
        assert_eq!(
            store.nonce_owner(1, &identity.address, 9).await.unwrap(),
            Some(write.id)
        );
        let sent = node.broadcasts.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            format!(
                "{:#x}",
                sent[0]
                    .signature()
                    .recover_address_from_prehash(&sent[0].signature_hash())
                    .unwrap()
            ),
            identity.address
        );
        let sent = serde_json::to_value(&sent[0]).unwrap();
        assert_eq!(sent["type"], format!("0x{ty:x}"));
        assert_eq!(sent["nonce"], "0x9");
        assert_eq!(sent["input"], tx["input"]);
        if ty != 0 {
            assert_eq!(sent["accessList"], tx["accessList"]);
        }
    }
}
#[tokio::test]
async fn source_rejects_tampering_and_missing_signing_fields_and_accepts_y_parity() {
    let signer = PrivateKeySigner::random();
    let tx = signed(&signer, 2, 9, true).await;
    let node = Node::new(tx.clone());
    let stub = node.serve();
    let dir = TempDir::new("rescue-invalid");
    let (engine, _) = open(&dir).await;
    for (field, value) in [
        ("from", json!(format!("{:#x}", Address::repeat_byte(4)))),
        ("value", json!("0x14")),
        ("chainId", json!("0x2")),
        ("accessList", Value::Null),
        ("r", Value::Null),
        ("type", json!("0x3")),
        ("type", json!("0x4")),
        ("type", json!("0x7f")),
        ("to", Value::Null),
        ("gas", json!("0x0")),
    ] {
        let mut corrupt = tx.clone();
        corrupt[field] = value;
        *node.tx.lock().unwrap() = corrupt;
        let result = query(
            &engine,
            &stub.url,
            RescueQuery::Source {
                hash: tx["hash"].as_str().unwrap().into(),
            },
        )
        .await;
        assert_eq!(
            result.state,
            OperationState::Failed,
            "accepted corrupt {field}"
        );
        if field == "type" || field == "to" {
            let error = result.error.as_ref().unwrap();
            let observed = node.tx.lock().unwrap();
            let (reason, transaction_type) = if field == "to" {
                ("contract_creation", "2")
            } else {
                match observed["type"].as_str().unwrap() {
                    "0x3" => ("blob", "3"),
                    "0x4" => ("authorization", "4"),
                    _ => ("unknown_envelope", "127"),
                }
            };
            assert_eq!(error.code, ErrorCode::Unsupported);
            assert_eq!(error.detail["kind"], "unsupported_rescue_transaction");
            assert_eq!(error.detail["reason"], reason);
            assert_eq!(error.detail["transaction_type"], transaction_type);
            assert_eq!(error.detail["hash"], tx["hash"]);
            assert_eq!(error.detail["to"], observed["to"]);
        }
    }
    let mut parity = tx.clone();
    parity["yParity"] = parity["v"].clone();
    parity.as_object_mut().unwrap().remove("v");
    *node.tx.lock().unwrap() = parity;
    source(&engine, &stub.url, &tx).await;
    *node.tx.lock().unwrap() = signed(&signer, 0, 9, false).await;
    node.tx.lock().unwrap()["v"] = json!("0x1b");
    let unprotected = node.tx.lock().unwrap().clone();
    let result = query(
        &engine,
        &stub.url,
        RescueQuery::Source {
            hash: unprotected["hash"].as_str().unwrap().into(),
        },
    )
    .await;
    assert_eq!(result.state, OperationState::Failed);
    assert!(node.broadcasts.lock().unwrap().is_empty());
}
#[tokio::test]
async fn independent_simulation_failures_keep_evidence_and_never_prepare() {
    let signer = PrivateKeySigner::random();
    let tx = signed(&signer, 2, 9, true).await;
    let node = Node::new(tx.clone());
    let stub = node.serve();
    let dir = TempDir::new("rescue-errors");
    let (engine, _) = open(&dir).await;
    let (record, original) = source(&engine, &stub.url, &tx).await;
    node.call_error.store(true, Ordering::SeqCst);
    let (r, sim) = preview(
        &engine,
        &stub.url,
        &record,
        &original,
        ReplacementAction::SpeedUp,
        None,
        "pending",
    )
    .await;
    assert!(!sim.ready);
    assert!(!sim.call.success);
    assert!(sim.estimate.success);
    assert_eq!(
        sim.call.error.as_ref().unwrap().detail["data"],
        "0xdeadbeef"
    );
    assert_eq!(sim.transaction.gas_limit, 36000);
    assert_eq!(sim.block.number, None);
    let identity = engine
        .import_session_identity(format!("{:x}", signer.to_bytes()))
        .await
        .unwrap();
    assert!(
        prepare(&engine, &stub.url, &identity, &r, &sim)
            .await
            .is_err()
    );
    node.call_error.store(false, Ordering::SeqCst);
    node.estimate_error.store(true, Ordering::SeqCst);
    let (_, sim) = preview(
        &engine,
        &stub.url,
        &record,
        &original,
        ReplacementAction::SpeedUp,
        Some("90000"),
        "latest",
    )
    .await;
    assert!(!sim.ready);
    assert!(sim.call.success);
    assert!(!sim.estimate.success);
    node.estimate_error.store(false, Ordering::SeqCst);
    let (_, sim) = preview(
        &engine,
        &stub.url,
        &record,
        &original,
        ReplacementAction::SpeedUp,
        Some("29000"),
        "latest",
    )
    .await;
    assert!(!sim.ready);
    assert!(sim.validation_error.is_some());
    assert!(node.broadcasts.lock().unwrap().is_empty());
}
#[tokio::test]
async fn txpool_numeric_order_fees_and_unsupported_fallback_are_explicit() {
    let signer = PrivateKeySigner::random();
    let tx = signed(&signer, 2, 9, false).await;
    let node = Node::new(tx.clone());
    let stub = node.serve();
    let dir = TempDir::new("rescue-pool");
    let (engine, _) = open(&dir).await;
    let address = tx["from"].as_str().unwrap().to_string();
    let unavailable = query(
        &engine,
        &stub.url,
        RescueQuery::Pool {
            address: address.clone(),
        },
    )
    .await;
    assert_eq!(unavailable.error.unwrap().code, ErrorCode::Unsupported);
    assert_eq!(
        stub.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r["method"] == "txpool_contentFrom")
            .count(),
        1
    );
    source(&engine, &stub.url, &tx).await;
    let tx2 = signed(&signer, 0, 2, false).await;
    let tx10 = signed(&signer, 2, 10, true).await;
    *node.pool.lock().unwrap() = Some(json!({"pending":{"10":tx10,"2":tx2},"queued":{"9":tx}}));
    let record = query(&engine, &stub.url, RescueQuery::Pool { address }).await;
    assert_eq!(
        record.state,
        OperationState::Succeeded,
        "{:?}",
        record.error
    );
    let TransactionRescue::Pool {
        transactions,
        latest_nonce,
        pending_nonce,
        ..
    } = serde_json::from_str(&record.result.unwrap().value).unwrap()
    else {
        panic!("pool")
    };
    assert_eq!(
        transactions
            .iter()
            .map(|t| t.nonce.as_str())
            .collect::<Vec<_>>(),
        vec!["2", "10", "9"]
    );
    assert!(matches!(
        transactions[0].fees,
        Some(TransactionFees::Legacy { .. })
    ));
    assert_eq!((latest_nonce.as_str(), pending_nonce.as_str()), ("0", "11"));
}
#[tokio::test]
async fn two_prepared_external_attempts_cannot_both_claim_and_broadcast() {
    let signer = PrivateKeySigner::random();
    let tx = signed(&signer, 2, 9, true).await;
    let node = Node::new(tx.clone());
    let stub = node.serve();
    let dir = TempDir::new("rescue-race");
    let (engine, store) = open(&dir).await;
    let (record, original) = source(&engine, &stub.url, &tx).await;
    let (r, sim) = preview(
        &engine,
        &stub.url,
        &record,
        &original,
        ReplacementAction::SpeedUp,
        None,
        "latest",
    )
    .await;
    let identity = engine
        .import_session_identity(format!("{:x}", signer.to_bytes()))
        .await
        .unwrap();
    let first = prepare(&engine, &stub.url, &identity, &r, &sim)
        .await
        .unwrap();
    let second = prepare(&engine, &stub.url, &identity, &r, &sim)
        .await
        .unwrap();
    let (first, second) = tokio::join!(execute(&engine, &first), execute(&engine, &second));
    assert_eq!(node.broadcasts.lock().unwrap().len(), 1);
    assert_eq!(
        [first.state, second.state]
            .iter()
            .filter(|s| **s == OperationState::Submitted)
            .count(),
        1
    );
    assert_eq!(
        [first.state, second.state]
            .iter()
            .filter(|s| **s == OperationState::Failed)
            .count(),
        1
    );
    let owner = store
        .nonce_owner(1, &identity.address, 9)
        .await
        .unwrap()
        .unwrap();
    assert!([first.id, second.id].contains(&owner));
}
#[tokio::test]
async fn original_mined_nonce_advanced_and_delegated_cancel_fail_before_send() {
    for case in 0..3 {
        let signer = PrivateKeySigner::random();
        let tx = signed(&signer, 2, 9, true).await;
        let node = Node::new(tx.clone());
        let stub = node.serve();
        let dir = TempDir::new("rescue-stale");
        let (engine, store) = open(&dir).await;
        let (record, original) = source(&engine, &stub.url, &tx).await;
        let (r, sim) = preview(
            &engine,
            &stub.url,
            &record,
            &original,
            ReplacementAction::Cancel,
            None,
            "latest",
        )
        .await;
        assert!(sim.ready);
        assert_eq!(sim.transaction.to, original.transaction.from);
        assert_eq!(sim.transaction.value, "0");
        assert_eq!(sim.transaction.input, "0x");
        assert!(
            sim.transaction
                .envelope
                .as_ref()
                .unwrap()
                .access_list
                .is_empty()
        );
        let identity = engine
            .import_session_identity(format!("{:x}", signer.to_bytes()))
            .await
            .unwrap();
        let write = prepare(&engine, &stub.url, &identity, &r, &sim)
            .await
            .unwrap();
        match case {
            0 => node.mined.store(true, Ordering::SeqCst),
            1 => node.latest.store(10, Ordering::SeqCst),
            _ => {
                *node.code.lock().unwrap() =
                    "0xef01001111111111111111111111111111111111111111".into()
            }
        };
        let done = execute(&engine, &write).await;
        assert_eq!(done.state, OperationState::Failed);
        assert!(node.broadcasts.lock().unwrap().is_empty());
        assert!(
            store
                .nonce_owner(1, &identity.address, 9)
                .await
                .unwrap()
                .is_none()
        );
    }
}

#[tokio::test]
async fn imported_local_hash_transfers_existing_owner_and_preserves_indeterminate_on_restart() {
    let signer = PrivateKeySigner::random();
    let tx = signed(&signer, 2, 9, false).await;
    let node = Node::new(tx.clone());
    let stub = node.serve();
    let dir = TempDir::new("rescue-local-owner");
    let (engine, store) = open(&dir).await;
    let identity = engine
        .import_session_identity(format!("{:x}", signer.to_bytes()))
        .await
        .unwrap();
    let local = engine
        .prepare_write(PrepareWriteRequest {
            request_id: "local-original".into(),
            endpoint: stub.url.clone(),
            credential_ref: None,
            identity_ref: identity.reference.clone(),
            expected_network: "0x1".into(),
            intent: WriteIntent::Transfer {
                to: format!("{:#x}", Address::repeat_byte(7)),
                amount: "0.000000000000000019".into(),
            },
        })
        .await
        .unwrap();
    let local = execute(&engine, &local).await;
    assert_eq!(local.state, OperationState::Submitted);
    let mut rpc = serde_json::to_value(&node.broadcasts.lock().unwrap()[0]).unwrap();
    rpc["from"] = json!(identity.address);
    rpc["blockNumber"] = Value::Null;
    rpc["blockHash"] = Value::Null;
    rpc["transactionIndex"] = Value::Null;
    *node.tx.lock().unwrap() = rpc.clone();
    let (source_record, original) = source(&engine, &stub.url, &rpc).await;
    let (preview_record, sim) = preview(
        &engine,
        &stub.url,
        &source_record,
        &original,
        ReplacementAction::SpeedUp,
        None,
        "latest",
    )
    .await;
    let replacement = prepare(&engine, &stub.url, &identity, &preview_record, &sim)
        .await
        .unwrap();
    assert_eq!(
        replacement.plan_snapshot["transaction"]["replacement"]["source_operation_id"],
        local.id.0
    );
    assert!(
        replacement.plan_snapshot["transaction"]["replacement"]
            .get("external_source_digest")
            .is_none()
    );
    assert_eq!(
        store.nonce_owner(1, &identity.address, 11).await.unwrap(),
        Some(local.id)
    );
    node.reject_broadcast.store(true, Ordering::SeqCst);
    let done = execute(&engine, &replacement).await;
    assert_eq!(done.state, OperationState::Indeterminate);
    assert_eq!(node.broadcasts.lock().unwrap().len(), 2);
    assert_eq!(
        store.nonce_owner(1, &identity.address, 11).await.unwrap(),
        Some(replacement.id)
    );
    drop(engine);
    drop(store);
    tokio::time::sleep(Duration::from_millis(30)).await;
    let (engine, store) = open(&dir).await;
    assert_eq!(
        engine
            .get_operation(replacement.id)
            .await
            .unwrap()
            .unwrap()
            .state,
        OperationState::Indeterminate
    );
    assert_eq!(
        store.nonce_owner(1, &identity.address, 11).await.unwrap(),
        Some(replacement.id)
    );
    assert_eq!(node.broadcasts.lock().unwrap().len(), 2);
    engine
        .execute_write(ExecuteWriteRequest {
            operation_id: replacement.id.0,
            plan_digest: replacement.plan_digest,
            confirmed: true,
        })
        .await
        .unwrap();
    assert_eq!(node.broadcasts.lock().unwrap().len(), 2);
}
#[tokio::test]
async fn cancelling_after_estimate_started_never_dispatches_the_next_call() {
    let signer = PrivateKeySigner::random();
    let tx = signed(&signer, 2, 9, false).await;
    let node = Node::new(tx.clone());
    let stub = node.serve();
    let dir = TempDir::new("rescue-cancel");
    let (engine, _) = open(&dir).await;
    let (record, original) = source(&engine, &stub.url, &tx).await;
    node.delay_estimate.store(true, Ordering::SeqCst);
    let operation = engine
        .start_transaction_rescue(StartTransactionRescueRequest {
            request_id: "cancel-preview".into(),
            endpoint: stub.url.clone(),
            credential_ref: None,
            expected_network: "0x1".into(),
            query: RescueQuery::Preview {
                source_operation_id: record.id.0,
                source_digest: original.digest,
                action: ReplacementAction::SpeedUp,
                fees: original.suggested_fees,
                gas_limit: None,
                block: "latest".into(),
            },
        })
        .await
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !node.estimate_entered.load(Ordering::SeqCst) {
        assert!(std::time::Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    engine.cancel(operation.id).await.unwrap();
    assert_eq!(
        until_terminal(&engine, operation.id).await.state,
        OperationState::Cancelled
    );
    assert!(
        !stub
            .requests
            .lock()
            .unwrap()
            .iter()
            .any(|r| r["method"] == "eth_call")
    );
}
#[test]
fn legacy_write_plan_encoding_omits_new_optional_fields() {
    let original = json!({"chain_id":"1","from":format!("{:#x}",Address::repeat_byte(1)),"to":format!("{:#x}",Address::repeat_byte(2)),"value":"1","input":"0x","nonce":"0","gas_limit":"21000","fees":{"kind":"legacy","gas_price":"1"}});
    let plan: engine::domain::write::TransactionPlan =
        serde_json::from_value(original.clone()).unwrap();
    assert_eq!(serde_json::to_value(plan).unwrap(), original);
}

#[tokio::test]
async fn transformed_fee_credentials_never_reach_result_trace_or_artifact() {
    let signer = PrivateKeySigner::random();
    let tx = signed(&signer, 2, 9, false).await;
    let node = Node::new(tx.clone());
    let stub = node.serve();
    let dir = TempDir::new("rescue-credential");
    let (engine, store) = open(&dir).await;
    let secret = "2000000000";
    let reference = engine
        .import_connection_credential(secret.into())
        .await
        .unwrap();
    let record = engine
        .start_transaction_rescue(StartTransactionRescueRequest {
            request_id: "credential-source".into(),
            endpoint: format!("{}?apikey={{credential}}", stub.url),
            credential_ref: Some(reference),
            expected_network: "0x1".into(),
            query: RescueQuery::Source {
                hash: tx["hash"].as_str().unwrap().into(),
            },
        })
        .await
        .unwrap();
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(done.state, OperationState::Failed);
    assert!(done.result.is_none());
    assert!(!serde_json::to_string(&done).unwrap().contains(secret));
    let trace = store.trace_page(record.id, None, 200).await.unwrap();
    assert!(!serde_json::to_string(&trace).unwrap().contains(secret));
    for entry in std::fs::read_dir(dir.path().join("artifacts")).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains(secret));
    }
}
#[tokio::test]
async fn nonce_claim_revalidates_external_source_inside_the_broadcast_transaction() {
    use engine::ports::records::{NonceClaim, RecordPatchFields, ReplacementClaim, StorageError};
    let signer = PrivateKeySigner::random();
    let tx = signed(&signer, 2, 9, false).await;
    let node = Node::new(tx.clone());
    let stub = node.serve();
    let dir = TempDir::new("rescue-atomic-source");
    let (engine, store) = open(&dir).await;
    let (record, original) = source(&engine, &stub.url, &tx).await;
    let (r, sim) = preview(
        &engine,
        &stub.url,
        &record,
        &original,
        ReplacementAction::SpeedUp,
        None,
        "latest",
    )
    .await;
    let identity = engine
        .import_session_identity(format!("{:x}", signer.to_bytes()))
        .await
        .unwrap();
    let write = prepare(&engine, &stub.url, &identity, &r, &sim)
        .await
        .unwrap();
    engine.wait_for_idle().await.unwrap();
    store
        .commit_transition(
            write.id,
            OperationState::Prepared,
            OperationState::Running,
            RecordPatchFields::default(),
            vec![],
        )
        .await
        .unwrap();
    let mut corrupted = record.result.unwrap();
    let mut source: Value = serde_json::from_str(&corrupted.value).unwrap();
    source["source"]["transaction"]["value"] = json!("999");
    corrupted.value = source.to_string();
    store
        .commit_transition(
            record.id,
            OperationState::Succeeded,
            OperationState::Succeeded,
            RecordPatchFields {
                result: Some(corrupted),
                ..Default::default()
            },
            vec![],
        )
        .await
        .unwrap();
    let error = store
        .commit_transition(
            write.id,
            OperationState::Running,
            OperationState::Broadcasting,
            RecordPatchFields {
                nonce_claim: Some(NonceClaim {
                    chain_id: 1,
                    address: identity.address.clone(),
                    nonce: 9,
                    count: 1,
                    replaces: Some(ReplacementClaim {
                        operation_id: record.id,
                        plan_digest: record.plan_digest,
                        transaction_hash: original.hash,
                    }),
                }),
                ..Default::default()
            },
            vec![],
        )
        .await
        .unwrap_err();
    assert_eq!(error, StorageError::NonceConflict);
    assert_eq!(
        store.get_record(write.id).await.unwrap().unwrap().state,
        OperationState::Running
    );
    assert!(
        store
            .nonce_owner(1, &identity.address, 9)
            .await
            .unwrap()
            .is_none()
    );
    assert!(node.broadcasts.lock().unwrap().is_empty());
}
