use super::*;
use crate::domain::{
    connection::ConnectionFamily,
    error::invalid_request,
    plan::{Address, InspectionMethod, normalize_network},
    transaction_inspection::transaction_hash,
    transaction_rescue::*,
};
impl Engine {
    pub async fn start_transaction_rescue(
        &self,
        mut request: StartTransactionRescueRequest,
    ) -> Result<OperationRecord, StructuredError> {
        let network = normalize_network(&request.expected_network)?;
        let endpoint = self
            .connection_endpoint(
                ConnectionFamily::EvmRpc,
                &request.endpoint,
                request.credential_ref.as_deref(),
            )
            .await?;
        let source = match &mut request.query {
            RescueQuery::Source { hash } => {
                *hash = transaction_hash(hash)?;
                None
            }
            RescueQuery::Pool { address } => {
                *address = Address::parse(address)?.as_str().into();
                None
            }
            RescueQuery::Preview {
                source_operation_id,
                source_digest,
                block,
                gas_limit,
                ..
            } => {
                if !matches!(block.as_str(), "latest" | "pending") {
                    return Err(invalid_request(
                        "simulation block must be latest or pending",
                    ));
                }
                if gas_limit.as_ref().is_some_and(|s| {
                    s.is_empty()
                        || !s.bytes().all(|b| b.is_ascii_digit())
                        || s.parse::<u64>().ok().is_none_or(|n| n == 0)
                }) {
                    return Err(invalid_request(
                        "gas limit must be a positive uint64 decimal string",
                    ));
                }
                let (record, result) = self
                    .rescue_result(*source_operation_id, &endpoint.canonical, &network)
                    .await?;
                let TransactionRescue::Source { source } = result else {
                    return Err(invalid_request(
                        "preview requires a transaction source operation",
                    ));
                };
                source.verify_digest()?;
                if source.digest != *source_digest {
                    return Err(invalid_request(
                        "source digest does not match the inspected transaction",
                    ));
                }
                let _ = record;
                Some(source)
            }
        };
        let method = InspectionMethod::TransactionRescue {
            query: request.query,
            source,
        };
        if serde_json::to_string(&method)
            .map_err(|_| invalid_request("rescue request cannot be serialized"))?
            .len()
            > 1024 * 1024
        {
            return Err(invalid_request("rescue request exceeds 1 MiB"));
        }
        self.start_inspection(
            StartRequest {
                request_id: request.request_id,
                adapter: RawAdapterSpec::JsonRpc {
                    endpoint: request.endpoint,
                    credential_ref: request.credential_ref,
                },
                method: RawMethod::ChainId,
                expected_network: Some(network),
                source_operation_id: None,
            },
            method,
        )
        .await
    }
    pub(super) async fn rescue_result(
        &self,
        id: i64,
        endpoint: &str,
        network: &str,
    ) -> Result<(OperationRecord, TransactionRescue), StructuredError> {
        let record = self
            .inner
            .store
            .get_record(OperationId(id))
            .await
            .map_err(storage_error)?
            .ok_or_else(|| invalid_request("rescue evidence record is missing"))?;
        let result = decode_record(&record, endpoint, network)?;
        Ok((record, result))
    }
}
