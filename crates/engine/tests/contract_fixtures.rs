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
