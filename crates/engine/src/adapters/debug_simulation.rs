//! Node-specific simulation encoding and bounded projections of stored evidence.
use super::transaction_debug::simulation::{
    ContractSimulationRequest, prepare_contract_simulation,
};
use crate::domain::{
    debug_simulation::*,
    error::{ErrorCode, StructuredError, invalid_request},
    plan::Address,
};
use alloy_primitives::U256;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const MAX_ACCOUNTS: usize = 256;
const MAX_CHANGES: u32 = 4096;
const MAX_TRANSFERS: usize = 256;

fn malformed() -> StructuredError {
    StructuredError::new(
        ErrorCode::MalformedResponse,
        "Node returned malformed or oversized simulation evidence",
    )
}

pub fn prepare(
    request: PrepareDebugSimulationRequest,
) -> Result<PreparedDebugSimulation, StructuredError> {
    let call = request.call;
    let prepared = prepare_contract_simulation(ContractSimulationRequest {
        abi: call.abi,
        function: call.function,
        args: call.args,
        address: call.address,
        from: call.from,
        block: call.block,
        value: call.value,
        state_overrides: call.state_overrides,
    })?;
    let (method, params) = match request.mode {
        DebugSimulationMode::SimulateV1 => {
            let mut block = json!({"calls":[prepared.params[0]],"stateOverrides":{}});
            if let Some(overrides) = prepared.params.get(2) {
                block["stateOverrides"] = overrides.clone();
            }
            (
                "eth_simulateV1",
                json!([{"blockStateCalls":[block],"validation":false,"traceTransfers":true,"returnFullTransactions":false},prepared.params[1]]),
            )
        }
        DebugSimulationMode::StateDiff => {
            let mut config = json!({"tracer":"prestateTracer","timeout":"5s","tracerConfig":{"diffMode":true,"disableCode":true}});
            if let Some(overrides) = prepared.params.get(2) {
                config["stateOverrides"] = overrides.clone();
            }
            (
                "debug_traceCall",
                json!([prepared.params[0], prepared.params[1], config]),
            )
        }
    };
    Ok(PreparedDebugSimulation {
        method,
        params_json: serde_json::to_string(&params).map_err(|_| malformed())?,
        data: prepared.data,
        output_signature: prepared.output_signature,
    })
}

fn quantity(value: &Value) -> Result<U256, StructuredError> {
    let text = value
        .as_str()
        .map(str::to_owned)
        .or_else(|| value.as_number().map(ToString::to_string))
        .ok_or_else(malformed)?;
    if text.len() > 80 {
        return Err(malformed());
    }
    match text.strip_prefix("0x") {
        Some(raw) if !raw.is_empty() => U256::from_str_radix(raw, 16),
        None => U256::from_str_radix(&text, 10),
        _ => return Err(malformed()),
    }
    .map_err(|_| malformed())
}
fn word(value: &Value) -> Result<String, StructuredError> {
    Ok(format!("0x{:064x}", quantity(value)?))
}
fn delta(before: U256, after: U256) -> String {
    if after >= before {
        (after - before).to_string()
    } else {
        format!("-{}", before - after)
    }
}
fn hex_bytes(value: &Value) -> Result<String, StructuredError> {
    let value = value.as_str().ok_or_else(malformed)?;
    let digits = value.strip_prefix("0x").ok_or_else(malformed)?;
    if !digits.len().is_multiple_of(2)
        || !digits.bytes().all(|byte| byte.is_ascii_hexdigit())
        || digits.len() > 131072
    {
        return Err(malformed());
    }
    Ok(value.to_ascii_lowercase())
}

struct ChangePage {
    offset: u32,
    limit: u32,
    total: u32,
    rows: Vec<StateChange>,
}
impl ChangePage {
    fn push(&mut self, change: StateChange) -> Result<(), StructuredError> {
        if self.total >= MAX_CHANGES {
            return Err(malformed());
        }
        if self.total >= self.offset && self.rows.len() < self.limit as usize {
            self.rows.push(change);
        }
        self.total += 1;
        Ok(())
    }
}

