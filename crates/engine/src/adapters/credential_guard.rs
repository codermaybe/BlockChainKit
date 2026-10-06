//! Credential-active protocol evidence is guarded before any persistence.
use super::evmjson;
use crate::ports::chain::ChainCallError;
use serde_json::{Value, json};
pub(crate) struct CredentialGuard {
    redactions: Vec<String>,
}
impl CredentialGuard {
    pub(crate) fn new(redactions: Vec<String>) -> Self {
        Self { redactions }
    }
    pub(crate) fn has_credential(&self) -> bool {
        self.redactions.iter().any(|value| !value.is_empty())
    }

    pub(crate) fn omitted_body(&self) -> &'static str {
        "[credential-redacted response body omitted]"
    }

    // Generic JSON results can echo credentials through strings, keys or
    // typed quantities. Reject collisions before they enter any record;
    // raw evidence is already a fixed safe envelope for credentialed calls.
    pub(crate) fn json_conflicts_with_credential(&self, value: &Value) -> bool {
        let contains_secret = |text: &str| {
            self.redactions
                .iter()
                .any(|secret| !secret.is_empty() && text.contains(secret))
        };
        match value {
            Value::String(text) => {
                contains_secret(text)
                    || hex::decode(text.strip_prefix("0x").unwrap_or(text))
                        .ok()
                        .and_then(|bytes| String::from_utf8(bytes).ok())
                        .is_some_and(|decoded| contains_secret(&decoded))
                    || (text.len() <= 128
                        && bs58::decode(text)
                            .into_vec()
                            .ok()
                            .and_then(|bytes| String::from_utf8(bytes).ok())
                            .is_some_and(|decoded| contains_secret(&decoded)))
                    || (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) && {
                        let decimal = text.trim_start_matches('0');
                        self.quantity_conflicts_with_credential(
                            text,
                            if decimal.is_empty() { "0" } else { decimal },
                        )
                    })
                    || {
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

    pub(crate) fn scrub_error(&self, error: ChainCallError) -> ChainCallError {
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

    /// Quantity results are protocol data, but a malicious endpoint can echo
    /// a credential through a valid typed field. Reject exact, canonical-hex,
    /// and decimal-equivalent collisions before any observed identity/result
    /// reaches the engine or durable evidence.
    pub(crate) fn quantity_conflicts_with_credential(
        &self,
        reported: &str,
        normalized: &str,
    ) -> bool {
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
