//! Explicit transfer overrides and replacement protocol checks.
use super::*;
use crate::domain::write::{
    NoncePolicy, ReplacementAction, TransactionReplacement, TransferOptions,
};

fn decimal_u64(value: &str, field: &str) -> Result<u64, StructuredError> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid(&format!(
            "{field} must be an unsigned decimal integer"
        )));
    }
    value
        .parse()
        .map_err(|_| invalid(&format!("{field} exceeds uint64")))
}

fn gwei(value: &str) -> Result<String, StructuredError> {
    let units = amount_units(value, 9)?;
    let _: u128 = units
        .try_into()
        .map_err(|_| invalid("fee exceeds signer precision"))?;
    Ok(units.to_string())
}

pub(super) fn input(options: &TransferOptions) -> Result<String, StructuredError> {
    let data = options.data.as_deref().unwrap_or("0x");
    if data.len() > 256 * 1024 + 2
        || !data.starts_with("0x")
        || !data.len().is_multiple_of(2)
        || !data[2..].bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(invalid(
            "data must be 0x-prefixed complete hex bytes within 128 KiB",
        ));
    }
    Ok(data.to_ascii_lowercase())
}

pub(super) fn apply_options(
    plan: &mut TransactionPlan,
    options: &TransferOptions,
) -> Result<(), StructuredError> {
    if let Some(nonce) = &options.nonce {
        let nonce = decimal_u64(nonce, "nonce")?;
        if nonce < plan.nonce || nonce == u64::MAX {
            return Err(invalid(
                "explicit nonce must be at least the pending nonce and below uint64 maximum; replace a tracked operation for an older nonce",
            ));
        }
        plan.nonce = nonce;
        plan.nonce_policy = NoncePolicy::Explicit;
    }
    if let Some(limit) = &options.gas_limit {
        plan.gas_limit = decimal_u64(limit, "gas limit")?;
        if plan.gas_limit == 0 {
            return Err(invalid("gas limit must be nonzero"));
        }
    }
    if options.gas_price_gwei.is_some()
        && (options.max_fee_per_gas_gwei.is_some()
            || options.max_priority_fee_per_gas_gwei.is_some())
    {
        return Err(invalid(
            "legacy gas price and EIP-1559 fee overrides cannot be combined",
        ));
    }
    if let Some(price) = &options.gas_price_gwei {
        plan.fees = TransactionFees::Legacy {
            gas_price: gwei(price)?,
        };
    } else if options.max_fee_per_gas_gwei.is_some()
        || options.max_priority_fee_per_gas_gwei.is_some()
    {
        let (maximum, priority) = match &plan.fees {
            TransactionFees::Eip1559 {
                max_fee_per_gas,
                max_priority_fee_per_gas,
            } => (max_fee_per_gas.clone(), max_priority_fee_per_gas.clone()),
            _ => return Err(invalid("EIP-1559 fee overrides require a base-fee network")),
        };
        plan.fees = TransactionFees::Eip1559 {
            max_fee_per_gas: options
                .max_fee_per_gas_gwei
                .as_deref()
                .map(gwei)
                .transpose()?
                .unwrap_or(maximum),
            max_priority_fee_per_gas: options
                .max_priority_fee_per_gas_gwei
                .as_deref()
                .map(gwei)
                .transpose()?
                .unwrap_or(priority),
        };
    }
    validate_fees(&plan.fees)
}

pub(crate) fn validate_fees(fees: &TransactionFees) -> Result<(), StructuredError> {
    let parse = |value: &str| {
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid("fee must be an unsigned decimal integer"));
        }
        value
            .parse::<u128>()
            .map_err(|_| invalid("fee exceeds signer precision"))
    };
    match fees {
        TransactionFees::Legacy { gas_price } => {
            parse(gas_price)?;
        }
        TransactionFees::Eip1559 {
            max_fee_per_gas,
            max_priority_fee_per_gas,
        } => {
            if parse(max_priority_fee_per_gas)? > parse(max_fee_per_gas)? {
                return Err(invalid("priority fee exceeds maximum fee"));
            }
        }
    }
    Ok(())
}

fn bumped(value: &str, percent: u64) -> Result<String, StructuredError> {
    let old = U256::from_str_radix(value, 10).map_err(|_| invalid("source fee is invalid"))?;
    let extra = old
        .checked_mul(U256::from(percent))
        .and_then(|value| value.checked_add(U256::from(99u64)))
        .ok_or_else(|| invalid("replacement fee overflows"))?
        / U256::from(100u64);
    let next = old
        .checked_add(extra.max(U256::from(1u64)))
        .ok_or_else(|| invalid("replacement fee overflows"))?;
    let _: u128 = next
        .try_into()
        .map_err(|_| invalid("replacement fee exceeds signer precision"))?;
    Ok(next.to_string())
}

