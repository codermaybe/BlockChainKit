//! Public write lifecycle regressions: no network and no real signing identities.
mod common;
use common::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use engine::adapters::credentials::SessionCredentialVault;
use engine::adapters::factory::DefaultChainFactory;
use engine::domain::delegation::{DelegationBlock, DelegationObservation, DelegationState};
use engine::domain::error::{ErrorCode, StructuredError};
use engine::domain::operation::{OperationState, Transition, advance, advance_write};
use engine::domain::plan::Address;
use engine::domain::write::{
    DelegationRevocation, ExecuteWriteRequest, PrepareWriteRequest, RevocationCheck,
    RevocationGasBasis, RevocationOutcome, SessionIdentity, TransactionFees, TransactionPlan,
    TransactionReceipt, WriteIntent,
};
use engine::engine::Engine;
use engine::ports::transactions::{SignedTransaction, TransactionPort, WriteConnection};

struct ReceiptPause {
    entered: tokio::sync::oneshot::Sender<()>,
    release: tokio::sync::oneshot::Receiver<()>,
}

#[derive(Default)]
struct FakeTransactions {
    broadcasts: AtomicUsize,
    quotes: AtomicUsize,
    quote_fail: bool,
    quote_hang: bool,
    quote_crash: bool,
    quote_barrier: Option<Arc<tokio::sync::Barrier>>,
    lost_response: bool,
    receipt: AtomicUsize,
    pending: AtomicUsize,
    revocation_state: AtomicUsize,
    signs: AtomicUsize,
    receipt_hashes: std::sync::Mutex<Vec<String>>,
    receipt_pause: std::sync::Mutex<Option<ReceiptPause>>,
    receipt_fail: bool,
    crash: Option<String>,
}

