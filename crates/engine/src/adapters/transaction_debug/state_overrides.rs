//! Simulation-only protocol normalization. Numbers cross IPC as exact strings.
use crate::domain::{
    error::{StructuredError, invalid_request},
    plan::Address,
    transaction_debug::StateOverride,
};
use alloy_primitives::U256;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

pub(super) fn quantity(raw: &str, field: &str) -> Result<U256, StructuredError> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 80 {
        return Err(invalid_request(format!(
            "{field} must be an exact uint256 quantity"
        )));
    }
    let parsed = match raw.strip_prefix("0x") {
        Some(hex) if !hex.is_empty() && hex.bytes().all(|v| v.is_ascii_hexdigit()) => {
            U256::from_str_radix(hex, 16)
        }
        None if raw.bytes().all(|v| v.is_ascii_digit()) => U256::from_str_radix(raw, 10),
        _ => {
            return Err(invalid_request(format!(
                "{field} must be a decimal or 0x uint256 string"
            )));
        }
    };
    parsed.map_err(|_| invalid_request(format!("{field} exceeds uint256")))
}

pub(super) fn normalize_block(raw: &str) -> Result<String, StructuredError> {
    Ok(match raw.trim() {
        tag @ ("latest" | "earliest" | "pending" | "safe" | "finalized") => tag.into(),
        value => format!("{:#x}", quantity(value, "Block")?),
    })
}

pub(super) fn normalize_overrides(accounts: &[StateOverride]) -> Result<Value, StructuredError> {
    if accounts.len() > 16 {
        return Err(invalid_request(
            "State overrides support at most 16 addresses",
        ));
    }
    let mut addresses = BTreeSet::new();
    let mut overrides = Map::new();
    let mut total_slots = 0usize;
    for account in accounts {
        let address = Address::parse(&account.address)?.as_str().to_owned();
        if !addresses.insert(address.clone()) {
            return Err(invalid_request("Duplicate state override address"));
        }
        let mut value = Map::new();
        if let Some(raw) = &account.balance {
            value.insert(
                "balance".into(),
                json!(format!("{:#x}", quantity(raw, "Balance in wei")?)),
            );
        }
        if let Some(raw) = &account.nonce {
            let nonce = quantity(raw, "Nonce")?;
            if nonce > U256::from(u64::MAX) {
                return Err(invalid_request("Override nonce exceeds uint64"));
            }
            value.insert("nonce".into(), json!(format!("{nonce:#x}")));
        }
        if let Some(code) = &account.code {
            let code = code.trim();
            let hex = code
                .strip_prefix("0x")
                .ok_or_else(|| invalid_request("Override code must be 0x hex"))?;
            if hex.len() > 48 * 1024
                || !hex.len().is_multiple_of(2)
                || !hex.bytes().all(|v| v.is_ascii_hexdigit())
            {
                return Err(invalid_request(
                    "Override code must contain at most 24 KiB of complete hex bytes",
                ));
            }
            value.insert("code".into(), json!(code.to_ascii_lowercase()));
        }
        total_slots = total_slots.saturating_add(account.state_diff.len());
        if total_slots > 256 {
            return Err(invalid_request(
                "State overrides support at most 256 slots in total",
            ));
        }
        let mut slots = Map::new();
        for slot in &account.state_diff {
            let key = format!("0x{:064x}", quantity(&slot.slot, "Storage slot")?);
            let word = format!("0x{:064x}", quantity(&slot.value, "Storage value")?);
            if slots.insert(key, json!(word)).is_some() {
                return Err(invalid_request("Duplicate state override storage slot"));
            }
        }
        if !slots.is_empty() {
            value.insert("stateDiff".into(), Value::Object(slots));
        }
        if value.is_empty() {
            return Err(invalid_request(
                "A state override must supply balance, nonce, code, or state_diff",
            ));
        }
        overrides.insert(address, Value::Object(value));
    }
    let overrides = Value::Object(overrides);
    if overrides.to_string().len() > 128 * 1024 {
        return Err(invalid_request("State overrides exceed 128 KiB"));
    }
    Ok(overrides)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::transaction_debug::StorageOverride;
    fn account() -> StateOverride {
        StateOverride {
            address: format!("0x{}", "Ab".repeat(20)),
            balance: Some("9007199254740993".into()),
            nonce: Some("1".into()),
            code: Some("0x6000".into()),
            state_diff: vec![StorageOverride {
                slot: "1".into(),
                value: U256::MAX.to_string(),
            }],
        }
    }
    #[test]
    fn exact_strings_become_rpc_quantities_and_words() {
        let value = normalize_overrides(&[account()]).unwrap();
        let entry = &value[format!("0x{}", "ab".repeat(20))];
        assert_eq!(entry["balance"], "0x20000000000001");
        assert_eq!(entry["nonce"], "0x1");
        assert_eq!(
            entry["stateDiff"][format!("0x{:064x}", 1)],
            format!("0x{}", "ff".repeat(32))
        );
    }
    #[test]
    fn duplicate_normalized_addresses_and_slots_are_rejected() {
        let a = account();
        let mut b = a.clone();
        b.address = b.address.to_ascii_lowercase();
        assert!(normalize_overrides(&[a.clone(), b]).is_err());
        let mut a = a;
        a.state_diff.push(StorageOverride {
            slot: "0x01".into(),
            value: "0".into(),
        });
        assert!(normalize_overrides(&[a]).is_err());
    }
    #[test]
    fn malformed_or_oversized_overrides_never_reach_rpc() {
        for value in ["1e18", "-1", "1.5", "0x", ""] {
            let mut a = account();
            a.balance = Some(value.into());
            assert!(normalize_overrides(&[a]).is_err());
        }
        let mut a = account();
        a.nonce = Some("18446744073709551616".into());
        assert!(normalize_overrides(&[a]).is_err());
        let mut a = account();
        a.code = Some(format!("0x{}", "ff".repeat(24577)));
        assert!(normalize_overrides(&[a]).is_err());
        assert!(normalize_overrides(&vec![account(); 17]).is_err());
        let mut a = account();
        a.state_diff = vec![
            StorageOverride {
                slot: "1".into(),
                value: "2".into()
            };
            257
        ];
        assert!(normalize_overrides(&[a]).is_err());
        assert!(
            serde_json::from_value::<StateOverride>(
                json!({"address":account().address,"balance":9007199254740993u64})
            )
            .is_err()
        );
    }
}
