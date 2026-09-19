//! Finite Operation happy paths and failure classifications through the
//! engine's public interface.

mod common;

use async_trait::async_trait;
use common::*;
use foundation::adapters::credentials::SessionCredentialVault;
use foundation::domain::error::ErrorCode;
use foundation::domain::operation::OperationState;
use foundation::domain::plan::{RawAdapterSpec, RawMethod, Scenario};
use foundation::engine::StartRequest;
use foundation::ports::chain::{
    ChainAdapterConfig, ChainCallError, ChainFactory, ChainPort, IdentityObservation, RawResponse,
    ReadCall, ReadEvidence,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct CountingFactory {
    reads: Arc<AtomicUsize>,
}

struct FailingFactory;

impl ChainFactory for FailingFactory {
    fn create(
        &self,
        _config: ChainAdapterConfig,
        _timeout: std::time::Duration,
        _max_response_bytes: u64,
    ) -> Result<Box<dyn ChainPort>, ChainCallError> {
        Err(ChainCallError::Internal {
            reason: "deterministic construction failure".into(),
        })
    }
}

impl ChainFactory for CountingFactory {
    fn create(
        &self,
        _config: ChainAdapterConfig,
        _timeout: std::time::Duration,
        _max_response_bytes: u64,
    ) -> Result<Box<dyn ChainPort>, ChainCallError> {
        Ok(Box::new(CountingChain {
            reads: self.reads.clone(),
        }))
    }
}

struct CountingChain {
    reads: Arc<AtomicUsize>,
}

#[async_trait]
impl ChainPort for CountingChain {
    async fn probe_identity(&self) -> Result<IdentityObservation, ChainCallError> {
        Ok(IdentityObservation {
            chain_id: "0x1".into(),
            raw: RawResponse {
                body: r#"{"jsonrpc":"2.0","id":1,"result":"0x1"}"#.into(),
                size: 39,
                decoded_form: false,
            },
        })
    }

    async fn read(&self, _call: ReadCall) -> Result<ReadEvidence, ChainCallError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(ReadEvidence {
            value: "1".into(),
            raw: RawResponse {
                body: r#"{"jsonrpc":"2.0","id":1,"result":"0x1"}"#.into(),
                size: 39,
                decoded_form: false,
            },
        })
    }
}

#[tokio::test(start_paused = true)]
async fn chain_id_inspection_succeeds_with_observed_identity() {
    let dir = TempDir::new("flow-chain-id");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let record = engine
        .start_account_inspection(fake_request(
            "r1",
            success_scenario("0x1", "0x1", 0),
            RawMethod::ChainId,
        ))
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;

    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(done.observed_chain_id.as_deref(), Some("0x1"));
    let result = done.result.expect("result");
    assert_eq!(result.value, "0x1");
    assert!(result.raw_size > 0);

    let page = engine
        .trace_page(record.id, None, 50)
        .await
        .expect("trace")
        .expect("page");
    let kinds: Vec<&str> = page.entries.iter().map(|e| e.kind.as_str()).collect();
    assert!(kinds.contains(&"plan_prepared"));
    assert!(kinds.contains(&"request_claimed"));
    assert!(kinds.contains(&"rpc_request"));
    assert!(kinds.contains(&"identity_probed"));
    assert!(kinds.contains(&"rpc_response"));
    assert!(kinds.contains(&"state_changed"));
    assert!(page.next_after.is_none());
}

#[tokio::test(start_paused = true)]
async fn balance_read_normalizes_hex_to_decimal() {
    let dir = TempDir::new("flow-balance");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let record = engine
        .start_account_inspection(fake_request(
            "r1",
            success_scenario("0x1", "0x64", 0),
            RawMethod::Balance {
                address: "0x1111111111111111111111111111111111111111".into(),
            },
        ))
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;

    assert_eq!(done.state, OperationState::Succeeded);
    assert_eq!(done.result.expect("result").value, "100");
}

