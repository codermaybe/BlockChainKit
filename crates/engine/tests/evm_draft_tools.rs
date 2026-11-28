use engine::domain::error::ErrorCode;
use engine::domain::evm_tools::{ConvertUnitsRequest, DescribeAbiRequest, EvmUnit};
use engine::interface::{convert_evm_units, describe_evm_abi};
use serde_json::{Value, json};

fn describe(abi: Value) -> Result<Value, engine::domain::error::StructuredError> {
    describe_evm_abi(DescribeAbiRequest {
        abi: abi.to_string(),
    })
    .map(|description| serde_json::to_value(description).unwrap())
}

#[test]
fn shared_fixture_matches_the_public_draft_tools_interface() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/ipc/evm-draft-tools.json")).unwrap();
    assert_eq!(
        describe(fixture["abi"].clone()).unwrap(),
        fixture["description"]
    );
    let request = serde_json::from_value(fixture["conversion"].clone()).unwrap();
    assert_eq!(
        serde_json::to_value(convert_evm_units(request).unwrap()).unwrap(),
        fixture["units"]
    );
}

#[test]
fn json_tuple_arrays_and_event_indexing_keep_canonical_signatures() {
    let tuple = json!({"name":"entries","type":"tuple[]","components":[{"name":"owner","type":"address"},{"name":"amount","type":"uint256"}]});
    let result = describe(json!([
        {"type":"function","name":"store","stateMutability":"payable","inputs":[tuple.clone()],"outputs":[]},
        {"type":"function","name":"peek","stateMutability":"pure","inputs":[],"outputs":[tuple]},
        {"type":"event","name":"Opaque","anonymous":true,"inputs":[{"name":"id","type":"bytes32","indexed":true}]}
    ])).unwrap();
    let store = result["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == "store")
        .unwrap();
    assert_eq!(store["signature"], "store((address,uint256)[])");
    assert_eq!(store["inputs"][0]["type"], "(address,uint256)[]");
    assert_eq!(store["isReadOnly"], false);
    assert_eq!(result["functions"][0]["isReadOnly"], true);
    assert_eq!(result["events"][0]["anonymous"], true);
    assert_eq!(result["events"][0]["inputs"][0]["indexed"], true);
}

#[test]
fn malformed_unsupported_and_unbounded_abis_fail_without_echoing_drafts() {
    for input in [
        json!({}),
        json!(["not an ABI"]),
        json!(["function duplicate() view", "function duplicate() payable"]),
        json!([{"type":"function","name":"bad","inputs":[{"name":"secret-draft","type":"uint7"}],"outputs":[]}]),
        json!(vec!["function a()"; 257]),
    ] {
        let error = describe(input).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidRequest);
        assert!(
            !serde_json::to_string(&error)
                .unwrap()
                .contains("secret-draft")
        );
    }
    let input = format!("[\"function crowded({})\"]", vec!["uint256"; 65].join(","));
    assert!(describe_evm_abi(DescribeAbiRequest { abi: input }).is_err());
    let input = format!(
        "[\"function deep({}uint256{})\"]",
        "(".repeat(17),
        ")".repeat(17)
    );
    assert!(describe_evm_abi(DescribeAbiRequest { abi: input }).is_err());
    assert!(
        describe_evm_abi(DescribeAbiRequest {
            abi: " ".repeat(256 * 1024 + 1)
        })
        .is_err()
    );
    assert_eq!(
        describe(json!([])).unwrap(),
        json!({"functions":[],"events":[]})
    );
}

