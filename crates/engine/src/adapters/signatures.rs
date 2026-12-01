//! EIP-191/EIP-712 hashing and EOA recovery; protocol checks stay in Native Core.
use crate::domain::{
    error::{StructuredError, invalid_request},
    signatures::*,
};
use alloy_dyn_abi::{DynSolType, TypedData};
use alloy_primitives::{B256, Signature, eip191_hash_message, keccak256};
use serde::{
    Deserialize,
    de::{self, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

const MAX_INPUT: usize = 128 * 1024;
const SAFE_INTEGER: u64 = 9_007_199_254_740_991;

fn hex_bytes(raw: &str, limit: usize) -> Result<Vec<u8>, StructuredError> {
    if !raw.starts_with("0x") || raw.len() > limit * 2 + 2 || !raw.len().is_multiple_of(2) {
        return Err(invalid_request(
            "hex must contain complete 0x-prefixed bytes within the size limit",
        ));
    }
    hex::decode(&raw[2..]).map_err(|_| invalid_request("hex contains invalid bytes"))
}

// serde_json's Value normally discards duplicate keys. This visitor rejects
// ambiguous objects and unquoted numbers outside JavaScript's exact range.
struct StrictJson(Value);
impl<'de> Deserialize<'de> for StrictJson {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct JsonVisitor;
        impl<'de> Visitor<'de> for JsonVisitor {
            type Value = StrictJson;
            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("unambiguous JSON with exact integer numbers")
            }
            fn visit_bool<E: de::Error>(self, value: bool) -> Result<Self::Value, E> {
                Ok(StrictJson(Value::Bool(value)))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StrictJson(Value::Null))
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(StrictJson(Value::String(value.into())))
            }
            fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
                Ok(StrictJson(Value::String(value)))
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                if value > SAFE_INTEGER {
                    return Err(E::custom("large integers must be quoted decimal strings"));
                }
                Ok(StrictJson(Value::from(value)))
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                if value.unsigned_abs() > SAFE_INTEGER {
                    return Err(E::custom("large integers must be quoted decimal strings"));
                }
                Ok(StrictJson(Value::from(value)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut result = Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if key == "$serde_json::private::Number" || result.contains_key(&key) {
                        return Err(de::Error::custom(
                            "duplicate keys, fractional numbers and oversized numbers are not accepted",
                        ));
                    }
                    result.insert(key, map.next_value::<StrictJson>()?.0);
                }
                Ok(StrictJson(Value::Object(result)))
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut sequence: A,
            ) -> Result<Self::Value, A::Error> {
                let mut result = Vec::new();
                while let Some(value) = sequence.next_element::<StrictJson>()? {
                    if result.len() >= 256 {
                        return Err(de::Error::custom("JSON arrays exceed 256 items"));
                    }
                    result.push(value.0);
                }
                Ok(StrictJson(Value::Array(result)))
            }
        }
        deserializer.deserialize_any(JsonVisitor)
    }
}

