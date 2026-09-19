//! JSON-RPC 2.0 / EVM quantity parsing shared by the real and fake adapters.
//! Both go through the same code so fakes exercise real decoding behavior.

use serde_json::Value;

use super::super::ports::chain::ChainCallError;

/// Parse a JSON-RPC response body into its `result` value, or a structured
/// call error for the error-object / malformed cases.
pub fn parse_response(body: &str) -> Result<Value, ChainCallError> {
    let parsed: Value = serde_json::from_str(body).map_err(|reason| ChainCallError::Malformed {
        reason: reason.to_string(),
        raw: body.to_string(),
    })?;
    let Some(obj) = parsed.as_object() else {
        return Err(ChainCallError::Malformed {
            reason: "response is not an object".into(),
            raw: body.to_string(),
        });
    };
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
        || obj.get("id").and_then(Value::as_i64) != Some(1)
    {
        return Err(ChainCallError::Malformed {
            reason: "response has an invalid JSON-RPC version or id".into(),
            raw: body.to_string(),
        });
    }
    let has_result = obj.contains_key("result");
    let has_error = obj.contains_key("error");
    if has_result == has_error {
        return Err(ChainCallError::Malformed {
            reason: "response must contain exactly one of result or error".into(),
            raw: body.to_string(),
        });
    }
    if let Some(err) = obj.get("error") {
        if !err.is_object() {
            return Err(ChainCallError::Malformed {
                reason: "response error must be an object".into(),
                raw: body.to_string(),
            });
        }
        let code = err.get("code").and_then(Value::as_i64).unwrap_or(0);
        let message = err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("rpc error without message")
            .to_string();
        let data = err.get("data").cloned().filter(|d| !d.is_null());
        return Err(ChainCallError::Rpc {
            code,
            message,
            data,
            raw: Some(body.to_string()),
        });
    }
    match obj.get("result") {
        Some(result) => Ok(result.clone()),
        None => Err(ChainCallError::Malformed {
            reason: "response has neither result nor error".into(),
            raw: body.to_string(),
        }),
    }
}

/// Parse an EVM hex quantity (`0x...`) into its canonical decimal string.
/// Uses U256: balances and nonces fit well within 256 bits.
pub fn parse_quantity(value: &Value) -> Result<String, ChainCallError> {
    let Some(hex_str) = value.as_str() else {
        return Err(ChainCallError::Malformed {
            reason: "quantity result is not a string".into(),
            raw: value.to_string(),
        });
    };
    parse_quantity_str(hex_str).map_err(|reason| ChainCallError::Malformed {
        reason,
        raw: value.to_string(),
    })
}

pub fn canonical_quantity_hex(hex_str: &str) -> Result<String, String> {
    parse_quantity_str(hex_str)?;
    let digits = hex_str[2..].trim_start_matches('0').to_ascii_lowercase();
    Ok(format!(
        "0x{}",
        if digits.is_empty() { "0" } else { &digits }
    ))
}

fn parse_quantity_str(hex_str: &str) -> Result<String, String> {
    let stripped = hex_str
        .strip_prefix("0x")
        .or_else(|| hex_str.strip_prefix("0X"))
        .ok_or_else(|| "quantity does not start with 0x".to_string())?;
    if stripped.is_empty() {
        return Err("quantity has no digits".into());
    }
    if !stripped.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("quantity contains non-hex characters".into());
    }
    alloy_primitives::U256::from_str_radix(stripped, 16)
        .map(|quantity| quantity.to_string())
        .map_err(|_| "quantity exceeds the 256-bit range".to_string())
}

/// Small, labelled truncation for inline evidence. Full bodies beyond this
/// are kept as Managed Artifacts instead (no silent global truncation).
pub fn truncate(body: &str) -> String {
    const LIMIT: usize = 2048;
    if body.len() <= LIMIT {
        body.to_string()
    } else {
        let boundary = body
            .char_indices()
            .map(|(index, _)| index)
            .take_while(|index| *index <= LIMIT)
            .last()
            .unwrap_or(0);
        format!(
            "{}…[truncated {} of {} bytes]",
            &body[..boundary],
            boundary,
            body.len()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_result_quantities() {
        assert_eq!(
            parse_response(r#"{"jsonrpc":"2.0","id":1,"result":"0x1a"}"#).unwrap(),
            serde_json::json!("0x1a")
        );
        assert_eq!(parse_quantity(&serde_json::json!("0x1a")).unwrap(), "26");
        assert_eq!(parse_quantity(&serde_json::json!("0x0")).unwrap(), "0");
        assert_eq!(
            parse_quantity(&serde_json::json!("0xffffffffffffffffffffffffffffffff")).unwrap(),
            "340282366920938463463374607431768211455"
        );
    }

    #[test]
    fn surfaces_rpc_errors() {
        let err = parse_response(
            r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"boom","data":"x"}}"#,
        )
        .unwrap_err();
        match err {
            ChainCallError::Rpc {
                code,
                message,
                data,
                ..
            } => {
                assert_eq!(code, -32000);
                assert_eq!(message, "boom");
                assert_eq!(data, Some(serde_json::json!("x")));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rejects_malformed_bodies() {
        assert!(matches!(
            parse_response("not json"),
            Err(ChainCallError::Malformed { .. })
        ));
        assert!(matches!(
            parse_response(r#"{"jsonrpc":"2.0","id":1}"#),
            Err(ChainCallError::Malformed { .. })
        ));
        assert!(matches!(
            parse_response(r#"{"jsonrpc":"1.0","id":1,"result":"0x1"}"#),
            Err(ChainCallError::Malformed { .. })
        ));
        assert!(matches!(
            parse_response(r#"{"jsonrpc":"2.0","id":2,"result":"0x1"}"#),
            Err(ChainCallError::Malformed { .. })
        ));
        assert!(matches!(
            parse_response(r#"{"jsonrpc":"2.0","id":1,"result":"0x1","error":{"code":1}}"#),
            Err(ChainCallError::Malformed { .. })
        ));
        assert!(matches!(
            parse_quantity(&serde_json::json!(7)),
            Err(ChainCallError::Malformed { .. })
        ));
        assert!(matches!(
            parse_quantity(&serde_json::json!("0xzz")),
            Err(ChainCallError::Malformed { .. })
        ));
    }

    #[test]
    fn truncation_never_splits_a_multibyte_character() {
        let body = format!("{}界tail", "a".repeat(2047));
        let truncated = truncate(&body);
        assert!(truncated.starts_with(&"a".repeat(2047)));
        assert!(truncated.contains("truncated"));
    }
}
