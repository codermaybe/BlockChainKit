//! EIP-7702 quotes and signatures against loopback only; no live chain access.
mod common;
use alloy_consensus::{SignableTransaction, Transaction, TxEnvelope};
use alloy_network::eip2718::Decodable2718;
use alloy_primitives::{Address, U256};
use engine::adapters::transactions::EvmTransactions;
use engine::domain::delegation::DelegationState;
use engine::domain::write::{SessionIdentity, TransactionFees, TransactionPlan, WriteIntent};
use engine::ports::transactions::{TransactionPort, WriteConnection};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn delegate() -> String {
    format!("0x{}", "ab".repeat(20))
}
fn code() -> String {
    format!("0xef0100{}", "ab".repeat(20))
}
fn block_hash() -> String {
    format!("0x{}", "12".repeat(32))
}
fn tx_hash() -> String {
    format!("0x{}", "34".repeat(32))
}

struct State {
    network: String,
    code: String,
    nonce: u64,
    balance: String,
    base: Option<String>,
    gas_limit: u64,
    receipt_status: Option<bool>,
    receipt_code: String,
    receipt_hash: String,
    receipt_block_hash: String,
    code_error: bool,
    reorg: bool,
    block_reads: usize,
    reject_type4: bool,
    requests: Vec<Value>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            network: "0x1".into(),
            code: code(),
            nonce: 4,
            balance: format!("0x{:x}", u128::MAX),
            base: Some("0x3b9aca00".into()),
            gas_limit: 30_000_000,
            receipt_status: Some(true),
            receipt_code: "0x".into(),
            receipt_hash: tx_hash(),
            receipt_block_hash: block_hash(),
            code_error: false,
            reorg: false,
            block_reads: 0,
            reject_type4: false,
            requests: vec![],
        }
    }
}
struct RpcStub {
    connection: WriteConnection,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl RpcStub {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let connection = WriteConnection {
            endpoint: format!("http://{}", listener.local_addr().unwrap()),
            redactions: vec![],
            evidence: None,
        };
        let state = Arc::new(Mutex::new(State::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (state_copy, stopped) = (state.clone(), stop.clone());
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
                let (start, size) = loop {
                    let mut chunk = [0; 4096];
                    let read = socket.read(&mut chunk).unwrap();
                    assert!(read > 0 && bytes.len() < 1024 * 1024);
                    bytes.extend_from_slice(&chunk[..read]);
                    if let Some(at) = bytes.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&bytes[..at]).to_ascii_lowercase();
                        let size = headers
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .unwrap()
                            .trim()
                            .parse::<usize>()
                            .unwrap();
                        break (at + 4, size);
                    }
                };
                while bytes.len() < start + size {
                    let mut chunk = [0; 4096];
                    let read = socket.read(&mut chunk).unwrap();
                    assert!(read > 0);
                    bytes.extend_from_slice(&chunk[..read]);
                }
                let request: Value = serde_json::from_slice(&bytes[start..start + size]).unwrap();
                let mut state = state_copy.lock().unwrap();
                state.requests.push(request.clone());
                let method = request["method"].as_str().unwrap();
                let failed = (method == "eth_getCode"
                    && request["params"][1] != "pending"
                    && state.code_error)
                    || (method == "eth_sendRawTransaction" && state.reject_type4);
                let value = match method {
                    "eth_chainId" => json!(state.network),
                    "eth_getCode" if request["params"][1] == "pending" => json!(state.code),
                    "eth_getCode" => { assert_eq!(request["params"][1], "0x2a"); json!(state.receipt_code) },
                    "eth_getTransactionCount" => json!(format!("0x{:x}", state.nonce)),
                    "eth_gasPrice" => json!("0x77359400"),
                    "eth_getBalance" => json!(state.balance),
                    "eth_getBlockByNumber" if request["params"][0] == "latest" => {
                        let mut value = json!({"number":"0x2a","hash":block_hash(),"gasLimit":format!("0x{:x}",state.gas_limit)});
                        if let Some(base) = &state.base { value["baseFeePerGas"] = json!(base); }
                        value
                    },
                    "eth_getBlockByNumber" => {
                        assert_eq!(request["params"][0], "0x2a");
                        state.block_reads += 1;
                        json!({"number":"0x2a","hash":if state.reorg && state.block_reads > 1 { format!("0x{}","56".repeat(32)) } else {block_hash()}})
                    },
                    "eth_getTransactionReceipt" => state.receipt_status.map(|success| json!({
                        "transactionHash":state.receipt_hash,"status":if success {"0x1"} else {"0x0"},
                        "blockNumber":"0x2a","blockHash":state.receipt_block_hash
                    })).unwrap_or(Value::Null),
                    "eth_sendRawTransaction" => {
                        let raw = hex::decode(request["params"][0].as_str().unwrap().trim_start_matches("0x")).unwrap();
                        let hash = format!("0x{}", hex::encode(alloy_primitives::keccak256(raw)));
                        if !state.reject_type4 { state.receipt_hash = hash.clone(); state.nonce += 2; }
                        json!(hash)
                    },
                    method => panic!("unexpected RPC method {method}"),
                };
                let response = if failed { json!({"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"unsupported operation"}}) }
                    else { json!({"jsonrpc":"2.0","id":1,"result":value}) }.to_string();
                drop(state);
                let _ = write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response.len(),
                    response
                );
            }
        });
        Self {
            connection,
            state,
            stop,
            worker: Some(worker),
        }
    }
}
impl Drop for RpcStub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.worker.take().unwrap().join().unwrap();
    }
}
async fn adapter() -> (EvmTransactions, SessionIdentity) {
    let adapter = EvmTransactions::new(Duration::from_secs(2), 16384);
    let identity = adapter
        .import_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    (adapter, identity)
}
fn intent(identity: &SessionIdentity) -> WriteIntent {
    WriteIntent::RevokeDelegation {
        account: identity.address.clone(),
        expected_delegate: delegate(),
    }
}
async fn quote(
    adapter: &EvmTransactions,
    stub: &RpcStub,
    identity: &SessionIdentity,
) -> TransactionPlan {
    adapter
        .prepare(&stub.connection, identity, "0x1", &intent(identity))
        .await
        .unwrap()
}

