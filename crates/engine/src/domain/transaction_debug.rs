//! ABI interpretation is evidence, never proof of the deployed contract version.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    abi_directory::{AbiSource, ReadDirectoryAbiRequest},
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
    pub abi: ReadDirectoryAbiRequest,
    pub trace: bool,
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
}
