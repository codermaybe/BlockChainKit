use crate::domain::error::{ErrorCode, StructuredError};
use crate::domain::write::{
    DELEGATION_REVOCATION_GAS_LIMIT, DelegationRevocation, TransactionFees, TransactionPlan,
};
use crate::ports::transactions::SignedTransaction;
use alloy_network::{
    Ethereum, EthereumWallet, NetworkTransactionBuilder, NetworkWallet, TransactionBuilder,
    TransactionBuilder7702,
    eip2718::Encodable2718,
};
use alloy_primitives::{Address, Bytes, U256};
use alloy_rpc_types_eth::{Authorization, TransactionRequest};
use alloy_signer::Signer;
use alloy_signer_local::PrivateKeySigner;

pub(crate) fn validate_revocation_plan(
    plan: &TransactionPlan,
) -> Result<&DelegationRevocation, StructuredError> {
    let invalid = || {
        StructuredError::new(
            ErrorCode::InvalidRequest,
            "frozen revocation plan violates the self-funded clear-code constraints",
        )
    };
    let revocation = plan.revocation.as_ref().ok_or_else(invalid)?;
    let from = crate::domain::plan::Address::parse(&plan.from)?;
    let to = crate::domain::plan::Address::parse(&plan.to)?;
    let delegate = crate::domain::plan::Address::parse(&revocation.previous_delegate)?;
    if from.as_str() != plan.from
        || to.as_str() != plan.to
        || delegate.as_str() != revocation.previous_delegate
        || plan.replacement.is_some()
        || plan.nonce_policy != crate::domain::write::NoncePolicy::Pending
        || plan.from != plan.to
        || plan.chain_id == 0
        || plan.value != "0"
        || plan.input != "0x"
        || plan.gas_limit != DELEGATION_REVOCATION_GAS_LIMIT
        || plan.nonce.checked_add(1) != Some(revocation.authorization_nonce)
        || revocation.authorization_nonce == u64::MAX
    {
        return Err(invalid());
    }
    let TransactionFees::Eip1559 {
        max_fee_per_gas,
        max_priority_fee_per_gas,
    } = &plan.fees
    else {
        return Err(invalid());
    };
    let maximum = max_fee_per_gas.parse::<u128>().map_err(|_| invalid())?;
    let priority = max_priority_fee_per_gas
        .parse::<u128>()
        .map_err(|_| invalid())?;
    if maximum == 0 || priority > maximum {
        return Err(invalid());
    }
    Ok(revocation)
}

pub(crate) async fn sign_plan(
    private_key: &str,
    plan: &TransactionPlan,
) -> Result<SignedTransaction, StructuredError> {
    let invalid = || {
        StructuredError::new(
            ErrorCode::InvalidRequest,
            "frozen transaction cannot be signed",
        )
    };
    let signer: PrivateKeySigner = private_key
        .trim()
        .trim_start_matches("0x")
        .parse()
        .map_err(|_| invalid())?;
    let from: Address = plan.from.parse().map_err(|_| invalid())?;
    if signer.address() != from {
        return Err(invalid());
    }
    let authorization = if plan.revocation.is_some() {
        let revocation = validate_revocation_plan(plan)?;
        let authorization = Authorization {
            chain_id: U256::from(plan.chain_id),
            address: Address::ZERO,
            nonce: revocation.authorization_nonce,
        };
        let signature = signer
            .sign_hash(&authorization.signature_hash())
            .await
            .map_err(|_| invalid())?;
        Some(authorization.into_signed(signature))
    } else {
        None
    };
    let wallet = EthereumWallet::from(signer);
    let request = transaction_request(plan)?;
    let request = match authorization {
        Some(authorization) => request.with_authorization_list(vec![authorization]),
        None => request,
    };
    let unsigned = request.build_unsigned().map_err(|_| invalid())?;
    let signed = <EthereumWallet as NetworkWallet<Ethereum>>::sign_transaction(&wallet, unsigned)
        .await
        .map_err(|_| invalid())?;
    let raw = signed.encoded_2718();
    Ok(SignedTransaction {
        hash: format!("0x{}", hex::encode(alloy_primitives::keccak256(&raw))),
        raw,
    })
}

/// Build exactly the reviewed envelope; old plans keep their original inferred type.
pub(crate) fn transaction_request(
    plan: &TransactionPlan,
) -> Result<TransactionRequest, StructuredError> {
    let invalid = || crate::domain::error::invalid_request("transaction envelope is invalid");
    let to: Address = plan.to.parse().map_err(|_| invalid())?;
    let value = U256::from_str_radix(&plan.value, 10).map_err(|_| invalid())?;
    let input =
        Bytes::from(hex::decode(plan.input.trim_start_matches("0x")).map_err(|_| invalid())?);
    let request = TransactionRequest::default()
        .with_chain_id(plan.chain_id)
        .with_nonce(plan.nonce)
        .with_gas_limit(plan.gas_limit)
        .with_to(to)
        .with_value(value)
        .with_input(input);
    let request = match &plan.fees {
        TransactionFees::Legacy { gas_price } => {
            request.with_gas_price(gas_price.parse::<u128>().map_err(|_| invalid())?)
        }
        TransactionFees::Eip1559 {
            max_fee_per_gas,
            max_priority_fee_per_gas,
        } => request
            .with_max_fee_per_gas(max_fee_per_gas.parse::<u128>().map_err(|_| invalid())?)
            .with_max_priority_fee_per_gas(
                max_priority_fee_per_gas
                    .parse::<u128>()
                    .map_err(|_| invalid())?,
            ),
    };
    let mut request = request;
    if let Some(envelope) = &plan.envelope {
        request.transaction_type = Some(envelope.transaction_type);
        if envelope.transaction_type > 2
            || (envelope.transaction_type == 2)
                != matches!(plan.fees, TransactionFees::Eip1559 { .. })
        {
            return Err(invalid());
        }
        if envelope.transaction_type != 0 {
            request.access_list=Some(serde_json::from_value(serde_json::json!(envelope.access_list.iter().map(|item|serde_json::json!({"address":item.address,"storageKeys":item.storage_keys})).collect::<Vec<_>>())).map_err(|_|invalid())?);
        } else if !envelope.access_list.is_empty() {
            return Err(invalid());
        }
    }
    Ok(request)
}
