use engine::interface::run_scratchpad;
use serde_json::{Value, json};

fn run(request: Value) -> Value {
    let reply = run_scratchpad(serde_json::from_value(request).unwrap()).unwrap();
    reply
        .fields
        .into_iter()
        .map(|field| (field.name, Value::String(field.value)))
        .collect()
}
fn fails(request: Value) {
    assert!(run_scratchpad(serde_json::from_value(request).unwrap()).is_err());
}

#[test]
fn ethereum_hash_vectors_and_signature_canonicalization() {
    assert_eq!(
        run(json!({"kind":"hash","input":"","encoding":"utf8"}))["keccak256"],
        "0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"
    );
    let transfer = run(
        json!({"kind":"hash","input":"transfer(address recipient,uint amount)","encoding":"function"}),
    );
    assert_eq!(transfer["signature"], "transfer(address,uint256)");
    assert_eq!(transfer["selector"], "0xa9059cbb");
    assert_eq!(
        run(
            json!({"kind":"hash","input":"event Transfer(address indexed from,address indexed to,uint256 amount)","encoding":"event"})
        )["keccak256"],
        "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef"
    );
    fails(json!({"kind":"hash","input":"0x123","encoding":"hex"}));
    fails(json!({"kind":"hash","input":"transfer(uint7)","encoding":"function"}));
}

#[test]
fn bytes_preserve_binary_unicode_and_full_uint256() {
    let bytes = run(json!({"kind":"convert","input":"你好","encoding":"utf8"}));
    assert_eq!(bytes["hex"], "0xe4bda0e5a5bd");
    assert_eq!(
        run(json!({"kind":"convert","input":bytes["base64"],"encoding":"base64"}))["utf8"],
        "你好"
    );
    assert!(
        run(json!({"kind":"convert","input":"0xff00","encoding":"hex"}))
            .get("utf8")
            .is_none()
    );
    let max = "115792089237316195423570985008687907853269984665640564039457584007913129639935";
    let result = run(json!({"kind":"convert","input":max,"encoding":"decimal"}));
    assert_eq!(result["hex"], format!("0x{}", "ff".repeat(32)));
    assert_eq!(result["decimal"], max);
    assert_eq!(
        run(json!({"kind":"convert","input":"0x","encoding":"hex"}))["decimal"],
        "0"
    );
    let text = run(json!({"kind":"convert","input":"Hello","encoding":"utf8"}));
    assert_eq!(
        run(json!({"kind":"convert","input":text["bytes32_right"],"encoding":"bytes32"}))["bytes32_text"],
        "Hello"
    );
    fails(json!({"kind":"convert","input":format!("{max}0"),"encoding":"decimal"}));
    fails(json!({"kind":"convert","input":"-1","encoding":"decimal"}));
    fails(json!({"kind":"convert","input":"0x1234","encoding":"bytes32"}));
    fails(json!({"kind":"convert","input":"x".repeat(65537),"encoding":"utf8"}));
}

#[test]
fn checksum_distinguishes_unchecksummed_and_invalid_mixed_case() {
    let address = "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed";
    let valid = run(json!({"kind":"checksum","input":address}));
    assert_eq!(valid["checksum_status"], "valid");
    let lower = run(json!({"kind":"checksum","input":address.to_lowercase()}));
    assert_eq!(lower["checksum_status"], "not_checksummed");
    assert_eq!(lower["checksum"], address);
    assert_eq!(
        run(json!({"kind":"checksum","input":"0x5AAeb6053F3E94C9b9A09f33669435E7Ef1BeAed"}))["checksum_status"],
        "invalid"
    );
    fails(json!({"kind":"checksum","input":"0x1234"}));
}

#[test]
fn utc_handles_epoch_negative_milliseconds_leap_days_and_range() {
    for (utc, seconds) in [
        ("1970-01-01T00:00:00Z", "0"),
        ("2000-02-29T12:34:56Z", "951827696"),
        ("0001-01-01T00:00:00Z", "-62135596800"),
        ("9999-12-31T23:59:59Z", "253402300799"),
    ] {
        assert_eq!(
            run(json!({"kind":"timestamp","input":utc,"encoding":"utc"}))["seconds"],
            seconds
        );
        assert_eq!(
            run(json!({"kind":"timestamp","input":seconds,"encoding":"seconds"}))["utc"],
            utc
        );
    }
    let negative = run(json!({"kind":"timestamp","input":"-1","encoding":"milliseconds"}));
    assert_eq!(negative["seconds"], "-1");
    assert_eq!(negative["utc"], "1969-12-31T23:59:59.999Z");
    for value in [
        "1900-02-29T00:00:00Z",
        "2026-04-31T00:00:00Z",
        "2026-01-01T24:00:00Z",
        "2026-01-01T00:00:60Z",
        "2026-01-01T00:00:00",
        "2026-01-01T00:00:00+08:00",
    ] {
        fails(json!({"kind":"timestamp","input":value,"encoding":"utc"}));
    }
    fails(json!({"kind":"timestamp","input":"9223372036854775807","encoding":"seconds"}));
}
