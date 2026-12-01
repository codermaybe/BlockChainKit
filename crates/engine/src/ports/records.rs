use async_trait::async_trait;
use serde_json::Value;

use crate::domain::error::StructuredError;
use crate::domain::operation::{
    AdapterKind, ArtifactRef, EffectClass, OperationId, OperationRecord, OperationState, ReadResult,
};
use crate::domain::trace::{TraceKind, TracePage};

/// Persistence failures surfaced by the store port. `Locked` and
/// `SchemaTooNew` are startup-refusal conditions, not runtime faults.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum StorageError {
    #[error("nonce is already reserved by an operation")]
    NonceConflict,
    #[error("data directory is locked by another writer")]
    Locked,
    #[error("integrity check failed: {reason}")]
    Corrupt { reason: String },
    #[error("schema version {found} is newer than supported {supported}; refusing to downgrade")]
    SchemaTooNew { found: i64, supported: i64 },
    #[error("sqlite failure: {message}")]
    Sqlite { message: String },
    #[error("io failure: {message}")]
    Io { message: String },
    #[error("stored data invalid: {reason}")]
    InvalidData { reason: String },
}

/// A journal entry the engine wants appended; the store stamps the sequence.
#[derive(Debug, Clone, PartialEq)]
pub struct NewEntry {
    pub at_ms: i64,
    pub kind: TraceKind,
    pub detail: Value,
}

impl NewEntry {
    pub fn new(at_ms: i64, kind: TraceKind, detail: Value) -> Self {
        Self {
            at_ms,
            kind,
            detail,
        }
    }
}

/// Snapshot fields that may be set while transitioning. `None` means "leave
/// unchanged". Finite results settle once; Write reconciliation and Observation
/// checkpoints replace their result atomically with the corresponding journal.
#[derive(Debug, Clone, Default)]
pub struct RecordPatchFields {
    pub observed_chain_id: Option<String>,
    pub result: Option<ReadResult>,
    pub error: Option<StructuredError>,
    pub nonce_claim: Option<NonceClaim>,
}

#[derive(Debug, Clone)]
pub struct NonceClaim {
    pub chain_id: u64,
    pub address: String,
    pub nonce: u64,
    /// Consecutive nonces consumed by this submission (1, or 2 for self-funded 7702).
    pub count: u8,
    pub replaces: Option<ReplacementClaim>,
}

#[derive(Debug, Clone)]
pub struct ReplacementClaim {
    pub operation_id: OperationId,
    pub plan_digest: String,
    pub transaction_hash: String,
}

/// Input to the atomic claim-and-create transaction.
#[derive(Debug, Clone)]
pub struct ClaimRequest {
    pub now_ms: i64,
    pub request_id: String,
    pub plan_digest: String,
    pub plan_snapshot: Value,
    pub adapter_kind: AdapterKind,
    pub effect_class: EffectClass,
    pub source_operation_id: Option<OperationId>,
    pub first_entries: Vec<NewEntry>,
}

#[derive(Debug, Clone)]
pub struct Claimed {
    pub record: OperationRecord,
    /// `true` when the request id already existed; the engine then verifies
    /// the digest matches and returns the existing Operation.
    pub existed: bool,
    /// Last journal sequence after the claim (0 for an existing claim that
    /// predates this call's entries — the engine reads the current tail).
    pub last_seq: i64,
}

pub struct ClaimedBatch {
    pub parent: Claimed,
    pub children: Vec<OperationRecord>,
}

#[derive(Debug, Clone)]
pub struct CommitReceipt {
    pub record: OperationRecord,
    pub last_seq: i64,
    /// `false` when a guarded transition found a different current state and
    /// made no change.
    pub applied: bool,
}

/// Consumer-owned port: transactional persistence for claims, snapshots, the
/// operation journal, and Managed Artifacts. Snapshot updates and journal
/// appends inside one call are atomic (code-constraints §3).
#[async_trait]
pub trait RecordsPort: Send + Sync {
    async fn contract_targets(
        &self,
        chain_id: String,
        endpoint: String,
    ) -> Result<Vec<crate::domain::contract_target::ContractTarget>, StorageError>;
    async fn save_contract_target(
        &self,
        target: crate::domain::contract_target::ContractTarget,
    ) -> Result<(), StorageError>;
    async fn delete_contract_target(&self, id: String) -> Result<(), StorageError>;

