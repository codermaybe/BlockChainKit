//! Opt-in live RPC verification. Skipped unless the operator provides a real
//! endpoint explicitly; no endpoint is ever hardcoded (code-constraints §4).

mod common;

use common::*;
use foundation::domain::plan::{RawAdapterSpec, RawMethod};
use foundation::engine::StartRequest;
use std::time::Duration;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "set FOUNDATION_LIVE_RPC_URL (and optionally FOUNDATION_LIVE_CHAIN_ID) to run"]
async fn live_chain_id_roundtrip() {
    let Ok(endpoint) = std::env::var("FOUNDATION_LIVE_RPC_URL") else {
        return;
    };
    let expected = std::env::var("FOUNDATION_LIVE_CHAIN_ID").ok();

    let dir = TempDir::new("live-rpc");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, config_with(4096, Duration::from_secs(15))).await;

    let request = StartRequest {
        request_id: "live-1".into(),
        adapter: RawAdapterSpec::JsonRpc {
            endpoint,
            credential_ref: None,
        },
        method: RawMethod::ChainId,
        expected_network: expected.clone(),
        source_operation_id: None,
    };
    let record = engine
        .start_account_inspection(request)
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(
        done.state,
        foundation::domain::operation::OperationState::Succeeded,
        "live chain id read failed"
    );
    let value = done.result.expect("result").value;
    assert!(
        value.starts_with("0x"),
        "chain id must be a hex quantity, got {value}"
    );
    if let Some(expected) = expected {
        assert_eq!(value, expected.to_ascii_lowercase());
    }
}
