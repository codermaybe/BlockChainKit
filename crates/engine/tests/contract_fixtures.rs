//! Cross-language contract fixtures: the JSON files under `fixtures/ipc/`
//! are the shared shape between the Rust DTOs and the TypeScript mirrors.
//! The Rust side asserts its serialization matches the fixtures; the
//! Interaction Layer tests consume the same files.
//!
//! Golden files are reviewed inputs. Tests never create or rewrite repository
//! files; a missing fixture is a hard failure.

use engine::domain::error::{ErrorCode, StructuredError};
use engine::domain::operation::{AdapterKind, EffectClass, OperationId};
use engine::domain::operation::{OperationRecord, OperationState, ReadKind, ReadResult};
use engine::domain::plan::Address;
use engine::domain::trace::{TraceEntry, TraceKind, TracePage};
use engine::engine::{CancelOutcome, EngineEvent};
use engine::interface::{self, HandshakeDto};
use serde_json::{Value, json};

fn fixtures_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/ipc")
}

fn assert_matches_fixture(name: &str, produced: Value) {
    let path = fixtures_dir().join(name);
    assert!(
        path.is_file(),
        "required reviewed fixture is missing: {}",
        path.display()
    );
    let raw = std::fs::read_to_string(&path).expect("fixture readable");
    let fixture: Value = serde_json::from_str(&raw).expect("fixture valid JSON");
    assert_eq!(
        produced, fixture,
        "DTO shape for {name} diverged from the fixture — update both sides"
    );
}

fn read_fixture(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(fixtures_dir().join(name)).unwrap()).unwrap()
}

#[test]
fn handshake_fixture_matches_dto() {
    assert_matches_fixture(
        "handshake.json",
        serde_json::to_value(interface::handshake()).unwrap(),
    );
}

#[test]
fn read_batch_fixture_carries_a_frozen_address_list_and_no_signing_identity() {
    let request = engine::domain::read_batch::StartReadBatchRequest {
        request_id: "read-batch-fixture".into(),
        endpoint: "https://rpc.example".into(),
        credential_ref: None,
        expected_network: "0x1".into(),
        addresses: vec![format!("0x{:040x}", 2)],
        asset: engine::domain::read_batch::ReadAsset::Erc20 {
            token: format!("0x{:040x}", 100),
        },
        concurrency: 2,
    };
    assert_matches_fixture(
        "read-batch-start.json",
        serde_json::to_value(request).unwrap(),
    );
}

#[test]
fn batch_prepare_fixture_has_only_one_opaque_identity_and_public_intents() {
    let request = engine::domain::batch::PrepareBatchRequest {
        request_id: "batch-fixture".into(),
        endpoint: "https://rpc.example".into(),
        credential_ref: None,
        identity_ref: "session-reference".into(),
        expected_network: "0x1".into(),
        intents: (2..4)
            .map(|index| engine::domain::write::WriteIntent::Transfer {
                to: format!("0x{index:040x}"),
                amount: (index - 1).to_string(),
            })
            .collect(),
    };
    assert_matches_fixture(
        "batch-prepare.json",
        serde_json::to_value(&request).unwrap(),
    );
    engine::domain::batch::validate_intents(&request.intents).unwrap();
}

#[test]
fn generic_rpc_read_fixture_matches_dto_and_validates_into_the_domain() {
    let wire = json!({
        "request_id": "rpc-fixture",
        "adapter": {"kind":"json_rpc", "endpoint":"https://rpc.example", "credential_ref":null},
        "method": {"kind":"rpc_read", "method":"eth_getBlockByNumber", "params":["latest",true]},
        "expected_network":"0x1", "source_operation_id":null,
    });
    let dto: interface::StartDto = serde_json::from_value(wire.clone()).unwrap();
    assert_matches_fixture("rpc-start.json", serde_json::to_value(&dto).unwrap());
    let validated = interface::start_request_from_dto(dto)
        .method
        .validate()
        .unwrap();
    assert_eq!(validated.rpc_method(), "eth_getBlockByNumber");
}