#[tokio::test]
async fn quote_is_read_only_and_native_signing_produces_one_chain_bound_zero_target_authorization()
{
    let stub = RpcStub::new();
    let (adapter, identity) = adapter().await;
    let plan = quote(&adapter, &stub, &identity).await;
    assert_eq!(plan.gas_limit, 46000);
    assert_eq!(plan.to, identity.address);
    assert_eq!(plan.nonce, 4);
    assert_eq!(plan.revocation.as_ref().unwrap().authorization_nonce, 5);
    let encoded = serde_json::to_value(&plan).unwrap();
    assert_eq!(encoded["revocation"]["gas_basis"], "eip7702_intrinsic_only");
    assert_eq!(encoded["revocation"]["authorization_nonce"], "5");
    let unsigned_requests = serde_json::to_string(&stub.state.lock().unwrap().requests).unwrap();
    for forbidden in [
        "eth_sendRawTransaction",
        "eth_estimateGas",
        "authorizationList",
        "yParity",
        &format!("{:064x}", 1),
    ] {
        assert!(!unsigned_requests.contains(forbidden));
    }
    let signed = adapter.sign(&identity.reference, &plan).await.unwrap();
    assert_eq!(signed.raw[0], 4);
    assert_eq!(
        signed.hash,
        format!(
            "0x{}",
            hex::encode(alloy_primitives::keccak256(&signed.raw))
        )
    );
    let decoded = TxEnvelope::decode_2718(&mut signed.raw.as_slice()).unwrap();
    let outer = decoded.as_eip7702().unwrap();
    let account: Address = identity.address.parse().unwrap();
    assert_eq!(
        outer
            .signature()
            .recover_address_from_prehash(&outer.tx().signature_hash())
            .unwrap(),
        account
    );
    assert_eq!(outer.tx().to, account);
    assert_eq!(outer.tx().chain_id, 1);
    assert_eq!(outer.tx().nonce, 4);
    assert_eq!(outer.tx().gas_limit, 46000);
    assert!(outer.tx().input.is_empty());
    assert!(outer.tx().access_list.0.is_empty());
    assert_eq!(outer.tx().value, U256::ZERO);
    let authorizations = decoded.authorization_list().unwrap();
    assert_eq!(authorizations.len(), 1);
    let authorization = &authorizations[0];
    assert_eq!(authorization.nonce, 5);
    assert_eq!(authorization.chain_id, U256::from(1));
    assert_eq!(authorization.address, Address::ZERO);
    assert_eq!(
        authorization
            .signature()
            .unwrap()
            .recover_address_from_prehash(&authorization.signature_hash())
            .unwrap(),
        account
    );
    assert_eq!(
        unsigned_requests,
        serde_json::to_string(&stub.state.lock().unwrap().requests).unwrap()
    );
    stub.state.lock().unwrap().reject_type4 = true;
    assert!(adapter.broadcast(&stub.connection, &signed).await.is_err());
    assert_eq!(
        stub.state
            .lock()
            .unwrap()
            .requests
            .iter()
            .filter(|request| request["method"] == "eth_sendRawTransaction")
            .count(),
        1
    );
}

