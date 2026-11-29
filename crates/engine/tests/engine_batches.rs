//! Public batch contracts: atomic records, independent writes and no automatic continuation.
mod common;
use async_trait::async_trait;
use common::*;
use engine::adapters::{credentials::SessionCredentialVault, factory::DefaultChainFactory};
use engine::domain::{
    batch::{BatchRecord, PrepareBatchRequest},
    error::{ErrorCode, StructuredError},
    operation::{OperationId, OperationState},
    write::{ExecuteWriteRequest, SessionIdentity, TransactionFees, TransactionPlan, WriteIntent},
};
use engine::engine::Engine;
use engine::ports::transactions::{SignedTransaction, TransactionPort, WriteConnection};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, AtomicUsize, Ordering},
};
use std::time::Duration;
use tokio::sync::Notify;

#[derive(Default)]
struct Transactions {
    pending: AtomicU64,
    sent: Mutex<Vec<u64>>,
    quotes: AtomicUsize,
    receipt: AtomicUsize,
    lost_at: Option<u64>,
    wait_at: Option<u64>,
    entered: Notify,
    release: Notify,
    crash: Option<String>,
}
#[async_trait]
impl TransactionPort for Transactions {
    async fn import_identity(&self, _: String) -> Result<SessionIdentity, StructuredError> {
        self.identity("opaque-batch-session").await
    }
    async fn revoke_identity(&self, _: &str) -> Result<(), StructuredError> {
        Ok(())
    }
    async fn identity(&self, reference: &str) -> Result<SessionIdentity, StructuredError> {
        Ok(SessionIdentity {
            reference: reference.into(),
            address: format!("0x{}", "1".repeat(40)),
        })
    }
    async fn prepare(
        &self,
        _: &WriteConnection,
        identity: &SessionIdentity,
        _: &str,
        intent: &WriteIntent,
    ) -> Result<TransactionPlan, StructuredError> {
        self.quotes.fetch_add(1, Ordering::SeqCst);
        let WriteIntent::Transfer { to, .. } = intent else {
            return Err(StructuredError::new(
                ErrorCode::Unsupported,
                "fake supports native transfers",
            ));
        };
        Ok(TransactionPlan {
            envelope: None,
            chain_id: 1,
            from: identity.address.clone(),
            to: to.clone(),
            value: "1".into(),
            input: "0x".into(),
            nonce: self.pending.load(Ordering::SeqCst),
            gas_limit: 21000,
            fees: TransactionFees::Legacy {
                gas_price: "2".into(),
            },
            revocation: None,
            nonce_policy: Default::default(),
            replacement: None,
        })
    }
    async fn validate_batch(
        &self,
        connection: &WriteConnection,
        plans: &[TransactionPlan],
        _: &[WriteIntent],
    ) -> Result<(), StructuredError> {
        self.validate(connection, &plans[0]).await
    }
    async fn validate(
        &self,
        _: &WriteConnection,
        plan: &TransactionPlan,
    ) -> Result<(), StructuredError> {
        if plan.nonce != self.pending.load(Ordering::SeqCst) {
            return Err(StructuredError::new(
                ErrorCode::InvalidRequest,
                "nonce changed",
            ));
        }
        Ok(())
    }
    async fn sign(
        &self,
        _: &str,
        plan: &TransactionPlan,
    ) -> Result<SignedTransaction, StructuredError> {
        if plan.nonce == 1 && self.crash.as_deref() == Some("before_second_intent") {
            std::process::exit(0);
        }
        if self.wait_at == Some(plan.nonce) {
            self.entered.notify_one();
            self.release.notified().await;
        }
        Ok(SignedTransaction {
            hash: format!("0x{:064x}", plan.nonce + 1),
            raw: vec![plan.nonce as u8],
        })
    }
    async fn broadcast(
        &self,
        _: &WriteConnection,
        signed: &SignedTransaction,
    ) -> Result<(), StructuredError> {
        let nonce = signed.raw[0] as u64;
        if nonce == 1 && self.crash.as_deref() == Some("after_second_intent") {
            std::process::exit(0);
        }
        self.sent.lock().unwrap().push(nonce);
        self.pending.fetch_add(1, Ordering::SeqCst);
        if self.lost_at == Some(nonce) {
            return Err(StructuredError::new(ErrorCode::Transport, "lost response"));
        }
        Ok(())
    }
    async fn receipt(
        &self,
        _: &WriteConnection,
        plan: &TransactionPlan,
        _: &str,
    ) -> Result<Option<bool>, StructuredError> {
        match self.receipt.load(Ordering::SeqCst) {
            0 => Ok(None),
            2 if plan.nonce == 0 => Ok(Some(false)),
            _ => Ok(Some(true)),
        }
    }
}
async fn core(dir: &std::path::Path, port: Arc<Transactions>) -> Arc<Engine> {
    Engine::open_with_transactions(
        open_store(dir).await,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(4, 128)),
        Some(port),
        config_with(4096, Duration::from_secs(2)),
    )
    .await
    .unwrap()
}
fn request(id: &str) -> PrepareBatchRequest {
    PrepareBatchRequest {
        request_id: id.into(),
        endpoint: "http://public.test".into(),
        credential_ref: None,
        identity_ref: "opaque-batch-session".into(),
        expected_network: "0x1".into(),
        intents: (0..3)
            .map(|index| WriteIntent::Transfer {
                to: format!("0x{:040x}", index + 2),
                amount: "1".into(),
            })
            .collect(),
    }
}
fn authorization(batch: &BatchRecord) -> ExecuteWriteRequest {
    ExecuteWriteRequest {
        operation_id: batch.operation.id.0,
        plan_digest: batch.operation.plan_digest.clone(),
        confirmed: true,
    }
}
async fn settled(engine: &Engine, id: OperationId) -> BatchRecord {
    until(engine, id, |record| {
        !matches!(
            record.state,
            OperationState::Prepared | OperationState::Running | OperationState::CancelRequested
        )
    })
    .await;
    engine.wait_for_idle().await.unwrap();
    engine.get_write_batch(id).await.unwrap()
}

