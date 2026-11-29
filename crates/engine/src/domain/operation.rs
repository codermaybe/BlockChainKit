use serde::{Deserialize, Serialize};
use serde_json::json;

use super::error::{ErrorCode, StructuredError};

/// Store-allocated Operation identifier. Opaque outside the Native Core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OperationId(pub i64);

/// Lifecycle states of a Finite Operation (phase-01 §3).
/// `Interrupted` is the restart outcome for non-terminal read work; it is not
/// a failure and is never resumed automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationState {
    Prepared,
    Running,
    CancelRequested,
    Succeeded,
    Failed,
    Cancelled,
    Interrupted,
    Broadcasting,
    Submitted,
    Indeterminate,
    Dormant,
}

impl OperationState {
    pub fn as_str(&self) -> &'static str {
        match self {
            OperationState::Prepared => "prepared",
            OperationState::Running => "running",
            OperationState::CancelRequested => "cancel_requested",
            OperationState::Succeeded => "succeeded",
            OperationState::Failed => "failed",
            OperationState::Cancelled => "cancelled",
            OperationState::Interrupted => "interrupted",
            OperationState::Broadcasting => "broadcasting",
            OperationState::Submitted => "submitted",
            OperationState::Indeterminate => "indeterminate",
            OperationState::Dormant => "dormant",
        }
    }

    pub fn from_label(raw: &str) -> Option<Self> {
        match raw {
            "prepared" => Some(OperationState::Prepared),
            "running" => Some(OperationState::Running),
            "cancel_requested" => Some(OperationState::CancelRequested),
            "succeeded" => Some(OperationState::Succeeded),
            "failed" => Some(OperationState::Failed),
            "cancelled" => Some(OperationState::Cancelled),
            "interrupted" => Some(OperationState::Interrupted),
            "broadcasting" => Some(OperationState::Broadcasting),
            "submitted" => Some(OperationState::Submitted),
            "indeterminate" => Some(OperationState::Indeterminate),
            "dormant" => Some(OperationState::Dormant),
            _ => None,
        }
    }

    /// Terminal states are closed: no transition may leave them.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            OperationState::Succeeded
                | OperationState::Failed
                | OperationState::Cancelled
                | OperationState::Interrupted
        )
    }
}

/// External-effect classification, orthogonal to lifecycle (CONTEXT.md).
/// Phase 01 only produces reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectClass {
    Read,
    Sign,
    Broadcast,
    NodeAdministration,
    Unknown,
}

impl EffectClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Sign => "sign",
            Self::Broadcast => "broadcast",
            Self::NodeAdministration => "node_administration",
            Self::Unknown => "unknown",
        }
    }
}

/// Which adapter family executed the Operation. The instance (and any
/// credential it carries) lives only for the operation's execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdapterKind {
    Fake,
    Local,
    JsonRpc,
    Explorer,
    Solana,
}

impl AdapterKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AdapterKind::Fake => "fake",
            AdapterKind::Local => "local",
            AdapterKind::JsonRpc => "json_rpc",
            AdapterKind::Explorer => "explorer",
            AdapterKind::Solana => "solana",
        }
    }
}

/// Lifecycle transitions. [`advance`] is the single legal entry point for
/// state changes; every layer funnels through it (code-constraints §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    /// Execution begins.
    Start,
    /// A cooperative cancel was requested while work was in flight.
    CancelRequested,
    /// A definite successful outcome arrived.
    Succeed,
    /// A definite failed outcome arrived (including timeout of a read).
    Fail,
    /// Cancellation was honored before any definite outcome existed.
    CancelConfirmed,
    /// Startup recovery found the operation non-terminal after a restart.
    Interrupt,
    BeginBroadcast,
    Submit,
    Unknown,
    Checkpoint,
}

