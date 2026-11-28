//! Bounded RFC 4648 standard Base64 decoding, with no I/O or durable state.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::json;

use crate::domain::error::{ErrorCode, StructuredError};
use crate::domain::local_tools::{
    BASE64_MAX_DECODED_BYTES, BASE64_MAX_INPUT_BYTES, Base64Content, Base64DecodeRequest,
    Base64DecodeResult,
};

pub(crate) fn decode(request: Base64DecodeRequest) -> Result<Base64DecodeResult, StructuredError> {
    if request.input.len() > BASE64_MAX_INPUT_BYTES {
        return Err(invalid("input_too_large", "Base64 input exceeds 96 KiB"));
    }
    // Permit pasted line-wrapped input, without silently accepting URL-safe
    // characters, missing padding or nonzero discarded trailing bits.
    let encoded: Vec<u8> = request
        .input
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let bytes = STANDARD.decode(encoded).map_err(|_| {
        invalid(
            "invalid_base64",
            "Input is not canonical standard Base64; check its alphabet and padding",
        )
    })?;
    if bytes.len() > BASE64_MAX_DECODED_BYTES {
        return Err(invalid("decoded_too_large", "Decoded data exceeds 64 KiB"));
    }
    let content = match std::str::from_utf8(&bytes) {
        Ok(text) => Base64Content::Utf8 { text: text.into() },
        Err(_) => Base64Content::Binary,
    };
    Ok(Base64DecodeResult {
        byte_length: bytes.len(),
        hex: format!("0x{}", hex::encode(bytes)),
        content,
    })
}

fn invalid(reason: &str, message: &str) -> StructuredError {
    // Do not echo the input or decoded bytes in a failure.
    StructuredError::new(ErrorCode::InvalidRequest, message)
        .with_detail(json!({ "field": "input", "reason": reason }))
}