#[test]
fn operation_fixture_matches_dto() {
    let record = OperationRecord {
        id: OperationId(7),
        request_id: "req-0001".into(),
        plan_digest: "a".repeat(64),
        plan_snapshot: json!({
            "adapter_kind": "fake",
            "endpoint": "fake://success",
            "method": "chain_id",
            "expected_network": null,
        }),
        state: OperationState::Succeeded,
        effect_class: EffectClass::Read,
        adapter_kind: AdapterKind::Fake,
        observed_chain_id: Some("0x1".into()),
        result: Some(ReadResult {
            kind: ReadKind::ChainId,
            value: "0x1".into(),
            raw_size: 37,
            artifact: None,
        }),
        error: None,
        source_operation_id: None,
        last_event_seq: 4,
        created_at_ms: 1_000,
        updated_at_ms: 2_000,
    };
    assert_matches_fixture(
        "operation.json",
        serde_json::to_value(interface::operation_dto(&record)).unwrap(),
    );
}

#[test]
fn error_fixture_matches_dto() {
    let error = StructuredError::new(ErrorCode::RpcRejected, "the node rejected the call")
        .with_detail(json!({ "code": -32000 }))
        .with_source("alloy", "classified by variant");
    let dto = interface::ErrorDto::from_structured(&error);
    assert_matches_fixture("error.json", serde_json::to_value(dto).unwrap());
}

#[test]
fn trace_page_fixture_matches_dto() {
    let page = TracePage {
        operation_id: OperationId(7),
        entries: vec![TraceEntry {
            seq: 1,
            at_ms: 1_500,
            kind: TraceKind::IdentityProbed,
            detail: json!({ "observed_chain_id": "0x1", "expected_network": null, "matches": true }),
        }],
        next_after: Some(1),
    };
    assert_matches_fixture(
        "trace-page.json",
        serde_json::to_value(interface::trace_page_dto(&page)).unwrap(),
    );
}

#[test]
fn event_fixture_matches_dto() {
    let event = EngineEvent {
        operation: OperationId(7),
        seq: 4,
        state: OperationState::Running,
    };
    assert_matches_fixture(
        "event.json",
        serde_json::to_value(interface::engine_event_dto(&event)).unwrap(),
    );
}

#[test]
fn start_request_roundtrips_through_dto() {
    // serde round-trip proves the wire shape is stable for the TS mirror.
    let dto = json!({
        "request_id": "req-1",
        "adapter": {
            "kind": "fake",
            "scenario": { "kind": "success", "delay_ms": 0, "value_hex": "0x1", "chain_id": "0x1" },
        },
        "method": { "kind": "balance", "address": "0x1111111111111111111111111111111111111111" },
        "expected_network": null,
        "source_operation_id": null,
    });
    let parsed: interface::StartDto = serde_json::from_value(dto).expect("parse StartDto");
    let request = interface::start_request_from_dto(parsed);
    let method = request.method.validate().expect("valid method");
    match method {
        engine::domain::plan::InspectionMethod::Balance(address) => {
            assert_eq!(
                address,
                Address::parse("0x1111111111111111111111111111111111111111").unwrap()
            );
        }
        other => panic!("unexpected method {other:?}"),
    }
}

#[test]
fn json_rpc_start_dto_carries_only_an_opaque_credential_reference() {
    let wire = json!({
        "request_id": "req-credential-ref",
        "adapter": {
            "kind": "json_rpc",
            "endpoint": "https://rpc.example/{credential}",
            "credential_ref": "opaque-session-reference",
        },
        "method": { "kind": "chain_id" },
        "expected_network": null,
        "source_operation_id": null,
    });
    let parsed: interface::StartDto = serde_json::from_value(wire.clone()).expect("parse StartDto");
    assert!(
        !serde_json::to_string(&parsed)
            .expect("serialize")
            .contains("session-only-secret")
    );
    let request = interface::start_request_from_dto(parsed);
    match request.adapter {
        engine::domain::plan::RawAdapterSpec::JsonRpc { credential_ref, .. } => {
            assert_eq!(credential_ref.as_deref(), Some("opaque-session-reference"))
        }
        other => panic!("unexpected adapter {other:?}"),
    }
}

