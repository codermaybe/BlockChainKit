//! Strict and bounded ABI interpretation, with one error per evidence item.
pub(crate) mod call_tree;
pub mod simulation;
mod state_overrides;
use alloy_dyn_abi::{DynSolType, DynSolValue, EventExt, FunctionExt, JsonAbiExt, Specifier};
use alloy_json_abi::{JsonAbi, Param};
use alloy_primitives::{B256, U256};
use serde_json::Value;

use super::evm_abi::{json_value, parse_abi};
use crate::domain::{
    error::{StructuredError, invalid_request},
    plan::Address,
    transaction_debug::{
        DecodeError, DecodeItem, DecodedAbiValue, DecodedParameter, DecodedReceiptLog,
    },
};

const MAX_BYTES: usize = 64 * 1024;
const MAX_NODES: usize = 4096;
pub(crate) const MAX_LOGS: usize = 1024;
pub(crate) const MAX_RESULT_BYTES: usize = 1024 * 1024;

pub(crate) struct DebugAbi {
    abi: JsonAbi,
}

impl DebugAbi {
    pub(crate) fn new(raw: &str) -> Result<Self, StructuredError> {
        if raw.len() > 256 * 1024 {
            return Err(invalid_request("ABI exceeds 256 KiB"));
        }
        let shape: Value =
            serde_json::from_str(raw).map_err(|_| invalid_request("Invalid ABI JSON"))?;
        if shape.as_array().is_none_or(|items| items.len() > 256) {
            return Err(invalid_request(
                "ABI must be an array of at most 256 entries",
            ));
        }
        super::evm_abi::validate_description_shape(&shape, 0)?;
        validate_array_dimensions(&shape)?;
        let abi = parse_abi(raw)?;
        for params in abi
            .functions
            .values()
            .flatten()
            .flat_map(|f| [&f.inputs, &f.outputs])
            .chain(abi.errors.values().flatten().map(|e| &e.inputs))
        {
            validate_params(params)?;
        }
        for event in abi.events.values().flatten() {
            if event.inputs.len() > 64 {
                return Err(invalid_request("Event exceeds 64 parameters"));
            }
            let mut nodes = 0usize;
            for param in &event.inputs {
                let ty = param
                    .resolve()
                    .map_err(|_| invalid_request("Invalid event parameter type"))?;
                nodes = nodes.saturating_add(super::evm_codec::type_nodes(&ty, 0)?);
            }
            if nodes > MAX_NODES || event.resolve().is_err() {
                return Err(invalid_request(
                    "Event type expansion or topic count exceeds limits",
                ));
            }
        }
        Ok(Self { abi })
    }

    pub(crate) fn input(&self, raw: &str) -> DecodeItem {
        let result = (|| {
            let bytes = data(raw)?;
            let selector = bytes
                .get(..4)
                .ok_or_else(|| failure("missing_selector", "Input has no four-byte selector"))?;
            let candidates: Vec<_> = self
                .abi
                .functions
                .values()
                .flatten()
                .filter(|f| f.selector().as_slice() == selector)
                .collect();
            let function = unique(&candidates)?;
            preflight(&function.inputs, &bytes[4..])?;
            let values = function
                .abi_decode_input(&bytes[4..])
                .map_err(|_| layout())?;
            if function.abi_encode_input(&values).map_err(|_| layout())? != bytes {
                return Err(layout());
            }
            Ok(DecodedAbiValue {
                signature: function.signature(),
                selector: Some(format!("0x{}", hex::encode(selector))),
                parameters: params(&function.inputs, &values),
            })
        })();
        item(raw, result)
    }

