//! EVM protocol preparation and session-only identities. The engine owns submission policy.
use super::evm_units::amount_units;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alloy_primitives::U256;
use alloy_signer_local::PrivateKeySigner;
use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::sync::Mutex;
use zeroize::Zeroizing;

use crate::domain::error::{ErrorCode, StructuredError};
use crate::domain::plan::Address;
use crate::domain::write::{SessionIdentity, TransactionFees, TransactionPlan, WriteIntent};
use crate::ports::chain::{ChainCallError, ChainPort};
use crate::ports::transactions::{
    SignedTransaction, TransactionEvidence, TransactionEvidenceSink, TransactionPort,
    WriteConnection,
};

use super::evm_abi::{decode_contract_result, encode_contract_call};
use super::rpc::JsonRpcChain;
pub(crate) mod advanced;
mod delegation;

const TOKEN_ABI: &str = r#"["function decimals() view returns (uint8)","function transfer(address,uint256) returns (bool)","function balanceOf(address) view returns (uint256)"]"#;

struct IdentityEntry {
    secret: Zeroizing<String>,
    address: String,
}

pub struct EvmTransactions {
    identities: Mutex<HashMap<String, IdentityEntry>>,
    timeout: Duration,
    max_response_bytes: u64,
}

impl EvmTransactions {
    pub fn new(timeout: Duration, max_response_bytes: u64) -> Self {
        Self {
            identities: Mutex::new(HashMap::new()),
            timeout,
            max_response_bytes,
        }
    }

    fn chain(&self, connection: &WriteConnection) -> Result<TransactionRpc, StructuredError> {
        JsonRpcChain::build(
            connection.endpoint.clone(),
            connection.redactions.clone(),
            self.timeout,
            self.max_response_bytes,
        )
        .map(|chain| TransactionRpc {
            chain,
            evidence: connection.evidence.clone(),
            timeout: self.timeout,
        })
        .map_err(rpc_error)
    }
}

fn invalid(message: &str) -> StructuredError {
    StructuredError::new(ErrorCode::InvalidRequest, message)
}

fn rpc_error(error: ChainCallError) -> StructuredError {
    crate::ports::chain::structured_error(&error)
}

struct TransactionRpc {
    chain: JsonRpcChain,
    evidence: Option<Arc<dyn TransactionEvidenceSink>>,
    timeout: Duration,
}
impl TransactionRpc {
    async fn emit(&self, evidence: TransactionEvidence) -> Result<(), StructuredError> {
        if let Some(sink) = &self.evidence {
            sink.record(evidence).await?;
        }
        Ok(())
    }
    async fn probe_identity(
        &self,
    ) -> Result<crate::ports::chain::IdentityObservation, StructuredError> {
        self.emit(TransactionEvidence::Request {
            method: "eth_chainId",
            params: json!([]),
        })
        .await?;
        let began = Instant::now();
        match tokio::time::timeout(self.timeout, self.chain.probe_identity())
            .await
            .unwrap_or(Err(ChainCallError::Timeout {
                after_ms: self.timeout.as_millis() as u64,
            })) {
            Ok(observed) => {
                self.emit(TransactionEvidence::Response {
                    method: "eth_chainId",
                    raw: observed.raw.clone(),
                    elapsed_ms: began.elapsed().as_millis() as u64,
                })
                .await?;
                self.emit(TransactionEvidence::Identity {
                    chain_id: observed.chain_id.clone(),
                })
                .await?;
                Ok(observed)
            }
            Err(error) => {
                self.emit(TransactionEvidence::Failure {
                    method: "eth_chainId",
                    error: error.clone(),
                    elapsed_ms: began.elapsed().as_millis() as u64,
                })
                .await?;
                Err(rpc_error(error))
            }
        }
    }
    fn safe_transaction_quantity(&self, value: &Value) -> Result<String, ChainCallError> {
        self.chain.safe_transaction_quantity(value)
    }
}
async fn call(
    chain: &TransactionRpc,
    method: &'static str,
    params: Value,
) -> Result<Value, StructuredError> {
    chain
        .chain
        .validate_decoded_value(&params.to_string())
        .map_err(rpc_error)?;
    chain
        .emit(TransactionEvidence::Request {
            method,
            params: params.clone(),
        })
        .await?;
    let began = Instant::now();
    match tokio::time::timeout(chain.timeout, chain.chain.call(method, params))
        .await
        .unwrap_or(Err(ChainCallError::Timeout {
            after_ms: chain.timeout.as_millis() as u64,
        })) {
        Ok((value, raw)) => {
            if let Err(error) = chain.chain.validate_decoded_value(&value.to_string()) {
                chain
                    .emit(TransactionEvidence::Failure {
                        method,
                        error: error.clone(),
                        elapsed_ms: began.elapsed().as_millis() as u64,
                    })
                    .await?;
                return Err(rpc_error(error));
            }
            chain
                .emit(TransactionEvidence::Response {
                    method,
                    raw,
                    elapsed_ms: began.elapsed().as_millis() as u64,
                })
                .await?;
            Ok(value)
        }
        Err(error) => {
            chain
                .emit(TransactionEvidence::Failure {
                    method,
                    error: error.clone(),
                    elapsed_ms: began.elapsed().as_millis() as u64,
                })
                .await?;
            Err(rpc_error(error))
        }
    }
}
fn quantity(chain: &TransactionRpc, value: &Value) -> Result<U256, StructuredError> {
    let decimal = chain.safe_transaction_quantity(value).map_err(rpc_error)?;
    U256::from_str_radix(&decimal, 10).map_err(|_| invalid("RPC quantity exceeds uint256"))
}

