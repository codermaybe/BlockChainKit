//! Offline local tools. Vanity history contains public metadata, never key material.
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PowerToolRequest {
    Units {
        input: String,
        decimals: u16,
        direction: UnitDirection,
    },
    Uint256 {
        left: String,
        right: String,
        operation: UintOperation,
    },
    SignedInteger {
        input: String,
        bits: u16,
        direction: SignedDirection,
    },
    RlpEncode {
        input: String,
    },
    RlpDecode {
        input: String,
    },
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitDirection {
    ToBase,
    FromBase,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UintOperation {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    Power,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignedDirection {
    ToTwosComplement,
    FromTwosComplement,
}
#[derive(Serialize)]
pub struct PowerToolResult {
    pub output: String,
    pub details: Vec<String>,
    pub warning: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignatureComponentsRequest {
    pub signature: String,
    pub digest: Option<String>,
}
#[derive(Serialize)]
pub struct SignatureComponents {
    pub r: String,
    pub s: String,
    pub v: u8,
    pub y_parity: u8,
    pub input_is_low_s: bool,
    pub recovered_address: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeriveAccountsRequest {
    pub mnemonic: String,
    #[serde(default)]
    pub passphrase: String,
}
impl Drop for DeriveAccountsRequest {
    fn drop(&mut self) {
        self.mnemonic.zeroize();
        self.passphrase.zeroize();
    }
}
#[derive(Serialize)]
pub struct EphemeralAccount {
    pub path: String,
    pub address: String,
}
#[derive(Serialize)]
pub struct DerivedAccounts {
    pub accounts: Vec<EphemeralAccount>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VanityRequest {
    pub request_id: String,
    pub prefix: String,
    pub suffix: String,
    pub workers: usize,
    pub max_attempts: String,
    pub timeout_seconds: u64,
}
#[derive(Serialize)]
pub struct VanityStarted {
    pub job_id: String,
}
#[derive(Serialize)]
pub struct VanityProgress {
    pub job_id: String,
    pub status: String,
    pub attempts: String,
    pub elapsed_ms: u64,
    pub address: Option<String>,
    pub private_key: Option<String>,
    pub error: Option<String>,
}
impl Drop for VanityProgress {
    fn drop(&mut self) {
        if let Some(key) = &mut self.private_key {
            key.zeroize();
        }
    }
}
