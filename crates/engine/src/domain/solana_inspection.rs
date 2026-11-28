use crate::domain::error::{StructuredError, invalid_request};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SolanaInspectionQuery {
    Account { pubkey: String },
    Transaction { signature: String },
}
impl SolanaInspectionQuery {
    pub fn validated(&self) -> Result<Self, StructuredError> {
        match self {
            Self::Account { pubkey } => Ok(Self::Account {
                pubkey: super::solana::base58_32(pubkey)?,
            }),
            Self::Transaction { signature } => {
                let signature = signature.trim();
                if !(64..=88).contains(&signature.len())
                    || bs58::decode(signature)
                        .into_vec()
                        .map_or(true, |bytes| bytes.len() != 64)
                {
                    return Err(invalid_request(
                        "transaction signature must be a base58-encoded 64-byte value",
                    ));
                }
                Ok(Self::Transaction {
                    signature: signature.into(),
                })
            }
        }
    }
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartSolanaInspectionRequest {
    pub request_id: String,
    pub endpoint: String,
    pub expected_genesis_hash: String,
    pub query: SolanaInspectionQuery,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SolanaInspectionPlan {
    pub kind: String,
    pub endpoint: String,
    pub expected_genesis_hash: String,
    pub query: SolanaInspectionQuery,
}
