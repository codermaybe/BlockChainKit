//! Offline fixtures use official Ethereum vectors and ephemeral local signatures.
use alloy_consensus::SignableTransaction;
use alloy_network::{NetworkTransactionBuilder, TransactionBuilder, eip2718::Encodable2718};
use alloy_primitives::{Address, B256, Bytes, Signature, U256};
use alloy_rpc_types_eth::{Authorization, SignedAuthorization, TransactionRequest};
use alloy_signer::Signer;
use alloy_signer_local::PrivateKeySigner;
use engine::{
    domain::scratchpad::{RawTransactionRequest, StorageSlotRequest},
    interface::{calculate_storage_slot, decode_raw_transaction, predict_deployment_address},
};
use serde_json::{Value, json};

fn storage(value: Value) -> Value {
    serde_json::to_value(calculate_storage_slot(serde_json::from_value(value).unwrap()).unwrap())
        .unwrap()
}
fn deployment(value: Value) -> Value {
    serde_json::to_value(
        predict_deployment_address(serde_json::from_value(value).unwrap()).unwrap(),
    )
    .unwrap()
}
fn decode(
    raw: &str,
) -> Result<engine::domain::scratchpad::RawTransactionResult, engine::domain::error::StructuredError>
{
    decode_raw_transaction(RawTransactionRequest { raw: raw.into() })
}

#[test]
fn create2_eip1014_official_vectors_and_hash_mode() {
    // https://eips.ethereum.org/EIPS/eip-1014 Examples 0, 1, 2, 3 and 6.
    let zero = format!("0x{}", "00".repeat(32));
    let blank = "0x0000000000000000000000000000000000000000";
    let dead = "0xdeadbeef00000000000000000000000000000000";
    for (deployer, salt, code, expected) in [
        (
            blank,
            zero.as_str(),
            "0x00",
            "0x4D1A2e2bB4F88F0250f26Ffff098B0b30B26BF38",
        ),
        (
            dead,
            zero.as_str(),
            "0x00",
            "0xB928f69Bb1D91Cd65274e3c79d8986362984fDA3",
        ),
        (
            dead,
            "0x000000000000000000000000feed000000000000000000000000000000000000",
            "0x00",
            "0xD04116cDd17beBE565EB2422F2497E06cC1C9833",
        ),
        (
            blank,
            zero.as_str(),
            "0xdeadbeef",
            "0x70f2b2914A2a4b783FaEFb75f459A580616Fcb5e",
        ),
        (
            blank,
            zero.as_str(),
            "0x",
            "0xE33C0C7F7df4809055C3ebA6c09CFe4BaF1BD9e0",
        ),
    ] {
        let result = deployment(
            json!({"kind":"create2","deployer":deployer,"salt":salt,"init_code":{"kind":"bytes","value":code}}),
        );
        assert_eq!(result["address"], expected);
        let hash_result = deployment(
            json!({"kind":"create2","deployer":deployer,"salt":salt,"init_code":{"kind":"hash","value":result["init_code_hash"]}}),
        );
        assert_eq!(hash_result["address"], expected);
    }
}

#[test]
fn create_geth_official_vectors_and_nonce_boundaries() {
    // go-ethereum crypto/crypto_test.go TestNewContractAddress.
    let sender = "0x970e8128ab834e8eac17ab8e3812f010678cf791";
    for (nonce, expected) in [
        ("0", "0x333c3310824b7c685133f2bedb2ca4b8b4df633d"),
        ("1", "0x8bda78331c916a08481428e4b07c96d3e916d165"),
        ("2", "0xc9ddedf451bc62ce88bf9292afb13df35b670699"),
    ] {
        let result = deployment(json!({"kind":"create","deployer":sender,"nonce":nonce}));
        assert_eq!(result["address"].as_str().unwrap().to_lowercase(), expected);
    }
    let big = deployment(json!({"kind":"create","deployer":sender,"nonce":"9007199254740993"}));
    assert_eq!(big["nonce"], "9007199254740993");
    for request in [
        json!({"kind":"create","deployer":sender,"nonce":"18446744073709551616"}),
        json!({"kind":"create","deployer":sender,"nonce":"-1"}),
        json!({"kind":"create2","deployer":sender,"salt":"0x01","init_code":{"kind":"bytes","value":"0x00"}}),
    ] {
        assert!(predict_deployment_address(serde_json::from_value(request).unwrap()).is_err());
    }
}