#[tokio::test]
async fn preparation_rejects_wrong_accounts_delegates_nonces_fees_and_insufficient_resources() {
    let stub = RpcStub::new();
    let (adapter, identity) = adapter().await;
    for scenario in [
        "account",
        "delegate",
        "empty",
        "ordinary-code",
        "nonce-max",
        "nonce-max-minus-one",
        "balance",
        "block-gas",
        "no-base-fee",
        "network-zero",
        "network-mismatch",
    ] {
        *stub.state.lock().unwrap() = State::default();
        let mut request = intent(&identity);
        {
            let mut state = stub.state.lock().unwrap();
            match scenario {
                "account" => {
                    request = WriteIntent::RevokeDelegation {
                        account: delegate(),
                        expected_delegate: delegate(),
                    }
                }
                "delegate" => state.code = format!("0xef0100{}", "cd".repeat(20)),
                "empty" => state.code = "0x".into(),
                "ordinary-code" => state.code = "0x6000".into(),
                "nonce-max" => state.nonce = u64::MAX,
                "nonce-max-minus-one" => state.nonce = u64::MAX - 1,
                "balance" => state.balance = "0x0".into(),
                "block-gas" => state.gas_limit = 45999,
                "no-base-fee" => state.base = None,
                "network-zero" => state.network = "0x0".into(),
                "network-mismatch" => state.network = "0x2".into(),
                _ => unreachable!(),
            }
        }
        let expected = if scenario == "network-zero" {
            "0x0"
        } else {
            "0x1"
        };
        assert!(
            adapter
                .prepare(&stub.connection, &identity, expected, &request)
                .await
                .is_err(),
            "{scenario}"
        );
        assert!(
            !stub
                .state
                .lock()
                .unwrap()
                .requests
                .iter()
                .any(|request| request["method"] == "eth_sendRawTransaction")
        );
    }
}

#[tokio::test]
async fn revalidation_rejects_changed_state_and_signing_rejects_widened_or_stale_plans() {
    let stub = RpcStub::new();
    let (adapter, identity) = adapter().await;
    let plan = quote(&adapter, &stub, &identity).await;
    for scenario in [
        "nonce",
        "delegate",
        "fee",
        "balance",
        "block-gas",
        "network",
    ] {
        *stub.state.lock().unwrap() = State::default();
        {
            let mut state = stub.state.lock().unwrap();
            match scenario {
                "nonce" => state.nonce += 1,
                "delegate" => state.code = "0x".into(),
                "fee" => state.base = Some("0xffffffffff".into()),
                "balance" => state.balance = "0x0".into(),
                "block-gas" => state.gas_limit = 45999,
                "network" => state.network = "0x2".into(),
                _ => unreachable!(),
            }
        }
        assert!(
            adapter.validate(&stub.connection, &plan).await.is_err(),
            "{scenario}"
        );
    }
    for scenario in [
        "gas",
        "value",
        "input",
        "destination",
        "nonce",
        "universal",
        "legacy-fee",
        "fee-order",
    ] {
        let mut changed = plan.clone();
        match scenario {
            "gas" => changed.gas_limit += 1,
            "value" => changed.value = "1".into(),
            "input" => changed.input = "0x00".into(),
            "destination" => changed.to = delegate(),
            "nonce" => changed.revocation.as_mut().unwrap().authorization_nonce += 1,
            "universal" => changed.chain_id = 0,
            "legacy-fee" => {
                changed.fees = TransactionFees::Legacy {
                    gas_price: "1".into(),
                }
            }
            "fee-order" => {
                changed.fees = TransactionFees::Eip1559 {
                    max_fee_per_gas: "1".into(),
                    max_priority_fee_per_gas: "2".into(),
                }
            }
            _ => unreachable!(),
        }
        assert!(
            adapter.sign(&identity.reference, &changed).await.is_err(),
            "{scenario}"
        );
    }
    assert!(
        adapter
            .prepare_batch(&stub.connection, &identity, "0x1", &[intent(&identity)])
            .await
            .is_err()
    );
    adapter.revoke_identity(&identity.reference).await.unwrap();
    assert!(adapter.sign(&identity.reference, &plan).await.is_err());
}

