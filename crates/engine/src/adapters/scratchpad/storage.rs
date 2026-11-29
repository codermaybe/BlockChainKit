use super::{bounded, hex_bytes, invalid};
use crate::domain::{error::StructuredError, scratchpad::*};
use alloy_primitives::{Address, U256, keccak256};

pub(super) fn number(input: &str) -> Result<U256, StructuredError> {
    bounded(input, 80)?;
    let input = input.trim();
    let (digits, radix) = input.strip_prefix("0x").map_or((input, 10), |v| (v, 16));
    if digits.is_empty()
        || !digits.bytes().all(|b| {
            if radix == 10 {
                b.is_ascii_digit()
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return Err(invalid("expected an unsigned decimal or 0x uint256"));
    }
    U256::from_str_radix(digits, radix).map_err(|_| invalid("integer exceeds uint256"))
}
pub(super) fn address(input: &str) -> Result<Address, StructuredError> {
    if input.len() != 42 || !input.starts_with("0x") {
        return Err(invalid(
            "address must contain exactly 20 bytes prefixed with 0x",
        ));
    }
    input.parse().map_err(|_| invalid("invalid EVM address"))
}
pub(super) fn word(input: &str) -> Result<[u8; 32], StructuredError> {
    if input.len() != 66 {
        return Err(invalid("expected exactly 32 hex bytes"));
    }
    hex_bytes(input)?
        .try_into()
        .map_err(|_| invalid("expected exactly 32 hex bytes"))
}
fn hex_word(value: U256) -> String {
    format!("0x{}", hex::encode(value.to_be_bytes::<32>()))
}
fn step(name: &str, value: String) -> ScratchpadField {
    ScratchpadField {
        name: name.into(),
        value,
    }
}

pub fn calculate_storage_slot(
    request: StorageSlotRequest,
) -> Result<StorageSlotResult, StructuredError> {
    let mut offset = U256::ZERO;
    let mut width = None;
    let mut steps = Vec::new();
    let (slot, formula) = match request {
        StorageSlotRequest::Mapping { slot, keys } => {
            if !(1..=2).contains(&keys.len()) {
                return Err(invalid("mapping requires one or two keys"));
            }
            let mut slot = number(&slot)?;
            steps.push(step("base_slot", hex_word(slot)));
            for (index, key) in keys.into_iter().enumerate() {
                let key = match key {
                    StorageKey::Address { value } => {
                        let mut bytes = [0; 32];
                        bytes[12..].copy_from_slice(address(value.trim())?.as_slice());
                        bytes
                    }
                    StorageKey::Uint256 { value } => number(&value)?.to_be_bytes::<32>(),
                    StorageKey::Bytes32 { value } => word(value.trim())?,
                };
                let mut preimage = [0; 64];
                preimage[..32].copy_from_slice(&key);
                preimage[32..].copy_from_slice(&slot.to_be_bytes::<32>());
                slot = U256::from_be_slice(keccak256(preimage).as_slice());
                steps.push(step(
                    &format!("key_{}_word", index + 1),
                    format!("0x{}", hex::encode(key)),
                ));
                steps.push(step(&format!("level_{}_slot", index + 1), hex_word(slot)));
            }
            (
                slot,
                "slot₁ = keccak256(pad32(key₁) || pad32(p)); slot₂ = keccak256(pad32(key₂) || slot₁)",
            )
        }
        StorageSlotRequest::DynamicArray {
            slot,
            index,
            layout,
        } => {
            let base =
                U256::from_be_slice(keccak256(number(&slot)?.to_be_bytes::<32>()).as_slice());
            let index = number(&index)?;
            steps.push(step("array_data_base", hex_word(base)));
            match layout {
                ArrayElementLayout::Packed { bits } => {
                    bounded(&bits, 3)?;
                    let bits: u16 = bits.parse().map_err(|_| {
                        invalid("element width must be 8..256 bits in multiples of 8")
                    })?;
                    if bits == 0 || bits > 256 || !bits.is_multiple_of(8) {
                        return Err(invalid(
                            "element width must be 8..256 bits in multiples of 8",
                        ));
                    }
                    let per_slot = U256::from(256 / bits);
                    offset = (index % per_slot) * U256::from(bits);
                    width = Some(bits.to_string());
                    steps.push(step("elements_per_slot", per_slot.to_string()));
                    (
                        base.wrapping_add(index / per_slot),
                        "keccak256(pad32(p)) + floor(index / floor(256 / bits)); bit offset = (index % floor(256 / bits)) × bits; offset starts at least-significant byte",
                    )
                }
                ArrayElementLayout::Words { words, word_offset } => {
                    let words = number(&words)?;
                    let word_offset = number(&word_offset)?;
                    if words == U256::ZERO || word_offset >= words {
                        return Err(invalid(
                            "word span must be positive and word offset must be smaller than the span",
                        ));
                    }
                    width = Some("256".into());
                    steps.push(step("element_word_span", words.to_string()));
                    steps.push(step("word_offset", word_offset.to_string()));
                    (
                        base.wrapping_add(index.wrapping_mul(words))
                            .wrapping_add(word_offset),
                        "keccak256(pad32(p)) + index × element_word_span + word_offset (mod 2²⁵⁶); multiword layout must be supplied explicitly",
                    )
                }
            }
        }
        StorageSlotRequest::Erc7201 { namespace } => {
            bounded(&namespace, 1024)?;
            if namespace.is_empty() {
                return Err(invalid("namespace must not be empty"));
            }
            let hash = U256::from_be_slice(keccak256(namespace.as_bytes()).as_slice());
            let first = hash.wrapping_sub(U256::from(1));
            steps.push(step("namespace_hash", hex_word(hash)));
            steps.push(step("hash_minus_one", hex_word(first)));
            let root = U256::from_be_slice(keccak256(first.to_be_bytes::<32>()).as_slice())
                & !U256::from(255);
            (
                root,
                "keccak256(abi.encode(uint256(keccak256(bytes(namespace))) - 1)) & ~bytes32(uint256(0xff))",
            )
        }
    };
    Ok(StorageSlotResult {
        slot: slot.to_string(),
        slot_hex: hex_word(slot),
        byte_offset: (offset / U256::from(8)).to_string(),
        bit_offset: offset.to_string(),
        bit_width: width,
        formula: formula.into(),
        steps,
    })
}
