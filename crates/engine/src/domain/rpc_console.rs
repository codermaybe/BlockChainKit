//! Explicit raw JSON-RPC work. Unknown methods never inherit read semantics.
use super::{
    error::{StructuredError, invalid_request},
    operation::{EffectClass, OperationRecord, OperationState, Transition, advance},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_PARAMS_BYTES: usize = 64 * 1024;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DescribeRpcConsoleRequest {
    pub method: String,
    pub params_json: String,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartRpcConsoleRequest {
    pub request_id: String,
    pub endpoint: String,
    pub credential_ref: Option<String>,
    pub expected_network: String,
    pub method: String,
    /// Text prevents JavaScript from rounding nonstandard numeric parameters.
    pub params_json: String,
    pub confirmed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RpcConsoleDescription {
    pub method: String,
    pub params_json: String,
    pub request_json: String,
    pub effect_class: EffectClass,
    pub requires_confirmation: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RpcConsolePlan {
    pub kind: String,
    pub endpoint: String,
    pub expected_network: String,
    pub request: RpcConsoleDescription,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RpcConsoleResult {
    pub elapsed_ms: u64,
    pub response_bytes: u64,
    pub response_json: Option<String>,
    pub response_preview: String,
    /// True if credential-safe evidence was reconstructed rather than literal wire bytes.
    pub decoded_form: bool,
}

pub fn describe(
    request: DescribeRpcConsoleRequest,
) -> Result<RpcConsoleDescription, StructuredError> {
    let method = request.method.trim();
    if method.is_empty()
        || method.len() > 128
        || !method
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        || !method.as_bytes()[0].is_ascii_alphabetic()
    {
        return Err(invalid_request(
            "RPC method must be 1..=128 ASCII letters, digits or underscores",
        ));
    }
    let lower = method.to_ascii_lowercase();
    // Signing, key custody and transaction submission belong to Transaction Lab.
    if lower.starts_with("personal_")
        || lower.starts_with("wallet_")
        || lower.starts_with("eth_sign")
        || lower.starts_with("eth_send")
        || lower.contains("sendrawtransaction")
        || lower.contains("sendtransaction")
        || lower.contains("sendunsignedtransaction")
        || lower.contains("privatekey")
        || lower.contains("importkey")
        || lower.contains("dumpkey")
        || lower == "anvil_dumpstate"
        || lower == "anvil_loadstate"
    {
        return Err(invalid_request(
            "Signing, key export/import and transaction broadcasting require the transaction workflow",
        ));
    }
    if request.params_json.len() > MAX_PARAMS_BYTES {
        return Err(invalid_request("RPC parameters exceed the 64 KiB limit"));
    }
    let params: Value = serde_json::from_str(&request.params_json)
        .map_err(|_| invalid_request("RPC parameters must be valid JSON"))?;
    if !params.is_array() {
        return Err(invalid_request("RPC parameters must be a JSON array"));
    }
    let effect_class = match method {
        "web3_clientVersion"
        | "web3_sha3"
        | "net_version"
        | "net_listening"
        | "net_peerCount"
        | "eth_chainId"
        | "eth_syncing"
        | "eth_blockNumber"
        | "eth_gasPrice"
        | "eth_accounts"
        | "eth_maxPriorityFeePerGas"
        | "eth_feeHistory"
        | "eth_getBalance"
        | "eth_getCode"
        | "eth_getStorageAt"
        | "eth_getTransactionCount"
        | "eth_call"
        | "eth_estimateGas"
        | "eth_simulateV1"
        | "eth_createAccessList"
        | "eth_getProof"
        | "eth_getBlockByHash"
        | "eth_getBlockByNumber"
        | "eth_getBlockTransactionCountByHash"
        | "eth_getBlockTransactionCountByNumber"
        | "eth_getTransactionByHash"
        | "eth_getTransactionByBlockHashAndIndex"
        | "eth_getTransactionByBlockNumberAndIndex"
        | "eth_getTransactionReceipt"
        | "eth_getBlockReceipts"
        | "eth_getLogs"
        | "eth_getUncleByBlockHashAndIndex"
        | "eth_getUncleByBlockNumberAndIndex"
        | "eth_getUncleCountByBlockHash"
        | "eth_getUncleCountByBlockNumber"
        | "debug_traceTransaction"
        | "debug_traceCall"
        | "debug_traceBlockByNumber"
        | "debug_traceBlockByHash"
        | "debug_getRawHeader"
        | "debug_getRawBlock"
        | "debug_getRawTransaction"
        | "debug_getRawReceipts"
        | "trace_transaction"
        | "trace_block"
        | "trace_call"
        | "trace_filter"
        | "txpool_contentFrom"
        | "txpool_content"
        | "txpool_status"
        | "txpool_inspect"
        | "anvil_nodeInfo"
        | "anvil_metadata" => EffectClass::Read,
        _ if method.starts_with("anvil_")
            || method.starts_with("hardhat_")
            || method.starts_with("evm_")
            || method.starts_with("miner_")
            || method.starts_with("admin_") =>
        {
            EffectClass::NodeAdministration
        }
        _ => EffectClass::Unknown,
    };
    let params_json = serde_json::to_string_pretty(&params)
        .map_err(|_| invalid_request("RPC parameters cannot be represented"))?;
    let request_json = serde_json::to_string_pretty(&serde_json::json!({
        "jsonrpc":"2.0", "id":1, "method":method, "params":params,
    }))
    .map_err(|_| invalid_request("RPC request cannot be represented"))?;
    Ok(RpcConsoleDescription {
        method: method.into(),
        params_json,
        request_json,
        effect_class,
        requires_confirmation: effect_class != EffectClass::Read,
    })
}

pub fn is_rpc_console(record: &OperationRecord) -> bool {
    record.plan_snapshot.get("kind").and_then(Value::as_str) == Some("rpc_console")
}

/// A node administration request is finite but may have reached the node.
/// Its dispatch checkpoint cannot become Cancelled/Interrupted on a lost reply.
pub fn advance_console(
    from: OperationState,
    transition: Transition,
) -> Result<OperationState, StructuredError> {
    use OperationState as S;
    use Transition as T;
    match (from, transition) {
        (S::Running, T::BeginBroadcast) => Ok(S::Broadcasting),
        (S::Broadcasting, T::Succeed) => Ok(S::Succeeded),
        (S::Broadcasting, T::Unknown) => Ok(S::Indeterminate),
        // Recovery is allowed to retain uncertainty, never to repeat execution.
        (S::Indeterminate, T::Interrupt | T::Unknown) => Ok(S::Indeterminate),
        _ => advance(from, transition),
    }
}

#[derive(Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DevNodeAction {
    IncreaseTime {
        seconds: String,
    },
    SetBalance {
        address: String,
        ether: String,
    },
    SetStorage {
        address: String,
        slot: String,
        value: String,
    },
    Snapshot,
    Revert {
        snapshot_id: String,
    },
    Mine,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartDevNodeRequest {
    pub request_id: String,
    pub endpoint: String,
    pub expected_network: String,
    pub action: DevNodeAction,
    /// The explicitly labelled shortcut click authorizes exactly this action.
    pub confirmed: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectRpcJsonRequest {
    pub json: String,
}
#[derive(Debug, Serialize)]
pub struct RpcJsonSegment {
    pub text: String,
    pub path: Option<String>,
    pub decimal: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct RpcJsonPresentation {
    pub formatted_json: String,
    pub segments: Vec<RpcJsonSegment>,
}
