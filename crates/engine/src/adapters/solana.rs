//! Strict Solana JSON-RPC adapter; exact quantities, explicit programs and bounded accounts.
use super::{credential_guard::CredentialGuard, evmjson::parse_response, http::HttpTransport};
use crate::{
    domain::solana::{
        MAX_TOKEN_ACCOUNTS, MintMetadata, TOKEN_2022_PROGRAM, TOKEN_PROGRAM, TokenProgram,
        base58_32,
    },
    ports::{
        chain::{ChainCallError, RawResponse},
        solana::{
            SolanaCall, SolanaConnection, SolanaEvidence, SolanaFactory, SolanaPort, SolanaValue,
        },
    },
};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};
pub struct HttpSolanaFactory;
struct HttpSolana {
    http: HttpTransport,
    connection: SolanaConnection,
    guard: CredentialGuard,
}
impl SolanaFactory for HttpSolanaFactory {
    fn create(
        &self,
        connection: SolanaConnection,
        timeout: Duration,
        max_response_bytes: u64,
    ) -> Result<Box<dyn SolanaPort>, ChainCallError> {
        Ok(Box::new(HttpSolana {
            http: HttpTransport::new(timeout, max_response_bytes)?,
            guard: CredentialGuard::new(connection.redactions.clone()),
            connection,
        }))
    }
}
fn malformed(reason: &str) -> ChainCallError {
    ChainCallError::Malformed {
        reason: reason.into(),
        raw: String::new(),
    }
}
fn uint(value: &Value) -> Result<u64, ChainCallError> {
    value
        .as_u64()
        .ok_or_else(|| malformed("Solana quantity must be an exact unsigned u64 JSON integer"))
}
fn string(value: &Value) -> Result<&str, ChainCallError> {
    value
        .as_str()
        .ok_or_else(|| malformed("Solana field must be a string"))
}
fn pubkey(value: &Value) -> Result<String, ChainCallError> {
    let text = string(value)?;
    if text.trim() != text {
        return Err(malformed(
            "Solana response base58 values cannot contain whitespace",
        ));
    }
    base58_32(text)
        .map_err(|_| malformed("Solana response contains an invalid 32-byte base58 value"))
}
fn program(value: &Value) -> Result<TokenProgram, ChainCallError> {
    match string(value)? {
        TOKEN_PROGRAM => Ok(TokenProgram::Token),
        TOKEN_2022_PROGRAM => Ok(TokenProgram::Token2022),
        _ => Err(ChainCallError::Transport {
            kind: "unsupported_token_program",
            status: None,
            note: "unsupported token program".into(),
        }),
    }
}
fn account<'a>(
    value: &'a Value,
    expected_program: &TokenProgram,
    kind: &str,
) -> Result<&'a Value, ChainCallError> {
    if value["executable"] != false
        || value["owner"] != expected_program.address()
        || value["data"]["program"] != expected_program.parsed_name()
        || value["data"]["parsed"]["type"] != kind
    {
        return Err(malformed(
            "Solana account program or parsed type does not match the frozen asset",
        ));
    }
    value["data"]["parsed"]["info"]
        .as_object()
        .ok_or_else(|| malformed("Solana parsed account info is missing"))?;
    Ok(&value["data"]["parsed"]["info"])
}
fn decode(call: &SolanaCall, result: &Value) -> Result<SolanaValue, ChainCallError> {
    match call {
        SolanaCall::InspectAccount { .. }
        | SolanaCall::InspectTransaction { .. }
        | SolanaCall::SignatureStatus { .. } => super::solana_inspection::decode(call, result),
        SolanaCall::Genesis => Ok(SolanaValue::Genesis(pubkey(result)?)),
        SolanaCall::Balance { .. } => Ok(SolanaValue::Balance {
            slot: uint(&result["context"]["slot"])?.to_string(),
            amount: uint(&result["value"])?.to_string(),
            account_count: None,
            program: None,
        }),
        SolanaCall::Mint { mint } => {
            let slot = uint(&result["context"]["slot"])?;
            let value = &result["value"];
            let program = program(&value["owner"])?;
            let info = account(value, &program, "mint")?;
            if info["isInitialized"] != true {
                return Err(malformed("SPL mint is not initialized"));
            }
            let decimals = u8::try_from(uint(&info["decimals"])?)
                .map_err(|_| malformed("mint decimals exceed uint8"))?;
            Ok(SolanaValue::Mint(MintMetadata {
                mint: mint.clone(),
                program,
                decimals,
                slot: slot.to_string(),
            }))
        }
        SolanaCall::TokenAccounts { owner, metadata } => {
            let slot = uint(&result["context"]["slot"])?;
            let min_slot = metadata
                .slot
                .parse::<u64>()
                .map_err(|_| malformed("frozen mint slot is invalid"))?;
            if slot < min_slot {
                return Err(malformed(
                    "token account response precedes the verified mint slot",
                ));
            }
            let items = result["value"]
                .as_array()
                .ok_or_else(|| malformed("token account result must be an array"))?;
            if items.len() > MAX_TOKEN_ACCOUNTS {
                return Err(ChainCallError::TooLarge {
                    size: items.len() as u64,
                    limit: MAX_TOKEN_ACCOUNTS as u64,
                });
            }
            let mut seen = HashSet::new();
            let mut total = 0_u128;
            for item in items {
                if !seen.insert(pubkey(&item["pubkey"])?) {
                    return Err(malformed("duplicate token accounts are not counted twice"));
                }
                let info = account(&item["account"], &metadata.program, "account")?;
                if pubkey(&info["mint"])? != metadata.mint
                    || pubkey(&info["owner"])? != *owner
                    || uint(&info["tokenAmount"]["decimals"])? != u64::from(metadata.decimals)
                    || !matches!(info["state"].as_str(), Some("initialized" | "frozen"))
                {
                    return Err(malformed(
                        "token account owner, mint, state or decimals do not match the query",
                    ));
                }
                let amount = string(&info["tokenAmount"]["amount"])?;
                if amount.is_empty()
                    || amount.len() > 20
                    || !amount.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err(malformed("SPL amount must be a decimal u64 string"));
                }
                let amount = amount
                    .parse::<u64>()
                    .map_err(|_| malformed("SPL amount exceeds u64"))?;
                total = total
                    .checked_add(u128::from(amount))
                    .ok_or_else(|| malformed("SPL balance sum overflowed"))?;
            }
            Ok(SolanaValue::Balance {
                slot: slot.to_string(),
                amount: total.to_string(),
                account_count: Some(items.len() as u32),
                program: Some(metadata.program.clone()),
            })
        }
    }
}
#[async_trait]
impl SolanaPort for HttpSolana {
    async fn read(&self, call: SolanaCall) -> Result<SolanaEvidence, ChainCallError> {
        let request = json!({"jsonrpc":"2.0","id":1,"method":call.method(),"params":call.params()});
        let bytes = self
            .http
            .read(
                &self.connection.endpoint,
                Some(&request),
                self.guard.has_credential(),
            )
            .await?;
        let size = bytes.len() as u64;
        let body = String::from_utf8(bytes).map_err(|_| malformed("Solana body is not UTF-8"))?;
        let raw = if self.guard.has_credential() {
            self.guard.omitted_body()
        } else {
            &body
        };
        let result = parse_response(&body).map_err(|error| self.guard.scrub_error(error))?;
        if self.guard.json_conflicts_with_credential(&result) {
            return Err(ChainCallError::Malformed {
                reason: "Solana response conflicts with connection credential".into(),
                raw: self.guard.omitted_body().into(),
            });
        }
        let value = decode(&call, &result).map_err(|error| match error {
            ChainCallError::Malformed { reason, .. } => ChainCallError::Malformed {
                reason,
                raw: raw.into(),
            },
            ChainCallError::Transport {
                kind: "unsupported_token_program",
                status,
                ..
            } => ChainCallError::Transport {
                kind: "unsupported_token_program",
                status,
                note: raw.into(),
            },
            other => other,
        })?;
        // Protocol normalization and display metadata are checked while the key is confined here.
        let normalized = match &value {
            SolanaValue::Inspection(value) => value.clone(),
            SolanaValue::Genesis(hash) => json!({"genesis_hash":hash}),
            SolanaValue::Mint(metadata) => json!(metadata),
            SolanaValue::Balance {
                slot,
                amount,
                account_count,
                program,
            } => {
                json!({"slot":slot,"amount":amount,"account_count":account_count,"program":program})
            }
        };
        if self.guard.json_conflicts_with_credential(&normalized)
            || self
                .guard
                .json_conflicts_with_credential(&Value::String(normalized.to_string()))
        {
            return Err(ChainCallError::Malformed {
                reason: "normalized Solana value conflicts with credential".into(),
                raw: self.guard.omitted_body().into(),
            });
        }
        Ok(SolanaEvidence {
            value,
            raw: RawResponse {
                body: raw.into(),
                size,
                decoded_form: self.guard.has_credential(),
            },
        })
    }
}
