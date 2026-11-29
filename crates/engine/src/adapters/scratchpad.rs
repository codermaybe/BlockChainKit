//! Local codecs use the same Alloy primitives as transaction construction.
use crate::domain::{
    error::{ErrorCode, StructuredError},
    scratchpad::*,
};
use alloy_dyn_abi::Specifier;
use alloy_primitives::{Address, U256, keccak256};
use base64::{Engine as _, engine::general_purpose::STANDARD};

const LIMIT: usize = 64 * 1024;

mod deployment;
mod raw_transaction;
mod storage;
pub use deployment::predict_deployment_address;
pub use raw_transaction::decode_raw_transaction;
pub use storage::calculate_storage_slot;

fn invalid(message: &str) -> StructuredError {
    StructuredError::new(ErrorCode::InvalidRequest, message)
}
fn fields(items: Vec<(&str, String)>) -> ScratchpadResult {
    ScratchpadResult {
        fields: items
            .into_iter()
            .map(|(name, value)| ScratchpadField {
                name: name.into(),
                value,
            })
            .collect(),
    }
}
fn bounded(input: &str, max: usize) -> Result<(), StructuredError> {
    if input.len() > max {
        Err(invalid("local input exceeds its size limit"))
    } else {
        Ok(())
    }
}
fn hex_bytes(input: &str) -> Result<Vec<u8>, StructuredError> {
    let raw = input
        .strip_prefix("0x")
        .ok_or_else(|| invalid("hex bytes must start with 0x"))?;
    if !raw.len().is_multiple_of(2) {
        return Err(invalid("hex bytes require an even number of digits"));
    }
    hex::decode(raw).map_err(|_| invalid("invalid hexadecimal bytes"))
}

pub fn run(request: ScratchpadRequest) -> Result<ScratchpadResult, StructuredError> {
    match request {
        ScratchpadRequest::Hash { input, encoding } => {
            bounded(&input, LIMIT * 2 + 2)?;
            let (bytes, canonical) = match encoding {
                HashEncoding::Utf8 => {
                    bounded(&input, LIMIT)?;
                    (input.into_bytes(), None)
                }
                HashEncoding::Hex => (hex_bytes(input.trim())?, None),
                HashEncoding::Function => {
                    bounded(&input, 4096)?;
                    let function = alloy_json_abi::Function::parse(input.trim())
                        .map_err(|_| invalid("invalid function signature"))?;
                    for param in function.inputs.iter().chain(&function.outputs) {
                        param
                            .resolve()
                            .map_err(|_| invalid("invalid function parameter type"))?;
                    }
                    let signature = function.signature();
                    (signature.as_bytes().to_vec(), Some(signature))
                }
                HashEncoding::Event => {
                    bounded(&input, 4096)?;
                    let event = alloy_json_abi::Event::parse(input.trim())
                        .map_err(|_| invalid("invalid event signature"))?;
                    for param in &event.inputs {
                        param
                            .resolve()
                            .map_err(|_| invalid("invalid event parameter type"))?;
                    }
                    let signature = event.signature();
                    (signature.as_bytes().to_vec(), Some(signature))
                }
            };
            let hash = keccak256(&bytes);
            let mut values = vec![
                ("keccak256", format!("{hash:#x}")),
                ("selector", format!("0x{}", hex::encode(&hash[..4]))),
                ("bytes", bytes.len().to_string()),
            ];
            if let Some(signature) = canonical {
                values.insert(0, ("signature", signature));
            }
            Ok(fields(values))
        }
        ScratchpadRequest::Convert { input, encoding } => {
            bounded(&input, LIMIT * 2 + 2)?;
            let bytes = match encoding {
                ByteEncoding::Utf8 => {
                    bounded(&input, LIMIT)?;
                    input.into_bytes()
                }
                ByteEncoding::Hex => hex_bytes(input.trim())?,
                ByteEncoding::Bytes32 => {
                    let bytes = hex_bytes(input.trim())?;
                    if bytes.len() != 32 {
                        return Err(invalid("bytes32 requires exactly 32 bytes"));
                    }
                    bytes
                }
                ByteEncoding::Decimal => {
                    let input = input.trim();
                    if input.is_empty() || !input.bytes().all(|b| b.is_ascii_digit()) {
                        return Err(invalid("decimal must be an unsigned integer"));
                    }
                    let number = U256::from_str_radix(input, 10)
                        .map_err(|_| invalid("decimal exceeds uint256"))?;
                    let bytes = number.to_be_bytes::<32>();
                    let first = bytes.iter().position(|b| *b != 0).unwrap_or(31);
                    bytes[first..].to_vec()
                }
                ByteEncoding::Base64 => {
                    let result = super::local_base64::decode(
                        crate::domain::local_tools::Base64DecodeRequest { input },
                    )?;
                    hex_bytes(&result.hex)?
                }
            };
            if bytes.len() > LIMIT {
                return Err(invalid("decoded bytes exceed 64 KiB"));
            }
            let mut values = vec![
                ("hex", format!("0x{}", hex::encode(&bytes))),
                ("base64", STANDARD.encode(&bytes)),
                ("bytes", bytes.len().to_string()),
            ];
            if let Ok(text) = std::str::from_utf8(&bytes) {
                values.push(("utf8", text.into()));
            }
            if bytes.len() <= 32 {
                values.push(("decimal", U256::from_be_slice(&bytes).to_string()));
                let mut left = [0_u8; 32];
                left[32 - bytes.len()..].copy_from_slice(&bytes);
                let mut right = [0_u8; 32];
                right[..bytes.len()].copy_from_slice(&bytes);
                values.push(("bytes32_left", format!("0x{}", hex::encode(left))));
                values.push(("bytes32_right", format!("0x{}", hex::encode(right))));
            }
            if matches!(encoding, ByteEncoding::Bytes32) {
                let end = bytes
                    .iter()
                    .rposition(|byte| *byte != 0)
                    .map_or(0, |i| i + 1);
                if let Ok(text) = std::str::from_utf8(&bytes[..end]) {
                    values.push(("bytes32_text", text.into()));
                }
            }
            Ok(fields(values))
        }
        ScratchpadRequest::Checksum { input } => {
            let input = input.trim();
            if input.len() != 42 || !input.starts_with("0x") {
                return Err(invalid("address must contain 0x and exactly 40 hex digits"));
            }
            let address: Address = input.parse().map_err(|_| invalid("invalid EVM address"))?;
            let checksum = address.to_checksum(None);
            let is_mixed = input[2..].bytes().any(|c| c.is_ascii_uppercase())
                && input[2..].bytes().any(|c| c.is_ascii_lowercase());
            let status = if input == checksum {
                "valid"
            } else if is_mixed {
                "invalid"
            } else {
                "not_checksummed"
            };
            Ok(fields(vec![
                ("checksum", checksum),
                ("lowercase", format!("{address:#x}")),
                ("checksum_status", status.into()),
            ]))
        }
        ScratchpadRequest::Timestamp { input, encoding } => timestamp(&input, encoding),
    }
}

