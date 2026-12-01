//! Official EIP vectors and local message authorization lifecycle. No network.
mod common;
use alloy_primitives::{U256, keccak256};
use common::*;
use engine::{
    adapters::{
        credentials::SessionCredentialVault, factory::DefaultChainFactory,
        transactions::EvmTransactions,
    },
    domain::{
        error::ErrorCode,
        operation::{OperationRecord, OperationState},
        signatures::*,
    },
    engine::Engine,
    interface::signatures::{
        inspect_signature_message as inspect, recover_message_signer as recover,
    },
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

fn personal(message: &str) -> MessageIntent {
    MessageIntent::Personal {
        encoding: MessageEncoding::Utf8,
        message: message.into(),
    }
}
fn mail() -> Value {
    json!({"types":{"EIP712Domain":[{"name":"name","type":"string"},{"name":"version","type":"string"},{"name":"chainId","type":"uint256"},{"name":"verifyingContract","type":"address"}],"Person":[{"name":"name","type":"string"},{"name":"wallet","type":"address"}],"Mail":[{"name":"from","type":"Person"},{"name":"to","type":"Person"},{"name":"contents","type":"string"}]},"primaryType":"Mail","domain":{"name":"Ether Mail","version":"1","chainId":1,"verifyingContract":"0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC"},"message":{"from":{"name":"Cow","wallet":"0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD826"},"to":{"name":"Bob","wallet":"0xbBbBBBBbbBBBbbbBbbBbbbbBBbBbbbbBbBbbBBbB"},"contents":"Hello, Bob!"}})
}
fn typed(value: Value) -> MessageIntent {
    MessageIntent::TypedData {
        json: value.to_string(),
    }
}
fn simple(ty: &str, value: Value) -> Value {
    json!({"types":{"EIP712Domain":[],"Message":[{"name":"value","type":ty}]},"primaryType":"Message","domain":{},"message":{"value":value}})
}

#[test]
fn official_mail_vector_separates_domain_struct_and_signing_hashes() {
    let preview = inspect(typed(mail())).unwrap();
    assert_eq!(
        preview.domain_separator.as_deref(),
        Some("0xf2cee375fa42b42143804025fc449deafd50cc031ca257e0b194a650a912090f")
    );
    assert_eq!(
        preview.struct_hash.as_deref(),
        Some(
            "0xc52c0ee5d84264471806290a3f2c4cecfC5490626bf912d01f240d7a274b371e"
                .to_ascii_lowercase()
                .as_str()
        )
    );
    assert_eq!(
        preview.signing_digest,
        "0xbe609aee343fb3c4b28e1df9e632fca64fcfaede20f02e86244efddf30957bd2"
    );
    let recovered = recover(RecoverSignatureRequest { intent: typed(mail()), signature: "0x4355c47d63924e8a72e509b65029052eb6c299d53a04e167c5775fd466751c9d07299936d304c153f6443dfa05f40ff007d72911b6f72307f996231605b915621c".into(), expected_address: Some("0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD826".into()) }).unwrap();
    assert_eq!(recovered.matches_expected, Some(true));
}

#[test]
fn personal_prefix_counts_utf8_bytes_and_empty_messages() {
    for message in ["", "你好", "hello"] {
        let expected = keccak256(
            [
                format!("\x19Ethereum Signed Message:\n{}", message.len()).into_bytes(),
                message.as_bytes().to_vec(),
            ]
            .concat(),
        );
        let utf8 = inspect(personal(message)).unwrap();
        let bytes = inspect(MessageIntent::Personal {
            encoding: MessageEncoding::Hex,
            message: format!("0x{}", hex::encode(message)),
        })
        .unwrap();
        assert_eq!(utf8.signing_digest, format!("{expected:#x}"));
        assert_eq!(utf8.signing_digest, bytes.signing_digest);
        assert_eq!(utf8.message_bytes, Some(message.len() as u64));
    }
    assert!(
        inspect(MessageIntent::Personal {
            encoding: MessageEncoding::Hex,
            message: "0x123".into()
        })
        .is_err()
    );
}

#[test]
fn narrow_numeric_and_bytes_values_must_fit_exactly() {
    for (ty, valid, invalid) in [
        ("uint8", vec!["0", "255"], vec!["-1", "256"]),
        ("int8", vec!["-128", "127"], vec!["-129", "128"]),
    ] {
        for value in valid {
            assert!(
                inspect(typed(simple(ty, json!(value)))).is_ok(),
                "{ty}: {value}"
            );
        }
        for value in invalid {
            assert!(
                inspect(typed(simple(ty, json!(value)))).is_err(),
                "{ty}: {value}"
            );
        }
    }
    assert!(inspect(typed(simple("bytes2", json!("0x1234")))).is_ok());
    for value in ["0x12", "0x123456", "1234"] {
        assert!(inspect(typed(simple("bytes2", json!(value)))).is_err());
    }
    let maximum = U256::MAX.to_string();
    assert!(inspect(typed(simple("uint256", json!(maximum)))).is_ok());
    assert!(inspect(typed(simple("bool", json!("true")))).is_err());
}

#[test]
fn rejects_ambiguous_json_incomplete_shapes_and_unsafe_numbers() {
    for raw in [
        r#"{"types":{},"types":{},"primaryType":"Message","domain":{},"message":{}}"#,
        r#"{"types":{"EIP712Domain":[],"Message":[{"name":"value","type":"uint256"}]},"primaryType":"Message","domain":{},"message":{"value":9007199254740993}}"#,
    ] {
        assert!(inspect(MessageIntent::TypedData { json: raw.into() }).is_err());
    }
    for value in [json!(1.5), json!(9007199254740992u64), Value::Null] {
        assert!(inspect(typed(simple("uint256", value))).is_err());
    }
    let mut value = mail();
    value["message"]["extra"] = json!("ignored");
    assert!(inspect(typed(value)).is_err());
    let mut value = mail();
    value["message"].as_object_mut().unwrap().remove("contents");
    assert!(inspect(typed(value)).is_err());
    let mut value = mail();
    value.as_object_mut().unwrap().remove("domain");
    assert!(inspect(typed(value)).is_err());
    let mut value = mail();
    value["extra"] = json!(true);
    assert!(inspect(typed(value)).is_err());
    let mut value = mail();
    value["domain"]["salt"] = json!(format!("0x{}", "00".repeat(32)));
    assert!(inspect(typed(value)).is_err());
    let mut value = mail();
    value["types"]["EIP712Domain"]
        .as_array_mut()
        .unwrap()
        .swap(0, 1);
    assert!(inspect(typed(value)).is_err());
    let mut value = mail();
    value["types"]["Mail"][0]["type"] = json!("Mail");
    assert!(inspect(typed(value)).is_err());
}

#[test]
fn rejects_oversized_arrays_deep_schema_and_type_expansion() {
    assert!(inspect(personal(&"x".repeat(128 * 1024 + 1))).is_err());
    assert!(inspect(typed(simple("uint256[]", json!(vec!["1"; 257])))).is_err());
    assert!(inspect(typed(simple("uint256[257]", json!([])))).is_err());
    let mut value = simple("T0", json!({}));
    for level in 0..16 {
        value["types"][format!("T{level}")] = json!([{"name":"left","type":format!("T{}",level+1)},{"name":"right","type":format!("T{}",level+1)}]);
    }
    value["types"]["T16"] = json!([]);
    assert!(inspect(typed(value)).is_err());
}

#[test]
fn official_2098_vectors_parity_and_high_s_recover_the_same_eoa() {
    let signature = "0x68a020a209d3d56c46f38cc50a33f704f4a9a10a59377f8dd762ac66910e9b907e865ad05c4035ab5792787d4a0297a43617ae897930a6fe4d822b8faea520641b";
    let base = recover(RecoverSignatureRequest {
        intent: personal("Hello World"),
        signature: signature.into(),
        expected_address: None,
    })
    .unwrap();
    for candidate in [
        base.compact_signature.clone(),
        format!("{}00", &signature[..130]),
    ] {
        assert_eq!(
            recover(RecoverSignatureRequest {
                intent: personal("Hello World"),
                signature: candidate,
                expected_address: Some(base.recovered_address.clone())
            })
            .unwrap()
            .matches_expected,
            Some(true)
        );
    }
    let mut raw = hex::decode(&signature[2..]).unwrap();
    let order = U256::from_str_radix(
        "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141",
        16,
    )
    .unwrap();
    let high = order - U256::from_be_slice(&raw[32..64]);
    raw[32..64].copy_from_slice(&high.to_be_bytes::<32>());
    raw[64] = 28;
    let recovered = recover(RecoverSignatureRequest {
        intent: personal("Hello World"),
        signature: format!("0x{}", hex::encode(raw)),
        expected_address: Some(base.recovered_address.clone()),
    })
    .unwrap();
    assert_eq!(recovered.matches_expected, Some(true));
    assert!(!recovered.input_is_low_s);
    assert_eq!(recovered.canonical_signature, base.canonical_signature);
    assert_eq!(recovered.compact_signature, base.compact_signature);
    for v in [2, 26, 29, 35, 37, 255] {
        assert!(
            recover(RecoverSignatureRequest {
                intent: personal("Hello World"),
                signature: format!("{}{:02x}", &signature[..130], v),
                expected_address: None
            })
            .is_err()
        );
    }
    assert!(
        recover(RecoverSignatureRequest {
            intent: personal("Hello World"),
            signature: format!("0x{}1b", "00".repeat(64)),
            expected_address: None
        })
        .is_err()
    );
    assert_eq!(
        recover(RecoverSignatureRequest {
            intent: personal("different"),
            signature: signature.into(),
            expected_address: Some(base.recovered_address)
        })
        .unwrap()
        .matches_expected,
        Some(false)
    );
}

async fn open(root: &std::path::Path) -> (Arc<Engine>, String, String) {
    let port = Arc::new(EvmTransactions::new(Duration::from_secs(1), 1_048_576));
    let engine = Engine::open_with_transactions(
        open_store(root).await,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(8, 4096)),
        Some(port),
        fast_config(),
    )
    .await
    .unwrap();
    // A deterministic synthetic test key generated locally, never a real identity.
    let secret = format!(
        "0x{}",
        hex::encode(keccak256(
            b"blockchainkit-signature-fixture-not-a-real-account"
        ))
    );
    let identity = engine
        .import_session_identity(secret.clone())
        .await
        .unwrap();
    (engine, identity.reference, secret)
}
async fn prepare(engine: &Engine, identity: &str, intent: MessageIntent) -> OperationRecord {
    engine
        .prepare_message_signature(PrepareSignatureRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            identity_ref: identity.into(),
            intent,
        })
        .await
        .unwrap()
}
fn confirm(record: &OperationRecord) -> ExecuteSignatureRequest {
    ExecuteSignatureRequest {
        operation_id: record.id.0,
        plan_digest: record.plan_digest.clone(),
        confirmed: true,
    }
}

