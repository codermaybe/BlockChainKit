//! Bounded, offline public-interface vectors. No real identity or network input.
mod common;
use alloy_primitives::{B256, keccak256};
use alloy_signer::SignerSync;
use alloy_signer_local::PrivateKeySigner;
use common::*;
use engine::{
    domain::operation::{OperationId, OperationState},
    interface::power_tools::*,
};
use serde_json::{Value, json};

fn run(value: Value) -> String {
    power_tool(serde_json::from_value(value).unwrap())
        .unwrap()
        .output
}
fn fails(value: Value) {
    assert!(power_tool(serde_json::from_value(value).unwrap()).is_err());
}

#[test]
fn custom_units_preserve_full_precision_and_power18() {
    assert_eq!(
        run(
            json!({"kind":"units","input":"123.000000000000000001","decimals":18,"direction":"to_base"})
        ),
        "123000000000000000001"
    );
    assert_eq!(
        run(
            json!({"kind":"units","input":"123000000000000000001","decimals":18,"direction":"from_base"})
        ),
        "123.000000000000000001"
    );
    assert_eq!(
        run(json!({"kind":"units","input":"1.2345000","decimals":6,"direction":"to_base"})),
        "1234500"
    );
    assert_eq!(
        run(json!({"kind":"units","input":"1","decimals":255,"direction":"from_base"})),
        format!("0.{}1", "0".repeat(254))
    );
    assert_eq!(
        run(json!({"kind":"units","input":"1.000","decimals":0,"direction":"to_base"})),
        "1"
    );
    for value in ["1e18", "-1", ".1", "1.0000001", "1.2.3"] {
        fails(json!({"kind":"units","input":value,"decimals":6,"direction":"to_base"}));
    }
    fails(json!({"kind":"units","input":"1","decimals":256,"direction":"to_base"}));
    fails(json!({"kind":"units","input":"1","decimals":78,"direction":"to_base"}));
}

#[test]
fn uint256_arithmetic_is_checked_not_wrapping_or_floating_point() {
    let max = alloy_primitives::U256::MAX.to_string();
    assert_eq!(
        run(json!({"kind":"uint256","left":"2","right":"255","operation":"power"})),
        (alloy_primitives::U256::from(1) << 255usize).to_string()
    );
    assert_eq!(
        run(json!({"kind":"uint256","left":max,"right":"1","operation":"multiply"})),
        max
    );
    assert_eq!(
        run(json!({"kind":"uint256","left":"0xff","right":"16","operation":"modulo"})),
        "15"
    );
    assert_eq!(
        run(json!({"kind":"uint256","left":"10","right":"3","operation":"divide"})),
        "3"
    );
    for (left, right, operation) in [
        (max.as_str(), "1", "add"),
        ("0", "1", "subtract"),
        ("2", "256", "power"),
        ("1", "0", "divide"),
        ("1", "0", "modulo"),
        ("1", "257", "power"),
    ] {
        fails(json!({"kind":"uint256","left":left,"right":right,"operation":operation}));
    }
}

#[test]
fn signed_width_edges_use_exact_twos_complement() {
    assert_eq!(
        run(
            json!({"kind":"signed_integer","input":"-128","bits":8,"direction":"to_twos_complement"})
        ),
        "0x80"
    );
    assert_eq!(
        run(
            json!({"kind":"signed_integer","input":"0xff","bits":8,"direction":"from_twos_complement"})
        ),
        "-1"
    );
    let minimum = format!("-{}", alloy_primitives::U256::from(1) << 255);
    let encoded = run(
        json!({"kind":"signed_integer","input":minimum,"bits":256,"direction":"to_twos_complement"}),
    );
    assert_eq!(encoded, format!("0x80{}", "00".repeat(31)));
    assert_eq!(
        run(
            json!({"kind":"signed_integer","input":encoded,"bits":256,"direction":"from_twos_complement"})
        ),
        minimum
    );
    for value in ["128", "-129"] {
        fails(
            json!({"kind":"signed_integer","input":value,"bits":8,"direction":"to_twos_complement"}),
        );
    }
    fails(
        json!({"kind":"signed_integer","input":"0x100","bits":8,"direction":"from_twos_complement"}),
    );
    fails(json!({"kind":"signed_integer","input":"1","bits":7,"direction":"to_twos_complement"}));
}

