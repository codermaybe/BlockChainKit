//! Non-secret transaction intents and immutable Native Core quotes.
use super::{delegation::DelegationObservation, error::StructuredError};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransactionReceipt {
    pub execution_success: bool,
    pub revocation: Option<RevocationCheck>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RevocationCheck {
    pub transaction_hash: String,
    pub receipt_block_number: String,
    pub receipt_block_hash: String,
    pub delegation: Option<DelegationObservation>,
    pub verification_error: Option<StructuredError>,
}

/// Receipt execution and end-of-block account state are independent evidence.
/// A partial observation preserves the original hash for later reconciliation.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevocationOutcome {
    pub transaction_hash: String,
    pub execution_success: bool,
    pub receipt_block_number: String,
    pub receipt_block_hash: String,
    pub delegation: Option<DelegationObservation>,
    pub verification_error: Option<StructuredError>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionIdentity {
    pub reference: String,
    pub address: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WriteIntent {
    Transfer {
        to: String,
        amount: String,
    },
    AdvancedTransfer {
        to: String,
        amount: String,
        options: TransferOptions,
    },
    ReplaceTransaction {
        source_operation_id: i64,
        action: ReplacementAction,
        fee_increase_percent: String,
    },
    ReplaceObservedTransaction {
        preview_operation_id: i64,
        preview_digest: String,
    },
    TokenTransfer {
        token: String,
        to: String,
        amount: String,
    },
    ContractCall {
        to: String,
        abi: String,
        function: String,
        args: Vec<String>,
    },
    RevokeDelegation {
        account: String,
        expected_delegate: String,
    },
}

/// Draft quantities remain strings across IPC. Fee overrides are explicitly Gwei.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TransferOptions {
    pub nonce: Option<String>,
    pub gas_limit: Option<String>,
    pub gas_price_gwei: Option<String>,
    pub max_fee_per_gas_gwei: Option<String>,
    pub max_priority_fee_per_gas_gwei: Option<String>,
    pub data: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementAction {
    SpeedUp,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransactionReplacement {
    pub source_operation_id: i64,
    pub source_plan_digest: String,
    pub transaction_hash: String,
    pub action: ReplacementAction,
    pub previous_fees: TransactionFees,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_source_digest: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoncePolicy {
    #[default]
    Pending,
    Explicit,
}
impl NoncePolicy {
    fn is_pending(&self) -> bool {
        *self == Self::Pending
    }
}

pub const DELEGATION_REVOCATION_GAS_LIMIT: u64 = 46_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevocationGasBasis {
    /// Protocol intrinsic gas only; neither simulation nor chain support verification.
    Eip7702IntrinsicOnly,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DelegationRevocation {
    pub previous_delegate: String,
    #[serde(with = "decimal_u64")]
    pub authorization_nonce: u64,
    pub gas_basis: RevocationGasBasis,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransactionFees {
    Legacy {
        gas_price: String,
    },
    Eip1559 {
        max_fee_per_gas: String,
        max_priority_fee_per_gas: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransactionPlan {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope: Option<super::transaction_rescue::TransactionEnvelope>,
    #[serde(with = "decimal_u64")]
    pub chain_id: u64,
    pub from: String,
    pub to: String,
    pub value: String,
    pub input: String,
    #[serde(with = "decimal_u64")]
    pub nonce: u64,
    #[serde(with = "decimal_u64")]
    pub gas_limit: u64,
    pub fees: TransactionFees,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revocation: Option<DelegationRevocation>,
    #[serde(default, skip_serializing_if = "NoncePolicy::is_pending")]
    pub nonce_policy: NoncePolicy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement: Option<TransactionReplacement>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WritePlan {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_request_id: Option<String>,
    pub endpoint: String,
    pub intent_digest: String,
    pub intent: WriteIntent,
    pub transaction: TransactionPlan,
    pub valid_until_ms: i64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrepareWriteRequest {
    pub request_id: String,
    pub endpoint: String,
    pub credential_ref: Option<String>,
    pub identity_ref: String,
    pub expected_network: String,
    pub intent: WriteIntent,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecuteWriteRequest {
    pub operation_id: i64,
    pub plan_digest: String,
    pub confirmed: bool,
}

mod decimal_u64 {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&value.to_string())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}