#[tokio::test]
async fn freezes_children_and_authorizes_only_the_parent_then_requires_receipts() {
    let dir = TempDir::new("batch-authorization");
    let port = Arc::new(Transactions::default());
    let engine = core(dir.path(), port.clone()).await;
    let batch = engine.prepare_write_batch(request("batch")).await.unwrap();
    assert_eq!(
        batch
            .children
            .iter()
            .map(|child| child.plan_snapshot["transaction"]["nonce"]
                .as_str()
                .unwrap())
            .collect::<Vec<_>>(),
        vec!["0", "1", "2"]
    );
    assert_eq!(
        engine
            .prepare_write_batch(request("batch"))
            .await
            .unwrap()
            .operation
            .id,
        batch.operation.id
    );
    assert_eq!(port.quotes.load(Ordering::SeqCst), 3);
    let mut changed = request("batch");
    changed.intents.reverse();
    assert_eq!(
        engine
            .prepare_write_batch(changed)
            .await
            .err()
            .unwrap()
            .code,
        ErrorCode::RequestIdConflict
    );
    let child = &batch.children[0];
    assert!(
        engine
            .execute_write(ExecuteWriteRequest {
                operation_id: child.id.0,
                plan_digest: child.plan_digest.clone(),
                confirmed: true
            })
            .await
            .is_err()
    );
    let mut wrong = authorization(&batch);
    wrong.plan_digest = "changed".into();
    assert!(engine.execute_write_batch(wrong).await.is_err());
    let mut unconfirmed = authorization(&batch);
    unconfirmed.confirmed = false;
    assert!(engine.execute_write_batch(unconfirmed).await.is_err());
    engine
        .execute_write_batch(authorization(&batch))
        .await
        .unwrap();
    engine
        .execute_write_batch(authorization(&batch))
        .await
        .unwrap();
    let pending = settled(&engine, batch.operation.id).await;
    assert_eq!(pending.operation.state, OperationState::Submitted);
    assert!(
        pending
            .children
            .iter()
            .all(|child| child.state == OperationState::Submitted)
    );
    assert_eq!(*port.sent.lock().unwrap(), vec![0, 1, 2]);
    assert_eq!(
        engine
            .reconcile_write_batch(batch.operation.id, None)
            .await
            .unwrap()
            .operation
            .state,
        OperationState::Submitted
    );
    port.receipt.store(1, Ordering::SeqCst);
    let done = engine
        .reconcile_write_batch(batch.operation.id, None)
        .await
        .unwrap();
    assert_eq!(done.operation.state, OperationState::Succeeded);
    assert!(
        done.children
            .iter()
            .all(|child| child.state == OperationState::Succeeded)
    );
    engine
        .execute_write_batch(authorization(&batch))
        .await
        .unwrap();
    assert_eq!(port.sent.lock().unwrap().len(), 3);
    for child in done.children {
        let trace = engine
            .trace_page(child.id, None, 100)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            trace
                .entries
                .iter()
                .filter(|entry| entry.kind == engine::domain::trace::TraceKind::BroadcastIntent)
                .count(),
            1
        );
    }
}