fn bounded_json(value: &Value, depth: usize, remaining: &mut usize) -> Result<(), StructuredError> {
    if depth > 24 || *remaining == 0 {
        return Err(invalid_request(
            "typed data exceeds the depth or node limit",
        ));
    }
    *remaining -= 1;
    match value {
        Value::Object(map) => {
            if map.len() > 64 {
                return Err(invalid_request("typed objects exceed 64 fields"));
            }
            for (key, value) in map {
                if key.len() > 128 {
                    return Err(invalid_request("typed field name is too long"));
                }
                bounded_json(value, depth + 1, remaining)?;
            }
        }
        Value::Array(array) => {
            for value in array {
                bounded_json(value, depth + 1, remaining)?;
            }
        }
        Value::String(text) if text.len() > 32 * 1024 => {
            return Err(invalid_request("typed string exceeds 32 KiB"));
        }
        _ => {}
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    name: String,
    #[serde(rename = "type")]
    ty: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    types: BTreeMap<String, Vec<Field>>,
    #[serde(rename = "primaryType")]
    primary: String,
    domain: Value,
    message: Value,
}

fn identifier(value: &str) -> bool {
    let mut bytes = value.bytes();
    matches!(bytes.next(), Some(first) if first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        && value.len() <= 64
}

fn base_type(raw: &str) -> Result<&str, StructuredError> {
    let base = raw
        .split('[')
        .next()
        .ok_or_else(|| invalid_request("invalid field type"))?;
    let mut suffix = &raw[base.len()..];
    let mut dimensions = 0;
    while !suffix.is_empty() {
        dimensions += 1;
        if dimensions > 4 || !suffix.starts_with('[') {
            return Err(invalid_request(
                "invalid array type or more than four dimensions",
            ));
        }
        let end = suffix
            .find(']')
            .ok_or_else(|| invalid_request("array type is incomplete"))?;
        let length = &suffix[1..end];
        if !length.is_empty()
            && (length.starts_with('0')
                || !length.bytes().all(|b| b.is_ascii_digit())
                || !matches!(length.parse::<usize>(), Ok(1..=256)))
        {
            return Err(invalid_request(
                "fixed arrays must contain 1..=256 elements",
            ));
        }
        suffix = &suffix[end + 1..];
    }
    Ok(base)
}

fn atomic(raw: &str) -> bool {
    if matches!(raw, "bool" | "address" | "bytes" | "string") {
        return true;
    }
    if let Some(size) = raw.strip_prefix("bytes") {
        return matches!(size.parse::<usize>(), Ok(n) if (1..=32).contains(&n) && n.to_string() == size);
    }
    if let Some(size) = raw.strip_prefix("uint").or_else(|| raw.strip_prefix("int")) {
        return matches!(size.parse::<usize>(), Ok(n) if (8..=256).contains(&n) && n.is_multiple_of(8) && n.to_string() == size);
    }
    false
}

fn type_graph(
    name: &str,
    types: &BTreeMap<String, Vec<Field>>,
    path: &mut BTreeSet<String>,
    remaining: &mut usize,
) -> Result<(), StructuredError> {
    if *remaining == 0 || path.len() > 16 {
        return Err(invalid_request("typed schema exceeds the expansion limit"));
    }
    *remaining -= 1;
    let base = base_type(name)?;
    if atomic(base) {
        return Ok(());
    }
    if !identifier(base) || !path.insert(base.into()) {
        return Err(invalid_request("invalid or recursive EIP-712 type"));
    }
    let fields = types
        .get(base)
        .ok_or_else(|| invalid_request("typed schema references a missing type"))?;
    for field in fields {
        type_graph(&field.ty, types, path, remaining)?;
    }
    path.remove(base);
    Ok(())
}

fn validate_value(
    ty: &str,
    value: &Value,
    types: &BTreeMap<String, Vec<Field>>,
    depth: usize,
) -> Result<(), StructuredError> {
    if depth > 24 {
        return Err(invalid_request("typed value is too deep"));
    }
    if ty.ends_with(']') {
        let start = ty
            .rfind('[')
            .ok_or_else(|| invalid_request("array type is invalid"))?;
        let array = value
            .as_array()
            .ok_or_else(|| invalid_request("typed array requires a JSON array"))?;
        let count = &ty[start + 1..ty.len() - 1];
        if !count.is_empty() && count.parse::<usize>().ok() != Some(array.len()) {
            return Err(invalid_request("fixed array length differs from the type"));
        }
        for item in array {
            validate_value(&ty[..start], item, types, depth + 1)?;
        }
        return Ok(());
    }
    if let Some(fields) = types.get(ty) {
        let object = value
            .as_object()
            .ok_or_else(|| invalid_request("typed struct requires an object"))?;
        if object.len() != fields.len() {
            return Err(invalid_request(
                "typed object has missing or undeclared fields",
            ));
        }
        for field in fields {
            let item = object
                .get(&field.name)
                .ok_or_else(|| invalid_request("typed object is missing a declared field"))?;
            validate_value(&field.ty, item, types, depth + 1)?;
        }
        return Ok(());
    }
    if !atomic(ty) {
        return Err(invalid_request("unsupported EIP-712 atomic type"));
    }
    if ty == "bool" && !value.is_boolean() {
        return Err(invalid_request("bool requires a JSON boolean"));
    }
    if ty == "address" {
        crate::domain::plan::Address::parse(
            value
                .as_str()
                .ok_or_else(|| invalid_request("address requires a hex string"))?,
        )?;
    }
    if ty.starts_with("bytes") {
        hex_bytes(
            value
                .as_str()
                .ok_or_else(|| invalid_request("bytes requires a hex string"))?,
            32 * 1024,
        )?;
    }
    if ty.starts_with("uint") || ty.starts_with("int") {
        let exact = value
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| value.to_string());
        let digits = if ty.starts_with("int") {
            exact.strip_prefix('-').unwrap_or(&exact)
        } else {
            &exact
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid_request(
                "integers require exact decimal values; quote large integers",
            ));
        }
    }
    let dynamic: DynSolType = ty
        .parse()
        .map_err(|_| invalid_request("invalid atomic type"))?;
    dynamic
        .coerce_json(value)
        .map_err(|_| invalid_request("typed value does not fit its declared type"))?;
    Ok(())
}