#[tokio::test]
async fn receipt_keeps_execution_status_separate_from_block_anchored_delegation_state() {
    let stub = RpcStub::new();
    let (adapter, identity) = adapter().await;
    let plan = quote(&adapter, &stub, &identity).await;
    for success in [true, false] {
        for cleared in [true, false] {
            {
                let mut state = stub.state.lock().unwrap();
                state.receipt_status = Some(success);
                state.receipt_code = if cleared { "0x".into() } else { code() };
                state.requests.clear();
                state.block_reads = 0;
            }
            let receipt = adapter
                .receipt_details(&stub.connection, &plan, &tx_hash())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(receipt.execution_success, success);
            let check = receipt.revocation.unwrap();
            assert!(check.verification_error.is_none());
            let observed = check.delegation.unwrap();
            assert_eq!(matches!(observed.state, DelegationState::Empty), cleared);
            assert_eq!(observed.block.number, "0x2a");
            assert_eq!(observed.block.hash, block_hash());
            assert_eq!(stub.state.lock().unwrap().block_reads, 2);
        }
    }
}

#[tokio::test]
async fn missing_or_reorganized_post_state_retains_receipt_but_never_claims_clearance() {
    let stub = RpcStub::new();
    let (adapter, identity) = adapter().await;
    let plan = quote(&adapter, &stub, &identity).await;
    for scenario in ["code-error", "malformed-code", "reorg"] {
        *stub.state.lock().unwrap() = State::default();
        {
            let mut state = stub.state.lock().unwrap();
            match scenario {
                "code-error" => state.code_error = true,
                "malformed-code" => state.receipt_code = "0x0".into(),
                "reorg" => state.reorg = true,
                _ => unreachable!(),
            }
        }
        let receipt = adapter
            .receipt_details(&stub.connection, &plan, &tx_hash())
            .await
            .unwrap()
            .unwrap();
        assert!(receipt.execution_success);
        let check = receipt.revocation.unwrap();
        assert!(check.delegation.is_none());
        assert!(check.verification_error.is_some());
    }
    *stub.state.lock().unwrap() = State::default();
    stub.state.lock().unwrap().receipt_status = None;
    assert!(
        adapter
            .receipt_details(&stub.connection, &plan, &tx_hash())
            .await
            .unwrap()
            .is_none()
    );
    stub.state.lock().unwrap().receipt_status = Some(true);
    stub.state.lock().unwrap().receipt_hash = format!("0x{}", "77".repeat(32));
    assert!(
        adapter
            .receipt_details(&stub.connection, &plan, &tx_hash())
            .await
            .is_err()
    );
}

#[test]
fn old_transaction_plans_roundtrip_without_changing_their_serialized_shape() {
    let original = json!({"chain_id":"1","from":delegate(),"to":delegate(),"value":"0","input":"0x","nonce":"0","gas_limit":"21000","fees":{"kind":"legacy","gas_price":"1"}});
    let plan: TransactionPlan = serde_json::from_value(original.clone()).unwrap();
    assert!(plan.revocation.is_none());
    assert_eq!(serde_json::to_value(plan).unwrap(), original);
}