/// Apply one transition. Late definite results win over a pending cancel
/// (`CancelRequested -> Succeeded/Failed`): the real outcome is recorded and
/// the race is journalled as diagnostic evidence (phase-01 §6).
pub fn advance(
    from: OperationState,
    transition: Transition,
) -> Result<OperationState, StructuredError> {
    use OperationState as S;
    use Transition as T;
    let to = match (from, transition) {
        (S::Prepared, T::Start) => S::Running,
        (S::Prepared, T::CancelConfirmed) => S::Cancelled,
        (S::Prepared, T::Interrupt) => S::Interrupted,
        (S::Running, T::CancelRequested) => S::CancelRequested,
        (S::Running, T::Succeed) => S::Succeeded,
        (S::Running, T::Fail) => S::Failed,
        (S::Running, T::Interrupt) => S::Interrupted,
        (S::CancelRequested, T::Succeed) => S::Succeeded,
        (S::CancelRequested, T::Fail) => S::Failed,
        (S::CancelRequested, T::CancelConfirmed) => S::Cancelled,
        (S::CancelRequested, T::Interrupt) => S::Interrupted,
        (from, attempted) => {
            return Err(StructuredError::new(
                ErrorCode::InvalidTransition,
                format!("illegal transition {:?} from {:?}", attempted, from),
            )
            .with_detail(json!({
                "from": from.as_str(),
                "attempted": format!("{:?}", attempted),
            })));
        }
    };
    Ok(to)
}

/// The Write lifecycle has its own transition entry point. Once broadcast
/// intent exists, interruption/cancellation cannot erase the external effect.
pub fn advance_write(
    from: OperationState,
    transition: Transition,
) -> Result<OperationState, StructuredError> {
    use OperationState as S;
    use Transition as T;
    match (from, transition) {
        (S::Running, T::BeginBroadcast) => Ok(S::Broadcasting),
        (S::Broadcasting, T::Submit) => Ok(S::Submitted),
        (S::Broadcasting | S::Submitted, T::Unknown) => Ok(S::Indeterminate),
        (S::Submitted | S::Indeterminate, T::Succeed) => Ok(S::Succeeded),
        (S::Submitted | S::Indeterminate, T::Fail) => Ok(S::Failed),
        (state @ (S::Submitted | S::Indeterminate), T::Checkpoint) => Ok(state),
        (S::Broadcasting | S::Submitted | S::Indeterminate, _) => Err(StructuredError::new(
            ErrorCode::InvalidTransition,
            "submitted write permits only receipt reconciliation",
        )),
        _ => advance(from, transition),
    }
}

/// What a completed read produced, plus how its raw evidence is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadKind {
    TransactionRescue,
    Signature,
    TransactionDebug,
    CallDebug,
    TransactionInspection,
    PendingObservation,
    Delegation,
    DelegationRevocation,
    Diagnostic,
    ChainId,
    Balance,
    TransactionCount,
    ContractCall,
    Transaction,
    RpcRead,
    Observation,
    WritePreparation,
    Explorer,
    Solana,
}

impl ReadKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ReadKind::TransactionRescue => "transaction_rescue",
            ReadKind::Signature => "signature",
            ReadKind::TransactionInspection => "transaction_inspection",
            ReadKind::TransactionDebug => "transaction_debug",
            ReadKind::CallDebug => "call_debug",
            ReadKind::PendingObservation => "pending_observation",
            ReadKind::Delegation => "delegation",
            ReadKind::DelegationRevocation => "delegation_revocation",
            ReadKind::Diagnostic => "diagnostic",
            ReadKind::ChainId => "chain_id",
            ReadKind::Balance => "balance",
            ReadKind::TransactionCount => "transaction_count",
            ReadKind::ContractCall => "contract_call",
            ReadKind::Transaction => "transaction",
            ReadKind::RpcRead => "rpc_read",
            ReadKind::Observation => "observation",
            ReadKind::WritePreparation => "write_preparation",
            ReadKind::Explorer => "explorer",
            ReadKind::Solana => "solana",
        }
    }
}