#[tokio::test]
async fn prepare_confirm_recover_and_duplicate_execute_are_durable_and_secret_free() {
    let root = TempDir::new("signature-durable");
    let (engine, identity, secret) = open(root.path()).await;
    let request = PrepareSignatureRequest {
        request_id: uuid::Uuid::new_v4().to_string(),
        identity_ref: identity.clone(),
        intent: typed(mail()),
    };
    let record = engine
        .prepare_message_signature(request.clone())
        .await
        .unwrap();
    assert_eq!(record.state, OperationState::Prepared);
    assert!(record.result.is_none());
    assert_eq!(
        engine
            .prepare_message_signature(request.clone())
            .await
            .unwrap()
            .id,
        record.id
    );
    let mut conflicting = request;
    conflicting.intent = personal("changed");
    assert_eq!(
        engine
            .prepare_message_signature(conflicting)
            .await
            .unwrap_err()
            .code,
        ErrorCode::RequestIdConflict
    );
    let mut denied = confirm(&record);
    denied.confirmed = false;
    assert!(engine.execute_message_signature(denied).await.is_err());
    let mut denied = confirm(&record);
    denied.plan_digest = "wrong".into();
    assert!(engine.execute_message_signature(denied).await.is_err());
    let signed = engine
        .execute_message_signature(confirm(&record))
        .await
        .unwrap();
    assert_eq!(signed.state, OperationState::Succeeded);
    let result: SignatureOutput =
        serde_json::from_str(&signed.result.as_ref().unwrap().value).unwrap();
    assert_eq!(result.matches_expected, Some(true));
    engine.revoke_session_identity(&identity).await.unwrap();
    assert_eq!(
        engine
            .execute_message_signature(confirm(&record))
            .await
            .unwrap(),
        signed
    );
    drop(engine);
    let (restarted, _, _) = open(root.path()).await;
    assert_eq!(
        restarted
            .get_operation(record.id)
            .await
            .unwrap()
            .unwrap()
            .result,
        signed.result
    );
    drop(restarted);
    for entry in std::fs::read_dir(root.path()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let bytes = std::fs::read(path).unwrap();
            assert!(
                !bytes
                    .windows(secret.len())
                    .any(|window| window == secret.as_bytes())
            );
            assert!(
                !bytes
                    .windows(identity.len())
                    .any(|window| window == identity.as_bytes())
            );
        }
    }
}

