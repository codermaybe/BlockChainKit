//! Local preparation and decoding for explicit eth_call simulations.
//! These helpers never create an identity, sign, persist, or contact a node.
use super::state_overrides::{normalize_block, normalize_overrides};
use crate::domain::transaction_debug::StateOverride;
use crate::{
    adapters::{
        evm_abi::{describe_abi, parse_abi},
        evm_codec,
        evm_units::amount_units,
        transaction_debug::DebugAbi,
    },
    domain::{
        error::{StructuredError, invalid_request},
        evm_tools::{AbiCodecMode, AbiCodecResult, DecodeAbiRequest, EncodeAbiRequest},
        plan::Address,
        transaction_debug::DecodeItem,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractCalldataRequest {
    pub abi: String,
    pub function: String,
    pub args: Vec<String>,
}

fn signature(abi: &str, selected: &str) -> Result<String, StructuredError> {
    describe_abi(abi)?;
    // Validate nested types before any decoder expands dynamic input.
    DebugAbi::new(abi)?;
    let parsed = parse_abi(abi)?;
    let function = parsed
        .functions
        .values()
        .flatten()
        .find(|item| item.signature() == selected)
        .ok_or_else(|| invalid_request("Select a canonical function signature from this ABI"))?;
    let outputs = function
        .outputs
        .iter()
        .map(|param| param.selector_type())
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!("{}({outputs})", function.signature()))
}

pub fn encode_contract_calldata(
    request: ContractCalldataRequest,
) -> Result<AbiCodecResult, StructuredError> {
    let signature = signature(&request.abi, &request.function)?;
    evm_codec::encode(EncodeAbiRequest {
        signature,
        mode: AbiCodecMode::Calldata,
        args: request.args,
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractSimulationRequest {
    pub abi: String,
    pub function: String,
    pub args: Vec<String>,
    pub address: String,
    pub from: Option<String>,
    pub block: String,
    /// Native currency in decimal units, never a float.
    pub value: String,
    #[serde(default)]
    pub state_overrides: Vec<StateOverride>,
}

#[derive(Debug, Serialize)]
pub struct ContractSimulationDto {
    pub method: &'static str,
    pub params: Value,
    pub data: String,
    pub output_signature: String,
}

pub fn prepare_contract_simulation(
    request: ContractSimulationRequest,
) -> Result<ContractSimulationDto, StructuredError> {
    let address = Address::parse(request.address.trim())?;
    let block = normalize_block(&request.block)?;
    let value = amount_units(request.value.trim(), 18)?;
    let encoded = encode_contract_calldata(ContractCalldataRequest {
        abi: request.abi,
        function: request.function,
        args: request.args,
    })?;
    let mut call =
        json!({ "to":address.as_str(), "data":encoded.data, "value":format!("{value:#x}") });
    if let Some(from) = request.from.filter(|text| !text.trim().is_empty()) {
        call["from"] = json!(Address::parse(from.trim())?.as_str());
    }
    let overrides = normalize_overrides(&request.state_overrides)?;
    let params = if overrides.as_object().is_some_and(|value| !value.is_empty()) {
        json!([call, block, overrides])
    } else {
        json!([call, block])
    };
    Ok(ContractSimulationDto {
        method: "eth_call",
        params,
        data: encoded.data,
        output_signature: encoded.schema.signature,
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractOutputRequest {
    pub signature: String,
    pub data: String,
}

pub fn decode_contract_output(
    request: ContractOutputRequest,
) -> Result<AbiCodecResult, StructuredError> {
    let result = evm_codec::decode(DecodeAbiRequest {
        signature: request.signature,
        mode: AbiCodecMode::Output,
        data: request.data,
    })?;
    if !result.data.eq_ignore_ascii_case(&result.canonical_data) {
        return Err(invalid_request(
            "Contract result does not match canonical ABI encoding",
        ));
    }
    Ok(result)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractRevertRequest {
    pub abi: String,
    pub data: Value,
}

/// Only explicit data fields are accepted. Never infer revert bytes by parsing
/// an error message, a transaction hash, or arbitrary nested object values.
pub fn decode_contract_revert(
    request: ContractRevertRequest,
) -> Result<Option<DecodeItem>, StructuredError> {
    let raw = request
        .data
        .as_str()
        .or_else(|| request.data.get("data").and_then(Value::as_str))
        .or_else(|| {
            request
                .data
                .get("originalError")
                .and_then(|v| v.get("data"))
                .and_then(Value::as_str)
        });
    let Some(raw) = raw else {
        return Ok(None);
    };
    if !raw.starts_with("0x") {
        return Ok(None);
    }
    Ok(Some(DebugAbi::new(&request.abi)?.revert(raw)))
}

#[cfg(test)]
mod tests {
    use super::*;
    const ABI: &str = r#"["function transfer(address recipient,uint256 amount) returns (bool)","error Rejected(uint256 amount)"]"#;
    fn simulation() -> ContractSimulationRequest {
        ContractSimulationRequest {
            abi: ABI.into(),
            function: "transfer(address,uint256)".into(),
            args: vec![format!("0x{}", "11".repeat(20)), "9007199254740993".into()],
            address: format!("0x{}", "22".repeat(20)),
            from: Some(format!("0x{}", "33".repeat(20))),
            block: "9007199254740993".into(),
            value: "0.000000000000000001".into(),
            state_overrides: vec![],
        }
    }
    #[test]
    fn call_preparation_preserves_historical_block_sender_value_and_selected_outputs() {
        let prepared = prepare_contract_simulation(simulation()).unwrap();
        assert_eq!(prepared.method, "eth_call");
        assert_eq!(prepared.params[0]["from"], format!("0x{}", "33".repeat(20)));
        assert_eq!(prepared.params[0]["value"], "0x1");
        assert_eq!(prepared.params[1], "0x20000000000001");
        assert!(prepared.data.starts_with("0xa9059cbb"));
        let decoded = decode_contract_output(ContractOutputRequest {
            signature: prepared.output_signature,
            data: format!("0x{:064x}", 1),
        })
        .unwrap();
        assert_eq!(decoded.parameters[0].value, true);
    }
    #[test]
    fn invalid_context_and_quantity_are_rejected_without_signing_or_network() {
        let mut request = simulation();
        request.from = Some("not-an-address".into());
        assert!(prepare_contract_simulation(request).is_err());
        let mut request = simulation();
        request.block = "-1".into();
        assert!(prepare_contract_simulation(request).is_err());
        let mut request = simulation();
        request.value = "0.0000000000000000001".into();
        assert!(prepare_contract_simulation(request).is_err());
    }
    #[test]
    fn custom_revert_decoding_requires_explicit_error_data() {
        let data = format!(
            "0x{}{:064x}",
            hex::encode(&alloy_primitives::keccak256("Rejected(uint256)")[..4]),
            42
        );
        let result = decode_contract_revert(ContractRevertRequest {
            abi: ABI.into(),
            data: json!({"originalError":{"data":data}}),
        })
        .unwrap()
        .unwrap();
        let DecodeItem::Decoded { decoded, .. } = result else {
            panic!("expected decoded revert")
        };
        assert_eq!(decoded.signature, "Rejected(uint256)");
        assert_eq!(decoded.parameters[0].value, "42");
        assert!(
            decode_contract_revert(ContractRevertRequest {
                abi: ABI.into(),
                data: json!({"message":"execution reverted 0x12345678"})
            })
            .unwrap()
            .is_none()
        );
    }
}
