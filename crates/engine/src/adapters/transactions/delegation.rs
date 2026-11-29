//! A deliberately narrow EIP-7702 clear-code transaction. Quotes never sign an
//! authorization, and protocol gas bounds do not establish chain support.
use super::*;
use crate::domain::delegation::{
    DelegationBlock, DelegationObservation, DelegationState, parse_delegation_block,
    parse_delegation_code,
};
use crate::domain::write::{
    DELEGATION_REVOCATION_GAS_LIMIT, DelegationRevocation, RevocationCheck, RevocationGasBasis,
    TransactionReceipt,
};

async fn pending_delegate(
    chain: &TransactionRpc,
    account: &str,
) -> Result<String, StructuredError> {
    let code = call(chain, "eth_getCode", json!([account, "pending"])).await?;
    let state = parse_delegation_code(
        code.as_str()
            .ok_or_else(|| invalid("account code is not a hex string"))?,
    )?;
    chain
        .chain
        .validate_decoded_value(&json!(&state).to_string())
        .map_err(rpc_error)?;
    match state {
        DelegationState::Delegated { delegate } => Ok(delegate.as_str().to_string()),
        DelegationState::Empty => Err(invalid("account has no delegation to revoke")),
        DelegationState::OtherCode { .. } => {
            Err(invalid("account code is not an EIP-7702 delegation"))
        }
    }
}

fn check_block_gas(chain: &TransactionRpc, block: &Value) -> Result<(), StructuredError> {
    let limit = quantity(
        chain,
        block
            .get("gasLimit")
            .ok_or_else(|| invalid("block gas limit is missing"))?,
    )?;
    if limit < U256::from(DELEGATION_REVOCATION_GAS_LIMIT) {
        return Err(invalid(
            "block gas limit is below the revocation intrinsic gas",
        ));
    }
    Ok(())
}

impl EvmTransactions {
    pub(super) async fn prepare_revocation(
        &self,
        connection: &WriteConnection,
        chain: &TransactionRpc,
        identity: &SessionIdentity,
        chain_id: u64,
        account: &str,
        expected_delegate: &str,
    ) -> Result<TransactionPlan, StructuredError> {
        let account = Address::parse(account)?.as_str().to_string();
        let expected_delegate = Address::parse(expected_delegate)?.as_str().to_string();
        chain
            .chain
            .validate_decoded_value(&json!([account, expected_delegate]).to_string())
            .map_err(rpc_error)?;
        if account != identity.address {
            return Err(invalid(
                "revocation must be signed and funded by the delegated account",
            ));
        }
        if chain_id == 0 {
            return Err(invalid(
                "revocation requires a nonzero chain ID to prevent cross-chain authorization",
            ));
        }
        if pending_delegate(chain, &account).await? != expected_delegate {
            return Err(invalid(
                "current delegation differs from the reviewed delegate",
            ));
        }
        let nonce: u64 = quantity(
            chain,
            &call(
                chain,
                "eth_getTransactionCount",
                json!([account, "pending"]),
            )
            .await?,
        )?
        .try_into()
        .map_err(|_| invalid("nonce exceeds uint64"))?;
        // Authorization executes after the outer nonce increment, then consumes
        // one more nonce. EIP-7702 rejects authorization nonce == u64::MAX.
        let authorization_nonce = nonce
            .checked_add(1)
            .filter(|nonce| *nonce < u64::MAX)
            .ok_or_else(|| invalid("revocation requires two available nonces"))?;
        let gas_price = quantity(chain, &call(chain, "eth_gasPrice", json!([])).await?)?;
        let block = call(chain, "eth_getBlockByNumber", json!(["latest", false])).await?;
        check_block_gas(chain, &block)?;
        let base = quantity(
            chain,
            block
                .get("baseFeePerGas")
                .ok_or_else(|| invalid("revocation requires EIP-1559 fee information"))?,
        )?;
        let priority = gas_price.saturating_sub(base).max(U256::from(1u64));
        let maximum = base
            .checked_mul(U256::from(2u64))
            .and_then(|value| value.checked_add(priority))
            .ok_or_else(|| invalid("fee quote overflows"))?;
        let _: u128 = maximum
            .try_into()
            .map_err(|_| invalid("maximum fee exceeds signer precision"))?;
        let plan = TransactionPlan {
            envelope: None,
            chain_id,
            from: account.clone(),
            to: account,
            value: "0".into(),
            input: "0x".into(),
            nonce,
            // With no input/access list and one authorization, this gives zero
            // execution gas. A skipped authorization cannot run delegated code.
            gas_limit: DELEGATION_REVOCATION_GAS_LIMIT,
            fees: TransactionFees::Eip1559 {
                max_fee_per_gas: maximum.to_string(),
                max_priority_fee_per_gas: priority.to_string(),
            },
            nonce_policy: Default::default(),
            replacement: None,
            revocation: Some(DelegationRevocation {
                previous_delegate: expected_delegate,
                authorization_nonce,
                gas_basis: RevocationGasBasis::Eip7702IntrinsicOnly,
            }),
        };
        self.validate_revocation(connection, &plan).await?;
        Ok(plan)
    }