#[test]
fn erc7201_openzeppelin_namespace_and_mapping_keys() {
    // OpenZeppelin ERC20Upgradeable ERC20StorageLocation.
    let namespace = storage(json!({"kind":"erc7201","namespace":"openzeppelin.storage.ERC20"}));
    assert_eq!(
        namespace["slot_hex"],
        "0x52c63247e1f47db19d5ce0460030c497f067ca4cebf71ba98eeadabe20bace00"
    );
    let zero =
        storage(json!({"kind":"mapping","slot":"0","keys":[{"kind":"uint256","value":"0"}]}));
    assert_eq!(
        zero["slot_hex"],
        "0xad3228b676f7d3cd4284a5443f17f1962b36e491b30a40b2405849e597ba5fb5"
    );
    let address = "0x1212121212121212121212121212121212121212";
    let address_slot =
        storage(json!({"kind":"mapping","slot":"7","keys":[{"kind":"address","value":address}]}));
    let padded = format!("0x{}{}", "00".repeat(12), &address[2..]);
    assert_eq!(
        address_slot["slot"],
        storage(json!({"kind":"mapping","slot":"7","keys":[{"kind":"bytes32","value":padded}]}))["slot"]
    );
    let nested = storage(
        json!({"kind":"mapping","slot":"1","keys":[{"kind":"uint256","value":"4"},{"kind":"uint256","value":"9"}]}),
    );
    let intermediate =
        storage(json!({"kind":"mapping","slot":"1","keys":[{"kind":"uint256","value":"4"}]}));
    let manual = storage(
        json!({"kind":"mapping","slot":intermediate["slot"],"keys":[{"kind":"uint256","value":"9"}]}),
    );
    assert_eq!(nested["slot"], manual["slot"]);
    assert_eq!(nested["steps"].as_array().unwrap().len(), 5);
}

#[test]
fn dynamic_array_preserves_packing_offsets_word_span_and_uint256_indices() {
    let packed = |index: &str, bits: &str| {
        storage(
            json!({"kind":"dynamic_array","slot":"0","index":index,"layout":{"kind":"packed","bits":bits}}),
        )
    };
    let base = packed("0", "24");
    assert_eq!(
        base["slot_hex"],
        "0x290decd9548b62a8d60345a988386fc84ba6bc95484008f6362f93160ef3e563"
    );
    let ninth = packed("9", "24");
    assert_eq!(ninth["slot"], base["slot"]);
    assert_eq!(ninth["byte_offset"], "27");
    assert_eq!(ninth["bit_offset"], "216");
    let tenth = packed("10", "24");
    assert_eq!(
        tenth["slot_hex"],
        "0x290decd9548b62a8d60345a988386fc84ba6bc95484008f6362f93160ef3e564"
    );
    assert_eq!(tenth["byte_offset"], "0");
    let huge = packed("9007199254740993", "128");
    assert_eq!(huge["byte_offset"], "16");
    let words = storage(
        json!({"kind":"dynamic_array","slot":"0","index":"2","layout":{"kind":"words","words":"3","word_offset":"1"}}),
    );
    assert_eq!(
        words["slot_hex"],
        "0x290decd9548b62a8d60345a988386fc84ba6bc95484008f6362f93160ef3e56a"
    );
    for request in [
        json!({"kind":"dynamic_array","slot":"0","index":"0","layout":{"kind":"packed","bits":"7"}}),
        json!({"kind":"dynamic_array","slot":"0","index":"0","layout":{"kind":"packed","bits":"264"}}),
        json!({"kind":"dynamic_array","slot":"0","index":"0","layout":{"kind":"words","words":"2","word_offset":"2"}}),
        json!({"kind":"mapping","slot":"0","keys":[]}),
        json!({"kind":"mapping","slot":"0","keys":[{"kind":"bytes32","value":"0x01"}]}),
        json!({"kind":"erc7201","namespace":""}),
    ] {
        let request: StorageSlotRequest = serde_json::from_value(request).unwrap();
        assert!(calculate_storage_slot(request).is_err());
    }
}

const EIP155_RAW: &str = "0xf86c098504a817c800825208943535353535353535353535353535353535353535880de0b6b3a76400008025a028ef61340bd939bc2195fe537567866003e1a15d3c71ff63e1590620aa636276a067cbe9d8997f761aecb703304b3800ccf555c9f3dc64214b297fb1966a3b6d83";

