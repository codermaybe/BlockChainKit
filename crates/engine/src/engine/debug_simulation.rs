//! Project only completed, immutable console evidence; never execute or retry a call.
use super::{Engine, storage_error};
use crate::domain::{
    debug_simulation::{DebugSimulationMode, DebugSimulationPage, ReadDebugSimulationRequest},
    error::{ErrorCode, StructuredError, invalid_request},
    operation::{OperationId, OperationState},
    rpc_console::{RpcConsolePlan, RpcConsoleResult},
};
use serde_json::Value;
use std::time::Duration;

impl Engine {
    pub async fn read_debug_simulation(
        &self,
        request: ReadDebugSimulationRequest,
    ) -> Result<DebugSimulationPage, StructuredError> {
        if request.operation_id <= 0
            || !(1..=100).contains(&request.limit)
            || request.offset > 4096
            || request.watches.len() > 64
        {
            return Err(invalid_request(
                "Simulation pages require a positive operation, 1..=100 rows and at most 64 labels",
            ));
        }
        let permit = self
            .inner
            .artifact_read_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| {
                StructuredError::new(
                    ErrorCode::Unsupported,
                    "Simulation result read capacity has been reached",
                )
            })?;
        let store = self.inner.store.clone();
        let max_bytes = self.config.max_response_bytes;
        let reader = tokio::spawn(async move {
            let operation = OperationId(request.operation_id);
            let record = store
                .get_record(operation)
                .await
                .map_err(storage_error)?
                .ok_or_else(|| {
                    StructuredError::new(
                        ErrorCode::UnknownOperation,
                        "Simulation operation does not exist",
                    )
                })?;
            if record.state != OperationState::Succeeded
                || record.plan_snapshot["kind"] != "rpc_console"
            {
                return Err(invalid_request(
                    "Only completed RPC Console simulation evidence can be inspected",
                ));
            }
            let plan: RpcConsolePlan = serde_json::from_value(record.plan_snapshot)
                .map_err(|_| invalid_request("Stored RPC simulation plan is invalid"))?;
            let params: Value = serde_json::from_str(&plan.request.params_json)
                .map_err(|_| invalid_request("Stored simulation parameters are invalid"))?;
            let mode = match plan.request.method.as_str() {
                "eth_simulateV1" => DebugSimulationMode::SimulateV1,
                "debug_traceCall"
                    if params[2]["tracer"] == "prestateTracer"
                        && params[2]["tracerConfig"]["diffMode"] == true =>
                {
                    DebugSimulationMode::StateDiff
                }
                _ => {
                    return Err(invalid_request(
                        "This operation is not a simulateV1 or prestate diff simulation",
                    ));
                }
            };
            let result = record
                .result
                .ok_or_else(|| invalid_request("Simulation result is unavailable"))?;
            let console: RpcConsoleResult = serde_json::from_str(&result.value)
                .map_err(|_| invalid_request("Stored simulation result is invalid"))?;
            let artifact = result.artifact;
            let raw = if let Some(artifact) = &artifact {
                if artifact.size > max_bytes {
                    return Err(StructuredError::new(
                        ErrorCode::ResponseTooLarge,
                        "Simulation evidence exceeds the configured response limit",
                    ));
                }
                let (verified, bytes) = store
                    .read_owned_artifact(operation, artifact.id)
                    .await
                    .map_err(storage_error)?
                    .ok_or_else(|| invalid_request("Simulation artifact is unavailable"))?;
                if verified.sha256 != artifact.sha256 || verified.size != artifact.size {
                    return Err(invalid_request(
                        "Simulation artifact metadata does not match its operation",
                    ));
                }
                bytes
            } else {
                console
                    .response_json
                    .ok_or_else(|| invalid_request("Simulation response is unavailable"))?
                    .into_bytes()
            };
            if raw.len() as u64 > max_bytes {
                return Err(StructuredError::new(
                    ErrorCode::ResponseTooLarge,
                    "Simulation evidence exceeds the configured response limit",
                ));
            }
            tokio::task::spawn_blocking(move || {
                // The slot remains occupied if the caller leaves during bounded parsing.
                let _permit = permit;
                let envelope: Value = serde_json::from_slice(&raw).map_err(|_| {
                    StructuredError::new(
                        ErrorCode::MalformedResponse,
                        "Stored simulation response is not JSON",
                    )
                })?;
                let evidence = envelope.get("result").ok_or_else(|| {
                    StructuredError::new(
                        ErrorCode::MalformedResponse,
                        "Stored simulation response has no result",
                    )
                })?;
                let mut page = crate::adapters::debug_simulation::project(
                    evidence,
                    &request,
                    mode,
                    console.elapsed_ms,
                )?;
                page.artifact = artifact;
                Ok(page)
            })
            .await
            .map_err(|_| {
                StructuredError::new(ErrorCode::Storage, "Simulation projection worker stopped")
            })?
        });
        tokio::time::timeout(Duration::from_secs(10), reader)
            .await
            .map_err(|_| {
                StructuredError::new(
                    ErrorCode::RequestTimeout,
                    "Simulation result projection timed out",
                )
            })?
            .map_err(|_| {
                StructuredError::new(ErrorCode::Storage, "Simulation result reader stopped")
            })?
    }
}
