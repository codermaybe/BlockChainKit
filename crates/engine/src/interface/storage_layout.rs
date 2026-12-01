//! Solidity compiler storageLayout traversal. Slot arithmetic is modulo 2^256;
//! indices, balances and signed values never pass through floating point.
use crate::domain::{
    abi_directory::ReadDirectoryAbiRequest,
    error::{StructuredError, invalid_request},
};
use alloy_primitives::{U256, keccak256};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoragePathPart {
    pub kind: String,
    pub value: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageWord {
    pub slot: String,
    pub value: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageLayoutRequest {
    pub layout: Option<Value>,
    pub selection: Option<ReadDirectoryAbiRequest>,
    pub path: Vec<StoragePathPart>,
    #[serde(default)]
    pub words: Vec<StorageWord>,
}
#[derive(Debug, Serialize)]
pub struct StorageRead {
    pub slot: String,
    pub purpose: String,
}
#[derive(Debug, Serialize)]
pub struct StoragePlan {
    pub slot: String,
    pub offset: usize,
    pub number_of_bytes: String,
    pub type_id: String,
    pub label: String,
    pub encoding: String,
    pub reads: Vec<StorageRead>,
    pub value: Option<Value>,
    pub warnings: Vec<String>,
}
fn fail(message: &str) -> StructuredError {
    invalid_request(message)
}
fn number(raw: &str) -> Result<U256, StructuredError> {
    if raw.is_empty() || raw.len() > 78 {
        return Err(fail(
            "Storage quantity must be a decimal or 0x-prefixed uint256",
        ));
    }
    let (digits, radix) = raw.strip_prefix("0x").map_or((raw, 10), |s| (s, 16));
    if digits.is_empty()
        || !digits.bytes().all(|b| {
            if radix == 16 {
                b.is_ascii_hexdigit()
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return Err(fail("Invalid unsigned storage quantity"));
    }
    U256::from_str_radix(digits, radix).map_err(|_| fail("Storage quantity exceeds uint256"))
}
fn slot_hex(slot: U256) -> String {
    format!("0x{}", hex::encode(slot.to_be_bytes::<32>()))
}
fn add(a: U256, b: U256) -> U256 {
    a.overflowing_add(b).0
}
fn mul(a: U256, b: U256) -> U256 {
    a.overflowing_mul(b).0
}
fn hash_slot(slot: U256) -> U256 {
    U256::from_be_bytes(keccak256(slot.to_be_bytes::<32>()).0)
}
fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str, StructuredError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| fail(&format!("Compiler storageLayout is missing {key}")))
}
fn size(value: &Value) -> Result<usize, StructuredError> {
    let raw = string(value, "numberOfBytes")?;
    raw.parse::<usize>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| fail("Compiler storage type size is invalid or exceeds platform limits"))
}
fn offset(value: &Value) -> Result<usize, StructuredError> {
    value
        .get("offset")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n < 32)
        .ok_or_else(|| fail("Storage offset must be between 0 and 31"))
}
fn type_info<'a>(types: &'a Value, id: &str) -> Result<&'a Value, StructuredError> {
    types.get(id).filter(|v| v.is_object()).ok_or_else(|| {
        fail("Storage type is absent from compiler types; supply complete storageLayout")
    })
}
fn word(raw: &str) -> Result<[u8; 32], StructuredError> {
    let decoded = raw
        .strip_prefix("0x")
        .and_then(|s| hex::decode(s).ok())
        .ok_or_else(|| fail("Storage words must be 0x-prefixed 32-byte hex"))?;
    decoded
        .try_into()
        .map_err(|_| fail("Storage words must contain exactly 32 bytes"))
}
fn signed(raw: &str, bits: usize) -> Result<U256, StructuredError> {
    let negative = raw.starts_with('-');
    let n = number(raw.strip_prefix('-').unwrap_or(raw))?;
    let limit = U256::from(1) << (bits - 1);
    if (negative && n > limit) || (!negative && n >= limit) {
        return Err(fail(
            "Signed mapping key is outside its declared type range",
        ));
    }
    Ok(if negative {
        U256::ZERO.overflowing_sub(n).0
    } else {
        n
    })
}
fn int_bits(label: &str, prefix: &str) -> Option<usize> {
    label
        .strip_prefix(prefix)
        .and_then(|s| {
            if s.is_empty() {
                Some(256)
            } else {
                s.parse().ok()
            }
        })
        .filter(|bits| *bits >= 8 && *bits <= 256 && *bits % 8 == 0)
}
fn mapping_key(raw: &str, key: &Value) -> Result<Vec<u8>, StructuredError> {
    let label = string(key, "label")?;
    if label == "string" {
        return Ok(raw.as_bytes().to_vec());
    }
    if label == "bytes" {
        return raw
            .strip_prefix("0x")
            .and_then(|s| hex::decode(s).ok())
            .ok_or_else(|| fail("bytes mapping keys require 0x-prefixed hex"));
    }
    let mut encoded = [0u8; 32];
    if label == "address" || label.starts_with("contract ") {
        let a = crate::domain::plan::Address::parse(raw)?;
        encoded[12..].copy_from_slice(
            &hex::decode(&a.as_str()[2..]).map_err(|_| fail("Invalid mapping address"))?,
        );
    } else if label == "bool" {
        encoded[31] = match raw {
            "true" | "1" => 1,
            "false" | "0" => 0,
            _ => return Err(fail("bool mapping key must be true or false")),
        };
    } else if let Some(bits) = int_bits(label, "uint") {
        let n = number(raw)?;
        if bits < 256 && n >= (U256::from(1) << bits) {
            return Err(fail("Unsigned mapping key exceeds its declared type"));
        }
        encoded = n.to_be_bytes::<32>();
    } else if let Some(bits) = int_bits(label, "int") {
        encoded = signed(raw, bits)?.to_be_bytes::<32>();
    } else if let Some(n) = label
        .strip_prefix("bytes")
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|n| *n > 0 && *n <= 32)
    {
        let bytes = raw
            .strip_prefix("0x")
            .and_then(|s| hex::decode(s).ok())
            .filter(|v| v.len() == n)
            .ok_or_else(|| {
                fail("Fixed bytes mapping key must have exactly its declared byte length")
            })?;
        encoded[..n].copy_from_slice(&bytes);
    } else {
        return Err(fail(
            "Unsupported mapping key type; use compiler primitive address/bool/int/uint/bytesN/string/bytes, not a user-defined alias",
        ));
    }
    Ok(encoded.to_vec())
}
fn decode_scalar(ty: &Value, data: &[u8]) -> Result<Value, StructuredError> {
    let label = string(ty, "label")?;
    let n = U256::from_be_slice(data);
    if label == "bool" {
        if data.len() != 1 {
            return Err(fail("Bool storage type must occupy one byte"));
        }
        return if n == U256::ZERO {
            Ok(json!(false))
        } else if n == U256::from(1) {
            Ok(json!(true))
        } else {
            Err(fail(
                "Noncanonical bool storage value; confirm layout and block",
            ))
        };
    }
    if label == "address" || label.starts_with("contract ") {
        if data.len() != 20 {
            return Err(fail("Address storage type must occupy 20 bytes"));
        }
        return Ok(json!(format!("0x{}", hex::encode(data))));
    }
    if let Some(bits) = int_bits(label, "uint") {
        if bits / 8 != data.len() {
            return Err(fail(
                "Unsigned type width disagrees with compiler storage byte size",
            ));
        }
        return Ok(json!(n.to_string()));
    }
    if label.starts_with("enum ") {
        return Ok(json!(n.to_string()));
    }
    if let Some(bits) = int_bits(label, "int") {
        if bits / 8 != data.len() {
            return Err(fail(
                "Signed type width disagrees with compiler storage byte size",
            ));
        }
        return Ok(json!(if data[0] & 0x80 == 0 {
            n.to_string()
        } else {
            let mask = if data.len() == 32 {
                U256::MAX
            } else {
                (U256::from(1) << (data.len() * 8)) - U256::from(1)
            };
            format!("-{}", ((!n) & mask) + U256::from(1))
        }));
    }
    if label
        .strip_prefix("bytes")
        .and_then(|n| n.parse::<usize>().ok())
        .is_some_and(|n| n == data.len() && n > 0 && n <= 32)
    {
        return Ok(json!(format!("0x{}", hex::encode(data))));
    }
    Err(fail(&format!(
        "Unsupported storage leaf '{label}': user-defined value types, external/internal function pointers, fixed-point and unknown compiler types require an explicit underlying primitive layout"
    )))
}

