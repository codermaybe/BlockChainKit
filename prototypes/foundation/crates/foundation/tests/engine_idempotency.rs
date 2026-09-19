//! Durable request-id idempotency, digest conflicts, and retry links.

mod common;

use std::sync::Arc;

use common::*;
use foundation::domain::error::ErrorCode;
use foundation::domain::operation::OperationState;
use foundation::domain::plan::RawMethod;
use foundation::engine::StartRequest;

const ADDRESS: &str = "0x1111111111111111111111111111111111111111";

fn balance_request(request_id: &str, address: &str) -> StartRequest {
    fake_request(
        "placeholder",
        success_scenario("0x1", "0x1", 0),
        RawMethod::Balance {
            address: address.to_string(),
        },
    )
    .with_request_id(request_id)
}

// Helper so tests can name the request id at construction time.
trait WithRequestId {
    fn with_request_id(self, request_id: &str) -> StartRequest;
}

impl WithRequestId for StartRequest {
    fn with_request_id(mut self, request_id: &str) -> StartRequest {
        self.request_id = request_id.to_string();
        self
    }
}

#[tokio::test(start_paused = true)]
async fn sequential_duplicate_request_returns_the_same_operation() {
    let dir = TempDir::new("idem-seq");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let first = engine
        .start_account_inspection(balance_request("dup-1", ADDRESS))
        .await
        .expect("start 1");
    let second = engine
        .start_account_inspection(balance_request("dup-1", ADDRESS))
        .await
        .expect("start 2");

    assert_eq!(first.id, second.id);
    let operations = engine.list_operations(None, 10).await.expect("list");
    assert_eq!(
        operations.len(),
        1,
        "exactly one operation may exist per request id"
    );
}

#[tokio::test(start_paused = true)]
async fn concurrent_duplicate_requests_do_not_execute_twice() {
    let dir = TempDir::new("idem-conc");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let engine = Arc::new(engine);
    let mut handles = Vec::new();
    for _ in 0..8 {
        let engine = Arc::clone(&engine);
        handles.push(tokio::spawn(async move {
            engine
                .start_account_inspection(balance_request("dup-conc", ADDRESS))
                .await
        }));
    }
    let mut ids = Vec::new();
    for handle in handles {
        let record = handle.await.expect("join").expect("start");
        ids.push(record.id);
    }
    assert!(
        ids.windows(2).all(|pair| pair[0] == pair[1]),
        "all callers see the same operation: {ids:?}"
    );

    let operations = engine.list_operations(None, 10).await.expect("list");
    assert_eq!(operations.len(), 1);
}

#[tokio::test(start_paused = true)]
async fn same_request_id_with_different_plan_is_a_conflict() {
    let dir = TempDir::new("idem-conflict");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let first = engine
        .start_account_inspection(balance_request("dup-2", ADDRESS))
        .await
        .expect("start 1");
    let other_address = "0x2222222222222222222222222222222222222222";
    let conflict = engine
        .start_account_inspection(balance_request("dup-2", other_address))
        .await;

    let error = conflict.expect_err("conflict");
    assert_eq!(error.code, ErrorCode::RequestIdConflict);
    assert_eq!(
        first.id,
        engine
            .get_operation(first.id)
            .await
            .expect("get")
            .expect("exists")
            .id
    );
}

#[tokio::test(start_paused = true)]
async fn same_request_id_with_different_fake_scenario_is_a_conflict() {
    let dir = TempDir::new("idem-scenario-conflict");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    engine
        .start_account_inspection(fake_request(
            "dup-scenario",
            success_scenario("0x1", "0x1", 0),
            RawMethod::ChainId,
        ))
        .await
        .expect("first");
    let conflict = engine
        .start_account_inspection(fake_request(
            "dup-scenario",
            success_scenario("0x1", "0x2", 0),
            RawMethod::ChainId,
        ))
        .await
        .expect_err("scenario change must alter the plan digest");
    assert_eq!(conflict.code, ErrorCode::RequestIdConflict);
}

#[tokio::test(start_paused = true)]
async fn retry_creates_a_new_linked_operation_and_never_touches_the_source() {
    let dir = TempDir::new("idem-retry");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let original = engine
        .start_account_inspection(fake_request(
            "retry-1",
            success_scenario("0x1", "0x1", 0),
            RawMethod::ChainId,
        ))
        .await
        .expect("original");
    let original_terminal = until_terminal(&engine, original.id).await;
    assert_eq!(original_terminal.state, OperationState::Succeeded);

    let mut retry = fake_request(
        "retry-2",
        success_scenario("0x1", "0x1", 0),
        RawMethod::ChainId,
    );
    retry.source_operation_id = Some(original.id);
    let retried = engine.start_account_inspection(retry).await.expect("retry");

    assert_ne!(retried.id, original.id, "a retry is always a new operation");
    assert_eq!(retried.source_operation_id, Some(original.id));

    let page = engine
        .trace_page(retried.id, None, 50)
        .await
        .expect("trace")
        .expect("page");
    assert!(
        page.entries
            .iter()
            .any(|e| e.kind.as_str() == "retry_source"
                && e.detail.get("operation_id").and_then(|v| v.as_i64()) == Some(original.id.0))
    );

    // The source record is untouched.
    let source = engine
        .get_operation(original.id)
        .await
        .expect("get")
        .expect("exists");
    assert_eq!(source.state, OperationState::Succeeded);
    assert_eq!(source.updated_at_ms, original_terminal.updated_at_ms);
}
