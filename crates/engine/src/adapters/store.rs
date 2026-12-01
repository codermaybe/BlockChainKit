//! SQLite-class transactional store (B13 prototype evidence for ticket #16).
//!
//! Invariants implemented here:
//! - snapshot update + journal append are one transaction per commit;
//! - request-id claims are durable and atomic with record creation;
//! - the journal sequence is strictly increasing per operation;
//! - the schema is versioned; newer schemas are refused, never downgraded;
//! - one data directory admits one writer (exclusive SQLite locking);
//! - Managed Artifacts are content-addressed files with recorded
//!   hash/size/type/owner and verified on read;
//! - nothing secret is ever passed into this module (by type contract).

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::domain::error::StructuredError;
use crate::domain::operation::{
    AdapterKind, ArtifactRef, EffectClass, OperationId, OperationRecord, OperationState, ReadKind,
    ReadResult,
};
use crate::domain::trace::{TraceEntry, TraceKind, TracePage};
use crate::ports::records::{
    ClaimRequest, Claimed, ClaimedBatch, CommitReceipt, NewEntry, RecordPatchFields, RecordsPort,
    StorageError,
};

/// Current schema version. Bump only with a migration step in [`migrate`].
const SCHEMA_VERSION: i64 = 21;
const MAX_MANAGED_ARTIFACT_BYTES: u64 = 16 * 1024 * 1024;

