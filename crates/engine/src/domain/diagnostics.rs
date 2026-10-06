//! Fixed network diagnostic reads; one request, one typed child result.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticQuery {
    LatestBlock,
    GasPrice,
    PriorityFee,
}
impl DiagnosticQuery {
    pub fn key(self) -> &'static str {
        match self {
            Self::LatestBlock => "latest_block",
            Self::GasPrice => "gas_price",
            Self::PriorityFee => "priority_fee",
        }
    }
    pub fn rpc_method(self) -> &'static str {
        match self {
            Self::LatestBlock => "eth_getBlockByNumber",
            Self::GasPrice => "eth_gasPrice",
            Self::PriorityFee => "eth_maxPriorityFeePerGas",
        }
    }
    pub fn params(self) -> Value {
        match self {
            Self::LatestBlock => json!(["latest", false]),
            _ => json!([]),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticValue {
    pub name: String,
    pub value: String,
    pub unit: String,
}
