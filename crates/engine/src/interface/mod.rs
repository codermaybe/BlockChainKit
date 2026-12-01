//! Versioned, transport-neutral DTO boundary (prototype evidence for
//! ticket #13). The Tauri adapter maps these 1:1 to commands/events; it adds
//! no business logic. TypeScript mirrors in `src/native/types.ts` are
//! hand-written for the prototype (repository-structure §9 default).

use serde::{Deserialize, Serialize};
use serde_json::Value;

mod artifacts;
pub mod chain_inspector;
pub mod contract_workbench;
mod local_tools;
pub mod rpc_console;
pub mod signatures;
pub mod debug_simulation;
pub mod storage_layout;
pub mod contract_resolver;
pub mod power_tools;
pub use artifacts::{ArtifactEncodingDto, ArtifactPageDto, ArtifactPageRequest, artifact_page_dto};
pub use local_tools::{
    Base64Content, Base64DecodeDto, Base64DecodeRequest, calculate_storage_slot, decode_base64,
    decode_raw_transaction, predict_deployment_address, read_draft_text, run_scratchpad,
};

use crate::domain::error::StructuredError;
use crate::domain::operation::{
    AdapterKind, OperationRecord, OperationState, ReadKind, ReadResult,
};
use crate::domain::plan::{RawAdapterSpec, RawMethod, Scenario};
use crate::domain::trace::{TraceEntry, TraceKind, TracePage};
use crate::engine::{CancelOutcome, EngineEvent, StartRequest};

/// Exact protocol handshake between bundled Interaction Layer and Native
/// Core (architecture-plan B14): versions must match exactly; there is no
/// compatibility matrix.
pub const PROTOCOL_VERSION: u32 = 16;
pub const CORE_IDENTITY: &str = "blockchainkit-native-core";
pub const CAPABILITY_ACCOUNT_INSPECTION: &str = "account-inspection";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandshakeDto {
    pub protocol: u32,
    pub core: String,
    pub capabilities: Vec<String>,
}

pub fn handshake() -> HandshakeDto {
    HandshakeDto {
        protocol: PROTOCOL_VERSION,
        core: CORE_IDENTITY.to_string(),
        capabilities: vec![
            CAPABILITY_ACCOUNT_INSPECTION.to_string(),
            "evm-write".into(),
            "evm-advanced-transfers".into(),
            "rpc-inspection".into(),
            "evm-write-batch".into(),
            "evm-read-batch".into(),
            "evm-log-observation".into(),
            "evm-write-preparation".into(),
            "connection-credentials".into(),
            "explorer-read".into(),
            "solana-read-batch".into(),
            "solana-inspection".into(),
            "evm-draft-tools".into(),
            "evm-diagnostics".into(),
            "evm-abi-codec".into(),
            "managed-artifact-read".into(),
            "evm-delegation".into(),
            "evm-delegation-revocation".into(),
            "evm-transaction-inspection".into(),
            "evm-pending-transactions".into(),
            "local-base64-decode".into(),
            "local-scratchpad".into(),
            "local-draft-text".into(),
            "evm-chain-inspector".into(),
            "evm-contract-workbench".into(),
            "evm-rpc-console".into(),
            "local-abi-directory".into(),
            "evm-transaction-debug".into(),
            "evm-message-signatures".into(),
            "evm-transaction-rescue".into(),
            "local-evm-inspection".into(),
            "evm-call-trace".into(),
            "evm-state-overrides".into(),
            "local-deployment-discovery".into(),
            "rpc-console-workbench".into(),
            "local-address-labels".into(),
            "saved-contract-targets".into(),
            "inline-debug-abi".into(),
            "evm-debug-simulation".into(),
            "local-abi-watch".into(),
            "local-storage-layout".into(),
            "local-contract-resolution".into(),
            "local-power-tools".into(),
            "native-debug-clipboard".into(),
        ],
    }
}

