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
