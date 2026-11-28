//! A bounded node-local pending-hash observation; filter handles are ephemeral.
use super::{
    error::{StructuredError, invalid_request},
    observation::ObservationContinuation,
    operation::OperationRecord,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartPendingRequest {
    pub request_id: String,
    pub endpoint: String,
    pub credential_ref: Option<String>,
    pub expected_network: String,
    pub poll_interval_ms: u32,
    pub max_duration_ms: u32,
    pub max_hashes: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingPlan {
    pub kind: PendingKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuation: Option<ObservationContinuation>,
    pub endpoint: String,
    pub expected_network: String,
    pub poll_interval_ms: u32,
    pub max_duration_ms: u32,
    pub max_hashes: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingKind {
    EvmPendingTransactions,
}
impl PendingPlan {
    pub fn validate(&self) -> Result<(), StructuredError> {
        if !(1000..=30000).contains(&self.poll_interval_ms)
            || !(1000..=3600000).contains(&self.max_duration_ms)
            || !(1..=1000).contains(&self.max_hashes)
        {
            return Err(invalid_request(
                "pending observation exceeds duration, interval or hash limits",
            ));
        }
        Ok(())
    }
    pub fn max_polls(&self) -> u32 {
        self.max_duration_ms / self.poll_interval_ms + 1
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingHash {
    pub hash: String,
    pub observed_at_ms: i64,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterCleanup {
    #[default]
    NotCreated,
    Active,
    Released,
    Uncertain,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingCheckpoint {
    pub hashes: Vec<PendingHash>,
    pub polls_used: u32,
    pub elapsed_ms: u32,
    /// Crash recovery charges the uncheckpointed window conservatively.
    pub active_since_ms: Option<i64>,
    pub stop_reason: Option<String>,
    pub last_error: Option<StructuredError>,
    pub observation_gap: bool,
    pub filter_cleanup: FilterCleanup,
    pub cleanup_error: Option<StructuredError>,
}
pub fn is_pending(record: &OperationRecord) -> bool {
    record
        .plan_snapshot
        .get("kind")
        .and_then(serde_json::Value::as_str)
        == Some("evm_pending_transactions")
}
