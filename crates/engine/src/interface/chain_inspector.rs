//! Small, local projections for account inspection and manual receipt decoding.
//! RPC execution remains in the existing finite Operation lifecycle.
use alloy_primitives::U256;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    adapters::transaction_debug::DebugAbi,
    domain::{
        delegation::{DelegationState, parse_delegation_code},
        error::{StructuredError, invalid_request},
        plan::Address,
        transaction_debug::DecodedReceiptLog,
    },
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecodeReceiptLogRequest {
    pub signature: String,
    pub log: Value,
}

/// Indexed markers are required: a canonical topic signature alone does not
/// describe which parameters live in topics. Never guess that layout.
pub fn decode_receipt_log(
    request: DecodeReceiptLogRequest,
) -> Result<DecodedReceiptLog, StructuredError> {
    if request.signature.len() > 4096 || request.log.to_string().len() > 144 * 1024 {
        return Err(invalid_request(
            "Event definition or log exceeds the local decoder limit",
        ));
    }
    let signature = request.signature.trim();
    let signature = if signature.starts_with("event ") {
        signature.to_owned()
    } else {
        format!("event {signature}")
    };
    let abi = DebugAbi::new(&json!([signature]).to_string())?;
    let address = Address::parse(
        request.log["address"]
            .as_str()
            .ok_or_else(|| invalid_request("Log address is required"))?,
    )?;
    Ok(abi.log(&request.log, &address))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountCodeRequest {
    pub code: String,
}

#[derive(Debug, Serialize)]
pub struct AccountCodeDto {
    pub state: DelegationState,
    pub code_size: usize,
}

pub fn inspect_account_code(
    request: AccountCodeRequest,
) -> Result<AccountCodeDto, StructuredError> {
    if request.code.len() > 2 * 1024 * 1024 + 2 {
        return Err(invalid_request("Account code exceeds 1 MiB"));
    }
    let state = parse_delegation_code(&request.code)?;
    Ok(AccountCodeDto {
        state,
        code_size: (request.code.len() - 2) / 2,
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountQueryRequest {
    pub address: String,
    pub block: String,
    pub slot: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AccountQueryDto {
    pub method: &'static str,
    pub params: Value,
}

fn quantity(raw: &str, field: &str) -> Result<String, StructuredError> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 80 {
        return Err(invalid_request(format!(
            "{field} must be a uint256 decimal or 0x quantity"
        )));
    }
    let number = match raw.strip_prefix("0x") {
        Some(digits) if !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_hexdigit()) => {
            U256::from_str_radix(digits, 16)
        }
        None if raw.bytes().all(|c| c.is_ascii_digit()) => U256::from_str_radix(raw, 10),
        _ => {
            return Err(invalid_request(format!(
                "{field} must be a uint256 decimal or 0x quantity"
            )));
        }
    }
    .map_err(|_| invalid_request(format!("{field} exceeds uint256")))?;
    Ok(format!("{number:#x}"))
}

pub fn normalize_account_query(
    request: AccountQueryRequest,
) -> Result<AccountQueryDto, StructuredError> {
    let address = Address::parse(request.address.trim())?;
    let block = match request.block.trim() {
        tag @ ("latest" | "earliest" | "pending" | "safe" | "finalized") => tag.to_owned(),
        number => quantity(number, "Block")?,
    };
    match request.slot {
        Some(slot) => Ok(AccountQueryDto {
            method: "eth_getStorageAt",
            params: json!([address.as_str(), quantity(&slot, "Slot")?, block]),
        }),
        None => Ok(AccountQueryDto {
            method: "eth_getCode",
            params: json!([address.as_str(), block]),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_large_slots_and_historical_blocks_without_rounding() {
        let query = normalize_account_query(AccountQueryRequest {
            address: format!("0x{}", "Ab".repeat(20)),
            block: "9007199254740993".into(),
            slot: Some(U256::MAX.to_string()),
        })
        .unwrap();
        assert_eq!(query.method, "eth_getStorageAt");
        assert_eq!(query.params[1], format!("0x{}", "ff".repeat(32)));
        assert_eq!(query.params[2], "0x20000000000001");
        for invalid in ["-1", "1.2", "0x", "0xz", "1e4", ""] {
            assert!(quantity(invalid, "Slot").is_err());
        }
        assert!(quantity(&format!("0x1{}", "00".repeat(32)), "Slot").is_err());
    }

    #[test]
    fn local_code_classification_requires_the_exact_delegation_designator() {
        let classified = inspect_account_code(AccountCodeRequest {
            code: format!("0xef0100{}", "ab".repeat(20)),
        })
        .unwrap();
        assert!(matches!(
            classified.state,
            DelegationState::Delegated { .. }
        ));
        assert_eq!(classified.code_size, 23);
        assert!(inspect_account_code(AccountCodeRequest { code: "0x0".into() }).is_err());
    }

    #[test]
    fn manual_event_decode_preserves_uint256_and_requires_indexed_layout() {
        let log = json!({ "address":format!("0x{}", "11".repeat(20)), "logIndex":"0x0",
            "topics":[format!("{:#x}", alloy_primitives::keccak256("Paid(address,uint256)")),format!("0x{:064x}", 1)],
            "data":format!("0x{}", "ff".repeat(32)) });
        let result = decode_receipt_log(DecodeReceiptLogRequest {
            signature: "Paid(address indexed sender,uint256 amount)".into(),
            log: log.clone(),
        })
        .unwrap();
        match result.decode {
            crate::domain::transaction_debug::DecodeItem::Decoded { decoded, .. } => {
                assert_eq!(decoded.parameters[1].value, U256::MAX.to_string())
            }
            other => panic!("unexpected {other:?}"),
        }
        let wrong = decode_receipt_log(DecodeReceiptLogRequest {
            signature: "Paid(address sender,uint256 amount)".into(),
            log,
        })
        .unwrap();
        assert!(matches!(
            wrong.decode,
            crate::domain::transaction_debug::DecodeItem::Error { .. }
        ));
    }
}
