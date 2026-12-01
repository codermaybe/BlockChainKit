use super::{hex_bytes, invalid, result};
use crate::domain::{error::StructuredError, power_tools::PowerToolResult};
use serde_json::Value;

const MAX_BYTES: usize = 64 * 1024;
const MAX_NODES: usize = 4096;
const MAX_DEPTH: usize = 32;

fn prefix(length: usize, list: bool, header: &mut [u8; 9]) -> usize {
    let base = if list { 0xc0 } else { 0x80 };
    if length < 56 {
        header[0] = base + length as u8;
        return 1;
    }
    let bytes = length.to_be_bytes();
    let first = bytes
        .iter()
        .position(|byte| *byte != 0)
        .unwrap_or(bytes.len() - 1);
    let count = bytes.len() - first;
    header[0] = base + 55 + count as u8;
    header[1..=count].copy_from_slice(&bytes[first..]);
    count + 1
}

fn encode_node(
    value: &Value,
    depth: usize,
    nodes: &mut usize,
    output: &mut Vec<u8>,
) -> Result<(), StructuredError> {
    if depth > MAX_DEPTH || *nodes >= MAX_NODES {
        return Err(invalid("RLP exceeds 32 nesting levels or 4096 nodes"));
    }
    *nodes += 1;
    let mut header = [0u8; 9];
    match value {
        Value::String(raw) => {
            let raw = raw
                .strip_prefix("0x")
                .ok_or_else(|| invalid("RLP leaves must be 0x bytes"))?;
            if raw.len() % 2 != 0 || !raw.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(invalid("invalid RLP hex bytes"));
            }
            let length = raw.len() / 2;
            if length == 1 {
                let byte = u8::from_str_radix(raw, 16).map_err(|_| invalid("invalid RLP byte"))?;
                if byte < 0x80 {
                    if output.len() >= MAX_BYTES {
                        return Err(invalid("RLP output exceeds 64 KiB"));
                    }
                    output.push(byte);
                    return Ok(());
                }
            }
            let header_size = prefix(length, false, &mut header);
            if output.len() + header_size + length > MAX_BYTES {
                return Err(invalid("RLP output exceeds 64 KiB"));
            }
            output.extend_from_slice(&header[..header_size]);
            let start = output.len();
            output.resize(start + length, 0);
            hex::decode_to_slice(raw, &mut output[start..])
                .map_err(|_| invalid("invalid RLP hex bytes"))?;
        }
        Value::Array(children) => {
            if output.len() >= MAX_BYTES {
                return Err(invalid("RLP output exceeds 64 KiB"));
            }
            let start = output.len();
            output.push(0);
            for child in children {
                encode_node(child, depth + 1, nodes, output)?;
            }
            let end = output.len();
            let header_size = prefix(end - start - 1, true, &mut header);
            if end + header_size - 1 > MAX_BYTES {
                return Err(invalid("RLP output exceeds 64 KiB"));
            }
            if header_size > 1 {
                output.resize(end + header_size - 1, 0);
                output.copy_within(start + 1..end, start + header_size);
            }
            output[start..start + header_size].copy_from_slice(&header[..header_size]);
        }
        _ => return Err(invalid("RLP JSON accepts only 0x byte strings and arrays")),
    }
    Ok(())
}

pub(super) fn encode(input: String) -> Result<PowerToolResult, StructuredError> {
    if input.len() > 192 * 1024 {
        return Err(invalid("RLP JSON exceeds 192 KiB"));
    }
    let value: Value = serde_json::from_str(&input).map_err(|_| invalid("invalid RLP JSON"))?;
    let mut bytes = Vec::new();
    encode_node(&value, 0, &mut 0, &mut bytes)?;
    Ok(result(
        format!("0x{}", hex::encode(bytes)),
        vec!["Canonical RLP; JSON leaves are hex bytes, not numbers".into()],
    ))
}

fn long_length(bytes: &[u8], cursor: &mut usize, count: usize) -> Result<usize, StructuredError> {
    let end = cursor
        .checked_add(count)
        .ok_or_else(|| invalid("RLP length overflow"))?;
    let raw = bytes
        .get(*cursor..end)
        .ok_or_else(|| invalid("truncated RLP length"))?;
    if raw.first() == Some(&0) {
        return Err(invalid("noncanonical RLP length has a leading zero"));
    }
    let mut length = 0usize;
    for byte in raw {
        length = length
            .checked_mul(256)
            .and_then(|value| value.checked_add(usize::from(*byte)))
            .ok_or_else(|| invalid("RLP length overflow"))?;
    }
    if length < 56 {
        return Err(invalid("noncanonical RLP long form for short payload"));
    }
    *cursor = end;
    Ok(length)
}

fn decode_node(
    bytes: &[u8],
    cursor: &mut usize,
    depth: usize,
    nodes: &mut usize,
) -> Result<Value, StructuredError> {
    if depth > MAX_DEPTH || *nodes >= MAX_NODES {
        return Err(invalid("RLP exceeds 32 nesting levels or 4096 nodes"));
    }
    *nodes += 1;
    let first = *bytes
        .get(*cursor)
        .ok_or_else(|| invalid("truncated RLP item"))?;
    *cursor += 1;
    if first < 0x80 {
        return Ok(Value::String(format!("0x{first:02x}")));
    }
    let (list, length) = match first {
        0x80..=0xb7 => (false, usize::from(first - 0x80)),
        0xb8..=0xbf => (
            false,
            long_length(bytes, cursor, usize::from(first - 0xb7))?,
        ),
        0xc0..=0xf7 => (true, usize::from(first - 0xc0)),
        _ => (true, long_length(bytes, cursor, usize::from(first - 0xf7))?),
    };
    let end = cursor
        .checked_add(length)
        .ok_or_else(|| invalid("RLP length overflow"))?;
    let payload = bytes
        .get(*cursor..end)
        .ok_or_else(|| invalid("truncated RLP payload"))?;
    if !list {
        if length == 1 && payload[0] < 0x80 {
            return Err(invalid("noncanonical RLP single byte"));
        }
        *cursor = end;
        return Ok(Value::String(format!("0x{}", hex::encode(payload))));
    }
    let mut children = Vec::new();
    while *cursor < end {
        children.push(decode_node(&bytes[..end], cursor, depth + 1, nodes)?);
    }
    Ok(Value::Array(children))
}

pub(super) fn decode(input: String) -> Result<PowerToolResult, StructuredError> {
    let bytes = hex_bytes(&input, MAX_BYTES)?;
    let mut cursor = 0;
    let value = decode_node(&bytes, &mut cursor, 0, &mut 0)?;
    if cursor != bytes.len() {
        return Err(invalid("RLP input contains trailing bytes"));
    }
    let output = serde_json::to_string_pretty(&value)
        .map_err(|_| invalid("RLP output cannot be represented"))?;
    Ok(result(
        output,
        vec![format!("{} encoded bytes; canonical RLP", bytes.len())],
    ))
}