#[tokio::test(start_paused = true)]
async fn rpc_error_is_classified_and_kept_as_evidence() {
    let dir = TempDir::new("flow-rpc-error");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let scenario = Scenario::RpcError {
        delay_ms: 0,
        code: -32000,
        message: "server busy".into(),
        chain_id: "0x1".into(),
    };
    let record = engine
        .start_account_inspection(fake_request(
            "r1",
            scenario,
            RawMethod::Balance {
                address: "0x1111111111111111111111111111111111111111".into(),
            },
        ))
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;

    assert_eq!(done.state, OperationState::Failed);
    let error = done.error.expect("error");
    assert_eq!(error.code, ErrorCode::RpcRejected);
    assert_eq!(
        error.detail.get("code").and_then(|v| v.as_i64()),
        Some(-32000)
    );
    assert_eq!(
        error.sources.first().map(|source| source.origin.as_str()),
        Some("chain_adapter")
    );

    let page = engine
        .trace_page(record.id, None, 50)
        .await
        .expect("trace")
        .expect("page");
    let rpc_error = page
        .entries
        .iter()
        .find(|e| e.kind.as_str() == "rpc_error")
        .expect("rpc_error trace entry");
    assert_eq!(
        rpc_error.detail.get("code").and_then(|v| v.as_i64()),
        Some(-32000)
    );
}

#[tokio::test]
async fn unknown_connection_credential_reference_is_rejected_before_claim() {
    let dir = TempDir::new("unknown-credential-ref");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let error = engine
        .start_account_inspection(StartRequest {
            request_id: "unknown-credential".into(),
            adapter: RawAdapterSpec::JsonRpc {
                endpoint: "https://rpc.example/{credential}".into(),
                credential_ref: Some("not-a-real-reference".into()),
            },
            method: RawMethod::ChainId,
            expected_network: None,
            source_operation_id: None,
        })
        .await
        .expect_err("unknown reference must fail");

    assert_eq!(error.code, ErrorCode::InvalidRequest);
    assert!(
        engine
            .list_operations(None, 10)
            .await
            .expect("list")
            .is_empty()
    );
}

#[tokio::test]
async fn adapter_construction_failure_becomes_a_terminal_record() {
    let dir = TempDir::new("factory-failure");
    let store = open_store(dir.path()).await;
    let engine = foundation::engine::Engine::open(
        store,
        Arc::new(FailingFactory),
        Arc::new(SessionCredentialVault::bounded(128, 16 * 1024)),
        fast_config(),
    )
    .await
    .expect("engine");

    let record = engine
        .start_account_inspection(fake_request(
            "factory-failure",
            success_scenario("0x1", "0x1", 0),
            RawMethod::ChainId,
        ))
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(done.state, OperationState::Failed);
    assert!(done.error.is_some());
}

#[tokio::test(start_paused = true)]
async fn concurrent_execution_capacity_is_explicit_and_bounded() {
    let dir = TempDir::new("execution-capacity");
    let store = open_store(dir.path()).await;
    let mut config = fast_config();
    config.max_concurrent_operations = 1;
    let engine = open_engine(store, config).await;

    let first = engine
        .start_account_inspection(fake_request(
            "capacity-1",
            Scenario::Hang {
                chain_id: "0x1".into(),
            },
            RawMethod::ChainId,
        ))
        .await
        .expect("first start");
    until_state(&engine, first.id, OperationState::Running).await;

    let second = engine
        .start_account_inspection(fake_request(
            "capacity-2",
            success_scenario("0x1", "0x1", 0),
            RawMethod::ChainId,
        ))
        .await
        .expect("capacity failure is durable");
    assert_eq!(second.state, OperationState::Failed);
    assert_eq!(second.error.expect("error").code, ErrorCode::Unsupported);

    engine.cancel(first.id).await.expect("cancel first");
    until_terminal(&engine, first.id).await;
}

#[tokio::test(start_paused = true)]
async fn malformed_response_is_classified() {
    let dir = TempDir::new("flow-malformed");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let scenario = Scenario::Malformed {
        delay_ms: 0,
        body: "definitely not json".into(),
        chain_id: "0x1".into(),
    };
    let record = engine
        .start_account_inspection(fake_request(
            "r1",
            scenario,
            RawMethod::Balance {
                address: "0x1111111111111111111111111111111111111111".into(),
            },
        ))
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;

    assert_eq!(done.state, OperationState::Failed);
    assert_eq!(
        done.error.expect("error").code,
        ErrorCode::MalformedResponse
    );
}

