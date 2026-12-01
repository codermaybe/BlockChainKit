use super::{invalid, result};
use crate::domain::{error::StructuredError, power_tools::*};
use alloy_primitives::U256;

pub(super) fn uint(input: &str) -> Result<U256, StructuredError> {
    if input.len() > 1024 {
        return Err(invalid("integer input exceeds 1024 bytes"));
    }
    let input = input.trim();
    let (digits, radix, limit) = match input.strip_prefix("0x") {
        Some(raw) => (raw, 16, 64),
        None => (input, 10, 78),
    };
    if digits.is_empty()
        || digits.len() > limit
        || !digits.bytes().all(|b| match radix {
            16 => b.is_ascii_hexdigit(),
            _ => b.is_ascii_digit(),
        })
    {
        return Err(invalid(
            "expected a uint256 decimal or 0x hexadecimal integer",
        ));
    }
    U256::from_str_radix(digits, radix).map_err(|_| invalid("integer exceeds uint256"))
}

pub(super) fn units(
    input: String,
    decimals: u16,
    direction: UnitDirection,
) -> Result<PowerToolResult, StructuredError> {
    if decimals > 255 || input.len() > 1024 {
        return Err(invalid("decimals must be 0..255; input at most 1024 bytes"));
    }
    let decimals = usize::from(decimals);
    let output = match direction {
        UnitDirection::ToBase => {
            let raw = input.trim();
            let mut split = raw.split('.');
            let whole = split.next().unwrap_or_default();
            let fraction = split.next().unwrap_or_default();
            if split.next().is_some()
                || whole.is_empty()
                || !whole.bytes().all(|b| b.is_ascii_digit())
                || !fraction.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(invalid(
                    "amount must be an unsigned plain decimal without exponent notation",
                ));
            }
            let fraction = fraction.trim_end_matches('0');
            if fraction.len() > decimals {
                return Err(invalid(
                    "amount has more precision than the selected decimals",
                ));
            }
            let whole = whole.trim_start_matches('0');
            let mut digits = String::with_capacity(whole.len() + decimals);
            digits.push_str(whole);
            digits.push_str(fraction);
            digits.extend(std::iter::repeat_n('0', decimals - fraction.len()));
            let digits = digits.trim_start_matches('0');
            if digits.is_empty() {
                "0".into()
            } else {
                uint(digits)?.to_string()
            }
        }
        UnitDirection::FromBase => {
            let digits = uint(&input)?.to_string();
            if decimals == 0 {
                digits
            } else {
                let mut padded = String::with_capacity(digits.len().max(decimals + 1));
                padded.extend(std::iter::repeat_n(
                    '0',
                    (decimals + 1).saturating_sub(digits.len()),
                ));
                padded.push_str(&digits);
                let point = padded.len() - decimals;
                let fraction = padded[point..].trim_end_matches('0');
                if fraction.is_empty() {
                    padded[..point].to_string()
                } else {
                    format!("{}.{}", &padded[..point], fraction)
                }
            }
        }
    };
    Ok(result(
        output,
        vec![format!(
            "Exact integer arithmetic; token decimals: {decimals}"
        )],
    ))
}

pub(super) fn arithmetic(
    left: String,
    right: String,
    operation: UintOperation,
) -> Result<PowerToolResult, StructuredError> {
    let left = uint(&left)?;
    let right = uint(&right)?;
    let output = match operation {
        UintOperation::Add => left.checked_add(right),
        UintOperation::Subtract => left.checked_sub(right),
        UintOperation::Multiply => left.checked_mul(right),
        UintOperation::Divide if right != U256::ZERO => Some(left / right),
        UintOperation::Modulo if right != U256::ZERO => Some(left % right),
        UintOperation::Power => {
            if right > U256::from(256) {
                return Err(invalid("exponent must be 0..256"));
            }
            let mut exponent = right.to::<u32>();
            let mut base = left;
            let mut value = U256::from(1);
            while exponent != 0 {
                if exponent & 1 != 0 {
                    value = value
                        .checked_mul(base)
                        .ok_or_else(|| invalid("uint256 arithmetic overflow"))?;
                }
                exponent >>= 1;
                if exponent != 0 {
                    base = base
                        .checked_mul(base)
                        .ok_or_else(|| invalid("uint256 arithmetic overflow"))?;
                }
            }
            Some(value)
        }
        _ => None,
    }
    .ok_or_else(|| invalid("uint256 overflow, underflow or division by zero"))?;
    Ok(result(
        output.to_string(),
        vec![format!("hex: {output:#x}")],
    ))
}

pub(super) fn signed(
    input: String,
    bits: u16,
    direction: SignedDirection,
) -> Result<PowerToolResult, StructuredError> {
    if !(8..=256).contains(&bits) || bits % 8 != 0 || input.len() > 80 {
        return Err(invalid("signed width must be 8..256 bits in whole bytes"));
    }
    let sign = U256::from(1) << (usize::from(bits) - 1);
    let mask = U256::MAX >> (256 - usize::from(bits));
    match direction {
        SignedDirection::ToTwosComplement => {
            let raw = input.trim();
            let negative = raw.starts_with('-');
            let magnitude = uint(raw.strip_prefix('-').unwrap_or(raw))?;
            if (negative && magnitude > sign) || (!negative && magnitude >= sign) {
                return Err(invalid("signed integer is outside the selected width"));
            }
            let encoded = if negative && magnitude != U256::ZERO {
                mask - magnitude + U256::from(1)
            } else {
                magnitude
            };
            Ok(result(
                format!("0x{encoded:0width$x}", width = usize::from(bits) / 4),
                vec![format!("int{bits} two's complement")],
            ))
        }
        SignedDirection::FromTwosComplement => {
            let encoded = uint(&input)?;
            if encoded > mask {
                return Err(invalid("encoded integer exceeds the selected width"));
            }
            let output = if encoded & sign != U256::ZERO {
                format!("-{}", mask - encoded + U256::from(1))
            } else {
                encoded.to_string()
            };
            Ok(result(output, vec![format!("int{bits}")]))
        }
    }
}