#[test]
fn cancel_dto_labels_each_outcome() {
    let record = |state| OperationRecord {
        id: OperationId(1),
        request_id: "r".into(),
        plan_digest: "d".into(),
        plan_snapshot: json!({}),
        state,
        effect_class: EffectClass::Read,
        adapter_kind: AdapterKind::Fake,
        observed_chain_id: None,
        result: None,
        error: None,
        source_operation_id: None,
        last_event_seq: 0,
        created_at_ms: 0,
        updated_at_ms: 0,
    };
    let applied = interface::cancel_dto(&CancelOutcome::Applied(record(OperationState::Cancelled)));
    assert!(applied.applied && !applied.already_requested && !applied.already_terminal);
    let requested = interface::cancel_dto(&CancelOutcome::AlreadyRequested(record(
        OperationState::CancelRequested,
    )));
    assert!(!requested.applied && requested.already_requested && !requested.already_terminal);
    let terminal = interface::cancel_dto(&CancelOutcome::AlreadyTerminal(record(
        OperationState::Succeeded,
    )));
    assert!(!terminal.applied && !terminal.already_requested && terminal.already_terminal);
}

#[allow(unused)]
fn _handshake_type_check(_dto: HandshakeDto) {}

#[test]
fn observation_start_fixture_roundtrips() {
    let value: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/ipc/observation-start.json")).unwrap();
    let request: engine::domain::observation::StartObservationRequest =
        serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(request).unwrap(), value);
}

#[test]
fn explorer_fixture_has_a_bounded_selector_without_claiming_observed_identity() {
    use engine::domain::explorer::{ExplorerQuery, StartExplorerRequest};
    let request = StartExplorerRequest {
        request_id: "explorer-fixture".into(),
        endpoint: "https://api.etherscan.io/v2/api".into(),
        chain_id: "11155111".into(),
        address: "0x1111111111111111111111111111111111111111".into(),
        query: ExplorerQuery::Transactions { page: 1, limit: 50 },
    };
    assert_matches_fixture(
        "explorer-start.json",
        serde_json::to_value(&request).unwrap(),
    );
    assert_eq!(request.validate().unwrap().chain_id, "11155111");
}

#[test]
fn connection_status_fixture_cannot_carry_secret_material_or_session_references() {
    use engine::domain::connection::{ConnectionFamily, ConnectionProfile, ConnectionStatus};
    assert_matches_fixture(
        "connection-status.json",
        serde_json::to_value(ConnectionStatus {
            revision: 4,
            profile: ConnectionProfile {
                family: ConnectionFamily::Explorer,
                endpoint: "https://api.etherscan.io/v2/api".into(),
            },
            has_credential: false,
            fingerprint: None,
        })
        .unwrap(),
    );
}

#[test]
fn solana_batch_fixture_preserves_full_genesis_and_solana_native_asset_semantics() {
    use engine::domain::solana::{SolanaAsset, StartSolanaBatchRequest};
    let request = StartSolanaBatchRequest {
        request_id: "solana-batch-fixture".into(),
        endpoint: "https://solana.example/{credential}".into(),
        expected_genesis_hash: "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG".into(),
        addresses: vec!["11111111111111111111111111111111".into()],
        asset: SolanaAsset::Spl {
            mint: "So11111111111111111111111111111111111111112".into(),
        },
        concurrency: 2,
    };
    assert_matches_fixture(
        "solana-batch-start.json",
        serde_json::to_value(&request).unwrap(),
    );
    let plan = request.validate(request.endpoint.clone()).unwrap();
    assert_eq!(plan.commitment, "confirmed");
    assert_eq!(plan.children.len(), 2);
    assert!(
        serde_json::to_value(plan)
            .unwrap()
            .get("expected_network")
            .is_none()
    );
}