fn watches(
    request: &ReadDebugSimulationRequest,
) -> Result<BTreeMap<(String, String), String>, StructuredError> {
    if request.watches.len() > 64 {
        return Err(invalid_request("At most 64 storage labels are supported"));
    }
    let mut labels = BTreeMap::new();
    for watch in &request.watches {
        if watch.label.len() > 128 || watch.label.chars().any(char::is_control) {
            return Err(invalid_request(
                "Storage labels must be at most 128 bytes without control characters",
            ));
        }
        let address = Address::parse(watch.address.trim())?.as_str().to_owned();
        let raw = Value::String(watch.slot.trim().into());
        let slot =
            word(&raw).map_err(|_| invalid_request("Storage watch slot must be a uint256"))?;
        if labels
            .insert((address, slot), watch.label.clone())
            .is_some()
        {
            return Err(invalid_request("Duplicate storage watch"));
        }
    }
    Ok(labels)
}

fn account_map(value: &Value) -> Result<BTreeMap<String, &Value>, StructuredError> {
    let mut map = BTreeMap::new();
    let object = value.as_object().ok_or_else(malformed)?;
    if object.len() > MAX_ACCOUNTS {
        return Err(malformed());
    }
    for (address, account) in object {
        let address = Address::parse(address)
            .map_err(|_| malformed())?
            .as_str()
            .to_owned();
        if !account.is_object() || map.insert(address, account).is_some() {
            return Err(malformed());
        }
    }
    Ok(map)
}
fn storage_map(value: Option<&Value>) -> Result<BTreeMap<String, String>, StructuredError> {
    let mut slots = BTreeMap::new();
    if let Some(value) = value {
        let object = value.as_object().ok_or_else(malformed)?;
        if object.len() > MAX_CHANGES as usize {
            return Err(malformed());
        }
        for (slot, value) in object {
            let slot = word(&Value::String(slot.clone()))?;
            if slots.insert(slot, word(value)?).is_some() {
                return Err(malformed());
            }
        }
    }
    Ok(slots)
}

fn state_diff(
    raw: &Value,
    request: &ReadDebugSimulationRequest,
) -> Result<(Vec<StateChange>, u32), StructuredError> {
    let before = account_map(raw.get("pre").ok_or_else(malformed)?)?;
    let after = account_map(raw.get("post").ok_or_else(malformed)?)?;
    let addresses: BTreeSet<_> = before.keys().chain(after.keys()).collect();
    if addresses.len() > MAX_ACCOUNTS {
        return Err(malformed());
    }
    let labels = watches(request)?;
    let mut page = ChangePage {
        offset: request.offset,
        limit: request.limit,
        total: 0,
        rows: Vec::with_capacity(request.limit as usize),
    };
    for address in addresses {
        let pre = before.get(address).copied();
        let post = after.get(address).copied();
        if pre.is_none() || post.is_none() {
            page.push(StateChange {
                address: address.clone(),
                field: "account",
                slot: None,
                before: pre.map(|_| "present".into()),
                after: post.map(|_| "present".into()),
                delta: None,
                label: None,
            })?;
        }
        for field in ["balance", "nonce"] {
            let old = pre.and_then(|account| account.get(field));
            let new = post.and_then(|account| account.get(field));
            // Sparse post-state omits unchanged basic account fields, unlike storage.
            let old = match old {
                Some(value) => quantity(value)?,
                None => U256::ZERO,
            };
            let new = match new {
                Some(value) => quantity(value)?,
                None if post.is_some() => old,
                None => U256::ZERO,
            };
            if old != new {
                page.push(StateChange {
                    address: address.clone(),
                    field,
                    slot: None,
                    before: Some(old.to_string()),
                    after: Some(new.to_string()),
                    delta: Some(delta(old, new)),
                    label: None,
                })?;
            }
        }
        let old_slots = storage_map(pre.and_then(|account| account.get("storage")))?;
        let new_slots = storage_map(post.and_then(|account| account.get("storage")))?;
        let slots: BTreeSet<_> = old_slots.keys().chain(new_slots.keys()).collect();
        let zero = format!("0x{:064x}", 0);
        for slot in slots {
            let old = old_slots.get(slot).unwrap_or(&zero);
            let new = new_slots.get(slot).unwrap_or(&zero);
            if old != new {
                page.push(StateChange {
                    address: address.clone(),
                    field: "storage",
                    slot: Some(slot.clone()),
                    before: Some(old.clone()),
                    after: Some(new.clone()),
                    delta: None,
                    label: labels.get(&(address.clone(), slot.clone())).cloned(),
                })?;
            }
        }
    }
    Ok((page.rows, page.total))
}

