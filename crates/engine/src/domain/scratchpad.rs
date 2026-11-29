//! Bounded, local-only codec requests. No operations, network, or secrets.
use serde::{Deserialize, Serialize};

mod local_evm;
pub use local_evm::*;

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScratchpadRequest {
    Hash {
        input: String,
        encoding: HashEncoding,
    },
    Convert {
        input: String,
        encoding: ByteEncoding,
    },
    Checksum {
        input: String,
    },
    Timestamp {
        input: String,
        encoding: TimeEncoding,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HashEncoding {
    Utf8,
    Hex,
    Function,
    Event,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ByteEncoding {
    Utf8,
    Hex,
    Bytes32,
    Decimal,
    Base64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeEncoding {
    Seconds,
    Milliseconds,
    Utc,
}

#[derive(Debug, Serialize)]
pub struct ScratchpadResult {
    pub fields: Vec<ScratchpadField>,
}

#[derive(Debug, Serialize)]
pub struct ScratchpadField {
    pub name: String,
    pub value: String,
}
