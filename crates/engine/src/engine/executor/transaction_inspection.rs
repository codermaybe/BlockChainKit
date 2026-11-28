use super::*;
use crate::domain::{plan::RpcReadMethod, transaction_inspection::inspect};
use serde_json::json;
use std::time::Duration;

pub(super) async fn run(
    chain: &dyn ChainPort,
    hash: &str,
    observed: IdentityObservation,
    timeout: Duration,
    ctx: &ExecContext,
) -> WorkOutcome {
    match observe(chain, hash, &observed, timeout, ctx).await {
        Ok((value, raw_size, artifact)) => WorkOutcome::ProjectedDone {
            observed,
            kind: ReadKind::TransactionInspection,
            value,
            raw_size,
            artifact,
        },
        Err(outcome) => *outcome,
    }
}
async fn observe(
    chain: &dyn ChainPort,
    hash: &str,
    observed: &IdentityObservation,
    timeout: Duration,
    ctx: &ExecContext,
) -> Result<(String, u64, Option<ArtifactRef>), Box<WorkOutcome>> {
    let (result, _, raw_size, artifact) =
        acquire(chain, hash, observed, timeout, ctx, false).await?;
    let value = json!(result).to_string();
    chain
        .validate_decoded_value(&value)
        .map_err(|e| read_steps::failed(observed, "transaction_inspection", e))?;
    Ok((value, raw_size, artifact))
}

pub(super) async fn acquire(
    chain: &dyn ChainPort,
    hash: &str,
    observed: &IdentityObservation,
    timeout: Duration,
    ctx: &ExecContext,
    preserve_input: bool,
) -> Result<
    (
        crate::domain::transaction_inspection::TransactionInspection,
        serde_json::Value,
        u64,
        Option<ArtifactRef>,
    ),
    Box<WorkOutcome>,
> {
    let tx = read_steps::step(
        chain,
        (RpcReadMethod::Transaction, json!([hash])),
        "transaction",
        observed,
        timeout,
        ctx,
        false,
    )
    .await?;
    let receipt = read_steps::step(
        chain,
        (RpcReadMethod::Receipt, json!([hash])),
        "receipt",
        observed,
        timeout,
        ctx,
        true,
    )
    .await?;
    let receipt_value = read_steps::decoded(&receipt.0, observed)?;
    let inspect = if preserve_input {
        crate::domain::transaction_inspection::inspect_for_debug
    } else {
        inspect
    };
    let result =
        inspect(hash, &read_steps::decoded(&tx.0, observed)?, &receipt_value).map_err(|error| {
            read_steps::malformed(
                observed,
                "transaction_inspection",
                &error.message,
                &receipt.0.raw,
            )
        })?;
    Ok((result, receipt_value, receipt.0.raw.size, receipt.1))
}
