//! Bounded, local EVM draft tools. No network, secret, or durable operation.
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DescribeAbiRequest {
    pub abi: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct AbiParameter {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AbiFunction {
    pub name: String,
    pub signature: String,
    pub selector: String,
    pub inputs: Vec<AbiParameter>,
    pub outputs: Vec<AbiParameter>,
    pub state_mutability: String,
    pub is_read_only: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct AbiEventParameter {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub indexed: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct AbiEvent {
    pub name: String,
    pub signature: String,
    pub inputs: Vec<AbiEventParameter>,
    pub anonymous: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct AbiDescription {
    pub functions: Vec<AbiFunction>,
    pub events: Vec<AbiEvent>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvmUnit {
    Wei,
    Gwei,
    Ether,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConvertUnitsRequest {
    pub value: String,
    pub unit: EvmUnit,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct EvmUnits {
    pub wei: String,
    pub gwei: String,
    pub ether: String,
}

/// The selected layout is explicit: raw parameters and outputs have no selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AbiCodecMode {
    Calldata,
    Parameters,
    Output,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DescribeCodecRequest {
    pub signature: String,
    pub mode: AbiCodecMode,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct AbiCodecSchema {
    pub signature: String,
    pub name: String,
    pub selector: String,
    pub mode: AbiCodecMode,
    pub inputs: Vec<AbiParameter>,
    pub outputs: Vec<AbiParameter>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EncodeAbiRequest {
    pub signature: String,
    pub mode: AbiCodecMode,
    pub args: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecodeAbiRequest {
    pub signature: String,
    pub mode: AbiCodecMode,
    pub data: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct AbiCodecParameter {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub value: serde_json::Value,
    /// Lossless editable input, including JSON escaping for strings/containers.
    pub input: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct AbiCodecResult {
    pub schema: AbiCodecSchema,
    pub data: String,
    pub canonical_data: String,
    pub parameters: Vec<AbiCodecParameter>,
}
