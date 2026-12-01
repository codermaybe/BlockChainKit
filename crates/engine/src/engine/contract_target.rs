use super::{Engine, storage_error};
use crate::domain::{
    abi_directory::{AbiDocument, MAX_ABI_BYTES},
    contract_target::{ContractTarget, SaveContractTarget, TargetContext},
    error::{StructuredError, invalid_request},
    plan::{Address, digest_hex, normalize_network},
};
impl Engine {
    pub async fn contract_targets(
        &self,
        context: TargetContext,
    ) -> Result<Vec<ContractTarget>, StructuredError> {
        self.inner
            .store
            .contract_targets(
                normalize_network(&context.chain_id)?,
                digest_hex(context.endpoint.trim()),
            )
            .await
            .map_err(storage_error)
    }
    pub async fn save_contract_target(
        &self,
        request: SaveContractTarget,
    ) -> Result<ContractTarget, StructuredError> {
        let chain_id = normalize_network(&request.chain_id)?;
        let address = Address::parse(&request.address)?.as_str().to_owned();
        let name = request.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err(invalid_request(
                "Use 1–64 visible characters for the contract name",
            ));
        }
        if request.abi.len() > MAX_ABI_BYTES {
            return Err(invalid_request("ABI exceeds 256 KiB"));
        }
        crate::adapters::evm_abi::describe_abi(&request.abi)?;
        let endpoint_fingerprint = digest_hex(request.endpoint.trim());
        let id = format!(
            "bookmark-v1:{}",
            digest_hex(&format!("{chain_id}|{endpoint_fingerprint}|{address}"))
        );
        let target = ContractTarget {
            id,
            chain_id,
            endpoint_fingerprint,
            address,
            name,
            abi: AbiDocument {
                abi_digest: digest_hex(&request.abi),
                abi: request.abi,
                source: None,
            },
        };
        Self::guard_abi_value(&target, &self.abi_redactions().await?)?;
        self.inner
            .store
            .save_contract_target(target.clone())
            .await
            .map_err(storage_error)?;
        Ok(target)
    }
    pub async fn delete_contract_target(&self, id: String) -> Result<(), StructuredError> {
        if !id.starts_with("bookmark-v1:") || id.len() > 128 {
            return Err(invalid_request("Invalid saved contract reference"));
        }
        self.inner
            .store
            .delete_contract_target(id)
            .await
            .map_err(storage_error)
    }
}
