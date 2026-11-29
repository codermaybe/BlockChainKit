use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::error::{ErrorCode, StructuredError};

/// Validated, lowercase EVM address (`0x` + 40 hex characters).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Address(String);

impl Address {
    pub fn parse(raw: &str) -> Result<Self, StructuredError> {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        let valid = lower.len() == 42
            && lower.starts_with("0x")
            && lower[2..].bytes().all(|b| b.is_ascii_hexdigit());
        if valid {
            Ok(Self(lower))
        } else {
            Err(StructuredError::new(
                ErrorCode::InvalidAddress,
                "address must be 0x followed by 40 hex characters",
            )
            .with_detail(json!({ "input_length": raw.len() })))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Account-inspection intent. Part of the Prepared Plan canonical form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InspectionMethod {
    TransactionRescue {
        query: super::transaction_rescue::RescueQuery,
        source: Option<Box<super::transaction_rescue::TransactionSource>>,
    },
    DiagnosticRead {
        query: super::diagnostics::DiagnosticQuery,
    },
    ChainId,
    Balance(Address),
    TransactionCount(Address),
    Delegation(Address),
    TransactionInspection {
        hash: String,
    },
    TransactionDebug {
        hash: String,
        focus_address: Address,
        abi: super::abi_directory::AbiDocument,
        abi_selection: super::abi_directory::ReadDirectoryAbiRequest,
        trace: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bindings: Vec<super::transaction_debug::FrozenTraceAbiBinding>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        candidates: Vec<super::transaction_debug::FrozenTraceCandidateAbi>,
    },
    CallDebug {
        focus_address: Address,
        abi: super::abi_directory::AbiDocument,
        abi_selection: super::abi_directory::ReadDirectoryAbiRequest,
        params: Value,
        bindings: Vec<super::transaction_debug::FrozenTraceAbiBinding>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        candidates: Vec<super::transaction_debug::FrozenTraceCandidateAbi>,
    },
    ContractCall {
        to: Address,
        abi: String,
        function: String,
        args: Vec<String>,
    },
    RpcRead {
        method: RpcReadMethod,
        params: Value,
    },
}

impl InspectionMethod {
    pub fn rpc_method(&self) -> &'static str {
        match self {
            InspectionMethod::TransactionRescue { query, .. } => match query {
                super::transaction_rescue::RescueQuery::Pool { .. } => "txpool_contentFrom",
                _ => "eth_getTransactionByHash",
            },
            InspectionMethod::DiagnosticRead { query } => query.rpc_method(),
            InspectionMethod::ChainId => "eth_chainId",
            InspectionMethod::Balance(_) => "eth_getBalance",
            InspectionMethod::TransactionCount(_) => "eth_getTransactionCount",
            InspectionMethod::Delegation(_) => "eth_getCode",
            InspectionMethod::TransactionInspection { .. } => "eth_getTransactionByHash",
            InspectionMethod::TransactionDebug { .. } => "eth_getTransactionByHash",
            InspectionMethod::CallDebug { .. } => "debug_traceCall",
            InspectionMethod::ContractCall { .. } => "eth_call",
            InspectionMethod::RpcRead { method, .. } => method.as_str(),
        }
    }
}

/// Unvalidated method input as it crosses the engine boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawMethod {
    TransactionInspection {
        hash: String,
    },
    ChainId,
    Balance {
        address: String,
    },
    TransactionCount {
        address: String,
    },
    Delegation {
        address: String,
    },
    ContractCall {
        to: String,
        abi: String,
        function: String,
        args: Vec<String>,
    },
    RpcRead {
        method: String,
        params: Value,
    },
}

impl RawMethod {
    /// Validate into the domain form. This is the only place raw address
    /// strings become trusted values.
    pub fn validate(self) -> Result<InspectionMethod, StructuredError> {
        match self {
            RawMethod::TransactionInspection { hash } => {
                Ok(InspectionMethod::TransactionInspection {
                    hash: super::transaction_inspection::transaction_hash(&hash).map_err(|_| {
                        super::error::invalid_request(
                            "transaction hash must be 32 hexadecimal bytes",
                        )
                    })?,
                })
            }
            RawMethod::RpcRead { method, params } => {
                let method = RpcReadMethod::parse(&method)?;
                if !params.is_array() || params.to_string().len() > 1024 * 1024 {
                    return Err(StructuredError::new(
                        ErrorCode::InvalidRequest,
                        "RPC parameters must be a bounded array",
                    ));
                }
                Ok(InspectionMethod::RpcRead { method, params })
            }
            RawMethod::ChainId => Ok(InspectionMethod::ChainId),
            RawMethod::Balance { address } => {
                Ok(InspectionMethod::Balance(Address::parse(&address)?))
            }
            RawMethod::TransactionCount { address } => Ok(InspectionMethod::TransactionCount(
                Address::parse(&address)?,
            )),
            RawMethod::Delegation { address } => {
                Ok(InspectionMethod::Delegation(Address::parse(&address)?))
            }
            RawMethod::ContractCall {
                to,
                abi,
                function,
                args,
            } => {
                let address = Address::parse(&to)?;
                if abi.len() > 2 * 1024 * 1024 || function.len() > 256 || args.len() > 64 {
                    return Err(StructuredError::new(
                        ErrorCode::InvalidRequest,
                        "contract call ABI, function, or arguments exceed limits",
                    ));
                }
                Ok(InspectionMethod::ContractCall {
                    to: address,
                    abi,
                    function,
                    args,
                })
            }
        }
    }
}

/// The domain owns the read-only method boundary; arbitrary RPC names can
/// never reach the executor. Wire names also make plans self-describing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RpcReadMethod {
    #[serde(rename = "txpool_contentFrom")]
    TxpoolContentFrom,
    #[serde(rename = "eth_chainId")]
    ChainId,
    #[serde(rename = "eth_blockNumber")]
    BlockNumber,
    #[serde(rename = "eth_gasPrice")]
    GasPrice,
    #[serde(rename = "eth_maxPriorityFeePerGas")]
    PriorityFee,
    #[serde(rename = "eth_getBalance")]
    Balance,
    #[serde(rename = "eth_getTransactionCount")]
    TransactionCount,
    #[serde(rename = "eth_getBlockByNumber")]
    BlockByNumber,
    #[serde(rename = "eth_getBlockByHash")]
    BlockByHash,
    #[serde(rename = "eth_getTransactionByHash")]
    Transaction,
    #[serde(rename = "eth_getTransactionReceipt")]
    Receipt,
    #[serde(rename = "eth_getLogs")]
    Logs,
    #[serde(rename = "eth_call")]
    Call,
    #[serde(rename = "eth_estimateGas")]
    EstimateGas,
    #[serde(rename = "eth_getCode")]
    Code,
    #[serde(rename = "eth_getStorageAt")]
    Storage,
    #[serde(rename = "web3_clientVersion")]
    ClientVersion,
    #[serde(rename = "net_version")]
    NetworkVersion,
}

