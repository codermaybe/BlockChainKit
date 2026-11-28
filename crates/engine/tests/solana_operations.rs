//! Consumer-port tests: frozen queue, cancellation races, durable idempotency and recovery.
mod common;
use common::*;
use engine::{
    adapters::{credentials::SessionCredentialVault, factory::DefaultChainFactory},
    domain::{
        error::ErrorCode,
        operation::{OperationState, ReadKind},
        solana::{MintMetadata, SolanaAsset, StartSolanaBatchRequest, TokenProgram},
    },
    engine::{Engine, EngineConfig, ExternalServices},
    ports::{
        chain::{ChainCallError, RawResponse},
        records::RecordsPort,
        solana::{
            SolanaCall, SolanaConnection, SolanaEvidence, SolanaFactory, SolanaPort, SolanaValue,
        },
    },
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
const GENESIS: &str = "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG";
fn key(index: u8) -> String {
    bs58::encode([index; 32]).into_string()
}
fn request(id: &str, count: usize, concurrency: u8, asset: SolanaAsset) -> StartSolanaBatchRequest {
    StartSolanaBatchRequest {
        request_id: id.into(),
        endpoint: "https://solana.example".into(),
        expected_genesis_hash: GENESIS.into(),
        addresses: (1..=count).map(|i| key(i as u8)).collect(),
        asset,
        concurrency,
    }
}
struct Control {
    calls: Mutex<Vec<&'static str>>,
    gate: tokio::sync::Semaphore,
    active: AtomicUsize,
    max: AtomicUsize,
    genesis: String,
    mint_error: bool,
    entered: tokio::sync::Notify,
}
impl Control {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::new(vec![]),
            gate: tokio::sync::Semaphore::new(0),
            active: AtomicUsize::new(0),
            max: AtomicUsize::new(0),
            genesis: GENESIS.into(),
            mint_error: false,
            entered: tokio::sync::Notify::new(),
        })
    }
}
struct Factory(Arc<Control>);
struct Port(Arc<Control>);
struct Active(Arc<Control>);
impl Drop for Active {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::SeqCst);
    }
}
impl SolanaFactory for Factory {
    fn create(
        &self,
        _: SolanaConnection,
        _: Duration,
        _: u64,
    ) -> Result<Box<dyn SolanaPort>, ChainCallError> {
        Ok(Box::new(Port(self.0.clone())))
    }
}
#[async_trait::async_trait]
impl SolanaPort for Port {
    async fn read(&self, call: SolanaCall) -> Result<SolanaEvidence, ChainCallError> {
        self.0.calls.lock().unwrap().push(call.method());
        let token = matches!(&call, SolanaCall::TokenAccounts { .. });
        let value = match call {
            SolanaCall::InspectAccount { .. }
            | SolanaCall::InspectTransaction { .. }
            | SolanaCall::SignatureStatus { .. } => {
                panic!("unexpected inspection in a balance batch")
            }
            SolanaCall::Genesis => SolanaValue::Genesis(self.0.genesis.clone()),
            SolanaCall::Mint { mint } => {
                if self.0.mint_error {
                    return Err(ChainCallError::Internal {
                        reason: "unsupported mint program".into(),
                    });
                }
                SolanaValue::Mint(MintMetadata {
                    mint,
                    decimals: 6,
                    program: TokenProgram::Token2022,
                    slot: "42".into(),
                })
            }
            SolanaCall::Balance { .. } | SolanaCall::TokenAccounts { .. } => {
                let active = self.0.active.fetch_add(1, Ordering::SeqCst) + 1;
                self.0.max.fetch_max(active, Ordering::SeqCst);
                let _active = Active(self.0.clone());
                self.0.entered.notify_one();
                let permit = self.0.gate.acquire().await.unwrap();
                permit.forget();
                SolanaValue::Balance {
                    slot: "18446744073709551615".into(),
                    amount: "18446744073709551615".into(),
                    account_count: token.then_some(2),
                    program: token.then_some(TokenProgram::Token2022),
                }
            }
        };
        Ok(SolanaEvidence {
            value,
            raw: RawResponse {
                body: "{}".into(),
                size: 2,
                decoded_form: false,
            },
        })
    }
}
async fn open(dir: &TempDir, control: Arc<Control>, config: EngineConfig) -> Arc<Engine> {
    Engine::open_with_services(
        open_store(dir.path()).await,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(128, 16384)),
        ExternalServices {
            abi_files: None,
            transactions: None,
            explorer: None,
            solana: Some(Arc::new(Factory(control))),
        },
        config,
    )
    .await
    .unwrap()
}
async fn running(control: &Control, count: usize) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while control.active.load(Ordering::SeqCst) < count {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn frozen_batch_bounds_parallelism_keeps_exact_slots_and_replays_without_reads() {
    let dir = TempDir::new("solana-frozen");
    let control = Control::new();
    let engine = open(
        &dir,
        control.clone(),
        config_with(4096, Duration::from_secs(3)),
    )
    .await;
    let first = engine
        .start_solana_batch(request("frozen", 5, 3, SolanaAsset::Sol))
        .await
        .unwrap();
    running(&control, 3).await;
    assert_eq!(
        engine
            .start_solana_batch(request("frozen", 5, 3, SolanaAsset::Sol))
            .await
            .unwrap()
            .operation
            .id,
        first.operation.id
    );
    assert_eq!(control.max.load(Ordering::SeqCst), 3);
    assert!(
        first
            .children
            .iter()
            .all(|child| child.effect_class == engine::domain::operation::EffectClass::Read)
    );
    assert_eq!(
        engine
            .start_solana_batch(request("frozen", 4, 3, SolanaAsset::Sol))
            .await
            .err()
            .unwrap()
            .code,
        ErrorCode::RequestIdConflict
    );
    control.gate.add_permits(5);
    let parent = until_terminal(&engine, first.operation.id).await;
    assert_eq!(parent.state, OperationState::Succeeded);
    let batch = engine.get_solana_batch(parent.id).await.unwrap();
    let dto = engine::interface::solana_batch_dto(&batch).unwrap();
    assert_eq!(dto.rows.len(), 5);
    assert_eq!(dto.observed_genesis_hash.as_deref(), Some(GENESIS));
    assert_eq!(
        dto.rows[0].display_value.as_deref(),
        Some("18446744073.709551615")
    );
    assert_eq!(dto.rows[0].slot.as_deref(), Some("18446744073709551615"));
    assert_eq!(
        batch.children[0].result.as_ref().unwrap().kind,
        ReadKind::Solana
    );
    assert_eq!(batch.children[0].result.as_ref().unwrap().raw_size, 2);
    assert!(
        batch
            .children
            .iter()
            .all(|child| child.observed_chain_id.is_none())
    );
    let calls = control.calls.lock().unwrap().len();
    assert_eq!(calls, 10);
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let engine = open(&dir, control.clone(), fast_config()).await;
    assert_eq!(
        engine.get_solana_batch(parent.id).await.unwrap().operation,
        parent
    );
    assert_eq!(
        engine
            .start_solana_batch(request("frozen", 5, 3, SolanaAsset::Sol))
            .await
            .unwrap()
            .operation
            .id,
        parent.id
    );
    assert_eq!(control.calls.lock().unwrap().len(), calls);
}
#[tokio::test]
async fn genesis_mismatch_and_mint_failure_never_read_balances_or_guess_precision() {
    for mismatch in [false, true] {
        let dir = TempDir::new("solana-mint-failure");
        let mut control = Control::new();
        if mismatch {
            Arc::get_mut(&mut control).unwrap().genesis = key(42);
        } else {
            Arc::get_mut(&mut control).unwrap().mint_error = true;
        }
        let engine = open(&dir, control.clone(), fast_config()).await;
        let batch = engine
            .start_solana_batch(request(
                "mint-fail",
                3,
                2,
                SolanaAsset::Spl { mint: key(99) },
            ))
            .await
            .unwrap();
        let done = until_terminal(&engine, batch.operation.id).await;
        assert_eq!(done.state, OperationState::Failed);
        assert_eq!(
            done.error.unwrap().code,
            if mismatch {
                ErrorCode::IdentityMismatch
            } else {
                ErrorCode::Unsupported
            }
        );
        let batch = engine.get_solana_batch(done.id).await.unwrap();
        assert!(
            batch
                .children
                .iter()
                .skip(1)
                .all(|child| child.state == OperationState::Cancelled)
        );
        assert!(
            engine::interface::solana_batch_dto(&batch)
                .unwrap()
                .metadata
                .is_none()
        );
        assert!(
            !control
                .calls
                .lock()
                .unwrap()
                .iter()
                .any(|method| matches!(*method, "getBalance" | "getTokenAccountsByOwner"))
        );
        engine.wait_for_idle().await.unwrap();
    }
}
#[tokio::test]
async fn cancel_preserves_decided_reads_and_stops_queued_children_without_reexecution() {
    let dir = TempDir::new("solana-cancel");
    let control = Control::new();
    let engine = open(
        &dir,
        control.clone(),
        config_with(4096, Duration::from_secs(2)),
    )
    .await;
    let batch = engine
        .start_solana_batch(request("cancel", 5, 2, SolanaAsset::Sol))
        .await
        .unwrap();
    running(&control, 2).await;
    engine.cancel(batch.operation.id).await.unwrap();
    control.gate.add_permits(1);
    let done = until_terminal(&engine, batch.operation.id).await;
    assert_eq!(done.state, OperationState::Cancelled);
    let children = engine.get_solana_batch(done.id).await.unwrap().children;
    assert_eq!(
        children
            .iter()
            .filter(|child| child.state == OperationState::Succeeded)
            .count(),
        1
    );
    assert!(
        children
            .iter()
            .skip(2)
            .all(|child| child.state == OperationState::Cancelled)
    );
    assert_eq!(
        control
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|&&method| method == "getBalance")
            .count(),
        2
    );
    engine.wait_for_idle().await.unwrap();
}
#[tokio::test]
async fn a_single_late_decided_result_wins_parent_and_child_pending_cancellation() {
    let dir = TempDir::new("solana-late");
    let control = Control::new();
    let engine = open(
        &dir,
        control.clone(),
        config_with(4096, Duration::from_secs(2)),
    )
    .await;
    let batch = engine
        .start_solana_batch(request("late", 1, 1, SolanaAsset::Sol))
        .await
        .unwrap();
    running(&control, 1).await;
    engine.cancel(batch.operation.id).await.unwrap();
    control.gate.add_permits(1);
    let done = until_terminal(&engine, batch.operation.id).await;
    assert_eq!(done.state, OperationState::Succeeded);
    let trace = engine
        .trace_page(done.id, None, 100)
        .await
        .unwrap()
        .unwrap();
    assert!(
        trace
            .entries
            .iter()
            .any(|entry| entry.kind == engine::domain::trace::TraceKind::CancelRace)
    );
    engine.wait_for_idle().await.unwrap();
}
#[tokio::test]
async fn read_timeout_and_saturation_are_durable_and_release_capacity() {
    let dir = TempDir::new("solana-capacity");
    let control = Control::new();
    let mut config = fast_config();
    config.max_concurrent_operations = 2;
    let engine = open(&dir, control.clone(), config).await;
    let first = engine
        .start_solana_batch(request("first", 2, 2, SolanaAsset::Sol))
        .await
        .unwrap();
    running(&control, 2).await;
    let second = engine
        .start_solana_batch(request("second", 1, 1, SolanaAsset::Sol))
        .await
        .unwrap();
    assert_eq!(second.operation.state, OperationState::Failed);
    assert_eq!(second.operation.error.unwrap().code, ErrorCode::Unsupported);
    let first = until_terminal(&engine, first.operation.id).await;
    assert_eq!(first.error.unwrap().code, ErrorCode::RequestTimeout);
    engine.wait_for_idle().await.unwrap();
    assert_eq!(control.active.load(Ordering::SeqCst), 0);
    control.gate.add_permits(1);
    let third = engine
        .start_solana_batch(request("third", 1, 1, SolanaAsset::Sol))
        .await
        .unwrap();
    assert_eq!(
        until_terminal(&engine, third.operation.id).await.state,
        OperationState::Succeeded
    );
    engine.wait_for_idle().await.unwrap();
}
#[tokio::test]
async fn validates_base58_exact_lengths_and_bounds_before_claim_or_network() {
    let dir = TempDir::new("solana-invalid");
    let control = Control::new();
    let engine = open(&dir, control.clone(), fast_config()).await;
    for bad in [
        "0x123",
        "O0Il",
        "111111111111111111111111111111111111111111111111111111111",
    ] {
        let mut request = request("bad", 1, 1, SolanaAsset::Sol);
        request.addresses = vec![bad.into()];
        assert!(engine.start_solana_batch(request).await.is_err());
    }
    assert!(
        engine
            .start_solana_batch(request("empty", 0, 1, SolanaAsset::Sol))
            .await
            .is_err()
    );
    assert!(
        engine
            .start_solana_batch(request("too-many", 51, 1, SolanaAsset::Sol))
            .await
            .is_err()
    );
    assert!(
        engine
            .start_solana_batch(request("parallel", 1, 9, SolanaAsset::Sol))
            .await
            .is_err()
    );
    assert!(engine.list_operations(None, 100).await.unwrap().is_empty());
    assert!(control.calls.lock().unwrap().is_empty());
}
#[tokio::test]
async fn recovery_between_atomic_claim_and_launch_interrupts_all_children_without_http() {
    use engine::domain::{
        operation::{AdapterKind, EffectClass},
        plan::digest_hex,
        trace::TraceKind,
    };
    use engine::ports::records::{ClaimRequest, NewEntry};
    let dir = TempDir::new("solana-claimed");
    let store = open_store(dir.path()).await;
    let request = request("claimed", 2, 1, SolanaAsset::Sol);
    let plan = request.validate(request.endpoint.clone()).unwrap();
    let claim = |value: serde_json::Value, id: &str| ClaimRequest {
        now_ms: 1,
        request_id: id.into(),
        plan_digest: digest_hex(&value.to_string()),
        plan_snapshot: value,
        adapter_kind: AdapterKind::Solana,
        effect_class: EffectClass::Read,
        source_operation_id: None,
        first_entries: vec![NewEntry::new(
            1,
            TraceKind::PlanPrepared,
            serde_json::json!({}),
        )],
    };
    // Serialize via the plan type to keep the domain's field order/digest authoritative.
    let mut parent = claim(serde_json::to_value(&plan).unwrap(), "claimed");
    parent.plan_digest = digest_hex(&serde_json::to_string(&plan).unwrap());
    let children = plan
        .children
        .iter()
        .map(|child| {
            let mut claimed = claim(serde_json::to_value(child).unwrap(), "child");
            claimed.plan_digest = digest_hex(&serde_json::to_string(child).unwrap());
            claimed
        })
        .collect();
    let batch = store.claim_batch(parent, children).await.unwrap();
    drop(store);
    let control = Control::new();
    let engine = open(&dir, control.clone(), fast_config()).await;
    let batch = engine
        .get_solana_batch(batch.parent.record.id)
        .await
        .unwrap();
    assert_eq!(batch.operation.state, OperationState::Interrupted);
    assert!(
        batch
            .children
            .iter()
            .all(|child| child.state == OperationState::Interrupted)
    );
    assert!(control.calls.lock().unwrap().is_empty());
}

