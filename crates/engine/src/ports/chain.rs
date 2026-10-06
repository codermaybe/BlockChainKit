use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

use crate::domain::plan::{Address, RpcReadMethod, Scenario};

/// Raw, non-secret protocol evidence accompanying one adapter call.
///
/// `decoded_form` distinguishes literal wire evidence from a deliberately
/// reconstructed representation (for example, a credential-safe envelope).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawResponse {
    pub body: String,
    pub size: u64,
    pub decoded_form: bool,
}

/// Observed Network Identity as reported by the live connection (CONTEXT.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityObservation {
    /// Chain id as reported (lowercase `0x` hex).
    pub chain_id: String,
    pub raw: RawResponse,
}

/// A successful read with its raw evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadEvidence {
    /// Decimal quantity, ABI data, or serialized JSON for a generic RPC read.
    pub value: String,
    pub raw: RawResponse,
}

/// Which read to execute. Chain id is covered by [`ChainPort::probe_identity`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadCall {
    Balance(Address),
    TransactionCount(Address),
    ContractCall {
        to: Address,
        data: String,
    },
    RpcRead {
        method: RpcReadMethod,
        params: Value,
    },
}

impl ReadCall {
    pub fn rpc_method(&self) -> &'static str {
        match self {
            ReadCall::Balance(_) => "eth_getBalance",
            ReadCall::TransactionCount(_) => "eth_getTransactionCount",
            ReadCall::ContractCall { .. } => "eth_call",
            ReadCall::RpcRead { method, .. } => method.as_str(),
        }
    }
}

/// Failure modes of one chain call. The engine maps these into structured
/// errors and trace entries. Variants must never carry a full endpoint URL or
/// credential material.
#[derive(Debug, Clone, PartialEq)]
pub enum ChainCallError {
    /// The call exceeded its explicit timeout. For a read this is a plain
    /// failure: a read cannot produce an external effect, so no Indeterminate
    /// Outcome arises in this phase.
    Timeout { after_ms: u64 },
    /// The node answered with a JSON-RPC error object.
    Rpc {
        code: i64,
        message: String,
        data: Option<Value>,
        raw: Option<String>,
    },
    /// The response body could not be parsed as a valid result.
    Malformed { reason: String, raw: String },
    /// The response body exceeded the explicit byte limit.
    TooLarge { size: u64, limit: u64 },
    /// HTTP/transport-level failure, described only by safe categories.
    Transport {
        kind: &'static str,
        status: Option<u16>,
        note: String,
    },
    /// Adapter misuse that indicates a programming fault.
    Internal { reason: String },
}

/// Consumer-owned port: everything the engine needs from a chain adapter.
///
/// One instance serves exactly one operation. An instance may hold a
/// Connection Credential in memory for its lifetime, but must never persist,
/// echo, or log it.
#[async_trait]
pub trait ChainPort: Send + Sync {
    async fn probe_identity(&self) -> Result<IdentityObservation, ChainCallError>;
    async fn read(&self, call: ReadCall) -> Result<ReadEvidence, ChainCallError>;
    /// Guard ABI-decoded evidence while connection credentials are still
    /// confined to the adapter. It must run before decoded data is persisted.
    fn validate_decoded_value(&self, _value: &str) -> Result<(), ChainCallError> {
        Ok(())
    }
}

/// Secret-bearing, operation-scoped adapter input. It is deliberately not
/// serializable or debug-printable: only the injected factory and the
/// resulting adapter may observe it.
#[derive(Clone)]
pub enum ChainAdapterConfig {
    Fake {
        scenario: Scenario,
    },
    JsonRpc {
        endpoint: String,
        redactions: Vec<String>,
    },
}

/// Consumer-owned construction seam. Engine orchestration depends on this
/// Interface; the composition root chooses concrete real/fake Adapters.
pub trait ChainFactory: Send + Sync {
    fn create(
        &self,
        config: ChainAdapterConfig,
        timeout: Duration,
        max_response_bytes: u64,
    ) -> Result<Box<dyn ChainPort>, ChainCallError>;
}
