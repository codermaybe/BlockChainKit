use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractTarget {
    pub id: String,
    pub chain_id: String,
    pub endpoint_fingerprint: String,
    pub address: String,
    pub name: String,
    pub abi: super::abi_directory::AbiDocument,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TargetContext {
    pub chain_id: String,
    pub endpoint: String,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveContractTarget {
    pub chain_id: String,
    pub endpoint: String,
    pub address: String,
    pub name: String,
    pub abi: String,
}