const SCHEMA_V1: &str = "
CREATE TABLE IF NOT EXISTS operation (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    request_id TEXT NOT NULL,
    plan_digest TEXT NOT NULL,
    plan_snapshot TEXT NOT NULL,
    state TEXT NOT NULL,
    effect_class TEXT NOT NULL,
    adapter_kind TEXT NOT NULL,
    observed_chain_id TEXT,
    result TEXT,
    error TEXT,
    source_operation_id INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_operation_state ON operation(state);
CREATE TABLE IF NOT EXISTS request_claim (
    request_id TEXT PRIMARY KEY,
    operation_id INTEGER NOT NULL,
    plan_digest TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS op_event (
    global_id INTEGER PRIMARY KEY AUTOINCREMENT,
    op_id INTEGER NOT NULL,
    seq INTEGER NOT NULL,
    at_ms INTEGER NOT NULL,
    kind TEXT NOT NULL,
    detail TEXT NOT NULL,
    UNIQUE(op_id, seq)
);
CREATE TABLE IF NOT EXISTS managed_artifact (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    owner_op INTEGER NOT NULL,
    kind TEXT NOT NULL,
    size INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    rel_path TEXT NOT NULL,
    integrity TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
";

#[derive(Clone, Debug)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
    root: PathBuf,
}

impl SqliteStore {
    /// Open (and create if needed) the store at `root`. Fails with
    /// [`StorageError::Locked`] when another writer holds the directory and
    /// [`StorageError::SchemaTooNew`] when the on-disk schema is newer.
    pub fn open(root: &Path) -> Result<Self, StorageError> {
        let artifacts = root.join("artifacts");
        fs::create_dir_all(&artifacts).map_err(io_err)?;
        let mut conn = Connection::open(root.join("records.db")).map_err(sqlite_err)?;
        // Short busy timeout: a second writer should fail fast with Locked,
        // not silently wait.
        conn.busy_timeout(Duration::from_millis(150))
            .map_err(sqlite_err)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(sqlite_err)?;
        conn.pragma_update(None, "synchronous", "FULL")
            .map_err(sqlite_err)?;
        conn.pragma_update(None, "locking_mode", "EXCLUSIVE")
            .map_err(sqlite_err)?;
        // Acquire the exclusive lock now so cross-process writers fail at
        // open time with an explicit error.
        conn.execute_batch("BEGIN IMMEDIATE; COMMIT;")
            .map_err(|e| {
                if is_busy(&e) {
                    StorageError::Locked
                } else {
                    sqlite_err(e)
                }
            })?;
        let check: String = conn
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .map_err(sqlite_err)?;
        if check != "ok" {
            return Err(StorageError::Corrupt { reason: check });
        }
        migrate(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            root: root.to_path_buf(),
        })
    }

    /// Filesystem root of the managed data area (for tests that need to scan
    /// everything the store persists).
    pub fn root(&self) -> &Path {
        &self.root
    }
}

fn io_err(err: std::io::Error) -> StorageError {
    StorageError::Io {
        message: err.to_string(),
    }
}

fn sqlite_err(err: rusqlite::Error) -> StorageError {
    if is_busy(&err) {
        return StorageError::Locked;
    }
    StorageError::Sqlite {
        message: err.to_string(),
    }
}

fn is_busy(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error {
                code: rusqlite::ffi::ErrorCode::DatabaseBusy,
                ..
            },
            _
        )
    )
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest as _, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn migrate(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction().map_err(sqlite_err)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL)",
    )
    .map_err(sqlite_err)?;
    let found: Option<String> = tx
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(sqlite_err)?;
    let found = found
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(0);
    if found > SCHEMA_VERSION {
        return Err(StorageError::SchemaTooNew {
            found,
            supported: SCHEMA_VERSION,
        });
    }
    // Forward migrations append here as `found < n` steps. Version 1 is the
    // initial install; statements are idempotent so a partially written
    // version-0 file still installs cleanly.
    if found < 1 {
        tx.execute_batch(SCHEMA_V1).map_err(sqlite_err)?;
    }
    if found < 2 {
        tx.execute(
            "ALTER TABLE operation ADD COLUMN last_event_seq INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .map_err(sqlite_err)?;
        tx.execute(
            "UPDATE operation
             SET last_event_seq = COALESCE(
                 (SELECT MAX(seq) FROM op_event WHERE op_event.op_id = operation.id),
                 0
             )",
            [],
        )
        .map_err(sqlite_err)?;
    }
    // Version 3 adds durable nonce ownership alongside Write lifecycle labels.
    if found < 3 {
        tx.execute_batch("CREATE TABLE IF NOT EXISTS nonce_claim (chain_id TEXT NOT NULL, address TEXT NOT NULL, nonce TEXT NOT NULL, operation_id INTEGER NOT NULL, PRIMARY KEY(chain_id, address, nonce))").map_err(sqlite_err)?;
    }
    if found < 5 {
        tx.execute_batch("CREATE TABLE IF NOT EXISTS batch_child (parent_id INTEGER NOT NULL REFERENCES operation(id), child_index INTEGER NOT NULL, child_id INTEGER NOT NULL UNIQUE REFERENCES operation(id), PRIMARY KEY(parent_id, child_index))").map_err(sqlite_err)?;
    }
    // Keep schema 14's former library tables for existing data compatibility.
    // Directory discovery is now temporary and does not read or write these rows.
    if found < 14 {
        tx.execute_batch("CREATE TABLE IF NOT EXISTS abi_project (
            id TEXT PRIMARY KEY NOT NULL, summary_json TEXT NOT NULL, index_json TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS contract_target (
            id TEXT PRIMARY KEY NOT NULL, chain_id TEXT NOT NULL, endpoint_fingerprint TEXT NOT NULL,
            summary_json TEXT NOT NULL, snapshot_json TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_contract_target_context ON contract_target(chain_id, endpoint_fingerprint);")
            .map_err(sqlite_err)?;
    }
    if found < 20 {
        tx.execute_batch("CREATE TABLE IF NOT EXISTS address_label (chain_id TEXT NOT NULL,address TEXT NOT NULL,label TEXT NOT NULL,PRIMARY KEY(chain_id,address));").map_err(sqlite_err)?;
    }
    // V21 permits inline ABI inputs in frozen debug plans and durable contract bookmarks.
    // V20 also adds frozen call-debug plans and call-tree results.
    // V19 adds verified transaction-rescue evidence and external replacement claims; no DDL changes.
    // V18 adds local message-signature plans/results and sign/local labels; no DDL changes.
    // V17 adds advanced/replacement plans and atomic nonce-owner transfer; no DDL changes.
    // V16 adds Console plans and node_administration/unknown effect labels.
    // V15 adds frozen ABI transaction-debug plans/results; no DDL or row changes.
    // The forward marker keeps older binaries from interpreting the new grammar.
    // V13 adds typed transaction inspection and bounded pending-hash observations.
    // V12 adds delegation observations/revocation plans and atomic dual nonce claims.
    // V11 adds typed diagnostic children and network/account read group assets.
    // V8 adds linked, read-only Write Preparation records/results.
    // V7 adds resumable Observation plans, checkpoints, and Dormant state.
    // V6 adds the persisted read-batch grammar; its table layout is V5.
    // V4 expands the persisted method/result grammar with RPC reads. There
    // is no physical DDL change from V3; advancing this marker in the same
    // transaction keeps V3 binaries from opening records they cannot decode.
    tx.execute(
        "INSERT INTO meta (key, value) VALUES ('schema_version', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![SCHEMA_VERSION.to_string()],
    )
    .map_err(sqlite_err)?;
    tx.commit().map_err(sqlite_err)
}

struct RecordRow {
    id: i64,
    request_id: String,
    plan_digest: String,
    plan_snapshot: String,
    state: String,
    effect_class: String,
    adapter_kind: String,
    observed_chain_id: Option<String>,
    result: Option<String>,
    error: Option<String>,
    source_operation_id: Option<i64>,
    last_event_seq: i64,
    created_at: i64,
    updated_at: i64,
}

fn record_row_from(row: &rusqlite::Row<'_>) -> rusqlite::Result<RecordRow> {
    Ok(RecordRow {
        id: row.get(0)?,
        request_id: row.get(1)?,
        plan_digest: row.get(2)?,
        plan_snapshot: row.get(3)?,
        state: row.get(4)?,
        effect_class: row.get(5)?,
        adapter_kind: row.get(6)?,
        observed_chain_id: row.get(7)?,
        result: row.get(8)?,
        error: row.get(9)?,
        source_operation_id: row.get(10)?,
        last_event_seq: row.get(11)?,
        created_at: row.get(12)?,
        updated_at: row.get(13)?,
    })
}

const RECORD_COLUMNS: &str = "id, request_id, plan_digest, plan_snapshot, state, effect_class, adapter_kind, observed_chain_id, result, error, source_operation_id, last_event_seq, created_at, updated_at";

fn record_from_row(row: RecordRow) -> Result<OperationRecord, StorageError> {
    let state =
        OperationState::from_label(&row.state).ok_or_else(|| StorageError::InvalidData {
            reason: format!("unknown state '{}'", row.state),
        })?;
    let adapter_kind = match row.adapter_kind.as_str() {
        "fake" => AdapterKind::Fake,
        "local" => AdapterKind::Local,
        "json_rpc" => AdapterKind::JsonRpc,
        "explorer" => AdapterKind::Explorer,
        "solana" => AdapterKind::Solana,
        other => {
            return Err(StorageError::InvalidData {
                reason: format!("unknown adapter kind '{other}'"),
            });
        }
    };
    let effect_class = match row.effect_class.as_str() {
        "read" => EffectClass::Read,
        "sign" => EffectClass::Sign,
        "broadcast" => EffectClass::Broadcast,
        "node_administration" => EffectClass::NodeAdministration,
        "unknown" => EffectClass::Unknown,
        other => {
            return Err(StorageError::InvalidData {
                reason: format!("unknown effect class '{other}'"),
            });
        }
    };
    let plan_snapshot: Value =
        serde_json::from_str(&row.plan_snapshot).map_err(|reason| StorageError::InvalidData {
            reason: format!("plan snapshot is not valid JSON: {reason}"),
        })?;
    let result = row
        .result
        .map(|text| serde_json::from_str::<ReadResult>(&text))
        .transpose()
        .map_err(|reason| StorageError::InvalidData {
            reason: format!("result row invalid: {reason}"),
        })?;
    let error = row
        .error
        .map(|text| serde_json::from_str::<StructuredError>(&text))
        .transpose()
        .map_err(|reason| StorageError::InvalidData {
            reason: format!("error row invalid: {reason}"),
        })?;
    Ok(OperationRecord {
        id: OperationId(row.id),
        request_id: row.request_id,
        plan_digest: row.plan_digest,
        plan_snapshot,
        state,
        effect_class,
        adapter_kind,
        observed_chain_id: row.observed_chain_id,
        result,
        error,
        source_operation_id: row.source_operation_id.map(OperationId),
        last_event_seq: row.last_event_seq,
        created_at_ms: row.created_at,
        updated_at_ms: row.updated_at,
    })
}

fn load_record(
    conn: &Connection,
    op: OperationId,
) -> Result<Option<OperationRecord>, StorageError> {
    let sql = format!("SELECT {RECORD_COLUMNS} FROM operation WHERE id = ?1");
    let row = conn
        .query_row(&sql, [op.0], record_row_from)
        .optional()
        .map_err(sqlite_err)?;
    row.map(record_from_row).transpose()
}

fn last_seq(conn: &Connection, op: OperationId) -> Result<i64, StorageError> {
    conn.query_row(
        "SELECT COALESCE(MAX(seq), 0) FROM op_event WHERE op_id = ?1",
        [op.0],
        |row| row.get::<_, i64>(0),
    )
    .map_err(sqlite_err)
}

fn append_entries(
    conn: &Connection,
    op: OperationId,
    entries: &[NewEntry],
) -> Result<i64, StorageError> {
    let mut last = last_seq(conn, op)?;
    for entry in entries {
        let seq = conn
            .query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM op_event WHERE op_id = ?1",
                [op.0],
                |row| row.get::<_, i64>(0),
            )
            .map_err(sqlite_err)?;
        let detail =
            serde_json::to_string(&entry.detail).map_err(|reason| StorageError::InvalidData {
                reason: format!("journal detail not serializable: {reason}"),
            })?;
        conn.execute(
            "INSERT INTO op_event (op_id, seq, at_ms, kind, detail) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![op.0, seq, entry.at_ms, entry.kind.as_str(), detail],
        )
        .map_err(sqlite_err)?;
        last = seq;
    }
    Ok(last)
}

fn claim_and_create_sync(
    conn: &mut Connection,
    request: ClaimRequest,
) -> Result<Claimed, StorageError> {
    let tx = conn.transaction().map_err(sqlite_err)?;
    let claimed = claim_in_transaction(&tx, request)?;
    tx.commit().map_err(sqlite_err)?;
    Ok(claimed)
}

fn claim_in_transaction(conn: &Connection, request: ClaimRequest) -> Result<Claimed, StorageError> {
    let tx = conn;
    if let Some(existing_id) = tx
        .query_row(
            "SELECT operation_id FROM request_claim WHERE request_id = ?1",
            [&request.request_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(sqlite_err)?
    {
        let record = load_record(tx, OperationId(existing_id))?.ok_or_else(|| {
            StorageError::InvalidData {
                reason: "claim references a missing operation row".into(),
            }
        })?;
        let last_seq = last_seq(tx, record.id)?;
        return Ok(Claimed {
            record,
            existed: true,
            last_seq,
        });
    }
    let snapshot = serde_json::to_string(&request.plan_snapshot).map_err(|reason| {
        StorageError::InvalidData {
            reason: format!("plan snapshot not serializable: {reason}"),
        }
    })?;
    tx.execute(
        "INSERT INTO operation
            (request_id, plan_digest, plan_snapshot, state, effect_class, adapter_kind,
             source_operation_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'prepared', ?4, ?5, ?6, ?7, ?7)",
        params![
            request.request_id,
            request.plan_digest,
            snapshot,
            request.effect_class.as_str(),
            request.adapter_kind.as_str(),
            request.source_operation_id.map(|op| op.0),
            request.now_ms
        ],
    )
    .map_err(sqlite_err)?;
    let id = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO request_claim (request_id, operation_id, plan_digest, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![request.request_id, id, request.plan_digest, request.now_ms],
    )
    .map_err(sqlite_err)?;
    let last_seq = append_entries(tx, OperationId(id), &request.first_entries)?;
    tx.execute(
        "UPDATE operation SET last_event_seq = ?2 WHERE id = ?1",
        params![id, last_seq],
    )
    .map_err(sqlite_err)?;
    let record = load_record(conn, OperationId(id))?.ok_or_else(|| StorageError::InvalidData {
        reason: "created operation row disappeared".into(),
    })?;
    Ok(Claimed {
        record,
        existed: false,
        last_seq,
    })
}

fn commit_transition_sync(
    conn: &mut Connection,
    op: OperationId,
    expected_from: OperationState,
    new_state: OperationState,
    fields: RecordPatchFields,
    entries: Vec<NewEntry>,
) -> Result<CommitReceipt, StorageError> {
    let now = entries
        .first()
        .map(|entry| entry.at_ms)
        .unwrap_or_else(now_ms);
    let tx = conn.transaction().map_err(sqlite_err)?;
    let current: Option<String> = tx
        .query_row("SELECT state FROM operation WHERE id = ?1", [op.0], |row| {
            row.get(0)
        })
        .optional()
        .map_err(sqlite_err)?;
    let Some(current) = current else {
        return Err(StorageError::InvalidData {
            reason: "operation row missing".into(),
        });
    };
    if current != expected_from.as_str() {
        // Guarded transition failed: nothing is written; report current state.
        let record = load_record(&tx, op)?.ok_or_else(|| StorageError::InvalidData {
            reason: "operation row missing".into(),
        })?;
        let last = last_seq(&tx, op)?;
        return Ok(CommitReceipt {
            record,
            last_seq: last,
            applied: false,
        });
    }
    if let Some(claim) = &fields.nonce_claim {
        if !(1..=2).contains(&claim.count) {
            return Err(StorageError::InvalidData {
                reason: "nonce claim must consume one or two consecutive nonces".into(),
            });
        }
        if let Some(source) = &claim.replaces {
            transfer_nonce_claim(&tx, op, expected_from, new_state, claim, source, now)?;
        }
        // The authorization consumes a second nonce for self-funded 7702.
        // Both claims and the broadcast intent commit together, or none do.
        for offset in 0..if claim.replaces.is_some() {
            0
        } else {
            claim.count
        } {
            let nonce = claim.nonce.checked_add(u64::from(offset)).ok_or_else(|| {
                StorageError::InvalidData {
                    reason: "nonce claim overflows".into(),
                }
            })?;
            let inserted = tx.execute(
                "INSERT OR IGNORE INTO nonce_claim (chain_id, address, nonce, operation_id) VALUES (?1, ?2, ?3, ?4)",
                params![claim.chain_id.to_string(), claim.address, nonce.to_string(), op.0],
            ).map_err(sqlite_err)?;
            if inserted == 0 {
                return Err(StorageError::NonceConflict);
            }
        }
    }
    let result_json = fields
        .result
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|reason| StorageError::InvalidData {
            reason: format!("result not serializable: {reason}"),
        })?;
    let error_json = fields
        .error
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|reason| StorageError::InvalidData {
            reason: format!("error not serializable: {reason}"),
        })?;
    tx.execute(
        "UPDATE operation SET
            state = ?2,
            observed_chain_id = COALESCE(?3, observed_chain_id),
            result = COALESCE(?4, result),
            error = COALESCE(?5, error),
            updated_at = ?6
         WHERE id = ?1",
        params![
            op.0,
            new_state.as_str(),
            fields.observed_chain_id,
            result_json,
            error_json,
            now
        ],
    )
    .map_err(sqlite_err)?;
    let last = append_entries(&tx, op, &entries)?;
    tx.execute(
        "UPDATE operation SET last_event_seq = ?2 WHERE id = ?1",
        params![op.0, last],
    )
    .map_err(sqlite_err)?;
    tx.commit().map_err(sqlite_err)?;
    let record = load_record(conn, op)?.ok_or_else(|| StorageError::InvalidData {
        reason: "operation row missing after commit".into(),
    })?;
    Ok(CommitReceipt {
        record,
        last_seq: last,
        applied: true,
    })
}

fn batch_children_sync(
    conn: &Connection,
    parent: OperationId,
) -> Result<Vec<OperationRecord>, StorageError> {
    let ids = conn
        .prepare(
            "SELECT child_id FROM batch_child WHERE parent_id = ?1 ORDER BY child_index LIMIT 53",
        )
        .map_err(sqlite_err)?
        .query_map([parent.0], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_err)?;
    if ids.len() > crate::domain::batch::MAX_BATCH_RECORDS {
        return Err(StorageError::InvalidData {
            reason: "stored batch exceeds child limit".into(),
        });
    }
    ids.into_iter()
        .map(|id| {
            load_record(conn, OperationId(id))?.ok_or_else(|| StorageError::InvalidData {
                reason: "batch child record is missing".into(),
            })
        })
        .collect()
}

/// The owner changes only in the same transaction that persists the new
/// broadcast intent. Failed validation or cancellation never releases it.
fn transfer_nonce_claim(
    tx: &Transaction<'_>,
    op: OperationId,
    from: OperationState,
    to: OperationState,
    claim: &crate::ports::records::NonceClaim,
    source: &crate::ports::records::ReplacementClaim,
    now: i64,
) -> Result<(), StorageError> {
    let invalid = || StorageError::NonceConflict;
    if from != OperationState::Running
        || to != OperationState::Broadcasting
        || claim.count != 1
        || source.operation_id == op
    {
        return Err(invalid());
    }
    let previous = load_record(tx, source.operation_id)?.ok_or_else(invalid)?;
    let replacement = load_record(tx, op)?.ok_or_else(invalid)?;
    let decode =
        |record: &OperationRecord| -> Result<crate::domain::write::WritePlan, StorageError> {
            let plan: crate::domain::write::WritePlan =
                serde_json::from_value(record.plan_snapshot.clone()).map_err(|_| invalid())?;
            let encoded = serde_json::to_string(&plan).map_err(|_| invalid())?;
            if crate::domain::plan::digest_hex(&encoded) != record.plan_digest {
                return Err(invalid());
            }
            Ok(plan)
        };
    let new_plan = decode(&replacement)?;
    if new_plan
        .transaction
        .replacement
        .as_ref()
        .is_some_and(|m| m.external_source_digest.is_some())
    {
        return claim_observed_nonce(tx, op, claim, source, &previous, &replacement, &new_plan);
    }
    let old_plan = decode(&previous)?;
    let metadata = new_plan
        .transaction
        .replacement
        .as_ref()
        .ok_or_else(invalid)?;
    let batch: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM batch_child WHERE child_id IN (?1, ?2)",
            params![op.0, source.operation_id.0],
            |row| row.get(0),
        )
        .map_err(sqlite_err)?;
    let owned: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM nonce_claim WHERE operation_id = ?1",
            [source.operation_id.0],
            |row| row.get(0),
        )
        .map_err(sqlite_err)?;
    if !matches!(
        previous.state,
        OperationState::Submitted | OperationState::Indeterminate
    ) || previous.effect_class != EffectClass::Broadcast
        || replacement.effect_class != EffectClass::Broadcast
        || batch != 0
        || owned != 1
        || old_plan.batch_request_id.is_some()
        || new_plan.batch_request_id.is_some()
        || old_plan.transaction.revocation.is_some()
        || new_plan.transaction.revocation.is_some()
        || previous.plan_digest != source.plan_digest
        || previous
            .result
            .as_ref()
            .filter(|result| result.kind == ReadKind::Transaction)
            .map(|result| result.value.as_str())
            != Some(source.transaction_hash.as_str())
        || metadata.source_operation_id != source.operation_id.0
        || metadata.source_plan_digest != source.plan_digest
        || metadata.transaction_hash != source.transaction_hash
        || metadata.previous_fees != old_plan.transaction.fees
        || old_plan.endpoint != new_plan.endpoint
        || old_plan.transaction.chain_id != claim.chain_id
        || new_plan.transaction.chain_id != claim.chain_id
        || old_plan.transaction.from != claim.address
        || new_plan.transaction.from != claim.address
        || old_plan.transaction.nonce != claim.nonce
        || new_plan.transaction.nonce != claim.nonce
    {
        return Err(invalid());
    }
    crate::domain::transaction_rescue::verify_candidate(
        &old_plan.transaction,
        &new_plan.transaction,
        &metadata.action,
    )
    .map_err(|_| invalid())?;
    crate::adapters::transactions::advanced::validate_bump(
        &old_plan.transaction.fees,
        &new_plan.transaction.fees,
    )
    .map_err(|_| invalid())?;
    let changed = tx.execute("UPDATE nonce_claim SET operation_id = ?1 WHERE chain_id = ?2 AND address = ?3 AND nonce = ?4 AND operation_id = ?5",
        params![op.0, claim.chain_id.to_string(), claim.address, claim.nonce.to_string(), source.operation_id.0]).map_err(sqlite_err)?;
    if changed != 1 {
        return Err(invalid());
    }
    let seq = append_entries(
        tx,
        source.operation_id,
        &[NewEntry::new(
            now,
            TraceKind::BroadcastIntent,
            serde_json::json!({"replacement_operation_id": op.0, "nonce": claim.nonce.to_string(), "nonce_owner_transferred": true}),
        )],
    )?;
    tx.execute(
        "UPDATE operation SET updated_at = ?2, last_event_seq = ?3 WHERE id = ?1",
        params![source.operation_id.0, now, seq],
    )
    .map_err(sqlite_err)?;
    Ok(())
}