fn transaction_rpc(plan: &TransactionPlan) -> Result<Value, StructuredError> {
    if plan.envelope.is_some() {
        return super::transaction_rescue::rpc_transaction(plan, true);
    }
    let value = U256::from_str_radix(&plan.value, 10)
        .map_err(|_| invalid("transaction value is invalid"))?;
    Ok(
        json!({ "from": plan.from, "to": plan.to, "value": format!("0x{value:x}"), "data": plan.input }),
    )
}

fn maximum_fee(plan: &TransactionPlan) -> Result<U256, StructuredError> {
    let price = match &plan.fees {
        TransactionFees::Legacy { gas_price } => gas_price,
        TransactionFees::Eip1559 {
            max_fee_per_gas, ..
        } => max_fee_per_gas,
    };
    U256::from_str_radix(price, 10).map_err(|_| invalid("fee is invalid"))
}

#[async_trait]
impl TransactionPort for EvmTransactions {
    async fn preview_message(
        &self,
        reference: &str,
        intent: &crate::domain::signatures::MessageIntent,
    ) -> Result<crate::domain::signatures::SignaturePreview, StructuredError> {
        let preview = super::signatures::inspect(intent.clone())?;
        let public = serde_json::to_string(&preview)
            .map_err(|_| invalid("signature preview cannot be represented"))?;
        let identities = self.identities.lock().await;
        if !identities.contains_key(reference) {
            return Err(invalid("session identity is unavailable"));
        }
        for identity in identities.values() {
            use base64::{Engine as _, engine::general_purpose::STANDARD};
            let secret = identity.secret.trim().trim_start_matches("0x");
            let raw = hex::decode(secret).map_err(|_| invalid("session identity is invalid"))?;
            if public
                .to_ascii_lowercase()
                .contains(&secret.to_ascii_lowercase())
                || public.contains(&hex::encode(secret.as_bytes()))
                || public.contains(&hex::encode(identity.secret.as_bytes()))
                || public.contains(&STANDARD.encode(secret.as_bytes()))
                || public.contains(&STANDARD.encode(identity.secret.as_bytes()))
                || public.contains(&STANDARD.encode(raw))
            {
                return Err(invalid("message contains session secret material"));
            }
        }
        Ok(preview)
    }