// Gregorian civil date algorithms. Range is intentionally 0001–9999 UTC;
// seconds and milliseconds are explicit, and no local timezone is inferred.
fn civil_days(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mp + 2) / 5 + day - 1 - 719468
}
fn civil_date(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (year + i64::from(month <= 2), month, day)
}
fn timestamp(input: &str, encoding: TimeEncoding) -> Result<ScratchpadResult, StructuredError> {
    bounded(input, 32)?;
    let input = input.trim();
    let millis = match encoding {
        TimeEncoding::Seconds | TimeEncoding::Milliseconds => {
            let number: i64 = input
                .parse()
                .map_err(|_| invalid("timestamp must be an integer"))?;
            if matches!(encoding, TimeEncoding::Seconds) {
                number
                    .checked_mul(1000)
                    .ok_or_else(|| invalid("timestamp out of range"))?
            } else {
                number
            }
        }
        TimeEncoding::Utc => {
            if input.len() != 20
                || !input.is_ascii()
                || &input[4..5] != "-"
                || &input[7..8] != "-"
                || &input[10..11] != "T"
                || &input[13..14] != ":"
                || &input[16..17] != ":"
                || &input[19..] != "Z"
            {
                return Err(invalid("UTC must use YYYY-MM-DDTHH:mm:ssZ"));
            }
            let part = |a, b| {
                input[a..b]
                    .parse::<i64>()
                    .map_err(|_| invalid("invalid UTC date"))
            };
            let (y, m, d, hh, mm, ss) = (
                part(0, 4)?,
                part(5, 7)?,
                part(8, 10)?,
                part(11, 13)?,
                part(14, 16)?,
                part(17, 19)?,
            );
            if !(1..=9999).contains(&y)
                || !(1..=12).contains(&m)
                || !(1..=31).contains(&d)
                || !(0..=23).contains(&hh)
                || !(0..=59).contains(&mm)
                || !(0..=59).contains(&ss)
            {
                return Err(invalid("invalid UTC date"));
            }
            let days = civil_days(y, m, d);
            if civil_date(days) != (y, m, d) {
                return Err(invalid("invalid calendar date"));
            }
            (days * 86400 + hh * 3600 + mm * 60 + ss) * 1000
        }
    };
    let seconds = millis.div_euclid(1000);
    let (year, month, day) = civil_date(seconds.div_euclid(86400));
    if !(1..=9999).contains(&year) {
        return Err(invalid("timestamp must lie within years 0001–9999"));
    }
    let clock = seconds.rem_euclid(86400);
    let fraction = if millis.rem_euclid(1000) == 0 {
        String::new()
    } else {
        format!(".{:03}", millis.rem_euclid(1000))
    };
    Ok(fields(vec![
        ("seconds", seconds.to_string()),
        ("milliseconds", millis.to_string()),
        (
            "utc",
            format!(
                "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}{fraction}Z",
                clock / 3600,
                clock / 60 % 60,
                clock % 60
            ),
        ),
    ]))
}