/// A public inspection never reserves a nonce. The first signed attempt claims
/// it only in this same transaction as the durable broadcast intent.
fn claim_observed_nonce(
    tx: &Transaction<'_>,
    op: OperationId,
    claim: &crate::ports::records::NonceClaim,
    link: &crate::ports::records::ReplacementClaim,
    source_record: &OperationRecord,
    replacement_record: &OperationRecord,
    new_plan: &crate::domain::write::WritePlan,
) -> Result<(), StorageError> {
    use crate::domain::{
        transaction_rescue::{TransactionRescue, decode_record, verify_candidate},
        write::WriteIntent,
    };
    let invalid = || StorageError::NonceConflict;
    let metadata = new_plan
        .transaction
        .replacement
        .as_ref()
        .ok_or_else(invalid)?;
    let network = format!("0x{:x}", claim.chain_id);
    let TransactionRescue::Source { source } =
        decode_record(source_record, &new_plan.endpoint, &network).map_err(|_| invalid())?
    else {
        return Err(invalid());
    };
    let WriteIntent::ReplaceObservedTransaction {
        preview_operation_id,
        preview_digest,
    } = &new_plan.intent
    else {
        return Err(invalid());
    };
    let preview_record =
        load_record(tx, OperationId(*preview_operation_id))?.ok_or_else(invalid)?;
    let TransactionRescue::Preview { preview } =
        decode_record(&preview_record, &new_plan.endpoint, &network).map_err(|_| invalid())?
    else {
        return Err(invalid());
    };
    let mut frozen = new_plan.transaction.clone();
    frozen.replacement = None;
    let batch: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM batch_child WHERE child_id = ?1",
            [op.0],
            |row| row.get(0),
        )
        .map_err(sqlite_err)?;
    if replacement_record.effect_class != EffectClass::Broadcast
        || batch != 0
        || new_plan.batch_request_id.is_some()
        || new_plan.transaction.revocation.is_some()
        || source_record.plan_digest != link.plan_digest
        || source.hash != link.transaction_hash
        || metadata.source_operation_id != source_record.id.0
        || metadata.source_plan_digest != link.plan_digest
        || metadata.external_source_digest.as_deref() != Some(&source.digest)
        || metadata.transaction_hash != source.hash
        || metadata.previous_fees != source.transaction.fees
        || new_plan.transaction.from != claim.address
        || new_plan.transaction.nonce != claim.nonce
        || new_plan.transaction.chain_id != claim.chain_id
        || !preview.ready
        || preview.digest != *preview_digest
        || preview.source_operation_id != source_record.id.0
        || preview.source_digest != source.digest
        || preview.source_hash != source.hash
        || metadata.action != preview.action
        || frozen != preview.transaction
    {
        return Err(invalid());
    }
    crate::adapters::transaction_rescue::verify_source_signature(
        &source.hash,
        &source.transaction,
        &source.signature,
    )
    .map_err(|_| invalid())?;
    verify_candidate(&source.transaction, &new_plan.transaction, &metadata.action)
        .map_err(|_| invalid())?;
    crate::adapters::transactions::advanced::validate_bump(
        &source.transaction.fees,
        &new_plan.transaction.fees,
    )
    .map_err(|_| invalid())?;
    let inserted=tx.execute("INSERT OR IGNORE INTO nonce_claim (chain_id,address,nonce,operation_id) VALUES (?1,?2,?3,?4)",params![claim.chain_id.to_string(),claim.address,claim.nonce.to_string(),op.0]).map_err(sqlite_err)?;
    if inserted != 1 {
        return Err(invalid());
    }
    Ok(())
}