fn simulated_calls(
    raw: &Value,
) -> Result<(Vec<SimulatedCall>, Vec<SimulatedTransfer>), StructuredError> {
    let blocks = raw
        .as_array()
        .filter(|blocks| blocks.len() == 1)
        .ok_or_else(malformed)?;
    let calls = blocks[0]
        .get("calls")
        .and_then(Value::as_array)
        .filter(|calls| calls.len() == 1)
        .ok_or_else(malformed)?;
    let mut results = Vec::with_capacity(1);
    let mut transfers = Vec::new();
    let transfer_topic = format!(
        "{:#x}",
        alloy_primitives::keccak256("Transfer(address,address,uint256)")
    );
    for call in calls {
        let status = match call["status"].as_str() {
            Some("0x0") => "failed",
            Some("0x1") => "succeeded",
            _ => return Err(malformed()),
        };
        let gas_used = quantity(&call["gasUsed"])?.to_string();
        let error = call.get("error").filter(|value| !value.is_null());
        let message = match error {
            Some(error) => Some(
                error["message"]
                    .as_str()
                    .filter(|message| message.len() <= 4096)
                    .ok_or_else(malformed)?
                    .to_owned(),
            ),
            None => None,
        };
        let revert_data = error
            .and_then(|error| error.get("data"))
            .map(hex_bytes)
            .transpose()?;
        results.push(SimulatedCall {
            status: status.into(),
            gas_used,
            return_data: hex_bytes(&call["returnData"])?,
            revert_data,
            error: message,
        });
        if let Some(logs) = call.get("logs") {
            let logs = logs
                .as_array()
                .filter(|logs| logs.len() <= 1024)
                .ok_or_else(malformed)?;
            for log in logs {
                let Some(topics) = log["topics"].as_array().filter(|topics| topics.len() == 3)
                else {
                    continue;
                };
                if !topics[0]
                    .as_str()
                    .is_some_and(|topic| topic.eq_ignore_ascii_case(&transfer_topic))
                {
                    continue;
                }
                if transfers.len() >= MAX_TRANSFERS {
                    return Err(malformed());
                }
                let from = word(&topics[1])?;
                let to = word(&topics[2])?;
                if from[2..26].bytes().any(|byte| byte != b'0')
                    || to[2..26].bytes().any(|byte| byte != b'0')
                {
                    return Err(malformed());
                }
                let emitter = Address::parse(log["address"].as_str().ok_or_else(malformed)?)
                    .map_err(|_| malformed())?;
                let data = hex_bytes(&log["data"])?;
                if data.len() != 66 {
                    return Err(malformed());
                }
                transfers.push(SimulatedTransfer {
                    asset: emitter.as_str().into(),
                    from: format!("0x{}", &from[26..]),
                    to: format!("0x{}", &to[26..]),
                    value: quantity(&Value::String(data))?.to_string(),
                });
            }
        }
    }
    Ok((results, transfers))
}

