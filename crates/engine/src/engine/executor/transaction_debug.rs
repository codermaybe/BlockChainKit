use super::*;
use crate::{
    adapters::transaction_debug::{DebugAbi, MAX_LOGS, MAX_RESULT_BYTES},
    domain::{
        abi_directory::AbiDocument,
        plan::Address,
        transaction_debug::{
            CallDebugResult, CallTraceDiagnostic, DecodeError, DecodeItem, DecodedReceiptLog,
            FrozenTraceAbiBinding, RevertDiagnostic, RevertSource, RevertStatus, TransactionDebug,
        },
        transaction_inspection::TransactionState,
    },
};
use serde_json::Value;
use std::time::Duration;

pub(super) async fn run(
    chain: &dyn ChainPort,
    method: &InspectionMethod,
    observed: IdentityObservation,
    timeout: Duration,
    ctx: &ExecContext,
) -> WorkOutcome {
    let InspectionMethod::TransactionDebug {
        hash,
        focus_address,
        abi,
        trace,
        bindings,
        candidates,
        ..
    } = method
    else {
        return WorkOutcome::EngineFailed(crate::domain::error::invalid_request(
            "Transaction-debug method is required",
        ));
    };
    match observe(
        chain,
        (hash, focus_address, abi, *trace, bindings, candidates),
        &observed,
        timeout,
        ctx,
    )
    .await
    {
        Ok((value, raw_size, artifact)) => WorkOutcome::ProjectedDone {
            observed,
            kind: ReadKind::TransactionDebug,
            value,
            raw_size,
            artifact,
        },
        Err(outcome) => *outcome,
    }
}

