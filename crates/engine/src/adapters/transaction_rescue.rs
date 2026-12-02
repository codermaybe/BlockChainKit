//! Exact RPC envelopes. Source signatures are public evidence, never signing authority.
use crate::domain::{
    error::{ErrorCode, StructuredError, invalid_request},
    plan::Address,
    transaction_inspection::{TransactionState, inspect, quantity, transaction_hash},
    transaction_rescue::*,
    write::{NoncePolicy, TransactionFees, TransactionPlan},
};
use alloy_consensus::SignableTransaction;
use alloy_network::NetworkTransactionBuilder;
use alloy_primitives::{Signature, U256};
use serde_json::{Value, json};

fn malformed() -> StructuredError {
    StructuredError::new(
        ErrorCode::MalformedResponse,
        "transaction envelope is incomplete, malformed, or inconsistent",
    )
}
pub(crate) fn number(value: &Value) -> Result<String, StructuredError> {
    quantity(value)
}
fn signature_number(value: &Value) -> Result<String, StructuredError> {
    let digits = value
        .as_str()
        .and_then(|s| s.strip_prefix("0x"))
        .ok_or_else(malformed)?;
    if digits.is_empty() || digits.len() > 64 || !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(malformed());
    }
    U256::from_str_radix(digits, 16)
        .map(|n| n.to_string())
        .map_err(|_| malformed())
}
fn uint64(value: &Value) -> Result<u64, StructuredError> {
    number(value)?.parse().map_err(|_| malformed())
}
fn uint128(value: &Value) -> Result<String, StructuredError> {
    number(value)?
        .parse::<u128>()
        .map(|n| n.to_string())
        .map_err(|_| malformed())
}
fn bytes(value: &str) -> Result<String, StructuredError> {
    if !value.starts_with("0x")
        || !value.len().is_multiple_of(2)
        || value.len() > 262146
        || !value[2..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(malformed());
    }
    Ok(value.to_ascii_lowercase())
}

