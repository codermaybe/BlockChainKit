mod common;
use common::*;
use engine::{
    adapters::credentials::SessionCredentialVault,
    domain::{
        connection::{BindConnectionCredentialRequest, ConnectionFamily, ConnectionProfile},
        operation::OperationState,
        plan::{RawAdapterSpec, RawMethod},
    },
    engine::{Engine, StartRequest},
    ports::chain::{
        ChainAdapterConfig, ChainCallError, ChainFactory, ChainPort, IdentityObservation,
        RawResponse, ReadCall, ReadEvidence,
    },
};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
const ENDPOINT: &str = "https://rpc.example/v3/{credential}";
fn profile(family: ConnectionFamily, endpoint: &str) -> ConnectionProfile {
    ConnectionProfile {
        family,
        endpoint: endpoint.into(),
    }
}
struct Capture(Arc<Mutex<Vec<String>>>);
impl ChainFactory for Capture {
    fn create(
        &self,
        config: ChainAdapterConfig,
        _: Duration,
        _: u64,
    ) -> Result<Box<dyn ChainPort>, ChainCallError> {
        let ChainAdapterConfig::JsonRpc { endpoint, .. } = config else {
            panic!("expected real configuration")
        };
        self.0.lock().unwrap().push(endpoint);
        Ok(Box::new(Fixed))
    }
}
struct Fixed;
#[async_trait::async_trait]
impl ChainPort for Fixed {
    async fn probe_identity(&self) -> Result<IdentityObservation, ChainCallError> {
        Ok(IdentityObservation {
            chain_id: "0x1".into(),
            raw: RawResponse {
                body: "{}".into(),
                size: 2,
                decoded_form: true,
            },
        })
    }
    async fn read(&self, _: ReadCall) -> Result<ReadEvidence, ChainCallError> {
        Ok(ReadEvidence {
            value: "1".into(),
            raw: RawResponse {
                body: "{}".into(),
                size: 2,
                decoded_form: true,
            },
        })
    }
}
#[tokio::test]
async fn binding_is_native_atomic_family_scoped_replaced_forgotten_and_ephemeral() {
    let dir = TempDir::new("profiles");
    let captured = Arc::new(Mutex::new(vec![]));
    let engine = Engine::open(
        open_store(dir.path()).await,
        Arc::new(Capture(captured.clone())),
        Arc::new(SessionCredentialVault::bounded(128, 16384)),
        fast_config(),
    )
    .await
    .unwrap();
    let evm = profile(ConnectionFamily::EvmRpc, ENDPOINT);
    let sol = profile(ConnectionFamily::SolanaRpc, ENDPOINT);
    assert!(
        !engine
            .connection_status(evm.clone())
            .await
            .unwrap()
            .has_credential
    );
    let first = engine
        .bind_connection_credential(BindConnectionCredentialRequest {
            profile: evm.clone(),
            credential: "first-session-secret".into(),
        })
        .await
        .unwrap();
    assert!(first.has_credential);
    assert!(
        !engine
            .connection_status(sol.clone())
            .await
            .unwrap()
            .has_credential
    );
    assert!(
        !serde_json::to_string(&first)
            .unwrap()
            .contains("first-session-secret")
    );
    engine
        .bind_connection_credential(BindConnectionCredentialRequest {
            profile: sol,
            credential: "solana-session-secret".into(),
        })
        .await
        .unwrap();
    let second = engine
        .bind_connection_credential(BindConnectionCredentialRequest {
            profile: evm.clone(),
            credential: "second-session-secret".into(),
        })
        .await
        .unwrap();
    assert!(second.revision > first.revision);
    assert_ne!(first.fingerprint, second.fingerprint);
    let started = engine
        .start_account_inspection(StartRequest {
            request_id: "implicit".into(),
            adapter: RawAdapterSpec::JsonRpc {
                endpoint: ENDPOINT.into(),
                credential_ref: None,
            },
            method: RawMethod::ChainId,
            expected_network: Some("0x1".into()),
            source_operation_id: None,
        })
        .await
        .unwrap();
    assert_eq!(
        until_terminal(&engine, started.id).await.state,
        OperationState::Succeeded
    );
    assert_eq!(
        captured.lock().unwrap().as_slice(),
        ["https://rpc.example/v3/second-session-secret"]
    );
    let forgotten = engine
        .forget_connection_credential(evm.clone())
        .await
        .unwrap();
    assert!(!forgotten.has_credential);
    assert!(forgotten.revision > second.revision);
    assert!(
        !engine
            .forget_connection_credential(evm.clone())
            .await
            .unwrap()
            .has_credential
    );
    assert!(
        engine
            .start_account_inspection(StartRequest {
                request_id: "missing".into(),
                adapter: RawAdapterSpec::JsonRpc {
                    endpoint: ENDPOINT.into(),
                    credential_ref: None
                },
                method: RawMethod::ChainId,
                expected_network: None,
                source_operation_id: None
            })
            .await
            .is_err()
    );
    assert_eq!(captured.lock().unwrap().len(), 1);
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    assert!(!engine.connection_status(evm).await.unwrap().has_credential);
}
#[tokio::test]
async fn rejects_inline_auth_and_invalid_replacement_keeps_the_previous_binding() {
    let dir = TempDir::new("profile-validation");
    let engine = open_engine(open_store(dir.path()).await, fast_config()).await;
    for endpoint in [
        "https://user:password@rpc.example",
        "https://rpc.example?apikey=inline-secret",
        "https://rpc.example/v3/inline-secret",
    ] {
        assert!(
            engine
                .connection_status(profile(ConnectionFamily::EvmRpc, endpoint))
                .await
                .is_err()
        );
    }
    assert!(
        engine
            .connection_status(profile(
                ConnectionFamily::Explorer,
                "https://api.etherscan.io/v2/api"
            ))
            .await
            .is_ok()
    );
    assert!(
        engine
            .connection_status(profile(
                ConnectionFamily::Explorer,
                "https://api.etherscan.io/v2/api?apikey=secret"
            ))
            .await
            .is_err()
    );
    let valid = profile(ConnectionFamily::EvmRpc, ENDPOINT);
    let before = engine
        .bind_connection_credential(BindConnectionCredentialRequest {
            profile: valid.clone(),
            credential: "valid-session-secret".into(),
        })
        .await
        .unwrap();
    assert!(
        engine
            .bind_connection_credential(BindConnectionCredentialRequest {
                profile: valid.clone(),
                credential: String::new()
            })
            .await
            .is_err()
    );
    assert!(
        engine
            .bind_connection_credential(BindConnectionCredentialRequest {
                profile: valid.clone(),
                credential: "x".repeat(16385)
            })
            .await
            .is_err()
    );
    assert_eq!(engine.connection_status(valid).await.unwrap(), before);
    assert!(
        engine
            .bind_connection_credential(BindConnectionCredentialRequest {
                profile: profile(ConnectionFamily::EvmRpc, "https://rpc.example"),
                credential: "valid-session-secret".into()
            })
            .await
            .is_err()
    );
}
