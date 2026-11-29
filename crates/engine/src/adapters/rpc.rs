use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};

use crate::ports::chain::{
    ChainCallError, ChainPort, IdentityObservation, PendingFilterCall, RawResponse, ReadCall,
    ReadEvidence,
};

use super::evmjson;

/// JSON-RPC adapter for validated EVM reads and the internal write port. Responses are
/// bounded before decoding. Literal wire evidence is retained only when no
/// connection credential is active; credentialed responses are parsed in
/// memory and represented by a fixed safe envelope. No retry, redirect, or
/// failover layer exists.
pub struct JsonRpcChain {
    http: super::http::HttpTransport,
    endpoint: String,
    guard: super::credential_guard::CredentialGuard,
}

impl JsonRpcChain {
    pub fn build(
        endpoint: String,
        redactions: Vec<String>,
        timeout: Duration,
        max_response_bytes: u64,
    ) -> Result<Self, ChainCallError> {
        let _url = reqwest::Url::parse(&endpoint).map_err(|_| ChainCallError::Internal {
            reason: "endpoint url rejected by http client".into(),
        })?;
        if max_response_bytes == 0 {
            return Err(ChainCallError::Internal {
                reason: "max_response_bytes must be greater than zero".into(),
            });
        }
        let http = super::http::HttpTransport::new(timeout, max_response_bytes)?;
        Ok(Self {
            http,
            endpoint,
            guard: super::credential_guard::CredentialGuard::new(redactions),
        })
    }

    pub(crate) async fn call(
        &self,
        method: &str,
        params: Value,
    ) -> Result<(Value, RawResponse), ChainCallError> {
        let request = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params,
        });
        let bytes = self
            .http
            .read(&self.endpoint, Some(&request), self.guard.has_credential())
            .await?;
        let wire_size = bytes.len() as u64;
        let body = String::from_utf8(bytes).map_err(|reason| ChainCallError::Malformed {
            reason: "node response is not valid UTF-8".into(),
            raw: if self.guard.has_credential() {
                self.guard.omitted_body().into()
            } else {
                String::from_utf8_lossy(reason.as_bytes()).into_owned()
            },
        })?;
        let result =
            evmjson::parse_response(&body).map_err(|error| self.guard.scrub_error(error))?;
        let evidence = if self.guard.has_credential() {
            RawResponse {
                size: wire_size,
                body: json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "result": "[credential-redacted response body omitted]",
                })
                .to_string(),
                decoded_form: true,
            }
        } else {
            RawResponse {
                size: wire_size,
                body,
                decoded_form: false,
            }
        };
        Ok((result, evidence))
    }

    pub(crate) fn safe_transaction_quantity(
        &self,
        result: &Value,
    ) -> Result<String, ChainCallError> {
        self.result_quantity(
            result,
            &RawResponse {
                body: "[transaction quantity]".into(),
                size: 0,
                decoded_form: true,
            },
        )
        .map(|(_, normalized)| normalized)
    }

    fn result_quantity(
        &self,
        result: &Value,
        raw: &RawResponse,
    ) -> Result<(String, String), ChainCallError> {
        let normalized =
            evmjson::parse_quantity(result).map_err(|error| self.guard.scrub_error(error))?;
        let reported = result
            .as_str()
            .ok_or_else(|| ChainCallError::Malformed {
                reason: "quantity result is not a string".into(),
                raw: raw.body.clone(),
            })
            .and_then(|value| {
                evmjson::canonical_quantity_hex(value).map_err(|reason| ChainCallError::Malformed {
                    reason,
                    raw: raw.body.clone(),
                })
            })?;
        if self
            .guard
            .quantity_conflicts_with_credential(&reported, &normalized)
        {
            return Err(ChainCallError::Malformed {
                reason: "credential-active response value was omitted".into(),
                raw: self.guard.omitted_body().into(),
            });
        }
        Ok((reported, normalized))
    }
}