#[test]
fn canonical_rlp_vectors_nested_lists_and_bounds() {
    for (input, expected) in [
        (json!("0x"), "0x80"),
        (json!("0x00"), "0x00"),
        (json!(["0x"]), "0xc180"),
        (json!("0x646f67"), "0x83646f67"),
        (json!(["0x636174", "0x646f67"]), "0xc88363617483646f67"),
        (json!([[], [[]], [[], [[]]]]), "0xc7c0c1c0c3c0c1c0"),
    ] {
        assert_eq!(
            run(json!({"kind":"rlp_encode","input":input.to_string()})),
            expected
        );
        let decoded = run(json!({"kind":"rlp_decode","input":expected}));
        assert_eq!(serde_json::from_str::<Value>(&decoded).unwrap(), input);
    }
    let long = json!(format!("0x{}", "ab".repeat(56)));
    let encoded = run(json!({"kind":"rlp_encode","input":long.to_string()}));
    assert!(encoded.starts_with("0xb838"));
    assert_eq!(
        serde_json::from_str::<Value>(&run(json!({"kind":"rlp_decode","input":encoded}))).unwrap(),
        long
    );
    for raw in [
        "0x",
        "0x8100",
        "0xb80100",
        "0xb90038",
        "0xc181",
        "0x8080",
        "0xf83880",
        "0xffffffffffffffffff",
    ] {
        fails(json!({"kind":"rlp_decode","input":raw}));
    }
    let deep = format!("{}\"0x\"{}", "[".repeat(33), "]".repeat(33));
    fails(json!({"kind":"rlp_encode","input":deep}));
    fails(json!({"kind":"rlp_encode","input":json!([1]).to_string()}));
    fails(json!({"kind":"rlp_encode","input":json!(vec!["0x";4097]).to_string()}));
    fails(json!({"kind":"rlp_decode","input":format!("0x{}", "00".repeat(65537))}));
}

#[test]
fn signature_components_preserve_compact_parity_and_recover_digest() {
    let seed = keccak256(b"power-tools-synthetic-test-only-not-an-account");
    let signer = PrivateKeySigner::from_bytes(&seed).unwrap();
    let digest: B256 = keccak256(b"component-recovery-test");
    let signature = signer.sign_hash_sync(&digest).unwrap();
    let inspect = |raw| {
        signature_components(SignatureComponentsRequest {
            signature: raw,
            digest: Some(format!("{digest:#x}")),
        })
        .unwrap()
    };
    let full = inspect(format!("0x{}", hex::encode(signature.as_bytes())));
    let compact = inspect(format!("0x{}", hex::encode(signature.as_erc2098())));
    assert_eq!(full.r, compact.r);
    assert_eq!(full.s, compact.s);
    assert_eq!(full.y_parity, compact.y_parity);
    assert_eq!(full.v, 27 + full.y_parity);
    assert_eq!(
        full.recovered_address,
        Some(format!("{:#x}", signer.address()))
    );
    let mut invalid = signature.as_bytes();
    invalid[64] = 37;
    assert!(
        signature_components(SignatureComponentsRequest {
            signature: format!("0x{}", hex::encode(invalid)),
            digest: None
        })
        .is_err()
    );
}

