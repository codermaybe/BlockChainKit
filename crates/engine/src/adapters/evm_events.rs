//! Native event selection, topic derivation and precision-preserving log decoding.
use super::evm_abi::{json_value, parse_abi};
use crate::domain::{
    error::{ErrorCode, StructuredError, invalid_request},
    observation::{ObservationPlan, ObservedLog},
};
use alloy_dyn_abi::{EventExt, Specifier};
use alloy_json_abi::Event;
use alloy_primitives::B256;
use serde_json::{Value, json};
use std::collections::HashSet;

pub struct EventFilter {
    events: Vec<Event>,
}
fn malformed() -> StructuredError {
    StructuredError::new(
        ErrorCode::MalformedResponse,
        "observation response does not match its frozen filter",
    )
}
pub fn quantity(value: &Value) -> Result<u64, StructuredError> {
    let value = value
        .as_str()
        .and_then(|s| s.strip_prefix("0x"))
        .ok_or_else(malformed)?;
    if value.is_empty() || value.len() > 16 {
        return Err(malformed());
    }
    u64::from_str_radix(value, 16).map_err(|_| malformed())
}
pub fn hash(value: &Value) -> Result<String, StructuredError> {
    let raw = value.as_str().ok_or_else(malformed)?;
    raw.parse::<B256>().map_err(|_| malformed())?;
    Ok(raw.to_ascii_lowercase())
}
impl EventFilter {
    pub fn new(plan: &ObservationPlan) -> Result<Self, StructuredError> {
        plan.validate()?;
        let abi = parse_abi(&plan.abi)?;
        let mut events = Vec::new();
        let mut seen = HashSet::new();
        for signature in &plan.events {
            if !seen.insert(signature) {
                return Err(invalid_request("event filter contains duplicates"));
            }
            let event = abi
                .events
                .values()
                .flatten()
                .find(|e| e.signature() == *signature)
                .ok_or_else(|| invalid_request("event signature is absent from the ABI"))?;
            if event.anonymous || event.inputs.len() > 64 || event.resolve().is_err() {
                return Err(invalid_request(
                    "event requires a supported, non-anonymous ABI",
                ));
            }
            events.push(event.clone());
        }
        Ok(Self { events })
    }
    pub fn topics(&self) -> Vec<String> {
        self.events
            .iter()
            .map(|e| format!("{:#x}", e.selector()))
            .collect()
    }
    pub fn decode(
        &self,
        plan: &ObservationPlan,
        value: &Value,
        from: u64,
        to: u64,
        capacity: usize,
    ) -> Result<Vec<ObservedLog>, StructuredError> {
        let logs = value.as_array().ok_or_else(malformed)?;
        if logs.len() > capacity {
            return Err(StructuredError::new(
                ErrorCode::ResponseTooLarge,
                "event budget exceeded; narrow the range in a new observation",
            )
            .with_detail(json!({"observation_limit":"events"})));
        }
        let mut seen = HashSet::new();
        let mut decoded_logs = Vec::new();
        for log in logs {
            if log.get("removed").and_then(Value::as_bool).unwrap_or(false) {
                return Err(StructuredError::new(
                    ErrorCode::ReorganizationDetected,
                    "removed log detected; start a new observation for the reorganized range",
                ));
            }
            if log
                .get("address")
                .and_then(Value::as_str)
                .map(str::to_ascii_lowercase)
                .as_deref()
                != Some(plan.address.as_str())
            {
                return Err(malformed());
            }
            let block = quantity(&log["blockNumber"])?;
            if block < from || block > to {
                return Err(malformed());
            }
            let block_hash = hash(&log["blockHash"])?;
            let tx = hash(&log["transactionHash"])?;
            let index = quantity(&log["logIndex"])?;
            let topics = log["topics"]
                .as_array()
                .filter(|a| !a.is_empty() && a.len() <= 4)
                .ok_or_else(malformed)?
                .iter()
                .map(|t| hash(t)?.parse::<B256>().map_err(|_| malformed()))
                .collect::<Result<Vec<_>, _>>()?;
            let event = self
                .events
                .iter()
                .find(|e| e.selector() == topics[0])
                .ok_or_else(malformed)?;
            let data = log["data"]
                .as_str()
                .and_then(|s| s.strip_prefix("0x"))
                .ok_or_else(malformed)?;
            let data = hex::decode(data).map_err(|_| malformed())?;
            let decoded = event
                .decode_log_parts(topics, &data)
                .map_err(|_| malformed())?;
            let mut indexed = decoded.indexed.iter();
            let mut body = decoded.body.iter();
            let args = event
                .inputs
                .iter()
                .map(|p| {
                    (if p.indexed {
                        indexed.next()
                    } else {
                        body.next()
                    })
                    .map(json_value)
                    .ok_or_else(malformed)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let id = format!("{block_hash}:{index}");
            if !seen.insert(id.clone()) {
                return Err(malformed());
            }
            decoded_logs.push((
                block,
                index,
                ObservedLog {
                    id,
                    block_number: block.to_string(),
                    block_hash,
                    transaction_hash: tx,
                    log_index: index.to_string(),
                    signature: event.signature(),
                    args,
                },
            ));
        }
        decoded_logs.sort_by_key(|(block, index, _)| (*block, *index));
        Ok(decoded_logs.into_iter().map(|(_, _, log)| log).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{observation::ObservationKind, plan::Address};
    fn plan() -> ObservationPlan {
        ObservationPlan {
            kind: ObservationKind::EvmLogObservation,
            continuation: None,
            endpoint: "http://rpc.test".into(),
            expected_network: "0x1".into(),
            address: Address::parse(&format!("0x{:040x}", 1)).unwrap(),
            abi: r#"["event Transfer(address indexed from,uint256 amount,address indexed to)"]"#
                .into(),
            events: vec!["Transfer(address,uint256,address)".into()],
            from_block: Some("16".into()),
            poll_interval_ms: 1000,
            max_polls: 2,
            block_span: 64,
            max_events: 10,
        }
    }
    fn log(plan: &ObservationPlan) -> Value {
        json!({"address":plan.address.as_str(),"blockNumber":"0x10","blockHash":format!("0x{:064x}",16),"transactionHash":format!("0x{:064x}",9),"logIndex":"0x0","topics":[format!("{:#x}",alloy_primitives::keccak256(&plan.events[0])),format!("0x{:064x}",2),format!("0x{:064x}",3)],"data":format!("0x{:064x}",u128::MAX),"removed":false})
    }
    #[test]
    fn indexed_fields_return_in_abi_order_with_exact_integer_precision() {
        let plan = plan();
        let logs = EventFilter::new(&plan)
            .unwrap()
            .decode(&plan, &json!([log(&plan)]), 16, 16, 1)
            .unwrap();
        assert_eq!(
            logs[0].args,
            vec![
                json!(format!("0x{:040x}", 2)),
                json!(u128::MAX.to_string()),
                json!(format!("0x{:040x}", 3))
            ]
        );
    }
    #[test]
    fn foreign_duplicate_out_of_range_and_malformed_logs_are_rejected() {
        let plan = plan();
        let filter = EventFilter::new(&plan).unwrap();
        let source = log(&plan);
        for (key, value) in [
            ("address", json!(format!("0x{:040x}", 2))),
            ("blockNumber", json!("0x11")),
            ("data", json!("0x01")),
            ("topics", json!([])),
            ("transactionHash", json!("0x00")),
        ] {
            let mut bad = source.clone();
            bad[key] = value;
            assert_eq!(
                filter
                    .decode(&plan, &json!([bad]), 16, 16, 10)
                    .unwrap_err()
                    .code,
                ErrorCode::MalformedResponse
            );
        }
        assert!(
            filter
                .decode(&plan, &json!([source.clone(), source.clone()]), 16, 16, 10)
                .is_err()
        );
        let mut removed = source;
        removed["removed"] = json!(true);
        assert_eq!(
            filter
                .decode(&plan, &json!([removed]), 16, 16, 10)
                .unwrap_err()
                .code,
            ErrorCode::ReorganizationDetected
        );
    }
    #[test]
    fn ambiguous_and_anonymous_selection_is_rejected() {
        let mut plan = plan();
        plan.events.push(plan.events[0].clone());
        assert!(EventFilter::new(&plan).is_err());
        plan.events = vec!["Anonymous()".into()];
        plan.abi = r#"[{"type":"event","name":"Anonymous","inputs":[],"anonymous":true}]"#.into();
        assert!(EventFilter::new(&plan).is_err());
    }
}