/// Reference to a Managed Artifact owned and integrity-tracked by the store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactRef {
    pub id: i64,
    pub sha256: String,
    pub size: u64,
    pub kind: String,
}

/// Terminal read result. `value` is the protocol-normalized string; the raw
/// response is either summarized in the trace or stored as an artifact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadResult {
    pub kind: ReadKind,
    pub value: String,
    pub raw_size: u64,
    pub artifact: Option<ArtifactRef>,
}

/// Durable, non-secret account of one Operation (CONTEXT.md: Operation Record).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationRecord {
    pub id: OperationId,
    pub request_id: String,
    pub plan_digest: String,
    pub plan_snapshot: serde_json::Value,
    pub state: OperationState,
    pub effect_class: EffectClass,
    pub adapter_kind: AdapterKind,
    pub observed_chain_id: Option<String>,
    pub result: Option<ReadResult>,
    pub error: Option<StructuredError>,
    pub source_operation_id: Option<OperationId>,
    /// Durable tail of the Operation journal. Event consumers use this to
    /// establish an authoritative sequence baseline after reload or loss.
    pub last_event_seq: i64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use OperationState as S;
    use Transition as T;

    fn legal_cases() -> Vec<(S, T, S)> {
        vec![
            (S::Prepared, T::Start, S::Running),
            (S::Prepared, T::CancelConfirmed, S::Cancelled),
            (S::Prepared, T::Interrupt, S::Interrupted),
            (S::Running, T::CancelRequested, S::CancelRequested),
            (S::Running, T::Succeed, S::Succeeded),
            (S::Running, T::Fail, S::Failed),
            (S::Running, T::Interrupt, S::Interrupted),
            (S::CancelRequested, T::Succeed, S::Succeeded),
            (S::CancelRequested, T::Fail, S::Failed),
            (S::CancelRequested, T::CancelConfirmed, S::Cancelled),
            (S::CancelRequested, T::Interrupt, S::Interrupted),
        ]
    }

    #[test]
    fn legal_transitions_match_matrix() {
        for (from, transition, expected) in legal_cases() {
            assert_eq!(advance(from, transition).unwrap(), expected);
        }
    }

    #[test]
    fn illegal_transitions_are_rejected() {
        let states = [
            S::Prepared,
            S::Running,
            S::CancelRequested,
            S::Succeeded,
            S::Failed,
            S::Cancelled,
            S::Interrupted,
        ];
        let transitions = [
            T::Start,
            T::CancelRequested,
            T::Succeed,
            T::Fail,
            T::CancelConfirmed,
            T::Interrupt,
        ];
        let legal = legal_cases();
        for from in states {
            for transition in transitions {
                let result = advance(from, transition);
                let is_legal = legal.iter().any(|(f, t, _)| *f == from && *t == transition);
                assert_eq!(result.is_ok(), is_legal, "{:?} + {:?}", from, transition);
                if let Err(err) = result {
                    assert_eq!(err.code, ErrorCode::InvalidTransition);
                }
            }
        }
    }

    #[test]
    fn terminal_states_are_closed() {
        for state in [S::Succeeded, S::Failed, S::Cancelled, S::Interrupted] {
            assert!(state.is_terminal());
            for transition in [
                T::Start,
                T::CancelRequested,
                T::Succeed,
                T::Fail,
                T::CancelConfirmed,
                T::Interrupt,
            ] {
                assert!(advance(state, transition).is_err());
            }
        }
        assert!(!S::Prepared.is_terminal());
        assert!(!S::Running.is_terminal());
        assert!(!S::CancelRequested.is_terminal());
    }

    #[test]
    fn state_strings_roundtrip() {
        let states = [
            S::Prepared,
            S::Running,
            S::CancelRequested,
            S::Succeeded,
            S::Failed,
            S::Cancelled,
            S::Interrupted,
        ];
        for state in states {
            assert_eq!(OperationState::from_label(state.as_str()), Some(state));
        }
        assert_eq!(OperationState::from_label("nope"), None);
    }
}