#[tokio::test(start_paused = true)]
async fn hang_times_out_as_plain_failure() {
    let dir = TempDir::new("flow-timeout");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let record = engine
        .start_account_inspection(fake_request(
            "r1",
            Scenario::Hang {
                chain_id: "0x1".into(),
            },
            RawMethod::ChainId,
        ))
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;

    // A read cannot produce an external effect, so a timeout is a plain
    // failure — never an Indeterminate Outcome in this phase.
    assert_eq!(done.state, OperationState::Failed);
    assert_eq!(done.error.expect("error").code, ErrorCode::RequestTimeout);
    let page = engine
        .trace_page(record.id, None, 50)
        .await
        .expect("trace")
        .expect("page");
    assert!(page.entries.iter().any(|e| e.kind.as_str() == "timeout"));
}

#[tokio::test(start_paused = true)]
async fn identity_mismatch_fails_before_the_read_stage() {
    let dir = TempDir::new("flow-identity");
    let store = open_store(dir.path()).await;
    let reads = Arc::new(AtomicUsize::new(0));
    let engine = foundation::engine::Engine::open(
        store,
        Arc::new(CountingFactory {
            reads: reads.clone(),
        }),
        Arc::new(SessionCredentialVault::bounded(128, 16 * 1024)),
        fast_config(),
    )
    .await
    .expect("engine opens");

    let request = StartRequest {
        request_id: "r1".into(),
        adapter: RawAdapterSpec::Fake {
            scenario: success_scenario("0x1", "0x1", 0),
        },
        method: RawMethod::Balance {
            address: "0x1111111111111111111111111111111111111111".into(),
        },
        expected_network: Some("0x2a".into()),
        source_operation_id: None,
    };
    let record = engine
        .start_account_inspection(request)
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;

    assert_eq!(done.state, OperationState::Failed);
    let error = done.error.expect("error");
    assert_eq!(error.code, ErrorCode::IdentityMismatch);
    assert_eq!(
        error.detail.get("observed").and_then(|v| v.as_str()),
        Some("0x1")
    );
    assert_eq!(
        error.detail.get("expected").and_then(|v| v.as_str()),
        Some("0x2a")
    );
    // The observed identity remains visible on the record.
    assert_eq!(done.observed_chain_id.as_deref(), Some("0x1"));
    assert_eq!(
        reads.load(Ordering::SeqCst),
        0,
        "identity mismatch must prevent the external account read"
    );

    // The read stage never ran: no rpc_request entry with stage "read".
    let page = engine
        .trace_page(record.id, None, 50)
        .await
        .expect("trace")
        .expect("page");
    assert!(page.entries.iter().all(|e| e.kind.as_str() != "rpc_request"
        || e.detail.get("stage").and_then(|v| v.as_str()) != Some("read")));
    assert!(page.entries.iter().any(|entry| {
        entry.kind.as_str() == "rpc_response"
            && entry.detail.get("method").and_then(|value| value.as_str()) == Some("eth_chainId")
    }));
}

#[tokio::test(start_paused = true)]
async fn matching_expected_identity_allows_the_read() {
    let dir = TempDir::new("flow-identity-ok");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let request = StartRequest {
        request_id: "r1".into(),
        adapter: RawAdapterSpec::Fake {
            scenario: success_scenario("0x01", "0x5", 0),
        },
        method: RawMethod::Balance {
            address: "0x1111111111111111111111111111111111111111".into(),
        },
        expected_network: Some("0x1".into()),
        source_operation_id: None,
    };
    let record = engine
        .start_account_inspection(request)
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(done.state, OperationState::Succeeded);
}

#[tokio::test(start_paused = true)]
async fn invalid_address_is_rejected_without_creating_a_record() {
    let dir = TempDir::new("flow-invalid-address");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let result = engine
        .start_account_inspection(fake_request(
            "r1",
            success_scenario("0x1", "0x1", 0),
            RawMethod::Balance {
                address: "not-an-address".into(),
            },
        ))
        .await;
    assert_eq!(
        result.expect_err("rejected").code,
        ErrorCode::InvalidAddress
    );

    let operations = engine.list_operations(None, 10).await.expect("list");
    assert!(
        operations.is_empty(),
        "no record may exist for a rejected request"
    );
}