#[tokio::test]
async fn cancel_forget_and_restart_never_resurrect_signature_authorization() {
    let root = TempDir::new("signature-cancel");
    let (engine, identity, _) = open(root.path()).await;
    let cancelled = prepare(&engine, &identity, personal("cancel")).await;
    engine.cancel(cancelled.id).await.unwrap();
    assert_eq!(
        engine
            .execute_message_signature(confirm(&cancelled))
            .await
            .unwrap()
            .state,
        OperationState::Cancelled
    );
    let forgotten = prepare(&engine, &identity, personal("forget")).await;
    engine.revoke_session_identity(&identity).await.unwrap();
    let failed = engine
        .execute_message_signature(confirm(&forgotten))
        .await
        .unwrap();
    assert_eq!(failed.state, OperationState::Failed);
    assert!(failed.result.is_none());
    let new_identity = engine
        .import_session_identity(format!(
            "0x{}",
            hex::encode(keccak256(b"another synthetic signature identity"))
        ))
        .await
        .unwrap();
    let old = prepare(&engine, &new_identity.reference, personal("restart")).await;
    drop(engine);
    let (restarted, _, _) = open(root.path()).await;
    let interrupted = restarted
        .execute_message_signature(confirm(&old))
        .await
        .unwrap();
    assert_eq!(interrupted.state, OperationState::Interrupted);
    assert!(interrupted.result.is_none());
}