impl RpcReadMethod {
    pub fn parse(method: &str) -> Result<Self, StructuredError> {
        serde_json::from_value(Value::String(method.to_string())).map_err(|_| {
            StructuredError::new(
                ErrorCode::Unsupported,
                "RPC read method is unsupported or has an external effect",
            )
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TxpoolContentFrom => "txpool_contentFrom",
            Self::ChainId => "eth_chainId",
            Self::BlockNumber => "eth_blockNumber",
            Self::GasPrice => "eth_gasPrice",
            Self::PriorityFee => "eth_maxPriorityFeePerGas",
            Self::Balance => "eth_getBalance",
            Self::TransactionCount => "eth_getTransactionCount",
            Self::BlockByNumber => "eth_getBlockByNumber",
            Self::BlockByHash => "eth_getBlockByHash",
            Self::Transaction => "eth_getTransactionByHash",
            Self::Receipt => "eth_getTransactionReceipt",
            Self::Logs => "eth_getLogs",
            Self::Call => "eth_call",
            Self::EstimateGas => "eth_estimateGas",
            Self::Code => "eth_getCode",
            Self::Storage => "eth_getStorageAt",
            Self::ClientVersion => "web3_clientVersion",
            Self::NetworkVersion => "net_version",
        }
    }
}

/// Deterministic behavior script for the fake adapter. It is engine input,
/// validated like any other untrusted request field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Scenario {
    Success {
        delay_ms: u64,
        /// Hex quantity string the RPC "result" field carries.
        value_hex: String,
        chain_id: String,
    },
    RpcError {
        delay_ms: u64,
        code: i64,
        message: String,
        chain_id: String,
    },
    Malformed {
        delay_ms: u64,
        /// Raw (invalid) response body the adapter will surface.
        body: String,
        chain_id: String,
    },
    Hang {
        chain_id: String,
    },
}

