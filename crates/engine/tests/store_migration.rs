//! Store lifecycle: fresh install, reopen, newer-schema refusal, and the
//! single-writer lock.

mod common;

use common::*;
use engine::adapters::store::SqliteStore;
use engine::domain::operation::OperationId;
use engine::ports::records::{RecordsPort, StorageError};
use std::sync::Arc;
use std::time::Duration;

#[tokio::test]
async fn fresh_directory_installs_current_schema_and_reopens() {
    let dir = TempDir::new("store-fresh");
    {
        let store = SqliteStore::open(dir.path()).expect("first open installs the schema");
        let _ = store;
    } // connection dropped
    let _store = SqliteStore::open(dir.path()).expect("second open reuses the same schema");
}

#[tokio::test]
async fn version_one_migration_backfills_the_durable_event_tail() {
    let dir = TempDir::new("store-v1-tail");
    drop(SqliteStore::open(dir.path()).expect("install current schema"));
    {
        let conn = rusqlite::Connection::open(dir.path().join("records.db")).expect("raw open");
        conn.execute(
            "INSERT INTO operation (
                id, request_id, plan_digest, plan_snapshot, state, effect_class,
                adapter_kind, created_at, updated_at, last_event_seq
             ) VALUES (1, 'legacy', 'digest', '{}', 'succeeded', 'read', 'fake', 1, 1, 0)",
            [],
        )
        .expect("legacy operation");
        conn.execute(
            "INSERT INTO op_event (op_id, seq, at_ms, kind, detail)
             VALUES (1, 7, 1, 'state_changed', '{}')",
            [],
        )
        .expect("legacy event");
        conn.execute("ALTER TABLE operation DROP COLUMN last_event_seq", [])
            .expect("restore v1 shape");
        conn.execute(
            "UPDATE meta SET value = '1' WHERE key = 'schema_version'",
            [],
        )
        .expect("restore v1 marker");
    }

    let store = SqliteStore::open(dir.path()).expect("migrate v1");
    let record = store
        .get_record(OperationId(1))
        .await
        .expect("read")
        .expect("record");
    assert_eq!(record.last_event_seq, 7);
}

#[tokio::test]
async fn newer_schema_is_refused_never_downgraded() {
    let dir = TempDir::new("store-newer");
    {
        let store = SqliteStore::open(dir.path()).expect("open");
        drop(store);
    }
    // Simulate a future writer having upgraded the file.
    {
        let conn = rusqlite::Connection::open(dir.path().join("records.db")).expect("raw open");
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('schema_version', '99')
             ON CONFLICT(key) DO UPDATE SET value = '99'",
            [],
        )
        .expect("bump schema version");
    }
    let refusal = SqliteStore::open(dir.path());
    match refusal {
        Err(StorageError::SchemaTooNew { found, supported }) => {
            assert_eq!(found, 99);
            assert_eq!(supported, 3);
        }
        other => panic!("expected SchemaTooNew, got {other:?}"),
    }
    // The file must be untouched by the refusal: version still 99.
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).expect("raw open");
    let version: String = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )
        .expect("version row");
    assert_eq!(version, "99");
}

#[tokio::test]
async fn version_two_records_survive_the_write_lifecycle_migration() {
    let dir = TempDir::new("store-v2-writes");
    drop(SqliteStore::open(dir.path()).unwrap());
    {
        let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
        conn.execute_batch("DROP TABLE nonce_claim; UPDATE meta SET value = '2' WHERE key = 'schema_version'; INSERT INTO operation (id, request_id, plan_digest, plan_snapshot, state, effect_class, adapter_kind, created_at, updated_at, last_event_seq) VALUES (7, 'v2-read', 'digest', '{}', 'succeeded', 'read', 'fake', 1, 1, 0);").unwrap();
    }
    let store = SqliteStore::open(dir.path()).unwrap();
    let record = store.get_record(OperationId(7)).await.unwrap().unwrap();
    assert_eq!(record.request_id, "v2-read");
    assert_eq!(
        record.state,
        engine::domain::operation::OperationState::Succeeded
    );
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    let version: String = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(version, "3");
}

#[tokio::test]
async fn second_writer_on_the_same_directory_is_locked_out() {
    let dir = TempDir::new("store-locked");
    let _first = SqliteStore::open(dir.path()).expect("first writer opens");
    let second = SqliteStore::open(dir.path());
    assert!(
        matches!(second, Err(StorageError::Locked)),
        "expected Locked, got {second:?}"
    );
}

#[tokio::test]
async fn claim_and_terminal_commit_are_durable_across_reopen() {
    let dir = TempDir::new("store-durable");
    let op_id = {
        let store = Arc::new(SqliteStore::open(dir.path()).expect("open"));
        let engine = open_engine(store, config_with(4096, Duration::from_millis(200))).await;
        let record = engine
            .start_account_inspection(fake_request(
                "d1",
                success_scenario("0x1", "0x1", 0),
                engine::domain::plan::RawMethod::ChainId,
            ))
            .await
            .expect("start");
        let completed = until_terminal(&engine, record.id).await;
        engine
            .wait_for_idle()
            .await
            .expect("executor resources released before reopen");
        completed.id
    };

    // Reopen on the same directory: the record and its journal survive.
    let store = Arc::new(SqliteStore::open(dir.path()).expect("reopen"));
    let engine = open_engine(store, config_with(4096, Duration::from_millis(200))).await;
    let record = engine
        .get_operation(op_id)
        .await
        .expect("get")
        .expect("record");
    assert_eq!(
        record.state,
        engine::domain::operation::OperationState::Succeeded
    );

    // The durable claim survives too: the same request id is idempotent.
    let replay = engine
        .start_account_inspection(fake_request(
            "d1",
            success_scenario("0x1", "0x1", 0),
            engine::domain::plan::RawMethod::ChainId,
        ))
        .await
        .expect("replay");
    assert_eq!(replay.id, op_id);
}
