//! Small Solana-only RPC seam; no transaction or EVM-shaped identity methods.
use super::chain::{ChainCallError, RawResponse};
use crate::domain::solana::{MintMetadata, TokenProgram};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::time::Duration;
#[derive(Clone)]
pub struct SolanaConnection {
    pub endpoint: String,
    pub redactions: Vec<String>,
}
#[derive(Debug, Clone)]
pub enum SolanaCall {
    Genesis,
    Balance {
        owner: String,
    },
    Mint {
        mint: String,
    },
    TokenAccounts {
        owner: String,
        metadata: MintMetadata,
    },
}
impl SolanaCall {
    pub fn method(&self) -> &'static str {
        match self {
            Self::Genesis => "getGenesisHash",
            Self::Balance { .. } => "getBalance",
            Self::Mint { .. } => "getAccountInfo",
            Self::TokenAccounts { .. } => "getTokenAccountsByOwner",
        }
    }
    pub fn params(&self) -> Value {
        match self {
            Self::Genesis => json!([]),
            Self::Balance { owner } => json!([owner,{"commitment":"confirmed"}]),
            Self::Mint { mint } => json!([mint,{"encoding":"jsonParsed","commitment":"confirmed"}]),
            Self::TokenAccounts { owner, metadata } => {
                json!([owner,{"mint":metadata.mint},{"encoding":"jsonParsed","commitment":"confirmed","minContextSlot":metadata.slot.parse::<u64>().ok()}])
            }
        }
    }
}
#[derive(Debug, Clone)]
pub enum SolanaValue {
    Genesis(String),
    Mint(MintMetadata),
    Balance {
        slot: String,
        amount: String,
        account_count: Option<u32>,
        program: Option<TokenProgram>,
    },
}
pub struct SolanaEvidence {
    pub value: SolanaValue,
    pub raw: RawResponse,
}
#[async_trait]
pub trait SolanaPort: Send + Sync {
    async fn read(&self, call: SolanaCall) -> Result<SolanaEvidence, ChainCallError>;
}
pub trait SolanaFactory: Send + Sync {
    fn create(
        &self,
        connection: SolanaConnection,
        timeout: Duration,
        max_response_bytes: u64,
    ) -> Result<Box<dyn SolanaPort>, ChainCallError>;
}
