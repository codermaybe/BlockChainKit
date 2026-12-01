//! Public directory flows use synthetic files only: no builds or RPC.
mod common;

use common::*;
use engine::{
    adapters::{
        abi_files::LocalAbiFiles, credentials::SessionCredentialVault,
        factory::DefaultChainFactory, store::SqliteStore,
    },
    domain::{
        abi_directory::*,
        connection::{BindConnectionCredentialRequest, ConnectionFamily, ConnectionProfile},
        error::{ErrorCode, StructuredError},
    },
    engine::{Engine, EngineConfig, ExternalServices},
    ports::abi_files::AbiFilesPort,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

const ABI: &str = r#"[{"type":"function","name":"balanceOf","inputs":[{"name":"account","type":"address"}],"outputs":[{"name":"balance","type":"uint256"}],"stateMutability":"view"}]"#;
fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}
fn artifact() -> String {
    json!({"contractName":"Token","sourceName":"src/Token.sol","abi":serde_json::from_str::<Value>(ABI).unwrap(),"bytecode":"0x00"}).to_string()
}
fn scan(root: &Path) -> ScanAbiDirectoryRequest {
    ScanAbiDirectoryRequest {
        root: root.to_str().unwrap().into(),
    }
}
fn selection(scan: &AbiDirectoryScan, index: usize) -> ReadDirectoryAbiRequest {
    ReadDirectoryAbiRequest {
        scan_id: scan.scan_id.clone(),
        relative_path: scan.entries[index].relative_path.clone(),
        expected_file_digest: scan.entries[index].file_digest.clone(),
    }
}
async fn open_directory(store: Arc<SqliteStore>, files: Arc<dyn AbiFilesPort>) -> Arc<Engine> {
    Engine::open_with_services(
        store,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(128, 16384)),
        ExternalServices {
            abi_files: Some(files),
            ..ExternalServices::default()
        },
        EngineConfig::prototype(),
    )
    .await
    .unwrap()
}
async fn local(root: &Path) -> Arc<Engine> {
    open_directory(open_store(root).await, Arc::new(LocalAbiFiles)).await
}
fn kind(error: &StructuredError) -> &str {
    error.detail["kind"].as_str().unwrap()
}