    async fn address_labels(
        &self,
    ) -> Result<Vec<crate::domain::address_book::AddressLabel>, StorageError>;
    async fn save_address_label(
        &self,
        label: crate::domain::address_book::AddressLabel,
    ) -> Result<(), StorageError>;
    async fn delete_address_label(
        &self,
        chain_id: String,
        address: String,
    ) -> Result<(), StorageError>;

    async fn get_by_request_id(
        &self,
        request_id: &str,
    ) -> Result<Option<OperationRecord>, StorageError>;
    /// Atomically claim a request id and create the Operation Record in
    /// `Prepared`, appending `first_entries`. A repeated request id returns
    /// the existing record with `existed: true` and makes no change.
    async fn claim_and_create(&self, request: ClaimRequest) -> Result<Claimed, StorageError>;
    /// Atomically persist the parent, ordered child plans, claims and ownership.
    async fn claim_batch(
        &self,
        parent: ClaimRequest,
        children: Vec<ClaimRequest>,
    ) -> Result<ClaimedBatch, StorageError>;
    async fn batch_children(
        &self,
        parent: OperationId,
    ) -> Result<Vec<OperationRecord>, StorageError>;
    async fn batch_parent(&self, child: OperationId) -> Result<Option<OperationId>, StorageError>;
    async fn nonce_owner(
        &self,
        chain_id: u64,
        address: &str,
        nonce: u64,
    ) -> Result<Option<OperationId>, StorageError>;

    /// Guarded state transition: applies only while the record is still in
    /// `expected_from`. On guard failure returns the current record with
    /// `applied: false` and writes nothing.
    async fn commit_transition(
        &self,
        op: OperationId,
        expected_from: OperationState,
        new_state: OperationState,
        fields: RecordPatchFields,
        entries: Vec<NewEntry>,
    ) -> Result<CommitReceipt, StorageError>;

    /// Append diagnostic entries without a state change (never guarded).
    async fn append_entries(
        &self,
        op: OperationId,
        entries: Vec<NewEntry>,
    ) -> Result<CommitReceipt, StorageError>;

    async fn get_record(&self, op: OperationId) -> Result<Option<OperationRecord>, StorageError>;

    /// Newest first, bounded by `limit`.
    async fn list_records(
        &self,
        after_id: Option<OperationId>,
        limit: u32,
    ) -> Result<Vec<OperationRecord>, StorageError>;

    /// Cursor-based ascending page; `after_seq` exclusive. `None` when the
    /// operation does not exist.
    async fn trace_page(
        &self,
        op: OperationId,
        after_seq: Option<i64>,
        limit: u32,
    ) -> Result<Option<TracePage>, StorageError>;

    /// Store bytes as a Managed Artifact owned by `owner`; records hash,
    /// size, type, and owner (code-constraints §7).
    async fn store_artifact(
        &self,
        owner: OperationId,
        kind: String,
        bytes: Vec<u8>,
    ) -> Result<ArtifactRef, StorageError>;

    /// Read an artifact and verify its integrity hash. A mismatch is a
    /// `Corrupt` error, never a silent pass.
    async fn read_artifact(&self, id: i64) -> Result<Option<(ArtifactRef, Vec<u8>)>, StorageError>;

    /// Read only an artifact owned by this Operation. Ownership must be checked
    /// before opening the file; an absent or foreign artifact returns `None`.
    /// The returned bytes have passed the same complete integrity check.
    async fn read_owned_artifact(
        &self,
        owner: OperationId,
        id: i64,
    ) -> Result<Option<(ArtifactRef, Vec<u8>)>, StorageError>;

    /// Startup recovery candidates. The store reports durable facts; the
    /// Engine applies the domain transition and commits it through the same
    /// guarded Interface as every other lifecycle change.
    async fn nonterminal_records(&self) -> Result<Vec<OperationRecord>, StorageError>;
}