async fn observe(
    chain: &dyn ChainPort,
    (hash, focus, abi, trace, bindings, candidates): (
        &str,
        &Address,
        &AbiDocument,
        bool,
        &[FrozenTraceAbiBinding],
        &[crate::domain::transaction_debug::FrozenTraceCandidateAbi],
    ),
    observed: &IdentityObservation,
    timeout: Duration,
    ctx: &ExecContext,
) -> Result<(String, u64, Option<ArtifactRef>), Box<WorkOutcome>> {
    let (inspection, receipt, raw_size, artifact) =
        transaction_inspection::acquire(chain, hash, observed, timeout, ctx, true).await?;
    let decoder =
        DebugAbi::new(&abi.abi).map_err(|error| Box::new(WorkOutcome::EngineFailed(error)))?;
    let input = match &inspection.transaction {
        None => DecodeItem::error(
            "",
            "transaction_not_found",
            "Transaction was not found by this provider",
        ),
        Some(tx) if tx.to.as_deref() != Some(focus.as_str()) => DecodeItem::error(
            &tx.input,
            "address_mismatch",
            "Transaction destination differs from the focus contract",
        ),
        Some(tx) => decoder.input(&tx.input),
    };
    let events = if receipt.is_null() {
        Vec::new()
    } else if let Some(logs) = receipt.get("logs").and_then(Value::as_array) {
        if logs.len() > MAX_LOGS {
            return Err(read_steps::failed(
                observed,
                "transaction_debug",
                ChainCallError::TooLarge {
                    size: logs.len() as u64,
                    limit: MAX_LOGS as u64,
                },
            ));
        }
        let mut index_counts = std::collections::HashMap::new();
        for log in logs {
            if let Some(index) = crate::adapters::transaction_debug::log_quantity(&log["logIndex"])
            {
                *index_counts.entry(index).or_insert(0usize) += 1;
            }
        }
        let mut decoded_size =
            serde_json::to_vec(&input).map_or(MAX_RESULT_BYTES, |bytes| bytes.len());
        let mut events = Vec::with_capacity(logs.len());
        for log in logs {
            let mut decoded = decoder.log(log, focus);
            let consistent = [
                "transactionHash",
                "blockHash",
                "blockNumber",
                "transactionIndex",
            ]
            .iter()
            .all(|key| {
                log.get(*key)
                    .and_then(Value::as_str)
                    .map(str::to_ascii_lowercase)
                    == receipt
                        .get(*key)
                        .and_then(Value::as_str)
                        .map(str::to_ascii_lowercase)
                    && log.get(*key).and_then(Value::as_str).is_some()
            });
            let valid_index = decoded
                .log_index
                .as_ref()
                .is_some_and(|index| index_counts.get(index) == Some(&1));
            let not_removed = log
                .get("removed")
                .is_none_or(|value| value == &Value::Bool(false));
            if !consistent || !valid_index || !not_removed {
                decoded.decode = DecodeItem::error(
                    decoded.data.as_deref().unwrap_or(""),
                    "malformed_log",
                    "Log metadata is malformed, duplicated, removed, or inconsistent with its receipt",
                );
            }
            decoded_size = decoded_size.saturating_add(
                serde_json::to_vec(&decoded).map_or(MAX_RESULT_BYTES, |bytes| bytes.len()),
            );
            if decoded_size > MAX_RESULT_BYTES {
                return Err(read_steps::failed(
                    observed,
                    "transaction_debug",
                    ChainCallError::TooLarge {
                        size: decoded_size as u64,
                        limit: MAX_RESULT_BYTES as u64,
                    },
                ));
            }
            events.push(decoded);
        }
        events
    } else {
        vec![DecodedReceiptLog {
            raw: receipt.get("logs").cloned().unwrap_or(Value::Null),
            address: None,
            log_index: None,
            topics: vec![],
            data: None,
            decode: DecodeItem::error("", "malformed_logs", "Receipt logs must be an array"),
        }]
    };
    let failed = inspection.state == TransactionState::Mined
        && inspection
            .receipt
            .as_ref()
            .is_some_and(|r| r.execution_success == Some(false));
    let call_trace =
        if trace && inspection.state == TransactionState::Mined && inspection.receipt.is_some() {
            let mut diagnostic = acquire_trace(
                chain,
                Some(hash),
                crate::ports::chain::transaction_trace_params(hash),
                focus,
                abi,
                bindings,
                candidates,
                timeout,
                ctx,
            )
            .await?;
            if let Some(raw) = diagnostic.raw.as_ref() {
                let matches = inspection.transaction.as_ref().is_some_and(|tx| {
                    raw.get("from")
                        .and_then(Value::as_str)
                        .is_some_and(|from| from.eq_ignore_ascii_case(&tx.from))
                        && raw
                            .get("to")
                            .and_then(Value::as_str)
                            .map(str::to_ascii_lowercase)
                            .as_deref()
                            == tx.to.as_deref()
                        && raw
                            .get("input")
                            .and_then(Value::as_str)
                            .is_some_and(|input| input.eq_ignore_ascii_case(&tx.input))
                        && crate::adapters::transaction_debug::log_quantity(&raw["value"])
                            .as_deref()
                            == Some(tx.value.as_str())
                        && (raw
                            .get("error")
                            .and_then(Value::as_str)
                            .is_some_and(|error| !error.is_empty())
                            == failed)
                });
                if !matches {
                    diagnostic.root = None;
                    diagnostic.error = Some(DecodeError::new(
                        "malformed_trace",
                        "Top call trace does not match transaction evidence",
                    ));
                }
            }
            Some(diagnostic)
        } else {
            None
        };
    let error = if !failed {
        RevertDiagnostic::without_trace(RevertStatus::NotNeeded)
    } else if let Some(diagnostic) = &call_trace {
        trace_revert(diagnostic, focus, &inspection, &decoder)
    } else {
        RevertDiagnostic::without_trace(RevertStatus::NotRequested)
    };
    let mut result = TransactionDebug {
        inspection,
        focus_address: focus.as_str().into(),
        abi_digest: abi.abi_digest.clone(),
        abi_source: abi.source.clone(),
        input,
        events,
        error,
        call_trace,
    };
    let mut value = serde_json::to_string(&result).map_err(|_| {
        Box::new(WorkOutcome::EngineFailed(
            crate::domain::error::invalid_request("Cannot serialize transaction diagnosis"),
        ))
    })?;
    if value.len() > MAX_RESULT_BYTES
        && let Some(trace) = &mut result.call_trace
    {
        trace.root = None;
        trace.raw = None;
        trace.error = Some(DecodeError::new(
            "trace_size_limit",
            "Call tree projection exceeds the result budget; raw trace is retained in operation evidence",
        ));
        value = serde_json::to_string(&result).map_err(|_| {
            Box::new(WorkOutcome::EngineFailed(
                crate::domain::error::invalid_request("Cannot serialize bounded diagnosis"),
            ))
        })?;
    }
    if value.len() > MAX_RESULT_BYTES {
        return Err(read_steps::failed(
            observed,
            "transaction_debug",
            ChainCallError::TooLarge {
                size: value.len() as u64,
                limit: MAX_RESULT_BYTES as u64,
            },
        ));
    }
    chain
        .validate_decoded_value(&value)
        .map_err(|e| read_steps::failed(observed, "transaction_debug", e))?;
    Ok((value, raw_size, artifact))
}