pub fn plan_storage_layout(request: StorageLayoutRequest) -> Result<StoragePlan, StructuredError> {
    if request.path.is_empty()
        || request.path.len() > 64
        || request.words.len() > 256
        || request.path.iter().any(|p| p.value.len() > 4096)
    {
        return Err(fail(
            "Use 1–64 path components, keys up to 4096 bytes, and at most 256 storage words",
        ));
    }
    let layout = request
        .layout
        .as_ref()
        .ok_or_else(|| fail("Supply raw storageLayout or a current artifact selection"))?;
    if serde_json::to_vec(layout).map_or(usize::MAX, |v| v.len()) > 1024 * 1024 {
        return Err(fail("storageLayout exceeds 1 MiB"));
    }
    let layout = layout.get("storageLayout").unwrap_or(layout);
    let types = layout
        .get("types")
        .filter(|v| v.as_object().is_some_and(|m| m.len() <= 4096))
        .ok_or_else(|| fail("storageLayout requires at most 4096 compiler types"))?;
    let variables = layout
        .get("storage")
        .and_then(Value::as_array)
        .ok_or_else(|| fail("storageLayout requires compiler storage entries"))?;
    let first = &request.path[0];
    if first.kind != "field" {
        return Err(fail(
            "Start the storage path with a field component naming a state variable",
        ));
    }
    let matching: Vec<_> = variables
        .iter()
        .filter(|v| v.get("label").and_then(Value::as_str) == Some(first.value.as_str()))
        .collect();
    if matching.len() != 1 {
        return Err(fail(
            "State variable is missing or ambiguous; use a layout containing one unambiguous variable label",
        ));
    }
    let initial = matching[0];
    let mut slot = number(string(initial, "slot")?)?;
    let mut off = offset(initial)?;
    let mut id = string(initial, "type")?.to_owned();
    let mut words = std::collections::HashMap::new();
    for item in &request.words {
        let slot = number(&item.slot)?;
        if words.insert(slot, word(&item.value)?).is_some() {
            return Err(fail("Duplicate supplied storage slots are ambiguous"));
        }
    }
    let mut reads = Vec::new();
    let mut warnings = Vec::new();
    let mut pending = false;
    for part in request.path.iter().skip(1) {
        let ty = type_info(types, &id)?;
        let encoding = string(ty, "encoding")?;
        match (part.kind.as_str(), encoding) {
            ("key", "mapping") => {
                let key = type_info(types, string(ty, "key")?)?;
                let mut material = mapping_key(&part.value, key)?;
                material.extend_from_slice(&slot.to_be_bytes::<32>());
                slot = U256::from_be_bytes(keccak256(material).0);
                off = 0;
                id = string(ty, "value")?.to_owned();
            }
            ("field", "inplace") if ty.get("members").is_some() => {
                let members = ty
                    .get("members")
                    .and_then(Value::as_array)
                    .ok_or_else(|| fail("Invalid compiler struct members"))?;
                let matching: Vec<_> = members
                    .iter()
                    .filter(|m| m.get("label").and_then(Value::as_str) == Some(part.value.as_str()))
                    .collect();
                if matching.len() != 1 {
                    return Err(fail("Struct member is missing or ambiguous"));
                }
                let member = matching[0];
                slot = add(slot, number(string(member, "slot")?)?);
                off = offset(member)?;
                id = string(member, "type")?.to_owned();
            }
            ("index", "dynamic_array" | "inplace") if ty.get("base").is_some() => {
                let index = number(&part.value)?;
                let base_id = string(ty, "base")?;
                let base = type_info(types, base_id)?;
                let base_size = size(base)?;
                let length = if encoding == "dynamic_array" {
                    reads.push(StorageRead {
                        slot: slot_hex(slot),
                        purpose: "array_length".into(),
                    });
                    let Some(raw) = words.get(&slot) else {
                        pending = true;
                        break;
                    };
                    U256::from_be_bytes(*raw)
                } else {
                    let label = string(ty, "label")?;
                    let length = label
                        .rsplit_once('[')
                        .and_then(|(_, tail)| tail.strip_suffix(']'))
                        .ok_or_else(|| {
                            fail("Cannot determine static array length from compiler label")
                        })?;
                    number(length)?
                };
                if index >= length {
                    return Err(fail(
                        "Array index is outside the stored/compiler-declared array length",
                    ));
                }
                if encoding == "dynamic_array" {
                    slot = hash_slot(slot);
                }
                let packed = string(base, "encoding")? == "inplace"
                    && base.get("members").is_none()
                    && base.get("base").is_none()
                    && base_size <= 32;
                if packed {
                    let per_slot = U256::from(32 / base_size);
                    slot = add(slot, index / per_slot);
                    off = usize::try_from(index % per_slot)
                        .map_err(|_| fail("Invalid packed index"))?
                        * base_size;
                } else {
                    let stride = base_size
                        .checked_add(31)
                        .ok_or_else(|| fail("Array stride overflow"))?
                        / 32;
                    slot = add(slot, mul(index, U256::from(stride)));
                    off = 0;
                }
                id = base_id.to_owned();
            }
            _ => {
                return Err(fail(
                    "Path component does not match storage type: structs use field, mappings use key, arrays use index; select a scalar leaf",
                ));
            }
        }
    }
    let ty = type_info(types, &id)?;
    let encoding = string(ty, "encoding")?;
    let label = string(ty, "label")?;
    let nbytes = size(ty)?;
    let mut value = None;
    if !pending {
        if encoding == "bytes" {
            reads.push(StorageRead {
                slot: slot_hex(slot),
                purpose: "bytes_header".into(),
            });
            if let Some(header) = words.get(&slot) {
                let mut decoded = Vec::new();
                if header[31] & 1 == 0 {
                    let len = usize::from(header[31] / 2);
                    if len > 31 {
                        return Err(fail("Invalid short bytes/string header"));
                    }
                    decoded.extend_from_slice(&header[..len]);
                } else {
                    let length = (U256::from_be_bytes(*header) - U256::from(1)) / U256::from(2);
                    let len = usize::try_from(length).ok().filter(|n| *n >= 32 && *n <= 4096)
                        .ok_or_else(|| fail("Long bytes/string length must be 32–4096 bytes; inspect larger data manually"))?;
                    let start = hash_slot(slot);
                    let mut all = true;
                    for index in 0..len.div_ceil(32) {
                        let chunk = add(start, U256::from(index));
                        reads.push(StorageRead {
                            slot: slot_hex(chunk),
                            purpose: "bytes_data".into(),
                        });
                        if let Some(raw) = words.get(&chunk) {
                            decoded.extend_from_slice(raw);
                        } else {
                            all = false;
                        }
                    }
                    if !all {
                        pending = true;
                    }
                    decoded.truncate(len);
                }
                if !pending {
                    value = Some(if label == "string" {
                        json!(String::from_utf8(decoded).map_err(|_| fail(
                            "Stored string is not UTF-8; inspect as bytes using the returned slots"
                        ))?)
                    } else {
                        json!(format!("0x{}", hex::encode(decoded)))
                    });
                }
            }
        } else if encoding == "inplace"
            && ty.get("members").is_none()
            && ty.get("base").is_none()
            && nbytes <= 32
        {
            if off + nbytes > 32 {
                return Err(fail(
                    "Packed storage leaf crosses a slot boundary; compiler layout is invalid",
                ));
            }
            reads.push(StorageRead {
                slot: slot_hex(slot),
                purpose: "value".into(),
            });
            // Reject unsupported types even before a network read.
            decode_scalar(ty, &[0u8; 32][..nbytes])?;
            if let Some(raw) = words.get(&slot) {
                value = Some(decode_scalar(ty, &raw[32 - off - nbytes..32 - off])?);
            }
            if label.starts_with("enum ") {
                warnings.push("Enum decoded as its numeric ordinal; compiler storageLayout does not include member names or a valid-ordinal bound".into());
            }
        } else {
            return Err(fail(
                "Select a scalar leaf: append a struct field, array index or mapping key; whole-container decoding is not supported",
            ));
        }
    }
    if pending {
        warnings.push("Additional storage words are required; read the returned slots at the same block and submit the same path again".into());
    }
    let mut seen = std::collections::HashSet::new();
    reads.retain(|read| seen.insert(read.slot.clone()));
    Ok(StoragePlan {
        slot: slot_hex(slot),
        offset: off,
        number_of_bytes: nbytes.to_string(),
        type_id: id,
        label: label.into(),
        encoding: encoding.into(),
        reads,
        value,
        warnings,
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecodeStorageWordRequest {
    pub label: String,
    pub encoding: String,
    pub number_of_bytes: String,
    pub offset: usize,
    pub word: String,
}

/// Reuse a scalar slot plan to decode before/after words without another RPC.
pub fn decode_storage_layout_word(
    request: DecodeStorageWordRequest,
) -> Result<Value, StructuredError> {
    let n = request
        .number_of_bytes
        .parse::<usize>()
        .ok()
        .filter(|n| *n > 0 && *n <= 32)
        .ok_or_else(|| fail("Scalar storage word decoder requires a 1–32 byte leaf"))?;
    if request.encoding != "inplace"
        || request.offset >= 32
        || request.offset + n > 32
        || request.label.len() > 256
    {
        return Err(fail(
            "Scalar decoder requires an inplace leaf and a valid packed offset; bytes/string/containers require the layout planner",
        ));
    }
    let raw = word(&request.word)?;
    decode_scalar(
        &json!({"label":request.label}),
        &raw[32 - request.offset - n..32 - request.offset],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(
        layout: Value,
        path: Vec<(&str, &str)>,
        words: Vec<(&str, String)>,
    ) -> StorageLayoutRequest {
        StorageLayoutRequest {
            layout: Some(layout),
            selection: None,
            path: path
                .into_iter()
                .map(|(kind, value)| StoragePathPart {
                    kind: kind.into(),
                    value: value.into(),
                })
                .collect(),
            words: words
                .into_iter()
                .map(|(slot, value)| StorageWord {
                    slot: slot.into(),
                    value,
                })
                .collect(),
        }
    }
    #[test]
    fn nested_mapping_signed_keys_are_sign_extended() {
        let layout = json!({"storage":[{"label":"m","slot":"2","offset":0,"type":"m"}],"types":{
            "m":{"label":"mapping(int8 => uint8)","encoding":"mapping","numberOfBytes":"32","key":"i","value":"u"},
            "i":{"label":"int8","encoding":"inplace","numberOfBytes":"1"},"u":{"label":"uint8","encoding":"inplace","numberOfBytes":"1"}}});
        let result =
            plan_storage_layout(request(layout, vec![("field", "m"), ("key", "-1")], vec![]))
                .unwrap();
        let mut input = vec![255; 32];
        input.extend_from_slice(&U256::from(2).to_be_bytes::<32>());
        assert_eq!(result.slot, format!("0x{}", hex::encode(keccak256(input))));
    }
    #[test]
    fn packed_signed_struct_member_uses_low_order_offset() {
        let layout = json!({"storage":[{"label":"s","slot":"5","offset":0,"type":"s"}],"types":{
            "s":{"label":"struct S","encoding":"inplace","numberOfBytes":"32","members":[{"label":"a","slot":"0","offset":1,"type":"i"}]},
            "i":{"label":"int16","encoding":"inplace","numberOfBytes":"2"}}});
        let mut raw = [0u8; 32];
        raw[29] = 255;
        raw[30] = 254;
        let result = plan_storage_layout(request(
            layout,
            vec![("field", "s"), ("field", "a")],
            vec![("5", format!("0x{}", hex::encode(raw)))],
        ))
        .unwrap();
        assert_eq!(result.value, Some(json!("-2")));
    }
    #[test]
    fn dynamic_array_requires_length_and_rejects_out_of_bounds() {
        let layout = json!({"storage":[{"label":"a","slot":"0","offset":0,"type":"a"}],"types":{
            "a":{"label":"uint24[]","encoding":"dynamic_array","numberOfBytes":"32","base":"u"},
            "u":{"label":"uint24","encoding":"inplace","numberOfBytes":"3"}}});
        let pending = plan_storage_layout(request(
            layout.clone(),
            vec![("field", "a"), ("index", "10")],
            vec![],
        ))
        .unwrap();
        assert_eq!(pending.reads[0].purpose, "array_length");
        assert!(
            plan_storage_layout(request(
                layout,
                vec![("field", "a"), ("index", "10")],
                vec![("0", slot_hex(U256::from(10)))]
            ))
            .is_err()
        );
    }
    #[test]
    fn fixed_bytes_mapping_keys_are_right_padded() {
        let ty = json!({"label":"bytes2"});
        let bytes = mapping_key("0x1234", &ty).unwrap();
        assert_eq!(&bytes[..2], &[0x12, 0x34]);
        assert!(bytes[2..].iter().all(|b| *b == 0));
    }
}

#[cfg(test)]
mod array_tests {
    use super::*;
    #[test]
    fn uint24_array_does_not_straddle_slot_boundaries() {
        let layout = json!({"storage":[{"label":"a","slot":"0","offset":0,"type":"a"}],"types":{
            "a":{"label":"uint24[]","encoding":"dynamic_array","numberOfBytes":"32","base":"u"},
            "u":{"label":"uint24","encoding":"inplace","numberOfBytes":"3"}}});
        let value_slot = add(hash_slot(U256::ZERO), U256::from(1));
        let mut raw = [0u8; 32];
        raw[20..23].copy_from_slice(&[1, 2, 3]);
        let result = plan_storage_layout(StorageLayoutRequest {
            layout: Some(layout),
            selection: None,
            path: vec![
                StoragePathPart {
                    kind: "field".into(),
                    value: "a".into(),
                },
                StoragePathPart {
                    kind: "index".into(),
                    value: "13".into(),
                },
            ],
            words: vec![
                StorageWord {
                    slot: "0".into(),
                    value: slot_hex(U256::from(20)),
                },
                StorageWord {
                    slot: slot_hex(value_slot),
                    value: format!("0x{}", hex::encode(raw)),
                },
            ],
        })
        .unwrap();
        assert_eq!(result.offset, 9);
        assert_eq!(result.slot, slot_hex(value_slot));
        assert_eq!(result.value, Some(json!("66051")));
    }
    #[test]
    fn nested_dynamic_arrays_decode_maximum_long_bytes_with_all_required_words() {
        let layout = json!({"storage":[{"label":"a","slot":"0","offset":0,"type":"outer"}],"types":{
            "outer":{"label":"bytes[][]","encoding":"dynamic_array","numberOfBytes":"32","base":"inner"},
            "inner":{"label":"bytes[]","encoding":"dynamic_array","numberOfBytes":"32","base":"bytes"},
            "bytes":{"label":"bytes","encoding":"bytes","numberOfBytes":"32"}}});
        let request = |words| StorageLayoutRequest {
            layout: Some(layout.clone()),
            selection: None,
            path: vec![
                StoragePathPart {
                    kind: "field".into(),
                    value: "a".into(),
                },
                StoragePathPart {
                    kind: "index".into(),
                    value: "0".into(),
                },
                StoragePathPart {
                    kind: "index".into(),
                    value: "0".into(),
                },
            ],
            words,
        };
        let inner_slot = hash_slot(U256::ZERO);
        let header_slot = hash_slot(inner_slot);
        let data_start = hash_slot(header_slot);
        let mut words = vec![
            StorageWord {
                slot: "0".into(),
                value: slot_hex(U256::from(1)),
            },
            StorageWord {
                slot: slot_hex(inner_slot),
                value: slot_hex(U256::from(1)),
            },
        ];
        let header_plan = plan_storage_layout(request(
            words
                .iter()
                .map(|w| StorageWord {
                    slot: w.slot.clone(),
                    value: w.value.clone(),
                })
                .collect(),
        ))
        .unwrap();
        assert!(header_plan.value.is_none());
        assert!(
            header_plan
                .reads
                .iter()
                .any(|read| read.slot == slot_hex(header_slot) && read.purpose == "bytes_header")
        );
        words.push(StorageWord {
            slot: slot_hex(header_slot),
            value: slot_hex(U256::from(4096 * 2 + 1)),
        });
        let data_plan = plan_storage_layout(request(
            words
                .iter()
                .map(|w| StorageWord {
                    slot: w.slot.clone(),
                    value: w.value.clone(),
                })
                .collect(),
        ))
        .unwrap();
        assert!(data_plan.value.is_none());
        assert_eq!(
            data_plan
                .reads
                .iter()
                .filter(|read| read.purpose == "bytes_data")
                .count(),
            128
        );
        for index in 0..128 {
            words.push(StorageWord {
                slot: slot_hex(add(data_start, U256::from(index))),
                value: format!("0x{}", "ab".repeat(32)),
            });
        }
        assert_eq!(words.len(), 131);
        let complete = plan_storage_layout(request(words)).unwrap();
        assert_eq!(complete.reads.len(), 131);
        assert_eq!(
            complete.value,
            Some(json!(format!("0x{}", "ab".repeat(4096))))
        );
    }
}
