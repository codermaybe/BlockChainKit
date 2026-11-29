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
            assert_eq!(supported, 20);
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
    assert_eq!(version, "20");
}

#[tokio::test]
async fn version_three_migration_preserves_write_results_claims_and_nonce_ownership() {
    let dir = TempDir::new("store-v3-rpc");
    drop(SqliteStore::open(dir.path()).unwrap());
    let snapshot = serde_json::json!({ "endpoint": "https://rpc.example", "transaction": { "chain_id": "1", "nonce": "7" } });
    {
        let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
        conn.execute("INSERT INTO operation (id, request_id, plan_digest, plan_snapshot, state, effect_class, adapter_kind, result, created_at, updated_at, last_event_seq) VALUES (7, 'v3-write', 'digest', ?1, 'submitted', 'broadcast', 'json_rpc', ?2, 1, 1, 0)", rusqlite::params![snapshot.to_string(), r#"{"kind":"transaction","value":"0xhash","raw_size":0,"artifact":null}"#]).unwrap();
        conn.execute_batch("INSERT INTO request_claim (request_id, operation_id, plan_digest, created_at) VALUES ('v3-write', 7, 'digest', 1); INSERT INTO nonce_claim (chain_id, address, nonce, operation_id) VALUES ('1', 'sender', '7', 7); UPDATE meta SET value = '3' WHERE key = 'schema_version';").unwrap();
    }
    let store = SqliteStore::open(dir.path()).unwrap();
    let record = store.get_by_request_id("v3-write").await.unwrap().unwrap();
    assert_eq!(
        record.state,
        engine::domain::operation::OperationState::Submitted
    );
    assert_eq!(record.plan_snapshot, snapshot);
    assert_eq!(record.result.unwrap().value, "0xhash");
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    assert_eq!(
        conn.query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get::<_, String>(0)
        )
        .unwrap(),
        "20"
    );
    assert_eq!(conn.query_row("SELECT operation_id FROM nonce_claim WHERE chain_id = '1' AND address = 'sender' AND nonce = '7'", [], |row| row.get::<_, i64>(0)).unwrap(), 7);
}

#[tokio::test]
async fn version_four_migration_preserves_generic_rpc_results_and_installs_batch_membership() {
    let dir = TempDir::new("store-v4-batches");
    drop(SqliteStore::open(dir.path()).unwrap());
    let value = r#"{"large":184467440737095516170}"#;
    {
        let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
        conn.execute_batch(
            "DROP TABLE batch_child; UPDATE meta SET value = '4' WHERE key = 'schema_version';",
        )
        .unwrap();
        conn.execute("INSERT INTO operation (id, request_id, plan_digest, plan_snapshot, state, effect_class, adapter_kind, result, created_at, updated_at, last_event_seq) VALUES (7, 'v4-rpc', 'digest', '{}', 'succeeded', 'read', 'json_rpc', ?1, 1, 1, 0)", [serde_json::json!({"kind":"rpc_read","value":value,"raw_size":0,"artifact":null}).to_string()]).unwrap();
    }
    let store = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(
        store
            .get_record(OperationId(7))
            .await
            .unwrap()
            .unwrap()
            .result
            .unwrap()
            .value,
        value
    );
    assert!(
        store
            .batch_children(OperationId(7))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn version_five_migration_preserves_existing_batch_membership_and_child_claims() {
    use engine::domain::operation::{AdapterKind, EffectClass};
    use engine::ports::records::ClaimRequest;
    let dir = TempDir::new("store-v5-read-batch");
    let store = SqliteStore::open(dir.path()).unwrap();
    let request = |id: &str| ClaimRequest {
        now_ms: 1,
        request_id: id.into(),
        plan_digest: "digest".into(),
        plan_snapshot: serde_json::json!({"legacy":"v5"}),
        adapter_kind: AdapterKind::JsonRpc,
        effect_class: EffectClass::Broadcast,
        source_operation_id: None,
        first_entries: vec![],
    };
    let batch = store
        .claim_batch(request("v5-parent"), vec![request("child")])
        .await
        .unwrap();
    let parent = batch.parent.record.id;
    let child = batch.children[0].clone();
    drop(store);
    {
        let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
        conn.execute(
            "UPDATE meta SET value = '5' WHERE key = 'schema_version'",
            [],
        )
        .unwrap();
    }
    let store = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(store.batch_parent(child.id).await.unwrap(), Some(parent));
    assert_eq!(store.batch_children(parent).await.unwrap()[0], child);
    assert_eq!(
        store
            .get_by_request_id(&child.request_id)
            .await
            .unwrap()
            .unwrap(),
        child
    );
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

#[tokio::test]
async fn version_six_read_result_trace_and_request_claim_survive_observation_migration() {
    let dir = TempDir::new("store-v6-observation");
    let store = open_store(dir.path()).await;
    let e = open_engine(store.clone(), fast_config()).await;
    let record = e
        .start_account_inspection(fake_request(
            "v6-record",
            success_scenario("0x1", "0x1", 0),
            engine::domain::plan::RawMethod::ChainId,
        ))
        .await
        .unwrap();
    let before = until_terminal(&e, record.id).await;
    e.wait_for_idle().await.unwrap();
    let trace = e.trace_page(record.id, None, 500).await.unwrap();
    drop(e);
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    conn.execute("UPDATE meta SET value='6' WHERE key='schema_version'", [])
        .unwrap();
    drop(conn);
    let store = open_store(dir.path()).await;
    assert_eq!(store.get_record(record.id).await.unwrap().unwrap(), before);
    assert_eq!(
        store.get_by_request_id("v6-record").await.unwrap().unwrap(),
        before
    );
    assert_eq!(store.trace_page(record.id, None, 500).await.unwrap(), trace);
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    assert_eq!(
        conn.query_row(
            "SELECT value FROM meta WHERE key='schema_version'",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "20"
    );
}

#[tokio::test]
async fn version_seven_dormant_observation_and_checkpoint_survive_preparation_migration() {
    use engine::domain::{
        observation::ObservationCheckpoint,
        operation::{AdapterKind, EffectClass, OperationState, ReadKind, ReadResult},
    };
    use engine::ports::records::{ClaimRequest, RecordPatchFields};
    let dir = TempDir::new("store-v7-preparation");
    let store = open_store(dir.path()).await;
    let claimed = store
        .claim_and_create(ClaimRequest {
            now_ms: 1,
            request_id: "v7-observation".into(),
            plan_digest: "legacy-digest".into(),
            plan_snapshot: serde_json::json!({"kind":"evm_log_observation","legacy":"v7"}),
            adapter_kind: AdapterKind::JsonRpc,
            effect_class: EffectClass::Read,
            source_operation_id: None,
            first_entries: vec![],
        })
        .await
        .unwrap();
    let cp = ObservationCheckpoint {
        next_block: Some("9007199254740993".into()),
        polls_used: 7,
        ..Default::default()
    };
    let record = store
        .commit_transition(
            claimed.record.id,
            OperationState::Prepared,
            OperationState::Dormant,
            RecordPatchFields {
                result: Some(ReadResult {
                    kind: ReadKind::Observation,
                    value: serde_json::to_string(&cp).unwrap(),
                    raw_size: 0,
                    artifact: None,
                }),
                ..Default::default()
            },
            vec![],
        )
        .await
        .unwrap()
        .record;
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    conn.execute("UPDATE meta SET value='7' WHERE key='schema_version'", [])
        .unwrap();
    drop(conn);
    let store = open_store(dir.path()).await;
    assert_eq!(store.get_record(record.id).await.unwrap().unwrap(), record);
    assert_eq!(
        store
            .get_by_request_id("v7-observation")
            .await
            .unwrap()
            .unwrap(),
        record
    );
    assert!(store.nonterminal_records().await.unwrap().is_empty());
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    assert_eq!(
        conn.query_row(
            "SELECT value FROM meta WHERE key='schema_version'",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "20"
    );
}

#[tokio::test]
async fn version_eight_preserves_preparation_results_frozen_links_and_claims() {
    use engine::domain::operation::{
        AdapterKind, EffectClass, OperationState, ReadKind, ReadResult,
    };
    use engine::domain::trace::TraceKind;
    use engine::ports::records::{ClaimRequest, NewEntry, RecordPatchFields};
    use serde_json::json;
    let dir = TempDir::new("store-v8-preparation");
    let store = open_store(dir.path()).await;
    let prep = store
        .claim_and_create(ClaimRequest {
            now_ms: 1,
            request_id: "v8-preparation".into(),
            plan_digest: "prep-digest".into(),
            plan_snapshot: json!({"kind":"evm_write_preparation","endpoint":"https://rpc.example"}),
            adapter_kind: AdapterKind::JsonRpc,
            effect_class: EffectClass::Read,
            source_operation_id: None,
            first_entries: vec![],
        })
        .await
        .unwrap()
        .record;
    let write = store.claim_and_create(ClaimRequest {
        now_ms: 2, request_id: "v8-frozen".into(), plan_digest: "write-digest".into(),
        plan_snapshot: json!({"endpoint":"https://rpc.example","transaction":{"chain_id":"1","nonce":"7"}}),
        adapter_kind: AdapterKind::JsonRpc, effect_class: EffectClass::Broadcast,
        source_operation_id: Some(prep.id), first_entries: vec![],
    }).await.unwrap().record;
    store
        .commit_transition(
            prep.id,
            OperationState::Prepared,
            OperationState::Running,
            RecordPatchFields::default(),
            vec![],
        )
        .await
        .unwrap();
    let prep = store
        .commit_transition(
            prep.id,
            OperationState::Running,
            OperationState::Succeeded,
            RecordPatchFields {
                result: Some(ReadResult {
                    kind: ReadKind::WritePreparation,
                    value: json!({"operation_id":write.id,"plan_digest":write.plan_digest})
                        .to_string(),
                    raw_size: 0,
                    artifact: None,
                }),
                ..Default::default()
            },
            vec![NewEntry::new(
                3,
                TraceKind::StateChanged,
                json!({"to":"succeeded"}),
            )],
        )
        .await
        .unwrap()
        .record;
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    conn.execute("UPDATE meta SET value='8' WHERE key='schema_version'", [])
        .unwrap();
    drop(conn);
    let store = open_store(dir.path()).await;
    assert_eq!(
        store
            .get_by_request_id("v8-preparation")
            .await
            .unwrap()
            .unwrap(),
        prep
    );
    assert_eq!(
        store.get_by_request_id("v8-frozen").await.unwrap().unwrap(),
        write
    );
    assert_eq!(
        store
            .trace_page(prep.id, None, 10)
            .await
            .unwrap()
            .unwrap()
            .entries
            .len(),
        1
    );
}

#[tokio::test]
async fn version_nine_explorer_results_traces_and_claims_survive_solana_migration() {
    use engine::domain::{
        operation::{AdapterKind, EffectClass, OperationState, ReadKind, ReadResult},
        trace::TraceKind,
    };
    use engine::ports::records::{ClaimRequest, NewEntry, RecordPatchFields};
    use serde_json::json;
    let dir = TempDir::new("store-v9-explorer");
    let store = open_store(dir.path()).await;
    let record = store
        .claim_and_create(ClaimRequest {
            now_ms: 1,
            request_id: "v9-explorer".into(),
            plan_digest: "digest".into(),
            plan_snapshot: json!({"kind":"explorer_read","query":{"kind":"balance"}}),
            adapter_kind: AdapterKind::Explorer,
            effect_class: EffectClass::Read,
            source_operation_id: None,
            first_entries: vec![NewEntry::new(
                1,
                TraceKind::ApiRequest,
                json!({"source":"explorer"}),
            )],
        })
        .await
        .unwrap()
        .record;
    store
        .commit_transition(
            record.id,
            OperationState::Prepared,
            OperationState::Running,
            RecordPatchFields::default(),
            vec![],
        )
        .await
        .unwrap();
    let record = store
        .commit_transition(
            record.id,
            OperationState::Running,
            OperationState::Succeeded,
            RecordPatchFields {
                result: Some(ReadResult {
                    kind: ReadKind::Explorer,
                    value: json!({"kind":"balance","amount":"184467440737095516170"}).to_string(),
                    raw_size: 42,
                    artifact: None,
                }),
                ..Default::default()
            },
            vec![NewEntry::new(
                2,
                TraceKind::ApiResponse,
                json!({"raw_size":42}),
            )],
        )
        .await
        .unwrap()
        .record;
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    conn.execute("UPDATE meta SET value='9' WHERE key='schema_version'", [])
        .unwrap();
    drop(conn);
    let store = open_store(dir.path()).await;
    assert_eq!(
        store
            .get_by_request_id("v9-explorer")
            .await
            .unwrap()
            .unwrap(),
        record
    );
    assert_eq!(
        store
            .trace_page(record.id, None, 10)
            .await
            .unwrap()
            .unwrap()
            .entries
            .len(),
        2
    );
}

#[tokio::test]
async fn version_ten_records_and_claims_survive_diagnostic_grammar_migration() {
    let dir = TempDir::new("store-v10-diagnostic");
    drop(SqliteStore::open(dir.path()).unwrap());
    {
        let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
        conn.execute_batch("INSERT INTO operation (id,request_id,plan_digest,plan_snapshot,state,effect_class,adapter_kind,result,created_at,updated_at,last_event_seq) VALUES (7,'v10-solana','digest','{}','succeeded','read','solana','{\"kind\":\"solana\",\"value\":\"exact-public-result\",\"raw_size\":20,\"artifact\":null}',1,1,0); INSERT INTO request_claim(request_id,operation_id,plan_digest,created_at) VALUES ('v10-solana',7,'digest',1); UPDATE meta SET value='10' WHERE key='schema_version';").unwrap();
    }
    let store = SqliteStore::open(dir.path()).unwrap();
    let record = store
        .get_by_request_id("v10-solana")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(record.result.unwrap().value, "exact-public-result");
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    assert_eq!(
        conn.query_row(
            "SELECT value FROM meta WHERE key='schema_version'",
            [],
            |row| row.get::<_, String>(0)
        )
        .unwrap(),
        "20"
    );
}

#[tokio::test]
async fn version_eleven_preserves_records_artifacts_claims_and_nonce_ownership() {
    assert_recent_schema_migration(11).await;
}

#[tokio::test]
async fn version_twelve_preserves_records_artifacts_and_both_revocation_nonces() {
    assert_recent_schema_migration(12).await;
}

async fn assert_recent_schema_migration(version: u32) {
    use engine::domain::operation::{
        AdapterKind, EffectClass, OperationState, ReadKind, ReadResult,
    };
    use engine::domain::trace::TraceKind;
    use engine::ports::records::{ClaimRequest, NewEntry, NonceClaim, RecordPatchFields};
    use serde_json::json;
    let dir = TempDir::new("store-recent-schema");
    let store = open_store(dir.path()).await;
    let record = store
        .claim_and_create(ClaimRequest {
            now_ms: 1,
            request_id: "v11-record".into(),
            plan_digest: "v11-digest".into(),
            plan_snapshot: json!({"legacy":"v11","transaction":{"nonce":"7"}}),
            adapter_kind: AdapterKind::JsonRpc,
            effect_class: EffectClass::Broadcast,
            source_operation_id: None,
            first_entries: vec![],
        })
        .await
        .unwrap()
        .record;
    let bytes = b"legacy non-secret evidence";
    let artifact = store
        .store_artifact(record.id, "rpc-response".into(), bytes.to_vec())
        .await
        .unwrap();
    let record = store
        .commit_transition(
            record.id,
            OperationState::Prepared,
            OperationState::Submitted,
            RecordPatchFields {
                observed_chain_id: Some("0x1".into()),
                result: Some(ReadResult {
                    kind: ReadKind::Transaction,
                    value: "0xhash".into(),
                    raw_size: bytes.len() as u64,
                    artifact: Some(artifact.clone()),
                }),
                nonce_claim: Some(NonceClaim {
                    chain_id: 1,
                    address: "sender".into(),
                    nonce: 7,
                    count: if version == 12 { 2 } else { 1 },
                    replaces: None,
                }),
                ..Default::default()
            },
            vec![NewEntry::new(
                2,
                TraceKind::BroadcastIntent,
                json!({"hash":"0xhash","nonce":"7"}),
            )],
        )
        .await
        .unwrap()
        .record;
    let trace = store.trace_page(record.id, None, 100).await.unwrap();
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    conn.execute(
        "UPDATE meta SET value=?1 WHERE key='schema_version'",
        [version.to_string()],
    )
    .unwrap();
    drop(conn);
    let store = open_store(dir.path()).await;
    assert_eq!(store.get_record(record.id).await.unwrap().unwrap(), record);
    assert_eq!(
        store
            .get_by_request_id("v11-record")
            .await
            .unwrap()
            .unwrap(),
        record
    );
    assert_eq!(store.trace_page(record.id, None, 100).await.unwrap(), trace);
    assert_eq!(
        store
            .read_owned_artifact(record.id, artifact.id)
            .await
            .unwrap()
            .unwrap()
            .1,
        bytes
    );
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    assert_eq!(
        conn.query_row(
            "SELECT value FROM meta WHERE key='schema_version'",
            [],
            |row| row.get::<_, String>(0)
        )
        .unwrap(),
        "20"
    );
    assert_eq!(conn.query_row("SELECT operation_id FROM nonce_claim WHERE chain_id='1' AND address='sender' AND nonce='7'", [], |row| row.get::<_, i64>(0)).unwrap(), record.id.0);
    if version == 12 {
        assert_eq!(conn.query_row("SELECT operation_id FROM nonce_claim WHERE chain_id='1' AND address='sender' AND nonce='8'", [], |row| row.get::<_, i64>(0)).unwrap(), record.id.0);
    }
}

#[tokio::test]
async fn two_nonce_claims_commit_with_intent_or_roll_back_completely() {
    use engine::domain::operation::{
        AdapterKind, EffectClass, OperationState, ReadKind, ReadResult,
    };
    use engine::domain::trace::TraceKind;
    use engine::ports::records::{ClaimRequest, NewEntry, NonceClaim, RecordPatchFields};
    use serde_json::json;
    let dir = TempDir::new("store-two-nonces");
    let store = open_store(dir.path()).await;
    let claim_request = |id: &str| ClaimRequest {
        now_ms: 1,
        request_id: id.into(),
        plan_digest: format!("digest-{id}"),
        plan_snapshot: json!({"test":id}),
        adapter_kind: AdapterKind::JsonRpc,
        effect_class: EffectClass::Broadcast,
        source_operation_id: None,
        first_entries: vec![],
    };
    let fields = |nonce, count| RecordPatchFields {
        nonce_claim: Some(NonceClaim {
            chain_id: 1,
            address: "sender".into(),
            nonce,
            count,
            replaces: None,
        }),
        result: Some(ReadResult {
            kind: ReadKind::Transaction,
            value: "known-hash".into(),
            raw_size: 0,
            artifact: None,
        }),
        ..Default::default()
    };
    let intent = || {
        vec![NewEntry::new(
            2,
            TraceKind::BroadcastIntent,
            json!({"hash":"known-hash"}),
        )]
    };
    let existing = store
        .claim_and_create(claim_request("existing"))
        .await
        .unwrap()
        .record;
    store
        .commit_transition(
            existing.id,
            OperationState::Prepared,
            OperationState::Broadcasting,
            fields(8, 1),
            intent(),
        )
        .await
        .unwrap();
    let candidate = store
        .claim_and_create(claim_request("candidate"))
        .await
        .unwrap()
        .record;
    // The first insert (7) succeeds; the second (8) conflicts. No partial
    // nonce, result, event, or state may survive the failed transaction.
    assert_eq!(
        store
            .commit_transition(
                candidate.id,
                OperationState::Prepared,
                OperationState::Broadcasting,
                fields(7, 2),
                intent()
            )
            .await
            .unwrap_err(),
        StorageError::NonceConflict
    );
    assert_eq!(
        store.get_record(candidate.id).await.unwrap().unwrap(),
        candidate
    );
    assert!(
        store
            .trace_page(candidate.id, None, 100)
            .await
            .unwrap()
            .unwrap()
            .entries
            .is_empty()
    );
    let recovered = store
        .claim_and_create(claim_request("recovered"))
        .await
        .unwrap()
        .record;
    assert!(
        store
            .commit_transition(
                recovered.id,
                OperationState::Prepared,
                OperationState::Broadcasting,
                fields(7, 1),
                intent()
            )
            .await
            .unwrap()
            .applied
    );
    // A successful pair reserves both nonces and remains durable on reopen.
    let pair = store
        .claim_and_create(claim_request("pair"))
        .await
        .unwrap()
        .record;
    let committed = store
        .commit_transition(
            pair.id,
            OperationState::Prepared,
            OperationState::Broadcasting,
            fields(10, 2),
            intent(),
        )
        .await
        .unwrap();
    assert!(committed.applied);
    assert_eq!(
        committed.record.result.as_ref().unwrap().value,
        "known-hash"
    );
    assert_eq!(
        store
            .trace_page(pair.id, None, 100)
            .await
            .unwrap()
            .unwrap()
            .entries
            .len(),
        1
    );
    // Repeated CAS cannot append a second intent or acquire another range.
    assert!(
        !store
            .commit_transition(
                pair.id,
                OperationState::Prepared,
                OperationState::Broadcasting,
                fields(12, 2),
                intent()
            )
            .await
            .unwrap()
            .applied
    );
    drop(store);
    let store = open_store(dir.path()).await;
    assert_eq!(
        store.get_record(pair.id).await.unwrap().unwrap(),
        committed.record
    );
    for nonce in [10, 11] {
        let conflicting = store
            .claim_and_create(claim_request(&format!("conflict-{nonce}")))
            .await
            .unwrap()
            .record;
        assert_eq!(
            store
                .commit_transition(
                    conflicting.id,
                    OperationState::Prepared,
                    OperationState::Broadcasting,
                    fields(nonce, 1),
                    intent()
                )
                .await
                .unwrap_err(),
            StorageError::NonceConflict
        );
    }
    let untouched = store
        .claim_and_create(claim_request("cas-untouched"))
        .await
        .unwrap()
        .record;
    assert!(
        store
            .commit_transition(
                untouched.id,
                OperationState::Prepared,
                OperationState::Broadcasting,
                fields(12, 2),
                intent()
            )
            .await
            .unwrap()
            .applied
    );
}

#[tokio::test]
async fn invalid_nonce_claim_count_and_overflow_leave_no_partial_claim() {
    use engine::domain::operation::{AdapterKind, EffectClass, OperationState};
    use engine::ports::records::{ClaimRequest, NonceClaim, RecordPatchFields};
    use serde_json::json;
    let dir = TempDir::new("store-nonce-bounds");
    let store = open_store(dir.path()).await;
    let request = |id: &str| ClaimRequest {
        now_ms: 1,
        request_id: id.into(),
        plan_digest: id.into(),
        plan_snapshot: json!({}),
        adapter_kind: AdapterKind::JsonRpc,
        effect_class: EffectClass::Broadcast,
        source_operation_id: None,
        first_entries: vec![],
    };
    for (nonce, count) in [(1, 0), (1, 3), (u64::MAX, 2)] {
        let record = store
            .claim_and_create(request(&format!("invalid-{nonce}-{count}")))
            .await
            .unwrap()
            .record;
        let result = store
            .commit_transition(
                record.id,
                OperationState::Prepared,
                OperationState::Broadcasting,
                RecordPatchFields {
                    nonce_claim: Some(NonceClaim {
                        chain_id: 1,
                        address: "sender".into(),
                        nonce,
                        count,
                        replaces: None,
                    }),
                    ..Default::default()
                },
                vec![],
            )
            .await;
        assert!(matches!(result, Err(StorageError::InvalidData { .. })));
        assert_eq!(store.get_record(record.id).await.unwrap().unwrap(), record);
    }
    let record = store
        .claim_and_create(request("max-single"))
        .await
        .unwrap()
        .record;
    assert!(
        store
            .commit_transition(
                record.id,
                OperationState::Prepared,
                OperationState::Broadcasting,
                RecordPatchFields {
                    nonce_claim: Some(NonceClaim {
                        chain_id: 1,
                        address: "sender".into(),
                        nonce: u64::MAX,
                        count: 1,
                        replaces: None,
                    }),
                    ..Default::default()
                },
                vec![]
            )
            .await
            .unwrap()
            .applied
    );
}

#[tokio::test]
async fn version_fifteen_migration_preserves_records_and_accepts_console_effect_labels() {
    assert_recent_schema_migration(15).await;
    let dir = TempDir::new("store-console-effects");
    drop(SqliteStore::open(dir.path()).unwrap());
    {
        let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
        conn.execute_batch("UPDATE meta SET value='15' WHERE key='schema_version'; INSERT INTO operation (id,request_id,plan_digest,plan_snapshot,state,effect_class,adapter_kind,created_at,updated_at,last_event_seq) VALUES (1,'admin','a','{}','succeeded','node_administration','json_rpc',1,1,0),(2,'unknown','b','{}','indeterminate','unknown','json_rpc',1,1,0);").unwrap();
    }
    let store = SqliteStore::open(dir.path()).unwrap();
    assert_eq!(
        store
            .get_record(OperationId(1))
            .await
            .unwrap()
            .unwrap()
            .effect_class,
        engine::domain::operation::EffectClass::NodeAdministration
    );
    assert_eq!(
        store
            .get_record(OperationId(2))
            .await
            .unwrap()
            .unwrap()
            .effect_class,
        engine::domain::operation::EffectClass::Unknown
    );
}

#[tokio::test]
async fn version_sixteen_preserves_records_artifacts_claims_and_nonce_ownership() {
    assert_recent_schema_migration(16).await;
}

#[tokio::test]
async fn version_seventeen_preserves_records_and_roundtrips_local_signature_results() {
    use engine::domain::operation::{
        AdapterKind, EffectClass, OperationState, ReadKind, ReadResult,
    };
    use engine::ports::records::{ClaimRequest, RecordPatchFields};
    use serde_json::json;

    assert_recent_schema_migration(17).await;
    let dir = TempDir::new("store-signature-grammar");
    let store = open_store(dir.path()).await;
    let prepared = store
        .claim_and_create(ClaimRequest {
            now_ms: 1,
            request_id: "local-signature".into(),
            plan_digest: "frozen-message".into(),
            plan_snapshot: json!({"kind":"evm_message_signature","message":"public message"}),
            adapter_kind: AdapterKind::Local,
            effect_class: EffectClass::Sign,
            source_operation_id: None,
            first_entries: vec![],
        })
        .await
        .unwrap()
        .record;
    store
        .commit_transition(
            prepared.id,
            OperationState::Prepared,
            OperationState::Running,
            RecordPatchFields::default(),
            vec![],
        )
        .await
        .unwrap();
    let completed = store
        .commit_transition(
            prepared.id,
            OperationState::Running,
            OperationState::Succeeded,
            RecordPatchFields {
                result: Some(ReadResult {
                    kind: ReadKind::Signature,
                    value: "public signature evidence".into(),
                    raw_size: 25,
                    artifact: None,
                }),
                ..Default::default()
            },
            vec![],
        )
        .await
        .unwrap()
        .record;
    drop(store);
    let reopened = open_store(dir.path()).await;
    assert_eq!(
        reopened.get_record(completed.id).await.unwrap(),
        Some(completed)
    );
}

#[tokio::test]
async fn version_eighteen_preserves_signed_evidence_and_accepts_rescue_results() {
    use engine::adapters::{
        credentials::SessionCredentialVault, factory::DefaultChainFactory,
        transactions::EvmTransactions,
    };
    use engine::domain::{
        operation::{AdapterKind, EffectClass, OperationState, ReadKind, ReadResult},
        plan::{Address, InspectionMethod, PreparedPlan, digest_hex},
        signatures::{
            ExecuteSignatureRequest, MessageEncoding, MessageIntent, PrepareSignatureRequest,
            RecoverSignatureRequest, SignatureOutput, SignaturePlan,
        },
        transaction_rescue::{RescueQuery, TransactionRescue},
    };
    use engine::engine::Engine;
    use engine::ports::records::{ClaimRequest, RecordPatchFields};

    assert_recent_schema_migration(18).await;
    let dir = TempDir::new("store-v18-signature-rescue");
    let store = open_store(dir.path()).await;
    let config = fast_config();
    let engine = Engine::open_with_transactions(
        store.clone(),
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(128, 16384)),
        Some(Arc::new(EvmTransactions::new(
            config.read_timeout,
            config.max_response_bytes,
        ))),
        config,
    )
    .await
    .unwrap();
    let signer = alloy_signer_local::PrivateKeySigner::random();
    let identity = engine
        .import_session_identity(format!("{:x}", signer.to_bytes()))
        .await
        .unwrap();
    let intent = MessageIntent::Personal {
        encoding: MessageEncoding::Utf8,
        message: "Public v18 migration evidence".into(),
    };
    let signature_request_id = uuid::Uuid::new_v4().to_string();
    let prepared = engine
        .prepare_message_signature(PrepareSignatureRequest {
            request_id: signature_request_id.clone(),
            identity_ref: identity.reference,
            intent: intent.clone(),
        })
        .await
        .unwrap();
    let signed = engine
        .execute_message_signature(ExecuteSignatureRequest {
            operation_id: prepared.id.0,
            plan_digest: prepared.plan_digest,
            confirmed: true,
        })
        .await
        .unwrap();
    let trace = store.trace_page(signed.id, None, 200).await.unwrap();
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    let stored = |conn: &rusqlite::Connection| {
        conn.query_row(
            "SELECT plan_snapshot, plan_digest, result FROM operation WHERE id=?1",
            [signed.id.0],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .unwrap()
    };
    let before = stored(&conn);
    conn.execute("UPDATE meta SET value='18' WHERE key='schema_version'", [])
        .unwrap();
    drop(conn);

    let store = open_store(dir.path()).await;
    let loaded = store.get_record(signed.id).await.unwrap().unwrap();
    assert_eq!(loaded, signed);
    assert_eq!(store.trace_page(signed.id, None, 200).await.unwrap(), trace);
    assert_eq!(
        store
            .get_by_request_id(&signature_request_id)
            .await
            .unwrap(),
        Some(signed.clone())
    );
    let plan: SignaturePlan = serde_json::from_value(loaded.plan_snapshot).unwrap();
    assert_eq!(
        digest_hex(&serde_json::to_value(&plan).unwrap().to_string()),
        signed.plan_digest
    );
    let output: SignatureOutput = serde_json::from_str(&loaded.result.unwrap().value).unwrap();
    let recovered =
        engine::interface::signatures::recover_message_signer(RecoverSignatureRequest {
            intent,
            signature: output.canonical_signature,
            expected_address: Some(identity.address.clone()),
        })
        .unwrap();
    assert_eq!(recovered.matches_expected, Some(true));
    assert_eq!(recovered.preview.signing_digest, output.signing_digest);

    // Rescue did not exist in v18. A migrated store admits the new read grammar
    // while retaining every byte of the previously signed evidence above.
    let address = Address::parse(&identity.address)
        .unwrap()
        .as_str()
        .to_string();
    let plan = PreparedPlan {
        batch_request_id: None,
        adapter_kind: AdapterKind::JsonRpc,
        endpoint: "https://rpc.example".into(),
        method: InspectionMethod::TransactionRescue {
            query: RescueQuery::Pool {
                address: address.clone(),
            },
            source: None,
        },
        expected_network: Some("0x1".into()),
    };
    let rescue = store
        .claim_and_create(ClaimRequest {
            now_ms: 1,
            request_id: "after-v18-rescue".into(),
            plan_digest: digest_hex(&plan.canonical_json().unwrap()),
            plan_snapshot: serde_json::to_value(plan).unwrap(),
            adapter_kind: AdapterKind::JsonRpc,
            effect_class: EffectClass::Read,
            source_operation_id: None,
            first_entries: vec![],
        })
        .await
        .unwrap()
        .record;
    let result = TransactionRescue::Pool {
        address,
        transactions: Vec::new(),
        latest_nonce: "0".into(),
        pending_nonce: "0".into(),
        truncated: false,
        observed_at_ms: 1,
    };
    let rescue = store
        .commit_transition(
            rescue.id,
            OperationState::Prepared,
            OperationState::Succeeded,
            RecordPatchFields {
                observed_chain_id: Some("0x1".into()),
                result: Some(ReadResult {
                    kind: ReadKind::TransactionRescue,
                    value: serde_json::to_string(&result).unwrap(),
                    raw_size: 0,
                    artifact: None,
                }),
                ..Default::default()
            },
            vec![],
        )
        .await
        .unwrap()
        .record;
    drop(store);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    assert_eq!(stored(&conn), before);
    assert_eq!(
        conn.query_row(
            "SELECT value FROM meta WHERE key='schema_version'",
            [],
            |row| row.get::<_, String>(0)
        )
        .unwrap(),
        "20"
    );
    drop(conn);
    let store = open_store(dir.path()).await;
    assert_eq!(
        store.get_record(rescue.id).await.unwrap(),
        Some(rescue.clone())
    );
    assert_eq!(
        engine::interface::operation_dto(&rescue)
            .result
            .unwrap()
            .transaction_rescue,
        Some(result)
    );
}