#[test]
#[ignore = "subprocess crash fixture invoked by the recovery regression"]
fn solana_crash_child() {
    let Some(root) = std::env::var_os("BCIT_SOLANA_CRASH_DIR") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let control = Control::new();
        let engine = Engine::open_with_services(
            Arc::new(engine::adapters::store::SqliteStore::open(&root).unwrap()),
            Arc::new(DefaultChainFactory),
            Arc::new(SessionCredentialVault::bounded(128, 16384)),
            ExternalServices {
                abi_files: None,
                transactions: None,
                explorer: None,
                solana: Some(Arc::new(Factory(control.clone()))),
            },
            config_with(4096, Duration::from_secs(30)),
        )
        .await
        .unwrap();
        let batch = engine
            .start_solana_batch(request("crashed", 3, 2, SolanaAsset::Spl { mint: key(99) }))
            .await
            .unwrap();
        running(&control, 2).await;
        assert_eq!(
            engine
                .get_solana_batch(batch.operation.id)
                .await
                .unwrap()
                .children[0]
                .state,
            OperationState::Succeeded
        );
        std::fs::write(
            root.join("crash-operation"),
            batch.operation.id.0.to_string(),
        )
        .unwrap();
        std::process::exit(91);
    });
}
#[tokio::test]
async fn process_crash_preserves_verified_mint_and_interrupts_queued_and_running_reads() {
    let dir = TempDir::new("solana-crash");
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "solana_crash_child"])
        .env("BCIT_SOLANA_CRASH_DIR", dir.path())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(91));
    let id = std::fs::read_to_string(dir.path().join("crash-operation"))
        .unwrap()
        .parse::<i64>()
        .unwrap();
    let control = Control::new();
    let engine = open(&dir, control.clone(), fast_config()).await;
    let batch = engine
        .get_solana_batch(engine::domain::operation::OperationId(id))
        .await
        .unwrap();
    assert_eq!(batch.operation.state, OperationState::Interrupted);
    assert_eq!(batch.children[0].state, OperationState::Succeeded);
    assert!(
        batch
            .children
            .iter()
            .skip(1)
            .all(|child| child.state == OperationState::Interrupted)
    );
    assert!(
        engine::interface::solana_batch_dto(&batch)
            .unwrap()
            .metadata
            .is_some()
    );
    assert!(control.calls.lock().unwrap().is_empty());
}