const MAX_DELAY_MS: u64 = 60_000;
const MAX_VALUE_HEX_LEN: usize = 2_097_152;
const MAX_MESSAGE_LEN: usize = 256;
const MAX_BODY_LEN: usize = 262_144;
fn validate_quantity(
    label: &str,
    value: &str,
    max_hex_digits: usize,
) -> Result<(), StructuredError> {
    let ok = value.starts_with("0x")
        && value.len() >= 3
        && value.len() <= 2 + max_hex_digits
        && value[2..].bytes().all(|b| b.is_ascii_hexdigit());
    if ok {
        Ok(())
    } else {
        Err(StructuredError::new(
            ErrorCode::InvalidScenario,
            format!(
                "{label} must be a 0x-prefixed hex quantity of at most {max_hex_digits} digits"
            ),
        ))
    }
}

impl Scenario {
    pub fn validate(&self) -> Result<(), StructuredError> {
        match self {
            Scenario::Success {
                delay_ms,
                value_hex,
                chain_id,
            } => {
                if *delay_ms > MAX_DELAY_MS {
                    return Err(too_large("delay_ms", MAX_DELAY_MS));
                }
                validate_quantity("value_hex", value_hex, MAX_VALUE_HEX_LEN)?;
                validate_quantity("chain_id", chain_id, 8)?;
            }
            Scenario::RpcError {
                delay_ms,
                message,
                chain_id,
                ..
            } => {
                if *delay_ms > MAX_DELAY_MS {
                    return Err(too_large("delay_ms", MAX_DELAY_MS));
                }
                if message.len() > MAX_MESSAGE_LEN {
                    return Err(too_large("message", MAX_MESSAGE_LEN as u64));
                }
                validate_quantity("chain_id", chain_id, 8)?;
            }
            Scenario::Malformed {
                delay_ms,
                body,
                chain_id,
            } => {
                if *delay_ms > MAX_DELAY_MS {
                    return Err(too_large("delay_ms", MAX_DELAY_MS));
                }
                if body.len() > MAX_BODY_LEN {
                    return Err(too_large("body", MAX_BODY_LEN as u64));
                }
                validate_quantity("chain_id", chain_id, 8)?;
            }
            Scenario::Hang { chain_id } => {
                validate_quantity("chain_id", chain_id, 8)?;
            }
        }
        Ok(())
    }

    pub fn chain_id(&self) -> &str {
        match self {
            Scenario::Success { chain_id, .. }
            | Scenario::RpcError { chain_id, .. }
            | Scenario::Malformed { chain_id, .. }
            | Scenario::Hang { chain_id } => chain_id,
        }
    }
}

fn too_large(field: &str, max: u64) -> StructuredError {
    StructuredError::new(
        ErrorCode::InvalidScenario,
        format!("scenario field {field} exceeds the prototype limit of {max}"),
    )
}

fn fingerprint10(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    let hexed = hex::encode(digest);
    format!("cred-{}", &hexed[..10])
}

