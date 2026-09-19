//! Shared test harness: unique temp directories and engine construction
//! helpers. Tests never touch the repository tree or user data directories.
//!
//! Compiled once per test binary, so not every helper is used everywhere.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use foundation::adapters::credentials::SessionCredentialVault;
use foundation::adapters::factory::DefaultChainFactory;
use foundation::adapters::store::SqliteStore;
use foundation::domain::operation::{OperationId, OperationRecord, OperationState};
use foundation::domain::plan::{RawAdapterSpec, RawMethod, Scenario};
use foundation::engine::{Engine, EngineConfig, StartRequest};

static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> Self {
        let unique = format!(
            "foundation-{}-{}-{}",
            tag,
            std::process::id(),
            DIR_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&path).expect("temp directory creation");
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Fast-timeout config: engine timeouts fire at 200ms of (possibly paused)
/// virtual time; cancel grace at 80ms keeps "late result wins" scenarios
/// inside the window while hanging reads still end Cancelled.
pub fn fast_config() -> EngineConfig {
    EngineConfig {
        read_timeout: Duration::from_millis(200),
        cancel_grace: Duration::from_millis(80),
        ..EngineConfig::prototype()
    }
}

pub fn config_with(large_result_bytes: u64, read_timeout: Duration) -> EngineConfig {
    EngineConfig {
        read_timeout,
        cancel_grace: read_timeout.min(Duration::from_millis(500)),
        large_result_bytes,
        ..EngineConfig::prototype()
    }
}

pub async fn open_store(root: &Path) -> Arc<SqliteStore> {
    Arc::new(SqliteStore::open(root).expect("store opens"))
}

pub async fn open_engine(store: Arc<SqliteStore>, config: EngineConfig) -> Arc<Engine> {
    Engine::open(
        store,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(128, 16 * 1024)),
        config,
    )
    .await
    .expect("engine opens")
}

pub fn fake_request(request_id: &str, scenario: Scenario, method: RawMethod) -> StartRequest {
    StartRequest {
        request_id: request_id.to_string(),
        adapter: RawAdapterSpec::Fake { scenario },
        method,
        expected_network: None,
        source_operation_id: None,
    }
}

pub fn success_scenario(chain_id: &str, value_hex: &str, delay_ms: u64) -> Scenario {
    Scenario::Success {
        delay_ms,
        value_hex: value_hex.to_string(),
        chain_id: chain_id.to_string(),
    }
}

/// Wait until the record satisfies `predicate`; panics after a bounded
/// number of polls so failures cannot hang.
pub async fn until<F>(engine: &Engine, op: OperationId, predicate: F) -> OperationRecord
where
    F: Fn(&OperationRecord) -> bool,
{
    // Real-time budget (paused-clock tests finish in milliseconds anyway;
    // live-network tests need a generous window).
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        if let Some(record) = engine
            .get_operation(op)
            .await
            .expect("get_operation")
            .filter(&predicate)
        {
            return record;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("operation {op:?} never satisfied the awaited condition");
}

pub async fn until_terminal(engine: &Engine, op: OperationId) -> OperationRecord {
    until(engine, op, |record| record.state.is_terminal()).await
}

pub async fn until_state(
    engine: &Engine,
    op: OperationId,
    state: OperationState,
) -> OperationRecord {
    until(engine, op, |record| record.state == state).await
}