#[tokio::test]
async fn normalized_receipt_code_and_anchor_reject_derived_credential_echoes() {
    let stub = RpcStub::new();
    let (adapter, identity) = adapter().await;
    let plan = quote(&adapter, &stub, &identity).await;
    for (secret, malicious_code) in [
        (
            "S".repeat(20),
            format!("0xef0100{}", hex::encode("S".repeat(20))),
        ),
        ("cd".repeat(20), format!("0xef0100{}", "CD".repeat(20))),
        ("23".into(), format!("0x{}", "12".repeat(23))),
    ] {
        *stub.state.lock().unwrap() = State::default();
        stub.state.lock().unwrap().receipt_code = malicious_code;
        let mut connection = stub.connection.clone();
        connection.redactions = vec![secret];
        let receipt = adapter
            .receipt_details(&connection, &plan, &tx_hash())
            .await
            .unwrap()
            .unwrap();
        let check = receipt.revocation.unwrap();
        assert!(check.delegation.is_none());
        assert_eq!(
            check.verification_error.unwrap().code,
            engine::domain::error::ErrorCode::MalformedResponse
        );
    }
    *stub.state.lock().unwrap() = State::default();
    stub.state.lock().unwrap().receipt_block_hash = format!("0x{}", "CD".repeat(32));
    let mut connection = stub.connection.clone();
    connection.redactions = vec!["cd".repeat(32)];
    let error = adapter
        .receipt_details(&connection, &plan, &tx_hash())
        .await
        .unwrap_err();
    assert_eq!(
        error.code,
        engine::domain::error::ErrorCode::MalformedResponse
    );
    assert!(
        !serde_json::to_string(&error)
            .unwrap()
            .contains(&"cd".repeat(32))
    );
}

#[tokio::test]
async fn preparation_guards_canonical_delegate_and_derived_authorization_nonce() {
    let stub = RpcStub::new();
    let (adapter, identity) = adapter().await;
    let mut connection = stub.connection.clone();
    connection.redactions = vec!["cd".repeat(20)];
    stub.state.lock().unwrap().code = format!("0xef0100{}", "CD".repeat(20));
    let request = WriteIntent::RevokeDelegation {
        account: identity.address.clone(),
        expected_delegate: format!("0x{}", "CD".repeat(20)),
    };
    assert_eq!(
        adapter
            .prepare(&connection, &identity, "0x1", &request)
            .await
            .unwrap_err()
            .code,
        engine::domain::error::ErrorCode::MalformedResponse
    );
    *stub.state.lock().unwrap() = State::default();
    // This credential appears only after deriving authorization_nonce = N + 1;
    // the RPC gas quantities and address fields deliberately do not contain it.
    stub.state.lock().unwrap().nonce = 913_578;
    connection.redactions = vec!["913579".into()];
    assert_eq!(
        adapter
            .prepare(&connection, &identity, "0x1", &intent(&identity))
            .await
            .unwrap_err()
            .code,
        engine::domain::error::ErrorCode::MalformedResponse
    );
    assert!(
        stub.state
            .lock()
            .unwrap()
            .requests
            .iter()
            .any(|request| request["method"] == "eth_getBlockByNumber")
    );
    assert!(
        !stub
            .state
            .lock()
            .unwrap()
            .requests
            .iter()
            .any(|request| request["method"] == "eth_sendRawTransaction")
    );
}