fn append_entries_sync(
    conn: &mut Connection,
    op: OperationId,
    entries: Vec<NewEntry>,
) -> Result<CommitReceipt, StorageError> {
    let tx = conn.transaction().map_err(sqlite_err)?;
    let last = append_entries(&tx, op, &entries)?;
    let now = entries
        .first()
        .map(|entry| entry.at_ms)
        .unwrap_or_else(now_ms);
    tx.execute(
        "UPDATE operation SET updated_at = ?2, last_event_seq = ?3 WHERE id = ?1",
        params![op.0, now, last],
    )
    .map_err(sqlite_err)?;
    tx.commit().map_err(sqlite_err)?;
    let record = load_record(conn, op)?.ok_or_else(|| StorageError::InvalidData {
        reason: "operation row missing after append".into(),
    })?;
    Ok(CommitReceipt {
        record,
        last_seq: last,
        applied: true,
    })
}

fn store_artifact_sync(
    conn: &Arc<Mutex<Connection>>,
    root: &Path,
    owner: OperationId,
    kind: String,
    bytes: Vec<u8>,
) -> Result<ArtifactRef, StorageError> {
    if bytes.len() as u64 > MAX_MANAGED_ARTIFACT_BYTES {
        return Err(StorageError::Io {
            message: format!(
                "managed artifact exceeds {} byte prototype limit",
                MAX_MANAGED_ARTIFACT_BYTES
            ),
        });
    }
    let digest = sha256_hex(&bytes);
    let rel_path = format!("artifacts/{digest}.bin");
    let final_path = root.join(&rel_path);
    if !final_path.exists() {
        // Write-then-register: a crash can leave an unreferenced file but
        // never a registered artifact without its bytes.
        let tmp_path = root.join(format!("artifacts/.tmp-{digest}-{}", uuid::Uuid::new_v4()));
        fs::write(&tmp_path, &bytes).map_err(io_err)?;
        if let Err(err) = fs::rename(&tmp_path, &final_path) {
            // Another writer may have installed the same content-addressed
            // file after our existence check. Its bytes are identical by
            // digest, so discard only our unique temporary file.
            let installed_by_peer = final_path.exists();
            let _ = fs::remove_file(&tmp_path);
            if !installed_by_peer {
                return Err(io_err(err));
            }
        }
    }
    let mut guard = conn.blocking_lock();
    let tx = guard.transaction().map_err(sqlite_err)?;
    tx.execute(
        "INSERT INTO managed_artifact (owner_op, kind, size, sha256, rel_path, integrity, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'ok', ?6)",
        params![owner.0, kind, bytes.len() as i64, digest, rel_path, now_ms()],
    )
    .map_err(sqlite_err)?;
    let id = tx.last_insert_rowid();
    tx.commit().map_err(sqlite_err)?;
    Ok(ArtifactRef {
        id,
        sha256: digest,
        size: bytes.len() as u64,
        kind,
    })
}

