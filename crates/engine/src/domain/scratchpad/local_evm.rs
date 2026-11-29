//! Public local calculation DTOs. Integer quantities stay decimal strings across IPC.
use super::ScratchpadField;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StorageSlotRequest {
    Mapping {
        slot: String,
        keys: Vec<StorageKey>,
    },
    DynamicArray {
        slot: String,
        index: String,
        layout: ArrayElementLayout,
    },
    Erc7201 {
        namespace: String,
    },
}
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StorageKey {
    Address { value: String },
    Uint256 { value: String },
    Bytes32 { value: String },
}
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArrayElementLayout {
    Packed { bits: String },
    Words { words: String, word_offset: String },
}
#[derive(Debug, Serialize)]
pub struct StorageSlotResult {
    pub slot: String,
    pub slot_hex: String,
    pub byte_offset: String,
    pub bit_offset: String,
    pub bit_width: Option<String>,
    pub formula: String,
    pub steps: Vec<ScratchpadField>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DeploymentAddressRequest {
    Create {
        deployer: String,
        nonce: String,
    },
    Create2 {
        deployer: String,
        salt: String,
        init_code: InitCode,
    },
}
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum InitCode {
    Bytes { value: String },
    Hash { value: String },
}
#[derive(Debug, Serialize)]
pub struct DeploymentAddressResult {
    pub scheme: String,
    pub address: String,
    pub deployer: String,
    pub nonce: Option<String>,
    pub salt: Option<String>,
    pub init_code_hash: Option<String>,
    pub formula: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawTransactionRequest {
    pub raw: String,
}
#[derive(Debug, Serialize)]
pub struct RawTransactionResult {
    pub transaction_type: u8,
    pub hash: String,
    pub sender: String,
    pub signature_valid: bool,
    pub signature_low_s: bool,
    pub chain_id: Option<String>,
    pub nonce: String,
    pub to: Option<String>,
    pub value: String,
    pub gas_limit: String,
    pub gas_price: Option<String>,
    pub max_fee_per_gas: Option<String>,
    pub max_priority_fee_per_gas: Option<String>,
    pub max_fee_per_blob_gas: Option<String>,
    pub input: String,
    pub access_list: Vec<RawAccessListItem>,
    pub blob_versioned_hashes: Vec<String>,
    pub authorizations: Vec<RawAuthorization>,
    pub signature: RawSignature,
    pub encoded_bytes: String,
    pub warnings: Vec<String>,
}
#[derive(Debug, Serialize)]
pub struct RawAccessListItem {
    pub address: String,
    pub storage_keys: Vec<String>,
}
#[derive(Debug, Serialize)]
pub struct RawSignature {
    pub r: String,
    pub s: String,
    pub y_parity: String,
}
#[derive(Debug, Serialize)]
pub struct RawAuthorization {
    pub chain_id: String,
    pub address: String,
    pub nonce: String,
    pub signer: Option<String>,
    pub signature_valid: bool,
    pub signature_error: Option<String>,
    pub signature: RawSignature,
}
