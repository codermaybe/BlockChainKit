//! Precision-preserving transaction facts. Null receipts remain unknown.
use alloy_primitives::U256;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    error::{ErrorCode, StructuredError},
    plan::Address,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransactionInspection {
    pub hash: String,
    pub state: TransactionState,
    pub transaction: Option<TransactionFacts>,
    pub receipt: Option<ReceiptFacts>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransactionState {
    NotFound,
    Pending,
    Mined,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransactionFacts {
    pub hash: String,
    pub from: String,
    pub to: Option<String>,
    pub nonce: String,
    pub value: String,
    pub gas: String,
    pub gas_price: Option<String>,
    pub max_fee_per_gas: Option<String>,
    pub max_priority_fee_per_gas: Option<String>,
    pub input: String,
    pub block_number: Option<String>,
    pub block_hash: Option<String>,
    pub transaction_index: Option<String>,
    pub transaction_type: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptFacts {
    pub transaction_hash: String,
    pub block_number: String,
    pub block_hash: String,
    pub transaction_index: String,
    pub execution_success: Option<bool>,
    pub gas_used: String,
    pub effective_gas_price: Option<String>,
    pub contract_address: Option<String>,
    /// Historical records did not project logs. None preserves that distinction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logs: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub logs_omitted: usize,
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}
fn malformed() -> StructuredError {
    StructuredError::new(
        ErrorCode::MalformedResponse,
        "transaction response fields are malformed or inconsistent; query again",
    )
}
pub fn transaction_hash(value: &str) -> Result<String, StructuredError> {
    if value.len() != 66
        || !value.starts_with("0x")
        || !value[2..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(malformed());
    }
    Ok(value.to_ascii_lowercase())
}
fn hash(value: &Value) -> Result<String, StructuredError> {
    transaction_hash(value.as_str().ok_or_else(malformed)?)
}
pub(crate) fn quantity(value: &Value) -> Result<String, StructuredError> {
    let digits = value
        .as_str()
        .and_then(|s| s.strip_prefix("0x"))
        .ok_or_else(malformed)?;
    if digits.is_empty()
        || digits.len() > 64
        || (digits.len() > 1 && digits.starts_with('0'))
        || !digits.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(malformed());
    }
    U256::from_str_radix(digits, 16)
        .map(|n| n.to_string())
        .map_err(|_| malformed())
}
fn address(value: &Value) -> Result<String, StructuredError> {
    Address::parse(value.as_str().ok_or_else(malformed)?)
        .map(|a| a.as_str().into())
        .map_err(|_| malformed())
}
fn optional(
    value: &Value,
    parse: fn(&Value) -> Result<String, StructuredError>,
) -> Result<Option<String>, StructuredError> {
    if value.is_null() {
        Ok(None)
    } else {
        parse(value).map(Some)
    }
}
pub fn inspect(
    hash_requested: &str,
    tx: &Value,
    receipt: &Value,
) -> Result<TransactionInspection, StructuredError> {
    inspect_input(hash_requested, tx, receipt, false)
}

/// The debugger retains malformed string input as evidence for its item error.
/// Every transaction/receipt identity and numeric field remains strict.
pub(crate) fn inspect_for_debug(
    hash_requested: &str,
    tx: &Value,
    receipt: &Value,
) -> Result<TransactionInspection, StructuredError> {
    inspect_input(hash_requested, tx, receipt, true)
}

fn inspect_input(
    hash_requested: &str,
    tx: &Value,
    receipt: &Value,
    preserve_input: bool,
) -> Result<TransactionInspection, StructuredError> {
    let requested = transaction_hash(hash_requested)?;
    if tx.is_null() {
        if !receipt.is_null() {
            return Err(malformed());
        }
        return Ok(TransactionInspection {
            hash: requested,
            state: TransactionState::NotFound,
            transaction: None,
            receipt: None,
        });
    }
    if !tx.is_object()
        || ["to", "blockNumber", "blockHash", "transactionIndex"]
            .iter()
            .any(|key| tx.get(key).is_none())
    {
        return Err(malformed());
    }
    let input = tx["input"].as_str().ok_or_else(malformed)?;
    if !preserve_input
        && (!input.starts_with("0x")
            || !input.len().is_multiple_of(2)
            || !input[2..].bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(malformed());
    }
    let facts = TransactionFacts {
        hash: hash(&tx["hash"])?,
        from: address(&tx["from"])?,
        to: optional(&tx["to"], address)?,
        nonce: quantity(&tx["nonce"])?,
        value: quantity(&tx["value"])?,
        gas: quantity(&tx["gas"])?,
        gas_price: optional(&tx["gasPrice"], quantity)?,
        max_fee_per_gas: optional(&tx["maxFeePerGas"], quantity)?,
        max_priority_fee_per_gas: optional(&tx["maxPriorityFeePerGas"], quantity)?,
        input: if preserve_input {
            input.into()
        } else {
            input.to_ascii_lowercase()
        },
        block_number: optional(&tx["blockNumber"], quantity)?,
        block_hash: optional(&tx["blockHash"], hash)?,
        transaction_index: optional(&tx["transactionIndex"], quantity)?,
        transaction_type: optional(&tx["type"], quantity)?,
    };
    if facts.hash != requested
        || facts.block_number.is_some() != facts.block_hash.is_some()
        || facts.block_number.is_some() != facts.transaction_index.is_some()
    {
        return Err(malformed());
    }
    let state = if facts.block_number.is_some() {
        TransactionState::Mined
    } else {
        TransactionState::Pending
    };
    let receipt = if receipt.is_null() {
        None
    } else {
        if !receipt.is_object() {
            return Err(malformed());
        }
        let status = optional(&receipt["status"], quantity)?;
        let execution_success = match status.as_deref() {
            None => None,
            Some("0") => Some(false),
            Some("1") => Some(true),
            _ => return Err(malformed()),
        };
        // TransactionDebug already owns a separately bounded raw/decode log
        // projection. Avoid duplicating its evidence in the summary as well.
        let (logs, logs_omitted) = if preserve_input {
            (None, 0)
        } else {
            receipt_logs(receipt.get("logs"))?
        };
        let receipt = ReceiptFacts {
            transaction_hash: hash(&receipt["transactionHash"])?,
            block_number: quantity(&receipt["blockNumber"])?,
            block_hash: hash(&receipt["blockHash"])?,
            transaction_index: quantity(&receipt["transactionIndex"])?,
            execution_success,
            gas_used: quantity(&receipt["gasUsed"])?,
            effective_gas_price: optional(&receipt["effectiveGasPrice"], quantity)?,
            contract_address: optional(&receipt["contractAddress"], address)?,
            logs,
            logs_omitted,
        };
        if receipt.transaction_hash != requested
            || Some(&receipt.block_number) != facts.block_number.as_ref()
            || Some(&receipt.block_hash) != facts.block_hash.as_ref()
            || Some(&receipt.transaction_index) != facts.transaction_index.as_ref()
        {
            return Err(malformed());
        }
        Some(receipt)
    };
    Ok(TransactionInspection {
        hash: requested,
        state,
        transaction: Some(facts),
        receipt,
    })
}

// Keep the transaction summary usable for very large receipts. Raw evidence
// remains in the Operation artifact; the UI projection has an explicit cap.
fn receipt_logs(value: Option<&Value>) -> Result<(Option<Vec<Value>>, usize), StructuredError> {
    let Some(value) = value else {
        return Ok((None, 0));
    };
    let logs = value.as_array().ok_or_else(malformed)?;
    let mut bytes = 0usize;
    let retained: Vec<_> = logs
        .iter()
        .take(1024)
        .take_while(|log| {
            bytes = bytes.saturating_add(log.to_string().len());
            bytes <= 1024 * 1024
        })
        .cloned()
        .collect();
    let omitted = logs.len() - retained.len();
    Ok((Some(retained), omitted))
}

#[cfg(test)]
mod receipt_projection_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn absent_logs_are_distinct_from_empty_and_large_receipts_are_bounded() {
        assert_eq!(receipt_logs(None).unwrap(), (None, 0));
        assert_eq!(receipt_logs(Some(&json!([]))).unwrap(), (Some(vec![]), 0));
        assert!(receipt_logs(Some(&json!({}))).is_err());
        let value = json!((0..1025).map(|i| json!({"logIndex":i})).collect::<Vec<_>>());
        let (logs, omitted) = receipt_logs(Some(&value)).unwrap();
        assert_eq!(logs.unwrap().len(), 1024);
        assert_eq!(omitted, 1);
    }
}
