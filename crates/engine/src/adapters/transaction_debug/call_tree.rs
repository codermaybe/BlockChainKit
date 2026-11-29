//! A bounded callTracer projection. Address bindings are explicit ABI claims,
//! never inferred from a selector match or a successful ABI decode.
use super::{DebugAbi, log_quantity};
use crate::domain::{
    abi_directory::AbiDocument,
    plan::Address,
    transaction_debug::{
        CallTraceDiagnostic, CallTraceFrame, DecodeError, DecodeItem, FrozenTraceAbiBinding,
    },
};
use serde_json::Value;

const MAX_FRAMES: usize = 256;
const MAX_DEPTH: usize = 32;

pub(crate) fn project(
    raw: Value,
    source: &str,
    focus: &Address,
    abi: &AbiDocument,
    bindings: &[FrozenTraceAbiBinding],
    candidates: &[crate::domain::transaction_debug::FrozenTraceCandidateAbi],
) -> CallTraceDiagnostic {
    let mut count = 0;
    let documents = std::iter::once((focus.as_str().to_owned(), abi)).chain(
        bindings
            .iter()
            .map(|binding| (binding.address.as_str().to_owned(), &binding.abi)),
    );
    let decoders: std::collections::BTreeMap<_, _> = documents
        .filter_map(|(address, document)| {
            DebugAbi::new(&document.abi)
                .ok()
                .map(|decoder| (address, decoder))
        })
        .collect();
    let decoded = frame(
        &raw,
        "0".into(),
        None,
        0,
        &mut count,
        focus,
        abi,
        bindings,
        &decoders,
        candidates,
    );
    match decoded {
        Ok(root) => CallTraceDiagnostic {
            source: source.into(),
            root: Some(root),
            frame_count: count,
            error: None,
            raw: Some(raw),
        },
        Err(error) => CallTraceDiagnostic {
            source: source.into(),
            root: None,
            frame_count: count,
            error: Some(error),
            raw: Some(raw),
        },
    }
}
fn bad(message: &str) -> DecodeError {
    DecodeError::new("malformed_trace", message)
}
fn address(raw: Option<&Value>) -> Result<Option<String>, DecodeError> {
    raw.filter(|v| !v.is_null())
        .map(|value| {
            value
                .as_str()
                .and_then(|v| Address::parse(v).ok())
                .map(|a| a.as_str().into())
                .ok_or_else(|| bad("Trace address is malformed"))
        })
        .transpose()
}
fn quantity(raw: &Value, key: &str) -> Result<Option<String>, DecodeError> {
    raw.get(key)
        .map(|value| {
            log_quantity(value)
                .ok_or_else(|| bad("Trace gas or value is not an exact RPC quantity"))
        })
        .transpose()
}
fn bytes<'a>(raw: &'a Value, key: &str) -> Result<&'a str, DecodeError> {
    let value = match raw.get(key) {
        None => "0x",
        Some(value) => value
            .as_str()
            .ok_or_else(|| bad("Trace input/output must be hex strings"))?,
    };
    if !value.starts_with("0x")
        || !value.len().is_multiple_of(2)
        || !value[2..].bytes().all(|v| v.is_ascii_hexdigit())
    {
        return Err(bad("Trace input/output is not hex data"));
    }
    Ok(value)
}
#[allow(clippy::too_many_arguments)]
fn frame(
    raw: &Value,
    path: String,
    parent_context: Option<&str>,
    depth: usize,
    count: &mut usize,
    focus: &Address,
    abi: &AbiDocument,
    bindings: &[FrozenTraceAbiBinding],
    decoders: &std::collections::BTreeMap<String, DebugAbi>,
    candidates: &[crate::domain::transaction_debug::FrozenTraceCandidateAbi],
) -> Result<CallTraceFrame, DecodeError> {
    *count += 1;
    if depth > MAX_DEPTH || *count > MAX_FRAMES {
        return Err(DecodeError::new(
            "trace_capacity",
            "Call tree exceeds 256 frames or 32 levels; inspect retained raw evidence",
        ));
    }
    if !raw.is_object() {
        return Err(bad("Call frame must be an object"));
    }
    let call_type = raw["type"]
        .as_str()
        .map(str::to_ascii_uppercase)
        .filter(|s| {
            matches!(
                s.as_str(),
                "CALL"
                    | "CALLCODE"
                    | "DELEGATECALL"
                    | "STATICCALL"
                    | "CREATE"
                    | "CREATE2"
                    | "SELFDESTRUCT"
            )
        })
        .ok_or_else(|| bad("Unknown callTracer frame type"))?;
    let from = address(raw.get("from"))?.ok_or_else(|| bad("Call frame has no from address"))?;
    let destination = address(raw.get("to"))?;
    let code_address = if call_type == "SELFDESTRUCT" {
        Some(from.clone())
    } else {
        destination
    };
    let delegated = matches!(call_type.as_str(), "DELEGATECALL" | "CALLCODE");
    let context_address = if delegated {
        parent_context
            .map(str::to_owned)
            .or_else(|| Some(from.clone()))
    } else {
        code_address.clone()
    };
    let selected = bindings
        .iter()
        .find(|binding| Some(binding.address.as_str()) == code_address.as_deref())
        .map(|b| (b.address.as_str(), &b.abi))
        .or_else(|| {
            (code_address.as_deref() == Some(focus.as_str())).then_some((focus.as_str(), abi))
        })
        .or_else(|| {
            if delegated {
                bindings
                    .iter()
                    .find(|binding| Some(binding.address.as_str()) == context_address.as_deref())
                    .map(|b| (b.address.as_str(), &b.abi))
                    .or_else(|| {
                        (context_address.as_deref() == Some(focus.as_str()))
                            .then_some((focus.as_str(), abi))
                    })
            } else {
                None
            }
        });
    let raw_input = bytes(raw, "input")?;
    let raw_output = bytes(raw, "output")?;
    let error = raw
        .get("error")
        .filter(|v| !v.is_null())
        .map(|value| {
            value
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= 4096)
                .map(str::to_owned)
                .ok_or_else(|| bad("Call frame error is malformed"))
        })
        .transpose()?;
    let ordinary_call = matches!(
        call_type.as_str(),
        "CALL" | "DELEGATECALL" | "STATICCALL" | "CALLCODE"
    );
    let (input, output) = match selected.filter(|_| ordinary_call) {
        Some((address, _)) => {
            let decoder = decoders
                .get(address)
                .ok_or_else(|| bad("Frozen ABI is invalid"))?;
            (
                decoder.input(raw_input),
                if error.is_some() {
                    decoder.revert(raw_output)
                } else {
                    decoder.output(raw_input, raw_output)
                },
            )
        }
        None if !ordinary_call => (
            DecodeItem::error(
                raw_input,
                "frame_type",
                "Creation and selfdestruct frames do not contain function calldata",
            ),
            DecodeItem::error(
                raw_output,
                "frame_type",
                "Creation and selfdestruct output is retained as raw evidence",
            ),
        ),
        None => (
            DecodeItem::error(
                raw_input,
                "unbound_address",
                "No ABI is bound to this code or execution address",
            ),
            DecodeItem::error(
                raw_output,
                "unbound_address",
                "No ABI is bound to this code or execution address",
            ),
        ),
    };
    let mut calls = Vec::new();
    if let Some(children) = raw.get("calls") {
        let children = children
            .as_array()
            .ok_or_else(|| bad("Frame calls must be an array"))?;
        if children.len() > MAX_FRAMES {
            return Err(DecodeError::new(
                "trace_capacity",
                "Call tree exceeds 256 frames",
            ));
        }
        for (index, child) in children.iter().enumerate() {
            calls.push(frame(
                child,
                format!("{path}.{index}"),
                context_address.as_deref(),
                depth + 1,
                count,
                focus,
                abi,
                bindings,
                decoders,
                candidates,
            )?);
        }
    }
    let failed_path = error.is_some() || calls.iter().any(|child| child.failed_path);
    let mut candidate_count = 0;
    let mut matched_candidates = Vec::new();
    if input_is_unresolved(&input)
        && ordinary_call
        && let Some(selector) = raw_input.get(..10)
    {
        for candidate in candidates {
            for function in &candidate.selectors {
                if function.selector.eq_ignore_ascii_case(selector) {
                    candidate_count += 1;
                    if matched_candidates.len() < 16 {
                        matched_candidates.push(
                            crate::domain::transaction_debug::TraceAbiCandidate {
                                signature: function.signature.clone(),
                                selector: function.selector.clone(),
                                source: candidate.source.clone(),
                                selection: candidate.selection.clone(),
                            },
                        );
                    }
                }
            }
        }
    }
    Ok(CallTraceFrame {
        path,
        call_type,
        from,
        code_address,
        context_address,
        value: quantity(raw, "value")?,
        gas: quantity(raw, "gas")?,
        gas_used: quantity(raw, "gasUsed")?,
        error,
        failed_path,
        abi_binding_address: selected.map(|(a, _)| a.into()),
        abi_source: selected.and_then(|(_, a)| a.source.clone()),
        abi_digest: selected.map(|(_, a)| a.abi_digest.clone()),
        input,
        output,
        calls,
        candidates: matched_candidates,
        candidate_count,
    })
}

