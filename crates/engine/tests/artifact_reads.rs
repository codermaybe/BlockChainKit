//! Public Engine inspection of stored evidence, without RPC or replay.
mod common;

use common::*;
use engine::domain::error::ErrorCode;
use engine::domain::operation::{ArtifactRef, OperationId};
use engine::domain::plan::RawMethod;
use engine::engine::{ArtifactEncoding, Engine};
use engine::interface::{ArtifactPageRequest, artifact_page_dto};
use engine::ports::records::RecordsPort;
use serde_json::Value;
use std::future::Future;
use std::sync::Arc;
use std::task::Poll;

async fn owner(engine: &Engine, request: &str) -> OperationId {
    let record = engine
        .start_account_inspection(fake_request(
            request,
            success_scenario("0x1", "0x1", 0),
            RawMethod::ChainId,
        ))
        .await
        .unwrap();
    until_terminal(engine, record.id).await;
    engine.wait_for_idle().await.unwrap();
    record.id
}

async fn setup(
    dir: &TempDir,
    bytes: &[u8],
) -> (
    Arc<engine::adapters::store::SqliteStore>,
    Arc<Engine>,
    OperationId,
    ArtifactRef,
) {
    let store = open_store(dir.path()).await;
    let engine = open_engine(store.clone(), fast_config()).await;
    let operation = owner(&engine, "artifact-owner").await;
    let artifact = store
        .store_artifact(operation, "rpc-response".into(), bytes.to_vec())
        .await
        .unwrap();
    (store, engine, operation, artifact)
}

#[tokio::test]
async fn cross_language_fixture_is_the_actual_page_and_rejects_path_fields() {
    let dir = TempDir::new("artifact-page-fixture");
    let (_, engine, operation, artifact) = setup(&dir, "a中🙂b".as_bytes()).await;
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/ipc/artifact-page.json")).unwrap();
    let request: ArtifactPageRequest = serde_json::from_value(fixture["request"].clone()).unwrap();
    assert_eq!(request.operation_id, operation.0);
    assert_eq!(request.artifact_id, artifact.id);
    let page = engine
        .artifact_page(operation, artifact.id, request.offset, request.limit)
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(artifact_page_dto(page)).unwrap(),
        fixture["page"]
    );
    let mut invalid = fixture["request"].clone();
    invalid["path"] = "../../outside".into();
    assert!(serde_json::from_value::<ArtifactPageRequest>(invalid).is_err());
    let mut invalid = fixture["request"].clone();
    invalid["offset"] = (-1).into();
    assert!(serde_json::from_value::<ArtifactPageRequest>(invalid).is_err());
}

#[tokio::test]
async fn unicode_pages_reassemble_exactly_after_restart_without_changing_records() {
    let dir = TempDir::new("artifact-unicode");
    let text = "a中🙂b\n\"é𝄞终";
    let (store, engine, operation, artifact) = setup(&dir, text.as_bytes()).await;
    let before = engine.get_operation(operation).await.unwrap().unwrap();
    drop(engine);
    drop(store);
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    let mut content = String::new();
    let mut offset = 0;
    loop {
        let page = engine
            .artifact_page(operation, artifact.id, offset, 4)
            .await
            .unwrap();
        assert_eq!(page.encoding, ArtifactEncoding::Utf8);
        assert_eq!(page.offset, offset);
        assert_eq!(page.artifact, artifact);
        assert!(!page.content.is_empty());
        assert!(page.content.len() <= 4);
        content.push_str(&page.content);
        match page.next_offset {
            Some(next) => {
                assert_eq!(next, offset + page.content.len() as u64);
                offset = next;
            }
            None => break,
        }
    }
    assert_eq!(content, text);
    let after = engine.get_operation(operation).await.unwrap().unwrap();
    assert_eq!(after, before);
    assert_eq!(engine.list_operations(None, 50).await.unwrap().len(), 1);
}

#[tokio::test]
async fn binary_data_is_explicit_hex_with_source_byte_offsets_and_no_loss() {
    let dir = TempDir::new("artifact-binary");
    let bytes = [b'a', b'b', 0, 0x7f, 0xff, 0x80, 0x20];
    let (_, engine, operation, artifact) = setup(&dir, &bytes).await;
    let first = engine
        .artifact_page(operation, artifact.id, 0, 4)
        .await
        .unwrap();
    assert_eq!(first.encoding, ArtifactEncoding::Hex);
    assert_eq!(first.content, "6162007f");
    assert_eq!(first.next_offset, Some(4));
    let last = engine
        .artifact_page(operation, artifact.id, 4, 4)
        .await
        .unwrap();
    assert_eq!(last.encoding, ArtifactEncoding::Hex);
    assert_eq!(last.content, "ff8020");
    assert_eq!(last.next_offset, None);
    assert_eq!(hex::decode(first.content + &last.content).unwrap(), bytes);
}

#[tokio::test]
async fn ownership_is_checked_before_file_access_and_missing_ids_are_explicit() {
    let dir = TempDir::new("artifact-ownership");
    let (_, engine, operation, artifact) = setup(&dir, b"evidence").await;
    let another = owner(&engine, "another-owner").await;
    std::fs::remove_file(
        dir.path()
            .join(format!("artifacts/{}.bin", artifact.sha256)),
    )
    .unwrap();
    // A foreign owner cannot reach even the file-missing check.
    let foreign = engine
        .artifact_page(another, artifact.id, 0, 4)
        .await
        .unwrap_err();
    assert_eq!(foreign.code, ErrorCode::InvalidRequest);
    assert!(foreign.sources.is_empty());
    let missing = engine
        .artifact_page(operation, artifact.id + 1, 0, 4)
        .await
        .unwrap_err();
    assert_eq!(missing.code, ErrorCode::InvalidRequest);
    let unknown = engine
        .artifact_page(OperationId(9999), artifact.id, 0, 4)
        .await
        .unwrap_err();
    assert_eq!(unknown.code, ErrorCode::UnknownOperation);
    let missing_file = engine
        .artifact_page(operation, artifact.id, 0, 4)
        .await
        .unwrap_err();
    assert_eq!(missing_file.code, ErrorCode::Storage);
    assert_eq!(missing_file.detail["kind"], "corrupt");
}