fn trace_revert(
    diagnostic: &CallTraceDiagnostic,
    focus: &Address,
    inspection: &crate::domain::transaction_inspection::TransactionInspection,
    decoder: &DebugAbi,
) -> RevertDiagnostic {
    if let Some(error) = &diagnostic.error {
        let mut result = trace_error(&error.kind, &error.message);
        if diagnostic.raw.is_none() {
            result.status = RevertStatus::Unavailable;
            result.source = RevertSource::Unavailable;
        }
        return result;
    }
    if inspection
        .transaction
        .as_ref()
        .and_then(|tx| tx.to.as_deref())
        != Some(focus.as_str())
    {
        return trace_error(
            "address_mismatch",
            "Top call destination differs from the focus contract",
        );
    }
    let Some(value) = diagnostic.raw.as_ref() else {
        return trace_error("trace_unavailable", "Trace is unavailable");
    };
    let Some(raw) = value.get("output").and_then(Value::as_str) else {
        return RevertDiagnostic {
            status: RevertStatus::Unavailable,
            source: RevertSource::TransactionTrace,
            raw: None,
            decode: None,
            error: Some(DecodeError::new(
                "no_revert_data",
                "Trace contains no revert bytes",
            )),
        };
    };
    if raw == "0x" {
        return RevertDiagnostic {
            status: RevertStatus::Unavailable,
            source: RevertSource::TransactionTrace,
            raw: Some(raw.into()),
            decode: None,
            error: Some(DecodeError::new(
                "no_revert_data",
                "Execution failed without revert bytes",
            )),
        };
    }
    let decode = decoder.revert(raw);
    let (status, error) = match &decode {
        DecodeItem::Decoded { .. } => (RevertStatus::Decoded, None),
        DecodeItem::Error { error, .. } => (RevertStatus::Error, Some(error.clone())),
    };
    RevertDiagnostic {
        status,
        source: RevertSource::TransactionTrace,
        raw: Some(raw.into()),
        decode: Some(decode),
        error,
    }
}