#[test]
fn diagnostic_fixture_freezes_one_network_and_a_typed_bounded_read_group() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/ipc/diagnostic-start.json")).unwrap();
    let request: engine::domain::read_batch::StartReadBatchRequest =
        serde_json::from_value(fixture.clone()).unwrap();
    assert_eq!(serde_json::to_value(&request).unwrap(), fixture);
    assert_eq!(
        engine::domain::read_batch::read_methods(&request.asset, &[])
            .unwrap()
            .len(),
        3
    );
}

const DELEGATION_ACCOUNT: &str = "0x1111111111111111111111111111111111111111";
const DELEGATION_TARGET: &str = "0x2222222222222222222222222222222222222222";

fn delegation_observation(
    state: engine::domain::delegation::DelegationState,
) -> engine::domain::delegation::DelegationObservation {
    engine::domain::delegation::DelegationObservation {
        account: Address::parse(DELEGATION_ACCOUNT).unwrap(),
        block: engine::domain::delegation::DelegationBlock {
            number: "0x20000000000001".into(),
            hash: format!("0x{}", "ab".repeat(32)),
        },
        state,
    }
}

fn result_dto(result: ReadResult) -> interface::ReadResultDto {
    interface::operation_dto(&OperationRecord {
        id: OperationId(23),
        request_id: "delegation-result".into(),
        plan_digest: "a".repeat(64),
        plan_snapshot: json!({}),
        state: OperationState::Succeeded,
        effect_class: EffectClass::Read,
        adapter_kind: AdapterKind::JsonRpc,
        observed_chain_id: Some("0x1".into()),
        result: Some(result),
        error: None,
        source_operation_id: None,
        last_event_seq: 1,
        created_at_ms: 1000,
        updated_at_ms: 2000,
    })
    .result
    .unwrap()
}

#[test]
fn delegation_start_fixture_uses_the_typed_finite_read_without_signing_inputs() {
    let wire = read_fixture("delegation-start.json");
    let dto: interface::StartDto = serde_json::from_value(wire.clone()).unwrap();
    assert_matches_fixture("delegation-start.json", serde_json::to_value(&dto).unwrap());
    assert_eq!(
        wire["method"],
        json!({"kind":"delegation","address":DELEGATION_ACCOUNT})
    );
    assert_eq!(wire.as_object().unwrap().len(), 5);
    let request = interface::start_request_from_dto(dto);
    assert_eq!(request.expected_network.as_deref(), Some("0x1"));
    assert_eq!(
        request.method.validate().unwrap(),
        engine::domain::plan::InspectionMethod::Delegation(
            Address::parse(DELEGATION_ACCOUNT).unwrap()
        )
    );
    let mut malformed = wire;
    malformed["method"]["address"] = json!("0x123");
    let dto: interface::StartDto = serde_json::from_value(malformed).unwrap();
    assert_eq!(
        interface::start_request_from_dto(dto)
            .method
            .validate()
            .unwrap_err()
            .code,
        ErrorCode::InvalidAddress
    );
}

#[test]
fn delegation_revocation_request_fixture_contains_reviewed_account_delegate_and_opaque_refs() {
    use engine::domain::write::{PrepareWriteRequest, WriteIntent};
    let wire = read_fixture("delegation-revoke-prepare.json");
    let request: PrepareWriteRequest = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(
        request.intent,
        WriteIntent::RevokeDelegation {
            account: DELEGATION_ACCOUNT.into(),
            expected_delegate: DELEGATION_TARGET.into()
        }
    );
    assert_eq!(request.identity_ref, "session-identity-reference");
    assert_eq!(
        request.credential_ref.as_deref(),
        Some("session-credential-reference")
    );
    assert_matches_fixture(
        "delegation-revoke-prepare.json",
        json!({
            "request_id":request.request_id,"endpoint":request.endpoint,"credential_ref":request.credential_ref,
            "identity_ref":request.identity_ref,"expected_network":request.expected_network,"intent":request.intent,
        }),
    );
    for extra in ["private_key", "authorization_list", "confirmed", "payer"] {
        let mut invalid = wire.clone();
        invalid[extra] = json!("unexpected");
        assert!(serde_json::from_value::<PrepareWriteRequest>(invalid).is_err());
        let mut invalid = wire.clone();
        invalid["intent"][extra] = json!("unexpected");
        assert!(serde_json::from_value::<PrepareWriteRequest>(invalid).is_err());
    }
    for required in ["account", "expected_delegate"] {
        let mut invalid = wire.clone();
        invalid["intent"].as_object_mut().unwrap().remove(required);
        assert!(serde_json::from_value::<PrepareWriteRequest>(invalid).is_err());
    }
}