#[tokio::test]
async fn bounds_and_utf8_cursors_are_rejected_instead_of_clamped_or_replaced() {
    let dir = TempDir::new("artifact-page-bounds");
    let (_, engine, operation, artifact) = setup(&dir, "a中🙂b".as_bytes()).await;
    for (op, id, offset, limit) in [
        (OperationId(0), artifact.id, 0, 4),
        (operation, -1, 0, 4),
        (operation, artifact.id, 0, 0),
        (operation, artifact.id, 0, 3),
        (operation, artifact.id, 0, 32769),
        (operation, artifact.id, 2, 4),
        (operation, artifact.id, artifact.size + 1, 4),
        (operation, artifact.id, u64::MAX, 4),
    ] {
        assert_eq!(
            engine
                .artifact_page(op, id, offset, limit)
                .await
                .unwrap_err()
                .code,
            ErrorCode::InvalidRequest
        );
    }
    let eof = engine
        .artifact_page(operation, artifact.id, artifact.size, 4)
        .await
        .unwrap();
    assert_eq!(eof.content, "");
    assert_eq!(eof.next_offset, None);
    assert_eq!(eof.encoding, ArtifactEncoding::Utf8);
}

#[tokio::test]
async fn page_size_is_bounded_and_empty_artifacts_are_valid() {
    let dir = TempDir::new("artifact-max-page");
    let (store, engine, operation, artifact) = setup(&dir, &vec![b'x'; 32772]).await;
    let first = engine
        .artifact_page(operation, artifact.id, 0, 32768)
        .await
        .unwrap();
    assert_eq!(first.content.len(), 32768);
    assert_eq!(first.next_offset, Some(32768));
    let last = engine
        .artifact_page(operation, artifact.id, 32768, 4)
        .await
        .unwrap();
    assert_eq!(last.content, "xxxx");
    assert_eq!(last.next_offset, None);
    let empty = store
        .store_artifact(operation, "rpc-response".into(), vec![])
        .await
        .unwrap();
    let page = engine
        .artifact_page(operation, empty.id, 0, 4)
        .await
        .unwrap();
    assert!(page.content.is_empty());
    assert_eq!(page.next_offset, None);
}

#[tokio::test]
async fn same_size_tampering_fails_integrity_before_returning_any_page() {
    let dir = TempDir::new("artifact-page-integrity");
    let (_, engine, operation, artifact) = setup(&dir, b"original evidence").await;
    let path = dir
        .path()
        .join(format!("artifacts/{}.bin", artifact.sha256));
    let mut tampered = b"original evidence".to_vec();
    tampered[16] = b'!';
    std::fs::write(path, tampered).unwrap();
    // The requested prefix is unchanged, but every page verifies the whole file.
    let error = engine
        .artifact_page(operation, artifact.id, 0, 4)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Storage);
    assert_eq!(error.detail["kind"], "corrupt");
}

#[tokio::test]
async fn concurrent_reads_have_two_slots_and_reject_excess_without_queuing() {
    let dir = TempDir::new("artifact-read-capacity");
    let (_, engine, operation, artifact) = setup(&dir, b"evidence").await;
    // The current-thread runtime polls all three public calls before running
    // their spawned readers, so the capacity observation is deterministic.
    let (first, second, third) = tokio::join!(
        engine.artifact_page(operation, artifact.id, 0, 4),
        engine.artifact_page(operation, artifact.id, 0, 4),
        engine.artifact_page(operation, artifact.id, 0, 4),
    );
    let results = [first, second, third];
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 2);
    let error = results
        .iter()
        .find_map(|result| result.as_ref().err())
        .unwrap();
    assert_eq!(error.code, ErrorCode::Unsupported);
    assert_eq!(error.detail["kind"], "capacity");
    assert!(
        engine
            .artifact_page(operation, artifact.id, 0, 4)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn abandoning_a_page_keeps_its_slot_until_the_reader_finishes() {
    let dir = TempDir::new("artifact-read-abandon");
    let (_, engine, operation, artifact) = setup(&dir, b"evidence").await;
    let mut abandoned = Box::pin(engine.artifact_page(operation, artifact.id, 0, 4));
    std::future::poll_fn(|context| {
        assert!(abandoned.as_mut().poll(context).is_pending());
        Poll::Ready(())
    })
    .await;
    drop(abandoned);
    // The detached reader still owns a slot, even though its caller left.
    let (first, second) = tokio::join!(
        engine.artifact_page(operation, artifact.id, 0, 4),
        engine.artifact_page(operation, artifact.id, 0, 4),
    );
    let results = [first, second];
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    let error = results
        .iter()
        .find_map(|result| result.as_ref().err())
        .unwrap();
    assert_eq!(error.detail["kind"], "capacity");
    // Both slots eventually become usable; abandoning a view does not leak one.
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let (first, second) = tokio::join!(
                engine.artifact_page(operation, artifact.id, 0, 4),
                engine.artifact_page(operation, artifact.id, 0, 4),
            );
            if first.is_ok() && second.is_ok() {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
