//! Frozen, bounded observation intent and its durable cursor. No live handles.
use super::{
    error::{StructuredError, invalid_request},
    operation::{OperationRecord, OperationState, Transition, advance},
    plan::Address,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartObservationRequest {
    pub request_id: String,
    pub endpoint: String,
    pub credential_ref: Option<String>,
    pub expected_network: String,
    pub address: String,
    pub abi: String,
    pub events: Vec<String>,
    /// Exact decimal block number; None anchors at the first observed tip.
    pub from_block: Option<String>,
    pub poll_interval_ms: u32,
    pub max_polls: u32,
    pub block_span: u32,
    pub max_events: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResumeObservationRequest {
    pub operation_id: super::operation::OperationId,
    pub plan_digest: String,
    pub credential_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationPlan {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuation: Option<ObservationContinuation>,
    pub kind: ObservationKind,
    pub endpoint: String,
    pub expected_network: String,
    pub address: Address,
    pub abi: String,
    pub events: Vec<String>,
    pub from_block: Option<String>,
    pub poll_interval_ms: u32,
    pub max_polls: u32,
    pub block_span: u32,
    pub max_events: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationContinuation {
    pub source_operation_id: super::operation::OperationId,
    pub checkpoint_digest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationKind {
    EvmLogObservation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservedLog {
    pub id: String,
    pub block_number: String,
    pub block_hash: String,
    pub transaction_hash: String,
    pub log_index: String,
    pub signature: String,
    pub args: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationCheckpoint {
    pub next_block: Option<String>,
    pub last_block: Option<String>,
    pub last_block_hash: Option<String>,
    pub polls_used: u32,
    pub logs: Vec<ObservedLog>,
    pub stop_reason: Option<String>,
    pub last_error: Option<StructuredError>,
}

pub fn block_number(value: &str) -> Result<u64, StructuredError> {
    if value.is_empty() || value.len() > 20 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid_request(
            "block number must be an exact decimal uint64",
        ));
    }
    value
        .parse()
        .map_err(|_| invalid_request("block number exceeds uint64"))
}
impl ObservationPlan {
    pub fn validate(&self) -> Result<(), StructuredError> {
        if !(1000..=30000).contains(&self.poll_interval_ms)
            || !(1..=1000).contains(&self.max_polls)
            || !(1..=128).contains(&self.block_span)
            || !(1..=1000).contains(&self.max_events)
            || self.abi.len() > 128 * 1024
            || self.events.is_empty()
            || self.events.len() > 32
            || self.events.iter().any(|s| s.len() > 512)
        {
            return Err(invalid_request(
                "observation filter or polling budget exceeds limits",
            ));
        }
        if let Some(value) = &self.from_block {
            block_number(value)?;
        }
        Ok(())
    }
}
pub fn is_observation(record: &OperationRecord) -> bool {
    record
        .plan_snapshot
        .get("kind")
        .and_then(serde_json::Value::as_str)
        == Some("evm_log_observation")
}

/// A stopped observation retains its cursor. Continuation creates a new linked
/// record; the stopped record never re-enters execution.
pub fn advance_observation(
    from: OperationState,
    transition: Transition,
) -> Result<OperationState, StructuredError> {
    use OperationState as S;
    use Transition as T;
    match (from, transition) {
        (S::Running, T::Checkpoint) => Ok(S::Running),
        (S::Prepared | S::Running | S::CancelRequested, T::Interrupt | T::CancelConfirmed) => {
            Ok(S::Dormant)
        }
        _ => advance(from, transition),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn observation_recovery_and_pause_are_dormant_and_closed_to_same_record_restart() {
        use OperationState as S;
        use Transition as T;
        for state in [S::Prepared, S::Running, S::CancelRequested] {
            assert_eq!(
                advance_observation(state, T::Interrupt).unwrap(),
                S::Dormant
            );
        }
        assert_eq!(
            advance_observation(S::CancelRequested, T::CancelConfirmed).unwrap(),
            S::Dormant
        );
        assert!(advance_observation(S::Dormant, T::Start).is_err());
        assert_eq!(
            advance_observation(S::Running, T::Checkpoint).unwrap(),
            S::Running
        );
        for state in [S::Succeeded, S::Failed, S::Cancelled, S::Interrupted] {
            assert!(advance_observation(state, T::Start).is_err());
            assert!(advance_observation(state, T::Checkpoint).is_err());
        }
        assert!(!S::Dormant.is_terminal());
    }
}
