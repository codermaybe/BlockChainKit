//! Explicit, local-only interpretation of RPC evidence. The caller performs returned reads
//! through the durable inspection lifecycle; no endpoint or ABI service is contacted here.
use crate::domain::{
    abi_directory::DirectoryArtifact,
    error::{StructuredError, invalid_request},
    plan::Address,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const IMPLEMENTATION_SLOT: &str =
    "0x360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc";
pub const BEACON_SLOT: &str = "0xa3f0ad74e5423aebfd80d3ef4346578335a9a72aeaee59ff6cb3582b35133d50";
const MAX_HOPS: usize = 8;
const MAX_CODE: usize = 64 * 1024;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractObservation {
    pub address: String,
    pub code: String,
    pub implementation_word: Option<String>,
    pub beacon_word: Option<String>,
    pub beacon_result: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolveContractRequest {
    pub target_address: String,
    pub block: String,
    pub observations: Vec<ContractObservation>,
}
#[derive(Debug, Serialize)]
pub struct ResolutionRead {
    pub address: String,
    pub method: String,
    pub params: Value,
}
#[derive(Debug, Serialize)]
pub struct ResolutionHop {
    pub address: String,
    pub kind: String,
    pub next_address: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct ContractResolution {
    pub target_address: String,
    pub resolved_address: String,
    pub hops: Vec<ResolutionHop>,
    pub reads: Vec<ResolutionRead>,
    pub complete: bool,
    pub warnings: Vec<String>,
}
fn address(raw: &str) -> Result<String, StructuredError> {
    Ok(Address::parse(raw)?.as_str().to_owned())
}
pub(crate) fn bytes(raw: &str) -> Result<Vec<u8>, StructuredError> {
    let raw = raw
        .strip_prefix("0x")
        .ok_or_else(|| invalid_request("Bytecode must be 0x-prefixed hex"))?;
    if raw.len() > MAX_CODE * 2 {
        return Err(invalid_request("Runtime bytecode exceeds 64 KiB"));
    }
    hex::decode(raw).map_err(|_| invalid_request("Invalid runtime bytecode hex"))
}
fn word_address(raw: &str) -> Result<Option<String>, StructuredError> {
    let word = raw
        .strip_prefix("0x")
        .and_then(|s| hex::decode(s).ok())
        .filter(|v| v.len() == 32)
        .ok_or_else(|| invalid_request("Proxy evidence must be a complete 32-byte word"))?;
    if word[..12].iter().any(|b| *b != 0) {
        return Err(invalid_request("Proxy address word has nonzero high bytes"));
    }
    if word[12..].iter().all(|b| *b == 0) {
        return Ok(None);
    }
    address(&format!("0x{}", hex::encode(&word[12..]))).map(Some)
}
fn read(address: &str, method: &str, params: Value) -> ResolutionRead {
    ResolutionRead {
        address: address.into(),
        method: method.into(),
        params,
    }
}
pub fn resolve_contract(
    request: ResolveContractRequest,
) -> Result<ContractResolution, StructuredError> {
    if request.observations.len() > MAX_HOPS {
        return Err(invalid_request(
            "Contract resolution accepts at most 8 address observations",
        ));
    }
    let block = request.block;
    let block_digits = block.strip_prefix("0x").filter(|s| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| invalid_request("Resolve at a concrete 0x block number; obtain eth_blockNumber once before collecting observations"))?;
    if block_digits.len() > 1 && block_digits.starts_with('0') {
        return Err(invalid_request(
            "Block number must be a canonical RPC quantity without leading zeroes",
        ));
    }
    let target = address(&request.target_address)?;
    let mut observations = std::collections::HashMap::new();
    for item in request.observations {
        let key = address(&item.address)?;
        bytes(&item.code)?;
        if observations.insert(key, item).is_some() {
            return Err(invalid_request(
                "Duplicate address observations are ambiguous",
            ));
        }
    }
    let mut result = ContractResolution { target_address: target.clone(), resolved_address: target, hops: vec![], reads: vec![], complete: false,
        warnings: vec!["Resolution interprets supplied RPC evidence, not proof of ABI ownership. EIP-1967 slot links are candidates, not proof of proxy bytecode; delegatecall storage context may differ from code addresses. Calls must keep the original target address. All supplied evidence must come from the requested pinned block.".into()] };
    let mut seen = std::collections::HashSet::new();
    for _ in 0..MAX_HOPS {
        let current = result.resolved_address.clone();
        if !seen.insert(current.clone()) {
            result
                .warnings
                .push("Resolution cycle detected; no ABI selected".into());
            return Ok(result);
        }
        let Some(observation) = observations.get(&current) else {
            result
                .reads
                .push(read(&current, "eth_getCode", json!([current, block])));
            return Ok(result);
        };
        let code = bytes(&observation.code)?;
        if code.is_empty() {
            result.hops.push(ResolutionHop {
                address: current,
                kind: "no_code".into(),
                next_address: None,
            });
            result.complete = true;
            return Ok(result);
        }
        let (kind, next) = if code.len() == 23 && code[..3] == [0xef, 0x01, 0x00] {
            if result.hops.last().is_some_and(|hop| hop.kind == "eip7702") {
                result.warnings.push("Nested EIP-7702 designation is not followed by the protocol; stopped without claiming executable implementation code".into());
                return Ok(result);
            }
            (
                "eip7702",
                Some(address(&format!("0x{}", hex::encode(&code[3..])))?),
            )
        } else if code.len() == 45
            && code[..10] == [0x36, 0x3d, 0x3d, 0x37, 0x3d, 0x3d, 0x3d, 0x36, 0x3d, 0x73]
            && code[30..]
                == [
                    0x5a, 0xf4, 0x3d, 0x82, 0x80, 0x3e, 0x90, 0x3d, 0x91, 0x60, 0x2b, 0x57, 0xfd,
                    0x5b, 0xf3,
                ]
        {
            (
                "eip1167",
                Some(address(&format!("0x{}", hex::encode(&code[10..30])))?),
            )
        } else {
            let mut missing = false;
            if observation.implementation_word.is_none() {
                result.reads.push(read(
                    &current,
                    "eth_getStorageAt",
                    json!([current, IMPLEMENTATION_SLOT, block]),
                ));
                missing = true;
            }
            if observation.beacon_word.is_none() {
                result.reads.push(read(
                    &current,
                    "eth_getStorageAt",
                    json!([current, BEACON_SLOT, block]),
                ));
                missing = true;
            }
            if missing {
                return Ok(result);
            }
            let implementation = word_address(
                observation
                    .implementation_word
                    .as_deref()
                    .unwrap_or_default(),
            )?;
            let beacon = word_address(observation.beacon_word.as_deref().unwrap_or_default())?;
            if implementation.is_some() && beacon.is_some() {
                result.warnings.push("Both EIP-1967 implementation and beacon slots are populated; ambiguous, choose manually".into());
                return Ok(result);
            }
            if let Some(next) = implementation {
                ("eip1967_implementation", Some(next))
            } else if let Some(beacon) = beacon {
                let Some(raw) = observation.beacon_result.as_deref() else {
                    result.reads.push(read(
                        &beacon,
                        "eth_call",
                        json!([{"to":beacon,"data":"0x5c60da1b"},block]),
                    ));
                    return Ok(result);
                };
                let next = word_address(raw)?.ok_or_else(|| {
                    invalid_request("Beacon implementation() returned the zero address")
                })?;
                result.warnings.push(format!("Beacon implementation supplied by {beacon}; beacon execution semantics are not proven"));
                ("eip1967_beacon", Some(next))
            } else {
                ("runtime", None)
            }
        };
        result.hops.push(ResolutionHop {
            address: current,
            kind: kind.into(),
            next_address: next.clone(),
        });
        match next {
            Some(next) => result.resolved_address = next,
            None => {
                result.complete = true;
                return Ok(result);
            }
        }
    }
    result
        .warnings
        .push("Resolution stopped at the 8-hop bound; no ABI selected".into());
    Ok(result)
}

/// Match only compiler-declared mutable byte ranges. Metadata is not stripped or guessed.
pub fn match_artifact(
    actual: &[u8],
    artifact: &DirectoryArtifact,
) -> Result<Option<(String, usize)>, StructuredError> {
    if actual.is_empty() {
        return Ok(None);
    }
    let Some(runtime) = artifact.deployed_bytecode.as_ref() else {
        return Ok(None);
    };
    let Some(raw) = runtime
        .as_str()
        .or_else(|| runtime.get("object").and_then(Value::as_str))
    else {
        return Ok(None);
    };
    let raw = raw.strip_prefix("0x").unwrap_or(raw);
    if raw.is_empty() || raw.len() != actual.len() * 2 || raw.len() > MAX_CODE * 2 {
        return Ok(None);
    }
    let mut masks = vec![false; actual.len()];
    fn ranges(value: &Value, masks: &mut [bool], depth: usize) -> Result<(), StructuredError> {
        if depth > 8 {
            return Err(invalid_request("Compiler reference nesting exceeds 8"));
        }
        match value {
            Value::Object(map) if map.contains_key("start") || map.contains_key("length") => {
                let start = map
                    .get("start")
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| invalid_request("Invalid compiler reference start"))?;
                let len = map
                    .get("length")
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| invalid_request("Invalid compiler reference length"))?;
                let end = start
                    .checked_add(len)
                    .filter(|n| *n <= masks.len())
                    .ok_or_else(|| {
                        invalid_request("Compiler reference outside deployed bytecode")
                    })?;
                masks[start..end].fill(true);
            }
            Value::Object(map) => {
                for child in map.values() {
                    ranges(child, masks, depth + 1)?;
                }
            }
            Value::Array(items) => {
                for child in items {
                    ranges(child, masks, depth + 1)?;
                }
            }
            _ => return Err(invalid_request("Invalid compiler bytecode reference map")),
        }
        Ok(())
    }
    if let Some(value) = &artifact.immutable_references {
        ranges(value, &mut masks, 0)?;
    }
    if let Some(value) = &artifact.link_references {
        ranges(value, &mut masks, 0)?;
    }
    let raw = raw.as_bytes();
    for (index, byte) in actual.iter().enumerate() {
        if masks[index] {
            continue;
        }
        let pair = std::str::from_utf8(&raw[index * 2..index * 2 + 2])
            .map_err(|_| invalid_request("Compiler bytecode is not ASCII"))?;
        let expected = u8::from_str_radix(pair, 16).map_err(|_| {
            invalid_request("Unresolved library placeholder lacks a compiler linkReferences mask")
        })?;
        if *byte != expected {
            return Ok(None);
        }
    }
    let masked = masks.iter().filter(|b| **b).count();
    if masked == masks.len() {
        return Err(invalid_request(
            "Compiler masks cover all runtime bytes; candidate provides no matching evidence",
        ));
    }
    let exact = hex::decode(raw)
        .ok()
        .is_some_and(|expected| expected == actual);
    Ok(Some((
        if exact { "exact" } else { "masked" }.into(),
        masked,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn artifact(runtime: &str, immutable: Value, links: Value) -> DirectoryArtifact {
        DirectoryArtifact {
            source: crate::domain::abi_directory::AbiSource {
                root: "/local".into(),
                relative_path: "C.json".into(),
                contract_name: "C".into(),
                source_name: None,
                file_digest: "digest".into(),
            },
            storage_layout: None,
            deployed_bytecode: Some(json!(runtime)),
            immutable_references: Some(immutable),
            link_references: Some(links),
        }
    }
    #[test]
    fn masks_only_compiler_declared_immutable_or_link_ranges() {
        let immutable = artifact(
            "0x60000060",
            json!({"0":[{"start":1,"length":2}]}),
            json!({}),
        );
        assert_eq!(
            match_artifact(&[0x60, 0xff, 0xee, 0x60], &immutable).unwrap(),
            Some(("masked".into(), 2))
        );
        assert_eq!(
            match_artifact(&[0x61, 0xff, 0xee, 0x60], &immutable).unwrap(),
            None
        );
        assert_eq!(
            match_artifact(&[0x60, 0, 0, 0x60], &immutable).unwrap(),
            Some(("exact".into(), 2))
        );
        let linked = artifact(
            "0x60____60",
            json!({}),
            json!({"A.sol":{"Lib":[{"start":1,"length":2}]}}),
        );
        assert_eq!(
            match_artifact(&[0x60, 0xff, 0xee, 0x60], &linked).unwrap(),
            Some(("masked".into(), 2))
        );
        let invalid = artifact("0x6000", json!({"0":[{"start":0,"length":2}]}), json!({}));
        assert!(match_artifact(&[0x60, 0], &invalid).is_err());
    }
    #[test]
    fn duplicate_observations_are_not_chosen() {
        let a = "0x1111111111111111111111111111111111111111";
        let item = ContractObservation {
            address: a.into(),
            code: "0x01".into(),
            implementation_word: None,
            beacon_word: None,
            beacon_result: None,
        };
        assert!(
            resolve_contract(ResolveContractRequest {
                target_address: a.into(),
                block: "0x1".into(),
                observations: vec![item.clone(), item]
            })
            .is_err()
        );
    }
    #[test]
    fn polluted_address_word_is_rejected() {
        assert!(word_address(&format!("0x01{}", "00".repeat(31))).is_err());
    }
    #[test]
    fn delegation_cycles_remain_incomplete() {
        let a = "0x1111111111111111111111111111111111111111";
        let result = resolve_contract(ResolveContractRequest {
            target_address: a.into(),
            block: "0x1".into(),
            observations: vec![ContractObservation {
                address: a.into(),
                code: format!("0xef0100{}", &a[2..]),
                implementation_word: None,
                beacon_word: None,
                beacon_result: None,
            }],
        })
        .unwrap();
        assert!(!result.complete);
        assert!(result.warnings.iter().any(|w| w.contains("cycle")));
    }
    #[test]
    fn nested_delegation_is_not_executable_resolution() {
        let a = "0x1111111111111111111111111111111111111111";
        let b = "0x2222222222222222222222222222222222222222";
        let c = "0x3333333333333333333333333333333333333333";
        let observation = |address: &str, next: &str| ContractObservation {
            address: address.into(),
            code: format!("0xef0100{}", &next[2..]),
            implementation_word: None,
            beacon_word: None,
            beacon_result: None,
        };
        let result = resolve_contract(ResolveContractRequest {
            target_address: a.into(),
            block: "0x1".into(),
            observations: vec![observation(a, b), observation(b, c)],
        })
        .unwrap();
        assert!(!result.complete);
        assert_eq!(result.resolved_address, b);
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.contains("Nested EIP-7702"))
        );
    }
    #[test]
    fn canonical_clone_requests_implementation_code_without_guessing_slots() {
        let target = "0x1111111111111111111111111111111111111111";
        let implementation = "0x2222222222222222222222222222222222222222";
        let result = resolve_contract(ResolveContractRequest {
            target_address: target.into(),
            block: "0x123".into(),
            observations: vec![ContractObservation {
                address: target.into(),
                code: format!(
                    "0x363d3d373d3d3d363d73{}5af43d82803e903d91602b57fd5bf3",
                    &implementation[2..]
                ),
                implementation_word: None,
                beacon_word: None,
                beacon_result: None,
            }],
        })
        .unwrap();
        assert_eq!(result.hops[0].kind, "eip1167");
        assert_eq!(result.resolved_address, implementation);
        assert_eq!(result.reads.len(), 1);
        assert_eq!(result.reads[0].params, json!([implementation, "0x123"]));
    }
}
