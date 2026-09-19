//! Oversized evidence becomes a Managed Artifact with verifiable integrity.

mod common;

use common::*;
use foundation::domain::plan::{RawMethod, Scenario};
use foundation::ports::records::RecordsPort;
use std::time::Duration;

/// A value at the U256 limit (64 hex digits): the synthesized response body
/// reaches 101 bytes, above the 80-byte threshold configured below.
fn oversized_value_hex() -> String {
    format!("0x{}", "ab".repeat(32))
}

#[tokio::test(start_paused = true)]
async fn oversized_response_moves_to_a_managed_artifact() {
    let dir = TempDir::new("artifact-large");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store.clone(), config_with(80, Duration::from_millis(200))).await;

    let record = engine
        .start_account_inspection(fake_request(
            "a1",
            success_scenario("0x1", &oversized_value_hex(), 0),
            RawMethod::Balance {
                address: "0x1111111111111111111111111111111111111111".into(),
            },
        ))
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;

    assert_eq!(
        done.state,
        foundation::domain::operation::OperationState::Succeeded
    );
    let result = done.result.expect("result");
    let artifact = result
        .artifact
        .expect("oversized evidence must become an artifact");
    assert!(artifact.size > 80);
    assert_eq!(artifact.sha256.len(), 64);

    // The trace references the artifact and keeps a labelled preview — no
    // silent truncation and no full body inline.
    let page = engine
        .trace_page(record.id, None, 500)
        .await
        .expect("trace")
        .expect("page");
    let stored = page
        .entries
        .iter()
        .find(|e| e.kind.as_str() == "artifact_stored")
        .expect("artifact_stored entry");
    assert_eq!(
        stored.detail.get("sha256").and_then(|v| v.as_str()),
        Some(artifact.sha256.as_str())
    );
    let response = page
        .entries
        .iter()
        .find(|e| {
            e.kind.as_str() == "rpc_response"
                && e.detail.get("method").and_then(|v| v.as_str()) == Some("eth_getBalance")
        })
        .expect("rpc_response entry");
    assert_eq!(
        response.detail.get("truncated").and_then(|v| v.as_bool()),
        Some(true)
    );
    let preview = response
        .detail
        .get("body")
        .and_then(|v| v.as_str())
        .expect("preview");
    let full_hex = format!("0x{}", "ab".repeat(32));
    assert!(
        !preview.contains(&full_hex),
        "the complete evidence stays only in the artifact"
    );
    assert!(
        preview.contains("preview of first"),
        "truncation must be explicitly labelled"
    );

    // Reading the artifact back verifies integrity.
    let (reference, bytes) = store
        .read_artifact(artifact.id)
        .await
        .expect("read")
        .expect("artifact exists");
    assert_eq!(reference.sha256, artifact.sha256);
    assert_eq!(bytes.len() as u64, artifact.size);
}

#[tokio::test(start_paused = true)]
async fn tampered_artifact_fails_integrity_verification() {
    let dir = TempDir::new("artifact-tamper");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store.clone(), config_with(80, Duration::from_millis(200))).await;

    let record = engine
        .start_account_inspection(fake_request(
            "a2",
            success_scenario("0x1", &oversized_value_hex(), 0),
            RawMethod::Balance {
                address: "0x1111111111111111111111111111111111111111".into(),
            },
        ))
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    let artifact = done.result.expect("result").artifact.expect("artifact");

    // Corrupt the managed file on disk.
    let artifacts_dir = dir.path().join("artifacts");
    let mut tampered = 0;
    for entry in std::fs::read_dir(&artifacts_dir).expect("artifacts dir") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|ext| ext == "bin") {
            std::fs::write(&path, b"tampered bytes").expect("tamper");
            tampered += 1;
        }
    }
    assert_eq!(tampered, 1, "expected exactly one managed artifact file");

    let result = store.read_artifact(artifact.id).await;
    assert!(
        matches!(
            result,
            Err(foundation::ports::records::StorageError::Corrupt { .. })
        ),
        "integrity failure must be loud"
    );
}