#[async_trait]
impl TransactionPort for FakeTransactions {
    async fn validate_batch(
        &self,
        _connection: &WriteConnection,
        _plans: &[TransactionPlan],
        _intents: &[WriteIntent],
    ) -> Result<(), StructuredError> {
        Ok(())
    }
    async fn import_identity(&self, _secret: String) -> Result<SessionIdentity, StructuredError> {
        self.identity("test-session").await
    }
    async fn revoke_identity(&self, _reference: &str) -> Result<(), StructuredError> {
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
        connection: &WriteConnection,
        identity: &SessionIdentity,
        _network: &str,
        intent: &WriteIntent,
    ) -> Result<TransactionPlan, StructuredError> {
        self.quotes.fetch_add(1, Ordering::SeqCst);
        if let Some(sink) = &connection.evidence {
            sink.record(engine::ports::transactions::TransactionEvidence::Request {
                method: "eth_estimateGas",
                params: serde_json::json!([]),
            })
            .await?;
        }
        if let Some(barrier) = &self.quote_barrier {
            barrier.wait().await;
        }
        if self.quote_crash {
            std::process::exit(0);
        }
        if self.quote_hang {
            std::future::pending::<()>().await;
        }
        if self.quote_fail {
            if let Some(sink) = &connection.evidence {
                sink.record(engine::ports::transactions::TransactionEvidence::Failure {
                    method: "eth_estimateGas",
                    elapsed_ms: 1,
                    error: engine::ports::chain::ChainCallError::Rpc {
                        code: -32000,
                        message: "execution reverted".into(),
                        data: Some(serde_json::json!("0xdeadbeef")),
                        raw: Some(
                            serde_json::json!({"error":{"code":-32000,"data":"0xdeadbeef"}})
                                .to_string(),
                        ),
                    },
                })
                .await?;
            }
            return Err(
                StructuredError::new(ErrorCode::RpcRejected, "estimate reverted")
                    .with_detail(serde_json::json!({"code":-32000,"data":"0xdeadbeef"}))
                    .with_source("rpc_adapter", "json-rpc error code -32000"),
            );
        }
        let nonce = self.pending.load(Ordering::SeqCst) as u64;
        let (to, revocation) = match intent {
            WriteIntent::Transfer { to, .. } => (to.clone(), None),
            WriteIntent::RevokeDelegation {
                account,
                expected_delegate,
            } => (
                account.clone(),
                Some(DelegationRevocation {
                    previous_delegate: expected_delegate.clone(),
                    authorization_nonce: nonce + 1,
                    gas_basis: RevocationGasBasis::Eip7702IntrinsicOnly,
                }),
            ),
            _ => {
                return Err(StructuredError::new(
                    ErrorCode::Unsupported,
                    "fake only supports transfer and revocation",
                ));
            }
        };
        Ok(TransactionPlan {
            envelope: None,
            chain_id: 1,
            from: identity.address.clone(),
            to,
            value: if revocation.is_some() { "0" } else { "1" }.into(),
            input: "0x".into(),
            nonce,
            gas_limit: if revocation.is_some() { 46000 } else { 21000 },
            fees: TransactionFees::Eip1559 {
                max_fee_per_gas: "2000000000".into(),
                max_priority_fee_per_gas: "1000000000".into(),
            },
            revocation,
            nonce_policy: Default::default(),
            replacement: None,
        })
    }
    async fn validate(
        &self,
        _connection: &WriteConnection,
        _plan: &TransactionPlan,
    ) -> Result<(), StructuredError> {
        Ok(())
    }
    async fn sign(
        &self,
        _reference: &str,
        _plan: &TransactionPlan,
    ) -> Result<SignedTransaction, StructuredError> {
        self.signs.fetch_add(1, Ordering::SeqCst);
        if self.crash.as_deref() == Some("before_intent") {
            std::process::exit(0);
        }
        Ok(SignedTransaction {
            hash: format!("0x{}", "a".repeat(64)),
            raw: vec![2, 1],
        })
    }
    async fn broadcast(
        &self,
        _connection: &WriteConnection,
        _signed: &SignedTransaction,
    ) -> Result<(), StructuredError> {
        self.broadcasts.fetch_add(1, Ordering::SeqCst);
        if self.crash.as_deref() == Some("after_intent") {
            std::process::exit(0);
        }
        if self.lost_response {
            Err(StructuredError::new(ErrorCode::Transport, "response lost"))
        } else {
            Ok(())
        }
    }
    async fn receipt(
        &self,
        _connection: &WriteConnection,
        _plan: &TransactionPlan,
        _hash: &str,
    ) -> Result<Option<bool>, StructuredError> {
        Ok(match self.receipt.load(Ordering::SeqCst) {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        })
    }
    async fn receipt_details(
        &self,
        connection: &WriteConnection,
        plan: &TransactionPlan,
        hash: &str,
    ) -> Result<Option<TransactionReceipt>, StructuredError> {
        self.receipt_hashes.lock().unwrap().push(hash.into());
        let pause = self.receipt_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            let _ = pause.entered.send(());
            let _ = pause.release.await;
        }
        if self.receipt_fail {
            return Err(
                StructuredError::new(ErrorCode::Transport, "receipt transport failed")
                    .with_source("rpc_adapter", "connection closed"),
            );
        }
        let Some(execution_success) = self.receipt(connection, plan, hash).await? else {
            return Ok(None);
        };
        let revocation = if plan.revocation.is_some() {
            let mode = self.revocation_state.load(Ordering::SeqCst);
            let block = DelegationBlock {
                number: "0x2a".into(),
                hash: format!("0x{}", "b".repeat(64)),
            };
            Some(RevocationCheck {
                transaction_hash: hash.into(),
                receipt_block_number: block.number.clone(),
                receipt_block_hash: block.hash.clone(),
                delegation: match mode {
                    1 | 2 => Some(DelegationObservation {
                        account: Address::parse(&plan.from).unwrap(),
                        block,
                        state: if mode == 1 {
                            DelegationState::Empty
                        } else {
                            DelegationState::Delegated {
                                delegate: Address::parse(&format!("0x{}", "3".repeat(40))).unwrap(),
                            }
                        },
                    }),
                    _ => None,
                },
                verification_error: if mode == 0 {
                    Some(StructuredError::new(
                        ErrorCode::Transport,
                        "post-state unavailable",
                    ))
                } else {
                    None
                },
            })
        } else {
            None
        };
        Ok(Some(TransactionReceipt {
            execution_success,
            revocation,
        }))
    }
}

async fn engine_at(dir: &TempDir, port: Arc<FakeTransactions>) -> Arc<Engine> {
    Engine::open_with_transactions(
        open_store(dir.path()).await,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(8, 1024)),
        Some(port),
        fast_config(),
    )
    .await
    .unwrap()
}

fn request(id: &str) -> PrepareWriteRequest {
    PrepareWriteRequest {
        request_id: id.into(),
        endpoint: "http://rpc.test".into(),
        credential_ref: None,
        identity_ref: "test-session".into(),
        expected_network: "0x1".into(),
        intent: WriteIntent::Transfer {
            to: format!("0x{}", "2".repeat(40)),
            amount: "1".into(),
        },
    }
}

fn authorization(record: &engine::domain::operation::OperationRecord) -> ExecuteWriteRequest {
    ExecuteWriteRequest {
        operation_id: record.id.0,
        plan_digest: record.plan_digest.clone(),
        confirmed: true,
    }
}

