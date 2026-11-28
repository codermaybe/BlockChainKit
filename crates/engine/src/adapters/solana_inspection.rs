use crate::{
    domain::solana::base58_32,
    ports::{
        chain::ChainCallError,
        solana::{SolanaCall, SolanaValue},
    },
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
fn malformed(reason: &str) -> ChainCallError {
    ChainCallError::Malformed {
        reason: reason.into(),
        raw: String::new(),
    }
}
fn uint(value: &Value) -> Result<String, ChainCallError> {
    value
        .as_u64()
        .map(|v| v.to_string())
        .ok_or_else(|| malformed("Solana quantity must be a u64 integer"))
}

pub(super) fn decode(call: &SolanaCall, result: &Value) -> Result<SolanaValue, ChainCallError> {
    let value = match call {
        SolanaCall::InspectAccount { pubkey } => {
            let slot = uint(&result["context"]["slot"])?;
            let account = result
                .get("value")
                .ok_or_else(|| malformed("account response is missing value"))?;
            if account.is_null() {
                json!({"kind":"account","pubkey":pubkey,"exists":false,"slot":slot})
            } else {
                let owner = account["owner"]
                    .as_str()
                    .ok_or_else(|| malformed("account owner is missing"))?;
                if base58_32(owner).is_err() {
                    return Err(malformed("invalid account owner"));
                }
                let lamports = uint(&account["lamports"])?;
                let executable = account["executable"]
                    .as_bool()
                    .ok_or_else(|| malformed("account executable flag is missing"))?;
                let data = account["data"]
                    .as_array()
                    .filter(|data| data.len() == 2 && data[1] == "base64")
                    .ok_or_else(|| malformed("expected base64 account data"))?;
                let bytes = STANDARD
                    .decode(
                        data[0]
                            .as_str()
                            .ok_or_else(|| malformed("invalid base64 account data"))?,
                    )
                    .map_err(|_| malformed("invalid base64 account data"))?;
                if let Some(space) = account.get("space")
                    && space.as_u64() != Some(bytes.len() as u64)
                {
                    return Err(malformed(
                        "account space does not match decoded data length",
                    ));
                }
                json!({"kind":"account","pubkey":pubkey,"exists":true,"slot":slot,"owner":owner,"lamports":lamports,"executable":executable,"data_length":bytes.len().to_string()})
            }
        }
        SolanaCall::SignatureStatus { .. } => {
            let context_slot = uint(&result["context"]["slot"])?;
            let items = result["value"]
                .as_array()
                .filter(|items| items.len() == 1)
                .ok_or_else(|| malformed("expected one signature status"))?;
            let status = &items[0];
            if status.is_null() {
                json!({"found":false,"context_slot":context_slot})
            } else {
                let slot = uint(&status["slot"])?;
                let state = status["confirmationStatus"]
                    .as_str()
                    .filter(|s| matches!(*s, "processed" | "confirmed" | "finalized"))
                    .ok_or_else(|| malformed("invalid confirmation status"))?;
                let err = status
                    .get("err")
                    .ok_or_else(|| malformed("missing transaction error field"))?;
                json!({"found":true,"context_slot":context_slot,"slot":slot,"confirmation_status":state,"error":err})
            }
        }
        SolanaCall::InspectTransaction { signature } => {
            if result.is_null() {
                json!({"kind":"transaction","signature":signature,"available":false})
            } else {
                let slot = uint(&result["slot"])?;
                if result["transaction"]["signatures"][0].as_str() != Some(signature) {
                    return Err(malformed("transaction signature differs from the request"));
                }
                let meta = result
                    .get("meta")
                    .ok_or_else(|| malformed("missing transaction metadata"))?;
                if meta.is_null() {
                    json!({"kind":"transaction","signature":signature,"available":true,"slot":slot,"metadata_available":false})
                } else {
                    let fee = uint(&meta["fee"])?;
                    let error = meta
                        .get("err")
                        .ok_or_else(|| malformed("missing transaction execution status"))?;
                    let log_value = meta
                        .get("logMessages")
                        .ok_or_else(|| malformed("missing transaction logs field"))?;
                    let logs: &[Value] = if log_value.is_null() {
                        &[]
                    } else {
                        log_value
                            .as_array()
                            .ok_or_else(|| malformed("transaction logs must be an array or null"))?
                    };
                    let mut bytes = 0;
                    let mut shown = Vec::new();
                    for log in logs {
                        let text = log
                            .as_str()
                            .ok_or_else(|| malformed("transaction log must be a string"))?;
                        if shown.len() < 2048 && bytes + text.len() <= 128 * 1024 {
                            shown.push(text);
                            bytes += text.len();
                        } else {
                            break;
                        }
                    }
                    let compute_units = meta.get("computeUnitsConsumed").map(uint).transpose()?;
                    json!({"kind":"transaction","signature":signature,"available":true,"metadata_available":true,"slot":slot,"fee_lamports":fee,"execution_success":error.is_null(),"error":error,"compute_units":compute_units,"logs":shown,"logs_available":!log_value.is_null(),"logs_total":logs.len(),"logs_truncated":shown.len()<logs.len()})
                }
            }
        }
        _ => return Err(malformed("unsupported Solana inspection projection")),
    };
    Ok(SolanaValue::Inspection(value))
}