fn typed_preview(raw: &str) -> Result<SignaturePreview, StructuredError> {
    if raw.len() > MAX_INPUT {
        return Err(invalid_request("typed data exceeds 128 KiB"));
    }
    let value = serde_json::from_str::<StrictJson>(raw).map_err(|_| invalid_request("typed data must be complete JSON without duplicate keys, fractions or unsafe numbers; quote large integers"))?.0;
    bounded_json(&value, 0, &mut 8192)?;
    let envelope: Envelope = serde_json::from_value(value.clone()).map_err(|_| {
        invalid_request("typed data requires exactly types, primaryType, domain and message")
    })?;
    if envelope.primary == "EIP712Domain" || !envelope.types.contains_key(&envelope.primary) {
        return Err(invalid_request("primaryType must name a message struct"));
    }
    for (name, fields) in &envelope.types {
        if !identifier(name) || atomic(name) || fields.len() > 64 {
            return Err(invalid_request("invalid EIP-712 struct definition"));
        }
        let mut names = BTreeSet::new();
        for field in fields {
            if !identifier(&field.name) || !names.insert(&field.name) {
                return Err(invalid_request("duplicate or invalid struct field name"));
            }
        }
    }
    let domain_fields = envelope
        .types
        .get("EIP712Domain")
        .ok_or_else(|| invalid_request("types.EIP712Domain is required"))?;
    let standards = [
        ("name", "string"),
        ("version", "string"),
        ("chainId", "uint256"),
        ("verifyingContract", "address"),
        ("salt", "bytes32"),
    ];
    let mut previous = None;
    for field in domain_fields {
        let position = standards
            .iter()
            .position(|(name, ty)| *name == field.name && *ty == field.ty)
            .ok_or_else(|| invalid_request("unsupported domain field or type"))?;
        if previous.is_some_and(|previous| previous >= position) {
            return Err(invalid_request(
                "EIP712Domain fields must use the standard order",
            ));
        }
        previous = Some(position);
    }
    let mut budget = 4096;
    for name in envelope.types.keys() {
        type_graph(name, &envelope.types, &mut BTreeSet::new(), &mut budget)?;
    }
    validate_value("EIP712Domain", &envelope.domain, &envelope.types, 0)?;
    validate_value(&envelope.primary, &envelope.message, &envelope.types, 0)?;
    let typed: TypedData = serde_json::from_value(value.clone())
        .map_err(|_| invalid_request("typed schema cannot be represented exactly"))?;
    let digest = typed
        .eip712_signing_hash()
        .map_err(|_| invalid_request("typed data cannot be hashed"))?;
    let structure = typed
        .hash_struct()
        .map_err(|_| invalid_request("typed message cannot be hashed"))?;
    let mut warnings = Vec::new();
    if envelope.domain.get("chainId").is_none() {
        warnings.push("Domain has no chainId; this signature is not separated by chain.".into());
    }
    if envelope.domain.get("verifyingContract").is_none() {
        warnings.push(
            "Domain has no verifyingContract; this signature is not bound to a contract.".into(),
        );
    }
    Ok(SignaturePreview {
        intent: MessageIntent::TypedData {
            json: value.to_string(),
        },
        signing_digest: format!("{digest:#x}"),
        message_hash: None,
        message_bytes: None,
        message_hex: None,
        domain_separator: Some(format!("{:#x}", typed.domain.separator())),
        struct_hash: Some(format!("{structure:#x}")),
        primary_type: Some(envelope.primary),
        domain_json: Some(
            serde_json::to_string_pretty(&envelope.domain)
                .map_err(|_| invalid_request("domain cannot be displayed"))?,
        ),
        message_json: Some(
            serde_json::to_string_pretty(&envelope.message)
                .map_err(|_| invalid_request("message cannot be displayed"))?,
        ),
        warnings,
    })
}

