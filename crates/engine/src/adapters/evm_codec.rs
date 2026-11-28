//! Bounded Codec Scratchpad. Alloy owns type checking and ABI byte layout.
use alloy_dyn_abi::{DynSolType, DynSolValue, FunctionExt, JsonAbiExt, Specifier};
use alloy_json_abi::{Function, Param};
use serde_json::{Value, json};

use crate::domain::error::{ErrorCode, StructuredError, error};
use crate::domain::evm_tools::{
    AbiCodecMode, AbiCodecParameter, AbiCodecResult, AbiCodecSchema, AbiParameter,
    DecodeAbiRequest, DescribeCodecRequest, EncodeAbiRequest,
};

const MAX_BYTES: usize = 64 * 1024;
const MAX_PARAMETERS: usize = 64;
const MAX_TYPE_NODES: usize = 4096;

fn invalid(message: impl Into<String>, field: &str) -> StructuredError {
    error(
        ErrorCode::InvalidRequest,
        message,
        json!({ "field": field }),
    )
}

fn parse(signature: &str) -> Result<Function, StructuredError> {
    if signature.len() > 4096 {
        return Err(invalid("Signature exceeds 4096 bytes", "signature"));
    }
    if signature.bytes().filter(|byte| *byte == b'[').count() > 64 {
        return Err(invalid(
            "Signature exceeds 64 array dimensions",
            "signature",
        ));
    }
    let signature = signature.trim();
    let mut depth = 0usize;
    let mut input_end = None;
    for (index, character) in signature.char_indices() {
        match character {
            '(' => {
                depth += 1;
                if depth > 16 {
                    return Err(invalid("Signature nesting exceeds 16 levels", "signature"));
                }
            }
            ')' => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| invalid("Unbalanced signature", "signature"))?;
                if depth == 0 && input_end.is_none() {
                    input_end = Some(index + 1);
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(invalid("Unbalanced signature", "signature"));
    }
    // Cast uses name(inputs)(outputs); Alloy also accepts Solidity returns syntax.
    let normalized = match input_end {
        Some(end) if signature[end..].trim_start().starts_with('(') => {
            format!("{} returns {}", &signature[..end], signature[end..].trim())
        }
        _ => signature.to_owned(),
    };
    let function = Function::parse(&normalized)
        .map_err(|_| invalid("Invalid function signature", "signature"))?;
    if function.inputs.len() > MAX_PARAMETERS || function.outputs.len() > MAX_PARAMETERS {
        return Err(invalid("Signature exceeds 64 parameters", "signature"));
    }
    let mut nodes = 0usize;
    for param in function.inputs.iter().chain(&function.outputs) {
        let ty = param
            .resolve()
            .map_err(|_| invalid("Invalid ABI parameter type", "signature"))?;
        nodes = nodes.saturating_add(type_nodes(&ty, 0)?);
        if nodes > MAX_TYPE_NODES {
            return Err(invalid(
                "ABI type expansion exceeds 4096 elements",
                "signature",
            ));
        }
    }
    Ok(function)
}

pub(crate) fn type_nodes(ty: &DynSolType, depth: usize) -> Result<usize, StructuredError> {
    if depth > 16 {
        return Err(invalid("ABI type nesting exceeds 16 levels", "signature"));
    }
    let count = match ty {
        DynSolType::Array(inner) => 1usize.saturating_add(type_nodes(inner, depth + 1)?),
        DynSolType::FixedArray(inner, length) => {
            if *length == 0 {
                return Err(invalid(
                    "Fixed arrays must have a positive length",
                    "signature",
                ));
            }
            1usize.saturating_add(length.saturating_mul(type_nodes(inner, depth + 1)?))
        }
        DynSolType::Tuple(inner) => {
            if inner.is_empty() {
                return Err(invalid("Empty tuple types are unsupported", "signature"));
            }
            let mut count = 1usize;
            for item in inner {
                count = count.saturating_add(type_nodes(item, depth + 1)?);
            }
            count
        }
        _ => 1,
    };
    if count > MAX_TYPE_NODES {
        return Err(invalid(
            "ABI type expansion exceeds 4096 elements",
            "signature",
        ));
    }
    Ok(count)
}

fn parameters(function: &Function, mode: AbiCodecMode) -> &[Param] {
    if mode == AbiCodecMode::Output {
        &function.outputs
    } else {
        &function.inputs
    }
}

fn schema(function: &Function, mode: AbiCodecMode) -> AbiCodecSchema {
    let describe = |params: &[Param]| {
        params
            .iter()
            .map(|param| AbiParameter {
                name: param.name.clone(),
                kind: param.selector_type().into_owned(),
            })
            .collect()
    };
    AbiCodecSchema {
        signature: if function.outputs.is_empty() {
            function.signature()
        } else {
            function.signature_with_outputs()
        },
        name: function.name.clone(),
        selector: format!("0x{}", hex::encode(function.selector())),
        mode,
        inputs: describe(&function.inputs),
        outputs: describe(&function.outputs),
    }
}

pub fn describe(request: DescribeCodecRequest) -> Result<AbiCodecSchema, StructuredError> {
    let function = parse(&request.signature)?;
    Ok(schema(&function, request.mode))
}

// JSON containers preserve escaped strings and exact integer text across Decode -> Encode.
// Cast-style tuple/array literals remain accepted through Alloy's coercer.
fn coerce_json(ty: &DynSolType, value: &Value) -> Result<DynSolValue, ()> {
    match (ty, value) {
        (DynSolType::String, Value::String(value)) => Ok(DynSolValue::String(value.clone())),
        (DynSolType::Array(inner), Value::Array(values)) => values
            .iter()
            .map(|value| coerce_json(inner, value))
            .collect::<Result<Vec<_>, _>>()
            .map(DynSolValue::Array),
        (DynSolType::FixedArray(inner, length), Value::Array(values))
            if values.len() == *length =>
        {
            values
                .iter()
                .map(|value| coerce_json(inner, value))
                .collect::<Result<Vec<_>, _>>()
                .map(DynSolValue::FixedArray)
        }
        (DynSolType::Tuple(types), Value::Array(values)) if values.len() == types.len() => types
            .iter()
            .zip(values)
            .map(|(ty, value)| coerce_json(ty, value))
            .collect::<Result<Vec<_>, _>>()
            .map(DynSolValue::Tuple),
        (_, Value::String(value)) => ty.coerce_str(value).map_err(|_| ()),
        (_, Value::Number(_) | Value::Bool(_)) => ty.coerce_str(&value.to_string()).map_err(|_| ()),
        _ => Err(()),
    }
}

fn coerce(ty: &DynSolType, input: &str) -> Result<DynSolValue, ()> {
    if matches!(ty, DynSolType::String) {
        return match serde_json::from_str::<String>(input) {
            Ok(value) => Ok(DynSolValue::String(value)),
            Err(_) => ty.coerce_str(input).map_err(|_| ()),
        };
    }
    if let Ok(value) = serde_json::from_str::<Value>(input) {
        return coerce_json(ty, &value);
    }
    ty.coerce_str(input).map_err(|_| ())
}

fn encode_values(
    function: &Function,
    mode: AbiCodecMode,
    values: &[DynSolValue],
) -> Result<Vec<u8>, StructuredError> {
    let encoded = match mode {
        AbiCodecMode::Calldata => function.abi_encode_input(values),
        AbiCodecMode::Parameters => function.abi_encode_input_raw(values),
        AbiCodecMode::Output => function.abi_encode_output(values),
    }
    .map_err(|_| invalid("Parameters could not be ABI encoded", "args"))?;
    if encoded.len() > MAX_BYTES {
        return Err(invalid("Encoded data exceeds 64 KiB", "args"));
    }
    Ok(encoded)
}

fn result(
    function: &Function,
    mode: AbiCodecMode,
    values: &[DynSolValue],
    bytes: &[u8],
) -> Result<AbiCodecResult, StructuredError> {
    let canonical = encode_values(function, mode, values)?;
    let parameters = parameters(function, mode)
        .iter()
        .zip(values)
        .map(|(param, value)| {
            let json = super::evm_abi::json_value(value);
            let input = match value {
                DynSolValue::String(_)
                | DynSolValue::Array(_)
                | DynSolValue::FixedArray(_)
                | DynSolValue::Tuple(_) => json.to_string(),
                _ => json
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| json.to_string()),
            };
            AbiCodecParameter {
                name: param.name.clone(),
                kind: param.selector_type().into_owned(),
                value: json,
                input,
            }
        })
        .collect();
    let result = AbiCodecResult {
        schema: schema(function, mode),
        data: format!("0x{}", hex::encode(bytes)),
        canonical_data: format!("0x{}", hex::encode(canonical)),
        parameters,
    };
    if serde_json::to_vec(&result)
        .map_err(|_| invalid("Could not serialize ABI result", "data"))?
        .len()
        > 512 * 1024
    {
        return Err(invalid("Decoded result exceeds 512 KiB", "data"));
    }
    Ok(result)
}

