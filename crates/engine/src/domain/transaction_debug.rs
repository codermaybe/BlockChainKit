//! ABI interpretation is evidence, never proof of the deployed contract version.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    abi_directory::{AbiDocument, AbiSource, ReadDirectoryAbiRequest},
    transaction_inspection::TransactionInspection,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartTransactionDebugRequest {
    pub request_id: String,
    pub endpoint: String,
    pub credential_ref: Option<String>,
    pub expected_network: String,
    pub hash: String,
    pub focus_address: String,
    pub abi: DebugAbiInput,
    pub trace: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<TraceAbiBindingRequest>,
}

/// Directory selections retain file provenance; inline documents are validated
/// and frozen by Native without claiming a filesystem origin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DebugAbiInput {
    Directory(ReadDirectoryAbiRequest),
    Inline(InlineDebugAbi),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InlineDebugAbi {
    pub abi: String,
}

impl From<ReadDirectoryAbiRequest> for DebugAbiInput {
    fn from(value: ReadDirectoryAbiRequest) -> Self {
        Self::Directory(value)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecodeError {
    pub kind: String,
    pub message: String,
}
impl DecodeError {
    pub fn new(kind: &str, message: &str) -> Self {
        Self {
            kind: kind.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecodedParameter {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub value: Value,
    pub indexed: bool,
    pub hashed: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecodedAbiValue {
    pub signature: String,
    pub selector: Option<String>,
    pub parameters: Vec<DecodedParameter>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum DecodeItem {
    Decoded {
        raw: String,
        decoded: DecodedAbiValue,
    },
    Error {
        raw: String,
        error: DecodeError,
    },
}
impl DecodeItem {
    pub fn error(raw: impl Into<String>, kind: &str, message: &str) -> Self {
        Self::Error {
            raw: raw.into(),
            error: DecodeError::new(kind, message),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecodedReceiptLog {
    pub raw: Value,
    pub address: Option<String>,
    pub log_index: Option<String>,
    pub topics: Vec<String>,
    pub data: Option<String>,
    pub decode: DecodeItem,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevertStatus {
    NotRequested,
    NotNeeded,
    Unavailable,
    Decoded,
    Error,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevertSource {
    TransactionTrace,
    Unavailable,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevertDiagnostic {
    pub status: RevertStatus,
    pub source: RevertSource,
    pub raw: Option<String>,
    pub decode: Option<DecodeItem>,
    pub error: Option<DecodeError>,
}
impl RevertDiagnostic {
    pub fn without_trace(status: RevertStatus) -> Self {
        Self {
            status,
            source: RevertSource::Unavailable,
            raw: None,
            decode: None,
            error: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransactionDebug {
    pub inspection: TransactionInspection,
    pub focus_address: String,
    pub abi_digest: String,
    pub abi_source: Option<AbiSource>,
    pub input: DecodeItem,
    pub events: Vec<DecodedReceiptLog>,
    pub error: RevertDiagnostic,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_trace: Option<CallTraceDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceAbiBindingRequest {
    pub address: String,
    pub abi: ReadDirectoryAbiRequest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrozenTraceAbiBinding {
    pub address: super::plan::Address,
    pub abi: AbiDocument,
    pub selection: ReadDirectoryAbiRequest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageOverride {
    pub slot: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateOverride {
    pub address: String,
    pub balance: Option<String>,
    pub nonce: Option<String>,
    pub code: Option<String>,
    #[serde(default)]
    pub state_diff: Vec<StorageOverride>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractCallDraft {
    pub function: String,
    pub args: Vec<String>,
    pub address: String,
    pub from: Option<String>,
    pub block: String,
    /// Native currency in decimal units, never a float.
    pub value: String,
    #[serde(default)]
    pub state_overrides: Vec<StateOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartCallDebugRequest {
    pub request_id: String,
    pub endpoint: String,
    pub credential_ref: Option<String>,
    pub expected_network: String,
    pub abi: DebugAbiInput,
    pub call: ContractCallDraft,
    #[serde(default)]
    pub bindings: Vec<TraceAbiBindingRequest>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallTraceFrame {
    pub path: String,
    pub call_type: String,
    pub from: String,
    pub code_address: Option<String>,
    pub context_address: Option<String>,
    pub value: Option<String>,
    pub gas: Option<String>,
    pub gas_used: Option<String>,
    pub error: Option<String>,
    pub failed_path: bool,
    pub abi_binding_address: Option<String>,
    pub abi_source: Option<AbiSource>,
    pub abi_digest: Option<String>,
    pub input: DecodeItem,
    pub output: DecodeItem,
    pub calls: Vec<CallTraceFrame>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<TraceAbiCandidate>,
    #[serde(default)]
    pub candidate_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallTraceDiagnostic {
    pub source: String,
    pub root: Option<CallTraceFrame>,
    pub frame_count: usize,
    pub error: Option<DecodeError>,
    /// Raw tracer result is retained even when the bounded projection fails.
    pub raw: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallDebugResult {
    pub focus_address: String,
    pub abi_digest: String,
    pub abi_source: Option<AbiSource>,
    pub params: Value,
    pub call_trace: CallTraceDiagnostic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrozenTraceCandidateAbi {
    pub source: AbiSource,
    pub selection: ReadDirectoryAbiRequest,
    pub selectors: Vec<super::abi_directory::AbiSelector>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceAbiCandidate {
    pub signature: String,
    pub selector: String,
    pub source: AbiSource,
    pub selection: ReadDirectoryAbiRequest,
}
