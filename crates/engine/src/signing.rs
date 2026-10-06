use crate::domain::error::{ErrorCode, StructuredError};
use crate::domain::write::{TransactionFees, TransactionPlan};
use crate::ports::transactions::SignedTransaction;
use alloy_network::{
    Ethereum, EthereumWallet, NetworkWallet, TransactionBuilder, eip2718::Encodable2718,
};
use alloy_primitives::{Address, Bytes, U256};
use alloy_rpc_types_eth::TransactionRequest;
use alloy_signer_local::PrivateKeySigner;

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
    let wallet = EthereumWallet::from(signer);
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
