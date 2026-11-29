use super::*;
use crate::adapters::{
    transaction_rescue::{
        balance_sufficient, base_fee_exceeds, block_tag, nonce_mined, nonzero_quantity, number,
        pool, rpc_transaction, source_transaction,
    },
    transactions::advanced::{replacement_fees, validate_bump},
};
use crate::domain::{
    error::invalid_request, plan::RpcReadMethod, transaction_rescue::*, write::ReplacementAction,
};
use serde_json::Value;
use std::time::Duration;

struct Reads<'a> {
    chain: &'a dyn ChainPort,
    ctx: &'a ExecContext,
    timeout: Duration,
}
impl Reads<'_> {
    async fn get(&self, method: RpcReadMethod, params: Value) -> Result<Value, StructuredError> {
        let record = self
            .ctx
            .inner
            .store
            .get_record(self.ctx.op)
            .await
            .map_err(storage_error)?
            .ok_or_else(|| invalid_request("rescue operation disappeared"))?;
        if record.state != OperationState::Running {
            return std::future::pending().await;
        }

        let logged=self.ctx.inner.store.append_entries(self.ctx.op,vec![NewEntry::new(now_ms(),TraceKind::RpcRequest,json!({"method":method.as_str(),"params":params,"endpoint":self.ctx.endpoint_display,"stage":"rescue"}))]).await.map_err(storage_error)?;
        self.ctx.publish(logged.last_seq, logged.record.state);
        if logged.record.state != OperationState::Running {
            return std::future::pending().await;
        }
        let result = tokio::time::timeout(
            self.timeout,
            self.chain.read(ReadCall::RpcRead { method, params }),
        )
        .await
        .unwrap_or(Err(ChainCallError::Timeout {
            after_ms: self.timeout.as_millis() as u64,
        }));
        match result {
            Ok(evidence) => {
                self.chain
                    .validate_decoded_value(&evidence.value)
                    .map_err(|e| crate::ports::chain::structured_error(&e))?;
                read_steps::record_response(self.ctx, method.as_str(), &evidence)
                    .await
                    .map_err(|_| invalid_request("could not record rescue response"))?;
                serde_json::from_str(&evidence.value)
                    .map_err(|_| invalid_request("invalid RPC result JSON"))
            }
            Err(error) => {
                let mut entries = Vec::new();
                if let Some(raw) = failure_raw(&error)
                    && raw.len() as u64 > self.ctx.large_result_bytes
                {
                    let artifact = self
                        .ctx
                        .inner
                        .store
                        .store_artifact(
                            self.ctx.op,
                            "rpc-error-response".into(),
                            raw.as_bytes().to_vec(),
                        )
                        .await
                        .map_err(storage_error)?;
                    entries.push(NewEntry::new(now_ms(),TraceKind::ArtifactStored,json!({"id":artifact.id,"sha256":artifact.sha256,"size":artifact.size,"kind":artifact.kind})));
                }
                entries.push(evidence_for_failure(
                    "rescue",
                    &error,
                    self.ctx.large_result_bytes,
                ));
                let mut structured = crate::ports::chain::structured_error(&error);
                if method == RpcReadMethod::TxpoolContentFrom
                    && matches!(error, ChainCallError::Rpc { code: -32601, .. })
                {
                    structured.code = ErrorCode::Unsupported;
                    structured.message="txpool_contentFrom is unavailable on this node; inspect a transaction hash instead".into();
                }
                let error = structured;
                let logged = self
                    .ctx
                    .inner
                    .store
                    .append_entries(self.ctx.op, entries)
                    .await
                    .map_err(storage_error)?;
                self.ctx.publish(logged.last_seq, logged.record.state);
                Err(error)
            }
        }
    }
    async fn block(&self, tag: &str) -> Result<RescueBlock, StructuredError> {
        if tag == "pending" {
            return Ok(RescueBlock {
                tag: tag.into(),
                number: None,
                hash: None,
            });
        }
        let block = self
            .get(RpcReadMethod::BlockByNumber, json!(["latest", false]))
            .await?;
        Ok(RescueBlock {
            tag: "latest".into(),
            number: Some(number(&block["number"])?),
            hash: Some(crate::domain::transaction_inspection::transaction_hash(
                block["hash"]
                    .as_str()
                    .ok_or_else(|| invalid_request("latest block has no hash"))?,
            )?),
        })
    }
    async fn source(
        &self,
        hash: &str,
        chain_id: u64,
    ) -> Result<TransactionSource, StructuredError> {
        let tx = self.get(RpcReadMethod::Transaction, json!([hash])).await?;
        let receipt = self.get(RpcReadMethod::Receipt, json!([hash])).await?;
        let (transaction, signature) = source_transaction(hash, &tx, &receipt, chain_id)?;
        let block = self.block("latest").await?;
        let tag = block_tag(
            block
                .number
                .as_deref()
                .ok_or_else(|| invalid_request("source anchor missing"))?,
        )?;
        let latest_nonce = number(
            &self
                .get(
                    RpcReadMethod::TransactionCount,
                    json!([transaction.from, tag]),
                )
                .await?,
        )?;
        let pending_nonce = number(
            &self
                .get(
                    RpcReadMethod::TransactionCount,
                    json!([transaction.from, "pending"]),
                )
                .await?,
        )?;
        if nonce_mined(&latest_nonce, transaction.nonce)? {
            return Err(invalid_request("source nonce has already been mined"));
        }
        let suggested_fees = replacement_fees(&transaction.fees, "20")?;
        let mut source = TransactionSource {
            digest: String::new(),
            hash: hash.into(),
            transaction,
            signature,
            suggested_fees,
            block,
            latest_nonce,
            pending_nonce,
            observed_at_ms: now_ms(),
        };
        source.seal()?;
        Ok(source)
    }
}
fn evidence(value: Result<Value, StructuredError>) -> SimulationEvidence {
    match value {
        Ok(result) => SimulationEvidence {
            success: true,
            result: Some(result),
            error: None,
        },
        Err(error) => SimulationEvidence {
            success: false,
            result: None,
            error: Some(error),
        },
    }
}

