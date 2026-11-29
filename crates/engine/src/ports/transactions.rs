use crate::ports::chain::{ChainCallError, RawResponse};
use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;

use crate::domain::error::StructuredError;
pub use crate::domain::write::{RevocationCheck, TransactionReceipt};
use crate::domain::write::{SessionIdentity, TransactionPlan, TransactionReplacement, WriteIntent};

// Operation-scoped connection material; never serialize or debug-print it.
#[derive(Clone)]
pub struct WriteConnection {
    pub endpoint: String,
    pub redactions: Vec<String>,
    pub evidence: Option<Arc<dyn TransactionEvidenceSink>>,
}

// An executable artifact held only between signing and the one permitted broadcast.
pub struct SignedTransaction {
    pub hash: String,
    pub raw: Vec<u8>,
}

#[async_trait]
/// All returned errors and emitted evidence are non-secret. Adapters scrub
/// connection credentials before returning protocol failure details.
pub trait TransactionPort: Send + Sync {
    /// Computes a reviewable message preview without signing. Session secrets
    /// must not be allowed into a durable message plan.
    async fn preview_message(
        &self,
        _reference: &str,
        _intent: &crate::domain::signatures::MessageIntent,
    ) -> Result<crate::domain::signatures::SignaturePreview, StructuredError> {
        Err(crate::domain::error::invalid_request(
            "message signing is unavailable",
        ))
    }
    /// Signs a complete, reviewed message. Raw prehash signing is deliberately
    /// absent from this port; adapters recompute and compare every preview.
    async fn sign_message(
        &self,
        _reference: &str,
        _preview: &crate::domain::signatures::SignaturePreview,
    ) -> Result<crate::domain::signatures::RecoveredSignature, StructuredError> {
        Err(crate::domain::error::invalid_request(
            "message signing is unavailable",
        ))
    }
    async fn import_identity(&self, secret: String) -> Result<SessionIdentity, StructuredError>;
    async fn revoke_identity(&self, reference: &str) -> Result<(), StructuredError>;
    async fn identity(&self, reference: &str) -> Result<SessionIdentity, StructuredError>;
    async fn prepare(
        &self,
        connection: &WriteConnection,
        identity: &SessionIdentity,
        expected_network: &str,
        intent: &WriteIntent,
    ) -> Result<TransactionPlan, StructuredError>;
    async fn prepare_batch(
        &self,
        connection: &WriteConnection,
        identity: &SessionIdentity,
        expected_network: &str,
        intents: &[WriteIntent],
    ) -> Result<Vec<TransactionPlan>, StructuredError> {
        if intents
            .iter()
            .any(|intent| matches!(intent, WriteIntent::RevokeDelegation { .. }))
        {
            return Err(crate::domain::error::invalid_request(
                "delegation revocation requires an independently authorized operation",
            ));
        }
        let mut plans: Vec<TransactionPlan> = Vec::new();
        for (index, intent) in intents.iter().enumerate() {
            let mut plan = self
                .prepare(connection, identity, expected_network, intent)
                .await?;
            if let Some(first) = plans.first() {
                if plan.chain_id != first.chain_id
                    || plan.from != first.from
                    || plan.nonce != first.nonce
                {
                    return Err(crate::domain::error::invalid_request(
                        "batch network, sender or pending nonce changed while quoting",
                    ));
                }
                plan.nonce = first.nonce.checked_add(index as u64).ok_or_else(|| {
                    crate::domain::error::invalid_request("batch nonce overflows")
                })?;
            }
            plans.push(plan);
        }
        self.validate_batch(connection, &plans, intents).await?;
        Ok(plans)
    }
    /// Quotes a new independently authorized transaction from a tracked source.
    /// Source ownership and immutable linkage are checked by the Engine/Store.
    async fn prepare_replacement(
        &self,
        _connection: &WriteConnection,
        _identity: &SessionIdentity,
        _source: &TransactionPlan,
        _replacement: TransactionReplacement,
        _fee_increase_percent: &str,
    ) -> Result<TransactionPlan, StructuredError> {
        Err(StructuredError::new(
            crate::domain::error::ErrorCode::Unsupported,
            "transaction replacement is unavailable",
        ))
    }
    async fn validate_batch(
        &self,
        connection: &WriteConnection,
        plans: &[TransactionPlan],
        intents: &[WriteIntent],
    ) -> Result<(), StructuredError>;
    async fn validate(
        &self,
        connection: &WriteConnection,
        plan: &TransactionPlan,
    ) -> Result<(), StructuredError>;
    async fn sign(
        &self,
        reference: &str,
        plan: &TransactionPlan,
    ) -> Result<SignedTransaction, StructuredError>;
    async fn broadcast(
        &self,
        connection: &WriteConnection,
        signed: &SignedTransaction,
    ) -> Result<(), StructuredError>;
    async fn receipt(
        &self,
        connection: &WriteConnection,
        plan: &TransactionPlan,
        hash: &str,
    ) -> Result<Option<bool>, StructuredError>;
    async fn receipt_details(
        &self,
        connection: &WriteConnection,
        plan: &TransactionPlan,
        hash: &str,
    ) -> Result<Option<TransactionReceipt>, StructuredError> {
        Ok(self
            .receipt(connection, plan, hash)
            .await?
            .map(|execution_success| TransactionReceipt {
                execution_success,
                revocation: None,
            }))
    }
}

/// Operation-scoped, already sanitized RPC evidence. Signing secrets never enter it.
pub enum TransactionEvidence {
    Request {
        method: &'static str,
        params: Value,
    },
    Response {
        method: &'static str,
        raw: RawResponse,
        elapsed_ms: u64,
    },
    Failure {
        method: &'static str,
        error: ChainCallError,
        elapsed_ms: u64,
    },
    Identity {
        chain_id: String,
    },
}
#[async_trait]
pub trait TransactionEvidenceSink: Send + Sync {
    async fn record(&self, evidence: TransactionEvidence) -> Result<(), StructuredError>;
}