#[tokio::test]
async fn signing_and_cancellation_share_one_gate_and_concurrent_confirms_return_one_record() {
    let root = TempDir::new("signature-race");
    let (engine, identity, _) = open(root.path()).await;
    let record = prepare(&engine, &identity, personal("once")).await;
    let (first, second) = tokio::join!(
        engine.execute_message_signature(confirm(&record)),
        engine.execute_message_signature(confirm(&record))
    );
    assert_eq!(first.unwrap(), second.unwrap());
    let record = prepare(&engine, &identity, personal("race")).await;
    let (signed, cancelled) = tokio::join!(
        engine.execute_message_signature(confirm(&record)),
        engine.cancel(record.id)
    );
    signed.unwrap();
    cancelled.unwrap();
    let final_record = engine.get_operation(record.id).await.unwrap().unwrap();
    assert!(matches!(
        final_record.state,
        OperationState::Succeeded | OperationState::Cancelled
    ));
    assert_eq!(
        final_record.result.is_some(),
        final_record.state == OperationState::Succeeded
    );
}

#[tokio::test]
async fn session_secret_cannot_enter_a_durable_message_in_plain_or_encoded_form() {
    let root = TempDir::new("signature-secret");
    let (engine, identity, secret) = open(root.path()).await;
    for intent in [
        personal(&secret),
        MessageIntent::Personal {
            encoding: MessageEncoding::Hex,
            message: format!("0x{}", hex::encode(secret.as_bytes())),
        },
        typed(simple("string", json!(secret))),
    ] {
        assert!(
            engine
                .prepare_message_signature(PrepareSignatureRequest {
                    request_id: uuid::Uuid::new_v4().to_string(),
                    identity_ref: identity.clone(),
                    intent
                })
                .await
                .is_err()
        );
    }
    assert!(engine.list_operations(None, 20).await.unwrap().is_empty());
}

#[tokio::test]
async fn whitespace_around_imported_key_uses_the_same_reviewed_identity() {
    let root = TempDir::new("signature-whitespace");
    let (engine, _, _) = open(root.path()).await;
    let key = format!(
        " \n0x{}\t ",
        hex::encode(keccak256(b"whitespace signature fixture identity"))
    );
    let identity = engine.import_session_identity(key).await.unwrap();
    let record = prepare(&engine, &identity.reference, personal("whitespace key")).await;
    let signed = engine
        .execute_message_signature(confirm(&record))
        .await
        .unwrap();
    assert_eq!(signed.state, OperationState::Succeeded);
    let result: SignatureOutput = serde_json::from_str(&signed.result.unwrap().value).unwrap();
    assert_eq!(result.recovered_address, identity.address);
}

