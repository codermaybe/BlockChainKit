use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};

use crate::ports::chain::{
    ChainCallError, ChainPort, IdentityObservation, RawResponse, ReadCall, ReadEvidence,
};

use super::evmjson;

/// JSON-RPC adapter for validated EVM reads and the internal write port. Responses are
/// bounded before decoding. Literal wire evidence is retained only when no
/// connection credential is active; credentialed responses are parsed in
/// memory and represented by a fixed safe envelope. No retry, redirect, or
/// failover layer exists.
pub struct JsonRpcChain {
    client: reqwest::Client,
    endpoint: String,
    redactions: Vec<String>,
    max_response_bytes: u64,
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
        let client = reqwest::Client::builder()
            .timeout(timeout + Duration::from_millis(500))
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| ChainCallError::Internal {
                reason: "http client construction failed".into(),
            })?;
        Ok(Self {
            client,
            endpoint,
            redactions,
            max_response_bytes,
        })
    }

    pub(crate) async fn call(
        &self,
        method: &'static str,
        params: Value,
    ) -> Result<(Value, RawResponse), ChainCallError> {
        let request = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params,
        });
        let mut response = self
            .client
            .post(&self.endpoint)
            .json(&request)
            .send()
            .await
            .map_err(|_| ChainCallError::Transport {
                kind: "transport",
                status: None,
                note: "http request failed".into(),
            })?;
        let status = response.status();
        if response
            .content_length()
            .is_some_and(|size| size > self.max_response_bytes)
        {
            return Err(ChainCallError::TooLarge {
                size: response
                    .content_length()
                    .unwrap_or(self.max_response_bytes + 1),
                limit: self.max_response_bytes,
            });
        }

        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| ChainCallError::Transport {
                kind: "body",
                status: Some(status.as_u16()),
                note: "http response body failed while streaming".into(),
            })?
        {
            let next_size = bytes.len().saturating_add(chunk.len());
            if next_size as u64 > self.max_response_bytes {
                return Err(ChainCallError::TooLarge {
                    size: next_size as u64,
                    limit: self.max_response_bytes,
                });
            }
            bytes.extend_from_slice(&chunk);
        }

        let wire_size = bytes.len() as u64;
        let body = String::from_utf8(bytes).map_err(|reason| ChainCallError::Malformed {
            reason: "node response is not valid UTF-8".into(),
            raw: if self.has_credential() {
                self.omitted_body().into()
            } else {
                String::from_utf8_lossy(reason.as_bytes()).into_owned()
            },
        })?;
        if !status.is_success() {
            return Err(ChainCallError::Transport {
                kind: "status",
                status: Some(status.as_u16()),
                note: if self.has_credential() {
                    self.omitted_body().into()
                } else {
                    body
                },
            });
        }
        let result = evmjson::parse_response(&body).map_err(|error| self.scrub_error(error))?;
        let evidence = if self.has_credential() {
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

    fn has_credential(&self) -> bool {
        self.redactions.iter().any(|value| !value.is_empty())
    }

    fn omitted_body(&self) -> &'static str {
        "[credential-redacted response body omitted]"
    }

    // Generic JSON results can echo credentials through strings, keys or
    // typed quantities. Reject collisions before they enter any record;
    // raw evidence is already a fixed safe envelope for credentialed calls.
    fn json_conflicts_with_credential(&self, value: &Value) -> bool {
        let contains_secret = |text: &str| {
            self.redactions
                .iter()
                .any(|secret| !secret.is_empty() && text.contains(secret))
        };
        match value {
            Value::String(text) => {
                contains_secret(text) || {
                    let normalized = evmjson::parse_quantity(value).ok();
                    normalized.is_some_and(|number| {
                        evmjson::canonical_quantity_hex(text).is_ok_and(|reported| {
                            self.quantity_conflicts_with_credential(&reported, &number)
                        })
                    })
                }
            }
            Value::Number(number) => {
                let text = number.to_string();
                contains_secret(&text) || self.quantity_conflicts_with_credential(&text, &text)
            }
            Value::Array(values) => values
                .iter()
                .any(|item| self.json_conflicts_with_credential(item)),
            Value::Object(fields) => fields.iter().any(|(key, item)| {
                contains_secret(key) || self.json_conflicts_with_credential(item)
            }),
            _ => false,
        }
    }

    fn scrub_error(&self, error: ChainCallError) -> ChainCallError {
        if !self.has_credential() {
            return error;
        }
        match error {
            ChainCallError::Rpc {
                code: _,
                message: _,
                data: _,
                raw: _,
            } => ChainCallError::Rpc {
                // The node-controlled numeric code can itself be a typed
                // echo of a numeric credential. Preserve the error class,
                // but not any node-derived scalar while a credential is
                // active.
                code: 0,
                message: "credential-active node message omitted".into(),
                data: None,
                raw: Some(
                    json!({
                        "jsonrpc": "2.0",
                        "id": 1,
                        "error": {
                            "code": 0,
                            "message": "[credential-redacted node message omitted]",
                        },
                    })
                    .to_string(),
                ),
            },
            ChainCallError::Malformed { .. } => ChainCallError::Malformed {
                reason: "credential-active response was malformed".into(),
                raw: self.omitted_body().into(),
            },
            ChainCallError::Transport { kind, status, .. } => ChainCallError::Transport {
                kind,
                status,
                note: self.omitted_body().into(),
            },
            other => other,
        }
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
            evmjson::parse_quantity(result).map_err(|error| self.scrub_error(error))?;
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
        if self.quantity_conflicts_with_credential(&reported, &normalized) {
            return Err(ChainCallError::Malformed {
                reason: "credential-active response value was omitted".into(),
                raw: self.omitted_body().into(),
            });
        }
        Ok((reported, normalized))
    }

    /// Quantity results are protocol data, but a malicious endpoint can echo
    /// a credential through a valid typed field. Reject exact, canonical-hex,
    /// and decimal-equivalent collisions before any observed identity/result
    /// reaches the engine or durable evidence.
    fn quantity_conflicts_with_credential(&self, reported: &str, normalized: &str) -> bool {
        let Some(secret) = self.redactions.first().filter(|value| !value.is_empty()) else {
            return false;
        };
        if self
            .redactions
            .iter()
            .any(|value| value == reported || value == normalized)
        {
            return true;
        }
        if evmjson::canonical_quantity_hex(secret).is_ok_and(|value| value == reported) {
            return true;
        }
        if evmjson::parse_quantity(&Value::String(secret.clone()))
            .is_ok_and(|value| value == normalized)
        {
            return true;
        }
        if secret.bytes().all(|byte| byte.is_ascii_digit()) {
            let canonical_decimal = secret.trim_start_matches('0');
            return normalized
                == if canonical_decimal.is_empty() {
                    "0"
                } else {
                    canonical_decimal
                };
        }
        false
    }
}

#[async_trait]
impl ChainPort for JsonRpcChain {
    fn validate_decoded_value(&self, value: &str) -> Result<(), ChainCallError> {
        if self.json_conflicts_with_credential(&Value::String(value.into()))
            || serde_json::from_str::<Value>(value)
                .is_ok_and(|decoded| self.json_conflicts_with_credential(&decoded))
        {
            return Err(ChainCallError::Malformed {
                reason: "credential-active decoded value was omitted".into(),
                raw: self.omitted_body().into(),
            });
        }
        Ok(())
    }
    async fn probe_identity(&self) -> Result<IdentityObservation, ChainCallError> {
        let (result, raw) = self.call("eth_chainId", json!([])).await?;
        let (chain_id, _decimal) = self.result_quantity(&result, &raw)?;
        Ok(IdentityObservation { chain_id, raw })
    }

    async fn read(&self, call: ReadCall) -> Result<ReadEvidence, ChainCallError> {
        match call {
            ReadCall::RpcRead { method, params } => {
                let (result, raw) = self.call(method.as_str(), params).await?;
                if self.json_conflicts_with_credential(&result) {
                    return Err(ChainCallError::Malformed {
                        reason: "credential-active response value was omitted".into(),
                        raw: self.omitted_body().into(),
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