/// A validated endpoint split into its credential-free canonical form and a
/// diagnostic display form.
///
/// `canonical` replaces credential material with a stable non-secret marker —
/// a Connection Credential is not part of the input snapshot (phase-01 §6),
/// so the plan digest and record stay stable when only the credential changes.
/// `display` marks where credentials appeared with irreversible
/// fingerprints, preserving diagnosability without exposing material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedEndpoint {
    pub canonical: String,
    pub display: String,
    /// The raw URL, handed to the adapter instance only; never persisted.
    pub raw: String,
    /// Exact runtime-only values scrubbed from any untrusted node response.
    pub redactions: Vec<String>,
}

/// Validate a public endpoint template and inject an explicitly separate
/// session credential. Embedded userinfo is never accepted. A credential,
/// when supplied, requires exactly one `{credential}` placeholder. Every
/// other path/query byte is explicitly classified as public input; this
/// boundary does not guess secrets from parameter-name denylists.
pub fn prepare_endpoint(
    endpoint_template: &str,
    credential: Option<&str>,
) -> Result<PreparedEndpoint, StructuredError> {
    const MAX_ENDPOINT_BYTES: usize = 8 * 1024;
    const MARKER: &str = "__bk_session_credential__";
    if endpoint_template.is_empty() || endpoint_template.len() > MAX_ENDPOINT_BYTES {
        return Err(StructuredError::new(
            ErrorCode::InvalidEndpoint,
            "endpoint template must be 1..=8192 bytes",
        )
        .with_detail(json!({ "length": endpoint_template.len() })));
    }
    let placeholder_count = endpoint_template.matches("{credential}").count();
    let (canonical_input, raw_input, redactions) = match credential {
        Some("") => {
            return Err(StructuredError::new(
                ErrorCode::InvalidEndpoint,
                "credential must not be empty",
            ));
        }
        Some(secret) if placeholder_count == 1 => {
            let encoded: String = url::form_urlencoded::byte_serialize(secret.as_bytes()).collect();
            let json_literal = serde_json::to_string(secret).map_err(|_| {
                StructuredError::new(
                    ErrorCode::InvalidEndpoint,
                    "credential could not be encoded safely",
                )
            })?;
            let json_escaped = json_literal
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
                .unwrap_or(json_literal.as_str())
                .to_string();
            (
                endpoint_template.replace("{credential}", MARKER),
                endpoint_template.replace("{credential}", &encoded),
                vec![secret.to_string(), encoded, json_escaped],
            )
        }
        Some(_) => {
            return Err(StructuredError::new(
                ErrorCode::InvalidEndpoint,
                "a separate credential requires exactly one {credential} placeholder",
            ));
        }
        None if placeholder_count > 0 => {
            return Err(StructuredError::new(
                ErrorCode::InvalidEndpoint,
                "endpoint template requires a session credential",
            ));
        }
        None => (
            endpoint_template.to_string(),
            endpoint_template.to_string(),
            Vec::new(),
        ),
    };

    let mut parsed = url::Url::parse(&canonical_input).map_err(|reason| {
        StructuredError::new(
            ErrorCode::InvalidEndpoint,
            "endpoint must be an absolute http(s) URL",
        )
        .with_detail(json!({ "reason": reason.to_string() }))
    })?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(StructuredError::new(
            ErrorCode::InvalidEndpoint,
            "endpoint scheme must be http or https",
        ));
    }
    let Some(host) = parsed.host_str() else {
        return Err(StructuredError::new(
            ErrorCode::InvalidEndpoint,
            "endpoint has no host",
        ));
    };
    if host.is_empty() {
        return Err(StructuredError::new(
            ErrorCode::InvalidEndpoint,
            "endpoint host is empty",
        ));
    }

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(StructuredError::new(
            ErrorCode::InvalidEndpoint,
            "userinfo credentials are forbidden; provide the credential separately",
        ));
    }
    for (name, value) in parsed.query_pairs() {
        if matches!(
            name.to_ascii_lowercase().replace('-', "_").as_str(),
            "apikey"
                | "api_key"
                | "key"
                | "token"
                | "access_token"
                | "auth"
                | "authorization"
                | "password"
                | "secret"
                | "x_api_key"
        ) && (credential.is_none() || value != MARKER)
        {
            return Err(StructuredError::new(
                ErrorCode::InvalidEndpoint,
                "RPC authentication must use a separate session credential and a {credential} placeholder",
            ));
        }
    }
    let segments: Vec<_> = parsed
        .path()
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    if segments.windows(2).any(|pair| {
        (pair[0].eq_ignore_ascii_case("v2") || pair[0].eq_ignore_ascii_case("v3"))
            && (credential.is_none() || pair[1] != MARKER)
    }) {
        return Err(StructuredError::new(
            ErrorCode::InvalidEndpoint,
            "RPC provider path credentials must use a separate session credential",
        ));
    }
    parsed.set_fragment(None);
    let canonical = parsed.to_string();
    let display = credential
        .map(|secret| canonical.replace(MARKER, &fingerprint10(secret)))
        .unwrap_or_else(|| canonical.clone());

    Ok(PreparedEndpoint {
        canonical,
        display,
        raw: raw_input,
        redactions,
    })
}

