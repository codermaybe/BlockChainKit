//! Frozen read batches use independent Finite children and bounded scheduling.
use super::error::{StructuredError, invalid_request};
use super::operation::OperationRecord;
use super::plan::{Address, InspectionMethod, PreparedPlan};
use serde::{Deserialize, Serialize};

pub const MAX_READ_ADDRESSES: usize = 50;
pub const MAX_READ_CONCURRENCY: u8 = 8;
pub const TOKEN_BALANCE_ABI: &str = r#"["function symbol() view returns (string)","function decimals() view returns (uint8)","function balanceOf(address) view returns (uint256)"]"#;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReadAsset {
    NetworkData,
    AccountInspection,
    Native,
    Erc20 {
        token: String,
    },
    ContractCalls {
        contract: String,
        abi: String,
        function: String,
        rows: Vec<Vec<String>>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartReadBatchRequest {
    pub request_id: String,
    pub endpoint: String,
    pub credential_ref: Option<String>,
    pub expected_network: String,
    pub addresses: Vec<String>,
    pub asset: ReadAsset,
    pub concurrency: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadBatchKind {
    EvmReadBatch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadBatchPlan {
    pub kind: ReadBatchKind,
    pub endpoint: String,
    pub expected_network: String,
    pub addresses: Vec<Address>,
    pub asset: ReadAsset,
    pub concurrency: u8,
    pub children: Vec<PreparedPlan>,
}

pub fn is_read_batch(record: &OperationRecord) -> bool {
    record
        .plan_snapshot
        .get("kind")
        .and_then(serde_json::Value::as_str)
        == Some("evm_read_batch")
}

pub fn read_methods(
    asset: &ReadAsset,
    addresses: &[Address],
) -> Result<Vec<InspectionMethod>, StructuredError> {
    if let ReadAsset::ContractCalls {
        contract,
        abi,
        function,
        rows,
    } = asset
    {
        if !addresses.is_empty() || rows.is_empty() || rows.len() > MAX_READ_ADDRESSES {
            return Err(invalid_request(
                "contract batches require 1..=50 argument rows and no address list",
            ));
        }
        let to = Address::parse(contract)?;
        return Ok(rows
            .iter()
            .map(|args| InspectionMethod::ContractCall {
                to: to.clone(),
                abi: abi.clone(),
                function: function.clone(),
                args: args.clone(),
            })
            .collect());
    }
    if matches!(asset, ReadAsset::NetworkData) {
        if !addresses.is_empty() {
            return Err(invalid_request(
                "network diagnostics do not accept addresses",
            ));
        }
        return Ok([
            super::diagnostics::DiagnosticQuery::LatestBlock,
            super::diagnostics::DiagnosticQuery::GasPrice,
            super::diagnostics::DiagnosticQuery::PriorityFee,
        ]
        .into_iter()
        .map(|query| InspectionMethod::DiagnosticRead { query })
        .collect());
    }
    if matches!(asset, ReadAsset::AccountInspection) {
        if addresses.len() != 1 {
            return Err(invalid_request(
                "account inspection requires exactly one address",
            ));
        }
        return Ok(vec![
            InspectionMethod::Balance(addresses[0].clone()),
            InspectionMethod::TransactionCount(addresses[0].clone()),
        ]);
    }
    if addresses.is_empty() || addresses.len() > MAX_READ_ADDRESSES {
        return Err(invalid_request("read batches require 1..=50 addresses"));
    }
    match asset {
        ReadAsset::NetworkData | ReadAsset::AccountInspection | ReadAsset::ContractCalls { .. } => {
            Err(invalid_request("invalid diagnostic group"))
        }
        ReadAsset::Native => Ok(addresses
            .iter()
            .cloned()
            .map(InspectionMethod::Balance)
            .collect()),
        ReadAsset::Erc20 { token } => {
            let to = Address::parse(token)?;
            let mut methods = ["symbol()", "decimals()"]
                .into_iter()
                .map(|function| InspectionMethod::ContractCall {
                    to: to.clone(),
                    abi: TOKEN_BALANCE_ABI.into(),
                    function: function.into(),
                    args: vec![],
                })
                .collect::<Vec<_>>();
            methods.extend(
                addresses
                    .iter()
                    .map(|address| InspectionMethod::ContractCall {
                        to: to.clone(),
                        abi: TOKEN_BALANCE_ABI.into(),
                        function: "balanceOf(address)".into(),
                        args: vec![address.as_str().into()],
                    }),
            );
            Ok(methods)
        }
    }
}

/// Display conversion preserves all digits and never chooses token decimals.
pub fn format_units(value: &str, decimals: u8) -> Option<String> {
    if value.is_empty() || value.len() > 78 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value = value.trim_start_matches('0');
    if value.is_empty() {
        return Some("0".into());
    }
    let decimals = usize::from(decimals);
    if decimals == 0 {
        return Some(value.into());
    }
    let padded = format!(
        "{}{value}",
        "0".repeat((decimals + 1).saturating_sub(value.len()))
    );
    let at = padded.len() - decimals;
    let fraction = padded[at..].trim_end_matches('0');
    Some(if fraction.is_empty() {
        padded[..at].into()
    } else {
        format!("{}.{}", &padded[..at], fraction)
    })
}