#[tokio::test]
async fn a_lost_response_stops_later_children_and_receipt_reconciliation_never_rebroadcasts() {
    let dir = TempDir::new("batch-loss");
    let port = Arc::new(Transactions {
        lost_at: Some(0),
        ..Default::default()
    });
    let engine = core(dir.path(), port.clone()).await;
    let batch = engine.prepare_write_batch(request("lost")).await.unwrap();
    engine
        .execute_write_batch(authorization(&batch))
        .await
        .unwrap();
    let pending = settled(&engine, batch.operation.id).await;
    assert_eq!(pending.operation.state, OperationState::Indeterminate);
    assert_eq!(pending.children[0].state, OperationState::Indeterminate);
    assert!(
        pending.children[1..]
            .iter()
            .all(|child| child.state == OperationState::Cancelled)
    );
    port.receipt.store(1, Ordering::SeqCst);
    let done = engine
        .reconcile_write_batch(batch.operation.id, None)
        .await
        .unwrap();
    assert_eq!(done.children[0].state, OperationState::Succeeded);
    assert_eq!(done.operation.state, OperationState::Failed);
    engine
        .execute_write_batch(authorization(&batch))
        .await
        .unwrap();
    assert_eq!(*port.sent.lock().unwrap(), vec![0]);
}

#[tokio::test]
async fn cancellation_preserves_submitted_children_and_stops_a_child_before_its_intent() {
    let dir = TempDir::new("batch-cancel");
    let port = Arc::new(Transactions {
        wait_at: Some(1),
        ..Default::default()
    });
    let engine = core(dir.path(), port.clone()).await;
    let batch = engine.prepare_write_batch(request("cancel")).await.unwrap();
    engine
        .execute_write_batch(authorization(&batch))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), port.entered.notified())
        .await
        .unwrap();
    engine.cancel(batch.operation.id).await.unwrap();
    port.release.notify_one();
    let stopped = settled(&engine, batch.operation.id).await;
    assert_eq!(stopped.operation.state, OperationState::Cancelled);
    assert_eq!(stopped.children[0].state, OperationState::Submitted);
    assert!(
        stopped.children[1..]
            .iter()
            .all(|child| child.state == OperationState::Cancelled)
    );
    port.receipt.store(1, Ordering::SeqCst);
    let reconciled = engine
        .reconcile_write_batch(batch.operation.id, None)
        .await
        .unwrap();
    assert_eq!(reconciled.operation.state, OperationState::Cancelled);
    assert_eq!(reconciled.children[0].state, OperationState::Succeeded);
    assert_eq!(*port.sent.lock().unwrap(), vec![0]);
}