fn read_artifact_sync(
    conn: &Arc<Mutex<Connection>>,
    root: &Path,
    id: i64,
    owner: Option<OperationId>,
) -> Result<Option<(ArtifactRef, Vec<u8>)>, StorageError> {
    let row = {
        let guard = conn.blocking_lock();
        guard
            .query_row(
                "SELECT id, kind, size, sha256, rel_path FROM managed_artifact
                 WHERE id = ?1 AND (?2 IS NULL OR owner_op = ?2)",
                params![id, owner.map(|operation| operation.0)],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(sqlite_err)?
    };
    let Some((id, kind, size, sha256, rel_path)) = row else {
        return Ok(None);
    };
    if size < 0 || size as u64 > MAX_MANAGED_ARTIFACT_BYTES {
        return Err(StorageError::Corrupt {
            reason: format!("artifact {id} has invalid declared size {size}"),
        });
    }
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(StorageError::Corrupt {
            reason: format!("artifact {id} has an invalid content hash"),
        });
    }
    let expected_rel_path = format!("artifacts/{sha256}.bin");
    if rel_path != expected_rel_path {
        return Err(StorageError::Corrupt {
            reason: format!("artifact {id} has an invalid managed path"),
        });
    }
    let path = root.join(&expected_rel_path);
    let file = match fs::File::open(&path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(StorageError::Corrupt {
                reason: format!("artifact {id} file is missing"),
            });
        }
        Err(err) => return Err(io_err(err)),
    };
    let metadata = file.metadata().map_err(io_err)?;
    if metadata.len() != size as u64 {
        return Err(StorageError::Corrupt {
            reason: format!("artifact {id} declared size does not match its file"),
        });
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(MAX_MANAGED_ARTIFACT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io_err)?;
    if bytes.len() as u64 > MAX_MANAGED_ARTIFACT_BYTES {
        return Err(StorageError::Corrupt {
            reason: format!("artifact {id} exceeds the managed read limit"),
        });
    }
    let actual = sha256_hex(&bytes);
    if actual != sha256 {
        return Err(StorageError::Corrupt {
            reason: format!("artifact {id} integrity hash mismatch"),
        });
    }
    Ok(Some((
        ArtifactRef {
            id,
            sha256,
            size: size as u64,
            kind,
        },
        bytes,
    )))
}