fn revoke_request(id: &str) -> PrepareWriteRequest {
    let mut request = request(id);
    request.intent = WriteIntent::RevokeDelegation {
        account: format!("0x{}", "1".repeat(40)),
        expected_delegate: format!("0x{}", "3".repeat(40)),
    };
    request
}

#[tokio::test]
async fn replacement_rejects_revocation_and_batch_children_before_protocol_preparation() {
    use engine::domain::write::ReplacementAction;
    for batch in [false, true] {
        let dir = TempDir::new("replacement-ineligible-source");
        let port = Arc::new(FakeTransactions::default());
        let engine = engine_at(&dir, port.clone()).await;
        let source = if batch {
            let request = request("batch");
            let batch = engine
                .prepare_write_batch(engine::domain::batch::PrepareBatchRequest {
                    request_id: request.request_id,
                    endpoint: request.endpoint,
                    credential_ref: None,
                    identity_ref: request.identity_ref,
                    expected_network: request.expected_network,
                    intents: vec![request.intent],
                })
                .await
                .unwrap();
            engine
                .execute_write_batch(authorization(&batch.operation))
                .await
                .unwrap();
            until_state(&engine, batch.operation.id, OperationState::Submitted).await;
            batch.children[0].id
        } else {
            let record = engine
                .prepare_write(revoke_request("revocation"))
                .await
                .unwrap();
            engine.execute_write(authorization(&record)).await.unwrap();
            until_state(&engine, record.id, OperationState::Submitted).await;
            record.id
        };
        engine.wait_for_idle().await.unwrap();
        let mut replace = request("replacement");
        replace.intent = WriteIntent::ReplaceTransaction {
            source_operation_id: source.0,
            action: ReplacementAction::SpeedUp,
            fee_increase_percent: "20".into(),
        };
        let error = engine.prepare_write(replace).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidRequest);
        assert_eq!(port.broadcasts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn revocation_needs_authorization_and_claims_both_nonces_before_its_only_broadcast() {
    let dir = TempDir::new("revocation-double-nonce");
    let port = Arc::new(FakeTransactions::default());
    let engine = engine_at(&dir, port.clone()).await;
    let prepared = engine
        .prepare_write(revoke_request("revoke"))
        .await
        .unwrap();
    assert_eq!(port.signs.load(Ordering::SeqCst), 0);
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 0);
    let mut denied = authorization(&prepared);
    denied.confirmed = false;
    assert!(engine.execute_write(denied).await.is_err());
    assert_eq!(port.signs.load(Ordering::SeqCst), 0);
    engine
        .execute_write(authorization(&prepared))
        .await
        .unwrap();
    until_state(&engine, prepared.id, OperationState::Submitted).await;
    for nonce in [0, 1] {
        port.pending.store(nonce, Ordering::SeqCst);
        let conflict = engine
            .prepare_write(request(&format!("conflict-{nonce}")))
            .await
            .unwrap();
        engine
            .execute_write(authorization(&conflict))
            .await
            .unwrap();
        let failed = until_terminal(&engine, conflict.id).await;
        assert_eq!(failed.error.unwrap().code, ErrorCode::NonceConflict);
    }
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 1);
    engine
        .execute_write(authorization(&prepared))
        .await
        .unwrap();
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 1);
    engine.wait_for_idle().await.unwrap();
}

#[tokio::test]
async fn failed_second_nonce_claim_rolls_back_the_first_claim() {
    let dir = TempDir::new("revocation-claim-rollback");
    let port = Arc::new(FakeTransactions::default());
    let engine = engine_at(&dir, port.clone()).await;
    port.pending.store(1, Ordering::SeqCst);
    let occupied = engine.prepare_write(request("occupy-one")).await.unwrap();
    engine
        .execute_write(authorization(&occupied))
        .await
        .unwrap();
    until_state(&engine, occupied.id, OperationState::Submitted).await;
    port.pending.store(0, Ordering::SeqCst);
    let revocation = engine
        .prepare_write(revoke_request("conflict-second"))
        .await
        .unwrap();
    engine
        .execute_write(authorization(&revocation))
        .await
        .unwrap();
    let failed = until_terminal(&engine, revocation.id).await;
    assert_eq!(failed.error.unwrap().code, ErrorCode::NonceConflict);
    let zero = engine
        .prepare_write(request("zero-still-free"))
        .await
        .unwrap();
    engine.execute_write(authorization(&zero)).await.unwrap();
    until_state(&engine, zero.id, OperationState::Submitted).await;
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 2);
    engine.wait_for_idle().await.unwrap();
}

