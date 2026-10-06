use async_trait::async_trait;

use crate::domain::plan::Scenario;
use crate::ports::chain::{
    ChainCallError, ChainPort, IdentityObservation, RawResponse, ReadCall, ReadEvidence,
};

use super::evmjson;

/// Deterministic in-process adapter. Scenarios are validated engine input, so
/// this adapter only replays them through the same parsing path the real
/// adapter uses.
pub struct FakeChain {
    scenario: Scenario,
}

impl FakeChain {
    pub fn new(scenario: Scenario) -> Self {
        Self { scenario }
    }

    fn chain_id_body(&self) -> String {
        format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":\"{}\"}}",
            self.scenario.chain_id()
        )
    }

    async fn delay(&self, delay_ms: u64) {
        if delay_ms > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
        }
    }
}

#[async_trait]
impl ChainPort for FakeChain {
    async fn probe_identity(&self) -> Result<IdentityObservation, ChainCallError> {
        match &self.scenario {
            // A hang never resolves; the engine's explicit timeout or a
            // honored cancellation ends the operation instead.
            Scenario::Hang { .. } => std::future::pending().await,
            Scenario::RpcError { delay_ms, .. } | Scenario::Malformed { delay_ms, .. } => {
                self.delay(*delay_ms).await;
                let body = self.chain_id_body();
                // chain_id was validated by the engine (scenario.validate).
                Ok(IdentityObservation {
                    chain_id: evmjson::canonical_quantity_hex(self.scenario.chain_id())
                        .map_err(|reason| ChainCallError::Internal { reason })?,
                    raw: RawResponse {
                        size: body.len() as u64,
                        body,
                        decoded_form: false,
                    },
                })
            }
            Scenario::Success { delay_ms, .. } => {
                self.delay(*delay_ms).await;
                let body = self.chain_id_body();
                Ok(IdentityObservation {
                    chain_id: evmjson::canonical_quantity_hex(self.scenario.chain_id())
                        .map_err(|reason| ChainCallError::Internal { reason })?,
                    raw: RawResponse {
                        size: body.len() as u64,
                        body,
                        decoded_form: false,
                    },
                })
            }
        }
    }

    async fn read(&self, call: ReadCall) -> Result<ReadEvidence, ChainCallError> {
        match &self.scenario {
            Scenario::Hang { .. } => std::future::pending().await,
            Scenario::Success {
                delay_ms,
                value_hex,
                ..
            } => {
                self.delay(*delay_ms).await;
                let body = format!("{{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":\"{value_hex}\"}}");
                let result = evmjson::parse_response(&body)?;
                let value = if let ReadCall::DiagnosticRead { query } = call {
                    super::evm_diagnostics::decode(
                        query,
                        &result,
                        &RawResponse {
                            body: body.clone(),
                            size: body.len() as u64,
                            decoded_form: false,
                        },
                    )?
                } else if matches!(call, ReadCall::RpcRead { .. }) {
                    result.to_string()
                } else if matches!(call, ReadCall::ContractCall { .. }) {
                    result.as_str().unwrap_or_default().to_ascii_lowercase()
                } else {
                    evmjson::parse_quantity(&result)?
                };
                Ok(ReadEvidence {
                    value,
                    raw: RawResponse {
                        size: body.len() as u64,
                        body,
                        decoded_form: false,
                    },
                })
            }
            Scenario::RpcError {
                delay_ms,
                code,
                message,
                ..
            } => {
                self.delay(*delay_ms).await;
                let body = format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":1,\"error\":{{\"code\":{code},\"message\":\"{}\"}}}}",
                    message.replace('"', "'")
                );
                let _ = evmjson::parse_response(&body)?; // classify through the shared parser
                Err(ChainCallError::Internal {
                    reason: "unreachable: parser returns Rpc for error bodies".into(),
                })
            }
            Scenario::Malformed { delay_ms, body, .. } => {
                self.delay(*delay_ms).await;
                // Route the crafted body through the shared parser so the
                // failure classification is identical to the real adapter.
                let _ = evmjson::parse_response(body)?;
                Err(ChainCallError::Internal {
                    reason: "unreachable: parser rejects malformed bodies".into(),
                })
            }
        }
    }
}
