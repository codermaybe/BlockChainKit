//! One exact amount parser shared by transaction preparation and draft tools.
use crate::domain::error::{StructuredError, invalid_request as invalid};
use crate::domain::evm_tools::{ConvertUnitsRequest, EvmUnit, EvmUnits};
use crate::domain::read_batch::format_units;
use alloy_primitives::U256;

pub(crate) fn amount_units(amount: &str, decimals: usize) -> Result<U256, StructuredError> {
    if amount.len() > 160 || decimals > 77 {
        return Err(invalid("amount exceeds EVM precision limits"));
    }
    let mut parts = amount.trim().split('.');
    let integer = parts.next().unwrap_or_default();
    let fraction = parts.next().unwrap_or_default();
    if parts.next().is_some()
        || integer.is_empty()
        || fraction.len() > decimals
        || !integer.bytes().all(|byte| byte.is_ascii_digit())
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(invalid(
            "amount must be a non-negative decimal with valid precision",
        ));
    }
    let digits = format!(
        "{integer}{fraction}{}",
        "0".repeat(decimals - fraction.len())
    );
    U256::from_str_radix(&digits, 10).map_err(|_| invalid("amount exceeds uint256"))
}

/// Local draft conversion uses the same unsigned uint256 limits as signing.
/// It does not authorize, quote, or execute a transaction.
pub fn convert_units(request: ConvertUnitsRequest) -> Result<EvmUnits, StructuredError> {
    let decimals = match request.unit {
        EvmUnit::Wei => 0,
        EvmUnit::Gwei => 9,
        EvmUnit::Ether => 18,
    };
    let wei = amount_units(&request.value, decimals)?.to_string();
    let gwei = format_units(&wei, 9).ok_or_else(|| invalid("cannot format EVM units"))?;
    let ether = format_units(&wei, 18).ok_or_else(|| invalid("cannot format EVM units"))?;
    Ok(EvmUnits { wei, gwei, ether })
}