#[tokio::test(start_paused = true)]
async fn tampered_artifact_path_is_rejected_before_filesystem_access() {
    let dir = TempDir::new("artifact-path-tamper");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store.clone(), config_with(80, Duration::from_millis(200))).await;

    let record = engine
        .start_account_inspection(fake_request(
            "a3",
            success_scenario("0x1", &oversized_value_hex(), 0),
            RawMethod::Balance {
                address: "0x1111111111111111111111111111111111111111".into(),
            },
        ))
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    let artifact = done.result.expect("result").artifact.expect("artifact");

    // Release the store's exclusive writer lock, corrupt only the durable
    // metadata, then reopen through the public adapter boundary.
    drop(engine);
    drop(store);
    let database = dir.path().join("records.db");
    let connection = rusqlite::Connection::open(&database).expect("open database for corruption");
    connection
        .execute(
            "UPDATE managed_artifact
             SET sha256 = '../../outside', rel_path = 'artifacts/../../outside.bin'
             WHERE id = ?1",
            [artifact.id],
        )
        .expect("corrupt artifact path");
    drop(connection);

    let reopened = open_store(dir.path()).await;
    let result = reopened.read_artifact(artifact.id).await;
    assert!(
        matches!(
            result,
            Err(foundation::ports::records::StorageError::Corrupt { .. })
        ),
        "a durable relative path outside the managed namespace must be rejected"
    );
}

#[tokio::test(start_paused = true)]
async fn oversized_failure_keeps_full_raw_evidence_in_an_artifact() {
    let dir = TempDir::new("artifact-failure");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store.clone(), config_with(80, Duration::from_millis(200))).await;
    let raw = format!("not-json-{}", "界".repeat(100));

    let record = engine
        .start_account_inspection(fake_request(
            "a4",
            Scenario::Malformed {
                delay_ms: 0,
                body: raw.clone(),
                chain_id: "0x1".into(),
            },
            RawMethod::Balance {
                address: "0x1111111111111111111111111111111111111111".into(),
            },
        ))
        .await
        .expect("start");
    let done = until_terminal(&engine, record.id).await;
    assert_eq!(
        done.state,
        foundation::domain::operation::OperationState::Failed
    );

    let page = engine
        .trace_page(record.id, None, 500)
        .await
        .expect("trace")
        .expect("page");
    let stored = page
        .entries
        .iter()
        .find(|entry| {
            entry.kind.as_str() == "artifact_stored"
                && entry.detail.get("kind").and_then(|value| value.as_str())
                    == Some("rpc-error-response")
        })
        .expect("failure artifact");
    let id = stored
        .detail
        .get("id")
        .and_then(|value| value.as_i64())
        .expect("artifact id");
    let (_, bytes) = store
        .read_artifact(id)
        .await
        .expect("read")
        .expect("artifact exists");
    assert_eq!(bytes, raw.as_bytes());

    let evidence = page
        .entries
        .iter()
        .find(|entry| entry.kind.as_str() == "rpc_error")
        .expect("failure trace");
    assert_eq!(
        evidence
            .detail
            .pointer("/raw/truncated")
            .and_then(|value| value.as_bool()),
        Some(true)
    );
}

#[tokio::test]
async fn concurrent_identical_artifacts_share_content_without_temp_file_races() {
    let dir = TempDir::new("artifact-concurrent");
    let store = open_store(dir.path()).await;
    let engine = open_engine(store, config_with(80, Duration::from_millis(500))).await;
    let address = "0x1111111111111111111111111111111111111111";

    let (first, second) = tokio::join!(
        engine.start_account_inspection(fake_request(
            "concurrent-artifact-1",
            success_scenario("0x1", &oversized_value_hex(), 0),
            RawMethod::Balance {
                address: address.into(),
            },
        )),
        engine.start_account_inspection(fake_request(
            "concurrent-artifact-2",
            success_scenario("0x1", &oversized_value_hex(), 0),
            RawMethod::Balance {
                address: address.into(),
            },
        )),
    );
    let first = until_terminal(&engine, first.expect("first start").id).await;
    let second = until_terminal(&engine, second.expect("second start").id).await;
    assert_eq!(
        first.state,
        foundation::domain::operation::OperationState::Succeeded
    );
    assert_eq!(
        second.state,
        foundation::domain::operation::OperationState::Succeeded
    );
    assert_eq!(
        first
            .result
            .expect("first result")
            .artifact
            .expect("artifact")
            .sha256,
        second
            .result
            .expect("second result")
            .artifact
            .expect("artifact")
            .sha256
    );
}