    async fn sign_message(
        &self,
        reference: &str,
        preview: &crate::domain::signatures::SignaturePreview,
    ) -> Result<crate::domain::signatures::RecoveredSignature, StructuredError> {
        use alloy_signer::SignerSync;
        if self.preview_message(reference, &preview.intent).await? != *preview {
            return Err(invalid(
                "message preview differs from its reviewed contents",
            ));
        }
        // Hold the same identity lock as forget_identity until signing ends.
        let identities = self.identities.lock().await;
        let identity = identities
            .get(reference)
            .ok_or_else(|| invalid("session identity is unavailable"))?;
        let signer: PrivateKeySigner = identity
            .secret
            .trim()
            .trim_start_matches("0x")
            .parse()
            .map_err(|_| invalid("session identity is invalid"))?;
        let digest = preview
            .signing_digest
            .parse()
            .map_err(|_| invalid("signature digest is invalid"))?;
        let signature = signer
            .sign_hash_sync(&digest)
            .map_err(|_| invalid("local message signing failed"))?;
        let recovered =
            super::signatures::recover(crate::domain::signatures::RecoverSignatureRequest {
                intent: preview.intent.clone(),
                signature: format!("0x{}", hex::encode(signature.as_bytes())),
                expected_address: Some(identity.address.clone()),
            })?;
        if recovered.matches_expected != Some(true) {
            return Err(invalid(
                "signed message did not recover the reviewed identity",
            ));
        }
        Ok(recovered)
    }

    async fn validate_batch(
        &self,
        connection: &WriteConnection,
        plans: &[TransactionPlan],
        intents: &[WriteIntent],
    ) -> Result<(), StructuredError> {
        let first = plans
            .first()
            .ok_or_else(|| invalid("batch has no transaction plans"))?;
        if plans.len() != intents.len() {
            return Err(invalid("batch plans do not match their intents"));
        }
        if plans.iter().any(|plan| plan.revocation.is_some())
            || intents
                .iter()
                .any(|intent| matches!(intent, WriteIntent::RevokeDelegation { .. }))
        {
            return Err(invalid(
                "delegation revocation cannot be included in a batch",
            ));
        }
        self.validate(connection, first).await?;
        let chain = self.chain(connection)?;
        let mut cost = U256::ZERO;
        let mut tokens = U256::ZERO;
        for (index, (plan, intent)) in plans.iter().zip(intents).enumerate() {
            if plan.chain_id != first.chain_id
                || plan.from != first.from
                || Some(plan.nonce) != first.nonce.checked_add(index as u64)
            {
                return Err(invalid(
                    "batch plans must share a network and sender with consecutive nonces",
                ));
            }
            let fee = maximum_fee(plan)?
                .checked_mul(U256::from(plan.gas_limit))
                .ok_or_else(|| invalid("batch fees overflow"))?;
            let value = U256::from_str_radix(&plan.value, 10)
                .map_err(|_| invalid("batch value is invalid"))?;
            cost = cost
                .checked_add(fee)
                .and_then(|cost| cost.checked_add(value))
                .ok_or_else(|| invalid("batch cost overflows"))?;
            if matches!(intent, WriteIntent::TokenTransfer { .. }) {
                if plan.to != first.to
                    || plan.input.len() != 138
                    || !plan.input.starts_with("0xa9059cbb")
                    || !plan.input[2..].bytes().all(|byte| byte.is_ascii_hexdigit())
                {
                    return Err(invalid("batch token plan is invalid"));
                }
                let amount = U256::from_str_radix(&plan.input[74..], 16)
                    .map_err(|_| invalid("batch token amount is invalid"))?;
                tokens = tokens
                    .checked_add(amount)
                    .ok_or_else(|| invalid("batch token amount overflows"))?;
            }
        }
        let balance = quantity(
            &chain,
            &call(&chain, "eth_getBalance", json!([first.from, "pending"])).await?,
        )?;
        if balance < cost {
            return Err(invalid(
                "balance is insufficient for the entire batch and maximum fees",
            ));
        }
        if let WriteIntent::TokenTransfer { token, .. } = &intents[0] {
            let data = encode_contract_call(
                TOKEN_ABI,
                "balanceOf(address)",
                std::slice::from_ref(&first.from),
            )?;
            let balance = quantity(
                &chain,
                &call(
                    &chain,
                    "eth_call",
                    json!([{ "to": token, "data": data }, "pending"]),
                )
                .await?,
            )?;
            if balance < tokens {
                return Err(invalid(
                    "token balance is insufficient for the entire batch",
                ));
            }
        }
        Ok(())
    }
    async fn import_identity(&self, secret: String) -> Result<SessionIdentity, StructuredError> {
        let secret = Zeroizing::new(secret);
        if secret.len() > 4096 {
            return Err(invalid("session identity input exceeds its limit"));
        }
        let signer: PrivateKeySigner = secret
            .trim()
            .trim_start_matches("0x")
            .parse()
            .map_err(|_| invalid("session identity private key is invalid"))?;
        let address = format!("0x{}", hex::encode(signer.address().as_slice()));
        let mut identities = self.identities.lock().await;
        if let Some((reference, _)) = identities
            .iter()
            .find(|(_, entry)| entry.address == address)
        {
            return Ok(SessionIdentity {
                reference: reference.clone(),
                address,
            });
        }
        if identities.len() >= 128 {
            return Err(invalid(
                "session identity capacity has been reached; revoke unused identities",
            ));
        }
        let reference = uuid::Uuid::new_v4().to_string();
        identities.insert(
            reference.clone(),
            IdentityEntry {
                secret,
                address: address.clone(),
            },
        );
        Ok(SessionIdentity { reference, address })
    }

