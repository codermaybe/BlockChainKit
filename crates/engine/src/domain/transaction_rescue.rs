//! Public evidence and unsigned drafts for deliberate pending-transaction replacement.
use super::{
    error::{StructuredError, invalid_request},
    plan::digest_hex,
    write::{ReplacementAction, TransactionFees, TransactionPlan},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccessListItem {
    pub address: String,
    pub storage_keys: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransactionEnvelope {
    pub transaction_type: u8,
    pub access_list: Vec<AccessListItem>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceSignature {
    pub r: String,
    pub s: String,
    pub v: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RescueBlock {
    pub tag: String,
    pub number: Option<String>,
    pub hash: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransactionSource {
    pub digest: String,
    pub hash: String,
    pub transaction: TransactionPlan,
    pub signature: SourceSignature,
    pub suggested_fees: TransactionFees,
    pub block: RescueBlock,
    pub latest_nonce: String,
    pub pending_nonce: String,
    pub observed_at_ms: i64,
}
impl TransactionSource {
    pub fn seal(&mut self) -> Result<(), StructuredError> {
        self.digest.clear();
        self.digest = digest_hex(
            &serde_json::to_string(self)
                .map_err(|_| invalid_request("source cannot be encoded"))?,
        );
        Ok(())
    }
    pub fn verify_digest(&self) -> Result<(), StructuredError> {
        let mut copy = self.clone();
        copy.seal()?;
        if copy.digest != self.digest {
            return Err(invalid_request("transaction source digest changed"));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RescueQuery {
    Source {
        hash: String,
    },
    Pool {
        address: String,
    },
    Preview {
        source_operation_id: i64,
        source_digest: String,
        action: ReplacementAction,
        fees: TransactionFees,
        gas_limit: Option<String>,
        block: String,
    },
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartTransactionRescueRequest {
    pub request_id: String,
    pub endpoint: String,
    pub credential_ref: Option<String>,
    pub expected_network: String,
    pub query: RescueQuery,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationEvidence {
    pub success: bool,
    pub result: Option<Value>,
    pub error: Option<StructuredError>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RescuePreview {
    pub digest: String,
    pub source_operation_id: i64,
    pub source_digest: String,
    pub source_hash: String,
    pub action: ReplacementAction,
    pub transaction: TransactionPlan,
    pub block: RescueBlock,
    pub call: SimulationEvidence,
    pub estimate: SimulationEvidence,
    pub ready: bool,
    pub validation_error: Option<StructuredError>,
    pub observed_at_ms: i64,
}
impl RescuePreview {
    pub fn seal(&mut self) -> Result<(), StructuredError> {
        self.digest.clear();
        self.digest = digest_hex(
            &serde_json::to_string(self)
                .map_err(|_| invalid_request("preview cannot be encoded"))?,
        );
        Ok(())
    }
    pub fn verify_digest(&self) -> Result<(), StructuredError> {
        let mut copy = self.clone();
        copy.seal()?;
        if copy.digest != self.digest {
            return Err(invalid_request("replacement preview digest changed"));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolTransaction {
    pub queue: String,
    pub hash: String,
    pub from: String,
    pub to: Option<String>,
    pub nonce: String,
    pub input: String,
    pub value: String,
    pub gas: String,
    pub transaction_type: Option<String>,
    pub fees: Option<TransactionFees>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransactionRescue {
    Source {
        source: Box<TransactionSource>,
    },
    Pool {
        address: String,
        transactions: Vec<PoolTransaction>,
        latest_nonce: String,
        pending_nonce: String,
        truncated: bool,
        observed_at_ms: i64,
    },
    Preview {
        preview: Box<RescuePreview>,
    },
}

/// A read result is usable only with its durable request, connection and digest.
pub(crate) fn decode_record(
    record: &super::operation::OperationRecord,
    endpoint: &str,
    network: &str,
) -> Result<TransactionRescue, StructuredError> {
    use super::{
        operation::{EffectClass, OperationState, ReadKind},
        plan::{InspectionMethod, PreparedPlan},
    };
    let plan: PreparedPlan = serde_json::from_value(record.plan_snapshot.clone())
        .map_err(|_| invalid_request("invalid rescue evidence plan"))?;
    if record.state != OperationState::Succeeded
        || record.effect_class != EffectClass::Read
        || plan.endpoint != endpoint
        || plan.expected_network.as_deref() != Some(network)
        || record.observed_chain_id.as_deref() != Some(network)
        || digest_hex(
            &plan
                .canonical_json()
                .map_err(|_| invalid_request("invalid rescue evidence plan"))?,
        ) != record.plan_digest
    {
        return Err(invalid_request(
            "rescue evidence has a different connection, network or state",
        ));
    }
    let result = record
        .result
        .as_ref()
        .filter(|r| r.kind == ReadKind::TransactionRescue)
        .ok_or_else(|| invalid_request("rescue result missing"))?;
    let result: TransactionRescue = serde_json::from_str(&result.value)
        .map_err(|_| invalid_request("rescue result is malformed"))?;
    match (&plan.method, &result) {
        (
            InspectionMethod::TransactionRescue {
                query: RescueQuery::Source { hash },
                source: None,
            },
            TransactionRescue::Source { source },
        ) if hash == &source.hash => source.verify_digest()?,
        (
            InspectionMethod::TransactionRescue {
                query:
                    RescueQuery::Preview {
                        source_operation_id,
                        source_digest,
                        action,
                        fees,
                        gas_limit,
                        block,
                    },
                source: Some(source),
            },
            TransactionRescue::Preview { preview },
        ) => {
            source.verify_digest()?;
            preview.verify_digest()?;
            if preview.source_operation_id != *source_operation_id
                || preview.source_digest != *source_digest
                || preview.source_digest != source.digest
                || preview.source_hash != source.hash
                || preview.action != *action
                || preview.transaction.fees != *fees
                || preview.block.tag != *block
                || gas_limit
                    .as_ref()
                    .is_some_and(|gas| gas != &preview.transaction.gas_limit.to_string())
            {
                return Err(invalid_request(
                    "preview differs from its immutable request",
                ));
            }
            verify_candidate(&source.transaction, &preview.transaction, action)?;
        }
        (
            InspectionMethod::TransactionRescue {
                query: RescueQuery::Pool { address },
                source: None,
            },
            TransactionRescue::Pool { address: found, .. },
        ) if address == found => {}
        _ => {
            return Err(invalid_request(
                "rescue result differs from its immutable request",
            ));
        }
    }
    Ok(result)
}

fn envelope(plan: &TransactionPlan) -> TransactionEnvelope {
    plan.envelope
        .clone()
        .unwrap_or_else(|| TransactionEnvelope {
            transaction_type: match plan.fees {
                TransactionFees::Legacy { .. } => 0,
                TransactionFees::Eip1559 { .. } => 2,
            },
            access_list: Vec::new(),
        })
}
/// Old local plans omit an empty inferred envelope. This comparison does not
/// rewrite their stored JSON or invalidate their original digest.
pub(crate) fn same_unsigned(left: &TransactionPlan, right: &TransactionPlan) -> bool {
    left.chain_id == right.chain_id
        && left.from == right.from
        && left.to == right.to
        && left.value == right.value
        && left.input == right.input
        && left.nonce == right.nonce
        && left.gas_limit == right.gas_limit
        && left.fees == right.fees
        && envelope(left) == envelope(right)
        && left.revocation.is_none()
        && right.revocation.is_none()
}
pub(crate) fn verify_candidate(
    source: &TransactionPlan,
    candidate: &TransactionPlan,
    action: &ReplacementAction,
) -> Result<(), StructuredError> {
    if source.chain_id != candidate.chain_id
        || source.from != candidate.from
        || source.nonce != candidate.nonce
        || candidate.revocation.is_some()
        || source.revocation.is_some()
        || candidate.gas_limit == 0
    {
        return Err(invalid_request(
            "replacement must preserve the source sender, chain and nonce",
        ));
    }
    let original = envelope(source);
    let next = envelope(candidate);
    let valid = match action {
        ReplacementAction::SpeedUp => {
            source.to == candidate.to
                && source.value == candidate.value
                && source.input == candidate.input
                && original == next
        }
        ReplacementAction::Cancel => {
            candidate.to == candidate.from
                && candidate.value == "0"
                && candidate.input == "0x"
                && original.transaction_type == next.transaction_type
                && next.access_list.is_empty()
        }
    };
    if !valid {
        return Err(invalid_request(
            "replacement changed source fields outside the requested action",
        ));
    }
    Ok(())
}