pub(super) async fn run(
    chain: &dyn ChainPort,
    method: &InspectionMethod,
    observed: IdentityObservation,
    timeout: Duration,
    ctx: &ExecContext,
) -> WorkOutcome {
    let InspectionMethod::TransactionRescue { query, source } = method else {
        return WorkOutcome::EngineFailed(invalid_request("rescue plan missing"));
    };
    let reads = Reads {
        chain,
        ctx,
        timeout,
    };
    let result = perform(&reads, query, source.as_deref(), &observed.chain_id).await;
    match result {
        Ok(result) => {
            let value = match serde_json::to_string(&result) {
                Ok(value) if value.len() <= 1024 * 1024 => value,
                Ok(_) => {
                    return WorkOutcome::StructuredFailed {
                        observed,
                        error: StructuredError::new(
                            ErrorCode::ResponseTooLarge,
                            "transaction rescue result exceeds 1 MiB",
                        ),
                    };
                }
                Err(_) => {
                    return WorkOutcome::EngineFailed(invalid_request(
                        "rescue result cannot be serialized",
                    ));
                }
            };
            if let Err(error) = chain.validate_decoded_value(&value) {
                return WorkOutcome::StructuredFailed {
                    observed,
                    error: crate::ports::chain::structured_error(&error),
                };
            }
            let raw_size = value.len() as u64;
            WorkOutcome::ProjectedDone {
                observed,
                kind: ReadKind::TransactionRescue,
                value,
                raw_size,
                artifact: None,
            }
        }
        Err(error) => WorkOutcome::StructuredFailed { observed, error },
    }
}
async fn perform(
    reads: &Reads<'_>,
    query: &RescueQuery,
    source: Option<&TransactionSource>,
    network: &str,
) -> Result<TransactionRescue, StructuredError> {
    let chain_id = u64::from_str_radix(network.trim_start_matches("0x"), 16)
        .map_err(|_| invalid_request("chain id exceeds uint64"))?;
    match query {
        RescueQuery::Source { hash } => Ok(TransactionRescue::Source {
            source: Box::new(reads.source(hash, chain_id).await?),
        }),
        RescueQuery::Pool { address } => {
            let value = reads
                .get(RpcReadMethod::TxpoolContentFrom, json!([address]))
                .await?;
            let latest = number(
                &reads
                    .get(RpcReadMethod::TransactionCount, json!([address, "latest"]))
                    .await?,
            )?;
            let pending = number(
                &reads
                    .get(RpcReadMethod::TransactionCount, json!([address, "pending"]))
                    .await?,
            )?;
            pool(address, &value, latest, pending, now_ms())
        }
        RescueQuery::Preview {
            source_operation_id,
            source_digest,
            action,
            fees,
            gas_limit,
            block,
        } => {
            let source = source.ok_or_else(|| invalid_request("source snapshot missing"))?;
            source.verify_digest()?;
            let refreshed = reads.source(&source.hash, chain_id).await?;
            if refreshed.transaction != source.transaction
                || refreshed.signature != source.signature
            {
                return Err(invalid_request("source transaction changed"));
            }
            validate_bump(&source.transaction.fees, fees)?;
            let mut transaction = source.transaction.clone();
            transaction.fees = fees.clone();
            if *action == ReplacementAction::Cancel {
                transaction.to = transaction.from.clone();
                transaction.value = "0".into();
                transaction.input = "0x".into();
                if let Some(e) = &mut transaction.envelope {
                    e.access_list.clear();
                }
                let code = reads
                    .get(RpcReadMethod::Code, json!([transaction.from, "latest"]))
                    .await?;
                if code.as_str() != Some("0x") {
                    return Err(invalid_request(
                        "self-transfer cancellation requires an account with empty code",
                    ));
                }
            }
            let block = reads.block(block).await?;
            let block_tag = if let Some(number) = &block.number {
                block_tag(number)?
            } else {
                "pending".into()
            };
            if let Some(gas) = gas_limit {
                transaction.gas_limit = gas
                    .parse()
                    .map_err(|_| invalid_request("invalid gas limit"))?;
            }
            let estimate = evidence(
                reads
                    .get(
                        RpcReadMethod::EstimateGas,
                        json!([
                            rpc_transaction(&transaction, gas_limit.is_some())?,
                            block_tag
                        ]),
                    )
                    .await
                    .and_then(|v| nonzero_quantity(&v)),
            );
            let estimated = estimate
                .result
                .as_ref()
                .and_then(Value::as_str)
                .and_then(|v| v.parse::<u64>().ok());
            let mut validation_error = None;
            if gas_limit.is_none()
                && let Some(gas) = estimated
            {
                transaction.gas_limit = gas
                    .checked_add(gas / 5)
                    .ok_or_else(|| invalid_request("gas limit overflow"))?;
            }
            if estimated.is_some_and(|n| n > transaction.gas_limit) {
                validation_error = Some(invalid_request("gas limit is below the estimate"));
            }
            let call = evidence(
                reads
                    .get(
                        RpcReadMethod::Call,
                        json!([rpc_transaction(&transaction, true)?, block_tag]),
                    )
                    .await
                    .and_then(|v| {
                        let s = v
                            .as_str()
                            .ok_or_else(|| invalid_request("eth_call did not return hex data"))?;
                        if !s.starts_with("0x")
                            || !s.len().is_multiple_of(2)
                            || !s[2..].bytes().all(|b| b.is_ascii_hexdigit())
                        {
                            return Err(invalid_request("eth_call returned malformed hex"));
                        }
                        Ok(v)
                    }),
            );
            let balance = number(
                &reads
                    .get(RpcReadMethod::Balance, json!([transaction.from, block_tag]))
                    .await?,
            )?;
            if !balance_sufficient(&transaction, &balance)? {
                validation_error = Some(invalid_request(
                    "balance is insufficient for value and maximum fee",
                ));
            }
            let end_block = reads
                .get(RpcReadMethod::BlockByNumber, json!([block_tag, false]))
                .await?;
            if let Some(expected) = &block.hash
                && end_block["hash"].as_str() != Some(expected)
            {
                return Err(StructuredError::new(
                    ErrorCode::ReorganizationDetected,
                    "simulation block changed; preview again",
                ));
            }
            if let Some(base) = end_block.get("baseFeePerGas").filter(|v| !v.is_null())
                && base_fee_exceeds(&transaction, base)?
            {
                validation_error = Some(invalid_request(
                    "base fee exceeds the candidate maximum fee",
                ));
            }
            let mut preview = RescuePreview {
                digest: String::new(),
                source_operation_id: *source_operation_id,
                source_digest: source_digest.clone(),
                source_hash: source.hash.clone(),
                action: action.clone(),
                transaction,
                block,
                ready: call.success
                    && estimate.success
                    && estimated.is_some()
                    && validation_error.is_none(),
                call,
                estimate,
                validation_error,
                observed_at_ms: now_ms(),
            };
            preview.seal()?;
            Ok(TransactionRescue::Preview {
                preview: Box::new(preview),
            })
        }
    }
}