pub fn encode(request: EncodeAbiRequest) -> Result<AbiCodecResult, StructuredError> {
    if request.args.len() > MAX_PARAMETERS
        || request.args.iter().map(String::len).sum::<usize>() > MAX_BYTES
    {
        return Err(invalid("Arguments exceed 64 parameters or 64 KiB", "args"));
    }
    let function = parse(&request.signature)?;
    let params = parameters(&function, request.mode);
    if params.len() != request.args.len() {
        return Err(invalid("Argument count does not match signature", "args"));
    }
    let values = params
        .iter()
        .zip(&request.args)
        .enumerate()
        .map(|(index, (param, input))| {
            let ty = param
                .resolve()
                .map_err(|_| invalid("Invalid parameter type", "signature"))?;
            coerce(&ty, input).map_err(|_| {
                invalid(
                    format!(
                        "Parameter {} is invalid for {}",
                        index + 1,
                        param.selector_type()
                    ),
                    "args",
                )
                .with_detail(json!({ "field": "args", "parameter_index": index }))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let encoded = encode_values(&function, request.mode, &values)?;
    result(&function, request.mode, &values, &encoded)
}

pub fn decode(request: DecodeAbiRequest) -> Result<AbiCodecResult, StructuredError> {
    if request.data.len() > MAX_BYTES * 2 + 2 {
        return Err(invalid("Data exceeds 64 KiB", "data"));
    }
    let function = parse(&request.signature)?;
    let input = request.data.trim();
    let hex_data = input.strip_prefix("0x").unwrap_or(input);
    if hex_data.len() > MAX_BYTES * 2 {
        return Err(invalid("Data exceeds 64 KiB", "data"));
    }
    let bytes = hex::decode(hex_data).map_err(|_| {
        invalid(
            "Data must contain an even number of hexadecimal digits",
            "data",
        )
    })?;
    let payload = if request.mode == AbiCodecMode::Calldata {
        let selector = function.selector();
        if bytes.get(..4) != Some(selector.as_slice()) {
            return Err(invalid("Calldata selector does not match signature", "data")
                .with_detail(json!({"field":"data", "expected_selector":format!("0x{}", hex::encode(selector))})));
        }
        &bytes[4..]
    } else {
        &bytes
    };
    let values = if request.mode == AbiCodecMode::Output {
        function.abi_decode_output(payload)
    } else {
        function.abi_decode_input(payload)
    }
    .map_err(|_| invalid("Data does not match the selected ABI layout", "data"))?;
    result(&function, request.mode, &values, &bytes)
}