#[tokio::test]
async fn revocation_success_requires_empty_post_state_independently_of_receipt_execution() {
    for execution in [1, 2] {
        for state in [1, 2] {
            let dir = TempDir::new("revocation-outcome");
            let port = Arc::new(FakeTransactions::default());
            let engine = engine_at(&dir, port.clone()).await;
            let prepared = engine
                .prepare_write(revoke_request("revoke-result"))
                .await
                .unwrap();
            engine
                .execute_write(authorization(&prepared))
                .await
                .unwrap();
            until_state(&engine, prepared.id, OperationState::Submitted).await;
            port.receipt.store(execution, Ordering::SeqCst);
            port.revocation_state.store(state, Ordering::SeqCst);
            let outcome = engine.reconcile_write(prepared.id, None).await.unwrap();
            assert_eq!(
                outcome.state,
                if state == 1 {
                    OperationState::Succeeded
                } else {
                    OperationState::Failed
                }
            );
            let result: RevocationOutcome =
                serde_json::from_str(&outcome.result.unwrap().value).unwrap();
            assert_eq!(result.execution_success, execution == 2);
            assert!(result.delegation.is_some());
            engine
                .execute_write(authorization(&prepared))
                .await
                .unwrap();
            assert_eq!(port.broadcasts.load(Ordering::SeqCst), 1);
            engine.wait_for_idle().await.unwrap();
        }
    }
}

#[tokio::test]
async fn partial_revocation_receipts_survive_restart_and_reconcile_without_signing_or_rebroadcasting()
 {
    for lost in [false, true] {
        let dir = TempDir::new("revocation-partial");
        let port = Arc::new(FakeTransactions {
            lost_response: lost,
            ..Default::default()
        });
        let engine = engine_at(&dir, port.clone()).await;
        let prepared = engine
            .prepare_write(revoke_request("partial"))
            .await
            .unwrap();
        engine
            .execute_write(authorization(&prepared))
            .await
            .unwrap();
        let pending_state = if lost {
            OperationState::Indeterminate
        } else {
            OperationState::Submitted
        };
        until_state(&engine, prepared.id, pending_state).await;
        port.receipt.store(2, Ordering::SeqCst);
        let partial = engine.reconcile_write(prepared.id, None).await.unwrap();
        assert_eq!(partial.state, pending_state);
        assert!(partial.error.is_none());
        let result: RevocationOutcome =
            serde_json::from_str(&partial.result.as_ref().unwrap().value).unwrap();
        assert!(result.verification_error.is_some());
        assert!(result.delegation.is_none());
        let hash = result.transaction_hash;
        engine.wait_for_idle().await.unwrap();
        drop(engine);
        let restored = engine_at(&dir, port.clone()).await;
        let recovered = restored.get_operation(prepared.id).await.unwrap().unwrap();
        assert_eq!(recovered.state, OperationState::Indeterminate);
        assert_eq!(recovered.result, partial.result);
        assert_eq!(recovered.plan_digest, partial.plan_digest);
        port.revocation_state.store(1, Ordering::SeqCst);
        let settled = restored.reconcile_write(prepared.id, None).await.unwrap();
        assert_eq!(settled.state, OperationState::Succeeded);
        let result: RevocationOutcome =
            serde_json::from_str(&settled.result.as_ref().unwrap().value).unwrap();
        assert!(result.verification_error.is_none());
        restored
            .execute_write(authorization(&prepared))
            .await
            .unwrap();
        assert_eq!(
            port.receipt_hashes.lock().unwrap().as_slice(),
            [hash.clone(), hash]
        );
        assert_eq!(port.broadcasts.load(Ordering::SeqCst), 1);
        assert_eq!(port.signs.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn concurrent_reconciliation_is_rejected_until_the_prior_snapshot_is_committed() {
    let dir = TempDir::new("revocation-reconcile-race");
    let port = Arc::new(FakeTransactions::default());
    let engine = engine_at(&dir, port.clone()).await;
    let prepared = engine
        .prepare_write(revoke_request("reconcile-race"))
        .await
        .unwrap();
    engine
        .execute_write(authorization(&prepared))
        .await
        .unwrap();
    until_state(&engine, prepared.id, OperationState::Submitted).await;
    port.receipt.store(2, Ordering::SeqCst);
    let (entered, waiting) = tokio::sync::oneshot::channel();
    let (release, resume) = tokio::sync::oneshot::channel();
    *port.receipt_pause.lock().unwrap() = Some(ReceiptPause {
        entered,
        release: resume,
    });
    let first = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.reconcile_write(prepared.id, None).await })
    };
    waiting.await.unwrap();
    let duplicate = engine.reconcile_write(prepared.id, None).await.unwrap_err();
    assert_eq!(duplicate.code, ErrorCode::InvalidRequest);
    assert_eq!(port.receipt_hashes.lock().unwrap().len(), 1);
    release.send(()).unwrap();
    assert_eq!(
        first.await.unwrap().unwrap().state,
        OperationState::Submitted
    );
    port.revocation_state.store(1, Ordering::SeqCst);
    assert_eq!(
        engine
            .reconcile_write(prepared.id, None)
            .await
            .unwrap()
            .state,
        OperationState::Succeeded
    );
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 1);
    engine.wait_for_idle().await.unwrap();
}

