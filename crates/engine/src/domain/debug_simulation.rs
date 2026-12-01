//! Bounded read-only node simulation. Simulation never authorizes a broadcast.
use super::operation::ArtifactRef;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DebugSimulationMode {
    SimulateV1,
    StateDiff,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrepareDebugSimulationRequest {
    pub call: DebugSimulationCall,
    pub mode: DebugSimulationMode,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DebugSimulationCall {
    pub abi: String,
    pub function: String,
    pub args: Vec<String>,
    pub address: String,
    pub from: Option<String>,
    pub block: String,
    pub value: String,
    #[serde(default)]
    pub state_overrides: Vec<super::transaction_debug::StateOverride>,
}

#[derive(Debug, Serialize)]
pub struct PreparedDebugSimulation {
    pub method: &'static str,
    pub params_json: String,
    pub data: String,
    pub output_signature: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageWatch {
    pub address: String,
    pub slot: String,
    pub label: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadDebugSimulationRequest {
    pub operation_id: i64,
    pub offset: u32,
    pub limit: u32,
    #[serde(default)]
    pub watches: Vec<StorageWatch>,
}

#[derive(Debug, Serialize)]
pub struct SimulatedCall {
    pub status: String,
    pub gas_used: String,
    pub return_data: String,
    pub revert_data: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct StateChange {
    pub address: String,
    pub field: &'static str,
    pub slot: Option<String>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub delta: Option<String>,
    pub label: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SimulatedTransfer {
    pub asset: String,
    pub from: String,
    pub to: String,
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct DebugSimulationPage {
    pub operation_id: i64,
    pub mode: DebugSimulationMode,
    pub source: &'static str,
    pub elapsed_ms: u64,
    pub calls: Vec<SimulatedCall>,
    pub changes: Vec<StateChange>,
    pub total_changes: u32,
    pub next_offset: Option<u32>,
    pub transfers: Vec<SimulatedTransfer>,
    pub artifact: Option<ArtifactRef>,
}