async fn run_blocking<T, F>(work: F) -> Result<T, StorageError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, StorageError> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|err| StorageError::Io {
            message: format!("store worker failed: {err}"),
        })?
}

#[async_trait]
impl RecordsPort for SqliteStore {
    async fn contract_targets(
        &self,
        chain_id: String,
        endpoint: String,
    ) -> Result<Vec<crate::domain::contract_target::ContractTarget>, StorageError> {
        contract_target::list(self, chain_id, endpoint).await
    }
    async fn save_contract_target(
        &self,
        target: crate::domain::contract_target::ContractTarget,
    ) -> Result<(), StorageError> {
        contract_target::save(self, target).await
    }
    async fn delete_contract_target(&self, id: String) -> Result<(), StorageError> {
        contract_target::delete(self, id).await
    }

    async fn address_labels(
        &self,
    ) -> Result<Vec<crate::domain::address_book::AddressLabel>, StorageError> {
        address_book::list(self).await
    }
    async fn save_address_label(
        &self,
        label: crate::domain::address_book::AddressLabel,
    ) -> Result<(), StorageError> {
        address_book::save(self, label).await
    }
    async fn delete_address_label(
        &self,
        chain_id: String,
        address: String,
    ) -> Result<(), StorageError> {
        address_book::delete(self, chain_id, address).await
    }

