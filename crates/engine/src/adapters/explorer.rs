//! Etherscan V2 GET adapter. Only here is a session key combined with a public URL.
use super::{credential_guard::CredentialGuard, http::HttpTransport};
use crate::{
    domain::{
        explorer::{ExplorerPlan, ExplorerQuery, ExplorerTransaction, ExplorerValue},
        plan::Address,
    },
    ports::{
        chain::{ChainCallError, RawResponse, ReadEvidence},
        explorer::{ExplorerConnection, ExplorerPort},
    },
};
use async_trait::async_trait;
use serde_json::Value;
use std::time::Duration;
pub struct EtherscanExplorer;
fn malformed(reason: &str, raw: &str) -> ChainCallError {
    ChainCallError::Malformed {
        reason: reason.into(),
        raw: raw.into(),
    }
}
fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, ChainCallError> {
    value.get(key).and_then(Value::as_str).ok_or_else(|| {
        malformed(
            "Explorer transaction field is missing or has an invalid type",
            "",
        )
    })
}
fn decimal(value: &str) -> Result<String, ChainCallError> {
    if value.is_empty()
        || value.len() > 78
        || !value.bytes().all(|b| b.is_ascii_digit())
        || alloy_primitives::U256::from_str_radix(value, 10).is_err()
    {
        return Err(malformed(
            "Explorer quantity must be a bounded decimal string",
            "",
        ));
    }
    let trimmed = value.trim_start_matches('0');
    Ok(if trimmed.is_empty() {
        "0".into()
    } else {
        trimmed.into()
    })
}
fn hash(value: &str) -> Result<String, ChainCallError> {
    if value.len() != 66
        || !value.starts_with("0x")
        || !value[2..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(malformed("Explorer transaction hash is invalid", ""));
    }
    Ok(value.to_lowercase())
}
fn address(value: &str, empty: bool) -> Result<String, ChainCallError> {
    if empty && value.is_empty() {
        return Ok(String::new());
    }
    Address::parse(value)
        .map(|v| v.as_str().into())
        .map_err(|_| malformed("Explorer transaction address is invalid", ""))
}
#[async_trait]
impl ExplorerPort for EtherscanExplorer {
    async fn read(
        &self,
        plan: &ExplorerPlan,
        connection: ExplorerConnection,
        timeout: Duration,
        limit: u64,
    ) -> Result<ReadEvidence, ChainCallError> {
        let key = zeroize::Zeroizing::new(connection.credential.unwrap_or_default());
        let guard = CredentialGuard::new(if key.is_empty() {
            vec![]
        } else {
            vec![
                key.to_string(),
                url::form_urlencoded::byte_serialize(key.as_bytes()).collect(),
            ]
        });
        let mut url = url::Url::parse(&plan.endpoint)
            .map_err(|_| malformed("invalid public Explorer URL", ""))?;
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("chainid", &plan.chain_id)
                .append_pair("module", "account")
                .append_pair("address", &plan.address)
                .append_pair("apikey", &key);
            match plan.query {
                ExplorerQuery::Balance => {
                    query
                        .append_pair("action", "balance")
                        .append_pair("tag", "latest");
                }
                ExplorerQuery::Transactions { page, limit } => {
                    query
                        .append_pair("action", "txlist")
                        .append_pair("startblock", "0")
                        .append_pair("endblock", "99999999")
                        .append_pair("page", &page.to_string())
                        .append_pair("offset", &limit.to_string())
                        .append_pair("sort", "desc");
                }
            }
        }
        let bytes = HttpTransport::new(timeout, limit)?
            .read(url.as_str(), None, guard.has_credential())
            .await?;
        let raw_size = bytes.len() as u64;
        let wire = String::from_utf8(bytes)
            .map_err(|_| malformed("Explorer body is not UTF-8", guard.omitted_body()))?;
        let raw = if guard.has_credential() {
            guard.omitted_body()
        } else {
            &wire
        };
        let decoded: Value =
            serde_json::from_str(&wire).map_err(|_| malformed("Explorer body is not JSON", raw))?;
        // Check the complete payload before extracting or normalizing typed fields.
        if guard.json_conflicts_with_credential(&decoded) {
            return Err(malformed(
                "Explorer response conflicts with session credential",
                guard.omitted_body(),
            ));
        }
        let result = decoded
            .get("result")
            .ok_or_else(|| malformed("Explorer result is missing", raw))?;
        let success = decoded.get("status").and_then(Value::as_str) == Some("1");
        let empty = matches!(plan.query, ExplorerQuery::Transactions { .. })
            && decoded.get("status").and_then(Value::as_str) == Some("0")
            && decoded.get("message").and_then(Value::as_str) == Some("No transactions found")
            && result.as_array().is_some_and(Vec::is_empty);
        if !success && !empty {
            return Err(ChainCallError::Transport {
                kind: "explorer_rejected",
                status: None,
                note: if guard.has_credential() {
                    guard.omitted_body().into()
                } else {
                    result
                        .as_str()
                        .unwrap_or("Explorer rejected query")
                        .chars()
                        .take(512)
                        .collect()
                },
            });
        }
        let value = match plan.query {
            ExplorerQuery::Balance => {
                ExplorerValue::Balance {
                    amount: decimal(result.as_str().ok_or_else(|| {
                        malformed("Explorer balance must be a decimal string", raw)
                    })?)?,
                }
            }
            ExplorerQuery::Transactions { page, limit } => {
                let items = result.as_array().ok_or_else(|| {
                    malformed("Explorer transaction result must be an array", raw)
                })?;
                if items.len() > limit as usize {
                    return Err(malformed(
                        "Explorer transaction count exceeds requested limit",
                        raw,
                    ));
                }
                let mut rows = Vec::with_capacity(items.len());
                for item in items {
                    let from = address(text(item, "from")?, false)?;
                    let to = address(text(item, "to")?, true)?;
                    if !from.eq_ignore_ascii_case(&plan.address)
                        && !to.eq_ignore_ascii_case(&plan.address)
                    {
                        return Err(malformed(
                            "Explorer transaction is unrelated to requested address",
                            raw,
                        ));
                    }
                    let is_error = match text(item, "isError")? {
                        "0" => false,
                        "1" => true,
                        _ => return Err(malformed("Explorer transaction status is invalid", raw)),
                    };
                    rows.push(ExplorerTransaction {
                        hash: hash(text(item, "hash")?)?,
                        time_stamp: decimal(text(item, "timeStamp")?)?,
                        from,
                        to,
                        value: decimal(text(item, "value")?)?,
                        is_error,
                    });
                }
                ExplorerValue::Transactions { rows, page, limit }
            }
        };
        let value = serde_json::to_string(&value)
            .map_err(|_| malformed("Explorer result serialization failed", ""))?;
        if guard.json_conflicts_with_credential(&Value::String(value.clone())) {
            return Err(malformed(
                "normalized Explorer result conflicts with credential",
                guard.omitted_body(),
            ));
        }
        Ok(ReadEvidence {
            value,
            raw: RawResponse {
                body: raw.into(),
                size: raw_size,
                decoded_form: guard.has_credential(),
            },
        })
    }
}
