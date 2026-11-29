//! Exact local formatting and typed development-node requests; no network I/O.
use crate::domain::{
    error::{StructuredError, invalid_request},
    rpc_console::{
        DescribeRpcConsoleRequest, DevNodeAction, InspectRpcJsonRequest, RpcConsoleDescription,
        RpcJsonPresentation, RpcJsonSegment, describe,
    },
};
use alloy_primitives::{Address, U256};
use serde_json::{Value, json};
use std::str::FromStr;

pub fn dev_node_request(action: DevNodeAction) -> Result<RpcConsoleDescription, StructuredError> {
    let (method, params) = match action {
        DevNodeAction::IncreaseTime { seconds } => {
            let seconds = seconds
                .parse::<u64>()
                .map_err(|_| invalid_request("Seconds must be an unsigned decimal integer"))?;
            if seconds == 0 || seconds > 315_360_000 {
                return Err(invalid_request(
                    "Time increase must be between 1 second and 10 years",
                ));
            }
            ("evm_increaseTime", json!([seconds]))
        }
        DevNodeAction::SetBalance { address, ether } => (
            "anvil_setBalance",
            json!([
                address_value(&address)?,
                format!("{:#x}", super::evm_units::amount_units(&ether, 18)?)
            ]),
        ),
        DevNodeAction::SetStorage {
            address,
            slot,
            value,
        } => (
            "anvil_setStorageAt",
            json!([address_value(&address)?, word(&slot)?, word(&value)?]),
        ),
        DevNodeAction::Snapshot => ("evm_snapshot", json!([])),
        DevNodeAction::Revert { snapshot_id } => (
            "evm_revert",
            json!([format!("{:#x}", quantity(&snapshot_id)?)]),
        ),
        DevNodeAction::Mine => ("evm_mine", json!([])),
    };
    describe(DescribeRpcConsoleRequest {
        method: method.into(),
        params_json: params.to_string(),
    })
}

fn address_value(value: &str) -> Result<String, StructuredError> {
    Address::from_str(value.trim())
        .map(|v| v.to_string())
        .map_err(|_| invalid_request("A complete 20-byte address is required"))
}
fn quantity(value: &str) -> Result<U256, StructuredError> {
    let value = value.trim();
    if value.len() > 78 {
        return Err(invalid_request("Value exceeds uint256"));
    }
    let (digits, radix) = value.strip_prefix("0x").map_or((value, 10), |s| (s, 16));
    if digits.is_empty()
        || !digits.bytes().all(|b| {
            if radix == 16 {
                b.is_ascii_hexdigit()
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return Err(invalid_request(
            "Expected an unsigned decimal or 0x hexadecimal integer",
        ));
    }
    U256::from_str_radix(digits, radix).map_err(|_| invalid_request("Value exceeds uint256"))
}
fn word(value: &str) -> Result<String, StructuredError> {
    Ok(format!("0x{:064x}", quantity(value)?))
}

/// Shortcuts are explicit local-development actions, never a generic bypass.
/// Redirects are already disabled by the shared HTTP adapter.
pub fn validate_dev_connection(endpoint: &str, network: &str) -> Result<(), StructuredError> {
    let url =
        url::Url::parse(endpoint).map_err(|_| invalid_request("Invalid development node URL"))?;
    let local = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        None => false,
    };
    if !local
        || !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid_request(
            "Development shortcuts require an unauthenticated loopback RPC URL",
        ));
    }
    let normalized = crate::domain::plan::normalize_network(network)?;
    if normalized != "0x7a69" && normalized != "0x539" {
        return Err(invalid_request(
            "Development shortcuts require expected Chain ID 31337 or 1337; use the JSON request editor for other networks",
        ));
    }
    Ok(())
}

/// Preserve JSON numeric lexemes; never parse them through a JavaScript number.
/// Annotation work and rendered spans have independent, explicit budgets.
pub fn inspect_json(
    request: InspectRpcJsonRequest,
) -> Result<RpcJsonPresentation, StructuredError> {
    if request.json.len() > 256 * 1024 {
        return Err(invalid_request(
            "Inline JSON inspection is limited to 256 KiB; use the response artifact",
        ));
    }
    let value: Value =
        serde_json::from_str(&request.json).map_err(|_| invalid_request("Response is not JSON"))?;
    let formatted_json = serde_json::to_string_pretty(&value)
        .map_err(|_| invalid_request("Cannot format response"))?;
    let mut segments = Vec::new();
    if !segments_for(&value, "$", 0, &mut segments) {
        segments.clear();
    }
    Ok(RpcJsonPresentation {
        formatted_json,
        segments,
    })
}
fn push(
    segments: &mut Vec<RpcJsonSegment>,
    text: String,
    path: Option<String>,
    decimal: Option<String>,
) {
    segments.push(RpcJsonSegment {
        text,
        path,
        decimal,
    });
}
fn segments_for(
    value: &Value,
    path: &str,
    depth: usize,
    segments: &mut Vec<RpcJsonSegment>,
) -> bool {
    if depth > 32 || segments.len() > 4000 {
        return false;
    }
    let padding = "  ".repeat(depth);
    match value {
        Value::Object(map) => {
            push(segments, "{".into(), None, None);
            for (i, (key, child)) in map.iter().enumerate() {
                let quoted = json!(key).to_string();
                let child_path = format!("{path}[{quoted}]");
                push(
                    segments,
                    format!("{}\n{padding}  {quoted}: ", if i == 0 { "" } else { "," }),
                    Some(child_path.clone()),
                    None,
                );
                if !segments_for(child, &child_path, depth + 1, segments) {
                    return false;
                }
            }
            push(
                segments,
                if map.is_empty() {
                    "}".into()
                } else {
                    format!("\n{padding}}}")
                },
                None,
                None,
            );
        }
        Value::Array(array) => {
            push(segments, "[".into(), None, None);
            for (i, child) in array.iter().enumerate() {
                push(
                    segments,
                    format!("{}\n{padding}  ", if i == 0 { "" } else { "," }),
                    None,
                    None,
                );
                if !segments_for(child, &format!("{path}[{i}]"), depth + 1, segments) {
                    return false;
                }
            }
            push(
                segments,
                if array.is_empty() {
                    "]".into()
                } else {
                    format!("\n{padding}]")
                },
                None,
                None,
            );
        }
        _ => {
            let decimal = value
                .as_str()
                .filter(|s| s.starts_with("0x") && s.len() <= 66)
                .and_then(|s| quantity(s).ok())
                .map(|v| v.to_string());
            push(segments, value.to_string(), Some(path.into()), decimal);
        }
    }
    segments.len() <= 4096
}