    async fn revoke_identity(&self, reference: &str) -> Result<(), StructuredError> {
        self.identities.lock().await.remove(reference);
        Ok(())
    }

    async fn identity(&self, reference: &str) -> Result<SessionIdentity, StructuredError> {
        let identities = self.identities.lock().await;
        let entry = identities
            .get(reference)
            .ok_or_else(|| invalid("session identity is unavailable; import it for this run"))?;
        Ok(SessionIdentity {
            reference: reference.to_string(),
            address: entry.address.clone(),
        })
    }

    async fn prepare(
        &self,
        connection: &WriteConnection,
        identity: &SessionIdentity,
        expected_network: &str,
        intent: &WriteIntent,
    ) -> Result<TransactionPlan, StructuredError> {
        let chain = self.chain(connection)?;
        let observed = chain.probe_identity().await?;
        let chain_id = u64::from_str_radix(observed.chain_id.trim_start_matches("0x"), 16)
            .map_err(|_| invalid("chain id exceeds uint64"))?;
        if observed.chain_id != expected_network {
            return Err(StructuredError::new(
                ErrorCode::IdentityMismatch,
                "RPC network differs from the reviewed network",
            ));
        }
        let (to, value, input) = match intent {
            WriteIntent::Transfer { to, amount } => (
                Address::parse(to)?.as_str().to_string(),
                amount_units(amount, 18)?,
                "0x".to_string(),
            ),
            WriteIntent::AdvancedTransfer {
                to,
                amount,
                options,
            } => (
                Address::parse(to)?.as_str().to_string(),
                amount_units(amount, 18)?,
                advanced::input(options)?,
            ),
            WriteIntent::ReplaceTransaction { .. }
            | WriteIntent::ReplaceObservedTransaction { .. } => {
                return Err(invalid("replacement requires a tracked source operation"));
            }
            WriteIntent::TokenTransfer { token, to, amount } => {
                let token = Address::parse(token)?.as_str().to_string();
                let to = Address::parse(to)?.as_str().to_string();
                let data = encode_contract_call(TOKEN_ABI, "decimals()", &[])?;
                let result = call(
                    &chain,
                    "eth_call",
                    json!([{ "to": token, "data": data }, "pending"]),
                )
                .await?;
                let decimals = decode_contract_result(
                    TOKEN_ABI,
                    "decimals()",
                    result
                        .as_str()
                        .ok_or_else(|| invalid("token decimals response is invalid"))?,
                )?
                .parse::<usize>()
                .map_err(|_| invalid("token decimals are invalid"))?;
                let units = amount_units(amount, decimals)?;
                let input = encode_contract_call(
                    TOKEN_ABI,
                    "transfer(address,uint256)",
                    &[to, units.to_string()],
                )?;
                (token, U256::ZERO, input)
            }
            WriteIntent::ContractCall {
                to,
                abi,
                function,
                args,
            } => {
                if abi.len() > 512 * 1024
                    || args.len() > 64
                    || args.iter().any(|value| value.len() > 64 * 1024)
                {
                    return Err(invalid("contract input exceeds bounds"));
                }
                (
                    Address::parse(to)?.as_str().to_string(),
                    U256::ZERO,
                    encode_contract_call(abi, function, args)?,
                )
            }
            WriteIntent::RevokeDelegation {
                account,
                expected_delegate,
            } => {
                return self
                    .prepare_revocation(
                        connection,
                        &chain,
                        identity,
                        chain_id,
                        account,
                        expected_delegate,
                    )
                    .await;
            }
        };
        let nonce: u64 = quantity(
            &chain,
            &call(
                &chain,
                "eth_getTransactionCount",
                json!([identity.address, "pending"]),
            )
            .await?,
        )?
        .try_into()
        .map_err(|_| invalid("nonce exceeds uint64"))?;
        let gas_price = quantity(&chain, &call(&chain, "eth_gasPrice", json!([])).await?)?;
        let _: u128 = gas_price
            .try_into()
            .map_err(|_| invalid("gas price exceeds signer precision"))?;
        let block = call(&chain, "eth_getBlockByNumber", json!(["latest", false])).await?;
        if !block.is_object() {
            return Err(invalid("latest block response is invalid"));
        }
        let fees = match block.get("baseFeePerGas") {
            Some(value) => {
                let base = quantity(&chain, value)?;
                let priority = gas_price.saturating_sub(base).max(U256::from(1u64));
                let maximum = base
                    .checked_mul(U256::from(2u64))
                    .and_then(|value| value.checked_add(priority))
                    .ok_or_else(|| invalid("fee quote overflows"))?;
                let _: u128 = maximum
                    .try_into()
                    .map_err(|_| invalid("maximum fee exceeds signer precision"))?;
                TransactionFees::Eip1559 {
                    max_fee_per_gas: maximum.to_string(),
                    max_priority_fee_per_gas: priority.to_string(),
                }
            }
            None => TransactionFees::Legacy {
                gas_price: gas_price.to_string(),
            },
        };
        let mut plan = TransactionPlan {
            envelope: None,
            chain_id,
            from: identity.address.clone(),
            to,
            value: value.to_string(),
            input,
            nonce,
            gas_limit: 0,
            fees,
            revocation: None,
            nonce_policy: Default::default(),
            replacement: None,
        };
        let estimated: u64 = quantity(
            &chain,
            &call(&chain, "eth_estimateGas", json!([transaction_rpc(&plan)?])).await?,
        )?
        .try_into()
        .map_err(|_| invalid("gas estimate exceeds uint64"))?;
        if estimated == 0 {
            return Err(invalid("gas estimate must be nonzero"));
        }
        plan.gas_limit = estimated
            .checked_add(estimated / 5)
            .ok_or_else(|| invalid("gas limit overflows"))?;
        if let WriteIntent::AdvancedTransfer { options, .. } = intent {
            advanced::apply_options(&mut plan, options)?;
        }
        self.validate(connection, &plan).await?;
        Ok(plan)
    }