    pub(crate) fn output(&self, input: &str, raw: &str) -> DecodeItem {
        let result = (|| {
            let input_bytes = data(input)?;
            let selector = input_bytes
                .get(..4)
                .ok_or_else(|| failure("missing_selector", "Input has no four-byte selector"))?;
            let candidates: Vec<_> = self
                .abi
                .functions
                .values()
                .flatten()
                .filter(|f| f.selector().as_slice() == selector)
                .collect();
            let function = unique(&candidates)?;
            let bytes = data(raw)?;
            preflight(&function.outputs, &bytes)?;
            let values = function.abi_decode_output(&bytes).map_err(|_| layout())?;
            if function.abi_encode_output(&values).map_err(|_| layout())? != bytes {
                return Err(layout());
            }
            Ok(DecodedAbiValue {
                signature: function.signature(),
                selector: Some(format!("0x{}", hex::encode(selector))),
                parameters: params(&function.outputs, &values),
            })
        })();
        item(raw, result)
    }

    pub(crate) fn revert(&self, raw: &str) -> DecodeItem {
        let result = (|| {
            let bytes = data(raw)?;
            let selector = bytes.get(..4).ok_or_else(|| {
                failure("missing_selector", "Revert data has no four-byte selector")
            })?;
            let standard = [
                alloy_json_abi::Error::parse("Error(string)").map_err(|_| layout())?,
                alloy_json_abi::Error::parse("Panic(uint256)").map_err(|_| layout())?,
            ];
            let mut candidates: Vec<_> = self
                .abi
                .errors
                .values()
                .flatten()
                .filter(|e| e.selector().as_slice() == selector)
                .collect();
            for builtin in &standard {
                if builtin.selector().as_slice() == selector
                    && !candidates
                        .iter()
                        .any(|e| e.signature() == builtin.signature())
                {
                    candidates.push(builtin);
                }
            }
            let error = unique(&candidates)?;
            preflight(&error.inputs, &bytes[4..])?;
            let values = error.abi_decode_input(&bytes[4..]).map_err(|_| layout())?;
            if error.abi_encode_input(&values).map_err(|_| layout())? != bytes {
                return Err(layout());
            }
            Ok(DecodedAbiValue {
                signature: error.signature(),
                selector: Some(format!("0x{}", hex::encode(selector))),
                parameters: params(&error.inputs, &values),
            })
        })();
        item(raw, result)
    }

