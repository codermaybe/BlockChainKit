//! Public read-batch behavior through both a counting port and the real HTTP adapter.
mod common;
use async_trait::async_trait;
use common::*;
use engine::adapters::credentials::SessionCredentialVault;
use engine::domain::{
    error::ErrorCode,
    operation::OperationState,
    plan::RawMethod,
    read_batch::{ReadAsset, StartReadBatchRequest},
};
use engine::engine::{Engine, EngineConfig};
use engine::ports::chain::{
    ChainAdapterConfig, ChainCallError, ChainFactory, ChainPort, IdentityObservation, RawResponse,
    ReadCall, ReadEvidence,
};
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

#[derive(Default)]
struct Calls {
    reads: AtomicUsize,
    active: AtomicUsize,
    peak: AtomicUsize,
    wrong_network: bool,
    decimals_fail: bool,
    malformed_symbol: bool,
    crash: bool,
    fail_contract_argument_two: bool,
    first_wave: Option<Arc<tokio::sync::Barrier>>,
}
struct Factory(Arc<Calls>);
struct Chain(Arc<Calls>);
struct Active(Arc<Calls>);
impl Drop for Active {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::SeqCst);
    }
}
impl ChainFactory for Factory {
    fn create(
        &self,
        _: ChainAdapterConfig,
        _: Duration,
        _: u64,
    ) -> Result<Box<dyn ChainPort>, ChainCallError> {
        Ok(Box::new(Chain(self.0.clone())))
    }
}
fn evidence(value: String) -> RawResponse {
    let body = json!({"jsonrpc":"2.0","id":1,"result":value}).to_string();
    RawResponse {
        size: body.len() as u64,
        body,
        decoded_form: false,
    }
}
fn abi_string(value: &str) -> String {
    format!(
        "0x{:064x}{:064x}{:0<64}",
        32,
        value.len(),
        hex::encode(value.as_bytes())
    )
}
#[async_trait]
impl ChainPort for Chain {
    async fn probe_identity(&self) -> Result<IdentityObservation, ChainCallError> {
        let id = if self.0.wrong_network { "0x2" } else { "0x1" };
        Ok(IdentityObservation {
            chain_id: id.into(),
            raw: evidence(id.into()),
        })
    }
    async fn read(&self, call: ReadCall) -> Result<ReadEvidence, ChainCallError> {
        let index = self.0.reads.fetch_add(1, Ordering::SeqCst);
        let active = self.0.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.0.peak.fetch_max(active, Ordering::SeqCst);
        let _guard = Active(self.0.clone());
        if let Some(barrier) = &self.0.first_wave
            && index < 3
        {
            barrier.wait().await;
        }
        if self.0.crash {
            std::process::exit(0);
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
        let value = match call {
            ReadCall::ContractCall { data, .. } if data.starts_with("0x95d89b41") => {
                if self.0.malformed_symbol {
                    "0x01".into()
                } else {
                    abi_string("TOK")
                }
            }
            ReadCall::ContractCall { data, .. } if data.starts_with("0x313ce567") => {
                if self.0.decimals_fail {
                    return Err(ChainCallError::Rpc {
                        code: -32000,
                        message: "decimals unavailable".into(),
                        data: None,
                        raw: None,
                    });
                }
                format!("0x{:064x}", 6)
            }
            ReadCall::ContractCall { data, .. }
                if self.0.fail_contract_argument_two && data.ends_with(&format!("{:064x}", 2)) =>
            {
                return Err(ChainCallError::Rpc {
                    code: -32000,
                    message: "row reverted".into(),
                    data: None,
                    raw: None,
                });
            }
            ReadCall::ContractCall { .. } => format!("0x{:064x}", 1_250_000),
            _ => "1000000000000000001".into(),
        };
        Ok(ReadEvidence {
            raw: evidence(value.clone()),
            value,
        })
    }
}
fn request(id: &str, count: usize, concurrency: u8, token: bool) -> StartReadBatchRequest {
    StartReadBatchRequest {
        request_id: id.into(),
        endpoint: "http://public.test".into(),
        credential_ref: None,
        expected_network: "0x1".into(),
        addresses: (2..count + 2)
            .map(|index| format!("0x{index:040x}"))
            .collect(),
        asset: if token {
            ReadAsset::Erc20 {
                token: format!("0x{:040x}", 100),
            }
        } else {
            ReadAsset::Native
        },
        concurrency,
    }
}
async fn core(root: &std::path::Path, calls: Arc<Calls>, max: usize) -> Arc<Engine> {
    let config = EngineConfig {
        max_concurrent_operations: max,
        ..config_with(4096, Duration::from_secs(2))
    };
    Engine::open(
        open_store(root).await,
        Arc::new(Factory(calls)),
        Arc::new(SessionCredentialVault::bounded(4, 128)),
        config,
    )
    .await
    .unwrap()
}

fn contract_request(id: &str, rows: Vec<Vec<String>>) -> StartReadBatchRequest {
    let mut input = request(id, 0, 2, false);
    input.asset = ReadAsset::ContractCalls {
        contract: format!("0x{:040x}", 100),
        abi: r#"["function read(uint256 id) view returns (uint256)","function write(uint256 id)"]"#
            .into(),
        function: "read(uint256)".into(),
        rows,
    };
    input
}

#[tokio::test]
async fn contract_rows_freeze_independent_results_and_do_not_replay_after_restart() {
    let dir = TempDir::new("read-batch-contract");
    let calls = Arc::new(Calls {
        fail_contract_argument_two: true,
        ..Default::default()
    });
    let engine = core(dir.path(), calls.clone(), 2).await;
    let request = contract_request(
        "contract",
        vec![
            vec!["9007199254740993".into()],
            vec!["2".into()],
            vec!["3".into()],
        ],
    );
    let batch = engine.start_read_batch(request.clone()).await.unwrap();
    until_terminal(&engine, batch.operation.id).await;
    engine.wait_for_idle().await.unwrap();
    let done = engine.get_read_batch(batch.operation.id).await.unwrap();
    assert_eq!(done.operation.state, OperationState::Failed);
    let frozen_abi = done.operation.plan_snapshot["asset"]["abi"]
        .as_str()
        .unwrap();
    assert!(!frozen_abi.contains("write"));
    let dto = engine::interface::read_batch_dto(&done).unwrap();
    assert!(dto.rows.is_empty());
    assert_eq!(dto.decimals, None);
    let rows = dto.contract_rows.unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].row_index, 1);
    assert_eq!(rows[0].args, vec!["9007199254740993"]);
    assert_eq!(rows[0].value.as_deref(), Some("1250000"));
    assert_eq!(rows[1].state, "failed");
    assert_eq!(rows[1].error.as_ref().unwrap().code, "rpc_rejected");
    assert_eq!(rows[2].state, "succeeded");
    assert!(calls.peak.load(Ordering::SeqCst) <= 2);
    let mut changed = request.clone();
    if let ReadAsset::ContractCalls { rows, .. } = &mut changed.asset {
        rows.reverse();
    }
    assert_eq!(
        engine.start_read_batch(changed).await.err().unwrap().code,
        ErrorCode::RequestIdConflict
    );
    drop(engine);
    let reopened = core(dir.path(), calls.clone(), 2).await;
    assert_eq!(
        reopened
            .start_read_batch(request)
            .await
            .unwrap()
            .operation
            .id,
        batch.operation.id
    );
    assert_eq!(calls.reads.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn contract_batch_rejects_writes_invalid_arguments_and_bounds_before_claiming() {
    let dir = TempDir::new("read-batch-contract-invalid");
    let calls = Arc::new(Calls::default());
    let engine = core(dir.path(), calls.clone(), 2).await;
    let valid = contract_request("invalid-contract", vec![vec!["1".into()]]);
    let mut invalid = vec![];
    for rows in [
        vec![],
        vec![vec!["1".into()]; 51],
        vec![vec!["-1".into()]],
        vec![vec![]],
        vec![vec!["x".repeat(65537)]],
    ] {
        invalid.push(contract_request("invalid-contract", rows));
    }
    let mut write = valid.clone();
    if let ReadAsset::ContractCalls { function, .. } = &mut write.asset {
        *function = "write(uint256)".into();
    }
    invalid.push(write);
    let mut addresses = valid.clone();
    addresses.addresses.push(format!("0x{:040x}", 1));
    invalid.push(addresses);
    let mut ambiguous = valid.clone();
    if let ReadAsset::ContractCalls { function, .. } = &mut ambiguous.asset {
        *function = "read".into();
    }
    invalid.push(ambiguous);
    for input in invalid {
        assert!(engine.start_read_batch(input).await.is_err());
    }
    assert!(engine.list_operations(None, 100).await.unwrap().is_empty());
    assert_eq!(calls.reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn contract_batch_rejects_connection_credentials_in_public_arguments_before_persistence() {
    let dir = TempDir::new("read-batch-contract-secret");
    let calls = Arc::new(Calls::default());
    let engine = core(dir.path(), calls.clone(), 2).await;
    let secret = "CONNECTION_SECRET_42";
    let reference = engine
        .import_connection_credential(secret.into())
        .await
        .unwrap();
    for arg in [secret.to_owned(), format!("0x{}", hex::encode(secret))] {
        let mut input = contract_request("secret-conflict", vec![vec![arg]]);
        input.endpoint = "http://public.test/?apikey={credential}".into();
        input.credential_ref = Some(reference.clone());
        if let ReadAsset::ContractCalls { abi, function, .. } = &mut input.asset {
            *abi = r#"["function echo(string value) view returns (string)"]"#.into();
            *function = "echo(string)".into();
        }
        assert_eq!(
            engine.start_read_batch(input).await.err().unwrap().code,
            ErrorCode::InvalidRequest
        );
    }
    assert!(engine.list_operations(None, 100).await.unwrap().is_empty());
    assert_eq!(calls.reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn frozen_children_bound_parallelism_and_replay_never_reissues_reads() {
    let dir = TempDir::new("read-batch-concurrency");
    let calls = Arc::new(Calls {
        first_wave: Some(Arc::new(tokio::sync::Barrier::new(3))),
        ..Default::default()
    });
    let engine = core(dir.path(), calls.clone(), 3).await;
    let batch = engine
        .start_read_batch(request("batch", 10, 3, false))
        .await
        .unwrap();
    let replay = engine
        .start_read_batch(request("batch", 10, 3, false))
        .await
        .unwrap();
    assert_eq!(replay.operation.id, batch.operation.id);
    let rejected = engine
        .start_account_inspection(fake_request(
            "outside",
            success_scenario("0x1", "0x1", 0),
            RawMethod::ChainId,
        ))
        .await
        .unwrap();
    assert_eq!(rejected.state, OperationState::Failed);
    let mut changed = request("batch", 10, 3, false);
    changed.addresses.reverse();
    assert_eq!(
        engine.start_read_batch(changed).await.err().unwrap().code,
        ErrorCode::RequestIdConflict
    );
    until_terminal(&engine, batch.operation.id).await;
    engine.wait_for_idle().await.unwrap();
    let done = engine.get_read_batch(batch.operation.id).await.unwrap();
    assert_eq!(done.operation.state, OperationState::Succeeded);
    assert_eq!(calls.reads.load(Ordering::SeqCst), 10);
    assert_eq!(calls.peak.load(Ordering::SeqCst), 3);
    let dto = engine::interface::read_batch_dto(&done).unwrap();
    assert_eq!(
        dto.rows[0].display_value.as_deref(),
        Some("1.000000000000000001")
    );
    let child = &done.children[0];
    let mut separate = fake_request(
        &child.request_id,
        success_scenario("0x1", "0x1", 0),
        RawMethod::Balance {
            address: request("x", 1, 1, false).addresses.remove(0),
        },
    );
    separate.expected_network = Some("0x1".into());
    assert!(engine.start_account_inspection(separate).await.is_err());
    drop(engine);
    let reopened = core(dir.path(), calls.clone(), 3).await;
    assert_eq!(
        reopened
            .get_read_batch(batch.operation.id)
            .await
            .unwrap()
            .operation
            .state,
        OperationState::Succeeded
    );
    reopened
        .start_read_batch(request("batch", 10, 3, false))
        .await
        .unwrap();
    assert_eq!(calls.reads.load(Ordering::SeqCst), 10);
}

#[tokio::test]
async fn cancel_stops_queued_reads_and_preserves_decided_results_without_retry() {
    let dir = TempDir::new("read-batch-cancel");
    let calls = Arc::new(Calls::default());
    let engine = core(dir.path(), calls.clone(), 1).await;
    let batch = engine
        .start_read_batch(request("cancel", 10, 1, false))
        .await
        .unwrap();
    until(&engine, batch.children[0].id, |record| {
        record.state == OperationState::Succeeded
    })
    .await;
    engine.cancel(batch.operation.id).await.unwrap();
    until_terminal(&engine, batch.operation.id).await;
    engine.wait_for_idle().await.unwrap();
    let stopped = engine.get_read_batch(batch.operation.id).await.unwrap();
    assert_eq!(stopped.operation.state, OperationState::Cancelled);
    assert_eq!(stopped.children[0].state, OperationState::Succeeded);
    assert_eq!(
        stopped.children.last().unwrap().state,
        OperationState::Cancelled
    );
    assert!(calls.reads.load(Ordering::SeqCst) < 10);
    let before = calls.reads.load(Ordering::SeqCst);
    engine
        .start_read_batch(request("cancel", 10, 1, false))
        .await
        .unwrap();
    assert_eq!(calls.reads.load(Ordering::SeqCst), before);
}

#[tokio::test]
async fn metadata_is_recorded_and_missing_decimals_never_becomes_eighteen_or_a_zero_balance() {
    for decimals_fail in [false, true] {
        let dir = TempDir::new("read-batch-token");
        let calls = Arc::new(Calls {
            decimals_fail,
            ..Default::default()
        });
        let engine = core(dir.path(), calls, 4).await;
        let batch = engine
            .start_read_batch(request("token", 2, 4, true))
            .await
            .unwrap();
        until_terminal(&engine, batch.operation.id).await;
        engine.wait_for_idle().await.unwrap();
        let done = engine.get_read_batch(batch.operation.id).await.unwrap();
        let dto = engine::interface::read_batch_dto(&done).unwrap();
        assert_eq!(dto.children.len(), 4);
        assert_eq!(dto.symbol.as_deref(), Some("TOK"));
        assert_eq!(dto.rows[0].raw_value.as_deref(), Some("1250000"));
        if decimals_fail {
            assert_eq!(done.operation.state, OperationState::Failed);
            assert_eq!(dto.decimals, None);
            assert_eq!(dto.rows[0].display_value, None);
        } else {
            assert_eq!(done.operation.state, OperationState::Succeeded);
            assert_eq!(dto.decimals, Some(6));
            assert_eq!(dto.rows[0].display_value.as_deref(), Some("1.25"));
        }
    }
}

#[tokio::test]
async fn abi_decode_failure_and_wrong_network_are_terminal_child_failures() {
    for wrong_network in [false, true] {
        let dir = TempDir::new("read-batch-malformed");
        let calls = Arc::new(Calls {
            wrong_network,
            malformed_symbol: true,
            ..Default::default()
        });
        let engine = core(dir.path(), calls.clone(), 2).await;
        let batch = engine
            .start_read_batch(request("malformed", 1, 2, true))
            .await
            .unwrap();
        until_terminal(&engine, batch.operation.id).await;
        engine.wait_for_idle().await.unwrap();
        let done = engine.get_read_batch(batch.operation.id).await.unwrap();
        assert_eq!(done.operation.state, OperationState::Failed);
        assert_eq!(
            done.children[0].error.as_ref().unwrap().code,
            if wrong_network {
                ErrorCode::IdentityMismatch
            } else {
                ErrorCode::MalformedResponse
            }
        );
        if wrong_network {
            assert_eq!(calls.reads.load(Ordering::SeqCst), 0);
        }
    }
}

#[tokio::test]
async fn validation_and_capacity_failures_do_not_create_an_unbounded_execution_queue() {
    let dir = TempDir::new("read-batch-bounds");
    let calls = Arc::new(Calls::default());
    let engine = core(dir.path(), calls.clone(), 2).await;
    for (count, concurrency) in [(0, 1), (51, 1), (1, 0), (1, 9)] {
        assert!(
            engine
                .start_read_batch(request("invalid", count, concurrency, false))
                .await
                .is_err()
        );
    }
    assert!(engine.list_operations(None, 100).await.unwrap().is_empty());
    let first = engine
        .start_read_batch(request("first", 50, 2, false))
        .await
        .unwrap();
    let failed = engine
        .start_read_batch(request("capacity", 1, 1, false))
        .await
        .unwrap();
    assert_eq!(failed.operation.state, OperationState::Failed);
    assert_eq!(
        failed.operation.error.as_ref().unwrap().code,
        ErrorCode::Unsupported
    );
    assert!(
        failed
            .children
            .iter()
            .all(|child| child.state == OperationState::Cancelled)
    );
    engine.cancel(first.operation.id).await.unwrap();
    until_terminal(&engine, first.operation.id).await;
    engine.wait_for_idle().await.unwrap();
    assert!(calls.reads.load(Ordering::SeqCst) < 50);
}

#[tokio::test]
#[ignore = "subprocess crash fixture invoked by the recovery regression"]
async fn crash_read_batch_child() {
    let root = std::env::var("READ_BATCH_CRASH_DIRECTORY").unwrap();
    let calls = Arc::new(Calls {
        crash: true,
        ..Default::default()
    });
    let engine = core(std::path::Path::new(&root), calls, 1).await;
    engine
        .start_read_batch(request("crash", 3, 1, false))
        .await
        .unwrap();
    engine.wait_for_idle().await.unwrap();
    panic!("crash was not injected");
}

#[tokio::test]
async fn process_crash_restores_durable_children_as_interrupted_without_reexecution() {
    let dir = TempDir::new("read-batch-crash");
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "crash_read_batch_child",
            "--ignored",
            "--nocapture",
        ])
        .env("READ_BATCH_CRASH_DIRECTORY", dir.path())
        .status()
        .unwrap();
    assert!(result.success());
    let calls = Arc::new(Calls::default());
    let engine = core(dir.path(), calls.clone(), 1).await;
    let restored = engine
        .start_read_batch(request("crash", 3, 1, false))
        .await
        .unwrap();
    assert_eq!(restored.operation.state, OperationState::Interrupted);
    assert!(
        restored
            .children
            .iter()
            .all(|child| child.state == OperationState::Interrupted)
    );
    assert_eq!(calls.reads.load(Ordering::SeqCst), 0);
}
