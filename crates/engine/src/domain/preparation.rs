//! Immutable public context for a bounded quote. It never authorizes a broadcast.
use super::write::WriteIntent;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparationKind {
    EvmWritePreparation,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparationMode {
    Single,
    Batch,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparationPlan {
    pub kind: PreparationKind,
    pub mode: PreparationMode,
    pub write_request_id: String,
    pub endpoint: String,
    pub expected_network: String,
    pub from: String,
    pub intents: Vec<WriteIntent>,
    pub intent_digest: String,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedWriteRef {
    pub operation_id: i64,
    pub plan_digest: String,
}