#[test]
fn eip155_official_signed_transaction_and_strict_consumption() {
    // https://eips.ethereum.org/EIPS/eip-155 worked example.
    let tx = decode(EIP155_RAW).unwrap();
    assert_eq!(
        tx.sender.to_lowercase(),
        "0x9d8a62f656a8d1615c1294fd71e9cfb3e4855a4f"
    );
    assert_eq!(tx.chain_id.as_deref(), Some("1"));
    assert_eq!(tx.nonce, "9");
    assert_eq!(tx.value, "1000000000000000000");
    assert_eq!(tx.transaction_type, 0);
    assert!(tx.signature_valid);
    for malformed in [
        format!("{EIP155_RAW}00"),
        EIP155_RAW.replacen("f86c09", "f86d8109", 1),
        "0x03c4c0c0c0c0".into(),
        "0x05c0".into(),
        "0x123".into(),
        "0x".into(),
    ] {
        assert!(
            decode(&malformed).is_err(),
            "must reject malformed or wrapped input"
        );
    }
    assert!(
        decode("0x03c4c0c0c0c0")
            .unwrap_err()
            .message
            .contains("network wrapper")
    );
}

async fn envelope(
    signer: &PrivateKeySigner,
    ty: u8,
    invalid_authorization: bool,
) -> alloy_consensus::TxEnvelope {
    let mut request = TransactionRequest::default()
        .with_chain_id(9007199254740993)
        .with_nonce(9007199254740995)
        .with_gas_limit(120000)
        .with_to(Address::repeat_byte(7))
        .with_value(U256::MAX)
        .with_input(Bytes::from(vec![0xaa, 0xbb, 0xcc, 0xdd]));
    request.transaction_type = Some(ty);
    if ty < 2 {
        request = request.with_gas_price(20_000_000_001);
    } else {
        request = request
            .with_max_fee_per_gas(30_000_000_001)
            .with_max_priority_fee_per_gas(1_000_000_001);
    }
    if ty != 0 {
        request.access_list = Some(serde_json::from_value(json!([{"address":format!("{:#x}", Address::repeat_byte(8)),"storageKeys":[format!("{:#x}",B256::repeat_byte(1)),format!("{:#x}",B256::repeat_byte(1))]}])).unwrap());
    }
    if ty == 3 {
        // The RPC builder requires a sidecar for sending. The offline parser
        // intentionally accepts only a signed transaction payload without one.
        let unsigned = alloy_consensus::TxEip4844 {
            chain_id: 9007199254740993,
            nonce: 9007199254740995,
            gas_limit: 120000,
            max_fee_per_gas: 30_000_000_001,
            max_priority_fee_per_gas: 1_000_000_001,
            max_fee_per_blob_gas: 1_000_000_003,
            to: Address::repeat_byte(7),
            value: U256::MAX,
            access_list: request.access_list.take().unwrap(),
            blob_versioned_hashes: vec![B256::repeat_byte(1)],
            input: Bytes::from(vec![0xaa, 0xbb, 0xcc, 0xdd]),
        };
        let signature = signer.sign_hash(&unsigned.signature_hash()).await.unwrap();
        return alloy_consensus::TxEnvelope::Eip4844(
            unsigned.into_signed(signature).map(Into::into),
        );
    }
    if ty == 4 {
        let auth = Authorization {
            chain_id: U256::ZERO,
            address: Address::repeat_byte(9),
            nonce: 9007199254740997,
        };
        let signature = signer.sign_hash(&auth.signature_hash()).await.unwrap();
        let mut authorizations = vec![auth.clone().into_signed(signature)];
        if invalid_authorization {
            authorizations.push(SignedAuthorization::new_unchecked(
                auth,
                2,
                U256::ZERO,
                U256::ZERO,
            ));
        }
        request.authorization_list = Some(authorizations);
    }
    let unsigned = request.build_unsigned().unwrap();
    let signature = signer.sign_hash(&unsigned.signature_hash()).await.unwrap();
    unsigned.into_envelope(signature)
}