#[tokio::test]
async fn scans_the_selected_root_and_nested_layouts_without_merging_or_selecting_names() {
    let data = TempDir::new("abi-root-data");
    let files = TempDir::new("abi-root-files");
    write(files.path(), "Token.json", ABI);
    write(files.path(), "compiled/Token.json", &artifact());
    write(files.path(), "out/Token.sol/Token.json", ABI);
    write(files.path(), "artifacts/contracts/Token.json", &artifact());
    write(files.path(), "build-info/ignored.json", ABI);
    write(files.path(), "node_modules/ignored.json", ABI);
    write(files.path(), "cache/ignored.json", ABI);
    write(files.path(), "invalid.json", "{broken");
    write(files.path(), "no-abi.json", r#"{"bytecode":"0x00"}"#);
    write(
        files.path(),
        "hardhat.config.js",
        "throw new Error('must never execute')",
    );
    let engine = local(data.path()).await;
    let result = engine.scan_abi_directory(scan(files.path())).await.unwrap();
    assert_eq!(
        result
            .entries
            .iter()
            .map(|entry| entry.relative_path.as_str())
            .collect::<Vec<_>>(),
        [
            "Token.json",
            "artifacts/contracts/Token.json",
            "compiled/Token.json",
            "out/Token.sol/Token.json"
        ]
    );
    assert!(
        result
            .entries
            .iter()
            .all(|entry| entry.contract_name == "Token")
    );
    assert_eq!(result.skipped.invalid, 1);
    assert_eq!(result.skipped.non_abi, 1);
    assert_eq!(result.skipped.ignored, 4);
    assert!(uuid::Uuid::parse_str(&result.scan_id).is_ok());
    let metadata = serde_json::to_value(&result).unwrap();
    assert!(metadata.get("abi").is_none());
    for entry in metadata["entries"].as_array().unwrap() {
        assert!(entry.get("abi").is_none());
        assert!(entry.get("inputs").is_none());
        assert!(entry.get("outputs").is_none());
        assert_eq!(
            entry["selectors"],
            json!([{"selector":"0x70a08231","signature":"balanceOf(address)"}])
        );
    }
    let document = engine
        .read_directory_abi(selection(&result, 1))
        .await
        .unwrap();
    assert!(document.abi.contains("balanceOf"));
    assert!(!document.abi.contains("bytecode"));
    let source = document.source.unwrap();
    assert_eq!(source.root, result.root);
    assert_eq!(source.relative_path, result.entries[1].relative_path);
    assert_eq!(source.source_name.as_deref(), Some("src/Token.sol"));
    assert!(engine.list_operations(None, 10).await.unwrap().is_empty());
    drop(engine); // Release the store's intentional exclusive SQLite lock.
    let conn = rusqlite::Connection::open(data.path().join("records.db")).unwrap();
    for table in ["abi_project", "contract_target"] {
        let count: u32 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
    }
}

#[tokio::test]
async fn changed_files_wrong_selections_refresh_replacement_and_restart_are_explicit() {
    let data = TempDir::new("abi-stale-data");
    let first = TempDir::new("abi-stale-first");
    let second = TempDir::new("abi-stale-second");
    write(first.path(), "Token.json", ABI);
    write(second.path(), "Other.json", ABI);
    let engine = local(data.path()).await;
    let initial = engine.scan_abi_directory(scan(first.path())).await.unwrap();
    let mut wrong = selection(&initial, 0);
    wrong.relative_path = "absent.json".into();
    assert_eq!(
        kind(&engine.read_directory_abi(wrong).await.unwrap_err()),
        "not_found"
    );
    let mut wrong = selection(&initial, 0);
    wrong.expected_file_digest = "0".repeat(64);
    assert_eq!(
        kind(&engine.read_directory_abi(wrong).await.unwrap_err()),
        "stale"
    );
    write(first.path(), "Token.json", "{broken");
    assert_eq!(
        kind(
            &engine
                .read_directory_abi(selection(&initial, 0))
                .await
                .unwrap_err()
        ),
        "stale"
    );
    write(
        first.path(),
        "Token.json",
        &ABI.replace("balanceOf", "allowance"),
    );
    let refreshed = engine.scan_abi_directory(scan(first.path())).await.unwrap();
    assert_ne!(initial.scan_id, refreshed.scan_id);
    assert_ne!(initial.revision, refreshed.revision);
    assert_eq!(
        kind(
            &engine
                .read_directory_abi(selection(&initial, 0))
                .await
                .unwrap_err()
        ),
        "stale"
    );
    let replacement = engine
        .scan_abi_directory(scan(second.path()))
        .await
        .unwrap();
    assert_eq!(
        kind(
            &engine
                .read_directory_abi(selection(&refreshed, 0))
                .await
                .unwrap_err()
        ),
        "stale"
    );
    assert!(
        engine
            .read_directory_abi(selection(&replacement, 0))
            .await
            .is_ok()
    );
    drop(engine);
    let reopened = local(data.path()).await;
    assert_eq!(
        kind(
            &reopened
                .read_directory_abi(selection(&replacement, 0))
                .await
                .unwrap_err()
        ),
        "stale"
    );
    assert!(first.path().join("Token.json").exists());
    assert!(second.path().join("Other.json").exists());
}

#[tokio::test]
async fn empty_or_failed_replacement_invalidates_previous_snapshot_and_reports_skips() {
    let data = TempDir::new("abi-failed-data");
    let files = TempDir::new("abi-failed-files");
    let empty = TempDir::new("abi-failed-empty");
    write(files.path(), "Token.json", ABI);
    write(empty.path(), "broken.json", "{");
    write(empty.path(), "plain.json", "{}");
    let engine = local(data.path()).await;
    let old = engine.scan_abi_directory(scan(files.path())).await.unwrap();
    let error = engine
        .scan_abi_directory(scan(empty.path()))
        .await
        .unwrap_err();
    assert_eq!(kind(&error), "no_abi_files");
    assert_eq!(error.detail["skipped"]["invalid"], 1);
    assert_eq!(error.detail["skipped"]["non_abi"], 1);
    assert_eq!(
        kind(
            &engine
                .read_directory_abi(selection(&old, 0))
                .await
                .unwrap_err()
        ),
        "stale"
    );
    assert!(
        engine
            .scan_abi_directory(ScanAbiDirectoryRequest {
                root: "relative".into()
            })
            .await
            .is_err()
    );
}

#[tokio::test]
async fn single_file_reads_and_directory_reads_enforce_paths_sizes_depth_and_deadlines() {
    let data = TempDir::new("abi-limits-data");
    let files = TempDir::new("abi-limits-files");
    write(files.path(), "compiled/Token.json", &artifact());
    let oversized = fs::File::create(files.path().join("huge.json")).unwrap();
    oversized.set_len(8 * 1024 * 1024 + 1).unwrap();
    let engine = local(data.path()).await;
    let result = engine.scan_abi_directory(scan(files.path())).await.unwrap();
    assert_eq!(result.skipped.oversized, 1);
    let file_request = |name: &str| ReadAbiFileRequest {
        path: files.path().join(name).to_str().unwrap().into(),
    };
    let document = engine
        .read_abi_file(file_request("compiled/Token.json"))
        .await
        .unwrap();
    assert_eq!(document.source.unwrap().relative_path, "Token.json");
    assert_eq!(
        kind(
            &engine
                .read_abi_file(file_request("huge.json"))
                .await
                .unwrap_err()
        ),
        "oversized"
    );
    write(files.path(), "invalid.json", "{broken");
    assert_eq!(
        kind(
            &engine
                .read_abi_file(file_request("invalid.json"))
                .await
                .unwrap_err()
        ),
        "invalid_json"
    );
    write(
        files.path(),
        "invalid-abi.json",
        r#"{"abi":[{"type":"function","name":"bad","inputs":[{"name":"a","type":"uint7"}],"outputs":[]}]}"#,
    );
    assert_eq!(
        kind(
            &engine
                .read_abi_file(file_request("invalid-abi.json"))
                .await
                .unwrap_err()
        ),
        "invalid_abi"
    );
    for path in [
        "../outside.json",
        "/tmp/outside.json",
        "compiled/../compiled/Token.json",
    ] {
        let mut entry = result.entries[0].clone();
        entry.relative_path = path.into();
        assert_eq!(
            kind(
                &LocalAbiFiles
                    .read_directory_entry(
                        &result.root,
                        &entry,
                        Instant::now() + Duration::from_secs(5)
                    )
                    .unwrap_err()
            ),
            "path"
        );
    }
    write(files.path(), "a/b/c/d/e/f/g/h/i/Token.json", ABI);
    assert_eq!(
        kind(
            &engine
                .scan_abi_directory(scan(files.path()))
                .await
                .unwrap_err()
        ),
        "capacity"
    );
    assert_eq!(
        kind(
            &engine
                .read_directory_abi(selection(&result, 0))
                .await
                .unwrap_err()
        ),
        "stale"
    );
    assert_eq!(
        LocalAbiFiles
            .scan(scan(files.path()), Instant::now() - Duration::from_secs(1))
            .unwrap_err()
            .code,
        ErrorCode::RequestTimeout
    );
}

#[cfg(unix)]
#[tokio::test]
async fn symlink_entries_and_replaced_roots_cannot_escape_the_selected_directory() {
    use std::os::unix::fs::symlink;
    let data = TempDir::new("abi-links-data");
    let files = TempDir::new("abi-links-files");
    let outside = TempDir::new("abi-links-outside");
    write(files.path(), "selected/Token.json", ABI);
    write(outside.path(), "Token.json", ABI);
    let selected = files.path().join("selected");
    symlink(outside.path(), selected.join("external")).unwrap();
    symlink(
        outside.path().join("Token.json"),
        selected.join("link.json"),
    )
    .unwrap();
    let engine = local(data.path()).await;
    let result = engine.scan_abi_directory(scan(&selected)).await.unwrap();
    assert_eq!(result.entries.len(), 1);
    assert_eq!(result.skipped.symlinks, 2);
    assert_eq!(
        kind(
            &engine
                .read_abi_file(ReadAbiFileRequest {
                    path: selected.join("link.json").to_str().unwrap().into()
                })
                .await
                .unwrap_err()
        ),
        "symlink"
    );
    fs::rename(&selected, files.path().join("old")).unwrap();
    symlink(outside.path(), &selected).unwrap();
    assert_eq!(
        kind(
            &engine
                .read_directory_abi(selection(&result, 0))
                .await
                .unwrap_err()
        ),
        "stale"
    );
}

#[tokio::test]
async fn credentials_cannot_escape_through_scan_metadata_or_abi_contents() {
    let data = TempDir::new("abi-secret-data");
    let files = TempDir::new("abi-secret-files");
    let engine = local(data.path()).await;
    let secret = "SYNTHETIC_RPC_SECRET_98";
    engine
        .bind_connection_credential(BindConnectionCredentialRequest {
            profile: ConnectionProfile {
                family: ConnectionFamily::EvmRpc,
                endpoint: "https://rpc.example/v3/{credential}".into(),
            },
            credential: secret.into(),
        })
        .await
        .unwrap();
    for echo in [
        secret.to_owned(),
        hex::encode(secret),
        bs58::encode(secret).into_string(),
    ] {
        write(
            files.path(),
            "Token.json",
            &artifact().replace("Token", &echo),
        );
        let error = engine
            .scan_abi_directory(scan(files.path()))
            .await
            .unwrap_err();
        assert!(!serde_json::to_string(&error).unwrap().contains(secret));
    }
    write(files.path(), "Token.json", &ABI.replace("account", secret));
    let result = engine.scan_abi_directory(scan(files.path())).await.unwrap();
    let error = engine
        .read_directory_abi(selection(&result, 0))
        .await
        .unwrap_err();
    assert!(!serde_json::to_string(&error).unwrap().contains(secret));
    assert!(
        engine
            .read_abi_file(ReadAbiFileRequest {
                path: files.path().join("Token.json").to_str().unwrap().into()
            })
            .await
            .is_err()
    );
    drop(engine);
    for file in fs::read_dir(data.path()).unwrap() {
        let path = file.unwrap().path();
        if path.is_file() {
            let bytes = fs::read(path).unwrap();
            let contents = String::from_utf8_lossy(&bytes);
            assert!(!contents.contains(secret));
            assert!(!contents.contains(&hex::encode(secret)));
        }
    }
}

fn round_trip<T: DeserializeOwned + Serialize>(value: &Value) {
    let parsed: T = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), *value);
}
#[test]
fn shared_fixture_matches_directory_dtos_and_rejects_retired_project_fields() {
    let fixture: Value = serde_json::from_str(
        &fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/ipc/abi-directory.json"
        ))
        .unwrap(),
    )
    .unwrap();
    round_trip::<ScanAbiDirectoryRequest>(&fixture["scan_request"]);
    round_trip::<AbiDirectoryScan>(&fixture["scan_response"]);
    round_trip::<ReadDirectoryAbiRequest>(&fixture["read_request"]);
    round_trip::<AbiDocument>(&fixture["document_response"]);
    assert!(
        serde_json::from_value::<ScanAbiDirectoryRequest>(
            json!({"root":"/tmp","artifacts_dir":"out"})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<ReadDirectoryAbiRequest>(
            json!({"project_id":"old","relative_path":"Token.json","expected_file_digest":"0"})
        )
        .is_err()
    );
}