#[tokio::test]
async fn prepared_cancel_capacity_scope_and_child_corruption_cannot_submit() {
    let dir = TempDir::new("batch-bounds");
    let port = Arc::new(Transactions::default());
    let engine = core(dir.path(), port.clone()).await;
    for size in [0, 51] {
        let mut input = request("oversize");
        input.intents.resize(
            size,
            WriteIntent::Transfer {
                to: "recipient".into(),
                amount: "1".into(),
            },
        );
        assert!(engine.prepare_write_batch(input).await.is_err());
    }
    let mut mixed = request("mixed");
    mixed.intents[1] = WriteIntent::TokenTransfer {
        token: "token".into(),
        to: "recipient".into(),
        amount: "1".into(),
    };
    assert!(engine.prepare_write_batch(mixed).await.is_err());
    assert_eq!(port.quotes.load(Ordering::SeqCst), 0);
    let batch = engine
        .prepare_write_batch(request("cancel-before"))
        .await
        .unwrap();
    engine.cancel(batch.operation.id).await.unwrap();
    assert!(
        engine
            .get_write_batch(batch.operation.id)
            .await
            .unwrap()
            .children
            .iter()
            .all(|child| child.state == OperationState::Cancelled)
    );
    engine
        .execute_write_batch(authorization(&batch))
        .await
        .unwrap();
    let corrupt = engine
        .prepare_write_batch(request("corrupt"))
        .await
        .unwrap();
    engine.wait_for_idle().await.unwrap();
    drop(engine);
    let conn = rusqlite::Connection::open(dir.path().join("records.db")).unwrap();
    conn.execute(
        "UPDATE operation SET plan_snapshot = '{}' WHERE id = ?1",
        [corrupt.children[0].id.0],
    )
    .unwrap();
    drop(conn);
    let engine = core(dir.path(), port.clone()).await;
    assert!(
        engine
            .execute_write_batch(authorization(&corrupt))
            .await
            .is_err()
    );
    assert!(port.sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn child_claim_conflict_rolls_back_the_entire_parent_and_child_transaction() {
    use engine::domain::operation::{AdapterKind, EffectClass};
    use engine::ports::records::{ClaimRequest, RecordsPort};
    let dir = TempDir::new("batch-atomic");
    let store = open_store(dir.path()).await;
    store
        .claim_and_create(ClaimRequest {
            now_ms: 1,
            request_id: "bk-batch:3:0".into(),
            plan_digest: "existing".into(),
            plan_snapshot: serde_json::json!({}),
            adapter_kind: AdapterKind::Fake,
            effect_class: EffectClass::Read,
            source_operation_id: None,
            first_entries: vec![],
        })
        .await
        .unwrap();
    drop(store);
    let port = Arc::new(Transactions::default());
    let engine = core(dir.path(), port.clone()).await;
    assert!(engine.prepare_write_batch(request("atomic")).await.is_err());
    let records = engine.list_operations(None, 100).await.unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(
        records[0].effect_class,
        engine::domain::operation::EffectClass::Read
    );
    assert_eq!(records[0].state, OperationState::Failed);
    assert_eq!(records[1].request_id, "bk-batch:3:0");
    assert!(port.sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn reverted_child_is_an_independent_failure_and_parent_never_reports_full_success() {
    let dir = TempDir::new("batch-revert");
    let port = Arc::new(Transactions::default());
    let engine = core(dir.path(), port.clone()).await;
    let batch = engine.prepare_write_batch(request("revert")).await.unwrap();
    engine
        .execute_write_batch(authorization(&batch))
        .await
        .unwrap();
    settled(&engine, batch.operation.id).await;
    port.receipt.store(2, Ordering::SeqCst);
    let done = engine
        .reconcile_write_batch(batch.operation.id, None)
        .await
        .unwrap();
    assert_eq!(done.operation.state, OperationState::Failed);
    assert_eq!(done.children[0].state, OperationState::Failed);
    assert_eq!(done.children[1].state, OperationState::Succeeded);
}

#[tokio::test]
#[ignore = "subprocess crash fixture invoked by the parent regression"]
async fn crash_batch_child() {
    let root = std::env::var("BATCH_CRASH_DIRECTORY").unwrap();
    let port = Arc::new(Transactions {
        crash: Some(std::env::var("BATCH_CRASH_STAGE").unwrap()),
        ..Default::default()
    });
    let engine = core(std::path::Path::new(&root), port).await;
    let batch = engine.prepare_write_batch(request("crash")).await.unwrap();
    engine
        .execute_write_batch(authorization(&batch))
        .await
        .unwrap();
    engine.wait_for_idle().await.unwrap();
    panic!("crash was not injected");
}

#[tokio::test]
async fn crashes_between_children_restore_stopped_work_and_reconcile_known_hashes_only() {
    for stage in ["before_second_intent", "after_second_intent"] {
        let dir = TempDir::new(stage);
        let outcome = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash_batch_child", "--ignored", "--nocapture"])
            .env("BATCH_CRASH_DIRECTORY", dir.path())
            .env("BATCH_CRASH_STAGE", stage)
            .status()
            .unwrap();
        assert!(outcome.success());
        let port = Arc::new(Transactions::default());
        let engine = core(dir.path(), port.clone()).await;
        let parent = engine
            .list_operations(None, 100)
            .await
            .unwrap()
            .into_iter()
            .find(|record| record.plan_snapshot["kind"] == "evm_write_batch")
            .unwrap();
        let restored = engine.get_write_batch(parent.id).await.unwrap();
        assert_eq!(parent.state, OperationState::Interrupted);
        assert_eq!(restored.children[0].state, OperationState::Indeterminate);
        assert_eq!(
            restored.children[1].state,
            if stage == "before_second_intent" {
                OperationState::Interrupted
            } else {
                OperationState::Indeterminate
            }
        );
        assert_eq!(restored.children[2].state, OperationState::Interrupted);
        engine
            .execute_write_batch(authorization(&restored))
            .await
            .unwrap();
        assert!(port.sent.lock().unwrap().is_empty());
        port.receipt.store(1, Ordering::SeqCst);
        let checked = engine.reconcile_write_batch(parent.id, None).await.unwrap();
        assert_eq!(checked.operation.state, OperationState::Interrupted);
        assert_eq!(checked.children[0].state, OperationState::Succeeded);
        assert!(port.sent.lock().unwrap().is_empty());
    }
}
