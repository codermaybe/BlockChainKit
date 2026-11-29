use super::{
    LIMIT, bounded, hex_bytes, invalid,
    storage::{address, number, word},
};
use crate::domain::{error::StructuredError, scratchpad::*};
use alloy_primitives::{Address, U256, keccak256};

pub fn predict_deployment_address(
    request: DeploymentAddressRequest,
) -> Result<DeploymentAddressResult, StructuredError> {
    match request {
        DeploymentAddressRequest::Create { deployer, nonce } => {
            let deployer = address(deployer.trim())?;
            let nonce = number(&nonce)?;
            if nonce > U256::from(u64::MAX) {
                return Err(invalid(
                    "CREATE nonce exceeds the uint64 account nonce range",
                ));
            }
            Ok(DeploymentAddressResult {
                scheme: "CREATE".into(),
                address: deployer.create(nonce.to::<u64>()).to_checksum(None),
                deployer: deployer.to_checksum(None),
                nonce: Some(nonce.to_string()),
                salt: None,
                init_code_hash: None,
                formula: "last20(keccak256(RLP([deployer, nonce])))".into(),
            })
        }
        DeploymentAddressRequest::Create2 {
            deployer,
            salt,
            init_code,
        } => {
            let deployer = address(deployer.trim())?;
            let salt = word(salt.trim())?;
            let hash = match init_code {
                InitCode::Hash { value } => word(value.trim())?,
                InitCode::Bytes { value } => {
                    bounded(&value, LIMIT * 2 + 2)?;
                    keccak256(hex_bytes(value.trim())?).0
                }
            };
            let mut bytes = [0; 85];
            bytes[0] = 0xff;
            bytes[1..21].copy_from_slice(deployer.as_slice());
            bytes[21..53].copy_from_slice(&salt);
            bytes[53..].copy_from_slice(&hash);
            let hash_address = keccak256(bytes);
            let predicted = Address::from_slice(&hash_address[12..]);
            Ok(DeploymentAddressResult {
                scheme: "CREATE2".into(),
                address: predicted.to_checksum(None),
                deployer: deployer.to_checksum(None),
                nonce: None,
                salt: Some(format!("0x{}", hex::encode(salt))),
                init_code_hash: Some(format!("0x{}", hex::encode(hash))),
                formula: "last20(keccak256(0xff || deployer || salt32 || keccak256(initCode)))"
                    .into(),
            })
        }
    }
}