pub(crate) fn source_transaction(
    hash: &str,
    tx: &Value,
    receipt: &Value,
    chain_id: u64,
) -> Result<(TransactionPlan, SourceSignature), StructuredError> {
    let facts = inspect(hash, tx, receipt)?;
    if facts.state == TransactionState::NotFound {
        return Err(invalid_request(
            "source transaction is not visible to this node; check the network and hash",
        ));
    }
    if facts.state != TransactionState::Pending || facts.receipt.is_some() {
        return Err(invalid_request(
            "source transaction is not pending; inspect its receipt instead",
        ));
    }
    let facts = facts
        .transaction
        .ok_or_else(|| invalid_request("source transaction is not visible to this node"))?;
    let ty = uint64(&tx["type"])?;
    if ty > 2 || facts.to.is_none() {
        let (reason, message) = match ty {
            0..=2 => (
                "contract_creation",
                "contract creation transactions are not yet supported for speed-up or cancellation",
            ),
            3 => (
                "blob",
                "blob transactions (type 3) are not yet supported for speed-up or cancellation",
            ),
            4 => (
                "authorization",
                "authorization transactions (type 4) are not yet supported for speed-up or cancellation",
            ),
            _ => (
                "unknown_envelope",
                "this transaction type is not yet supported for speed-up or cancellation",
            ),
        };
        return Err(
            StructuredError::new(ErrorCode::Unsupported, message).with_detail(json!({
                "kind": "unsupported_rescue_transaction",
                "reason": reason,
                "transaction_type": ty.to_string(),
                "hash": hash,
                "to": facts.to,
            })),
        );
    }
    if uint64(&tx["chainId"])? != chain_id {
        return Err(StructuredError::new(
            ErrorCode::IdentityMismatch,
            "source transaction chainId differs from the connected network",
        ));
    }
    let mut access_list = Vec::new();
    if ty != 0 {
        let list = tx["accessList"].as_array().ok_or_else(malformed)?;
        if list.len() > 1024 {
            return Err(malformed());
        }
        let mut keys = 0;
        for item in list {
            let address = Address::parse(item["address"].as_str().ok_or_else(malformed)?)?
                .as_str()
                .to_string();
            let slots = item["storageKeys"].as_array().ok_or_else(malformed)?;
            keys += slots.len();
            if keys > 4096 {
                return Err(malformed());
            }
            let storage_keys = slots
                .iter()
                .map(|key| transaction_hash(key.as_str().ok_or_else(malformed)?))
                .collect::<Result<Vec<_>, _>>()?;
            access_list.push(AccessListItem {
                address,
                storage_keys,
            });
        }
    } else if tx
        .get("accessList")
        .is_some_and(|v| !v.is_null() && v.as_array().is_none_or(|a| !a.is_empty()))
    {
        return Err(malformed());
    }
    if tx.get("authorizationList").is_some_and(|v| !v.is_null())
        || tx.get("blobVersionedHashes").is_some_and(|v| !v.is_null())
    {
        return Err(malformed());
    }
    let fees = if ty == 2 {
        TransactionFees::Eip1559 {
            max_fee_per_gas: uint128(&tx["maxFeePerGas"])?,
            max_priority_fee_per_gas: uint128(&tx["maxPriorityFeePerGas"])?,
        }
    } else {
        if tx.get("maxFeePerGas").is_some_and(|v| !v.is_null())
            || tx.get("maxPriorityFeePerGas").is_some_and(|v| !v.is_null())
        {
            return Err(malformed());
        }
        TransactionFees::Legacy {
            gas_price: uint128(&tx["gasPrice"])?,
        }
    };
    super::transactions::advanced::validate_fees(&fees)?;
    let nonce = uint64(&tx["nonce"])?;
    if nonce == u64::MAX {
        return Err(malformed());
    }
    let plan = TransactionPlan {
        envelope: Some(TransactionEnvelope {
            transaction_type: ty as u8,
            access_list,
        }),
        chain_id,
        from: facts.from,
        to: facts.to.ok_or_else(malformed)?,
        value: facts.value,
        input: bytes(&facts.input)?,
        nonce,
        gas_limit: uint64(&tx["gas"])?,
        fees,
        revocation: None,
        nonce_policy: NoncePolicy::Pending,
        replacement: None,
    };
    if plan.gas_limit == 0 {
        return Err(malformed());
    }
    let v = if ty != 0 && tx["v"].is_null() {
        &tx["yParity"]
    } else {
        &tx["v"]
    };
    let signature = SourceSignature {
        r: signature_number(&tx["r"])?,
        s: signature_number(&tx["s"])?,
        v: number(v)?,
    };
    verify_source_signature(hash, &plan, &signature)?;
    if let Some(parity) = tx.get("yParity").filter(|v| !v.is_null())
        && uint64(parity)? != u64::from(signature_parity(&plan, &signature)?)
    {
        return Err(malformed());
    }
    Ok((plan, signature))
}
fn signature_parity(
    plan: &TransactionPlan,
    signature: &SourceSignature,
) -> Result<bool, StructuredError> {
    let v = U256::from_str_radix(&signature.v, 10).map_err(|_| malformed())?;
    let ty = plan
        .envelope
        .as_ref()
        .ok_or_else(malformed)?
        .transaction_type;
    if ty == 0 {
        let base = U256::from(plan.chain_id) * U256::from(2) + U256::from(35);
        if v == base {
            Ok(false)
        } else if v == base + U256::from(1) {
            Ok(true)
        } else {
            Err(malformed())
        }
    } else if v == U256::ZERO {
        Ok(false)
    } else if v == U256::from(1) {
        Ok(true)
    } else {
        Err(malformed())
    }
}
pub(crate) fn verify_source_signature(
    hash: &str,
    plan: &TransactionPlan,
    signature: &SourceSignature,
) -> Result<(), StructuredError> {
    let sig = Signature::new(
        U256::from_str_radix(&signature.r, 10).map_err(|_| malformed())?,
        U256::from_str_radix(&signature.s, 10).map_err(|_| malformed())?,
        signature_parity(plan, signature)?,
    );
    if sig.normalize_s().is_some() {
        return Err(malformed());
    }
    let unsigned = crate::signing::transaction_request(plan)?
        .build_unsigned()
        .map_err(|_| malformed())?;
    let sender = sig
        .recover_address_from_prehash(&unsigned.signature_hash())
        .map_err(|_| malformed())?;
    let envelope = unsigned.into_envelope(sig);
    if format!("{:#x}", envelope.tx_hash()) != hash.to_ascii_lowercase()
        || format!("{sender:#x}") != plan.from
    {
        return Err(malformed());
    }
    Ok(())
}
pub(crate) fn rpc_transaction(plan: &TransactionPlan, gas: bool) -> Result<Value, StructuredError> {
    let mut value = serde_json::to_value(crate::signing::transaction_request(plan)?)
        .map_err(|_| malformed())?;
    value["from"] = json!(plan.from);
    value["data"] = json!(plan.input);
    value.as_object_mut().ok_or_else(malformed)?.remove("input");
    if !gas {
        value.as_object_mut().ok_or_else(malformed)?.remove("gas");
    }
    Ok(value)
}
pub(crate) fn pool(
    address: &str,
    value: &Value,
    latest_nonce: String,
    pending_nonce: String,
    now: i64,
) -> Result<TransactionRescue, StructuredError> {
    let mut transactions = Vec::new();
    let mut truncated = false;
    'queues: for queue in ["pending", "queued"] {
        let group = value[queue].as_object().ok_or_else(malformed)?;
        if group.len() > 4096 {
            return Err(StructuredError::new(
                ErrorCode::ResponseTooLarge,
                "transaction pool exceeds 4096 nonce groups",
            ));
        }
        let mut entries_by_nonce = group
            .iter()
            .map(|(nonce, entries)| {
                nonce
                    .parse::<u64>()
                    .map(|n| (n, entries))
                    .map_err(|_| malformed())
            })
            .collect::<Result<Vec<_>, _>>()?;
        entries_by_nonce.sort_by_key(|(nonce, _)| *nonce);
        for (nonce, entries) in entries_by_nonce {
            let items = if let Some(items) = entries.as_array() {
                items.iter().take(201).collect::<Vec<_>>()
            } else {
                vec![entries]
            };
            for tx in items {
                if transactions.len() >= 200 {
                    truncated = true;
                    break 'queues;
                }
                let hash = transaction_hash(tx["hash"].as_str().ok_or_else(malformed)?)?;
                let inspected = inspect(&hash, tx, &Value::Null)?;
                let fact = inspected.transaction.ok_or_else(malformed)?;
                if fact.from != address
                    || fact.nonce != nonce.to_string()
                    || inspected.state != TransactionState::Pending
                {
                    return Err(malformed());
                }
                let fees = match (
                    &fact.max_fee_per_gas,
                    &fact.max_priority_fee_per_gas,
                    &fact.gas_price,
                ) {
                    (Some(max), Some(priority), _) => Some(TransactionFees::Eip1559 {
                        max_fee_per_gas: max.clone(),
                        max_priority_fee_per_gas: priority.clone(),
                    }),
                    (None, None, Some(price)) => Some(TransactionFees::Legacy {
                        gas_price: price.clone(),
                    }),
                    _ => None,
                };
                transactions.push(PoolTransaction {
                    fees,
                    queue: queue.into(),
                    hash,
                    from: fact.from,
                    to: fact.to,
                    nonce: fact.nonce,
                    input: fact.input,
                    value: fact.value,
                    gas: fact.gas,
                    transaction_type: fact.transaction_type,
                });
            }
        }
    }
    Ok(TransactionRescue::Pool {
        address: address.into(),
        transactions,
        latest_nonce,
        pending_nonce,
        truncated,
        observed_at_ms: now,
    })
}

