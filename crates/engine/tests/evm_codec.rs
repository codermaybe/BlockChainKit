use engine::domain::error::ErrorCode;
use engine::domain::evm_tools::{
    AbiCodecMode, DecodeAbiRequest, DescribeCodecRequest, EncodeAbiRequest,
};
use engine::interface::{decode_evm_abi, describe_evm_codec_signature, encode_evm_abi};
use serde_json::{Value, json};

fn encode(
    signature: &str,
    mode: AbiCodecMode,
    args: &[&str],
) -> engine::domain::evm_tools::AbiCodecResult {
    encode_evm_abi(EncodeAbiRequest {
        signature: signature.into(),
        mode,
        args: args.iter().map(|value| (*value).into()).collect(),
    })
    .unwrap()
}

#[test]
fn shared_fixture_matches_cast_calldata_and_raw_parameters() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/ipc/evm-codec.json")).unwrap();
    let signature = fixture["signature"].as_str().unwrap();
    let request = serde_json::from_value(
        json!({"signature": signature, "mode":"calldata", "args":fixture["args"]}),
    )
    .unwrap();
    let result = encode_evm_abi(request).unwrap();
    assert_eq!(
        serde_json::to_value(&result.schema).unwrap(),
        fixture["schema"]
    );
    assert_eq!(result.data, fixture["data"]);
    let decoded = decode_evm_abi(DecodeAbiRequest {
        signature: signature.into(),
        mode: AbiCodecMode::Calldata,
        data: result.data.clone(),
    })
    .unwrap();
    assert_eq!(decoded, result);
    let raw = encode(
        signature,
        AbiCodecMode::Parameters,
        &[fixture["args"][0].as_str().unwrap(), "1000"],
    );
    assert_eq!(raw.data, format!("0x{}", &result.data[10..]));
}

#[test]
fn output_types_are_separate_from_inputs_and_keep_integer_precision() {
    let signature = "balanceOf(address)(uint256)";
    let maximum = "115792089237316195423570985008687907853269984665640564039457584007913129639935";
    let encoded = encode(signature, AbiCodecMode::Output, &[maximum]);
    assert_eq!(encoded.data, format!("0x{}", "ff".repeat(32)));
    let decoded = decode_evm_abi(DecodeAbiRequest {
        signature: signature.into(),
        mode: AbiCodecMode::Output,
        data: encoded.data,
    })
    .unwrap();
    assert_eq!(decoded.parameters[0].input, maximum);
    assert_eq!(decoded.parameters[0].value, json!(maximum));
    let solidity = describe_evm_codec_signature(DescribeCodecRequest {
        signature: "function balanceOf(address owner) view returns (uint256 balance)".into(),
        mode: AbiCodecMode::Output,
    })
    .unwrap();
    assert_eq!(solidity.signature, signature);
    assert_eq!(solidity.outputs[0].name, "balance");
}

#[test]
fn nested_arrays_tuples_and_escaped_strings_roundtrip_through_editable_inputs() {
    let strings = encode(
        "f(string,string,string)",
        AbiCodecMode::Parameters,
        &["null", "{}", "[]"],
    );
    assert_eq!(
        strings
            .parameters
            .iter()
            .map(|param| param.value.clone())
            .collect::<Vec<_>>(),
        vec![json!("null"), json!("{}"), json!("[]")]
    );
    let signature = "store((address,uint256,string)[],bytes,bool,int8,uint16[2])";
    let rows = json!([[
        "0x1111111111111111111111111111111111111111",
        "9007199254740993",
        " a\"b\\c\n🙂 "
    ]])
    .to_string();
    let result = encode(
        signature,
        AbiCodecMode::Calldata,
        &[&rows, "0x1234", "true", "-128", "[1,65535]"],
    );
    let decoded = decode_evm_abi(DecodeAbiRequest {
        signature: signature.into(),
        mode: AbiCodecMode::Calldata,
        data: result.data.clone(),
    })
    .unwrap();
    assert_eq!(
        decoded.parameters[0].value,
        serde_json::from_str::<Value>(&rows).unwrap()
    );
    let reencoded = encode_evm_abi(EncodeAbiRequest {
        signature: signature.into(),
        mode: AbiCodecMode::Calldata,
        args: decoded
            .parameters
            .iter()
            .map(|param| param.input.clone())
            .collect(),
    })
    .unwrap();
    assert_eq!(result.data, reencoded.data);
    assert!(
        encode_evm_abi(EncodeAbiRequest {
            signature: "f((uint256,bool),uint256[])".into(),
            mode: AbiCodecMode::Parameters,
            args: vec!["(42,true)".into(), "[1,2,3]".into()]
        })
        .is_ok()
    );
}

#[test]
fn invalid_values_are_indexed_and_layout_errors_do_not_echo_input() {
    let error = encode_evm_abi(EncodeAbiRequest {
        signature: "f(bool,uint8)".into(),
        mode: AbiCodecMode::Parameters,
        args: vec!["true".into(), "256".into()],
    })
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidRequest);
    assert_eq!(error.detail["parameter_index"], 1);
    for data in ["0xdeadbeef", "0x123", "not-hex"] {
        let error = decode_evm_abi(DecodeAbiRequest {
            signature: "transfer(address,uint256)".into(),
            mode: AbiCodecMode::Calldata,
            data: data.into(),
        })
        .unwrap_err();
        assert!(!serde_json::to_string(&error).unwrap().contains(data));
    }
    let error = decode_evm_abi(DecodeAbiRequest {
        signature: "f(uint256)".into(),
        mode: AbiCodecMode::Parameters,
        data: "0x".into(),
    })
    .unwrap_err();
    assert_eq!(error.detail["field"], "data");
}

#[test]
fn empty_arguments_work_and_malicious_signatures_and_payloads_are_bounded() {
    let result = encode("ping()", AbiCodecMode::Calldata, &[]);
    assert_eq!(result.data.len(), 10);
    assert_eq!(encode("f()", AbiCodecMode::Parameters, &[]).data, "0x");
    for signature in [
        "f(uint7)".into(),
        "f(uint256[999999999])".into(),
        format!("f({}uint256{})", "(".repeat(17), ")".repeat(17)),
        format!("f({})", vec!["uint256"; 65].join(",")),
        "f(uint256".into(),
        " ".repeat(4097),
        format!("f(uint256{})", "[]".repeat(100)),
    ] {
        assert!(
            describe_evm_codec_signature(DescribeCodecRequest {
                signature,
                mode: AbiCodecMode::Parameters
            })
            .is_err()
        );
    }
    let payload = format!("0x{:064x}{}", 32, "ff".repeat(32));
    assert!(
        decode_evm_abi(DecodeAbiRequest {
            signature: "f(uint256[])".into(),
            mode: AbiCodecMode::Parameters,
            data: payload
        })
        .is_err()
    );
    assert!(
        decode_evm_abi(DecodeAbiRequest {
            signature: "f(bytes)".into(),
            mode: AbiCodecMode::Parameters,
            data: "00".repeat(65537)
        })
        .is_err()
    );
    assert!(
        encode_evm_abi(EncodeAbiRequest {
            signature: "f(string)".into(),
            mode: AbiCodecMode::Parameters,
            args: vec!["x".repeat(65537)]
        })
        .is_err()
    );
}
