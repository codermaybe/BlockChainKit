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
    let result = inspect(
        hash,
        &read_steps::decoded(&tx.0, observed)?,
        &read_steps::decoded(&receipt.0, observed)?,
    )
    .map_err(|error| {
        read_steps::malformed(
            observed,
            "transaction_inspection",
            &error.message,
            &receipt.0.raw,
        )
    })?;
    let value = json!(result).to_string();
    chain
        .validate_decoded_value(&value)
        .map_err(|e| read_steps::failed(observed, "transaction_inspection", e))?;
    Ok((value, receipt.0.raw.size, receipt.1))
}
