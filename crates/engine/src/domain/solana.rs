//! Solana read plans: base58 accounts/genesis, slots, native lamports and SPL programs.
use super::{
    error::{StructuredError, invalid_request},
    operation::OperationRecord,
};
use serde::{Deserialize, Serialize};
pub const MAX_SOLANA_ADDRESSES: usize = 50;
pub const MAX_TOKEN_ACCOUNTS: usize = 1000;
pub const TOKEN_PROGRAM: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
pub const TOKEN_2022_PROGRAM: &str = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb";
pub fn base58_32(input: &str) -> Result<String, StructuredError> {
    let value = input.trim();
    if !(32..=44).contains(&value.len())
        || bs58::decode(value)
            .into_vec()
            .map_or(true, |bytes| bytes.len() != 32)
    {
        return Err(invalid_request(
            "Solana account or genesis must be a base58-encoded 32-byte value",
        ));
    }
    Ok(value.into())
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SolanaAsset {
    Sol,
    Spl { mint: String },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartSolanaBatchRequest {
    pub request_id: String,
    pub endpoint: String,
    pub expected_genesis_hash: String,
    pub addresses: Vec<String>,
    pub asset: SolanaAsset,
    pub concurrency: u8,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SolanaRead {
    Mint { mint: String },
    Balance { owner: String },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolanaChildPlan {
    pub kind: String,
    pub batch_request_id: String,
    pub endpoint: String,
    pub expected_genesis_hash: String,
    pub commitment: String,
    pub asset: SolanaAsset,
    pub read: SolanaRead,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolanaBatchPlan {
    pub kind: String,
    pub endpoint: String,
    pub expected_genesis_hash: String,
    pub commitment: String,
    pub asset: SolanaAsset,
    pub addresses: Vec<String>,
    pub concurrency: u8,
    pub children: Vec<SolanaChildPlan>,
}
impl StartSolanaBatchRequest {
    pub fn validate(&self, endpoint: String) -> Result<SolanaBatchPlan, StructuredError> {
        if self.request_id.trim().is_empty()
            || self.request_id.len() > 128
            || self.addresses.is_empty()
            || self.addresses.len() > MAX_SOLANA_ADDRESSES
            || !(1..=8).contains(&self.concurrency)
        {
            return Err(invalid_request(
                "Solana reads require request id 1..=128 bytes, 1..=50 addresses and concurrency 1..=8",
            ));
        }
        let expected_genesis_hash = base58_32(&self.expected_genesis_hash)?;
        let asset = match &self.asset {
            SolanaAsset::Sol => SolanaAsset::Sol,
            SolanaAsset::Spl { mint } => SolanaAsset::Spl {
                mint: base58_32(mint)?,
            },
        };
        let addresses = self
            .addresses
            .iter()
            .map(|value| base58_32(value))
            .collect::<Result<Vec<_>, _>>()?;
        let mut reads = vec![];
        if let SolanaAsset::Spl { mint } = &asset {
            reads.push(SolanaRead::Mint { mint: mint.clone() });
        }
        reads.extend(addresses.iter().map(|owner| SolanaRead::Balance {
            owner: owner.clone(),
        }));
        let children = reads
            .into_iter()
            .map(|read| SolanaChildPlan {
                kind: "solana_read".into(),
                batch_request_id: self.request_id.trim().into(),
                endpoint: endpoint.clone(),
                expected_genesis_hash: expected_genesis_hash.clone(),
                commitment: "confirmed".into(),
                asset: asset.clone(),
                read,
            })
            .collect();
        Ok(SolanaBatchPlan {
            kind: "solana_read_batch".into(),
            endpoint,
            expected_genesis_hash,
            commitment: "confirmed".into(),
            asset,
            addresses,
            concurrency: self.concurrency,
            children,
        })
    }
}
pub fn is_solana_batch(record: &OperationRecord) -> bool {
    record
        .plan_snapshot
        .get("kind")
        .and_then(serde_json::Value::as_str)
        == Some("solana_read_batch")
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenProgram {
    Token,
    Token2022,
}
impl TokenProgram {
    pub fn address(&self) -> &'static str {
        match self {
            Self::Token => TOKEN_PROGRAM,
            Self::Token2022 => TOKEN_2022_PROGRAM,
        }
    }
    pub fn parsed_name(&self) -> &'static str {
        match self {
            Self::Token => "spl-token",
            Self::Token2022 => "spl-token-2022",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MintMetadata {
    pub mint: String,
    pub program: TokenProgram,
    pub decimals: u8,
    pub slot: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SolanaReadValue {
    Mint {
        genesis_hash: String,
        metadata: MintMetadata,
    },
    Balance {
        genesis_hash: String,
        slot: String,
        amount: String,
        decimals: u8,
        account_count: Option<u32>,
        program: Option<TokenProgram>,
    },
}
