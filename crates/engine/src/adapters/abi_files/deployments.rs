//! Bounded deployment metadata discovery; files are never executed.
use super::*;
const MAX_DEPLOYMENTS: usize = 512;
fn network(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.as_u64()?.to_string(),
        _ => return None,
    };
    network_text(&text)
}
fn network_text(text: &str) -> Option<String> {
    if text.starts_with("0x") {
        normalize_network(text).ok()
    } else {
        text.parse::<u64>()
            .ok()
            .map(|number| format!("0x{number:x}"))
    }
}
fn push(
    entries: &mut Vec<DirectoryDeployment>,
    path: &str,
    digest: &str,
    name: &str,
    address: &str,
    chain: &str,
    hash: Option<&str>,
) -> Result<(), StructuredError> {
    let Ok(address) = Address::parse(address) else {
        return Ok(());
    };
    if !text(name, 256) {
        return Ok(());
    }
    if entries.len() >= MAX_DEPLOYMENTS {
        return Err(fail(
            "capacity",
            "Directory contains more than 512 deployment records",
        ));
    }
    entries.push(DirectoryDeployment {
        relative_path: path.into(),
        file_digest: digest.into(),
        contract_name: name.into(),
        address: address.as_str().into(),
        chain_id: chain.into(),
        transaction_hash: hash
            .and_then(|h| crate::domain::transaction_inspection::transaction_hash(h).ok()),
        abi_paths: vec![],
    });
    Ok(())
}
pub(super) fn discover(
    path: &str,
    bytes: &[u8],
    deployments: &mut Vec<DirectoryDeployment>,
) -> Result<(), StructuredError> {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return Ok(());
    };
    let digest = hex::encode(Sha256::digest(bytes));
    if Path::new(path).file_name().and_then(|p| p.to_str()) == Some("run-latest.json") {
        let Some(chain) = value.get("chain").and_then(network) else {
            return Ok(());
        };
        if let Some(transactions) = value.get("transactions").and_then(Value::as_array) {
            for transaction in transactions {
                if !matches!(
                    transaction["transactionType"].as_str(),
                    Some("CREATE" | "CREATE2")
                ) {
                    continue;
                }
                if let (Some(name), Some(address)) = (
                    transaction["contractName"].as_str(),
                    transaction["contractAddress"].as_str(),
                ) {
                    push(
                        deployments,
                        path,
                        &digest,
                        name,
                        address,
                        &chain,
                        transaction["hash"].as_str(),
                    )?;
                }
            }
        }
    } else if let Some(networks) = value.get("networks").and_then(Value::as_object) {
        let fallback = Path::new(path)
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or("Contract");
        let name = value["contractName"].as_str().unwrap_or(fallback);
        for deployment in networks.values() {
            // Compiler network ids are not necessarily chain ids. Require an explicit chainId.
            if let (Some(chain), Some(address)) = (
                deployment.get("chainId").and_then(network),
                deployment["address"].as_str(),
            ) {
                push(
                    deployments,
                    path,
                    &digest,
                    name,
                    address,
                    &chain,
                    deployment["transactionHash"].as_str(),
                )?;
            }
        }
    } else if let (Some(chain), Some(address)) = (
        value.get("chainId").and_then(network),
        value["address"].as_str(),
    ) {
        let fallback = Path::new(path)
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or("Contract");
        let name = value["contractName"].as_str().unwrap_or(fallback);
        push(
            deployments,
            path,
            &digest,
            name,
            address,
            &chain,
            value["transactionHash"].as_str(),
        )?;
    }
    Ok(())
}
pub(super) fn bind_abis(deployments: &mut [DirectoryDeployment], entries: &[AbiEntry]) {
    for deployment in deployments.iter_mut() {
        deployment.abi_paths = entries
            .iter()
            .filter(|entry| entry.contract_name == deployment.contract_name)
            .map(|entry| entry.relative_path.clone())
            .collect();
    }
    deployments.sort_by(|a, b| {
        (&a.chain_id, &a.contract_name, &a.relative_path, &a.address).cmp(&(
            &b.chain_id,
            &b.contract_name,
            &b.relative_path,
            &b.address,
        ))
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn foundry_discovery_preserves_chain_and_ignores_calls() {
        let raw = json!({"chain":31337,"transactions":[{"transactionType":"CREATE","contractName":"Vault","contractAddress":format!("0x{}","ab".repeat(20))},{"transactionType":"CALL","contractName":"Ignored","contractAddress":format!("0x{}","cd".repeat(20))}]});
        let mut result = vec![];
        discover(
            "broadcast/Deploy.s.sol/31337/run-latest.json",
            raw.to_string().as_bytes(),
            &mut result,
        )
        .unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].chain_id, "0x7a69");
        assert_eq!(result[0].contract_name, "Vault");
        assert!(result[0].abi_paths.is_empty());
    }
}