fn input_is_unresolved(input: &DecodeItem) -> bool {
    matches!(input, DecodeItem::Error { .. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn addr(byte: &str) -> String {
        format!("0x{}", byte.repeat(20))
    }
    fn document() -> AbiDocument {
        AbiDocument {
            abi: r#"["function value() returns (uint256)","error Denied(uint256)"]"#.into(),
            abi_digest: "digest".into(),
            source: None,
        }
    }
    fn call(to: &str) -> Value {
        json!({"type":"CALL","from":addr("11"),"to":to,"input":format!("0x{}",hex::encode(&alloy_primitives::keccak256("value()")[..4])),"output":format!("0x{:064x}",9),"value":"0x0","gas":"0x10000","gasUsed":"0x100"})
    }
    #[test]
    fn delegate_context_preserves_proxy_address_and_decodes_success_output() {
        let proxy = addr("22");
        let mut raw = call(&proxy);
        let mut delegated = call(&addr("33"));
        delegated["type"] = json!("DELEGATECALL");
        delegated["from"] = json!(proxy);
        raw["calls"] = json!([delegated]);
        let result = project(
            raw.clone(),
            "debug_traceTransaction",
            &Address::parse(&proxy).unwrap(),
            &document(),
            &[],
            &[],
        );
        assert_eq!(result.raw, Some(raw));
        assert!(result.error.is_none());
        let root = result.root.unwrap();
        let child = &root.calls[0];
        assert_eq!(child.context_address, Some(proxy.clone()));
        assert_eq!(child.code_address, Some(addr("33")));
        assert_eq!(child.abi_binding_address, Some(proxy));
        let DecodeItem::Decoded { decoded, .. } = &child.output else {
            panic!("output was not decoded")
        };
        assert_eq!(decoded.parameters[0].value, "9");
        assert!(!root.failed_path);
    }
    #[test]
    fn failure_paths_keep_unbound_evidence_and_have_bounded_capacity() {
        let proxy = addr("22");
        let mut raw = call(&proxy);
        let mut child = call(&addr("33"));
        child["error"] = json!("execution reverted");
        child["output"] = json!("0xdeadbeef");
        raw["calls"] = json!([child]);
        let result = project(
            raw,
            "debug_traceCall",
            &Address::parse(&proxy).unwrap(),
            &document(),
            &[],
            &[],
        );
        let root = result.root.unwrap();
        assert!(root.failed_path);
        assert!(
            matches!(&root.calls[0].output,DecodeItem::Error{error,..} if error.kind=="unbound_address")
        );
        let mut raw = call(&proxy);
        raw["calls"] = json!(vec![call(&proxy); 257]);
        let result = project(
            raw.clone(),
            "debug_traceCall",
            &Address::parse(&proxy).unwrap(),
            &document(),
            &[],
            &[],
        );
        assert!(result.root.is_none());
        assert_eq!(result.error.unwrap().kind, "trace_capacity");
        assert_eq!(result.raw, Some(raw));
    }
    #[test]
    fn unbound_selector_candidates_keep_collisions_and_source_without_claiming_a_decode() {
        use crate::domain::{
            abi_directory::{AbiSelector, AbiSource, ReadDirectoryAbiRequest},
            transaction_debug::FrozenTraceCandidateAbi,
        };
        let mut raw = call(&addr("44"));
        raw["input"] = json!(format!("0x42966c68{}", "00".repeat(32)));
        let source = AbiSource {
            root: "/project".into(),
            relative_path: "Collision.json".into(),
            contract_name: "Collision".into(),
            source_name: None,
            file_digest: "file".into(),
        };
        let selection = ReadDirectoryAbiRequest {
            scan_id: "scan".into(),
            relative_path: "Collision.json".into(),
            expected_file_digest: "file".into(),
        };
        let candidates = vec![FrozenTraceCandidateAbi {
            source,
            selection,
            selectors: vec![
                AbiSelector {
                    selector: "0x42966c68".into(),
                    signature: "burn(uint256)".into(),
                },
                AbiSelector {
                    selector: "0x42966c68".into(),
                    signature: "collate_propagate_storage(bytes16)".into(),
                },
            ],
        }];
        let result = project(
            raw,
            "debug_traceCall",
            &Address::parse(&addr("22")).unwrap(),
            &document(),
            &[],
            &candidates,
        );
        let root = result.root.unwrap();
        assert_eq!(root.candidate_count, 2);
        assert_eq!(
            root.candidates[1].signature,
            "collate_propagate_storage(bytes16)"
        );
        assert_eq!(root.candidates[0].selection.expected_file_digest, "file");
        assert!(matches!(root.input,DecodeItem::Error {error,..} if error.kind=="unbound_address"));
        assert!(root.abi_binding_address.is_none());
    }
}