// ---------------------------------------------------------------------------
// Start request
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MethodDto {
    TransactionInspection {
        hash: String,
    },
    RpcRead {
        method: String,
        params: Value,
    },
    ChainId,
    Balance {
        address: String,
    },
    Delegation {
        address: String,
    },
    TransactionCount {
        address: String,
    },
    ContractCall {
        to: String,
        abi: String,
        function: String,
        args: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScenarioDto {
    Success {
        delay_ms: u64,
        value_hex: String,
        chain_id: String,
    },
    RpcError {
        delay_ms: u64,
        code: i64,
        message: String,
        chain_id: String,
    },
    Malformed {
        delay_ms: u64,
        body: String,
        chain_id: String,
    },
    Hang {
        chain_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AdapterDto {
    Fake {
        scenario: ScenarioDto,
    },
    JsonRpc {
        endpoint: String,
        credential_ref: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StartDto {
    pub request_id: String,
    pub adapter: AdapterDto,
    pub method: MethodDto,
    pub expected_network: Option<String>,
    pub source_operation_id: Option<i64>,
}

impl From<ScenarioDto> for Scenario {
    fn from(dto: ScenarioDto) -> Self {
        match dto {
            ScenarioDto::Success {
                delay_ms,
                value_hex,
                chain_id,
            } => Scenario::Success {
                delay_ms,
                value_hex,
                chain_id,
            },
            ScenarioDto::RpcError {
                delay_ms,
                code,
                message,
                chain_id,
            } => Scenario::RpcError {
                delay_ms,
                code,
                message,
                chain_id,
            },
            ScenarioDto::Malformed {
                delay_ms,
                body,
                chain_id,
            } => Scenario::Malformed {
                delay_ms,
                body,
                chain_id,
            },
            ScenarioDto::Hang { chain_id } => Scenario::Hang { chain_id },
        }
    }
}

impl From<Scenario> for ScenarioDto {
    fn from(scenario: Scenario) -> Self {
        match scenario {
            Scenario::Success {
                delay_ms,
                value_hex,
                chain_id,
            } => ScenarioDto::Success {
                delay_ms,
                value_hex,
                chain_id,
            },
            Scenario::RpcError {
                delay_ms,
                code,
                message,
                chain_id,
            } => ScenarioDto::RpcError {
                delay_ms,
                code,
                message,
                chain_id,
            },
            Scenario::Malformed {
                delay_ms,
                body,
                chain_id,
            } => ScenarioDto::Malformed {
                delay_ms,
                body,
                chain_id,
            },
            Scenario::Hang { chain_id } => ScenarioDto::Hang { chain_id },
        }
    }
}

/// Map the wire form to the engine request. Shape mapping only — semantic
/// validation belongs to the engine (code-constraints §3).
pub fn start_request_from_dto(dto: StartDto) -> StartRequest {
    let adapter = match dto.adapter {
        AdapterDto::Fake { scenario } => RawAdapterSpec::Fake {
            scenario: scenario.into(),
        },
        AdapterDto::JsonRpc {
            endpoint,
            credential_ref,
        } => RawAdapterSpec::JsonRpc {
            endpoint,
            credential_ref,
        },
    };
    let method = match dto.method {
        MethodDto::RpcRead { method, params } => RawMethod::RpcRead { method, params },
        MethodDto::ChainId => RawMethod::ChainId,
        MethodDto::Balance { address } => RawMethod::Balance { address },
        MethodDto::Delegation { address } => RawMethod::Delegation { address },
        MethodDto::TransactionInspection { hash } => RawMethod::TransactionInspection { hash },
        MethodDto::TransactionCount { address } => RawMethod::TransactionCount { address },
        MethodDto::ContractCall {
            to,
            abi,
            function,
            args,
        } => RawMethod::ContractCall {
            to,
            abi,
            function,
            args,
        },
    };
    StartRequest {
        request_id: dto.request_id,
        adapter,
        method,
        expected_network: dto.expected_network,
        source_operation_id: dto
            .source_operation_id
            .map(crate::domain::operation::OperationId),
    }
}

// ---------------------------------------------------------------------------
// Results
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtifactDto {
    pub id: i64,
    pub sha256: String,
    pub size: u64,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadResultDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_debug: Option<crate::domain::transaction_debug::CallDebugResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transaction_rescue: Option<crate::domain::transaction_rescue::TransactionRescue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transaction_debug: Option<crate::domain::transaction_debug::TransactionDebug>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transaction_inspection:
        Option<crate::domain::transaction_inspection::TransactionInspection>,
    pub kind: String,
    pub value: String,
    pub raw_size: u64,
    pub artifact: Option<ArtifactDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delegation: Option<crate::domain::delegation::DelegationObservation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revocation: Option<RevocationOutcomeDto>,
}

/// Receipt execution and receipt-block account state are independent facts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RevocationOutcomeDto {
    pub transaction_hash: String,
    pub execution_success: bool,
    pub receipt_block_number: String,
    pub receipt_block_hash: String,
    pub delegation: Option<crate::domain::delegation::DelegationObservation>,
    pub verification_error: Option<ErrorDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceLineDto {
    pub origin: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorDto {
    pub code: String,
    pub message: String,
    pub detail: Value,
    pub sources: Vec<SourceLineDto>,
}

impl ErrorDto {
    /// Wire form of any engine failure. `code` is a stable string; control
    /// flow may key on it, rendering never parses `message`.
    pub fn from_structured(error: &StructuredError) -> Self {
        Self {
            code: serde_json::to_value(error.code)
                .ok()
                .and_then(|value| value.as_str().map(str::to_string))
                .unwrap_or_else(|| "unknown".to_string()),
            message: error.message.clone(),
            detail: error.detail.clone(),
            sources: error
                .sources
                .iter()
                .map(|line| SourceLineDto {
                    origin: line.origin.clone(),
                    text: line.text.clone(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationDto {
    pub id: i64,
    pub request_id: String,
    pub plan_digest: String,
    pub plan_snapshot: Value,
    pub state: String,
    pub effect_class: String,
    pub adapter_kind: String,
    pub observed_chain_id: Option<String>,
    pub result: Option<ReadResultDto>,
    pub error: Option<ErrorDto>,
    pub source_operation_id: Option<i64>,
    pub last_event_seq: i64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BatchDto {
    pub operation: OperationDto,
    pub children: Vec<OperationDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BalanceRowDto {
    pub operation_id: i64,
    pub address: String,
    pub state: String,
    pub raw_value: Option<String>,
    pub display_value: Option<String>,
    pub error: Option<ErrorDto>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticRowDto {
    pub operation_id: i64,
    pub key: String,
    pub state: String,
    pub observed_chain_id: Option<String>,
    pub values: Vec<crate::domain::diagnostics::DiagnosticValue>,
    pub error: Option<ErrorDto>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContractReadRowDto {
    pub operation_id: i64,
    pub row_index: usize,
    pub args: Vec<String>,
    pub state: String,
    pub value: Option<String>,
    pub error: Option<ErrorDto>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadBatchDto {
    pub operation: OperationDto,
    pub children: Vec<OperationDto>,
    pub symbol: Option<String>,
    pub decimals: Option<u8>,
    pub rows: Vec<BalanceRowDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostics: Option<Vec<DiagnosticRowDto>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_rows: Option<Vec<ContractReadRowDto>>,
}
pub fn read_batch_dto(
    batch: &crate::domain::batch::BatchRecord,
) -> Result<ReadBatchDto, StructuredError> {
    use crate::domain::read_batch::{ReadAsset, ReadBatchPlan, format_units};
    let plan: ReadBatchPlan = serde_json::from_value(batch.operation.plan_snapshot.clone())
        .map_err(|_| {
            crate::domain::error::invalid_request("read batch projection has an invalid plan")
        })?;
    if let ReadAsset::ContractCalls { rows, .. } = &plan.asset {
        if rows.len() != batch.children.len() {
            return Err(crate::domain::error::invalid_request(
                "contract batch child count is invalid",
            ));
        }
        let contract_rows = rows
            .iter()
            .zip(&batch.children)
            .enumerate()
            .map(|(index, (args, child))| ContractReadRowDto {
                operation_id: child.id.0,
                row_index: index + 1,
                args: args.clone(),
                state: child.state.as_str().into(),
                value: child
                    .result
                    .as_ref()
                    .filter(|result| {
                        child.state == OperationState::Succeeded
                            && result.kind == ReadKind::ContractCall
                    })
                    .map(|result| result.value.clone()),
                error: child.error.as_ref().map(ErrorDto::from_structured),
            })
            .collect();
        return Ok(ReadBatchDto {
            operation: operation_dto(&batch.operation),
            children: batch.children.iter().map(operation_dto).collect(),
            symbol: None,
            decimals: None,
            rows: vec![],
            diagnostics: None,
            contract_rows: Some(contract_rows),
        });
    }
    if matches!(
        plan.asset,
        ReadAsset::NetworkData | ReadAsset::AccountInspection
    ) {
        use crate::domain::diagnostics::DiagnosticValue;
        let diagnostics = batch
            .children
            .iter()
            .enumerate()
            .map(|(index, child)| {
                let key = match &plan
                    .children
                    .get(index)
                    .ok_or_else(|| {
                        crate::domain::error::invalid_request("diagnostic child missing")
                    })?
                    .method
                {
                    crate::domain::plan::InspectionMethod::DiagnosticRead { query } => {
                        query.key().into()
                    }
                    crate::domain::plan::InspectionMethod::Balance(_) => "balance".into(),
                    crate::domain::plan::InspectionMethod::TransactionCount(_) => {
                        "transaction_count".into()
                    }
                    _ => {
                        return Err(crate::domain::error::invalid_request(
                            "diagnostic child method invalid",
                        ));
                    }
                };
                let values = if child.state == OperationState::Succeeded {
                    let result = child.result.as_ref().ok_or_else(|| {
                        crate::domain::error::invalid_request("diagnostic result missing")
                    })?;
                    if result.kind == ReadKind::Diagnostic {
                        serde_json::from_str(&result.value).map_err(|_| {
                            crate::domain::error::invalid_request("diagnostic result invalid")
                        })?
                    } else if result.kind == ReadKind::Balance {
                        vec![
                            DiagnosticValue {
                                name: "balance".into(),
                                value: format_units(&result.value, 18).ok_or_else(|| {
                                    crate::domain::error::invalid_request(
                                        "account balance result invalid",
                                    )
                                })?,
                                unit: "native".into(),
                            },
                            DiagnosticValue {
                                name: "balance_raw".into(),
                                value: result.value.clone(),
                                unit: "Wei".into(),
                            },
                        ]
                    } else if result.kind == ReadKind::TransactionCount {
                        vec![DiagnosticValue {
                            name: "transaction_count".into(),
                            value: result.value.clone(),
                            unit: "".into(),
                        }]
                    } else {
                        return Err(crate::domain::error::invalid_request(
                            "diagnostic result kind invalid",
                        ));
                    }
                } else {
                    vec![]
                };
                Ok(DiagnosticRowDto {
                    operation_id: child.id.0,
                    key,
                    state: child.state.as_str().into(),
                    observed_chain_id: child.observed_chain_id.clone(),
                    values,
                    error: child.error.as_ref().map(ErrorDto::from_structured),
                })
            })
            .collect::<Result<Vec<_>, StructuredError>>()?;
        return Ok(ReadBatchDto {
            operation: operation_dto(&batch.operation),
            children: batch.children.iter().map(operation_dto).collect(),
            symbol: None,
            decimals: None,
            rows: vec![],
            diagnostics: Some(diagnostics),
            contract_rows: None,
        });
    }
    let value = |index: usize| {
        batch
            .children
            .get(index)
            .filter(|child| child.state == OperationState::Succeeded)
            .and_then(|child| child.result.as_ref())
            .map(|result| result.value.clone())
    };
    let (offset, symbol, decimals) = match plan.asset {
        ReadAsset::NetworkData | ReadAsset::AccountInspection | ReadAsset::ContractCalls { .. } => {
            return Err(crate::domain::error::invalid_request(
                "diagnostic projection invalid",
            ));
        }
        ReadAsset::Native => (0, None, Some(18)),
        ReadAsset::Erc20 { .. } => (
            2,
            value(0).filter(|value| value.len() <= 256),
            value(1).and_then(|value| value.parse::<u8>().ok()),
        ),
    };
    let rows = plan
        .addresses
        .iter()
        .zip(batch.children.iter().skip(offset))
        .map(|(address, child)| {
            let raw_value = child
                .result
                .as_ref()
                .filter(|_| child.state == OperationState::Succeeded)
                .map(|result| result.value.clone());
            BalanceRowDto {
                operation_id: child.id.0,
                address: address.as_str().into(),
                state: child.state.as_str().into(),
                display_value: raw_value
                    .as_deref()
                    .zip(decimals)
                    .and_then(|(value, decimals)| format_units(value, decimals)),
                raw_value,
                error: child.error.as_ref().map(ErrorDto::from_structured),
            }
        })
        .collect();
    Ok(ReadBatchDto {
        operation: operation_dto(&batch.operation),
        children: batch.children.iter().map(operation_dto).collect(),
        symbol,
        decimals,
        rows,
        diagnostics: None,
        contract_rows: None,
    })
}
pub fn batch_dto(batch: &crate::domain::batch::BatchRecord) -> BatchDto {
    BatchDto {
        operation: operation_dto(&batch.operation),
        children: batch.children.iter().map(operation_dto).collect(),
    }
}

pub fn operation_dto(record: &OperationRecord) -> OperationDto {
    OperationDto {
        id: record.id.0,
        request_id: record.request_id.clone(),
        plan_digest: record.plan_digest.clone(),
        plan_snapshot: record.plan_snapshot.clone(),
        state: record.state.as_str().to_string(),
        effect_class: record.effect_class.as_str().to_string(),
        adapter_kind: record.adapter_kind.as_str().to_string(),
        observed_chain_id: record.observed_chain_id.clone(),
        result: record.result.as_ref().map(read_result_dto),
        error: record.error.as_ref().map(ErrorDto::from_structured),
        source_operation_id: record.source_operation_id.map(|op| op.0),
        last_event_seq: record.last_event_seq,
        created_at_ms: record.created_at_ms,
        updated_at_ms: record.updated_at_ms,
    }
}

fn read_result_dto(result: &ReadResult) -> ReadResultDto {
    ReadResultDto {
        call_debug: if result.kind == ReadKind::CallDebug {
            serde_json::from_str(&result.value).ok()
        } else {
            None
        },
        transaction_rescue: if result.kind == ReadKind::TransactionRescue {
            serde_json::from_str(&result.value).ok()
        } else {
            None
        },
        transaction_debug: if result.kind == ReadKind::TransactionDebug {
            serde_json::from_str(&result.value).ok()
        } else {
            None
        },
        transaction_inspection: if result.kind == ReadKind::TransactionInspection {
            serde_json::from_str(&result.value).ok()
        } else {
            None
        },
        kind: match result.kind {
            ReadKind::TransactionRescue => "transaction_rescue",
            ReadKind::Signature => "signature",
            ReadKind::TransactionInspection => "transaction_inspection",
            ReadKind::TransactionDebug => "transaction_debug",
            ReadKind::CallDebug => "call_debug",
            ReadKind::PendingObservation => "pending_observation",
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
            ReadKind::Delegation => "delegation",
            ReadKind::DelegationRevocation => "delegation_revocation",
        }
        .to_string(),
        value: result.value.clone(),
        raw_size: result.raw_size,
        artifact: result.artifact.as_ref().map(|artifact| ArtifactDto {
            id: artifact.id,
            sha256: artifact.sha256.clone(),
            size: artifact.size,
            kind: artifact.kind.clone(),
        }),
        delegation: if result.kind == ReadKind::Delegation {
            serde_json::from_str(&result.value).ok()
        } else {
            None
        },
        revocation: if result.kind == ReadKind::DelegationRevocation {
            serde_json::from_str::<crate::domain::write::RevocationOutcome>(&result.value)
                .ok()
                .map(|outcome| RevocationOutcomeDto {
                    transaction_hash: outcome.transaction_hash,
                    execution_success: outcome.execution_success,
                    receipt_block_number: outcome.receipt_block_number,
                    receipt_block_hash: outcome.receipt_block_hash,
                    delegation: outcome.delegation,
                    verification_error: outcome
                        .verification_error
                        .as_ref()
                        .map(ErrorDto::from_structured),
                })
        } else {
            None
        },
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CancelDto {
    pub operation: OperationDto,
    pub applied: bool,
    pub already_requested: bool,
    pub already_terminal: bool,
    pub too_late: bool,
}

pub fn cancel_dto(outcome: &CancelOutcome) -> CancelDto {
    let (record, applied, already_requested, already_terminal, too_late) = match outcome {
        CancelOutcome::Applied(record) => (record, true, false, false, false),
        CancelOutcome::AlreadyRequested(record) => (record, false, true, false, false),
        CancelOutcome::AlreadyTerminal(record) => (record, false, false, true, false),
        CancelOutcome::TooLate(record) => (record, false, false, false, true),
    };
    CancelDto {
        operation: operation_dto(record),
        applied,
        already_requested,
        already_terminal,
        too_late,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceEntryDto {
    pub seq: i64,
    pub at_ms: i64,
    pub kind: String,
    pub detail: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TracePageDto {
    pub operation_id: i64,
    pub entries: Vec<TraceEntryDto>,
    pub next_after: Option<i64>,
}

pub fn trace_page_dto(page: &TracePage) -> TracePageDto {
    TracePageDto {
        operation_id: page.operation_id.0,
        entries: page
            .entries
            .iter()
            .map(|entry: &TraceEntry| TraceEntryDto {
                seq: entry.seq,
                at_ms: entry.at_ms,
                kind: entry.kind.as_str().to_string(),
                detail: entry.detail.clone(),
            })
            .collect(),
        next_after: page.next_after,
    }
}

/// Bounded notification; the durable journal is authoritative. Clients
/// rebuild from snapshots + sequence cursors after any loss.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineEventDto {
    pub operation_id: i64,
    pub seq: i64,
    pub state: String,
}

pub fn engine_event_dto(event: &EngineEvent) -> EngineEventDto {
    EngineEventDto {
        operation_id: event.operation.0,
        seq: event.seq,
        state: event.state.as_str().to_string(),
    }
}

/// Adapter kind label used by the UI to explain which adapter family a
/// record came from.
pub fn adapter_kind_label(kind: AdapterKind) -> &'static str {
    kind.as_str()
}

/// Re-export the state string helper for the Tauri adapter's state mapping.
pub fn state_label(state: OperationState) -> &'static str {
    state.as_str()
}

// TraceKind string is needed by contract fixtures; expose it for tests.
pub fn trace_kind_label(kind: TraceKind) -> &'static str {
    kind.as_str()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingObservationDto {
    pub operation: OperationDto,
    pub checkpoint: crate::domain::pending::PendingCheckpoint,
}
pub fn pending_observation_dto(
    record: &OperationRecord,
) -> Result<PendingObservationDto, StructuredError> {
    let checkpoint = match &record.result {
        Some(result) if result.kind == ReadKind::PendingObservation => {
            serde_json::from_str(&result.value).map_err(|_| {
                crate::domain::error::invalid_request("pending observation checkpoint is invalid")
            })?
        }
        None => crate::domain::pending::PendingCheckpoint::default(),
        _ => {
            return Err(crate::domain::error::invalid_request(
                "operation is not a pending observation",
            ));
        }
    };
    Ok(PendingObservationDto {
        operation: operation_dto(record),
        checkpoint,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObservationDto {
    pub operation: OperationDto,
    pub checkpoint: crate::domain::observation::ObservationCheckpoint,
}
pub fn observation_dto(record: &OperationRecord) -> Result<ObservationDto, StructuredError> {
    let checkpoint = match &record.result {
        Some(result) => serde_json::from_str(&result.value).map_err(|_| {
            crate::domain::error::invalid_request(
                "observation projection contains an invalid checkpoint",
            )
        })?,
        None => crate::domain::observation::ObservationCheckpoint::default(),
    };
    Ok(ObservationDto {
        operation: operation_dto(record),
        checkpoint,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolanaBalanceRowDto {
    pub operation_id: i64,
    pub address: String,
    pub state: String,
    pub raw_value: Option<String>,
    pub display_value: Option<String>,
    pub slot: Option<String>,
    pub genesis_hash: Option<String>,
    pub account_count: Option<u32>,
    pub program: Option<crate::domain::solana::TokenProgram>,
    pub error: Option<ErrorDto>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolanaBatchDto {
    pub operation: OperationDto,
    pub children: Vec<OperationDto>,
    pub metadata: Option<crate::domain::solana::MintMetadata>,
    pub rows: Vec<SolanaBalanceRowDto>,
    pub observed_genesis_hash: Option<String>,
}
pub fn solana_batch_dto(
    batch: &crate::domain::batch::BatchRecord,
) -> Result<SolanaBatchDto, StructuredError> {
    use crate::domain::{
        read_batch::format_units,
        solana::{SolanaAsset, SolanaBatchPlan, SolanaReadValue},
    };
    let plan: SolanaBatchPlan = serde_json::from_value(batch.operation.plan_snapshot.clone())
        .map_err(|_| {
            crate::domain::error::invalid_request("Solana batch projection has an invalid plan")
        })?;
    let value = |child: &OperationRecord| -> Result<Option<SolanaReadValue>, StructuredError> {
        if child.state != OperationState::Succeeded {
            return Ok(None);
        }
        let result = child
            .result
            .as_ref()
            .filter(|result| result.kind == ReadKind::Solana)
            .ok_or_else(|| {
                crate::domain::error::invalid_request("completed Solana read has no typed result")
            })?;
        serde_json::from_str(&result.value)
            .map(Some)
            .map_err(|_| crate::domain::error::invalid_request("Solana result cannot be decoded"))
    };
    let offset = usize::from(matches!(plan.asset, SolanaAsset::Spl { .. }));
    let metadata = if offset == 1 {
        match batch.children.first().map(value).transpose()?.flatten() {
            Some(SolanaReadValue::Mint { metadata, .. }) => Some(metadata),
            _ => None,
        }
    } else {
        None
    };
    let rows = plan
        .addresses
        .iter()
        .zip(batch.children.iter().skip(offset))
        .map(|(address, child)| {
            let balance = value(child)?;
            let mut row = SolanaBalanceRowDto {
                operation_id: child.id.0,
                address: address.clone(),
                state: child.state.as_str().into(),
                raw_value: None,
                display_value: None,
                slot: None,
                genesis_hash: None,
                account_count: None,
                program: None,
                error: child.error.as_ref().map(ErrorDto::from_structured),
            };
            if let Some(SolanaReadValue::Balance {
                genesis_hash,
                slot,
                amount,
                decimals,
                account_count,
                program,
            }) = balance
            {
                row.display_value = format_units(&amount, decimals);
                row.raw_value = Some(amount);
                row.slot = Some(slot);
                row.genesis_hash = Some(genesis_hash);
                row.account_count = account_count;
                row.program = program;
            }
            Ok(row)
        })
        .collect::<Result<Vec<_>, StructuredError>>()?;
    let observed_genesis_hash = rows
        .iter()
        .find_map(|row| row.genesis_hash.clone())
        .or_else(|| {
            batch
                .children
                .first()
                .and_then(|child| value(child).ok().flatten())
                .map(|result| match result {
                    SolanaReadValue::Mint { genesis_hash, .. }
                    | SolanaReadValue::Balance { genesis_hash, .. } => genesis_hash,
                })
        });
    Ok(SolanaBatchDto {
        operation: operation_dto(&batch.operation),
        children: batch.children.iter().map(operation_dto).collect(),
        metadata,
        rows,
        observed_genesis_hash,
    })
}

/// Local bounded tools do not create Operations or access a connection.
pub fn describe_evm_abi(
    request: crate::domain::evm_tools::DescribeAbiRequest,
) -> Result<crate::domain::evm_tools::AbiDescription, StructuredError> {
    crate::adapters::evm_abi::describe_abi(&request.abi)
}
pub fn convert_evm_units(
    request: crate::domain::evm_tools::ConvertUnitsRequest,
) -> Result<crate::domain::evm_tools::EvmUnits, StructuredError> {
    crate::adapters::evm_units::convert_units(request)
}

/// Local ABI codecs have bounded input/output and never access a connection or create Operations.
pub fn describe_evm_codec_signature(
    request: crate::domain::evm_tools::DescribeCodecRequest,
) -> Result<crate::domain::evm_tools::AbiCodecSchema, StructuredError> {
    crate::adapters::evm_codec::describe(request)
}
pub fn encode_evm_abi(
    request: crate::domain::evm_tools::EncodeAbiRequest,
) -> Result<crate::domain::evm_tools::AbiCodecResult, StructuredError> {
    crate::adapters::evm_codec::encode(request)
}
pub fn decode_evm_abi(
    request: crate::domain::evm_tools::DecodeAbiRequest,
) -> Result<crate::domain::evm_tools::AbiCodecResult, StructuredError> {
    crate::adapters::evm_codec::decode(request)
}