pub(crate) fn replacement_fees(
    fees: &TransactionFees,
    percent: &str,
) -> Result<TransactionFees, StructuredError> {
    let percent = decimal_u64(percent, "fee increase percent")?;
    if !(13..=1000).contains(&percent) {
        return Err(invalid(
            "fee increase must be an integer from 13 to 1000 percent",
        ));
    }
    Ok(match fees {
        TransactionFees::Legacy { gas_price } => TransactionFees::Legacy {
            gas_price: bumped(gas_price, percent)?,
        },
        TransactionFees::Eip1559 {
            max_fee_per_gas,
            max_priority_fee_per_gas,
        } => TransactionFees::Eip1559 {
            max_fee_per_gas: bumped(max_fee_per_gas, percent)?,
            max_priority_fee_per_gas: bumped(max_priority_fee_per_gas, percent)?,
        },
    })
}

pub(crate) fn validate_bump(
    old: &TransactionFees,
    next: &TransactionFees,
) -> Result<(), StructuredError> {
    let check = |old: &str, next: &str| -> Result<(), StructuredError> {
        let old = U256::from_str_radix(old, 10).map_err(|_| invalid("source fee is invalid"))?;
        let next =
            U256::from_str_radix(next, 10).map_err(|_| invalid("replacement fee is invalid"))?;
        let minimum = old
            .checked_add((old + U256::from(7u64)) / U256::from(8u64))
            .ok_or_else(|| invalid("replacement fee overflows"))?;
        if next <= old || next < minimum {
            return Err(invalid(
                "replacement fees must each increase by at least 12.5 percent",
            ));
        }
        Ok(())
    };
    validate_fees(old)?;
    validate_fees(next)?;
    match (old, next) {
        (
            TransactionFees::Legacy { gas_price: old },
            TransactionFees::Legacy { gas_price: next },
        ) => check(old, next),
        (
            TransactionFees::Eip1559 {
                max_fee_per_gas: old_max,
                max_priority_fee_per_gas: old_priority,
            },
            TransactionFees::Eip1559 {
                max_fee_per_gas: next_max,
                max_priority_fee_per_gas: next_priority,
            },
        ) => {
            check(old_max, next_max)?;
            check(old_priority, next_priority)
        }
        _ => Err(invalid("replacement must retain the source fee model")),
    }
}

impl EvmTransactions {
    pub(super) async fn quote_replacement(
        &self,
        connection: &WriteConnection,
        identity: &SessionIdentity,
        source: &TransactionPlan,
        replacement: TransactionReplacement,
        percent: &str,
    ) -> Result<TransactionPlan, StructuredError> {
        if source.revocation.is_some()
            || source.from != identity.address
            || source.fees != replacement.previous_fees
        {
            return Err(invalid(
                "replacement source is incompatible with the signing identity",
            ));
        }
        let mut plan = source.clone();
        plan.fees = replacement_fees(&source.fees, percent)?;
        plan.nonce_policy = NoncePolicy::Pending;
        if replacement.action == ReplacementAction::Cancel {
            plan.to = plan.from.clone();
            plan.value = "0".into();
            plan.input = "0x".into();
            if let Some(envelope) = &mut plan.envelope {
                envelope.access_list.clear();
            }
        }
        plan.replacement = Some(replacement);
        let chain = self.chain(connection)?;
        if chain.probe_identity().await?.chain_id != format!("0x{:x}", source.chain_id) {
            return Err(StructuredError::new(
                ErrorCode::IdentityMismatch,
                "replacement endpoint has a different network",
            ));
        }
        let gas: u64 = quantity(
            &chain,
            &call(&chain, "eth_estimateGas", json!([transaction_rpc(&plan)?])).await?,
        )?
        .try_into()
        .map_err(|_| invalid("gas estimate exceeds uint64"))?;
        if gas == 0 {
            return Err(invalid("gas estimate must be nonzero"));
        }
        let quoted_gas = gas
            .checked_add(gas / 5)
            .ok_or_else(|| invalid("gas limit overflows"))?;
        plan.gas_limit = if plan
            .replacement
            .as_ref()
            .is_some_and(|replacement| replacement.action == ReplacementAction::Cancel)
        {
            quoted_gas
        } else {
            quoted_gas.max(source.gas_limit)
        };
        self.validate(connection, &plan).await?;
        Ok(plan)
    }

    pub(super) async fn validate_replacement_rpc(
        &self,
        chain: &TransactionRpc,
        plan: &TransactionPlan,
        replacement: &TransactionReplacement,
    ) -> Result<(), StructuredError> {
        validate_bump(&replacement.previous_fees, &plan.fees)?;
        let receipt = call(
            chain,
            "eth_getTransactionReceipt",
            json!([replacement.transaction_hash]),
        )
        .await?;
        if !receipt.is_null() {
            return Err(invalid(
                "source transaction already has a receipt; reconcile it instead",
            ));
        }
        let latest = quantity(
            chain,
            &call(
                chain,
                "eth_getTransactionCount",
                json!([plan.from, "latest"]),
            )
            .await?,
        )?;
        if latest > U256::from(plan.nonce) {
            return Err(invalid(
                "source nonce has already been mined; reconcile its receipt",
            ));
        }
        if replacement.action == ReplacementAction::Cancel {
            // A delegated sender can execute arbitrary code on a self-call.
            // Cancellation must remain a plain zero-value transfer.
            let code = call(chain, "eth_getCode", json!([plan.from, "latest"])).await?;
            if code.as_str() != Some("0x") {
                return Err(invalid(
                    "self-transfer cancellation requires an account with empty code",
                ));
            }
        }
        Ok(())
    }
}
