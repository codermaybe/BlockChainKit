use serde::{Deserialize, Serialize};

pub const BASE64_MAX_INPUT_BYTES: usize = 96 * 1024;
pub const BASE64_MAX_DECODED_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Base64DecodeRequest {
    pub input: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Base64Content {
    Utf8 { text: String },
    Binary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Base64DecodeResult {
    pub byte_length: usize,
    pub hex: String,
    pub content: Base64Content,
}
