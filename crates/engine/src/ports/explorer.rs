//! Consumer-owned Explorer seam. The connection is transient and never serializable.
use super::chain::{ChainCallError, ReadEvidence};
use crate::domain::explorer::ExplorerPlan;
use async_trait::async_trait;
use std::time::Duration;
pub struct ExplorerConnection {
    pub credential: Option<String>,
}
#[async_trait]
pub trait ExplorerPort: Send + Sync {
    async fn read(
        &self,
        plan: &ExplorerPlan,
        connection: ExplorerConnection,
        timeout: Duration,
        limit: u64,
    ) -> Result<ReadEvidence, ChainCallError>;
}