pub fn inspect(intent: MessageIntent) -> Result<SignaturePreview, StructuredError> {
    match intent {
        MessageIntent::Authorization { chain_id, address, nonce } => {
            if chain_id.is_empty() || chain_id.len() > 78 || !chain_id.bytes().all(|byte| byte.is_ascii_digit())
                || nonce.is_empty() || nonce.len() > 20 || !nonce.bytes().all(|byte| byte.is_ascii_digit()) || address.len() != 42
            {
                return Err(invalid_request("authorization needs a decimal uint256 chain_id, address and decimal uint64 nonce"));
            }
            let chain = alloy_primitives::U256::from_str_radix(&chain_id, 10).map_err(|_| invalid_request("authorization chain_id exceeds uint256"))?;
            let nonce_value: u64 = nonce.parse().map_err(|_| invalid_request("authorization nonce exceeds uint64"))?;
            if nonce_value == u64::MAX { return Err(invalid_request("EIP-7702 authorization nonce must be below 2^64 - 1")); }
            let delegate: alloy_primitives::Address = address.parse().map_err(|_| invalid_request("invalid authorization delegate address"))?;
            let authorization = alloy_rpc_types_eth::Authorization { chain_id: chain, address: delegate, nonce: nonce_value };
            let normalized = MessageIntent::Authorization { chain_id: chain.to_string(), address: format!("{delegate:#x}"), nonce: nonce_value.to_string() };
            let mut warnings = vec!["This executable authorization permits changing the signer's code delegation. Signing is offline; nothing is broadcast.".into()];
            if chain == alloy_primitives::U256::ZERO { warnings.push("chain_id=0 is valid on ANY chain and permits cross-chain replay. Only sign if this is intentional.".into()); }
            if delegate == alloy_primitives::Address::ZERO { warnings.push("The zero delegate address revokes code delegation when this tuple is applied.".into()); }
            Ok(SignaturePreview {
                signing_digest: format!("{:#x}", authorization.signature_hash()),
                message_json: Some(serde_json::json!({"chain_id":chain.to_string(),"address":format!("{delegate:#x}"),"nonce":nonce_value.to_string()}).to_string()),
                intent: normalized, message_hash: None, message_bytes: None, message_hex: None,
                domain_separator: None, struct_hash: None, primary_type: Some("EIP-7702 Authorization".into()), domain_json: None, warnings,
            })
        }
        MessageIntent::TypedData { json } => typed_preview(&json),
        MessageIntent::Personal { encoding, message } => {
            if message.len() > MAX_INPUT * 2 + 2 {
                return Err(invalid_request("message exceeds 128 KiB"));
            }
            let bytes = match encoding {
                MessageEncoding::Utf8 => {
                    if message.len() > MAX_INPUT {
                        return Err(invalid_request("message exceeds 128 KiB"));
                    }
                    message.as_bytes().to_vec()
                }
                MessageEncoding::Hex => hex_bytes(&message, MAX_INPUT)?,
            };
            Ok(SignaturePreview {
                intent: MessageIntent::Personal { encoding, message },
                signing_digest: format!("{:#x}", eip191_hash_message(&bytes)),
                message_hash: Some(format!("{:#x}", keccak256(&bytes))),
                message_bytes: Some(bytes.len() as u64),
                message_hex: Some(format!("0x{}", hex::encode(&bytes))),
                domain_separator: None,
                struct_hash: None,
                primary_type: None,
                domain_json: None,
                message_json: None,
                warnings: vec![
                    "Personal signatures have no built-in chain, contract or replay protection."
                        .into(),
                ],
            })
        }
    }
}

pub fn recover(request: RecoverSignatureRequest) -> Result<RecoveredSignature, StructuredError> {
    let preview = inspect(request.intent)?;
    let raw = hex_bytes(&request.signature, 65)?;
    let signature = match raw.len() {
        64 => Signature::from_erc2098(&raw),
        65 if matches!(raw[64], 0 | 1 | 27 | 28) => {
            Signature::from_raw(&raw).map_err(|_| invalid_request("invalid signature"))?
        }
        _ => {
            return Err(invalid_request(
                "signature must be 64-byte ERC-2098 or 65-byte r/s/v with v 0/1/27/28; transaction v is not accepted",
            ));
        }
    };
    let digest: B256 = preview
        .signing_digest
        .parse()
        .map_err(|_| invalid_request("invalid signing digest"))?;
    let recovered = signature
        .recover_address_from_prehash(&digest)
        .map_err(|_| invalid_request("signature cannot recover an EOA signer"))?;
    let expected_address = request
        .expected_address
        .map(|address| {
            crate::domain::plan::Address::parse(&address)
                .map(|address| address.as_str().to_string())
        })
        .transpose()?;
    let recovered_address = format!("{recovered:#x}");
    let matches_expected = expected_address
        .as_ref()
        .map(|expected| expected.eq_ignore_ascii_case(&recovered_address));
    Ok(RecoveredSignature {
        preview,
        recovered_address,
        expected_address,
        matches_expected,
        input_is_low_s: signature.normalize_s().is_none(),
        canonical_signature: format!("0x{}", hex::encode(signature.normalized_s().as_bytes())),
        compact_signature: format!("0x{}", hex::encode(signature.as_erc2098())),
    })
}
