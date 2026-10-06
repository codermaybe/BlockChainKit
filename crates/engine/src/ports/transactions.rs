use async_trait::async_trait;

use crate::domain::error::StructuredError;
use crate::domain::write::{SessionIdentity, TransactionPlan, WriteIntent};

// Operation-scoped connection material; never serialize or debug-print it.
#[derive(Clone)]
pub struct WriteConnection {
    pub endpoint: String,
    pub redactions: Vec<String>,
}

// An executable artifact held only between signing and the one permitted broadcast.
pub struct SignedTransaction {
    pub hash: String,
    pub raw: Vec<u8>,
}

#[async_trait]
pub trait TransactionPort: Send + Sync {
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
}