fn trace_error(kind: &str, message: &str) -> RevertDiagnostic {
    RevertDiagnostic {
        status: RevertStatus::Error,
        source: RevertSource::TransactionTrace,
        raw: None,
        decode: None,
        error: Some(DecodeError::new(kind, message)),
    }
}
async fn trace_failure(
    error: ChainCallError,
    ctx: &ExecContext,
) -> Result<RevertDiagnostic, Box<WorkOutcome>> {
    let mut entries = vec![evidence_for_failure(
        "transaction_trace",
        &error,
        ctx.large_result_bytes,
    )];
    if let Some(raw) = failure_raw(&error).filter(|raw| raw.len() as u64 > ctx.large_result_bytes) {
        let artifact = ctx
            .inner
            .store
            .store_artifact(ctx.op, "rpc-error".into(), raw.as_bytes().to_vec())
            .await
            .map_err(|e| Box::new(WorkOutcome::EngineFailed(storage_error(e))))?;
        entries.push(NewEntry::new(
            now_ms(),
            TraceKind::ArtifactStored,
            json!(artifact),
        ));
    }
    let receipt = ctx
        .inner
        .store
        .append_entries(ctx.op, entries)
        .await
        .map_err(|e| Box::new(WorkOutcome::EngineFailed(storage_error(e))))?;
    ctx.publish(receipt.last_seq, receipt.record.state);
    let kind = match error {
        ChainCallError::Timeout { .. } => "trace_timeout",
        ChainCallError::Rpc { .. } => "trace_rpc_error",
        ChainCallError::Malformed { .. } => "malformed_trace",
        ChainCallError::TooLarge { .. } => "trace_size_limit",
        ChainCallError::Transport { .. } => "trace_transport",
        ChainCallError::Internal { .. } => "trace_unsupported",
    };
    Ok(RevertDiagnostic {
        status: RevertStatus::Unavailable,
        source: RevertSource::Unavailable,
        raw: None,
        decode: None,
        error: Some(DecodeError::new(
            kind,
            "Trace is unavailable; consult the operation evidence",
        )),
    })
}

#[allow(clippy::too_many_arguments)]
async fn acquire_trace(
    chain: &dyn ChainPort,
    hash: Option<&str>,
    params: Value,
    focus: &Address,
    abi: &AbiDocument,
    bindings: &[FrozenTraceAbiBinding],
    candidates: &[crate::domain::transaction_debug::FrozenTraceCandidateAbi],
    timeout: Duration,
    ctx: &ExecContext,
) -> Result<CallTraceDiagnostic, Box<WorkOutcome>> {
    let method = if hash.is_some() {
        "debug_traceTransaction"
    } else {
        "debug_traceCall"
    };
    let receipt=ctx.inner.store.append_entries(ctx.op,vec![NewEntry::new(now_ms(),TraceKind::RpcRequest,json!({"method":method,"params":params,"endpoint":ctx.endpoint_display,"stage":"call_trace"}))]).await.map_err(|e|Box::new(WorkOutcome::EngineFailed(storage_error(e))))?;
    ctx.publish(receipt.last_seq, receipt.record.state);
    let bounded = timeout.min(Duration::from_secs(5));
    let evidence = tokio::time::timeout(bounded, async {
        match hash {
            Some(hash) => chain.transaction_trace(hash).await,
            None => chain.call_trace(params).await,
        }
    })
    .await
    .unwrap_or({
        Err(ChainCallError::Timeout {
            after_ms: bounded.as_millis() as u64,
        })
    });
    let evidence = match evidence {
        Ok(evidence) => match chain.validate_decoded_value(&evidence.value) {
            Ok(()) => evidence,
            Err(error) => {
                let diagnostic = trace_failure(error, ctx).await?;
                return Ok(CallTraceDiagnostic {
                    source: method.into(),
                    root: None,
                    frame_count: 0,
                    error: diagnostic.error,
                    raw: None,
                });
            }
        },
        Err(error) => {
            let diagnostic = trace_failure(error, ctx).await?;
            return Ok(CallTraceDiagnostic {
                source: method.into(),
                root: None,
                frame_count: 0,
                error: diagnostic.error,
                raw: None,
            });
        }
    };
    read_steps::record_response(ctx, method, &evidence).await?;
    let raw = match serde_json::from_str::<Value>(&evidence.value) {
        Ok(raw) => raw,
        Err(_) => {
            return Ok(CallTraceDiagnostic {
                source: method.into(),
                root: None,
                frame_count: 0,
                error: Some(DecodeError::new(
                    "malformed_trace",
                    "Trace result is not JSON",
                )),
                raw: None,
            });
        }
    };
    Ok(crate::adapters::transaction_debug::call_tree::project(
        raw, method, focus, abi, bindings, candidates,
    ))
}

