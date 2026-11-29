//! Authoritative ABI parsing and codecs, shared by read and write use cases.
mod batch;
pub use batch::normalize_contract_asset;

use alloy_dyn_abi::{DynSolValue, FunctionExt, JsonAbiExt, Specifier};
use alloy_json_abi::{Function, JsonAbi};
use serde_json::{Value, json};

use crate::domain::error::{ErrorCode, StructuredError, error};

pub fn parse_abi(input: &str) -> Result<JsonAbi, StructuredError> {
    let value: Value =
        serde_json::from_str(input).map_err(|_| invalid("contract ABI must be a JSON array"))?;
    if let Some(items) = value
        .as_array()
        .filter(|items| items.iter().all(Value::is_string))
    {
        let signatures = items.iter().filter_map(Value::as_str);
        JsonAbi::parse(signatures)
            .map_err(|_| invalid("contract ABI contains an invalid signature"))
    } else {
        JsonAbi::from_json_str(input).map_err(|_| invalid("contract ABI is not valid JSON ABI"))
    }
}

/// Canonical signatures/types come from the same Alloy parser as execution.
/// Description has tighter bounds than a call and never persists ABI drafts.
pub fn describe_abi(
    input: &str,
) -> Result<crate::domain::evm_tools::AbiDescription, StructuredError> {
    use crate::domain::evm_tools::{AbiDescription, AbiEvent, AbiEventParameter, AbiFunction};
    use alloy_json_abi::StateMutability;
    if input.len() > 256 * 1024 {
        return Err(invalid("ABI description input exceeds 256 KiB"));
    }
    let value: Value =
        serde_json::from_str(input).map_err(|_| invalid("contract ABI must be a JSON array"))?;
    let items = value
        .as_array()
        .ok_or_else(|| invalid("contract ABI must be a JSON array"))?;
    if items.len() > 256 {
        return Err(invalid("ABI description exceeds 256 entries"));
    }
    validate_description_shape(&value, 0)?;
    let abi = parse_abi(input)?;
    let functions = abi
        .functions
        .values()
        .flatten()
        .map(|function| {
            if function.inputs.len() > 64 || function.outputs.len() > 64 {
                return Err(invalid("ABI description exceeds 64 parameters"));
            }
            let inputs = function
                .inputs
                .iter()
                .map(describe_parameter)
                .collect::<Result<Vec<_>, _>>()?;
            let outputs = function
                .outputs
                .iter()
                .map(describe_parameter)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(AbiFunction {
                name: function.name.clone(),
                signature: function.signature(),
                selector: format!("0x{}", hex::encode(function.selector())),
                inputs,
                outputs,
                state_mutability: function.state_mutability.as_json_str().into(),
                is_read_only: matches!(
                    function.state_mutability,
                    StateMutability::View | StateMutability::Pure
                ),
            })
        })
        .collect::<Result<Vec<_>, StructuredError>>()?;
    let events = abi
        .events
        .values()
        .flatten()
        .map(|event| {
            if event.inputs.len() > 64 {
                return Err(invalid("ABI description exceeds 64 event parameters"));
            }
            let inputs = event
                .inputs
                .iter()
                .map(|param| {
                    param
                        .resolve()
                        .map_err(|_| invalid("contract ABI event type is invalid"))?;
                    Ok(AbiEventParameter {
                        name: param.name.clone(),
                        kind: param.selector_type().into_owned(),
                        indexed: param.indexed,
                    })
                })
                .collect::<Result<Vec<_>, StructuredError>>()?;
            Ok(AbiEvent {
                name: event.name.clone(),
                signature: event.signature(),
                inputs,
                anonymous: event.anonymous,
            })
        })
        .collect::<Result<Vec<_>, StructuredError>>()?;
    let description = AbiDescription { functions, events };
    let mut function_signatures = std::collections::HashSet::new();
    let mut event_signatures = std::collections::HashSet::new();
    if description
        .functions
        .iter()
        .any(|item| !function_signatures.insert(&item.signature))
        || description
            .events
            .iter()
            .any(|item| !event_signatures.insert(&item.signature))
    {
        return Err(invalid("ABI description contains duplicate signatures"));
    }
    let size = serde_json::to_vec(&description)
        .map_err(|_| invalid("cannot serialize ABI description"))?
        .len();
    if size > 256 * 1024 {
        return Err(invalid("ABI description output exceeds 256 KiB"));
    }
    Ok(description)
}

fn describe_parameter(
    param: &alloy_json_abi::Param,
) -> Result<crate::domain::evm_tools::AbiParameter, StructuredError> {
    param
        .resolve()
        .map_err(|_| invalid("contract ABI parameter type is invalid"))?;
    Ok(crate::domain::evm_tools::AbiParameter {
        name: param.name.clone(),
        kind: param.selector_type().into_owned(),
    })
}

