use crate::ports::chain::{ChainAdapterConfig, ChainCallError, ChainFactory, ChainPort};

use super::fake::FakeChain;
use super::rpc::JsonRpcChain;

/// Prototype composition Adapter. It is constructed outside the Engine and
/// can be replaced by a deterministic boundary Adapter in Engine tests.
pub struct DefaultChainFactory;

impl ChainFactory for DefaultChainFactory {
    fn create(
        &self,
        config: ChainAdapterConfig,
        timeout: std::time::Duration,
        max_response_bytes: u64,
    ) -> Result<Box<dyn ChainPort>, ChainCallError> {
        match config {
            ChainAdapterConfig::Fake { scenario } => Ok(Box::new(FakeChain::new(scenario))),
            ChainAdapterConfig::JsonRpc {
                endpoint,
                redactions,
            } => Ok(Box::new(JsonRpcChain::build(
                endpoint,
                redactions,
                timeout,
                max_response_bytes,
            )?)),
        }
    }
}