#[tokio::test]
async fn schema_thirteen_and_fourteen_reopen_without_changing_legacy_rows_or_operations() {
    for version in ["13", "14"] {
        let data = TempDir::new("abi-schema-data");
        let files = TempDir::new("abi-schema-files");
        write(files.path(), "Token.json", ABI);
        drop(SqliteStore::open(data.path()).unwrap());
        let snapshot = r#"{"id":"legacy","abi":"[]","source":{"project_id":"legacy","project_root":"/previous/location"}}"#;
        let current_version: String;
        {
            let conn = rusqlite::Connection::open(data.path().join("records.db")).unwrap();
            current_version = conn
                .query_row(
                    "SELECT value FROM meta WHERE key='schema_version'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            conn.execute(
                "UPDATE meta SET value=?1 WHERE key='schema_version'",
                [version],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO abi_project VALUES ('legacy','old-summary',?1)",
                [snapshot],
            )
            .unwrap();
            conn.execute("INSERT INTO contract_target VALUES ('legacy','0x1','old-fingerprint','old-summary',?1)", [snapshot]).unwrap();
            conn.execute_batch("INSERT INTO operation (id,request_id,plan_digest,plan_snapshot,state,effect_class,adapter_kind,created_at,updated_at,last_event_seq) VALUES (1,'retained-operation','retained-digest','{}','succeeded','read','fake',1,1,0);").unwrap();
        }
        let engine = local(data.path()).await;
        let record = engine
            .get_operation(engine::domain::operation::OperationId(1))
            .await
            .unwrap()
            .unwrap();
        let result = engine.scan_abi_directory(scan(files.path())).await.unwrap();
        engine
            .read_directory_abi(selection(&result, 0))
            .await
            .unwrap();
        assert_eq!(
            engine.get_operation(record.id).await.unwrap().unwrap(),
            record
        );
        drop(engine);
        let conn = rusqlite::Connection::open(data.path().join("records.db")).unwrap();
        let saved_version: String = conn
            .query_row(
                "SELECT value FROM meta WHERE key='schema_version'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(saved_version, current_version);
        for query in [
            "SELECT index_json FROM abi_project WHERE id='legacy'",
            "SELECT snapshot_json FROM contract_target WHERE id='legacy'",
        ] {
            let saved: String = conn.query_row(query, [], |row| row.get(0)).unwrap();
            assert_eq!(saved, snapshot);
        }
    }
}

#[derive(Default)]
struct Gate {
    released: Mutex<bool>,
    changed: Condvar,
}
impl Gate {
    fn wait(&self) {
        let mut released = self.released.lock().unwrap();
        while !*released {
            released = self.changed.wait(released).unwrap();
        }
    }
    fn release(&self) {
        *self.released.lock().unwrap() = true;
        self.changed.notify_all();
    }
}
struct ReleaseOnDrop(Arc<Gate>);
impl Drop for ReleaseOnDrop {
    fn drop(&mut self) {
        self.0.release();
    }
}
struct PausedFiles {
    root: String,
    block_reads: bool,
    entered: tokio::sync::mpsc::UnboundedSender<()>,
    exited: tokio::sync::mpsc::UnboundedSender<()>,
    gate: Arc<Gate>,
}
impl PausedFiles {
    fn pause(&self) {
        self.entered.send(()).unwrap();
        self.gate.wait();
        self.exited.send(()).unwrap();
    }
}
impl AbiFilesPort for PausedFiles {
    fn scan(
        &self,
        request: ScanAbiDirectoryRequest,
        deadline: Instant,
    ) -> Result<AbiDirectoryIndex, StructuredError> {
        let result = LocalAbiFiles.scan(request.clone(), deadline)?;
        if !self.block_reads && request.root == self.root {
            self.pause();
        }
        Ok(result)
    }
    fn read_directory_entry(
        &self,
        root: &str,
        entry: &AbiEntry,
        deadline: Instant,
    ) -> Result<AbiDocument, StructuredError> {
        let result = LocalAbiFiles.read_directory_entry(root, entry, deadline)?;
        if self.block_reads && root == self.root {
            self.pause();
        }
        Ok(result)
    }
    fn read_file(
        &self,
        request: ReadAbiFileRequest,
        deadline: Instant,
    ) -> Result<AbiDocument, StructuredError> {
        LocalAbiFiles.read_file(request, deadline)
    }
}

#[tokio::test]
async fn a_late_scan_cannot_replace_the_newly_selected_directory() {
    let data = TempDir::new("abi-race-data");
    let old = TempDir::new("abi-race-old");
    let new = TempDir::new("abi-race-new");
    write(old.path(), "Old.json", ABI);
    write(new.path(), "New.json", ABI);
    let gate = Arc::new(Gate::default());
    let _release = ReleaseOnDrop(gate.clone());
    let (entered, mut entering) = tokio::sync::mpsc::unbounded_channel();
    let (exited, _exiting) = tokio::sync::mpsc::unbounded_channel();
    let engine = open_directory(
        open_store(data.path()).await,
        Arc::new(PausedFiles {
            root: old.path().to_str().unwrap().into(),
            block_reads: false,
            entered,
            exited,
            gate: gate.clone(),
        }),
    )
    .await;
    let job_engine = engine.clone();
    let old_request = scan(old.path());
    let job = tokio::spawn(async move { job_engine.scan_abi_directory(old_request).await });
    entering.recv().await.unwrap();
    let current = engine.scan_abi_directory(scan(new.path())).await.unwrap();
    gate.release();
    assert_eq!(kind(&job.await.unwrap().unwrap_err()), "stale");
    let document = engine
        .read_directory_abi(selection(&current, 0))
        .await
        .unwrap();
    assert_eq!(document.source.unwrap().relative_path, "New.json");
}

#[tokio::test]
async fn a_read_completed_after_directory_replacement_cannot_return_the_old_abi() {
    let data = TempDir::new("abi-read-race-data");
    let old = TempDir::new("abi-read-race-old");
    let new = TempDir::new("abi-read-race-new");
    write(old.path(), "Old.json", ABI);
    write(new.path(), "New.json", ABI);
    let gate = Arc::new(Gate::default());
    let _release = ReleaseOnDrop(gate.clone());
    let (entered, mut entering) = tokio::sync::mpsc::unbounded_channel();
    let (exited, _exiting) = tokio::sync::mpsc::unbounded_channel();
    let engine = open_directory(
        open_store(data.path()).await,
        Arc::new(PausedFiles {
            root: old.path().to_str().unwrap().into(),
            block_reads: true,
            entered,
            exited,
            gate: gate.clone(),
        }),
    )
    .await;
    let initial = engine.scan_abi_directory(scan(old.path())).await.unwrap();
    let request = selection(&initial, 0);
    let job_engine = engine.clone();
    let job = tokio::spawn(async move { job_engine.read_directory_abi(request).await });
    entering.recv().await.unwrap();
    let current = engine.scan_abi_directory(scan(new.path())).await.unwrap();
    gate.release();
    assert_eq!(kind(&job.await.unwrap().unwrap_err()), "stale");
    assert!(
        engine
            .read_directory_abi(selection(&current, 0))
            .await
            .is_ok()
    );
}

#[tokio::test(start_paused = true)]
async fn timeout_retains_worker_slots_and_late_work_cannot_publish_a_snapshot() {
    let data = TempDir::new("abi-timeout-data");
    let old = TempDir::new("abi-timeout-old");
    let new = TempDir::new("abi-timeout-new");
    write(old.path(), "Old.json", ABI);
    write(new.path(), "New.json", ABI);
    let gate = Arc::new(Gate::default());
    let _release = ReleaseOnDrop(gate.clone());
    let (entered, mut entering) = tokio::sync::mpsc::unbounded_channel();
    let (exited, mut exiting) = tokio::sync::mpsc::unbounded_channel();
    let engine = open_directory(
        open_store(data.path()).await,
        Arc::new(PausedFiles {
            root: old.path().to_str().unwrap().into(),
            block_reads: false,
            entered,
            exited,
            gate: gate.clone(),
        }),
    )
    .await;
    let initial = engine.scan_abi_directory(scan(new.path())).await.unwrap();
    let mut jobs = Vec::new();
    for _ in 0..2 {
        let engine = engine.clone();
        let request = scan(old.path());
        jobs.push(tokio::spawn(async move {
            engine.scan_abi_directory(request).await
        }));
    }
    entering.recv().await.unwrap();
    entering.recv().await.unwrap();
    tokio::time::advance(Duration::from_secs(6)).await;
    for job in jobs {
        assert_eq!(
            job.await.unwrap().unwrap_err().code,
            ErrorCode::RequestTimeout
        );
    }
    assert_eq!(
        kind(
            &engine
                .scan_abi_directory(scan(new.path()))
                .await
                .unwrap_err()
        ),
        "capacity"
    );
    gate.release();
    exiting.recv().await.unwrap();
    exiting.recv().await.unwrap();
    assert_eq!(
        kind(
            &engine
                .read_directory_abi(selection(&initial, 0))
                .await
                .unwrap_err()
        ),
        "stale"
    );
}

#[tokio::test]
async fn runtime_candidates_keep_ambiguous_provenance_and_stale_artifacts_fail() {
    let data = TempDir::new("runtime-match-data");
    let files = TempDir::new("runtime-match-files");
    let compiled = json!({"abi":[],"deployedBytecode":{"object":"60000060","immutableReferences":{"0":[{"start":1,"length":2}]}},"storageLayout":{"storage":[],"types":{}}}).to_string();
    write(files.path(), "A.json", &compiled);
    write(files.path(), "B.json", &compiled);
    let engine = local(data.path()).await;
    let scanned = engine.scan_abi_directory(scan(files.path())).await.unwrap();
    let result = engine.match_runtime_bytecode(MatchRuntimeRequest {
        code:"0x60aabb60".into(), candidates:vec![selection(&scanned,0),selection(&scanned,1)],
    }).await.unwrap();
    assert!(result.ambiguous);
    assert_eq!(result.matches.len(),2);
    assert!(result.matches.iter().all(|item| item.confidence == "masked" && item.masked_bytes == 2));
    assert_ne!(result.matches[0].source.relative_path,result.matches[1].source.relative_path);
    let metadata = engine.read_directory_artifact(selection(&scanned,0)).await.unwrap();
    assert!(metadata.storage_layout.is_some());
    write(files.path(), "A.json", &format!("{compiled}\n"));
    assert_eq!(kind(&engine.read_directory_artifact(selection(&scanned,0)).await.unwrap_err()),"stale");
}

#[tokio::test]
async fn watched_root_invalidation_prevents_reusing_unchanged_file_selection() {
    let data=TempDir::new("watch-invalidation-data");
    let files=TempDir::new("watch-invalidation-files");
    write(files.path(),"A.json",ABI);
    let engine=local(data.path()).await;
    let scanned=engine.scan_abi_directory(scan(files.path())).await.unwrap();
    let root=engine.abi_watch_root(&scanned.scan_id).await.unwrap();
    engine.invalidate_abi_watch(&root).await;
    assert_eq!(kind(&engine.read_directory_abi(selection(&scanned,0)).await.unwrap_err()),"stale");
    assert!(engine.abi_watch_root(&scanned.scan_id).await.is_err());
}
