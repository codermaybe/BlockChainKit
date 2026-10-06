//! A reviewed batch authorizes independent writes, never one bulk transaction.
use super::error::{StructuredError, invalid_request};
use super::operation::{OperationRecord, OperationState, Transition, advance_write};
use super::write::{WriteIntent, WritePlan};
use serde::{Deserialize, Serialize};

pub const MAX_BATCH_CHILDREN: usize = 50;
pub const MAX_BATCH_RECORDS: usize = 52;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrepareBatchRequest {
    pub request_id: String,
    pub endpoint: String,
    pub credential_ref: Option<String>,
    pub identity_ref: String,
    pub expected_network: String,
    pub intents: Vec<WriteIntent>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchKind {
    EvmWriteBatch,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchPlan {
    pub kind: BatchKind,
    pub intent_digest: String,
    pub children: Vec<WritePlan>,
    pub valid_until_ms: i64,
}

pub struct BatchRecord {
    pub operation: OperationRecord,
    pub children: Vec<OperationRecord>,
}

pub fn is_write_batch(record: &OperationRecord) -> bool {
    record
        .plan_snapshot
        .get("kind")
        .and_then(serde_json::Value::as_str)
        == Some("evm_write_batch")
}

pub fn validate_intents(intents: &[WriteIntent]) -> Result<(), StructuredError> {
    if intents.is_empty() || intents.len() > MAX_BATCH_CHILDREN {
        return Err(invalid_request("write batches require 1..=50 recipients"));
    }
    let first = &intents[0];
    for intent in intents {
        match (first, intent) {
            (WriteIntent::Transfer { .. }, WriteIntent::Transfer { .. }) => {}
            (
                WriteIntent::TokenTransfer { token: a, .. },
                WriteIntent::TokenTransfer { token: b, .. },
            ) if a.eq_ignore_ascii_case(b) => {}
            _ => {
                return Err(invalid_request(
                    "a transfer batch uses one native asset or one token contract",
                ));
            }
        }
    }
    Ok(())
}

// Parents coordinate children. They never claim a nonce or broadcast; pending
// parent states summarize unresolved child effects, not a successful payment.
pub fn advance_batch(
    from: OperationState,
    transition: Transition,
) -> Result<OperationState, StructuredError> {
    match (from, transition) {
        (OperationState::Running, Transition::Submit) => Ok(OperationState::Submitted),
        (OperationState::Running, Transition::Unknown) => Ok(OperationState::Indeterminate),
        _ => advance_write(from, transition),
    }
}