    pub(crate) fn log(&self, raw: &Value, focus: &Address) -> DecodedReceiptLog {
        let address = raw
            .get("address")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let log_index = log_quantity(&raw["logIndex"]);
        let topics: Vec<String> = raw
            .get("topics")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        let raw_data = raw.get("data").and_then(Value::as_str).map(str::to_owned);
        let result = (|| {
            let emitter = address
                .as_deref()
                .and_then(|a| Address::parse(a).ok())
                .ok_or_else(|| failure("malformed_log", "Log address is malformed"))?;
            let source_topics = raw
                .get("topics")
                .and_then(Value::as_array)
                .filter(|t| t.len() <= 4)
                .ok_or_else(|| failure("malformed_log", "Log topics are malformed"))?;
            let topics = source_topics
                .iter()
                .map(|t| {
                    t.as_str()
                        .and_then(|s| s.parse::<B256>().ok())
                        .ok_or_else(|| failure("malformed_log", "Log topic is not 32 bytes"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let bytes = data(
                raw_data
                    .as_deref()
                    .ok_or_else(|| failure("malformed_log", "Log data is missing"))?,
            )?;
            if emitter != *focus {
                return Err(failure(
                    "address_mismatch",
                    "Log emitter differs from the focus contract",
                ));
            }
            let candidates: Vec<_> = self
                .abi
                .events
                .values()
                .flatten()
                .filter(|e| !e.anonymous && Some(e.selector()) == topics.first().copied())
                .collect();
            let event = unique(&candidates)?;
            let body_types = event
                .inputs
                .iter()
                .filter(|p| !p.indexed)
                .map(|p| p.resolve().map_err(|_| layout()))
                .collect::<Result<Vec<_>, _>>()?;
            preflight_types(&body_types, &bytes)?;
            for (parameter, topic) in event
                .inputs
                .iter()
                .filter(|p| p.indexed)
                .zip(topics.iter().skip(1))
            {
                let ty = parameter.resolve().map_err(|_| layout())?;
                if !matches!(
                    ty,
                    DynSolType::String
                        | DynSolType::Bytes
                        | DynSolType::Array(_)
                        | DynSolType::FixedArray(..)
                        | DynSolType::Tuple(_)
                ) {
                    canonical_word(&ty, topic.as_slice())?;
                }
            }
            let decoded = event
                .decode_log_parts(topics.iter().copied(), &bytes)
                .map_err(|_| layout())?;
            let canonical = decoded.encode_log_data();
            if canonical.topics() != topics || canonical.data.as_ref() != bytes {
                return Err(layout());
            }
            let mut indexed = decoded.indexed.iter();
            let mut body = decoded.body.iter();
            let parameters = event
                .inputs
                .iter()
                .map(|p| {
                    let value = if p.indexed {
                        indexed.next()
                    } else {
                        body.next()
                    }
                    .ok_or_else(layout)?;
                    let ty = p.resolve().map_err(|_| layout())?;
                    let hashed = p.indexed
                        && matches!(
                            ty,
                            DynSolType::String
                                | DynSolType::Bytes
                                | DynSolType::Array(_)
                                | DynSolType::FixedArray(..)
                                | DynSolType::Tuple(_)
                        );
                    Ok(DecodedParameter {
                        name: p.name.clone(),
                        kind: p.selector_type().into_owned(),
                        value: json_value(value),
                        indexed: p.indexed,
                        hashed,
                    })
                })
                .collect::<Result<Vec<_>, DecodeError>>()?;
            Ok(DecodedAbiValue {
                signature: event.signature(),
                selector: Some(format!("0x{}", hex::encode(event.selector()))),
                parameters,
            })
        })();
        DecodedReceiptLog {
            raw: raw.clone(),
            address,
            log_index,
            topics,
            data: raw_data.clone(),
            decode: item(raw_data.as_deref().unwrap_or(""), result),
        }
    }
}

pub(crate) fn log_quantity(value: &Value) -> Option<String> {
    let digits = value.as_str()?.strip_prefix("0x")?;
    if digits.is_empty()
        || digits.len() > 64
        || (digits.len() > 1 && digits.starts_with('0'))
        || !digits.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    U256::from_str_radix(digits, 16).ok().map(|n| n.to_string())
}

fn validate_params(params: &[Param]) -> Result<(), StructuredError> {
    if params.len() > 64 {
        return Err(invalid_request("ABI exceeds 64 parameters"));
    }
    let mut nodes = 0usize;
    for param in params {
        let ty = param
            .resolve()
            .map_err(|_| invalid_request("Invalid ABI parameter type"))?;
        nodes = nodes.saturating_add(super::evm_codec::type_nodes(&ty, 0)?);
    }
    if nodes > MAX_NODES {
        return Err(invalid_request("ABI type expansion exceeds 4096 elements"));
    }
    Ok(())
}

fn validate_array_dimensions(value: &Value) -> Result<(), StructuredError> {
    match value {
        Value::String(text) if text.bytes().filter(|b| *b == b'[').count() > 64 => {
            Err(invalid_request("ABI exceeds 64 array dimensions"))
        }
        Value::Array(values) => values.iter().try_for_each(validate_array_dimensions),
        Value::Object(values) => values.values().try_for_each(validate_array_dimensions),
        _ => Ok(()),
    }
}
fn failure(kind: &str, message: &str) -> DecodeError {
    DecodeError::new(kind, message)
}
fn layout() -> DecodeError {
    failure(
        "malformed_data",
        "Bytes do not match the canonical ABI layout",
    )
}
fn unique<'a, T>(candidates: &[&'a T]) -> Result<&'a T, DecodeError> {
    match candidates {
        [] => Err(failure(
            "unknown_selector",
            "No ABI signature matches this selector or topic",
        )),
        [only] => Ok(*only),
        _ => Err(failure(
            "ambiguous",
            "Multiple ABI entries match; select an unambiguous ABI",
        )),
    }
}
fn item(raw: &str, result: Result<DecodedAbiValue, DecodeError>) -> DecodeItem {
    match result {
        Ok(decoded) => DecodeItem::Decoded {
            raw: raw.into(),
            decoded,
        },
        Err(error) => DecodeItem::Error {
            raw: raw.into(),
            error,
        },
    }
}
fn data(raw: &str) -> Result<Vec<u8>, DecodeError> {
    if raw.len() > MAX_BYTES * 2 + 2 {
        return Err(failure("size_limit", "Decode data exceeds 64 KiB"));
    }
    hex::decode(raw.strip_prefix("0x").ok_or_else(layout)?).map_err(|_| layout())
}
fn params(params: &[Param], values: &[DynSolValue]) -> Vec<DecodedParameter> {
    params
        .iter()
        .zip(values)
        .map(|(p, v)| DecodedParameter {
            name: p.name.clone(),
            kind: p.selector_type().into_owned(),
            value: json_value(v),
            indexed: false,
            hashed: false,
        })
        .collect()
}

// Count the actual traversed layout before Alloy allocates dynamic values. Nested
// aliased offsets cannot multiply work beyond the same fixed 4096-node budget.
fn preflight(params: &[Param], bytes: &[u8]) -> Result<(), DecodeError> {
    let types = params
        .iter()
        .map(|p| p.resolve().map_err(|_| layout()))
        .collect::<Result<Vec<_>, _>>()?;
    preflight_types(&types, bytes)
}
fn preflight_types(types: &[DynSolType], bytes: &[u8]) -> Result<(), DecodeError> {
    let mut walker = Layout {
        bytes,
        nodes: 0,
        decoded_bytes: 0,
    };
    walker.sequence(types.iter(), 0, 0)
}
struct Layout<'a> {
    bytes: &'a [u8],
    nodes: usize,
    decoded_bytes: usize,
}
impl Layout<'_> {
    fn word(&self, at: usize) -> Result<usize, DecodeError> {
        let end = at.checked_add(32).ok_or_else(layout)?;
        let bytes = self.bytes.get(at..end).ok_or_else(layout)?;
        usize::try_from(U256::from_be_slice(bytes)).map_err(|_| layout())
    }
    fn sequence<'a>(
        &mut self,
        types: impl IntoIterator<Item = &'a DynSolType>,
        base: usize,
        depth: usize,
    ) -> Result<(), DecodeError> {
        let mut head = base;
        for ty in types {
            if ty.is_dynamic() {
                let offset = self.word(head)?;
                if !offset.is_multiple_of(32) {
                    return Err(layout());
                }
                self.value(ty, base.checked_add(offset).ok_or_else(layout)?, depth + 1)?;
                head = head.checked_add(32).ok_or_else(layout)?;
            } else {
                head = self.value(ty, head, depth + 1)?;
            }
        }
        Ok(())
    }
    fn value(&mut self, ty: &DynSolType, at: usize, depth: usize) -> Result<usize, DecodeError> {
        self.nodes += 1;
        if self.nodes > MAX_NODES || depth > 32 {
            return Err(failure(
                "size_limit",
                "Decoded ABI expansion exceeds its work budget",
            ));
        }
        match ty {
            DynSolType::String | DynSolType::Bytes => {
                let len = self.word(at)?;
                self.decoded_bytes = self.decoded_bytes.saturating_add(len);
                if self.decoded_bytes > MAX_BYTES {
                    return Err(failure("size_limit", "Decoded bytes exceed 64 KiB"));
                }
                let padded = len.checked_add(31).ok_or_else(layout)? / 32 * 32;
                let end = at
                    .checked_add(32)
                    .and_then(|n| n.checked_add(padded))
                    .ok_or_else(layout)?;
                if end > self.bytes.len() {
                    return Err(layout());
                }
                Ok(end)
            }
            DynSolType::Array(inner) => {
                let count = self.word(at)?;
                if count > MAX_NODES {
                    return Err(failure("size_limit", "Dynamic array exceeds 4096 elements"));
                }
                self.sequence(
                    std::iter::repeat_n(inner.as_ref(), count),
                    at.checked_add(32).ok_or_else(layout)?,
                    depth,
                )?;
                Ok(at)
            }
            DynSolType::FixedArray(inner, count) => {
                self.sequence(std::iter::repeat_n(inner.as_ref(), *count), at, depth)?;
                if ty.is_dynamic() {
                    Ok(at)
                } else {
                    at.checked_add(static_size(ty)?).ok_or_else(layout)
                }
            }
            DynSolType::Tuple(types) => {
                self.sequence(types.iter(), at, depth)?;
                if ty.is_dynamic() {
                    Ok(at)
                } else {
                    at.checked_add(static_size(ty)?).ok_or_else(layout)
                }
            }
            _ => {
                let end = at.checked_add(32).ok_or_else(layout)?;
                if end > self.bytes.len() {
                    return Err(layout());
                }
                canonical_word(ty, &self.bytes[at..end])?;
                Ok(end)
            }
        }
    }
}