pub(crate) fn validate_description_shape(
    value: &Value,
    depth: usize,
) -> Result<(), StructuredError> {
    if depth > 32 {
        return Err(invalid("ABI description nesting exceeds 32 levels"));
    }
    match value {
        Value::Array(items) => {
            if depth > 0 && items.len() > 64 {
                return Err(invalid("ABI description exceeds 64 parameters"));
            }
            for item in items {
                validate_description_shape(item, depth + 1)?;
            }
        }
        Value::Object(fields) => {
            for item in fields.values() {
                validate_description_shape(item, depth + 1)?;
            }
        }
        Value::String(text) => {
            let mut nesting = 0usize;
            for byte in text.bytes() {
                if byte == b'(' {
                    nesting += 1;
                    if nesting > 16 {
                        return Err(invalid("ABI tuple nesting exceeds 16 levels"));
                    }
                }
                if byte == b')' {
                    nesting = nesting.saturating_sub(1);
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn invalid(message: &str) -> StructuredError {
    error(ErrorCode::InvalidRequest, message, Value::Null)
}

fn function<'a>(abi: &'a JsonAbi, signature: &str) -> Result<&'a Function, StructuredError> {
    let name = signature.split('(').next().unwrap_or(signature);
    let candidates = abi
        .functions
        .get(name)
        .ok_or_else(|| invalid("contract function was not found in ABI"))?;
    if signature.contains('(') {
        candidates
            .iter()
            .find(|item| item.signature() == signature)
            .ok_or_else(|| invalid("contract function signature was not found in ABI"))
    } else if candidates.len() == 1 {
        Ok(&candidates[0])
    } else {
        Err(invalid(
            "overloaded contract function requires its canonical signature",
        ))
    }
}

pub fn encode_contract_call(
    abi: &str,
    signature: &str,
    args: &[String],
) -> Result<String, StructuredError> {
    let abi = parse_abi(abi)?;
    let function = function(&abi, signature)?;
    if function.inputs.len() != args.len() {
        return Err(invalid("contract argument count does not match ABI"));
    }
    let values = function
        .inputs
        .iter()
        .zip(args)
        .map(|(param, value)| {
            let ty = param
                .resolve()
                .map_err(|_| invalid("contract ABI type is invalid"))?;
            ty.coerce_str(value)
                .map_err(|_| invalid("contract argument is invalid"))
        })
        .collect::<Result<Vec<_>, StructuredError>>()?;
    let encoded = function
        .abi_encode_input(&values)
        .map_err(|_| invalid("contract arguments could not be ABI encoded"))?;
    Ok(format!("0x{}", hex::encode(encoded)))
}

pub fn decode_contract_result(
    abi: &str,
    signature: &str,
    encoded: &str,
) -> Result<String, StructuredError> {
    let abi = parse_abi(abi)?;
    let function = function(&abi, signature)?;
    let bytes = hex::decode(encoded.strip_prefix("0x").unwrap_or(encoded))
        .map_err(|_| invalid("contract response is not valid hex"))?;
    let values = function
        .abi_decode_output(&bytes)
        .map_err(|_| invalid("contract response could not be ABI decoded"))?;
    let result = if values.len() == 1 {
        json_value(&values[0])
    } else {
        Value::Array(values.iter().map(json_value).collect())
    };
    Ok(match result {
        Value::String(value) => value,
        other => other.to_string(),
    })
}

pub(crate) fn json_value(value: &DynSolValue) -> Value {
    match value {
        DynSolValue::Uint(value, _) => json!(value.to_string()),
        DynSolValue::Int(value, _) => json!(value.to_string()),
        DynSolValue::Bool(value) => json!(value),
        DynSolValue::Address(value) => json!(format!("0x{}", hex::encode(value.as_slice()))),
        DynSolValue::Function(value) => json!(format!("0x{}", hex::encode(value.as_slice()))),
        DynSolValue::String(value) => json!(value),
        DynSolValue::Bytes(value) => json!(format!("0x{}", hex::encode(value))),
        DynSolValue::FixedBytes(value, len) => json!(format!("0x{}", hex::encode(&value[..*len]))),
        DynSolValue::Array(values)
        | DynSolValue::FixedArray(values)
        | DynSolValue::Tuple(values) => Value::Array(values.iter().map(json_value).collect()),
        DynSolValue::CustomStruct {
            prop_names, tuple, ..
        } => Value::Object(
            prop_names
                .iter()
                .cloned()
                .zip(tuple.iter().map(json_value))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_presets_and_resolves_the_selected_overload() {
        let abi = r#"["function lookup(address) view returns (uint256)","function lookup(uint256) view returns (uint256)"]"#;
        let encoded = encode_contract_call(abi, "lookup(uint256)", &["7".into()]).unwrap();
        assert!(encoded.starts_with(&format!(
            "0x{}",
            hex::encode(&alloy_primitives::keccak256("lookup(uint256)")[..4])
        )));
        assert!(encode_contract_call(abi, "lookup", &["7".into()]).is_err());
    }

    #[test]
    fn preserves_all_outputs_and_large_integer_precision() {
        let abi = r#"["function inspect() view returns (uint256,bool)"]"#;
        let payload = format!("0x{:064x}{:064x}", u128::MAX, 1);
        let decoded = decode_contract_result(abi, "inspect()", &payload).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&decoded).unwrap(),
            json!([u128::MAX.to_string(), true])
        );
    }

    #[test]
    fn preserves_single_scalar_compatibility() {
        let abi = r#"[{"type":"function","name":"balance","inputs":[],"outputs":[{"name":"","type":"uint256"}],"stateMutability":"view"}]"#;
        assert_eq!(
            decode_contract_result(abi, "balance", &format!("0x{:064x}", 42)).unwrap(),
            "42"
        );
    }
}
