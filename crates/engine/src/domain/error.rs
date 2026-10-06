use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Stable error codes used for control flow. The serialized string is part of
/// the wire contract: never rename, only add.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidAddress,
    InvalidEndpoint,
    InvalidScenario,
    InvalidRequest,
    RequestIdConflict,
    NonceConflict,
    UnknownOperation,
    InvalidTransition,
    RequestTimeout,
    ResponseTooLarge,
    RpcRejected,
    ExplorerRejected,
    MalformedResponse,
    Transport,
    IdentityMismatch,
    ReorganizationDetected,
    Storage,
    Unsupported,
}

/// One sanitized line of an underlying error source chain. `text` is composed
/// from safe fields only — it must never embed a raw endpoint URL or any
/// credential material (code-constraints §4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLine {
    pub origin: String,
    pub text: String,
}

/// Structured, non-secret error. `code` drives control flow, `detail`
/// preserves diagnostic evidence, `sources` keeps the causal chain.
/// Rendering layers display it; they never parse `message`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructuredError {
    pub code: ErrorCode,
    pub message: String,
    pub detail: Value,
    pub sources: Vec<SourceLine>,
}

impl StructuredError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: Value::Null,
            sources: Vec::new(),
        }
    }

    pub fn with_detail(mut self, detail: Value) -> Self {
        self.detail = detail;
        self
    }

    pub fn with_source(mut self, origin: &str, text: impl Into<String>) -> Self {
        self.sources.push(SourceLine {
            origin: origin.to_string(),
            text: text.into(),
        });
        self
    }
}

impl std::fmt::Display for StructuredError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{:?}] {}", self.code, self.message)
    }
}

impl std::error::Error for StructuredError {}

/// Convenience constructor for a structured error carrying JSON detail.
pub fn error(code: ErrorCode, message: impl Into<String>, detail: Value) -> StructuredError {
    StructuredError::new(code, message).with_detail(detail)
}

/// Shorthand for the ubiquitous "invalid request" shape.
pub fn invalid_request(message: impl Into<String>) -> StructuredError {
    let message = message.into();
    let detail = json!({ "field_count_hint": "see message" });
    StructuredError::new(ErrorCode::InvalidRequest, message).with_detail(detail)
}