// Alloy preserves full-width integer words even for uint8/int8 descriptors.
// Explicit width/padding validation is required in addition to re-encoding.
fn canonical_word(ty: &DynSolType, word: &[u8]) -> Result<(), DecodeError> {
    let valid = match ty {
        DynSolType::Uint(bits) => word[..32 - bits / 8].iter().all(|b| *b == 0),
        DynSolType::Int(bits) => {
            let prefix = 32 - bits / 8;
            let pad = if word[prefix] & 0x80 == 0 { 0 } else { 0xff };
            word[..prefix].iter().all(|b| *b == pad)
        }
        DynSolType::Address => word[..12].iter().all(|b| *b == 0),
        DynSolType::Bool => word[..31].iter().all(|b| *b == 0) && word[31] <= 1,
        DynSolType::FixedBytes(length) => word[*length..].iter().all(|b| *b == 0),
        DynSolType::Function => word[24..].iter().all(|b| *b == 0),
        _ => false,
    };
    if valid { Ok(()) } else { Err(layout()) }
}
fn static_size(ty: &DynSolType) -> Result<usize, DecodeError> {
    match ty {
        DynSolType::FixedArray(inner, n) => static_size(inner)?.checked_mul(*n).ok_or_else(layout),
        DynSolType::Tuple(items) => items.iter().try_fold(0usize, |sum, item| {
            sum.checked_add(static_size(item)?).ok_or_else(layout)
        }),
        _ => Ok(32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn decode_kind(item: &DecodeItem) -> &str {
        match item {
            DecodeItem::Error { error, .. } => &error.kind,
            _ => "decoded",
        }
    }
    fn decoder(lines: &[&str]) -> DebugAbi {
        DebugAbi::new(&json!(lines).to_string()).unwrap()
    }
    fn encoded(abi: &str, signature: &str, args: &[&str]) -> String {
        super::super::evm_abi::encode_contract_call(
            abi,
            signature,
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
        .unwrap()
    }
    #[test]
    fn overloads_tuples_and_large_integers_decode_with_exact_selectors() {
        let abi = json!([
            "function inspect(address who)",
            "function inspect(uint256 amount)",
            "function route((address,uint256) entry)"
        ])
        .to_string();
        let decoder = DebugAbi::new(&abi).unwrap();
        for (signature, args, expected) in [
            (
                "inspect(uint256)",
                vec!["340282366920938463463374607431768211455"],
                json!("340282366920938463463374607431768211455"),
            ),
            (
                "route((address,uint256))",
                vec!["(0x1111111111111111111111111111111111111111,9007199254740993)"],
                json!([
                    "0x1111111111111111111111111111111111111111",
                    "9007199254740993"
                ]),
            ),
        ] {
            let data = encoded(&abi, signature, &args);
            let DecodeItem::Decoded { decoded, .. } = decoder.input(&data) else {
                panic!("expected decoded {signature}")
            };
            assert_eq!(decoded.signature, signature);
            assert_eq!(decoded.selector.as_deref(), Some(&data[..10]));
            assert_eq!(decoded.parameters[0].value, expected);
        }
    }
    #[test]
    fn selector_collision_never_chooses_the_candidate_that_happens_to_decode() {
        let abi = json!([
            "function burn(uint256)",
            "function collate_propagate_storage(bytes16)"
        ])
        .to_string();
        let parsed = parse_abi(&abi).unwrap();
        let functions = parsed.functions.values().flatten().collect::<Vec<_>>();
        assert_eq!(functions[0].selector(), functions[1].selector());
        let raw = encoded(&abi, "burn(uint256)", &["1"]);
        assert_eq!(
            decode_kind(&DebugAbi::new(&abi).unwrap().input(&raw)),
            "ambiguous"
        );
    }
    #[test]
    fn malformed_unknown_and_noncanonical_calldata_keep_raw_and_fail_explicitly() {
        let abi = json!(["function flag(bool)", "function text(string)"]).to_string();
        let decoder = DebugAbi::new(&abi).unwrap();
        let mut trailing = encoded(&abi, "flag(bool)", &["true"]);
        trailing.push_str("00");
        let mut padding = encoded(&abi, "flag(bool)", &["true"]);
        padding.replace_range(10..12, "01");
        for raw in [
            "0x".into(),
            "0x12345678".into(),
            "0xzz".into(),
            trailing,
            padding,
        ] {
            let DecodeItem::Error { raw: kept, .. } = decoder.input(&raw) else {
                panic!("accepted malformed {raw}")
            };
            assert_eq!(kept, raw);
        }
    }

    #[test]
    fn narrow_integer_widths_and_indexed_padding_are_strict() {
        let abi = json!([
            "function narrow(uint8,int8)",
            "event Tiny(uint8 indexed value)"
        ])
        .to_string();
        let decoder = DebugAbi::new(&abi).unwrap();
        let good = encoded(&abi, "narrow(uint8,int8)", &["255", "-128"]);
        assert_eq!(decode_kind(&decoder.input(&good)), "decoded");
        let selector = &good[..10];
        for (unsigned, signed) in [
            (format!("{:064x}", 256), "ff".repeat(32)),
            (format!("{:064x}", 1), format!("{:064x}", 128)),
        ] {
            assert_eq!(
                decode_kind(&decoder.input(&format!("{selector}{unsigned}{signed}"))),
                "malformed_data"
            );
        }
        let focus = Address::parse("0x1111111111111111111111111111111111111111").unwrap();
        let bad = json!({"address":focus.as_str(),"logIndex":"0x0","topics":[format!("{:#x}",alloy_primitives::keccak256("Tiny(uint8)")),format!("0x{:064x}",256)],"data":"0x"});
        assert_eq!(
            decode_kind(&decoder.log(&bad, &focus).decode),
            "malformed_data"
        );
    }
    #[test]
    fn standard_and_custom_errors_decode_strictly_without_inventing_a_reason() {
        let decoder = decoder(&["error Denied(address caller,uint256 required)"]);
        for (signature, args) in [
            ("Error(string)", vec![DynSolValue::String("denied".into())]),
            (
                "Panic(uint256)",
                vec![DynSolValue::Uint(U256::from(17), 256)],
            ),
            (
                "Denied(address,uint256)",
                vec![
                    DynSolValue::Address(alloy_primitives::Address::ZERO),
                    DynSolValue::Uint(U256::from(u128::MAX), 256),
                ],
            ),
        ] {
            let error = alloy_json_abi::Error::parse(signature).unwrap();
            let raw = format!("0x{}", hex::encode(error.abi_encode_input(&args).unwrap()));
            let DecodeItem::Decoded { decoded, .. } = decoder.revert(&raw) else {
                panic!("expected {signature}")
            };
            assert_eq!(decoded.signature, signature);
            assert_eq!(
                decode_kind(&decoder.revert(&(raw + "00"))),
                "malformed_data"
            );
        }
        assert_eq!(decode_kind(&decoder.revert("0x")), "missing_selector");
        assert_eq!(
            decode_kind(&decoder.revert("0x12345678")),
            "unknown_selector"
        );
    }
    #[test]
    fn event_hashes_are_marked_and_ambiguous_indexed_layouts_are_rejected() {
        let focus = Address::parse("0x1111111111111111111111111111111111111111").unwrap();
        let raw = json!({"address":focus.as_str(),"logIndex":"0x20000000000001","topics":[format!("{:#x}",alloy_primitives::keccak256("Label(string,uint256)")),format!("0x{}","aa".repeat(32))],"data":format!("0x{:064x}",u128::MAX)});
        let decoded =
            decoder(&["event Label(string indexed tag,uint256 amount)"]).log(&raw, &focus);
        assert_eq!(decoded.log_index.as_deref(), Some("9007199254740993"));
        let DecodeItem::Decoded { decoded, .. } = decoded.decode else {
            panic!("expected log")
        };
        assert!(decoded.parameters[0].indexed && decoded.parameters[0].hashed);
        assert_eq!(decoded.parameters[0].value, raw["topics"][1]);
        assert_eq!(decoded.parameters[1].value, json!(u128::MAX.to_string()));
        let ambiguous = decoder(&[
            "event Label(string indexed tag,uint256 amount)",
            "event Label(string tag,uint256 indexed amount)",
        ]);
        assert_eq!(
            decode_kind(&ambiguous.log(&raw, &focus).decode),
            "ambiguous"
        );
        let mut foreign = raw.clone();
        foreign["address"] = json!("0x2222222222222222222222222222222222222222");
        assert_eq!(
            decode_kind(&ambiguous.log(&foreign, &focus).decode),
            "address_mismatch"
        );
        foreign["topics"] = json!(["garbage"]);
        assert_eq!(
            decode_kind(&ambiguous.log(&foreign, &focus).decode),
            "malformed_log"
        );
    }
    #[test]
    fn type_expansion_and_aliased_dynamic_payloads_are_bounded_before_allocation() {
        assert!(DebugAbi::new(&json!(["error Huge(uint256[999999999])"]).to_string()).is_err());
        assert!(DebugAbi::new(&json!(["error Huge(uint256[64][65])"]).to_string()).is_err());
        let decoder = decoder(&["function f(string[])"]);
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&alloy_primitives::keccak256("f(string[])")[..4]);
        bytes.extend_from_slice(&U256::from(32).to_be_bytes::<32>());
        bytes.extend_from_slice(&U256::from(64).to_be_bytes::<32>());
        for _ in 0..64 {
            bytes.extend_from_slice(&U256::from(2048).to_be_bytes::<32>());
        }
        bytes.extend_from_slice(&U256::from(32768).to_be_bytes::<32>());
        bytes.extend_from_slice(&vec![b'a'; 32768]);
        assert_eq!(
            decode_kind(&decoder.input(&format!("0x{}", hex::encode(bytes)))),
            "size_limit"
        );
    }
    #[test]
    fn shared_transaction_debug_fixture_roundtrips_and_uses_real_decoder_shape() {
        use crate::domain::transaction_debug::{StartTransactionDebugRequest, TransactionDebug};
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../../fixtures/ipc/transaction-debug.json"
        ))
        .unwrap();
        let request: StartTransactionDebugRequest =
            serde_json::from_value(fixture["request"].clone()).unwrap();
        assert_eq!(serde_json::to_value(request).unwrap(), fixture["request"]);
        let result: TransactionDebug = serde_json::from_value(fixture["result"].clone()).unwrap();
        assert_eq!(serde_json::to_value(result).unwrap(), fixture["result"]);
        let item = decoder(&["function balanceOf(address account) view returns(uint256)"])
            .input(fixture["result"]["input"]["raw"].as_str().unwrap());
        assert_eq!(
            serde_json::to_value(item).unwrap(),
            fixture["result"]["input"]
        );
    }
}