    async fn prepare_replacement(
        &self,
        connection: &WriteConnection,
        identity: &SessionIdentity,
        source: &TransactionPlan,
        replacement: crate::domain::write::TransactionReplacement,
        fee_increase_percent: &str,
    ) -> Result<TransactionPlan, StructuredError> {
        self.quote_replacement(
            connection,
            identity,
            source,
            replacement,
            fee_increase_percent,
        )
        .await
    }

    async fn validate(
        &self,
        connection: &WriteConnection,
        plan: &TransactionPlan,
    ) -> Result<(), StructuredError> {
        if plan.revocation.is_some() {
            return self.validate_revocation(connection, plan).await;
        }
        let chain = self.chain(connection)?;
        let observed = chain.probe_identity().await?;
        if observed.chain_id != format!("0x{:x}", plan.chain_id) {
            return Err(StructuredError::new(
                ErrorCode::IdentityMismatch,
                "RPC network changed after preparation",
            ));
        }
        advanced::validate_fees(&plan.fees)?;
        if let Some(replacement) = &plan.replacement {
            self.validate_replacement_rpc(&chain, plan, replacement)
                .await?;
        } else {
            let nonce = quantity(
                &chain,
                &call(
                    &chain,
                    "eth_getTransactionCount",
                    json!([plan.from, "pending"]),
                )
                .await?,
            )?;
            let valid = match plan.nonce_policy {
                crate::domain::write::NoncePolicy::Pending => nonce == U256::from(plan.nonce),
                crate::domain::write::NoncePolicy::Explicit => nonce <= U256::from(plan.nonce),
            };
            if !valid {
                return Err(invalid("nonce changed; prepare and review a new operation"));
            }
        }
        // Observed envelopes are simulated at a named canonical block. The
        // complete gas/fee/access-list candidate is identical to what is signed.
        let block = call(&chain, "eth_getBlockByNumber", json!(["latest", false])).await?;
        let state_tag = if plan.envelope.is_some() {
            let number = super::transaction_rescue::number(&block["number"])?;
            crate::domain::transaction_inspection::transaction_hash(
                block["hash"]
                    .as_str()
                    .ok_or_else(|| invalid("latest block has no hash"))?,
            )?;
            super::transaction_rescue::block_tag(&number)?
        } else {
            "latest".to_string()
        };
        let estimate_params = if plan.envelope.is_some() {
            json!([transaction_rpc(plan)?, state_tag])
        } else {
            json!([transaction_rpc(plan)?])
        };
        let gas = quantity(
            &chain,
            &call(&chain, "eth_estimateGas", estimate_params).await?,
        )?;
        if gas == U256::ZERO || gas > U256::from(plan.gas_limit) {
            return Err(invalid("gas requirements changed; prepare a new operation"));
        }
        if plan.envelope.is_some() {
            let result = call(
                &chain,
                "eth_call",
                json!([transaction_rpc(plan)?, state_tag]),
            )
            .await?;
            let result = result
                .as_str()
                .ok_or_else(|| invalid("eth_call response is not hex"))?;
            if !result.starts_with("0x")
                || !result.len().is_multiple_of(2)
                || !result[2..].bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err(invalid("eth_call response is malformed"));
            }
        }
        if let Some(base) = block.get("baseFeePerGas")
            && quantity(&chain, base)? > maximum_fee(plan)?
        {
            return Err(invalid("base fee exceeds the frozen maximum fee"));
        }
        let balance = quantity(
            &chain,
            &call(
                &chain,
                "eth_getBalance",
                json!([
                    plan.from,
                    if plan.envelope.is_some() {
                        &state_tag
                    } else if plan.replacement.is_some() {
                        "latest"
                    } else {
                        "pending"
                    }
                ]),
            )
            .await?,
        )?;
        let fee = maximum_fee(plan)?
            .checked_mul(U256::from(plan.gas_limit))
            .ok_or_else(|| invalid("total fee overflows"))?;
        let value =
            U256::from_str_radix(&plan.value, 10).map_err(|_| invalid("value is invalid"))?;
        let required = value
            .checked_add(fee)
            .ok_or_else(|| invalid("total transaction cost overflows"))?;
        if balance < required {
            return Err(invalid(
                "balance is insufficient for value and the maximum fee",
            ));
        }
        if plan.envelope.is_some() {
            let recheck = call(&chain, "eth_getBlockByNumber", json!([state_tag, false])).await?;
            if recheck["hash"] != block["hash"] {
                return Err(StructuredError::new(
                    ErrorCode::ReorganizationDetected,
                    "validation block changed; prepare again",
                ));
            }
            if let Some(replacement) = &plan.replacement {
                self.validate_replacement_rpc(&chain, plan, replacement)
                    .await?;
            }
        }
        Ok(())
    }

    async fn sign(
        &self,
        reference: &str,
        plan: &TransactionPlan,
    ) -> Result<SignedTransaction, StructuredError> {
        let secret = {
            let identities = self.identities.lock().await;
            let identity = identities
                .get(reference)
                .ok_or_else(|| invalid("session identity is unavailable"))?;
            if identity.address != plan.from {
                return Err(invalid("signing identity differs from the frozen sender"));
            }
            identity.secret.clone()
        };
        crate::signing::sign_plan(&secret, plan).await
    }

    async fn broadcast(
        &self,
        connection: &WriteConnection,
        signed: &SignedTransaction,
    ) -> Result<(), StructuredError> {
        let chain = self.chain(connection)?;
        let result = call(
            &chain,
            "eth_sendRawTransaction",
            json!([format!("0x{}", hex::encode(&signed.raw))]),
        )
        .await?;
        if result
            .as_str()
            .is_none_or(|hash| !hash.eq_ignore_ascii_case(&signed.hash))
        {
            return Err(invalid(
                "broadcast response does not match the locally known transaction hash",
            ));
        }
        Ok(())
    }

    async fn receipt(
        &self,
        connection: &WriteConnection,
        plan: &TransactionPlan,
        hash: &str,
    ) -> Result<Option<bool>, StructuredError> {
        let chain = self.chain(connection)?;
        let observed = chain.probe_identity().await?;
        if observed.chain_id != format!("0x{:x}", plan.chain_id) {
            return Err(StructuredError::new(
                ErrorCode::IdentityMismatch,
                "receipt endpoint has a different network",
            ));
        }
        let result = call(&chain, "eth_getTransactionReceipt", json!([hash])).await?;
        if result.is_null() {
            return Ok(None);
        }
        if result
            .get("transactionHash")
            .and_then(Value::as_str)
            .is_none_or(|returned| !returned.eq_ignore_ascii_case(hash))
        {
            return Err(invalid("receipt has a different transaction hash"));
        }
        match result.get("status").and_then(Value::as_str) {
            Some("0x1") => Ok(Some(true)),
            Some("0x0") => Ok(Some(false)),
            _ => Err(invalid("receipt does not establish execution status")),
        }
    }

    async fn receipt_details(
        &self,
        connection: &WriteConnection,
        plan: &TransactionPlan,
        hash: &str,
    ) -> Result<Option<crate::domain::write::TransactionReceipt>, StructuredError> {
        if plan.revocation.is_some() {
            return self.revocation_receipt(connection, plan, hash).await;
        }
        Ok(self
            .receipt(connection, plan, hash)
            .await?
            .map(
                |execution_success| crate::domain::write::TransactionReceipt {
                    execution_success,
                    revocation: None,
                },
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_amounts_are_exact_and_bounded() {
        assert_eq!(
            amount_units("1.000000000000000001", 18)
                .unwrap()
                .to_string(),
            "1000000000000000001"
        );
        for value in ["-1", "1e3", "NaN", "1.2.3", "0.0000000000000000001"] {
            assert!(amount_units(value, 18).is_err());
        }
    }
}
