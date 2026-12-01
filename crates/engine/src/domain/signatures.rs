//! Reviewed local message signatures. No raw-digest signing request is exposed.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MessageIntent {
    Personal {
        encoding: MessageEncoding,
        message: String,
    },
    TypedData {
        json: String,
    },
    /// An executable EIP-7702 tuple, reviewed through the signature lifecycle.
    Authorization {
        chain_id: String,
        address: String,
        nonce: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageEncoding {
    Utf8,
    Hex,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignaturePreview {
    pub intent: MessageIntent,
    pub signing_digest: String,
    pub message_hash: Option<String>,
    pub message_bytes: Option<u64>,
    pub message_hex: Option<String>,
    pub domain_separator: Option<String>,
    pub struct_hash: Option<String>,
    pub primary_type: Option<String>,
    /// Exact JSON text avoids conversion of uint256 values by the interaction layer.
    pub domain_json: Option<String>,
    pub message_json: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoverSignatureRequest {
    pub intent: MessageIntent,
    pub signature: String,
    pub expected_address: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveredSignature {
    pub preview: SignaturePreview,
    pub recovered_address: String,
    pub expected_address: Option<String>,
    pub matches_expected: Option<bool>,
    pub canonical_signature: String,
    pub compact_signature: String,
    pub input_is_low_s: bool,
}

/// The durable executable artifact is small. Full reviewed contents already
/// belong to the immutable plan, so the result only repeats their digest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignatureOutput {
    pub signing_digest: String,
    pub recovered_address: String,
    pub expected_address: Option<String>,
    pub matches_expected: Option<bool>,
    pub canonical_signature: String,
    pub compact_signature: String,
    pub input_is_low_s: bool,
}
impl From<RecoveredSignature> for SignatureOutput {
    fn from(result: RecoveredSignature) -> Self {
        Self {
            signing_digest: result.preview.signing_digest,
            recovered_address: result.recovered_address,
            expected_address: result.expected_address,
            matches_expected: result.matches_expected,
            canonical_signature: result.canonical_signature,
            compact_signature: result.compact_signature,
            input_is_low_s: result.input_is_low_s,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrepareSignatureRequest {
    pub request_id: String,
    pub identity_ref: String,
    pub intent: MessageIntent,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecuteSignatureRequest {
    pub operation_id: i64,
    pub plan_digest: String,
    pub confirmed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignaturePlan {
    pub kind: String,
    pub sender: String,
    pub preview: SignaturePreview,
    pub valid_until_ms: i64,
}
