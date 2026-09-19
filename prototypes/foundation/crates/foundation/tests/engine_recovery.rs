//! Restart recovery: non-terminal reads become Interrupted, never resumed.

mod common;

use common::*;
use foundation::domain::operation::OperationState;
use foundation::domain::plan::{RawMethod, Scenario};
use std::time::Duration;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .expect("test runtime")
}

#[test]
fn running_operation_becomes_interrupted_after_restart() {
    let dir = TempDir::new("restart-running");
    let op_id = {
        let rt = runtime();
        rt.block_on(async {
            let store = open_store(dir.path()).await;
            let engine = open_engine(store, fast_config()).await;
            let record = engine
                .start_account_inspection(fake_request(
                    "restart-1",
                    Scenario::Hang {
                        chain_id: "0x1".into(),
                    },
                    RawMethod::ChainId,
                ))
                .await
                .expect("start");
            until_state(&engine, record.id, OperationState::Running).await;
            record.id
        })
    }; // runtime dropped: executor aborted, connection closed

    let rt = runtime();
    rt.block_on(async {
        let store = open_store(dir.path()).await;
        let engine = open_engine(store, fast_config()).await;
        let record = engine
            .get_operation(op_id)
            .await
            .expect("get")
            .expect("record survived restart");
        assert_eq!(record.state, OperationState::Interrupted);

        // No automatic resume: state and journal stay untouched.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let still = engine
            .get_operation(op_id)
            .await
            .expect("get")
            .expect("record");
        assert_eq!(still.state, OperationState::Interrupted);
        assert_eq!(still.updated_at_ms, record.updated_at_ms);

        let page = engine
            .trace_page(op_id, None, 50)
            .await
            .expect("trace")
            .expect("page");
        let recovery = page
            .entries
            .iter()
            .find(|e| e.kind.as_str() == "recovery_interrupted")
            .expect("recovery is journalled");
        assert_eq!(
            recovery
                .detail
                .get("previous_state")
                .and_then(|v| v.as_str()),
            Some("running")
        );

        // Only one identity probe ever went out.
        let probes = page
            .entries
            .iter()
            .filter(|e| {
                e.kind.as_str() == "rpc_request"
                    && e.detail.get("stage").and_then(|v| v.as_str()) == Some("identity")
            })
            .count();
        assert_eq!(probes, 1);
    });
}

#[test]
fn cancel_requested_operation_becomes_interrupted_after_restart() {
    let dir = TempDir::new("restart-cancelled");
    let op_id = {
        let rt = runtime();
        rt.block_on(async {
            let store = open_store(dir.path()).await;
            let engine = open_engine(store, fast_config()).await;
            let record = engine
                .start_account_inspection(fake_request(
                    "restart-2",
                    Scenario::Success {
                        delay_ms: 60_000,
                        value_hex: "0x1".into(),
                        chain_id: "0x1".into(),
                    },
                    RawMethod::ChainId,
                ))
                .await
                .expect("start");
            until_state(&engine, record.id, OperationState::Running).await;
            engine.cancel(record.id).await.expect("cancel");
            record.id
        })
    };

    let rt = runtime();
    rt.block_on(async {
        let store = open_store(dir.path()).await;
        let engine = open_engine(store, fast_config()).await;
        let record = engine
            .get_operation(op_id)
            .await
            .expect("get")
            .expect("record");
        assert_eq!(record.state, OperationState::Interrupted);
    });
}

#[test]
fn terminal_operations_survive_restart_unchanged() {
    let dir = TempDir::new("restart-terminal");
    let op_id = {
        let rt = runtime();
        rt.block_on(async {
            let store = open_store(dir.path()).await;
            let engine = open_engine(store, fast_config()).await;
            let record = engine
                .start_account_inspection(fake_request(
                    "restart-3",
                    success_scenario("0x1", "0x1", 0),
                    RawMethod::ChainId,
                ))
                .await
                .expect("start");
            until_terminal(&engine, record.id).await
        })
    };

    let rt = runtime();
    rt.block_on(async {
        let store = open_store(dir.path()).await;
        let engine = open_engine(store, fast_config()).await;
        let record = engine
            .get_operation(op_id.id)
            .await
            .expect("get")
            .expect("record");
        assert_eq!(record.state, OperationState::Succeeded);
        assert_eq!(record.updated_at_ms, op_id.updated_at_ms);
        // Recovery produced no new journal entries for terminal records.
        let page = engine
            .trace_page(op_id.id, None, 50)
            .await
            .expect("trace")
            .expect("page");
        assert!(
            page.entries
                .iter()
                .all(|e| e.kind.as_str() != "recovery_interrupted")
        );
    });
}