#[test]
fn v_one_and_twenty_eight_match_the_second_official_compact_vector() {
    let r = "9328da16089fcba9bececa81663203989f2df5fe1faa6291a45381c81bd17f76";
    let s = "139c6d6b623b42da56557e5e734a43dc83345ddfadec52cbe24d0cc64f550793";
    let compact = format!("0x{r}939c6d6b623b42da56557e5e734a43dc83345ddfadec52cbe24d0cc64f550793");
    let mut address = None;
    for signature in [
        format!("0x{r}{s}01"),
        format!("0x{r}{s}1c"),
        compact.clone(),
    ] {
        let result = recover(RecoverSignatureRequest {
            intent: personal("It's a small(er) world"),
            signature,
            expected_address: None,
        })
        .unwrap();
        assert_eq!(result.compact_signature, compact);
        if let Some(previous) = &address {
            assert_eq!(&result.recovered_address, previous);
        } else {
            address = Some(result.recovered_address);
        }
    }
}

fn authorization(chain_id: &str, nonce: &str) -> MessageIntent {
    MessageIntent::Authorization { chain_id: chain_id.into(), address: "0x0000000000000000000000000000000000000000".into(), nonce: nonce.into() }
}

#[test]
fn authorization_digest_uses_eip7702_magic_and_canonical_rlp() {
    let preview = inspect(authorization("0", "0")).unwrap();
    // 0x05 || rlp([0, zero-address, 0]); integer zero encodes as empty bytes.
    let mut preimage = vec![0x05, 0xd7, 0x80, 0x94];
    preimage.extend([0u8; 20]);
    preimage.push(0x80);
    assert_eq!(preview.signing_digest, format!("{:#x}", keccak256(preimage)));
    assert!(preview.warnings.iter().any(|warning| warning.contains("ANY chain")));
    assert!(preview.warnings.iter().any(|warning| warning.contains("revokes")));
    assert_ne!(inspect(authorization("1", "0")).unwrap().signing_digest, preview.signing_digest);
    assert_ne!(inspect(authorization("0", "1")).unwrap().signing_digest, preview.signing_digest);
    assert!(inspect(authorization("0", "18446744073709551615")).is_err());
    assert!(inspect(authorization("-1", "0")).is_err());
    assert!(inspect(authorization("1e3", "0")).is_err());
    assert!(inspect(authorization(&format!("{}0", U256::MAX), "0")).is_err());
}

#[tokio::test]
async fn offline_authorization_requires_review_and_exact_confirmed_digest() {
    let root = TempDir::new("authorization-signature-durable");
    let (engine, identity, secret) = open(root.path()).await;
    let prepared = prepare(&engine, &identity, authorization("0", "9007199254740993")).await;
    assert!(prepared.result.is_none());
    let mut unconfirmed = confirm(&prepared);
    unconfirmed.confirmed = false;
    assert!(engine.execute_message_signature(unconfirmed).await.is_err());
    let mut changed = confirm(&prepared);
    changed.plan_digest = "changed".into();
    assert!(engine.execute_message_signature(changed).await.is_err());
    let signed = engine.execute_message_signature(confirm(&prepared)).await.unwrap();
    assert_eq!(signed.state, OperationState::Succeeded);
    let output: SignatureOutput = serde_json::from_str(&signed.result.as_ref().unwrap().value).unwrap();
    let recovered = recover(RecoverSignatureRequest {
        intent: authorization("0", "9007199254740993"), signature: output.canonical_signature.clone(), expected_address: Some(output.recovered_address.clone()),
    }).unwrap();
    assert_eq!(recovered.matches_expected, Some(true));
    let components = engine::interface::power_tools::signature_components(engine::domain::power_tools::SignatureComponentsRequest { signature: output.canonical_signature, digest: Some(recovered.preview.signing_digest) }).unwrap();
    assert_eq!(components.recovered_address, Some(output.recovered_address));
    assert!(!serde_json::to_string(&signed).unwrap().contains(&secret));
    assert_eq!(engine.execute_message_signature(confirm(&prepared)).await.unwrap(), signed);
}