    async fn claim_batch(
        &self,
        parent: ClaimRequest,
        children: Vec<ClaimRequest>,
    ) -> Result<ClaimedBatch, StorageError> {
        let conn = self.conn.clone();
        run_blocking(move || {
            if children.is_empty() || children.len() > crate::domain::batch::MAX_BATCH_RECORDS {
                return Err(StorageError::InvalidData { reason: "invalid batch child count".into() });
            }
            let mut guard = conn.blocking_lock();
            let tx = guard.transaction().map_err(sqlite_err)?;
            let claimed = claim_in_transaction(&tx, parent)?;
            if !claimed.existed {
                for (index, mut request) in children.into_iter().enumerate() {
                    request.request_id = format!("bk-batch:{}:{index}", claimed.record.id.0);
                    let child = claim_in_transaction(&tx, request)?;
                    if child.existed { return Err(StorageError::InvalidData { reason: "batch child request already belongs to another operation".into() }); }
                    tx.execute("INSERT INTO batch_child (parent_id, child_index, child_id) VALUES (?1, ?2, ?3)", params![claimed.record.id.0, index as i64, child.record.id.0]).map_err(sqlite_err)?;
                }
            }
            let children = batch_children_sync(&tx, claimed.record.id)?;
            tx.commit().map_err(sqlite_err)?;
            Ok(ClaimedBatch { parent: claimed, children })
        }).await
    }
    async fn batch_children(
        &self,
        parent: OperationId,
    ) -> Result<Vec<OperationRecord>, StorageError> {
        let conn = self.conn.clone();
        run_blocking(move || batch_children_sync(&conn.blocking_lock(), parent)).await
    }
    async fn batch_parent(&self, child: OperationId) -> Result<Option<OperationId>, StorageError> {
        let conn = self.conn.clone();
        run_blocking(move || {
            conn.blocking_lock()
                .query_row(
                    "SELECT parent_id FROM batch_child WHERE child_id = ?1",
                    [child.0],
                    |row| row.get::<_, i64>(0),
                )
                .optional()
                .map(|id| id.map(OperationId))
                .map_err(sqlite_err)
        })
        .await
    }
    async fn nonce_owner(
        &self,
        chain_id: u64,
        address: &str,
        nonce: u64,
    ) -> Result<Option<OperationId>, StorageError> {
        let conn = self.conn.clone();
        let address = address.to_string();
        run_blocking(move || {
            conn.blocking_lock().query_row(
                "SELECT operation_id FROM nonce_claim WHERE chain_id = ?1 AND address = ?2 AND nonce = ?3",
                params![chain_id.to_string(), address, nonce.to_string()], |row| row.get::<_, i64>(0),
            ).optional().map(|id| id.map(OperationId)).map_err(sqlite_err)
        }).await
    }
    async fn get_by_request_id(
        &self,
        request_id: &str,
    ) -> Result<Option<OperationRecord>, StorageError> {
        let conn = self.conn.clone();
        let request_id = request_id.to_string();
        run_blocking(move || {
            let guard = conn.blocking_lock();
            let row = guard
                .query_row(
                    &format!("SELECT {RECORD_COLUMNS} FROM operation WHERE id = (SELECT operation_id FROM request_claim WHERE request_id = ?1)"),
                    [request_id],
                    record_row_from,
                )
                .optional()
                .map_err(sqlite_err)?;
            row.map(record_from_row).transpose()
        })
        .await
    }
    async fn claim_and_create(&self, request: ClaimRequest) -> Result<Claimed, StorageError> {
        let conn = self.conn.clone();
        run_blocking(move || {
            let mut guard = conn.blocking_lock();
            claim_and_create_sync(&mut guard, request)
        })
        .await
    }

    async fn commit_transition(
        &self,
        op: OperationId,
        expected_from: OperationState,
        new_state: OperationState,
        fields: RecordPatchFields,
        entries: Vec<NewEntry>,
    ) -> Result<CommitReceipt, StorageError> {
        let conn = self.conn.clone();
        run_blocking(move || {
            let mut guard = conn.blocking_lock();
            commit_transition_sync(&mut guard, op, expected_from, new_state, fields, entries)
        })
        .await
    }