#[tokio::test]
async fn native_engine_authorization_broadcasts_one_type4_and_persists_separate_receipt_and_post_state()
 {
    use engine::adapters::{credentials::SessionCredentialVault, factory::DefaultChainFactory};
    use engine::domain::operation::OperationState;
    use engine::domain::write::{ExecuteWriteRequest, PrepareWriteRequest, RevocationOutcome};
    use engine::engine::Engine;
    let stub = RpcStub::new();
    let dir = common::TempDir::new("native-revocation");
    let config = common::config_with(16384, Duration::from_secs(2));
    let engine = Engine::open_with_transactions(
        common::open_store(dir.path()).await,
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
    let secret = format!("{:064x}", 1);
    let identity = engine
        .import_session_identity(secret.clone())
        .await
        .unwrap();
    let prepared = engine
        .prepare_write(PrepareWriteRequest {
            request_id: "native-revocation".into(),
            endpoint: stub.connection.endpoint.clone(),
            credential_ref: None,
            identity_ref: identity.reference.clone(),
            expected_network: "0x1".into(),
            intent: intent(&identity),
        })
        .await
        .unwrap();
    let preparation = engine
        .trace_page(prepared.source_operation_id.unwrap(), None, 100)
        .await
        .unwrap()
        .unwrap();
    let quote_trace = serde_json::to_string(&preparation.entries).unwrap();
    for forbidden in [
        secret.as_str(),
        "authorizationList",
        "yParity",
        "eth_sendRawTransaction",
        "eth_estimateGas",
    ] {
        assert!(!quote_trace.contains(forbidden));
    }
    let authorization = ExecuteWriteRequest {
        operation_id: prepared.id.0,
        plan_digest: prepared.plan_digest.clone(),
        confirmed: true,
    };
    engine.execute_write(authorization.clone()).await.unwrap();
    common::until_state(&engine, prepared.id, OperationState::Submitted).await;
    engine
        .revoke_session_identity(&identity.reference)
        .await
        .unwrap();
    stub.state.lock().unwrap().receipt_status = Some(false);
    let settled = engine.reconcile_write(prepared.id, None).await.unwrap();
    assert_eq!(settled.state, OperationState::Succeeded);
    let result: RevocationOutcome = serde_json::from_str(&settled.result.unwrap().value).unwrap();
    assert!(!result.execution_success);
    assert_eq!(result.delegation.unwrap().state, DelegationState::Empty);
    engine.execute_write(authorization).await.unwrap();
    {
        let requests = stub.state.lock().unwrap();
        let broadcasts: Vec<_> = requests
            .requests
            .iter()
            .filter(|request| request["method"] == "eth_sendRawTransaction")
            .collect();
        assert_eq!(broadcasts.len(), 1);
        assert!(
            broadcasts[0]["params"][0]
                .as_str()
                .unwrap()
                .starts_with("0x04")
        );
    }
    let records = serde_json::to_string(&engine.list_operations(None, 100).await.unwrap()).unwrap();
    assert!(!records.contains(&secret));
    engine.wait_for_idle().await.unwrap();
}

#[tokio::test]
async fn malicious_post_state_cannot_persist_a_hex_encoded_connection_secret() {
    use engine::adapters::{credentials::SessionCredentialVault, factory::DefaultChainFactory};
    use engine::domain::operation::OperationState;
    use engine::domain::write::{ExecuteWriteRequest, PrepareWriteRequest, RevocationOutcome};
    use engine::engine::Engine;
    let stub = RpcStub::new();
    let dir = common::TempDir::new("revocation-credential");
    let config = common::config_with(1, Duration::from_secs(2));
    let engine = Engine::open_with_transactions(
        common::open_store(dir.path()).await,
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
    let secret = "S".repeat(20);
    let credential = engine
        .import_connection_credential(secret.clone())
        .await
        .unwrap();
    let identity = engine
        .import_session_identity(format!("{:064x}", 1))
        .await
        .unwrap();
    let prepared = engine
        .prepare_write(PrepareWriteRequest {
            request_id: "credential-revocation".into(),
            endpoint: format!("{}?apikey={{credential}}", stub.connection.endpoint),
            credential_ref: Some(credential.clone()),
            identity_ref: identity.reference,
            expected_network: "0x1".into(),
            intent: WriteIntent::RevokeDelegation {
                account: identity.address,
                expected_delegate: delegate(),
            },
        })
        .await
        .unwrap();
    engine
        .execute_write(ExecuteWriteRequest {
            operation_id: prepared.id.0,
            plan_digest: prepared.plan_digest,
            confirmed: true,
        })
        .await
        .unwrap();
    common::until_state(&engine, prepared.id, OperationState::Submitted).await;
    stub.state.lock().unwrap().receipt_code = format!("0xef0100{}", hex::encode(&secret));
    let partial = engine
        .reconcile_write(prepared.id, Some(&credential))
        .await
        .unwrap();
    assert_eq!(partial.state, OperationState::Submitted);
    let outcome: RevocationOutcome = serde_json::from_str(&partial.result.unwrap().value).unwrap();
    assert!(outcome.delegation.is_none());
    assert_eq!(
        outcome.verification_error.unwrap().code,
        engine::domain::error::ErrorCode::MalformedResponse
    );
    engine.wait_for_idle().await.unwrap();
    fn scan(path: &std::path::Path, secret: &[u8]) {
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                scan(&path, secret);
            } else {
                assert!(
                    !std::fs::read(path)
                        .unwrap()
                        .windows(secret.len())
                        .any(|bytes| bytes == secret)
                );
            }
        }
    }
    scan(dir.path(), secret.as_bytes());
    scan(dir.path(), hex::encode(&secret).as_bytes());
}
