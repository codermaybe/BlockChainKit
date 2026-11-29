use super::{bounded, hex_bytes, invalid};
use crate::domain::{error::StructuredError, scratchpad::*};
use alloy_consensus::{Transaction, TxEnvelope};
use alloy_network::eip2718::{Decodable2718, Encodable2718};
use alloy_primitives::{Address, B256, Signature, keccak256};

fn recover_signature(signature: &Signature, hash: &B256) -> Result<Address, StructuredError> {
    if signature.normalize_s().is_some() {
        return Err(invalid(
            "invalid EOA signature: signature s exceeds the canonical low-s bound",
        ));
    }
    signature
        .recover_address_from_prehash(hash)
        .map_err(|_| invalid("invalid EOA signature: recovery failed"))
}

// Recognize a blob network wrapper before asking Alloy to allocate its sidecar.
// The actual canonical RLP validation remains Alloy's responsibility.
fn has_blob_wrapper(bytes: &[u8]) -> bool {
    if bytes.first() != Some(&3) {
        return false;
    }
    let Some(&tag) = bytes.get(1) else {
        return false;
    };
    let header = match tag {
        0xc0..=0xf7 => 1,
        0xf8..=0xff => 1 + usize::from(tag - 0xf7),
        _ => return false,
    };
    bytes.get(1 + header).is_some_and(|b| *b >= 0xc0)
}

pub fn decode_raw_transaction(
    request: RawTransactionRequest,
) -> Result<RawTransactionResult, StructuredError> {
    bounded(&request.raw, 1024 * 1024 + 2)?;
    let bytes = hex_bytes(request.raw.trim())?;
    if bytes.is_empty() {
        return Err(invalid("signed transaction is empty"));
    }
    if has_blob_wrapper(&bytes) {
        return Err(invalid(
            "EIP-4844 network wrapper / blob sidecar is not supported; provide the signed transaction payload, without its network wrapper",
        ));
    }
    if bytes[0] < 0xc0 && !(1..=4).contains(&bytes[0]) {
        return Err(invalid(
            "unsupported transaction envelope; expected Legacy RLP or EIP-2718 type 1, 2, 3 or 4",
        ));
    }
    let mut cursor = bytes.as_slice();
    let tx = TxEnvelope::decode_2718(&mut cursor)
        .map_err(|_| invalid("invalid signed transaction encoding"))?;
    if !cursor.is_empty() {
        return Err(invalid(
            "trailing bytes after signed transaction are not allowed",
        ));
    }
    if tx
        .as_eip4844()
        .is_some_and(|signed| signed.tx().as_with_sidecar().is_some())
    {
        return Err(invalid(
            "EIP-4844 network wrapper / blob sidecar is not supported",
        ));
    }
    if tx.encoded_2718() != bytes {
        return Err(invalid(
            "signed transaction does not use canonical encoding",
        ));
    }
    let signature = tx.signature();
    let sender = recover_signature(signature, &tx.signature_hash())?;
    let mut warnings = vec!["A valid EOA signature does not prove execution validity, sufficient balance, nonce eligibility, network support or transaction inclusion.".into()];
    if tx.chain_id().is_none() {
        warnings.push("Legacy transaction has no EIP-155 replay protection.".into());
    }
    if tx.is_eip4844() {
        warnings.push("This is an EIP-4844 transaction payload. Blob sidecars and KZG proofs are not included or verified.".into());
    }
    let authorizations: Vec<_> = tx.authorization_list().unwrap_or_default().iter().map(|authorization| {
        let recovery = authorization.signature().map_err(|_| invalid("invalid authorization signature parity")).and_then(|signature| recover_signature(&signature, &authorization.signature_hash()));
        RawAuthorization {
            chain_id: authorization.chain_id.to_string(), address: authorization.address.to_checksum(None), nonce: authorization.nonce.to_string(),
            signer: recovery.as_ref().ok().map(|a| a.to_checksum(None)), signature_valid: recovery.is_ok(), signature_error: recovery.err().map(|_| "Invalid authorization signature (parity, scalar or low-s/recovery check failed)".into()),
            signature: RawSignature { r: authorization.r().to_string(), s: authorization.s().to_string(), y_parity: authorization.y_parity().to_string() },
        }
    }).collect();
    if !authorizations.is_empty() {
        warnings.push("Authorization recovery does not validate the authority's on-chain nonce, code or chain eligibility. Entries can be skipped during execution.".into());
    }
    Ok(RawTransactionResult {
        transaction_type: tx.tx_type() as u8,
        hash: format!("{:#x}", keccak256(&bytes)),
        sender: sender.to_checksum(None),
        signature_valid: true,
        signature_low_s: true,
        chain_id: tx.chain_id().map(|n| n.to_string()),
        nonce: tx.nonce().to_string(),
        to: tx.to().map(|a| a.to_checksum(None)),
        value: tx.value().to_string(),
        gas_limit: tx.gas_limit().to_string(),
        gas_price: tx.gas_price().map(|n| n.to_string()),
        max_fee_per_gas: tx
            .gas_price()
            .is_none()
            .then(|| tx.max_fee_per_gas().to_string()),
        max_priority_fee_per_gas: tx.max_priority_fee_per_gas().map(|n| n.to_string()),
        max_fee_per_blob_gas: tx.max_fee_per_blob_gas().map(|n| n.to_string()),
        input: format!("0x{}", hex::encode(tx.input())),
        access_list: tx
            .access_list()
            .map(|list| {
                list.iter()
                    .map(|item| RawAccessListItem {
                        address: item.address.to_checksum(None),
                        storage_keys: item
                            .storage_keys
                            .iter()
                            .map(|key| format!("{key:#x}"))
                            .collect(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        blob_versioned_hashes: tx
            .blob_versioned_hashes()
            .unwrap_or_default()
            .iter()
            .map(|hash| format!("{hash:#x}"))
            .collect(),
        authorizations,
        signature: RawSignature {
            r: signature.r().to_string(),
            s: signature.s().to_string(),
            y_parity: u8::from(signature.v()).to_string(),
        },
        encoded_bytes: bytes.len().to_string(),
        warnings,
    })
}