#[tokio::test]
async fn all_five_transaction_types_recover_exact_quantities_and_typed_extensions() {
    let signer = PrivateKeySigner::random();
    for ty in 0..=4 {
        let signed = envelope(&signer, ty, true).await;
        let bytes = signed.encoded_2718();
        let tx = decode(&format!("0x{}", hex::encode(bytes))).unwrap();
        assert_eq!(tx.transaction_type, ty);
        assert_eq!(tx.sender, signer.address().to_checksum(None));
        assert_eq!(tx.hash, format!("{:#x}", signed.tx_hash()));
        assert_eq!(tx.chain_id.as_deref(), Some("9007199254740993"));
        assert_eq!(tx.nonce, "9007199254740995");
        assert_eq!(tx.value, U256::MAX.to_string());
        assert_eq!(tx.input, "0xaabbccdd");
        if ty != 0 {
            assert_eq!(tx.access_list[0].storage_keys.len(), 2);
        }
        if ty == 3 {
            assert_eq!(tx.blob_versioned_hashes.len(), 1);
            assert_eq!(tx.max_fee_per_blob_gas.as_deref(), Some("1000000003"));
        }
        if ty == 4 {
            assert_eq!(tx.authorizations.len(), 2);
            assert_eq!(
                tx.authorizations[0].signer.as_deref(),
                Some(tx.sender.as_str())
            );
            assert_eq!(tx.authorizations[0].nonce, "9007199254740997");
            assert!(!tx.authorizations[1].signature_valid);
            assert!(tx.authorizations[1].signer.is_none());
        }
    }
}

#[tokio::test]
async fn rejects_high_s_outer_signatures_and_real_blob_network_wrappers() {
    let signer = PrivateKeySigner::random();
    let envelope = envelope(&signer, 2, false).await;
    let (unsigned, signature, _) = envelope.into_signed().into_parts();
    let curve_order = U256::from_str_radix(
        "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141",
        16,
    )
    .unwrap();
    let high_s = Signature::new(signature.r(), curve_order - signature.s(), !signature.v());
    let high_s = unsigned.into_envelope(high_s);
    assert!(
        decode(&format!("0x{}", hex::encode(high_s.encoded_2718())))
            .unwrap_err()
            .message
            .contains("signature")
    );

    let blob = alloy_consensus::TxEip4844 {
        chain_id: 1,
        nonce: 0,
        gas_limit: 21000,
        max_fee_per_gas: 2,
        max_priority_fee_per_gas: 1,
        max_fee_per_blob_gas: 1,
        to: Address::ZERO,
        value: U256::ZERO,
        access_list: Default::default(),
        blob_versioned_hashes: vec![B256::repeat_byte(1)],
        input: Bytes::new(),
    };
    let signature = signer.sign_hash(&blob.signature_hash()).await.unwrap();
    let wrapped = blob
        .with_sidecar(alloy_consensus::BlobTransactionSidecar::default())
        .into_signed(signature);
    let wrapped = format!("0x{}", hex::encode(wrapped.encoded_2718()));
    assert!(
        decode(&wrapped)
            .unwrap_err()
            .message
            .contains("network wrapper")
    );
}

#[tokio::test]
async fn inspects_unprotected_legacy_contract_creation_without_inventing_chain_id() {
    let signer = PrivateKeySigner::random();
    let unsigned = alloy_consensus::TxLegacy {
        chain_id: None,
        nonce: 0,
        gas_price: 1,
        gas_limit: 100000,
        to: alloy_primitives::TxKind::Create,
        value: U256::ZERO,
        input: Bytes::from(vec![0x60, 0x00]),
    };
    let signature = signer.sign_hash(&unsigned.signature_hash()).await.unwrap();
    let signed = unsigned.into_signed(signature);
    let tx = decode(&format!("0x{}", hex::encode(signed.encoded_2718()))).unwrap();
    assert!(tx.chain_id.is_none());
    assert!(tx.to.is_none());
    assert!(
        tx.warnings
            .iter()
            .any(|text| text.contains("replay protection"))
    );
}

#[test]
fn invalid_outer_signature_is_never_reported_as_recovered() {
    let unsigned = TransactionRequest::default()
        .with_chain_id(1)
        .with_nonce(0)
        .with_gas_limit(21000)
        .with_to(Address::ZERO)
        .with_value(U256::ZERO)
        .with_max_fee_per_gas(1)
        .with_max_priority_fee_per_gas(1)
        .build_unsigned()
        .unwrap();
    let signed = unsigned.into_envelope(Signature::new(U256::ZERO, U256::ZERO, false));
    assert!(
        decode(&format!("0x{}", hex::encode(signed.encoded_2718())))
            .unwrap_err()
            .message
            .contains("signature")
    );
}