    pub(super) async fn validate_revocation(
        &self,
        connection: &WriteConnection,
        plan: &TransactionPlan,
    ) -> Result<(), StructuredError> {
        let revocation = crate::signing::validate_revocation_plan(plan)?;
        let chain = self.chain(connection)?;
        chain
            .chain
            .validate_decoded_value(&json!(plan).to_string())
            .map_err(rpc_error)?;
        let observed = chain.probe_identity().await?;
        if observed.chain_id != format!("0x{:x}", plan.chain_id) {
            return Err(StructuredError::new(
                ErrorCode::IdentityMismatch,
                "RPC network changed after preparation",
            ));
        }
        if pending_delegate(&chain, &plan.from).await? != revocation.previous_delegate {
            return Err(invalid(
                "delegation changed; prepare and review a new operation",
            ));
        }
        let nonce = quantity(
            &chain,
            &call(
                &chain,
                "eth_getTransactionCount",
                json!([plan.from, "pending"]),
            )
            .await?,
        )?;
        if nonce != U256::from(plan.nonce) {
            return Err(invalid("nonce changed; prepare and review a new operation"));
        }
        let block = call(&chain, "eth_getBlockByNumber", json!(["latest", false])).await?;
        check_block_gas(&chain, &block)?;
        let base = quantity(
            &chain,
            block
                .get("baseFeePerGas")
                .ok_or_else(|| invalid("revocation requires EIP-1559 fee information"))?,
        )?;
        if base > maximum_fee(plan)? {
            return Err(invalid("base fee exceeds the frozen maximum fee"));
        }
        let balance = quantity(
            &chain,
            &call(&chain, "eth_getBalance", json!([plan.from, "pending"])).await?,
        )?;
        let fee = maximum_fee(plan)?
            .checked_mul(U256::from(plan.gas_limit))
            .ok_or_else(|| invalid("total fee overflows"))?;
        if balance < fee {
            return Err(invalid(
                "balance is insufficient for the maximum revocation fee",
            ));
        }
        Ok(())
    }

    pub(super) async fn revocation_receipt(
        &self,
        connection: &WriteConnection,
        plan: &TransactionPlan,
        hash: &str,
    ) -> Result<Option<TransactionReceipt>, StructuredError> {
        crate::signing::validate_revocation_plan(plan)?;
        let chain = self.chain(connection)?;
        let observed = chain.probe_identity().await?;
        if observed.chain_id != format!("0x{:x}", plan.chain_id) {
            return Err(StructuredError::new(
                ErrorCode::IdentityMismatch,
                "receipt endpoint has a different network",
            ));
        }
        let receipt = call(&chain, "eth_getTransactionReceipt", json!([hash])).await?;
        if receipt.is_null() {
            return Ok(None);
        }
        if receipt
            .get("transactionHash")
            .and_then(Value::as_str)
            .is_none_or(|returned| !returned.eq_ignore_ascii_case(hash))
        {
            return Err(invalid("receipt has a different transaction hash"));
        }
        let execution_success = match receipt.get("status").and_then(Value::as_str) {
            Some("0x1") => true,
            Some("0x0") => false,
            _ => return Err(invalid("receipt does not establish execution status")),
        };
        let block = parse_delegation_block(
            &json!({ "number": receipt.get("blockNumber"), "hash": receipt.get("blockHash") }),
        )?;
        let mut check = RevocationCheck {
            transaction_hash: hash.to_ascii_lowercase(),
            receipt_block_number: block.number.clone(),
            receipt_block_hash: block.hash.clone(),
            delegation: None,
            verification_error: None,
        };
        // Parsing canonicalizes addresses, quantities and hashes; guard that
        // derived representation before it reaches another request or record.
        chain
            .chain
            .validate_decoded_value(&json!(&check).to_string())
            .map_err(rpc_error)?;
        match observe_receipt_state(&chain, plan, &block).await {
            Ok(observation) => check.delegation = Some(observation),
            Err(error) => check.verification_error = Some(error),
        }
        Ok(Some(TransactionReceipt {
            execution_success,
            revocation: Some(check),
        }))
    }
}

async fn observe_receipt_state(
    chain: &TransactionRpc,
    plan: &TransactionPlan,
    block: &DelegationBlock,
) -> Result<DelegationObservation, StructuredError> {
    let before = parse_delegation_block(
        &call(chain, "eth_getBlockByNumber", json!([block.number, false])).await?,
    )?;
    if before != *block {
        return Err(StructuredError::new(
            ErrorCode::ReorganizationDetected,
            "receipt block is no longer canonical; delegation remains unverified",
        ));
    }
    let code = call(chain, "eth_getCode", json!([plan.from, block.number])).await?;
    let state = parse_delegation_code(
        code.as_str()
            .ok_or_else(|| invalid("account code is not a hex string"))?,
    )?;
    let after = parse_delegation_block(
        &call(chain, "eth_getBlockByNumber", json!([block.number, false])).await?,
    )?;
    if after != before {
        return Err(StructuredError::new(
            ErrorCode::ReorganizationDetected,
            "receipt block changed during delegation verification",
        ));
    }
    let observation = DelegationObservation {
        account: Address::parse(&plan.from)?,
        block: before,
        state,
    };
    chain
        .chain
        .validate_decoded_value(&json!(&observation).to_string())
        .map_err(rpc_error)?;
    Ok(observation)
}