#[test]
fn delegation_plan_fixture_preserves_both_nonce_values_as_decimal_strings() {
    use engine::domain::write::{
        DelegationRevocation, RevocationGasBasis, TransactionFees, TransactionPlan, WriteIntent,
        WritePlan,
    };
    let plan = WritePlan {
        batch_request_id: None,
        endpoint: "https://rpc.example/__bk_session_credential__".into(),
        intent_digest: "a".repeat(64),
        intent: WriteIntent::RevokeDelegation {
            account: DELEGATION_ACCOUNT.into(),
            expected_delegate: DELEGATION_TARGET.into(),
        },
        transaction: TransactionPlan {
            envelope: None,
            chain_id: 1,
            from: DELEGATION_ACCOUNT.into(),
            to: DELEGATION_ACCOUNT.into(),
            value: "0".into(),
            input: "0x".into(),
            nonce: 9_007_199_254_740_993,
            gas_limit: 46_000,
            fees: TransactionFees::Eip1559 {
                max_fee_per_gas: "3000000000".into(),
                max_priority_fee_per_gas: "1000000000".into(),
            },
            nonce_policy: Default::default(),
            replacement: None,
            revocation: Some(DelegationRevocation {
                previous_delegate: DELEGATION_TARGET.into(),
                authorization_nonce: 9_007_199_254_740_994,
                gas_basis: RevocationGasBasis::Eip7702IntrinsicOnly,
            }),
        },
        valid_until_ms: 2000,
    };
    let wire = serde_json::to_value(&plan).unwrap();
    assert_matches_fixture("delegation-plan.json", wire.clone());
    let parsed: WritePlan = serde_json::from_value(read_fixture("delegation-plan.json")).unwrap();
    assert_eq!(parsed, plan);
    for path in ["nonce", "chain_id", "gas_limit"] {
        let mut invalid = wire.clone();
        invalid["transaction"][path] = json!(9_007_199_254_740_993u64);
        assert!(serde_json::from_value::<WritePlan>(invalid).is_err());
    }
    let mut invalid = wire;
    invalid["transaction"]["revocation"]["authorization_nonce"] = json!(9_007_199_254_740_994u64);
    assert!(serde_json::from_value::<WritePlan>(invalid).is_err());
}

#[test]
fn delegation_results_fixture_keeps_exact_blocks_and_separate_execution_and_account_state() {
    use engine::domain::delegation::DelegationState;
    use engine::domain::write::RevocationOutcome;
    let observed = delegation_observation(DelegationState::Delegated {
        delegate: Address::parse(DELEGATION_TARGET).unwrap(),
    });
    let read = result_dto(ReadResult {
        kind: ReadKind::Delegation,
        value: serde_json::to_string(&observed).unwrap(),
        raw_size: 82,
        artifact: None,
    });
    let cleared = delegation_observation(DelegationState::Empty);
    let outcome = RevocationOutcome {
        transaction_hash: format!("0x{}", "cd".repeat(32)),
        execution_success: false,
        receipt_block_number: cleared.block.number.clone(),
        receipt_block_hash: cleared.block.hash.clone(),
        delegation: Some(cleared),
        verification_error: None,
    };
    let value = serde_json::to_string(&outcome).unwrap();
    let revoke = result_dto(ReadResult {
        kind: ReadKind::DelegationRevocation,
        raw_size: value.len() as u64,
        value,
        artifact: None,
    });
    assert_matches_fixture(
        "delegation-results.json",
        json!({"delegation":read,"revocation":revoke}),
    );
    for key in ["delegation", "revocation"] {
        let wire = read_fixture("delegation-results.json")[key].clone();
        let parsed: interface::ReadResultDto = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
    }
    assert_eq!(
        read.delegation.as_ref().unwrap().block.number,
        "0x20000000000001"
    );
    let revocation = revoke.revocation.unwrap();
    assert!(!revocation.execution_success);
    assert_eq!(revocation.receipt_block_number, "0x20000000000001");
    assert_eq!(revocation.delegation.unwrap().state, DelegationState::Empty);
}

