//! A finite, three-request observation. Each step is journalled before the
//! next starts, so cancellation or a malformed later response preserves evidence.
use std::time::Duration;

use serde_json::json;

use crate::domain::delegation::{
    DelegationObservation, parse_delegation_block, parse_delegation_code,
};
use crate::domain::plan::{Address, RpcReadMethod};

use super::read_steps::{decoded, failed, malformed, step};
use super::*;

pub(super) async fn run(
    chain: &dyn ChainPort,
    account: &Address,
    observed: IdentityObservation,
    timeout: Duration,
    ctx: &ExecContext,
) -> WorkOutcome {
    match observe(chain, account, &observed, timeout, ctx).await {
        Ok((observation, raw_size, artifact)) => WorkOutcome::ProjectedDone {
            observed,
            kind: ReadKind::Delegation,
            value: json!(observation).to_string(),
            raw_size,
            artifact,
        },
        Err(outcome) => *outcome,
    }
}

async fn observe(
    chain: &dyn ChainPort,
    account: &Address,
    observed: &IdentityObservation,
    timeout: Duration,
    ctx: &ExecContext,
) -> Result<(DelegationObservation, u64, Option<ArtifactRef>), Box<WorkOutcome>> {
    let first = step(
        chain,
        (RpcReadMethod::BlockByNumber, json!(["latest", false])),
        "delegation_anchor",
        observed,
        timeout,
        ctx,
        false,
    )
    .await?;
    let block = parse_delegation_block(&decoded(&first.0, observed)?)
        .map_err(|error| malformed(observed, "delegation_anchor", &error.message, &first.0.raw))?;
    let anchor = json!(&block).to_string();
    chain
        .validate_decoded_value(&anchor)
        .map_err(|error| failed(observed, "delegation_anchor", error))?;

    let code = step(
        chain,
        (RpcReadMethod::Code, json!([account.as_str(), block.number])),
        "delegation_code",
        observed,
        timeout,
        ctx,
        true,
    )
    .await?;
    let value = decoded(&code.0, observed)?;
    let code_hex = value.as_str().ok_or_else(|| {
        malformed(
            observed,
            "delegation_code",
            "account code is not a string",
            &code.0.raw,
        )
    })?;
    let state = parse_delegation_code(code_hex)
        .map_err(|error| malformed(observed, "delegation_code", &error.message, &code.0.raw))?;
    let observation = DelegationObservation {
        account: account.clone(),
        block,
        state,
    };
    chain
        .validate_decoded_value(&json!(&observation).to_string())
        .map_err(|error| failed(observed, "delegation_code", error))?;

    let verified = step(
        chain,
        (
            RpcReadMethod::BlockByNumber,
            json!([observation.block.number, false]),
        ),
        "delegation_verify",
        observed,
        timeout,
        ctx,
        true,
    )
    .await?;
    let final_block =
        parse_delegation_block(&decoded(&verified.0, observed)?).map_err(|error| {
            malformed(
                observed,
                "delegation_verify",
                &error.message,
                &verified.0.raw,
            )
        })?;
    chain
        .validate_decoded_value(&json!(&final_block).to_string())
        .map_err(|error| failed(observed, "delegation_verify", error))?;
    if final_block != observation.block {
        return Err(malformed(
            observed,
            "delegation_verify",
            "block number or hash changed during delegation observation; query again",
            &verified.0.raw,
        ));
    }
    Ok((observation, code.0.raw.size, code.1))
}