#[async_trait]
impl ChainPort for JsonRpcChain {
    async fn console_call(
        &self,
        method: &str,
        params: Value,
    ) -> Result<ReadEvidence, ChainCallError> {
        let (result, mut raw) = self.call(method, params).await?;
        let value = result.to_string();
        self.validate_decoded_value(&value)?;
        if raw.decoded_form {
            // The result has passed the credential guard; retain inspectable safe
            // evidence while clearly marking that it is not the literal wire body.
            raw.body = json!({"jsonrpc":"2.0", "id":1, "result":result}).to_string();
        }
        Ok(ReadEvidence { value, raw })
    }
    fn validate_decoded_value(&self, value: &str) -> Result<(), ChainCallError> {
        if self
            .guard
            .json_conflicts_with_credential(&Value::String(value.into()))
            || serde_json::from_str::<Value>(value)
                .is_ok_and(|decoded| self.guard.json_conflicts_with_credential(&decoded))
        {
            return Err(ChainCallError::Malformed {
                reason: "credential-active decoded value was omitted".into(),
                raw: self.guard.omitted_body().into(),
            });
        }
        Ok(())
    }
    async fn pending_filter(
        &self,
        call: PendingFilterCall,
    ) -> Result<ReadEvidence, ChainCallError> {
        let (result, mut raw) = self.call(call.rpc_method(), call.params()).await?;
        self.validate_decoded_value(&result.to_string())?;
        match &call {
            PendingFilterCall::Create => {
                raw.body = "{\"result\":\"[ephemeral filter identifier omitted]\"}".into();
                raw.decoded_form = true;
            }
            PendingFilterCall::Changes { filter_id }
            | PendingFilterCall::Uninstall { filter_id } => {
                if raw.body.contains(&format!("\"{filter_id}\"")) {
                    raw.body = raw.body.replace(
                        &format!("\"{filter_id}\""),
                        "\"[ephemeral filter identifier omitted]\"",
                    );
                    raw.decoded_form = true;
                }
            }
        }
        Ok(ReadEvidence {
            value: result.to_string(),
            raw,
        })
    }
    async fn probe_identity(&self) -> Result<IdentityObservation, ChainCallError> {
        let (result, raw) = self.call("eth_chainId", json!([])).await?;
        let (chain_id, _decimal) = self.result_quantity(&result, &raw)?;
        Ok(IdentityObservation { chain_id, raw })
    }

    async fn transaction_trace(&self, hash: &str) -> Result<ReadEvidence, ChainCallError> {
        crate::domain::transaction_inspection::transaction_hash(hash).map_err(|_| {
            ChainCallError::Internal {
                reason: "invalid trace transaction hash".into(),
            }
        })?;
        let (result, raw) = self
            .call(
                "debug_traceTransaction",
                crate::ports::chain::transaction_trace_params(hash),
            )
            .await?;
        let value = result.to_string();
        self.validate_decoded_value(&value)?;
        Ok(ReadEvidence { value, raw })
    }

    async fn call_trace(&self, params: Value) -> Result<ReadEvidence, ChainCallError> {
        let (result, raw) = self.call("debug_traceCall", params).await?;
        let value = result.to_string();
        self.validate_decoded_value(&value)?;
        Ok(ReadEvidence { value, raw })
    }

    async fn read(&self, call: ReadCall) -> Result<ReadEvidence, ChainCallError> {
        match call {
            ReadCall::DiagnosticRead { query } => {
                let (result, raw) = self.call(query.rpc_method(), query.params()).await?;
                if self.guard.json_conflicts_with_credential(&result) {
                    return Err(ChainCallError::Malformed {
                        reason: "credential-active diagnostic was omitted".into(),
                        raw: self.guard.omitted_body().into(),
                    });
                }
                let value = super::evm_diagnostics::decode(query, &result, &raw)?;
                self.validate_decoded_value(&value)?;
                Ok(ReadEvidence { value, raw })
            }
            ReadCall::RpcRead { method, params } => {
                let (result, raw) = self.call(method.as_str(), params).await?;
                if self.guard.json_conflicts_with_credential(&result) {
                    return Err(ChainCallError::Malformed {
                        reason: "credential-active response value was omitted".into(),
                        raw: self.guard.omitted_body().into(),
                    });
                }
                Ok(ReadEvidence {
                    value: result.to_string(),
                    raw,
                })
            }
            ReadCall::Balance(address) => {
                let (result, raw) = self
                    .call("eth_getBalance", json!([address.as_str(), "latest"]))
                    .await?;
                let (_reported, value) = self.result_quantity(&result, &raw)?;
                Ok(ReadEvidence { value, raw })
            }
            ReadCall::TransactionCount(address) => {
                let (result, raw) = self
                    .call(
                        "eth_getTransactionCount",
                        json!([address.as_str(), "latest"]),
                    )
                    .await?;
                let (_reported, value) = self.result_quantity(&result, &raw)?;
                Ok(ReadEvidence { value, raw })
            }
            ReadCall::ContractCall { to, data } => {
                let (result, raw) = self
                    .call(
                        "eth_call",
                        json!([{ "to": to.as_str(), "data": data }, "latest"]),
                    )
                    .await?;
                let value = result.as_str().ok_or_else(|| ChainCallError::Malformed {
                    reason: "eth_call result is not a hex string".into(),
                    raw: raw.body.clone(),
                })?;
                if !value.starts_with("0x")
                    || !value[2..].bytes().all(|byte| byte.is_ascii_hexdigit())
                {
                    return Err(ChainCallError::Malformed {
                        reason: "eth_call result is not valid hex data".into(),
                        raw: raw.body.clone(),
                    });
                }
                Ok(ReadEvidence {
                    value: value.to_ascii_lowercase(),
                    raw,
                })
            }
        }
    }
}
