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
    DiagnosticRead {
        query: crate::domain::diagnostics::DiagnosticQuery,
    },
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
            ReadCall::DiagnosticRead { query } => query.rpc_method(),
            ReadCall::Balance(_) => "eth_getBalance",
            ReadCall::TransactionCount(_) => "eth_getTransactionCount",
            ReadCall::ContractCall { .. } => "eth_call",
            ReadCall::RpcRead { method, .. } => method.as_str(),
        }
    }
}

/// Internal filter lifecycle, deliberately absent from the public read whitelist.
#[derive(Debug, Clone)]
pub enum PendingFilterCall {
    Create,
    Changes { filter_id: String },
    Uninstall { filter_id: String },
}
impl PendingFilterCall {
    pub fn rpc_method(&self) -> &'static str {
        match self {
            Self::Create => "eth_newPendingTransactionFilter",
            Self::Changes { .. } => "eth_getFilterChanges",
            Self::Uninstall { .. } => "eth_uninstallFilter",
        }
    }
    pub fn params(&self) -> Value {
        match self {
            Self::Create => serde_json::json!([]),
            Self::Changes { filter_id } | Self::Uninstall { filter_id } => {
                serde_json::json!([filter_id])
            }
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
    /// Explicitly reviewed Console request; only the console executor uses this port.
    async fn console_call(
        &self,
        _method: &str,
        _params: Value,
    ) -> Result<ReadEvidence, ChainCallError> {
        Err(ChainCallError::Internal {
            reason: "RPC console is unsupported by this adapter".into(),
        })
    }
    /// Fixed, bounded historical call trace; never accepts caller-supplied code.
    async fn transaction_trace(&self, _hash: &str) -> Result<ReadEvidence, ChainCallError> {
        Err(ChainCallError::Internal {
            reason: "transaction tracing is unsupported by this adapter".into(),
        })
    }
    /// Fixed callTracer configuration, with Native-normalized simulation input.
    async fn call_trace(&self, _params: Value) -> Result<ReadEvidence, ChainCallError> {
        Err(ChainCallError::Internal {
            reason: "call tracing is unsupported by this adapter".into(),
        })
    }
    async fn pending_filter(
        &self,
        _call: PendingFilterCall,
    ) -> Result<ReadEvidence, ChainCallError> {
        Err(ChainCallError::Internal {
            reason: "pending transaction filters are unsupported by this adapter".into(),
        })
    }
    /// Guard ABI-decoded evidence while connection credentials are still
    /// confined to the adapter. It must run before decoded data is persisted.
    fn validate_decoded_value(&self, _value: &str) -> Result<(), ChainCallError> {
        Ok(())
    }
}

pub(crate) fn transaction_trace_params(hash: &str) -> Value {
    serde_json::json!([hash, {"tracer":"callTracer","timeout":"5s","tracerConfig":{"onlyTopCall":false}}])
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

use crate::domain::error::{ErrorCode, StructuredError, error};
use serde_json::json;
const PREVIEW_CHARS: usize = 512;
fn preview(body: &str, cap: usize) -> String {
    let mut taken: String = body.chars().take(cap).collect();
    if taken.chars().count() < body.chars().count() {
        taken.push_str(&format!("…[preview of first {cap} characters]"));
    }
    taken
}

fn bounded_detail_value(value: &serde_json::Value) -> serde_json::Value {
    let serialized = value.to_string();
    if serialized.len() > PREVIEW_CHARS {
        json!({
            "preview": preview(&serialized, PREVIEW_CHARS),
            "truncated": true,
            "size": serialized.len(),
        })
    } else {
        value.clone()
    }
}

pub fn structured_error(call_error: &ChainCallError) -> StructuredError {
    let structured = match call_error {
        ChainCallError::Timeout { after_ms } => error(
            ErrorCode::RequestTimeout,
            "the remote call exceeded its explicit timeout",
            json!({ "after_ms": after_ms }),
        ),
        ChainCallError::Rpc {
            code,
            message,
            data,
            ..
        } => error(
            ErrorCode::RpcRejected,
            "the node rejected the call",
            json!({
                "code": code,
                "message": preview(message, PREVIEW_CHARS),
                "data": data.as_ref().map(bounded_detail_value),
            }),
        ),
        ChainCallError::Malformed { reason, .. } => error(
            ErrorCode::MalformedResponse,
            "the node response could not be decoded",
            json!({ "reason": reason }),
        ),
        ChainCallError::TooLarge { size, limit } => error(
            ErrorCode::ResponseTooLarge,
            "the node response exceeded the size limit",
            json!({ "size": size, "limit": limit }),
        ),
        ChainCallError::Transport { kind, status, .. } => error(
            ErrorCode::Transport,
            "the http transport failed",
            json!({ "transport_kind": kind, "status": status }),
        ),
        ChainCallError::Internal { reason } => error(
            ErrorCode::Unsupported,
            "adapter internal failure",
            json!({ "reason": reason }),
        ),
    };
    let source = match call_error {
        ChainCallError::Timeout { after_ms } => format!("timeout after {after_ms}ms"),
        ChainCallError::Rpc { code, .. } => format!("json-rpc error code {code}"),
        ChainCallError::Malformed { .. } => "response decoding rejected".into(),
        ChainCallError::TooLarge { size, limit } => {
            format!("response size {size} exceeded limit {limit}")
        }
        ChainCallError::Transport { kind, status, .. } => {
            format!("transport kind={kind} status={status:?}")
        }
        ChainCallError::Internal { .. } => "adapter construction or invariant failure".into(),
    };
    structured.with_source("chain_adapter", source)
}