/// Which adapter should execute the request, before validation.
#[derive(Debug, Clone, PartialEq)]
pub enum RawAdapterSpec {
    Fake {
        scenario: Scenario,
    },
    JsonRpc {
        endpoint: String,
        /// Opaque reference into the Native Core's session-only credential
        /// vault. The secret itself never crosses this general request seam.
        credential_ref: Option<String>,
    },
}

/// Immutable, non-secret statement of what the engine intends to execute.
/// The digest is taken over the canonical JSON of this value: any semantic
/// input or network-context change must produce a new digest. Credentials and
/// their opaque session references are excluded by design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreparedPlan {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_request_id: Option<String>,
    pub adapter_kind: super::operation::AdapterKind,
    pub endpoint: String,
    pub method: InspectionMethod,
    pub expected_network: Option<String>,
}

pub fn normalize_network(value: &str) -> Result<String, StructuredError> {
    let value = value.trim().to_ascii_lowercase();
    value
        .strip_prefix("0x")
        .filter(|digits| !digits.is_empty() && digits.len() <= 16)
        .and_then(|digits| u64::from_str_radix(digits, 16).ok())
        .map(|network| format!("0x{network:x}"))
        .ok_or_else(|| {
            StructuredError::new(
                ErrorCode::InvalidRequest,
                "expected network must be a hexadecimal uint64",
            )
        })
}

impl PreparedPlan {
    /// Canonical JSON encoding used for the digest. Field order is fixed by
    /// the struct declaration; values contain no credentials.
    pub fn canonical_json(&self) -> Result<String, StructuredError> {
        serde_json::to_string(self).map_err(|reason| {
            StructuredError::new(ErrorCode::Storage, "canonical plan serialization failed")
                .with_detail(json!({ "reason": reason.to_string() }))
        })
    }
}

