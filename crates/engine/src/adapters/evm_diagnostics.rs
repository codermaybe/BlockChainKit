//! Authoritative protocol projection, bounded before any successful result is saved.
use crate::domain::diagnostics::{DiagnosticQuery, DiagnosticValue};
use crate::domain::read_batch::format_units;
use crate::ports::chain::{ChainCallError, RawResponse};
use alloy_primitives::U256;
use serde_json::Value;

pub(crate) fn decode(
    query: DiagnosticQuery,
    result: &Value,
    raw: &RawResponse,
) -> Result<String, ChainCallError> {
    let malformed = || ChainCallError::Malformed {
        reason: "network diagnostic response is missing or malformed".into(),
        raw: raw.body.clone(),
    };
    let quantity = |value: &Value| -> Result<String, ChainCallError> {
        let hex = value
            .as_str()
            .and_then(|s| s.strip_prefix("0x"))
            .filter(|s| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(malformed)?;
        U256::from_str_radix(hex, 16)
            .map(|value| value.to_string())
            .map_err(|_| malformed())
    };
    let field = |name: &str| quantity(result.get(name).ok_or_else(malformed)?);
    let item = |name: &str, value: String, unit: &str| DiagnosticValue {
        name: name.into(),
        value,
        unit: unit.into(),
    };
    let hash = |value: &Value| {
        value
            .as_str()
            .filter(|s| {
                s.len() == 66
                    && s.starts_with("0x")
                    && s[2..].bytes().all(|b| b.is_ascii_hexdigit())
            })
            .map(str::to_ascii_lowercase)
            .ok_or_else(malformed)
    };
    let values = match query {
        DiagnosticQuery::LatestBlock => {
            let transactions = result
                .get("transactions")
                .and_then(Value::as_array)
                .filter(|items| items.len() <= 10000)
                .ok_or_else(malformed)?;
            for tx in transactions {
                hash(tx)?;
            }
            vec![
                item("block_number", field("number")?, ""),
                item(
                    "block_hash",
                    hash(result.get("hash").ok_or_else(malformed)?)?,
                    "",
                ),
                item("timestamp", field("timestamp")?, "unix_seconds"),
                item("gas_limit", field("gasLimit")?, "gas"),
                item("transaction_count", transactions.len().to_string(), ""),
            ]
        }
        DiagnosticQuery::GasPrice | DiagnosticQuery::PriorityFee => {
            let value = quantity(result)?;
            let display = format_units(&value, 9).ok_or_else(malformed)?;
            let name = if query == DiagnosticQuery::GasPrice {
                "gas_price"
            } else {
                "priority_fee"
            };
            vec![
                item(name, display, "Gwei"),
                item(&format!("{name}_raw"), value, "Wei"),
            ]
        }
    };
    serde_json::to_string(&values).map_err(|_| malformed())
}