#[test]
fn revocation_projection_does_not_infer_account_state_from_receipt_execution() {
    use engine::domain::delegation::DelegationState;
    use engine::domain::write::RevocationOutcome;
    for execution_success in [false, true] {
        for state in [
            DelegationState::Empty,
            DelegationState::Delegated {
                delegate: Address::parse(DELEGATION_TARGET).unwrap(),
            },
            DelegationState::OtherCode { code_size: 46 },
        ] {
            let observation = delegation_observation(state.clone());
            let outcome = RevocationOutcome {
                transaction_hash: format!("0x{}", "cd".repeat(32)),
                execution_success,
                receipt_block_number: observation.block.number.clone(),
                receipt_block_hash: observation.block.hash.clone(),
                delegation: Some(observation),
                verification_error: None,
            };
            let dto = result_dto(ReadResult {
                kind: ReadKind::DelegationRevocation,
                value: serde_json::to_string(&outcome).unwrap(),
                raw_size: 0,
                artifact: None,
            });
            assert!(dto.delegation.is_none());
            let projected = dto.revocation.unwrap();
            assert_eq!(projected.execution_success, execution_success);
            assert_eq!(projected.delegation.unwrap().state, state);
        }
    }
}

#[test]
fn missing_revocation_state_preserves_receipt_and_structured_verification_error() {
    use engine::domain::write::RevocationOutcome;
    let verification = StructuredError::new(
        ErrorCode::RequestTimeout,
        "account state could not be established",
    )
    .with_detail(json!({"after_ms":1000}))
    .with_source("chain_adapter", "timeout after 1000ms");
    let outcome = RevocationOutcome {
        transaction_hash: format!("0x{}", "cd".repeat(32)),
        execution_success: true,
        receipt_block_number: "0x20000000000001".into(),
        receipt_block_hash: format!("0x{}", "ab".repeat(32)),
        delegation: None,
        verification_error: Some(verification.clone()),
    };
    let dto = result_dto(ReadResult {
        kind: ReadKind::DelegationRevocation,
        value: serde_json::to_string(&outcome).unwrap(),
        raw_size: 0,
        artifact: None,
    });
    let projected = dto.revocation.unwrap();
    assert!(projected.execution_success);
    assert!(projected.delegation.is_none());
    assert_eq!(projected.transaction_hash, outcome.transaction_hash);
    assert_eq!(
        projected.verification_error,
        Some(interface::ErrorDto::from_structured(&verification))
    );
}

#[test]
fn legacy_result_shapes_omit_new_projection_fields_and_roundtrip_without_them() {
    for kind in [
        ReadKind::Diagnostic,
        ReadKind::ChainId,
        ReadKind::Balance,
        ReadKind::TransactionCount,
        ReadKind::ContractCall,
        ReadKind::Transaction,
        ReadKind::RpcRead,
        ReadKind::Observation,
        ReadKind::WritePreparation,
        ReadKind::Explorer,
        ReadKind::Solana,
    ] {
        let label = kind.as_str().to_string();
        let dto = result_dto(ReadResult {
            kind,
            value: "legacy-public-value".into(),
            raw_size: 19,
            artifact: None,
        });
        let wire = serde_json::to_value(&dto).unwrap();
        assert_eq!(
            wire,
            json!({"kind":label,"value":"legacy-public-value","raw_size":19,"artifact":null})
        );
        let parsed: interface::ReadResultDto = serde_json::from_value(wire.clone()).unwrap();
        assert!(parsed.delegation.is_none() && parsed.revocation.is_none());
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
    }
}
