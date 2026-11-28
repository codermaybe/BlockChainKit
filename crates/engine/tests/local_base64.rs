use base64::{Engine as _, engine::general_purpose::STANDARD};
use engine::domain::error::ErrorCode;
use engine::domain::local_tools::{BASE64_MAX_DECODED_BYTES, BASE64_MAX_INPUT_BYTES};
use engine::interface::{Base64Content, Base64DecodeRequest, decode_base64};
use serde_json::json;

fn decode(input: &str) -> engine::interface::Base64DecodeDto {
    decode_base64(Base64DecodeRequest {
        input: input.into(),
    })
    .unwrap()
}

#[test]
fn decodes_standard_vectors_unicode_empty_and_line_wrapping() {
    for (input, expected) in [
        ("", ""),
        ("Zg==", "f"),
        ("Zm8=", "fo"),
        ("Zm9v", "foo"),
        ("5Lit5paH8J+Zgg==", "中文🙂"),
    ] {
        let result = decode(input);
        assert_eq!(result.byte_length, expected.len());
        assert_eq!(result.hex, format!("0x{}", hex::encode(expected)));
        assert_eq!(
            result.content,
            Base64Content::Utf8 {
                text: expected.into()
            }
        );
    }
    assert_eq!(decode(" \tSGVs\r\nbG8=\n"), decode("SGVsbG8="));
}

#[test]
fn binary_is_preserved_as_hex_without_lossy_text() {
    let result = decode("AP/+gA==");
    assert_eq!(result.content, Base64Content::Binary);
    assert_eq!(result.hex, "0x00fffe80");
    assert_eq!(result.byte_length, 4);
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        json!({
            "byte_length":4,"hex":"0x00fffe80","content":{"kind":"binary"}
        })
    );
    assert_eq!(
        decode("AA==").content,
        Base64Content::Utf8 { text: "\0".into() }
    );
}

#[test]
fn rejects_bad_alphabet_padding_trailing_bits_and_unknown_fields_without_echoing_input() {
    for input in [
        "Zg",
        "Zg=",
        "Zg===",
        "Zh==",
        "Zm9=",
        "AA=A",
        "AA==A",
        "_w==",
        "-w==",
        "秘密",
        "Zg==\u{a0}",
    ] {
        let error = decode_base64(Base64DecodeRequest {
            input: input.into(),
        })
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidRequest);
        assert_eq!(
            error.detail,
            json!({"field":"input","reason":"invalid_base64"})
        );
        assert!(!serde_json::to_string(&error).unwrap().contains(input));
    }
    assert!(
        serde_json::from_value::<Base64DecodeRequest>(json!({"input":"Zg==","url_safe":true}))
            .is_err()
    );
}

#[test]
fn enforces_raw_input_and_decoded_byte_limits() {
    let maximum = STANDARD.encode(vec![255u8; BASE64_MAX_DECODED_BYTES]);
    assert_eq!(decode(&maximum).byte_length, BASE64_MAX_DECODED_BYTES);
    let over_output = STANDARD.encode(vec![255u8; BASE64_MAX_DECODED_BYTES + 1]);
    let error = decode_base64(Base64DecodeRequest { input: over_output }).unwrap_err();
    assert_eq!(error.detail["reason"], "decoded_too_large");
    let over_input = " ".repeat(BASE64_MAX_INPUT_BYTES + 1);
    let error = decode_base64(Base64DecodeRequest { input: over_input }).unwrap_err();
    assert_eq!(error.detail["reason"], "input_too_large");
}
