//! Shared journalling for finite multi-request reads; each step keeps evidence.
use super::*;
use crate::domain::plan::RpcReadMethod;
use serde_json::{Value, json};
use std::time::Duration;

pub(super) async fn step(
    chain: &dyn ChainPort,
    call: (RpcReadMethod, Value),
    stage: &'static str,
    observed: &IdentityObservation,
    timeout: Duration,
    ctx: &ExecContext,
    record_request: bool,
) -> Result<(ReadEvidence, Option<ArtifactRef>), Box<WorkOutcome>> {
    let (method, params) = call;
    if record_request {
        let receipt = ctx.inner.store.append_entries(ctx.op, vec![NewEntry::new(
            now_ms(), TraceKind::RpcRequest,
            json!({"method":method.as_str(),"params":params,"endpoint":ctx.endpoint_display,"stage":stage}),
        )]).await.map_err(|error| Box::new(WorkOutcome::EngineFailed(storage_error(error))))?;
        ctx.publish(receipt.last_seq, receipt.record.state);
    }
    let evidence = tokio::time::timeout(timeout, chain.read(ReadCall::RpcRead { method, params }))
        .await
        .map_err(|_| {
            failed(
                observed,
                stage,
                ChainCallError::Timeout {
                    after_ms: timeout.as_millis() as u64,
                },
            )
        })?
        .map_err(|error| failed(observed, stage, error))?;
    // RPC adapters guard their decoded value; repeat the port-level check for
    // injected adapters before any later request can contain normalized data.
    chain
        .validate_decoded_value(&evidence.value)
        .map_err(|error| failed(observed, stage, error))?;
    let artifact = record_response(ctx, method.as_str(), &evidence).await?;
    Ok((evidence, artifact))
}

pub(super) async fn record_response(
    ctx: &ExecContext,
    method: &str,
    evidence: &ReadEvidence,
) -> Result<Option<ArtifactRef>, Box<WorkOutcome>> {
    let mut entries = Vec::new();
    let artifact = if evidence.raw.size > ctx.large_result_bytes {
        let reference = ctx
            .inner
            .store
            .store_artifact(
                ctx.op,
                "rpc-response".into(),
                evidence.raw.body.clone().into_bytes(),
            )
            .await
            .map_err(|error| Box::new(WorkOutcome::EngineFailed(storage_error(error))))?;
        entries.push(NewEntry::new(now_ms(), TraceKind::ArtifactStored, json!({
            "id":reference.id,"sha256":reference.sha256,"size":reference.size,"kind":reference.kind,
        })));
        Some(reference)
    } else {
        None
    };
    entries.push(ctx.response_entry(method, &evidence.raw));
    let receipt = ctx
        .inner
        .store
        .append_entries(ctx.op, entries)
        .await
        .map_err(|error| Box::new(WorkOutcome::EngineFailed(storage_error(error))))?;
    ctx.publish(receipt.last_seq, receipt.record.state);
    Ok(artifact)
}

pub(super) fn decoded(
    evidence: &ReadEvidence,
    observed: &IdentityObservation,
) -> Result<Value, Box<WorkOutcome>> {
    serde_json::from_str(&evidence.value).map_err(|_| {
        malformed(
            observed,
            "read_decode",
            "read response is not decoded JSON",
            &evidence.raw,
        )
    })
}

pub(super) fn malformed(
    observed: &IdentityObservation,
    stage: &'static str,
    reason: &str,
    raw: &RawResponse,
) -> Box<WorkOutcome> {
    failed(
        observed,
        stage,
        ChainCallError::Malformed {
            reason: reason.into(),
            raw: raw.body.clone(),
        },
    )
}

pub(super) fn failed(
    observed: &IdentityObservation,
    stage: &'static str,
    error: ChainCallError,
) -> Box<WorkOutcome> {
    Box::new(WorkOutcome::Failed {
        observed: Some(observed.clone()),
        failure: CallFailure { stage, error },
    })
}