#[tokio::test]
async fn receipt_errors_preserve_structured_evidence_and_release_the_reconciliation_guard() {
    let dir = TempDir::new("revocation-reconcile-error");
    let port = Arc::new(FakeTransactions {
        receipt_fail: true,
        ..Default::default()
    });
    let engine = engine_at(&dir, port.clone()).await;
    let prepared = engine
        .prepare_write(revoke_request("reconcile-error"))
        .await
        .unwrap();
    engine
        .execute_write(authorization(&prepared))
        .await
        .unwrap();
    until_state(&engine, prepared.id, OperationState::Submitted).await;
    for _ in 0..2 {
        assert_eq!(
            engine
                .reconcile_write(prepared.id, None)
                .await
                .unwrap()
                .state,
            OperationState::Submitted
        );
    }
    let trace = engine
        .trace_page(prepared.id, None, 100)
        .await
        .unwrap()
        .unwrap();
    let errors: Vec<_> = trace
        .entries
        .iter()
        .filter(|entry| entry.kind == engine::domain::trace::TraceKind::Reconciliation)
        .collect();
    assert_eq!(errors.len(), 2);
    assert_eq!(errors[0].detail["error"]["code"], "transport");
    assert_eq!(
        errors[0].detail["error"]["sources"][0]["text"],
        "connection closed"
    );
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 1);
    engine.wait_for_idle().await.unwrap();
}

#[test]
fn finite_and_write_transitions_enforce_distinct_effect_boundaries() {
    assert!(advance(OperationState::Running, Transition::BeginBroadcast).is_err());
    assert_eq!(
        advance_write(OperationState::Running, Transition::BeginBroadcast).unwrap(),
        OperationState::Broadcasting
    );
    for state in [
        OperationState::Broadcasting,
        OperationState::Submitted,
        OperationState::Indeterminate,
    ] {
        assert!(advance_write(state, Transition::Start).is_err());
        assert!(advance_write(state, Transition::CancelConfirmed).is_err());
        assert!(advance_write(state, Transition::Interrupt).is_err());
    }
}

#[tokio::test]
async fn duplicate_authorizations_broadcast_once_and_receipts_require_evidence() {
    let dir = TempDir::new("write-once");
    let port = Arc::new(FakeTransactions::default());
    let engine = engine_at(&dir, port.clone()).await;
    let prepared = engine.prepare_write(request("once")).await.unwrap();
    let mut wrong = authorization(&prepared);
    wrong.plan_digest = "different".into();
    assert_eq!(
        engine.execute_write(wrong).await.unwrap_err().code,
        ErrorCode::RequestIdConflict
    );
    let mut unconfirmed = authorization(&prepared);
    unconfirmed.confirmed = false;
    assert!(engine.execute_write(unconfirmed).await.is_err());
    let (first, second) = tokio::join!(
        engine.execute_write(authorization(&prepared)),
        engine.execute_write(authorization(&prepared))
    );
    assert_eq!(first.unwrap().id, second.unwrap().id);
    until(&engine, prepared.id, |record| {
        record.state == OperationState::Submitted
    })
    .await;
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 1);
    assert!(matches!(
        engine.cancel(prepared.id).await.unwrap(),
        engine::engine::CancelOutcome::TooLate(_)
    ));
    assert_eq!(
        engine
            .reconcile_write(prepared.id, None)
            .await
            .unwrap()
            .state,
        OperationState::Submitted
    );
    port.receipt.store(2, Ordering::SeqCst);
    assert_eq!(
        engine
            .reconcile_write(prepared.id, None)
            .await
            .unwrap()
            .state,
        OperationState::Succeeded
    );
    engine
        .execute_write(authorization(&prepared))
        .await
        .unwrap();
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn response_loss_stays_indeterminate_and_never_rebroadcasts() {
    let dir = TempDir::new("write-lost");
    let port = Arc::new(FakeTransactions {
        lost_response: true,
        ..Default::default()
    });
    let engine = engine_at(&dir, port.clone()).await;
    let prepared = engine.prepare_write(request("lost")).await.unwrap();
    engine
        .execute_write(authorization(&prepared))
        .await
        .unwrap();
    let unknown = until(&engine, prepared.id, |record| {
        record.state == OperationState::Indeterminate
    })
    .await;
    assert!(unknown.result.is_some());
    assert!(unknown.error.is_none());
    engine
        .execute_write(authorization(&prepared))
        .await
        .unwrap();
    engine.reconcile_write(prepared.id, None).await.unwrap();
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 1);
    port.receipt.store(1, Ordering::SeqCst);
    assert_eq!(
        engine
            .reconcile_write(prepared.id, None)
            .await
            .unwrap()
            .state,
        OperationState::Failed
    );
}