fn decimal(value: &str) -> Result<U256, StructuredError> {
    U256::from_str_radix(value, 10).map_err(|_| malformed())
}
pub(crate) fn nonce_mined(latest: &str, nonce: u64) -> Result<bool, StructuredError> {
    Ok(decimal(latest)? > U256::from(nonce))
}
pub(crate) fn block_tag(number: &str) -> Result<String, StructuredError> {
    Ok(format!("{:#x}", decimal(number)?))
}
pub(crate) fn nonzero_quantity(value: &Value) -> Result<Value, StructuredError> {
    let n = number(value)?;
    if decimal(&n)? == U256::ZERO {
        return Err(invalid_request("gas estimate must be nonzero"));
    }
    Ok(json!(n))
}
fn maximum(plan: &TransactionPlan) -> &str {
    match &plan.fees {
        TransactionFees::Legacy { gas_price } => gas_price,
        TransactionFees::Eip1559 {
            max_fee_per_gas, ..
        } => max_fee_per_gas,
    }
}
pub(crate) fn balance_sufficient(
    plan: &TransactionPlan,
    balance: &str,
) -> Result<bool, StructuredError> {
    let required = decimal(maximum(plan))?
        .checked_mul(U256::from(plan.gas_limit))
        .and_then(|n| n.checked_add(decimal(&plan.value).ok()?))
        .ok_or_else(|| invalid_request("transaction cost overflow"))?;
    Ok(decimal(balance)? >= required)
}
pub(crate) fn base_fee_exceeds(
    plan: &TransactionPlan,
    base: &Value,
) -> Result<bool, StructuredError> {
    Ok(decimal(&number(base)?)? > decimal(maximum(plan))?)
}