pub(crate) fn project(
    raw: &Value,
    request: &ReadDebugSimulationRequest,
    mode: DebugSimulationMode,
    elapsed_ms: u64,
) -> Result<DebugSimulationPage, StructuredError> {
    if request.operation_id <= 0
        || !(1..=100).contains(&request.limit)
        || request.offset > MAX_CHANGES
    {
        return Err(invalid_request(
            "Simulation pages require a positive operation and 1..=100 rows",
        ));
    }
    let (changes, total_changes, calls, transfers, source) = match mode {
        DebugSimulationMode::StateDiff => {
            let (changes, total) = state_diff(raw, request)?;
            (
                changes,
                total,
                vec![],
                vec![],
                "debug_traceCall / prestateTracer",
            )
        }
        DebugSimulationMode::SimulateV1 => {
            watches(request)?;
            let (calls, transfers) = simulated_calls(raw)?;
            (vec![], 0, calls, transfers, "eth_simulateV1")
        }
    };
    let next_offset = (request.offset.saturating_add(request.limit) < total_changes)
        .then_some(request.offset + request.limit);
    Ok(DebugSimulationPage {
        operation_id: request.operation_id,
        mode,
        source,
        elapsed_ms,
        calls,
        changes,
        total_changes,
        next_offset,
        transfers,
        artifact: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const ADDRESS: &str = "0x1111111111111111111111111111111111111111";
    fn request() -> ReadDebugSimulationRequest {
        ReadDebugSimulationRequest {
            operation_id: 1,
            offset: 0,
            limit: 20,
            watches: vec![],
        }
    }
    #[test]
    fn sparse_storage_insertion_and_deletion_are_zero_not_unknown() {
        let raw = json!({"pre":{ADDRESS:{"balance":"0x20000000000001","nonce":5,"storage":{"0x1":"0x7"}}},"post":{ADDRESS:{"storage":{"0x2":"0x9"}}}});
        let page = project(&raw, &request(), DebugSimulationMode::StateDiff, 1).unwrap();
        assert_eq!(page.total_changes, 2);
        assert_eq!(
            page.changes[0].after.as_deref(),
            Some(format!("0x{:064x}", 0).as_str())
        );
        assert_eq!(
            page.changes[1].before.as_deref(),
            Some(format!("0x{:064x}", 0).as_str())
        );
        assert!(page.changes.iter().all(|change| change.field == "storage"));
    }
    #[test]
    fn exact_balance_deltas_and_pagination_survive_javascript_integer_limit() {
        let raw = json!({"pre":{ADDRESS:{"balance":"0x20000000000001","nonce":5}},"post":{ADDRESS:{"balance":"0x20000000000000","nonce":6}}});
        let mut request = request();
        request.limit = 1;
        let first = project(&raw, &request, DebugSimulationMode::StateDiff, 2).unwrap();
        assert_eq!(first.changes[0].before.as_deref(), Some("9007199254740993"));
        assert_eq!(first.changes[0].delta.as_deref(), Some("-1"));
        assert_eq!(first.next_offset, Some(1));
        request.offset = 1;
        let second = project(&raw, &request, DebugSimulationMode::StateDiff, 2).unwrap();
        assert_eq!(second.changes[0].field, "nonce");
        assert_eq!(second.next_offset, None);
    }
    #[test]
    fn simulated_revert_keeps_error_payload_and_never_claims_success() {
        let page = project(&json!([{"calls":[{"status":"0x0","gasUsed":"0x5208","returnData":"0x","error":{"message":"reverted","data":"0xdeadbeef"}}]}]), &request(), DebugSimulationMode::SimulateV1, 0).unwrap();
        assert_eq!(page.calls[0].status, "failed");
        assert_eq!(page.calls[0].revert_data.as_deref(), Some("0xdeadbeef"));
    }
    #[test]
    fn preparations_preserve_value_overrides_and_never_use_validation_or_broadcast() {
        for mode in [
            DebugSimulationMode::StateDiff,
            DebugSimulationMode::SimulateV1,
        ] {
            let prepared = prepare(PrepareDebugSimulationRequest {
                mode,
                call: DebugSimulationCall {
                    abi: "[\"function f(uint256 n)\"]".into(),
                    function: "f(uint256)".into(),
                    args: vec!["9007199254740993".into()],
                    address: ADDRESS.into(),
                    from: Some(ADDRESS.into()),
                    block: "123".into(),
                    value: "0.000000000000000001".into(),
                    state_overrides: vec![],
                },
            })
            .unwrap();
            let params: Value = serde_json::from_str(&prepared.params_json).unwrap();
            if mode == DebugSimulationMode::SimulateV1 {
                assert_eq!(params[0]["validation"], false);
                assert_eq!(params[0]["blockStateCalls"][0]["calls"][0]["value"], "0x1");
            } else {
                assert_eq!(params[2]["tracerConfig"]["diffMode"], true);
            }
            assert_eq!(params[1], "0x7b");
        }
    }
}