/// SHA-256 of the canonical form, hex encoded.
pub fn digest_hex(canonical: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(canonical.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn plan_value(plan: &PreparedPlan) -> Result<Value, StructuredError> {
    serde_json::to_value(plan).map_err(|reason| {
        StructuredError::new(ErrorCode::Storage, "plan snapshot serialization failed")
            .with_detail(json!({ "reason": reason.to_string() }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(endpoint: &str, method: InspectionMethod, expected: Option<&str>) -> PreparedPlan {
        PreparedPlan {
            batch_request_id: None,
            adapter_kind: super::super::operation::AdapterKind::JsonRpc,
            endpoint: endpoint.to_string(),
            method,
            expected_network: expected.map(str::to_string),
        }
    }

    #[test]
    fn digest_changes_when_inputs_change() {
        let a1 = plan("https://a.test/rpc", InspectionMethod::ChainId, None);
        let a2 = plan("https://a.test/rpc", InspectionMethod::ChainId, None);
        let host = plan("https://b.test/rpc", InspectionMethod::ChainId, None);
        let method = plan(
            "https://a.test/rpc",
            InspectionMethod::Balance(
                Address::parse("0x1111111111111111111111111111111111111111").unwrap(),
            ),
            None,
        );
        let expected = plan("https://a.test/rpc", InspectionMethod::ChainId, Some("0x1"));

        let d = |p: &PreparedPlan| digest_hex(&p.canonical_json().unwrap());
        assert_eq!(d(&a1), d(&a2));
        assert_ne!(d(&a1), d(&host));
        assert_ne!(d(&a1), d(&method));
        assert_ne!(d(&a1), d(&expected));
    }

    #[test]
    fn digest_ignores_credential_only_differences() {
        let template = "https://rpc.test/x?apikey={credential}&block=1";
        let n1 = prepare_endpoint(template, Some("abc")).unwrap();
        let n2 = prepare_endpoint(template, Some("xyz")).unwrap();
        let p1 = plan(&n1.canonical, InspectionMethod::ChainId, None);
        let p2 = plan(&n2.canonical, InspectionMethod::ChainId, None);
        assert_eq!(
            digest_hex(&p1.canonical_json().unwrap()),
            digest_hex(&p2.canonical_json().unwrap())
        );
    }

    #[test]
    fn prepare_endpoint_injects_and_redacts_an_explicit_credential() {
        let prepared = prepare_endpoint(
            "https://rpc.example.test:8545/rpc?apikey={credential}&block=7",
            Some("TOPSECRET"),
        )
        .unwrap();
        assert_eq!(
            prepared.raw,
            "https://rpc.example.test:8545/rpc?apikey=TOPSECRET&block=7"
        );
        assert!(prepared.canonical.contains("__bk_session_credential__"));
        assert!(prepared.display.contains("apikey=cred-"));
        assert!(prepared.display.contains("block=7"));
        assert!(!prepared.display.contains("TOPSECRET"));
        assert!(prepared.redactions.iter().any(|value| value == "TOPSECRET"));
    }

    #[test]
    fn prepare_endpoint_rejects_embedded_or_ambiguous_credentials() {
        assert!(prepare_endpoint("https://alice:secret@rpc.test", None).is_err());
        assert!(prepare_endpoint("https://rpc.test/{credential}", None).is_err());
    }

    #[test]
    fn prepare_endpoint_rejects_non_http_schemes() {
        assert!(prepare_endpoint("ftp://rpc.test/x", None).is_err());
        assert!(prepare_endpoint("not a url", None).is_err());
        assert!(prepare_endpoint("http://", None).is_err());
        assert!(prepare_endpoint(&format!("https://rpc.test/{}", "x".repeat(8192)), None).is_err());
    }

    #[test]
    fn addresses_are_validated() {
        assert!(Address::parse("0x1111111111111111111111111111111111111111").is_ok());
        assert!(Address::parse("0xABCdef0123456789ABCdef0123456789ABCdef01").is_ok());
        assert!(Address::parse("0x123").is_err());
        assert!(Address::parse("1111111111111111111111111111111111111111").is_err());
        assert!(Address::parse("0xzz11111111111111111111111111111111111111").is_err());
    }

    #[test]
    fn scenarios_are_bounded() {
        assert!(
            Scenario::Success {
                delay_ms: 10,
                value_hex: "0x1".to_string(),
                chain_id: "0x1".to_string(),
            }
            .validate()
            .is_ok()
        );
        assert!(
            Scenario::Success {
                delay_ms: 10,
                value_hex: "nope".to_string(),
                chain_id: "0x1".to_string(),
            }
            .validate()
            .is_err()
        );
        assert!(
            Scenario::Hang {
                chain_id: "0x123456789".to_string()
            }
            .validate()
            .is_err()
        );
    }
    #[test]
    fn embedded_authentication_is_never_accepted_as_a_durable_endpoint() {
        for endpoint in [
            "https://rpc.test?apikey=not-a-real-key",
            "https://rpc.test?TOKEN=not-a-real-key",
            "https://rpc.test/v3/not-a-real-key",
            "https://rpc.test/V3/not-a-real-key",
        ] {
            assert!(prepare_endpoint(endpoint, None).is_err());
        }
        assert!(
            prepare_endpoint(
                "https://rpc.test?apikey={credential}",
                Some("synthetic-session-token")
            )
            .is_ok()
        );
    }
}
