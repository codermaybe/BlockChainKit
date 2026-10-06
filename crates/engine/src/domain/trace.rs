use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::operation::OperationId;

/// Kinds of Diagnostic Trace entries (phase-01 §6). The ordered journal of
/// these entries is the non-secret evidence of what an Operation actually did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceKind {
    PlanPrepared,
    RequestClaimed,
    StateChanged,
    IdentityProbed,
    RpcRequest,
    RpcResponse,
    RpcError,
    Timeout,
    CancelRace,
    CancelIgnored,
    RecoveryInterrupted,
    ArtifactStored,
    RetrySource,
    BroadcastIntent,
    BroadcastResponse,
    Reconciliation,
    Checkpoint,
    ApiError,
    ApiResponse,
    ApiRequest,
}

impl TraceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            TraceKind::PlanPrepared => "plan_prepared",
            TraceKind::RequestClaimed => "request_claimed",
            TraceKind::StateChanged => "state_changed",
            TraceKind::IdentityProbed => "identity_probed",
            TraceKind::RpcRequest => "rpc_request",
            TraceKind::RpcResponse => "rpc_response",
            TraceKind::RpcError => "rpc_error",
            TraceKind::Timeout => "timeout",
            TraceKind::CancelRace => "cancel_race",
            TraceKind::CancelIgnored => "cancel_ignored",
            TraceKind::RecoveryInterrupted => "recovery_interrupted",
            TraceKind::ArtifactStored => "artifact_stored",
            TraceKind::RetrySource => "retry_source",
            TraceKind::BroadcastIntent => "broadcast_intent",
            TraceKind::BroadcastResponse => "broadcast_response",
            TraceKind::Reconciliation => "reconciliation",
            TraceKind::Checkpoint => "checkpoint",
            TraceKind::ApiError => "api_error",
            TraceKind::ApiResponse => "api_response",
            TraceKind::ApiRequest => "api_request",
        }
    }

    pub fn from_label(raw: &str) -> Option<Self> {
        match raw {
            "plan_prepared" => Some(TraceKind::PlanPrepared),
            "request_claimed" => Some(TraceKind::RequestClaimed),
            "state_changed" => Some(TraceKind::StateChanged),
            "identity_probed" => Some(TraceKind::IdentityProbed),
            "rpc_request" => Some(TraceKind::RpcRequest),
            "rpc_response" => Some(TraceKind::RpcResponse),
            "rpc_error" => Some(TraceKind::RpcError),
            "timeout" => Some(TraceKind::Timeout),
            "cancel_race" => Some(TraceKind::CancelRace),
            "cancel_ignored" => Some(TraceKind::CancelIgnored),
            "recovery_interrupted" => Some(TraceKind::RecoveryInterrupted),
            "artifact_stored" => Some(TraceKind::ArtifactStored),
            "retry_source" => Some(TraceKind::RetrySource),
            "broadcast_intent" => Some(TraceKind::BroadcastIntent),
            "broadcast_response" => Some(TraceKind::BroadcastResponse),
            "reconciliation" => Some(TraceKind::Reconciliation),
            "checkpoint" => Some(TraceKind::Checkpoint),
            "api_error" => Some(TraceKind::ApiError),
            "api_response" => Some(TraceKind::ApiResponse),
            "api_request" => Some(TraceKind::ApiRequest),
            _ => None,
        }
    }
}

/// One journalled, non-secret evidence entry. `detail` may carry protocol
/// payloads (calldata-style evidence stays inspectable) but never credentials.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceEntry {
    pub seq: i64,
    pub at_ms: i64,
    pub kind: TraceKind,
    pub detail: Value,
}

/// A bounded, cursor-based page of the Diagnostic Trace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TracePage {
    pub operation_id: OperationId,
    pub entries: Vec<TraceEntry>,
    pub next_after: Option<i64>,
}
