//! Thin Tauri Adapter and composition root (code-constraints §2): command
//! entry, DTO mapping, event forwarding, and dependency assembly only. No
//! business transitions, queries, or event numbering live here.

#![forbid(unsafe_code)]

use std::sync::Arc;

use engine::adapters::credentials::SessionCredentialVault;
use engine::adapters::factory::DefaultChainFactory;
use engine::adapters::store::SqliteStore;
use engine::adapters::transactions::EvmTransactions;
use engine::domain::error::StructuredError;
use engine::domain::operation::OperationId;
use engine::domain::write::{ExecuteWriteRequest, PrepareWriteRequest, SessionIdentity};
use engine::engine::{Engine, EngineConfig};
use engine::interface::{
    self, CancelDto, EngineEventDto, ErrorDto, HandshakeDto, OperationDto, StartDto, TracePageDto,
};
use tauri::{Emitter, Manager};
use tokio::sync::broadcast;

const ENGINE_EVENT: &str = "engine://operation";
/// Emitted when the bounded event channel lags; the client then rebuilds
/// from authoritative snapshots instead of trusting the stream.
const ENGINE_RESYNC: &str = "engine://resync";

struct AppState {
    engine: Arc<Engine>,
}

pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?.join("records");
            let engine = tauri::async_runtime::block_on(async move {
                let store = SqliteStore::open(&data_dir).map_err(engine::engine::storage_error)?;
                let config = EngineConfig::prototype();
                Engine::open_with_transactions(
                    Arc::new(store),
                    Arc::new(DefaultChainFactory),
                    Arc::new(SessionCredentialVault::bounded(128, 16 * 1024)),
                    Some(Arc::new(EvmTransactions::new(
                        config.read_timeout,
                        config.max_response_bytes,
                    ))),
                    config,
                )
                .await
            })?;
            app.manage(AppState {
                engine: engine.clone(),
            });

            // Forward bounded engine notifications; the durable journal stays
            // authoritative and the client rebuilds on any loss.
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut events = engine.subscribe();
                loop {
                    match events.recv().await {
                        Ok(event) => {
                            let dto: EngineEventDto = interface::engine_event_dto(&event);
                            if app_handle.emit(ENGINE_EVENT, &dto).is_err() {
                                eprintln!("event=tauri_emit_failed channel=operation");
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(missed)) => {
                            eprintln!("event=engine_channel_lagged missed={missed}");
                            if app_handle.emit(ENGINE_RESYNC, ()).is_err() {
                                eprintln!("event=tauri_emit_failed channel=resync");
                            }
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            handshake,
            import_connection_credential,
            revoke_connection_credential,
            start_account_inspection,
            cancel_operation,
            get_operation,
            list_operations,
            get_trace_page,
            rpc_read,
            send_evm_transaction,
            import_session_identity,
            revoke_session_identity,
            prepare_evm_write,
            execute_evm_write,
            reconcile_evm_write
        ])
        .run(tauri::generate_context!())
}

fn structured_to_dto(error: StructuredError) -> ErrorDto {
    ErrorDto::from_structured(&error)
}

#[tauri::command]
async fn import_session_identity(
    state: tauri::State<'_, AppState>,
    secret: String,
) -> Result<SessionIdentity, ErrorDto> {
    state
        .engine
        .import_session_identity(secret)
        .await
        .map_err(structured_to_dto)
}

#[tauri::command]
async fn revoke_session_identity(
    state: tauri::State<'_, AppState>,
    reference: String,
) -> Result<(), ErrorDto> {
    state
        .engine
        .revoke_session_identity(&reference)
        .await
        .map_err(structured_to_dto)
}

#[tauri::command]
async fn prepare_evm_write(
    state: tauri::State<'_, AppState>,
    request: PrepareWriteRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .prepare_write(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(structured_to_dto)
}

#[tauri::command]
async fn execute_evm_write(
    state: tauri::State<'_, AppState>,
    request: ExecuteWriteRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .execute_write(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(structured_to_dto)
}

#[tauri::command]
async fn reconcile_evm_write(
    state: tauri::State<'_, AppState>,
    operation_id: i64,
    credential_ref: Option<String>,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .reconcile_write(OperationId(operation_id), credential_ref.as_deref())
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(structured_to_dto)
}

#[tauri::command]
fn handshake() -> Result<HandshakeDto, ErrorDto> {
    Ok(interface::handshake())
}

#[tauri::command]
async fn import_connection_credential(
    state: tauri::State<'_, AppState>,
    credential: String,
) -> Result<String, ErrorDto> {
    state
        .engine
        .import_connection_credential(credential)
        .await
        .map_err(structured_to_dto)
}

#[tauri::command]
async fn revoke_connection_credential(
    state: tauri::State<'_, AppState>,
    credential_ref: String,
) -> Result<(), ErrorDto> {
    state
        .engine
        .revoke_connection_credential(&credential_ref)
        .await
        .map_err(structured_to_dto)
}

#[tauri::command]
async fn start_account_inspection(
    state: tauri::State<'_, AppState>,
    request: StartDto,
) -> Result<OperationDto, ErrorDto> {
    let request = interface::start_request_from_dto(request);
    let record = state
        .engine
        .start_account_inspection(request)
        .await
        .map_err(structured_to_dto)?;
    Ok(interface::operation_dto(&record))
}

#[tauri::command]
async fn cancel_operation(
    state: tauri::State<'_, AppState>,
    operation_id: i64,
) -> Result<CancelDto, ErrorDto> {
    let outcome = state
        .engine
        .cancel(OperationId(operation_id))
        .await
        .map_err(structured_to_dto)?;
    Ok(interface::cancel_dto(&outcome))
}

#[tauri::command]
async fn get_operation(
    state: tauri::State<'_, AppState>,
    operation_id: i64,
) -> Result<Option<OperationDto>, ErrorDto> {
    let record = state
        .engine
        .get_operation(OperationId(operation_id))
        .await
        .map_err(structured_to_dto)?;
    Ok(record.as_ref().map(interface::operation_dto))
}

#[tauri::command]
async fn list_operations(
    state: tauri::State<'_, AppState>,
    after_id: Option<i64>,
    limit: Option<u32>,
) -> Result<Vec<OperationDto>, ErrorDto> {
    let records = state
        .engine
        .list_operations(after_id.map(OperationId), limit.unwrap_or(0))
        .await
        .map_err(structured_to_dto)?;
    Ok(records.iter().map(interface::operation_dto).collect())
}

#[tauri::command]
async fn get_trace_page(
    state: tauri::State<'_, AppState>,
    operation_id: i64,
    after_seq: Option<i64>,
    limit: Option<u32>,
) -> Result<Option<TracePageDto>, ErrorDto> {
    let page = state
        .engine
        .trace_page(OperationId(operation_id), after_seq, limit.unwrap_or(0))
        .await
        .map_err(structured_to_dto)?;
    Ok(page.as_ref().map(interface::trace_page_dto))
}

/// Read-only RPC composition endpoint for queries that are not account
/// inspections (blocks, fees, logs, and transaction history). It does not
/// expose credentials and returns only the JSON-RPC result payload.
#[tauri::command]
async fn rpc_read(
    endpoint: String,
    method: String,
    params: serde_json::Value,
) -> Result<serde_json::Value, ErrorDto> {
    engine::adapters::rpc::read_json_rpc(endpoint, method, params)
        .await
        .map_err(structured_to_dto)
}

#[tauri::command]
async fn send_evm_transaction(
    endpoint: String,
    private_key: String,
    chain_id: u64,
    nonce: u64,
    gas_limit: u64,
    to: String,
    value: String,
    input: Option<String>,
) -> Result<String, String> {
    let to = to
        .parse()
        .map_err(|error| format!("invalid recipient: {error}"))?;
    let value = alloy_primitives::U256::from_str_radix(value.trim_start_matches("0x"), 16)
        .map_err(|error| format!("invalid transaction value: {error}"))?;
    let input = input.unwrap_or_default();
    let input = alloy_primitives::Bytes::from(
        hex::decode(input.trim_start_matches("0x")).map_err(|error| error.to_string())?,
    );
    let raw = engine::signing::sign_transaction(
        &private_key,
        chain_id,
        nonce,
        gas_limit,
        to,
        value,
        input,
    )
    .await
    .map_err(|error| error.to_string())?;
    let body = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "eth_sendRawTransaction", "params": [format!("0x{}", hex::encode(raw))] });
    let response: serde_json::Value = reqwest::Client::new()
        .post(endpoint)
        .json(&body)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .json()
        .await
        .map_err(|error| error.to_string())?;
    if let Some(error) = response.get("error") {
        return Err(error.to_string());
    }
    response
        .get("result")
        .and_then(|value| value.as_str())
        .map(str::to_owned)
        .ok_or_else(|| "RPC response did not contain transaction hash".into())
}
