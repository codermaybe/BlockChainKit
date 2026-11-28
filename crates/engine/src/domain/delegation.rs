//! EIP-7702 account code classification and the block anchoring its observation.
//! These values describe observed state, never chain support or execution success.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::error::{ErrorCode, StructuredError};
use super::plan::Address;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DelegationState {
    Empty,
    Delegated { delegate: Address },
    OtherCode { code_size: u64 },
}

/// A mined block with an exact quantity and a hash; pending/null is not evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DelegationBlock {
    pub number: String,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DelegationObservation {
    pub account: Address,
    pub block: DelegationBlock,
    pub state: DelegationState,
}

fn malformed(message: &str) -> StructuredError {
    StructuredError::new(ErrorCode::MalformedResponse, message)
}

/// Only the exact 23-byte delegation designator is a delegation. A malformed
/// RPC hex string is an error; other well-formed bytecode remains ordinary code.
pub fn parse_delegation_code(code: &str) -> Result<DelegationState, StructuredError> {
    let data = code
        .strip_prefix("0x")
        .filter(|data| data.len().is_multiple_of(2))
        .filter(|data| data.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| malformed("account code must be an even-length 0x hex string"))?;
    if data.is_empty() {
        return Ok(DelegationState::Empty);
    }
    if data.len() == 46 && data[..6].eq_ignore_ascii_case("ef0100") {
        return Ok(DelegationState::Delegated {
            delegate: Address::parse(&format!("0x{}", &data[6..]))?,
        });
    }
    Ok(DelegationState::OtherCode {
        code_size: (data.len() / 2) as u64,
    })
}

/// Decode only the immutable anchor fields from a bounded RPC block response.
/// Quantities stay strings so observations never lose integer precision in IPC.
pub fn parse_delegation_block(block: &Value) -> Result<DelegationBlock, StructuredError> {
    let number = block
        .get("number")
        .and_then(Value::as_str)
        .and_then(|number| number.strip_prefix("0x"))
        .filter(|digits| !digits.is_empty() && digits.len() <= 64)
        .filter(|digits| digits.len() == 1 || !digits.starts_with('0'))
        .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| malformed("delegation observation requires a mined block number"))?;
    let hash = block
        .get("hash")
        .and_then(Value::as_str)
        .and_then(|hash| hash.strip_prefix("0x"))
        .filter(|digits| digits.len() == 64)
        .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| malformed("delegation observation requires a 32-byte block hash"))?;
    Ok(DelegationBlock {
        number: format!("0x{}", number.to_ascii_lowercase()),
        hash: format!("0x{}", hash.to_ascii_lowercase()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn delegation_designator_requires_exact_version_and_length() {
        let address = "aB".repeat(20);
        assert_eq!(parse_delegation_code("0x").unwrap(), DelegationState::Empty);
        assert_eq!(
            parse_delegation_code(&format!("0xEF0100{address}")).unwrap(),
            DelegationState::Delegated {
                delegate: Address::parse(&format!("0x{address}")).unwrap()
            }
        );
        for code in [
            "0x00".to_string(),
            "0xef0100".to_string(),
            format!("0xef0100{address}00"),
            format!("0xef0101{address}"),
            format!("0xef0200{address}"),
        ] {
            assert_eq!(
                parse_delegation_code(&code).unwrap(),
                DelegationState::OtherCode {
                    code_size: ((code.len() - 2) / 2) as u64
                }
            );
        }
        for code in ["", "0X", "0x0", "0xz0", " 0x", "0x🙂"] {
            assert_eq!(
                parse_delegation_code(code).unwrap_err().code,
                ErrorCode::MalformedResponse
            );
        }
    }

    #[test]
    fn block_anchor_preserves_precision_and_rejects_pending_or_malformed_values() {
        let block = json!({"number":"0x20000000000001","hash":format!("0x{}", "AB".repeat(32))});
        let anchor = parse_delegation_block(&block).unwrap();
        assert_eq!(anchor.number, "0x20000000000001");
        assert_eq!(anchor.hash, format!("0x{}", "ab".repeat(32)));
        for number in [
            json!(null),
            json!(1),
            json!("0x"),
            json!("0x01"),
            json!("1"),
        ] {
            assert!(parse_delegation_block(&json!({"number":number,"hash":anchor.hash})).is_err());
        }
        for hash in [json!(null), json!("0x0"), json!("ab".repeat(32))] {
            assert!(parse_delegation_block(&json!({"number":"0x1","hash":hash})).is_err());
        }
        assert!(parse_delegation_block(&Value::Null).is_err());
    }
}