    async fn append_entries(
        &self,
        op: OperationId,
        entries: Vec<NewEntry>,
    ) -> Result<CommitReceipt, StorageError> {
        let conn = self.conn.clone();
        run_blocking(move || {
            let mut guard = conn.blocking_lock();
            append_entries_sync(&mut guard, op, entries)
        })
        .await
    }

    async fn get_record(&self, op: OperationId) -> Result<Option<OperationRecord>, StorageError> {
        let conn = self.conn.clone();
        run_blocking(move || {
            let guard = conn.blocking_lock();
            load_record(&guard, op)
        })
        .await
    }

    async fn list_records(
        &self,
        after_id: Option<OperationId>,
        limit: u32,
    ) -> Result<Vec<OperationRecord>, StorageError> {
        let conn = self.conn.clone();
        run_blocking(move || {
            let guard = conn.blocking_lock();
            let (sql, params_vec): (String, Vec<i64>) = match after_id {
                Some(after) => (
                    format!("SELECT {RECORD_COLUMNS} FROM operation WHERE id < ?1 ORDER BY id DESC LIMIT ?2"),
                    vec![after.0, limit as i64],
                ),
                None => (
                    format!("SELECT {RECORD_COLUMNS} FROM operation ORDER BY id DESC LIMIT ?1"),
                    vec![limit as i64],
                ),
            };
            let mut stmt = guard.prepare(&sql).map_err(sqlite_err)?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(params_vec), record_row_from)
                .map_err(sqlite_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(sqlite_err)?;
            rows.into_iter().map(record_from_row).collect()
        })
        .await
    }

    async fn trace_page(
        &self,
        op: OperationId,
        after_seq: Option<i64>,
        limit: u32,
    ) -> Result<Option<TracePage>, StorageError> {
        let conn = self.conn.clone();
        run_blocking(move || {
            let guard = conn.blocking_lock();
            let exists: Option<i64> = guard
                .query_row("SELECT id FROM operation WHERE id = ?1", [op.0], |row| row.get(0))
                .optional()
                .map_err(sqlite_err)?;
            if exists.is_none() {
                return Ok(None);
            }
            let (sql, params_vec): (&str, Vec<i64>) = match after_seq {
                Some(after) => (
                    "SELECT seq, at_ms, kind, detail FROM op_event WHERE op_id = ?1 AND seq > ?2 ORDER BY seq ASC LIMIT ?3",
                    vec![op.0, after, limit as i64 + 1],
                ),
                None => (
                    "SELECT seq, at_ms, kind, detail FROM op_event WHERE op_id = ?1 ORDER BY seq ASC LIMIT ?2",
                    vec![op.0, limit as i64 + 1],
                ),
            };
            let mut stmt = guard.prepare(sql).map_err(sqlite_err)?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(params_vec), |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                })
                .map_err(sqlite_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(sqlite_err)?;
            drop(stmt);
            let mut entries = Vec::with_capacity(rows.len());
            for (seq, at_ms, kind, detail) in rows {
                let kind = TraceKind::from_label(&kind).ok_or_else(|| {
                    StorageError::InvalidData { reason: format!("unknown trace kind '{kind}'") }
                })?;
                let detail: Value = serde_json::from_str(&detail).map_err(|reason| {
                    StorageError::InvalidData { reason: format!("journal detail invalid: {reason}") }
                })?;
                entries.push(TraceEntry { seq, at_ms, kind, detail });
            }
            // Cursor = seq of the LAST RETURNED entry; a subsequent query
            // with `seq > cursor` continues without gaps or duplicates.
            let next_after = if entries.len() as u32 > limit {
                entries.pop();
                entries.last().map(|entry| entry.seq)
            } else {
                None
            };
            Ok(Some(TracePage { operation_id: op, entries, next_after }))
        })
        .await
    }

    async fn store_artifact(
        &self,
        owner: OperationId,
        kind: String,
        bytes: Vec<u8>,
    ) -> Result<ArtifactRef, StorageError> {
        let conn = self.conn.clone();
        let root = self.root.clone();
        run_blocking(move || store_artifact_sync(&conn, &root, owner, kind, bytes)).await
    }

    async fn read_artifact(&self, id: i64) -> Result<Option<(ArtifactRef, Vec<u8>)>, StorageError> {
        let conn = self.conn.clone();
        let root = self.root.clone();
        run_blocking(move || read_artifact_sync(&conn, &root, id, None)).await
    }

    async fn read_owned_artifact(
        &self,
        owner: OperationId,
        id: i64,
    ) -> Result<Option<(ArtifactRef, Vec<u8>)>, StorageError> {
        let conn = self.conn.clone();
        let root = self.root.clone();
        run_blocking(move || read_artifact_sync(&conn, &root, id, Some(owner))).await
    }

    async fn nonterminal_records(&self) -> Result<Vec<OperationRecord>, StorageError> {
        let conn = self.conn.clone();
        run_blocking(move || {
            let guard = conn.blocking_lock();
            let sql = format!(
                "SELECT {RECORD_COLUMNS} FROM operation WHERE state IN ('prepared', 'running', 'cancel_requested', 'broadcasting', 'submitted') ORDER BY id ASC"
            );
            let mut stmt = guard.prepare(&sql).map_err(sqlite_err)?;
            let rows = stmt
                .query_map([], record_row_from)
                .map_err(sqlite_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(sqlite_err)?;
            rows.into_iter().map(record_from_row).collect()
        })
        .await
    }
}

mod address_book;
mod contract_target;