pub(super) async fn run_call(
    chain: &dyn ChainPort,
    method: &InspectionMethod,
    observed: IdentityObservation,
    timeout: Duration,
    ctx: &ExecContext,
) -> WorkOutcome {
    let InspectionMethod::CallDebug {
        focus_address,
        abi,
        params,
        bindings,
        candidates,
        ..
    } = method
    else {
        return WorkOutcome::EngineFailed(crate::domain::error::invalid_request(
            "Call-debug method is required",
        ));
    };
    let mut diagnostic = match acquire_trace(
        chain,
        None,
        params.clone(),
        focus_address,
        abi,
        bindings,
        candidates,
        timeout,
        ctx,
    )
    .await
    {
        Ok(value) => value,
        Err(outcome) => return *outcome,
    };
    if let Some(raw) = diagnostic.raw.as_ref() {
        let call = &params[0];
        let matches = raw
            .get("to")
            .and_then(Value::as_str)
            .is_some_and(|to| to.eq_ignore_ascii_case(focus_address.as_str()))
            && raw
                .get("input")
                .and_then(Value::as_str)
                .is_some_and(|data| {
                    Some(data.to_ascii_lowercase())
                        == call["data"].as_str().map(str::to_ascii_lowercase)
                })
            && call.get("from").and_then(Value::as_str).is_none_or(|from| {
                raw.get("from")
                    .and_then(Value::as_str)
                    .is_some_and(|actual| actual.eq_ignore_ascii_case(from))
            });
        let matches = matches
            && crate::adapters::transaction_debug::log_quantity(&raw["value"])
                == crate::adapters::transaction_debug::log_quantity(&call["value"]);
        if !matches {
            diagnostic.root = None;
            diagnostic.error = Some(DecodeError::new(
                "malformed_trace",
                "Top call trace does not match the frozen simulation",
            ));
        }
    }
    let mut result = CallDebugResult {
        focus_address: focus_address.as_str().into(),
        abi_digest: abi.abi_digest.clone(),
        abi_source: abi.source.clone(),
        params: params.clone(),
        call_trace: diagnostic,
    };
    let mut value = match serde_json::to_string(&result) {
        Ok(value) => value,
        Err(_) => {
            return WorkOutcome::EngineFailed(crate::domain::error::invalid_request(
                "Cannot serialize call trace",
            ));
        }
    };
    if value.len() > MAX_RESULT_BYTES {
        result.call_trace.root = None;
        result.call_trace.raw = None;
        result.call_trace.error = Some(DecodeError::new(
            "trace_size_limit",
            "Call tree projection exceeds the result budget; raw trace is retained in operation evidence",
        ));
        value = match serde_json::to_string(&result) {
            Ok(value) => value,
            Err(_) => {
                return WorkOutcome::EngineFailed(crate::domain::error::invalid_request(
                    "Cannot serialize bounded call trace",
                ));
            }
        };
    }
    if value.len() > MAX_RESULT_BYTES {
        return *read_steps::failed(
            &observed,
            "call_trace",
            ChainCallError::TooLarge {
                size: value.len() as u64,
                limit: MAX_RESULT_BYTES as u64,
            },
        );
    }
    if let Err(error) = chain.validate_decoded_value(&value) {
        return *read_steps::failed(&observed, "call_trace", error);
    }
    let raw_size = value.len() as u64;
    WorkOutcome::ProjectedDone {
        observed,
        kind: ReadKind::CallDebug,
        value,
        raw_size,
        artifact: None,
    }
}
