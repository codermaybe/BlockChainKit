//! Native ABI validation and compact snapshots for batch contract reads.
use crate::domain::{
    error::{StructuredError, invalid_request},
    plan::Address,
    read_batch::{MAX_READ_ADDRESSES, ReadAsset},
};
use serde_json::json;

/// Freeze only the selected read function, so an ABI directory with many
/// contracts cannot multiply unneeded ABI material across every child.
pub fn normalize_contract_asset(asset: ReadAsset) -> Result<ReadAsset, StructuredError> {
    use crate::adapters::evm_codec;
    use crate::domain::evm_tools::{AbiCodecMode, DescribeCodecRequest};
    let ReadAsset::ContractCalls {
        contract,
        abi,
        function,
        rows,
    } = asset
    else {
        return Err(invalid_request("expected a contract read batch"));
    };
    if contract.len() > 128
        || function.len() > 256
        || rows.is_empty()
        || rows.len() > MAX_READ_ADDRESSES
        || rows.iter().any(|row| row.len() > 64)
        || rows.iter().flatten().map(String::len).sum::<usize>() > 64 * 1024
    {
        return Err(invalid_request(
            "contract batches require 1..=50 rows, at most 64 arguments per row and 64 KiB of argument text",
        ));
    }
    let description = super::describe_abi(&abi)?;
    let selected = description
        .functions
        .iter()
        .find(|item| item.signature == function)
        .ok_or_else(|| invalid_request("select a canonical function signature from the ABI"))?;
    if !selected.is_read_only {
        return Err(invalid_request(
            "contract read batches only accept view or pure functions",
        ));
    }
    let parsed = super::parse_abi(&abi)?;
    let selected = parsed
        .functions
        .values()
        .flatten()
        .find(|item| item.signature() == function)
        .ok_or_else(|| invalid_request("contract batch function is missing"))?;
    evm_codec::describe(DescribeCodecRequest {
        signature: selected.signature_with_outputs(),
        mode: AbiCodecMode::Calldata,
    })?;
    let mut selected_abi = serde_json::to_value(selected)
        .map_err(|_| invalid_request("selected ABI cannot be encoded"))?;
    selected_abi["type"] = json!("function");
    let abi = serde_json::to_string(&vec![selected_abi])
        .map_err(|_| invalid_request("selected ABI cannot be encoded"))?;
    if abi.len() > 16 * 1024 {
        return Err(invalid_request("selected function ABI exceeds 16 KiB"));
    }
    for (index, args) in rows.iter().enumerate() {
        let data = super::encode_contract_call(&abi, &function, args).map_err(|_| {
            invalid_request(format!(
                "contract batch row {} has invalid arguments",
                index + 1
            ))
        })?;
        if data.len() > 2 + 2 * 64 * 1024 {
            return Err(invalid_request(format!(
                "contract batch row {} exceeds 64 KiB encoded calldata",
                index + 1
            )));
        }
    }
    Ok(ReadAsset::ContractCalls {
        contract: Address::parse(&contract)?.as_str().into(),
        abi,
        function,
        rows,
    })
}
