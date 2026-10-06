//! Frozen, bounded third-party reads; the selected chain is provenance, not identity proof.
use super::{
    connection::{ConnectionFamily, ConnectionProfile, canonical_profile},
    error::{StructuredError, invalid_request},
    plan::Address,
};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExplorerQuery {
    Balance,
    Transactions { page: u32, limit: u32 },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartExplorerRequest {
    pub request_id: String,
    pub endpoint: String,
    pub chain_id: String,
    pub address: String,
    pub query: ExplorerQuery,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerPlan {
    pub kind: String,
    pub endpoint: String,
    pub chain_id: String,
    pub address: String,
    pub query: ExplorerQuery,
}
impl StartExplorerRequest {
    pub fn validate(&self) -> Result<ExplorerPlan, StructuredError> {
        if self.request_id.trim().is_empty() || self.request_id.len() > 128 {
            return Err(invalid_request("request_id must be 1..=128 bytes"));
        }
        if self.chain_id.is_empty()
            || self.chain_id.len() > 20
            || !self.chain_id.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(invalid_request(
                "Explorer chain selector must be a positive decimal u64",
            ));
        }
        let chain_id = self.chain_id.parse::<u64>().map_err(|_| {
            invalid_request("Explorer chain selector must be a positive decimal u64")
        })?;
        if chain_id == 0 {
            return Err(invalid_request("Explorer chain selector must be positive"));
        }
        if let ExplorerQuery::Transactions { page, limit } = self.query
            && (!(1..=1000).contains(&page) || !(1..=500).contains(&limit))
        {
            return Err(invalid_request(
                "Explorer reads allow page 1..=1000 and limit 1..=500",
            ));
        }
        let endpoint = canonical_profile(&ConnectionProfile {
            family: ConnectionFamily::Explorer,
            endpoint: self.endpoint.clone(),
        })?
        .endpoint;
        Ok(ExplorerPlan {
            kind: "explorer_read".into(),
            endpoint,
            chain_id: chain_id.to_string(),
            address: Address::parse(&self.address)?.as_str().to_string(),
            query: self.query.clone(),
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerTransaction {
    pub hash: String,
    pub time_stamp: String,
    pub from: String,
    pub to: String,
    pub value: String,
    pub is_error: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExplorerValue {
    Balance {
        amount: String,
    },
    Transactions {
        rows: Vec<ExplorerTransaction>,
        page: u32,
        limit: u32,
    },
}