#[tokio::test]
async fn immutable_request_replay_and_nonce_ownership_survive_independent_operations() {
    let dir = TempDir::new("write-nonce");
    let port = Arc::new(FakeTransactions::default());
    let engine = engine_at(&dir, port.clone()).await;
    let first = engine.prepare_write(request("original")).await.unwrap();
    assert_eq!(
        engine.prepare_write(request("original")).await.unwrap().id,
        first.id
    );
    let mut changed = request("original");
    changed.intent = WriteIntent::Transfer {
        to: format!("0x{}", "3".repeat(40)),
        amount: "2".into(),
    };
    assert_eq!(
        engine.prepare_write(changed).await.unwrap_err().code,
        ErrorCode::RequestIdConflict
    );
    engine.execute_write(authorization(&first)).await.unwrap();
    until(&engine, first.id, |record| {
        record.state == OperationState::Submitted
    })
    .await;
    let second = engine.prepare_write(request("second")).await.unwrap();
    engine.execute_write(authorization(&second)).await.unwrap();
    let failed = until_terminal(&engine, second.id).await;
    assert_eq!(failed.state, OperationState::Failed);
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn cancellation_of_a_prepared_write_cannot_submit() {
    let dir = TempDir::new("write-cancel");
    let port = Arc::new(FakeTransactions::default());
    let engine = engine_at(&dir, port.clone()).await;
    let prepared = engine.prepare_write(request("cancel")).await.unwrap();
    engine.cancel(prepared.id).await.unwrap();
    assert_eq!(
        engine
            .execute_write(authorization(&prepared))
            .await
            .unwrap()
            .state,
        OperationState::Cancelled
    );
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn authorization_refuses_a_corrupted_snapshot_even_when_the_supplied_digest_matches_the_row()
{
    use engine::domain::operation::{AdapterKind, EffectClass};
    use engine::domain::plan::digest_hex;
    use engine::domain::write::WritePlan;
    use engine::ports::records::{ClaimRequest, RecordsPort};
    let dir = TempDir::new("write-corrupt-plan");
    let port = Arc::new(FakeTransactions::default());
    let store = open_store(dir.path()).await;
    let core = Engine::open_with_transactions(
        store.clone(),
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(8, 1024)),
        Some(port.clone()),
        fast_config(),
    )
    .await
    .unwrap();
    let identity = port.identity("test-session").await.unwrap();
    let intent = request("corrupt").intent;
    let tx = port
        .prepare(
            &WriteConnection {
                endpoint: "http://rpc.test".into(),
                redactions: vec![],
                evidence: None,
            },
            &identity,
            "0x1",
            &intent,
        )
        .await
        .unwrap();
    let plan = WritePlan {
        batch_request_id: None,
        endpoint: "http://rpc.test".into(),
        intent_digest: "intent".into(),
        intent,
        transaction: tx,
        valid_until_ms: i64::MAX,
    };
    let digest = digest_hex(&serde_json::to_string(&plan).unwrap());
    let mut snapshot = serde_json::to_value(plan).unwrap();
    snapshot["transaction"]["to"] = serde_json::json!(format!("0x{}", "3".repeat(40)));
    let claimed = store
        .claim_and_create(ClaimRequest {
            now_ms: 1,
            request_id: "corrupt".into(),
            plan_digest: digest.clone(),
            plan_snapshot: snapshot,
            adapter_kind: AdapterKind::JsonRpc,
            effect_class: EffectClass::Broadcast,
            source_operation_id: None,
            first_entries: vec![],
        })
        .await
        .unwrap();
    let error = core
        .execute_write(ExecuteWriteRequest {
            operation_id: claimed.record.id.0,
            plan_digest: digest,
            confirmed: true,
        })
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Storage);
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn process_crashes_before_and_after_broadcast_intent_never_replay_submission() {
    for mode in ["before_intent", "after_intent"] {
        let dir = TempDir::new(mode);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash_fixture_child", "--ignored", "--nocapture"])
            .env("BK_CRASH_ROOT", dir.path())
            .env("BK_CRASH_MODE", mode)
            .status()
            .unwrap();
        assert!(status.success());
        let port = Arc::new(FakeTransactions::default());
        let engine = engine_at(&dir, port.clone()).await;
        let record = engine.list_operations(None, 10).await.unwrap().remove(0);
        assert_eq!(
            record.state,
            if mode == "after_intent" {
                OperationState::Indeterminate
            } else {
                OperationState::Interrupted
            }
        );
        assert_eq!(record.result.is_some(), mode == "after_intent");
        engine.execute_write(authorization(&record)).await.unwrap();
        engine.reconcile_write(record.id, None).await.unwrap();
        assert_eq!(port.broadcasts.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
#[ignore = "subprocess fixture invoked by the crash regression"]
async fn crash_fixture_child() {
    let Some(root) = std::env::var_os("BK_CRASH_ROOT") else {
        return;
    };
    let port = Arc::new(FakeTransactions {
        crash: Some(std::env::var("BK_CRASH_MODE").unwrap()),
        ..Default::default()
    });
    let engine = Engine::open_with_transactions(
        Arc::new(engine::adapters::store::SqliteStore::open(std::path::Path::new(&root)).unwrap()),
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(8, 1024)),
        Some(port),
        fast_config(),
    )
    .await
    .unwrap();
    let prepared = engine.prepare_write(request("crash")).await.unwrap();
    engine
        .execute_write(authorization(&prepared))
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    panic!("crash injection was not reached");
}

#[tokio::test]
async fn failed_preparation_is_durable_and_replaying_it_does_not_quote_again() {
    let dir = TempDir::new("quote-failure");
    let port = Arc::new(FakeTransactions {
        quote_fail: true,
        ..Default::default()
    });
    let e = engine_at(&dir, port.clone()).await;
    let prep = e
        .start_write_preparation(request("bad-quote"))
        .await
        .unwrap();
    assert_eq!(
        prep.effect_class,
        engine::domain::operation::EffectClass::Read
    );
    assert_eq!(prep.plan_snapshot["kind"], "evm_write_preparation");
    let failed = until_terminal(&e, prep.id).await;
    assert_eq!(failed.state, OperationState::Failed);
    assert_eq!(failed.error.as_ref().unwrap().code, ErrorCode::RpcRejected);
    assert_eq!(failed.error.as_ref().unwrap().detail["data"], "0xdeadbeef");
    assert!(!failed.error.as_ref().unwrap().sources.is_empty());
    assert_eq!(
        e.start_write_preparation(request("bad-quote"))
            .await
            .unwrap()
            .id,
        prep.id
    );
    assert!(e.prepare_write(request("bad-quote")).await.is_err());
    assert_eq!(port.quotes.load(Ordering::SeqCst), 1);
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 0);
    let trace = e.trace_page(prep.id, None, 100).await.unwrap().unwrap();
    assert!(trace.entries.iter().any(|entry| entry.kind
        == engine::domain::trace::TraceKind::RpcError
        && entry.detail["method"] == "eth_estimateGas"
        && entry.detail["stage"] == "quote"));
    assert_eq!(e.list_operations(None, 10).await.unwrap().len(), 1);
    e.wait_for_idle().await.unwrap();
    drop(e);
    let reopened = engine_at(&dir, port.clone()).await;
    assert_eq!(
        reopened.get_operation(prep.id).await.unwrap().unwrap(),
        failed
    );
}
#[tokio::test]
async fn concurrent_quote_requests_share_a_claim_and_cancel_before_any_write_exists() {
    let dir = TempDir::new("quote-cancel");
    let port = Arc::new(FakeTransactions {
        quote_hang: true,
        ..Default::default()
    });
    let e = engine_at(&dir, port.clone()).await;
    let (a, b) = tokio::join!(
        e.start_write_preparation(request("same")),
        e.start_write_preparation(request("same"))
    );
    let a = a.unwrap();
    assert_eq!(a.id, b.unwrap().id);
    until_state(&e, a.id, OperationState::Running).await;
    let mut changed = request("same");
    changed.intent = WriteIntent::Transfer {
        to: format!("0x{}", "3".repeat(40)),
        amount: "1".into(),
    };
    assert_eq!(
        e.start_write_preparation(changed).await.unwrap_err().code,
        ErrorCode::RequestIdConflict
    );
    e.cancel(a.id).await.unwrap();
    let stopped = until_terminal(&e, a.id).await;
    assert_eq!(stopped.state, OperationState::Cancelled);
    e.wait_for_idle().await.unwrap();
    assert_eq!(e.list_operations(None, 10).await.unwrap().len(), 1);
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn quote_crash_restores_interrupted_without_a_write_or_automatic_rpc() {
    let dir = TempDir::new("quote-crash");
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "quote_crash_child"])
        .env("BK_QUOTE_CRASH_DIR", dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    let port = Arc::new(FakeTransactions::default());
    let e = engine_at(&dir, port.clone()).await;
    let record = e.list_operations(None, 10).await.unwrap().remove(0);
    assert_eq!(record.state, OperationState::Interrupted);
    assert_eq!(
        record.effect_class,
        engine::domain::operation::EffectClass::Read
    );
    e.start_write_preparation(request("crashed-quote"))
        .await
        .unwrap();
    assert_eq!(port.quotes.load(Ordering::SeqCst), 0);
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 0);
}
#[tokio::test]
#[ignore = "subprocess fixture called by quote crash recovery"]
async fn quote_crash_child() {
    let dir = std::path::PathBuf::from(std::env::var_os("BK_QUOTE_CRASH_DIR").unwrap());
    let e = Engine::open_with_transactions(
        open_store(&dir).await,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(8, 1024)),
        Some(Arc::new(FakeTransactions {
            quote_crash: true,
            ..Default::default()
        })),
        fast_config(),
    )
    .await
    .unwrap();
    e.start_write_preparation(request("crashed-quote"))
        .await
        .unwrap();
    e.wait_for_idle().await.unwrap();
    panic!("quote crash not reached");
}