#[test]
fn public_bip39_vector_derives_twenty_addresses_without_private_output() {
    // Published zero-entropy BIP-39 vector, not a user identity.
    let phrase = format!("{}about", "abandon ".repeat(11));
    let accounts = derive_ephemeral_accounts(DeriveAccountsRequest {
        mnemonic: phrase.clone(),
        passphrase: String::new(),
    })
    .unwrap();
    assert_eq!(accounts.accounts.len(), 20);
    assert_eq!(accounts.accounts[0].path, "m/44'/60'/0'/0/0");
    assert_eq!(
        accounts.accounts[0].address,
        "0x9858effd232b4033e47d90003d41ec34ecaeda94"
    );
    assert_eq!(accounts.accounts[19].path, "m/44'/60'/0'/0/19");
    let serialized = serde_json::to_string(&accounts).unwrap();
    assert!(!serialized.contains("private_key"));
    assert!(!serialized.contains("abandon"));
    let protected = derive_ephemeral_accounts(DeriveAccountsRequest {
        mnemonic: phrase,
        passphrase: "TREZOR".into(),
    })
    .unwrap();
    assert_ne!(protected.accounts[0].address, accounts.accounts[0].address);
    assert!(
        derive_ephemeral_accounts(DeriveAccountsRequest {
            mnemonic: "invalid mnemonic".into(),
            passphrase: String::new()
        })
        .is_err()
    );
}

fn vanity(prefix: &str, attempts: &str) -> VanityRequest {
    VanityRequest {
        request_id: uuid::Uuid::new_v4().to_string(),
        prefix: prefix.into(),
        suffix: String::new(),
        workers: 1,
        max_attempts: attempts.into(),
        timeout_seconds: 1,
    }
}

#[tokio::test]
async fn vanity_is_bounded_durable_and_session_only() {
    let root = TempDir::new("power-vanity-bounds");
    let engine = open_engine(open_store(root.path()).await, fast_config()).await;
    assert!(engine.start_vanity(vanity("0xabc", "1")).await.is_err());
    assert!(engine.start_vanity(vanity("a", "100000001")).await.is_err());
    let request = vanity("a", "1");
    let started = engine.start_vanity(request.clone()).await.unwrap();
    assert_eq!(
        engine.start_vanity(request.clone()).await.unwrap().job_id,
        started.job_id
    );
    let mut conflict = request.clone();
    conflict.prefix = "b".into();
    assert!(engine.start_vanity(conflict).await.is_err());
    let id = OperationId(started.job_id.parse().unwrap());
    let record = until_terminal(&engine, id).await;
    engine.wait_for_idle().await.unwrap();
    let progress = engine.poll_vanity(&started.job_id).unwrap();
    assert!(matches!(progress.status.as_str(), "found" | "exhausted"));
    assert_eq!(progress.attempts, "1");
    assert_eq!(record.state, OperationState::Succeeded);
    let public = serde_json::to_string(&record).unwrap();
    assert!(!public.contains("private_key"));
    if let Some(key) = &progress.private_key {
        let signer: PrivateKeySigner = key.parse().unwrap();
        assert_eq!(
            progress.address.as_deref(),
            Some(format!("{:#x}", signer.address()).as_str())
        );
        assert!(!public.contains(key));
        for entry in std::fs::read_dir(root.path()).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                assert!(
                    !std::fs::read(path)
                        .unwrap()
                        .windows(key.len())
                        .any(|window| window == key.as_bytes())
                );
            }
        }
    }
    drop(engine);
    let restarted = open_engine(open_store(root.path()).await, fast_config()).await;
    assert!(restarted.poll_vanity(&started.job_id).is_err());
    assert_eq!(
        restarted.start_vanity(request).await.unwrap().job_id,
        started.job_id
    );
    assert_eq!(
        restarted.get_operation(id).await.unwrap().unwrap().state,
        OperationState::Succeeded
    );
}

#[tokio::test]
async fn task_center_cancellation_reaches_cpu_workers() {
    let root = TempDir::new("power-vanity-cancel");
    let engine = open_engine(open_store(root.path()).await, fast_config()).await;
    let started = engine
        .start_vanity(vanity("abcdef0123", "100000000"))
        .await
        .unwrap();
    let id = OperationId(started.job_id.parse().unwrap());
    assert!(engine.start_vanity(vanity("a", "1")).await.is_err());
    engine.cancel(id).await.unwrap();
    let record = until_terminal(&engine, id).await;
    engine.wait_for_idle().await.unwrap();
    let progress = engine.poll_vanity(&started.job_id).unwrap();
    assert_eq!(record.state, OperationState::Cancelled);
    assert_eq!(progress.status, "cancelled");
    assert!(progress.private_key.is_none());
}