#[test]
fn conversion_preserves_uint256_extremes_and_never_rounds_excess_precision() {
    let maximum = "115792089237316195423570985008687907853269984665640564039457584007913129639935";
    let result = convert_evm_units(ConvertUnitsRequest {
        value: maximum.into(),
        unit: EvmUnit::Wei,
    })
    .unwrap();
    assert_eq!(result.wei, maximum);
    let roundtrip = convert_evm_units(ConvertUnitsRequest {
        value: result.ether,
        unit: EvmUnit::Ether,
    })
    .unwrap();
    assert_eq!(roundtrip.wei, maximum);
    assert_eq!(
        convert_evm_units(ConvertUnitsRequest {
            value: "0.000000000000000001".into(),
            unit: EvmUnit::Ether
        })
        .unwrap()
        .wei,
        "1"
    );
    for value in [
        "-1",
        "1e18",
        ".5",
        "1.0000000001",
        "115792089237316195423570985008687907853269984665640564039457584007913129639936",
    ] {
        let unit = if value == "1.0000000001" {
            EvmUnit::Gwei
        } else {
            EvmUnit::Wei
        };
        assert_eq!(
            convert_evm_units(ConvertUnitsRequest {
                value: value.into(),
                unit
            })
            .unwrap_err()
            .code,
            ErrorCode::InvalidRequest
        );
    }
    assert!(
        convert_evm_units(ConvertUnitsRequest {
            value: "1".repeat(161),
            unit: EvmUnit::Wei
        })
        .is_err()
    );
    assert!(
        serde_json::from_value::<ConvertUnitsRequest>(json!({"value":"1","unit":"unknown"}))
            .is_err()
    );
    assert!(
        serde_json::from_value::<DescribeAbiRequest>(
            json!({"abi":"[]","endpoint":"https://rpc.example"})
        )
        .is_err()
    );
}

#[test]
fn human_readable_aliases_agree_with_the_execution_selector() {
    let abi = json!(["function alias(uint value) view returns (int)"]).to_string();
    let description = describe_evm_abi(DescribeAbiRequest { abi: abi.clone() }).unwrap();
    assert_eq!(description.functions[0].signature, "alias(uint256)");
    let encoded = engine::adapters::evm_abi::encode_contract_call(
        &abi,
        &description.functions[0].signature,
        &["1".into()],
    )
    .unwrap();
    assert!(encoded.starts_with(&description.functions[0].selector));
    assert!(encoded.starts_with(&format!(
        "0x{}",
        hex::encode(&alloy_primitives::keccak256("alias(uint256)")[..4])
    )));
}

#[test]
fn selectors_match_known_overloads_and_tuple_calldata() {
    let shorthand = describe_evm_abi(DescribeAbiRequest {
        abi: json!([
            "function safeTransferFrom(address from,address to,uint256 tokenId)",
            "function safeTransferFrom(address from,address to,uint256 tokenId,bytes data)",
            "function balanceOf(address owner) view returns (uint256)"
        ])
        .to_string(),
    })
    .unwrap();
    let golden = [
        ("safeTransferFrom(address,address,uint256)", "0x42842e0e"),
        (
            "safeTransferFrom(address,address,uint256,bytes)",
            "0xb88d4fde",
        ),
        ("balanceOf(address)", "0x70a08231"),
    ];
    for (signature, selector) in golden {
        let function = shorthand
            .functions
            .iter()
            .find(|function| function.signature == signature)
            .unwrap();
        assert_eq!(function.selector, selector);
    }
    let tuple = describe(json!([{"type":"function","name":"exactInputSingle","stateMutability":"payable",
        "inputs":[{"name":"params","type":"tuple","components":[
            {"name":"tokenIn","type":"address"},{"name":"tokenOut","type":"address"},
            {"name":"fee","type":"uint24"},{"name":"recipient","type":"address"},
            {"name":"deadline","type":"uint256"},{"name":"amountIn","type":"uint256"},
            {"name":"amountOutMinimum","type":"uint256"},{"name":"sqrtPriceLimitX96","type":"uint160"}
        ]}],"outputs":[{"name":"amountOut","type":"uint256"}]}])).unwrap();
    assert_eq!(
        tuple["functions"][0]["signature"],
        "exactInputSingle((address,address,uint24,address,uint256,uint256,uint256,uint160))"
    );
    assert_eq!(tuple["functions"][0]["selector"], "0x414bf389");
}

#[test]
fn description_output_is_bounded_independently_of_input_size() {
    let abi=json!((0..40).map(|index| json!({"type":"function","name":format!("{}{index}","n".repeat(4000)),"inputs":[],"outputs":[],"stateMutability":"view"})).collect::<Vec<_>>());
    assert!(abi.to_string().len() < 256 * 1024);
    let error = describe(abi).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidRequest);
    assert!(error.message.contains("output exceeds"));
}