#[tokio::test]
async fn preparation_capacity_rejects_without_queueing_and_releases_cancelled_reservations() {
    let dir = TempDir::new("quote-capacity");
    let port = Arc::new(FakeTransactions {
        quote_hang: true,
        ..Default::default()
    });
    let e = Engine::open_with_transactions(
        open_store(dir.path()).await,
        Arc::new(DefaultChainFactory),
        Arc::new(SessionCredentialVault::bounded(8, 1024)),
        Some(port.clone()),
        engine::engine::EngineConfig {
            max_concurrent_operations: 1,
            ..fast_config()
        },
    )
    .await
    .unwrap();
    let first = e.start_write_preparation(request("occupy")).await.unwrap();
    let rejected = e
        .start_write_preparation(request("capacity"))
        .await
        .unwrap();
    assert_eq!(rejected.state, OperationState::Failed);
    assert_eq!(
        rejected.error.as_ref().unwrap().code,
        ErrorCode::Unsupported
    );
    e.cancel(first.id).await.unwrap();
    until_terminal(&e, first.id).await;
    e.wait_for_idle().await.unwrap();
    let next = e
        .start_write_preparation(request("after-cancel"))
        .await
        .unwrap();
    assert_ne!(next.state, OperationState::Failed);
    e.cancel(next.id).await.unwrap();
    until_terminal(&e, next.id).await;
    e.wait_for_idle().await.unwrap();
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_decided_late_quote_wins_a_pending_cancel_and_journals_the_race() {
    let dir = TempDir::new("quote-late-result");
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let port = Arc::new(FakeTransactions {
        quote_barrier: Some(barrier.clone()),
        ..Default::default()
    });
    let e = engine_at(&dir, port.clone()).await;
    let prep = e
        .start_write_preparation(request("late-quote"))
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let trace = e.trace_page(prep.id, None, 100).await.unwrap().unwrap();
            if trace
                .entries
                .iter()
                .any(|entry| entry.kind == engine::domain::trace::TraceKind::RpcRequest)
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    e.cancel(prep.id).await.unwrap();
    barrier.wait().await;
    let settled = until_terminal(&e, prep.id).await;
    assert_eq!(settled.state, OperationState::Succeeded);
    e.wait_for_idle().await.unwrap();
    let trace = e.trace_page(prep.id, None, 100).await.unwrap().unwrap();
    assert!(
        trace
            .entries
            .iter()
            .any(|entry| entry.kind == engine::domain::trace::TraceKind::CancelRace)
    );
    assert_eq!(port.broadcasts.load(Ordering::SeqCst), 0);
}
