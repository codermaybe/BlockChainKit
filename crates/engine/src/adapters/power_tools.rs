//! Bounded offline computation and ephemeral CPU search; no network dispatcher.
use crate::domain::{
    error::{StructuredError, invalid_request},
    power_tools::*,
};
use alloy_primitives::{B256, Signature};
use coins_bip32::xkeys::{Parent, XPriv};
use zeroize::Zeroizing;

mod numeric;
mod rlp;
mod vanity;
pub use vanity::PowerToolsState;

fn invalid(message: &str) -> StructuredError {
    invalid_request(message)
}
fn result(output: String, details: Vec<String>) -> PowerToolResult {
    PowerToolResult {
        output,
        details,
        warning: None,
    }
}
fn hex_bytes(input: &str, limit: usize) -> Result<Vec<u8>, StructuredError> {
    if input.len() > limit.saturating_mul(2) + 2 {
        return Err(invalid("hex input exceeds its byte limit"));
    }
    let raw = input
        .strip_prefix("0x")
        .ok_or_else(|| invalid("hex bytes must start with 0x"))?;
    if raw.len() % 2 != 0 {
        return Err(invalid("hex bytes require an even number of digits"));
    }
    hex::decode(raw).map_err(|_| invalid("invalid hex bytes"))
}

pub fn run(request: PowerToolRequest) -> Result<PowerToolResult, StructuredError> {
    match request {
        PowerToolRequest::Units {
            input,
            decimals,
            direction,
        } => numeric::units(input, decimals, direction),
        PowerToolRequest::Uint256 {
            left,
            right,
            operation,
        } => numeric::arithmetic(left, right, operation),
        PowerToolRequest::SignedInteger {
            input,
            bits,
            direction,
        } => numeric::signed(input, bits, direction),
        PowerToolRequest::RlpEncode { input } => rlp::encode(input),
        PowerToolRequest::RlpDecode { input } => rlp::decode(input),
    }
}

pub fn signature_components(
    request: SignatureComponentsRequest,
) -> Result<SignatureComponents, StructuredError> {
    let raw = hex_bytes(&request.signature, 65)?;
    let signature = match raw.len() {
        64 => Signature::from_erc2098(&raw),
        65 if matches!(raw[64], 0 | 1 | 27 | 28) => {
            Signature::from_raw(&raw).map_err(|_| invalid("invalid signature"))?
        }
        _ => {
            return Err(invalid(
                "signature must be 64-byte ERC-2098 or 65-byte r/s/v with v 0/1/27/28",
            ));
        }
    };
    let recovered_address = request
        .digest
        .map(|digest| {
            if digest.len() != 66 || !digest.starts_with("0x") {
                return Err(invalid("digest must be exactly 32 bytes with 0x prefix"));
            }
            let digest: B256 = digest
                .parse()
                .map_err(|_| invalid("invalid signature digest"))?;
            signature
                .recover_address_from_prehash(&digest)
                .map(|address| format!("{address:#x}"))
                .map_err(|_| invalid("signature cannot recover an EOA"))
        })
        .transpose()?;
    let bytes = signature.as_bytes();
    Ok(SignatureComponents {
        r: format!("0x{}", hex::encode(&bytes[..32])),
        s: format!("0x{}", hex::encode(&bytes[32..64])),
        v: 27 + u8::from(signature.v()),
        y_parity: u8::from(signature.v()),
        input_is_low_s: signature.normalize_s().is_none(),
        recovered_address,
    })
}

pub fn derive_accounts(
    mut request: DeriveAccountsRequest,
) -> Result<DerivedAccounts, StructuredError> {
    let mnemonic = Zeroizing::new(std::mem::take(&mut request.mnemonic));
    let passphrase = Zeroizing::new(std::mem::take(&mut request.passphrase));
    if mnemonic.len() > 1024 || passphrase.len() > 1024 {
        return Err(invalid(
            "mnemonic and passphrase are limited to 1024 bytes each",
        ));
    }
    let parsed = bip39::Mnemonic::parse_in(bip39::Language::English, mnemonic.trim())
        .map_err(|_| invalid("invalid English BIP-39 mnemonic"))?;
    let seed = Zeroizing::new(parsed.to_seed(passphrase.as_str()));
    let master = XPriv::root_from_seed(seed.as_ref(), None)
        .map_err(|_| invalid("could not derive mnemonic root"))?;
    let account = master
        .derive_path("m/44'/60'/0'/0")
        .map_err(|_| invalid("could not derive Ethereum account path"))?;
    let mut accounts = Vec::with_capacity(20);
    for index in 0..20 {
        let path = format!("m/44'/60'/0'/0/{index}");
        let child = account
            .derive_child(index)
            .map_err(|_| invalid("could not derive account child"))?;
        let key: &coins_bip32::ecdsa::SigningKey = child.as_ref();
        let public_key = key.verifying_key().to_sec1_point(false);
        let address = alloy_primitives::Address::from_raw_public_key(&public_key.as_bytes()[1..]);
        accounts.push(EphemeralAccount {
            path,
            address: format!("{address:#x}"),
        });
    }
    Ok(DerivedAccounts { accounts })
}
