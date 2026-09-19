//! Cancellation semantics: honored cancels, late definite outcomes winning,
//! and races journalled as evidence.

mod common;

use common::*;
use foundation::domain::operation::OperationState;
use foundation::domain::plan::{RawMethod, Scenario};
use foundation::engine::CancelOutcome;

const ADDRESS: &str = "0x1111111111111111111111111111111111111111";

#[tokio::test(start_paused = true)]
async fn cancel_of_hanging_read_is_honored() {
    let dir = TempDir::new("cancel-hang");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let record = engine
        .start_account_inspection(fake_request(
            "c1",
            Scenario::Hang {
                chain_id: "0x1".into(),
            },
            RawMethod::ChainId,
        ))
        .await
        .expect("start");
    until_state(&engine, record.id, OperationState::Running).await;

    let outcome = engine.cancel(record.id).await.expect("cancel");
    match outcome {
        CancelOutcome::Applied(updated) => {
            assert_eq!(updated.state, OperationState::CancelRequested);
        }
        other => panic!("expected Applied, got {other:?}"),
    }
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(done.state, OperationState::Cancelled);
}

#[tokio::test(start_paused = true)]
async fn cancel_during_prepared_phase_still_ends_cancelled() {
    // The exact path (Prepared->Cancelled directly, or via Running) is
    // scheduling-dependent; the invariant under test is the outcome.
    let dir = TempDir::new("cancel-prepared");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let record = engine
        .start_account_inspection(fake_request(
            "c2",
            Scenario::Hang {
                chain_id: "0x1".into(),
            },
            RawMethod::ChainId,
        ))
        .await
        .expect("start");
    let outcome = engine.cancel(record.id).await.expect("cancel");
    assert!(matches!(outcome, CancelOutcome::Applied(_)));

    let done = until_terminal(&engine, record.id).await;
    assert_eq!(done.state, OperationState::Cancelled);
}

#[tokio::test(start_paused = true)]
async fn late_success_wins_over_pending_cancellation() {
    let dir = TempDir::new("cancel-late-success");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    // The result becomes definite after the cancel request arrived.
    let record = engine
        .start_account_inspection(fake_request(
            "c3",
            Scenario::Success {
                delay_ms: 50,
                value_hex: "0x1".into(),
                chain_id: "0x1".into(),
            },
            RawMethod::ChainId,
        ))
        .await
        .expect("start");

    // Cancel while running, then let the delayed result land.
    until_state(&engine, record.id, OperationState::Running).await;
    let outcome = engine.cancel(record.id).await.expect("cancel");
    assert!(matches!(outcome, CancelOutcome::Applied(_)));

    let done = until_terminal(&engine, record.id).await;
    assert_eq!(
        done.state,
        OperationState::Succeeded,
        "a definite outcome beats a pending cancel"
    );
    assert_eq!(done.result.expect("result").value, "0x1");

    let page = engine
        .trace_page(record.id, None, 50)
        .await
        .expect("trace")
        .expect("page");
    assert!(
        page.entries
            .iter()
            .any(|e| e.kind.as_str() == "cancel_race"),
        "the race must be journalled"
    );
}

#[tokio::test(start_paused = true)]
async fn late_failure_wins_over_pending_cancellation() {
    let dir = TempDir::new("cancel-late-failure");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    // The fake applies the scenario delay to both the identity probe and the
    // read stage, so 30ms + 30ms lands inside the 80ms cancel grace.
    let record = engine
        .start_account_inspection(fake_request(
            "c4",
            Scenario::RpcError {
                delay_ms: 30,
                code: -32000,
                message: "late boom".into(),
                chain_id: "0x1".into(),
            },
            RawMethod::Balance {
                address: ADDRESS.into(),
            },
        ))
        .await
        .expect("start");

    until_state(&engine, record.id, OperationState::Running).await;
    assert!(matches!(
        engine.cancel(record.id).await.expect("cancel"),
        CancelOutcome::Applied(_)
    ));

    let done = until_terminal(&engine, record.id).await;
    assert_eq!(
        done.state,
        OperationState::Failed,
        "a definite failure beats a pending cancel"
    );
    let page = engine
        .trace_page(record.id, None, 50)
        .await
        .expect("trace")
        .expect("page");
    assert!(
        page.entries
            .iter()
            .any(|e| e.kind.as_str() == "cancel_race")
    );
}

#[tokio::test(start_paused = true)]
async fn cancel_after_terminal_outcome_is_ignored_and_journalled() {
    let dir = TempDir::new("cancel-late-call");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let record = engine
        .start_account_inspection(fake_request(
            "c5",
            success_scenario("0x1", "0x1", 0),
            RawMethod::ChainId,
        ))
        .await
        .expect("start");
    until_terminal(&engine, record.id).await;

    let outcome = engine.cancel(record.id).await.expect("cancel");
    match outcome {
        CancelOutcome::AlreadyTerminal(updated) => {
            assert_eq!(updated.state, OperationState::Succeeded);
        }
        other => panic!("expected AlreadyTerminal, got {other:?}"),
    }
    let page = engine
        .trace_page(record.id, None, 50)
        .await
        .expect("trace")
        .expect("page");
    assert!(
        page.entries
            .iter()
            .any(|e| e.kind.as_str() == "cancel_ignored"
                && e.detail.get("state").and_then(|v| v.as_str()) == Some("succeeded"))
    );
}

#[tokio::test(start_paused = true)]
async fn cancel_of_unknown_operation_is_an_error() {
    let dir = TempDir::new("cancel-unknown");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, fast_config()).await;

    let result = engine
        .cancel(foundation::domain::operation::OperationId(999))
        .await;
    assert!(result.is_err());
}
