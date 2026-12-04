//! Thin Tauri Adapter and composition root (code-constraints §2): command
//! entry, DTO mapping, event forwarding, and dependency assembly only. No
//! business transitions, queries, or event numbering live here.

#![forbid(unsafe_code)]

mod abi_directory;
mod address_book;
mod chain_inspector;
mod contract_target;
mod contract_workbench;
mod rpc_console;
mod scratchpad;
mod signatures;
mod solana_inspection;
mod transaction_debug;
mod transaction_rescue;
mod debug_simulation;
mod power_tools;
mod debug_clipboard;
mod startup;

use std::sync::Arc;

use engine::adapters::abi_files::LocalAbiFiles;
use engine::adapters::credentials::SessionCredentialVault;
use engine::adapters::explorer::EtherscanExplorer;
use engine::adapters::factory::DefaultChainFactory;
use engine::adapters::solana::HttpSolanaFactory;
use engine::adapters::store::SqliteStore;
use engine::adapters::transactions::EvmTransactions;
use engine::domain::batch::PrepareBatchRequest;
use engine::domain::connection::{
    BindConnectionCredentialRequest, ConnectionProfile, ConnectionStatus,
};
use engine::domain::error::StructuredError;
use engine::domain::explorer::StartExplorerRequest;
use engine::domain::observation::{ResumeObservationRequest, StartObservationRequest};
use engine::domain::operation::OperationId;
use engine::domain::pending::StartPendingRequest;
use engine::domain::read_batch::StartReadBatchRequest;
use engine::domain::solana::StartSolanaBatchRequest;
use engine::domain::write::{ExecuteWriteRequest, PrepareWriteRequest, SessionIdentity};
use engine::engine::{Engine, EngineConfig, ExternalServices};
use engine::interface::{
    self, BatchDto, CancelDto, EngineEventDto, ErrorDto, HandshakeDto, ObservationDto,
    OperationDto, ReadBatchDto, StartDto, TracePageDto,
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
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?.join("records");
            let engine = tauri::async_runtime::block_on(async {
                let store = SqliteStore::open(&data_dir).map_err(engine::engine::storage_error)?;
                let config = EngineConfig::prototype();
                Engine::open_with_services(
                    Arc::new(store),
                    Arc::new(DefaultChainFactory),
                    Arc::new(SessionCredentialVault::bounded(128, 16 * 1024)),
                    ExternalServices {
                        abi_files: Some(Arc::new(LocalAbiFiles)),
                        explorer: Some(Arc::new(EtherscanExplorer)),
                        solana: Some(Arc::new(HttpSolanaFactory)),
                        transactions: Some(Arc::new(EvmTransactions::new(
                            config.read_timeout,
                            config.max_response_bytes,
                        ))),
                    },
                    config,
                )
                .await
            })
            .map_err(|error| startup::diagnostic(&data_dir, &error))?;
            app.manage(AppState {
                engine: engine.clone(),
            });
            app.manage(abi_directory::AbiWatchState::default());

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
            debug_simulation::prepare_debug_simulation,
            debug_simulation::read_debug_simulation,
            debug_clipboard::read_debug_clipboard,
            power_tools::power_tool,
            power_tools::signature_components,
            power_tools::derive_ephemeral_accounts,
            power_tools::vanity_start,
            power_tools::vanity_poll,
            power_tools::vanity_cancel,
            abi_directory::start_abi_watch,
            abi_directory::stop_abi_watch,
            abi_directory::read_directory_artifact,
            abi_directory::plan_storage_layout,
            abi_directory::decode_storage_layout_word,
            abi_directory::resolve_contract,
            abi_directory::match_runtime_bytecode,
            contract_target::contract_targets,
            contract_target::save_contract_target,
            contract_target::delete_contract_target,
            address_book::address_labels,
            address_book::save_address_label,
            address_book::delete_address_label,
            scratchpad::calculate_storage_slot,
            scratchpad::decode_raw_transaction,
            scratchpad::predict_deployment_address,
            rpc_console::describe_dev_node_action,
            rpc_console::start_dev_node_action,
            rpc_console::inspect_rpc_json,
            rpc_console::recent_rpc_console,
            transaction_debug::start_call_debug,
            abi_directory::read_directory_deployment,
            decode_base64,
            scratchpad::run_scratchpad,
            scratchpad::read_draft_text,
            signatures::inspect_signature_message,
            signatures::recover_message_signer,
            signatures::prepare_message_signature,
            signatures::execute_message_signature,
            chain_inspector::decode_receipt_log,
            chain_inspector::inspect_account_code,
            chain_inspector::normalize_account_query,
            rpc_console::describe_rpc_console,
            rpc_console::start_rpc_console,
            solana_inspection::start_solana_inspection,
            contract_workbench::encode_contract_calldata,
            contract_workbench::prepare_contract_simulation,
            contract_workbench::decode_contract_output,
            contract_workbench::decode_contract_revert,
            describe_evm_abi,
            describe_evm_codec_signature,
            encode_evm_abi,
            decode_evm_abi,
            convert_evm_units,
            abi_directory::scan_abi_directory,
            abi_directory::read_directory_abi,
            abi_directory::read_abi_file,
            transaction_debug::start_transaction_debug,
            transaction_rescue::start_transaction_rescue,
            get_connection_status,
            bind_connection_credential,
            forget_connection_credential,
            start_explorer_read,
            start_solana_read_batch,
            get_solana_read_batch,
            import_connection_credential,
            revoke_connection_credential,
            start_account_inspection,
            cancel_operation,
            get_operation,
            list_operations,
            get_trace_page,
            get_artifact_page,
            import_session_identity,
            revoke_session_identity,
            prepare_evm_write,
            execute_evm_write,
            reconcile_evm_write,
            prepare_evm_write_batch,
            execute_evm_write_batch,
            get_evm_write_batch,
            reconcile_evm_write_batch,
            start_evm_read_batch,
            get_evm_read_batch,
            start_evm_observation,
            get_evm_observation,
            resume_evm_observation,
            start_pending_transactions,
            get_pending_transactions,
            resume_pending_transactions
        ])
        .run(tauri::generate_context!())
}

fn structured_to_dto(error: StructuredError) -> ErrorDto {
    ErrorDto::from_structured(&error)
}

#[tauri::command]
fn decode_base64(
    request: interface::Base64DecodeRequest,
) -> Result<interface::Base64DecodeDto, ErrorDto> {
    interface::decode_base64(request).map_err(structured_to_dto)
}

#[tauri::command]
async fn start_evm_read_batch(
    state: tauri::State<'_, AppState>,
    request: StartReadBatchRequest,
) -> Result<ReadBatchDto, ErrorDto> {
    let batch = state
        .engine
        .start_read_batch(request)
        .await
        .map_err(structured_to_dto)?;
    interface::read_batch_dto(&batch).map_err(structured_to_dto)
}
#[tauri::command]
async fn get_evm_read_batch(
    state: tauri::State<'_, AppState>,
    operation_id: i64,
) -> Result<ReadBatchDto, ErrorDto> {
    let batch = state
        .engine
        .get_read_batch(OperationId(operation_id))
        .await
        .map_err(structured_to_dto)?;
    interface::read_batch_dto(&batch).map_err(structured_to_dto)
}

#[tauri::command]
async fn prepare_evm_write_batch(
    state: tauri::State<'_, AppState>,
    request: PrepareBatchRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .start_batch_preparation(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(structured_to_dto)
}

#[tauri::command]
async fn execute_evm_write_batch(
    state: tauri::State<'_, AppState>,
    request: ExecuteWriteRequest,
) -> Result<BatchDto, ErrorDto> {
    let batch = state
        .engine
        .execute_write_batch(request)
        .await
        .map_err(structured_to_dto)?;
    Ok(interface::batch_dto(&batch))
}
#[tauri::command]
async fn get_evm_write_batch(
    state: tauri::State<'_, AppState>,
    operation_id: i64,
) -> Result<BatchDto, ErrorDto> {
    let batch = state
        .engine
        .get_write_batch(OperationId(operation_id))
        .await
        .map_err(structured_to_dto)?;
    Ok(interface::batch_dto(&batch))
}
#[tauri::command]
async fn reconcile_evm_write_batch(
    state: tauri::State<'_, AppState>,
    operation_id: i64,
    credential_ref: Option<String>,
) -> Result<BatchDto, ErrorDto> {
    let batch = state
        .engine
        .reconcile_write_batch(OperationId(operation_id), credential_ref.as_deref())
        .await
        .map_err(structured_to_dto)?;
    Ok(interface::batch_dto(&batch))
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
        .start_write_preparation(request)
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

#[tauri::command]
async fn get_artifact_page(
    state: tauri::State<'_, AppState>,
    request: interface::ArtifactPageRequest,
) -> Result<interface::ArtifactPageDto, ErrorDto> {
    state
        .engine
        .artifact_page(
            OperationId(request.operation_id),
            request.artifact_id,
            request.offset,
            request.limit,
        )
        .await
        .map(interface::artifact_page_dto)
        .map_err(structured_to_dto)
}

#[tauri::command]
async fn start_evm_observation(
    state: tauri::State<'_, AppState>,
    request: StartObservationRequest,
) -> Result<ObservationDto, ErrorDto> {
    let record = state
        .engine
        .start_observation(request)
        .await
        .map_err(structured_to_dto)?;
    interface::observation_dto(&record).map_err(structured_to_dto)
}
#[tauri::command]
async fn get_evm_observation(
    state: tauri::State<'_, AppState>,
    operation_id: i64,
) -> Result<ObservationDto, ErrorDto> {
    let record = state
        .engine
        .get_observation(OperationId(operation_id))
        .await
        .map_err(structured_to_dto)?;
    interface::observation_dto(&record).map_err(structured_to_dto)
}
#[tauri::command]
async fn resume_evm_observation(
    state: tauri::State<'_, AppState>,
    request: ResumeObservationRequest,
) -> Result<ObservationDto, ErrorDto> {
    let record = state
        .engine
        .resume_observation(request)
        .await
        .map_err(structured_to_dto)?;
    interface::observation_dto(&record).map_err(structured_to_dto)
}

#[tauri::command]
async fn start_pending_transactions(
    state: tauri::State<'_, AppState>,
    request: StartPendingRequest,
) -> Result<interface::PendingObservationDto, ErrorDto> {
    let record = state
        .engine
        .start_pending_transactions(request)
        .await
        .map_err(structured_to_dto)?;
    interface::pending_observation_dto(&record).map_err(structured_to_dto)
}
#[tauri::command]
async fn get_pending_transactions(
    state: tauri::State<'_, AppState>,
    operation_id: i64,
) -> Result<interface::PendingObservationDto, ErrorDto> {
    let record = state
        .engine
        .get_pending_transactions(OperationId(operation_id))
        .await
        .map_err(structured_to_dto)?;
    interface::pending_observation_dto(&record).map_err(structured_to_dto)
}
#[tauri::command]
async fn resume_pending_transactions(
    state: tauri::State<'_, AppState>,
    request: ResumeObservationRequest,
) -> Result<interface::PendingObservationDto, ErrorDto> {
    let record = state
        .engine
        .resume_pending_transactions(request)
        .await
        .map_err(structured_to_dto)?;
    interface::pending_observation_dto(&record).map_err(structured_to_dto)
}

#[tauri::command]
async fn get_connection_status(
    state: tauri::State<'_, AppState>,
    profile: ConnectionProfile,
) -> Result<ConnectionStatus, ErrorDto> {
    state
        .engine
        .connection_status(profile)
        .await
        .map_err(structured_to_dto)
}
#[tauri::command]
async fn bind_connection_credential(
    state: tauri::State<'_, AppState>,
    request: BindConnectionCredentialRequest,
) -> Result<ConnectionStatus, ErrorDto> {
    state
        .engine
        .bind_connection_credential(request)
        .await
        .map_err(structured_to_dto)
}
#[tauri::command]
async fn forget_connection_credential(
    state: tauri::State<'_, AppState>,
    profile: ConnectionProfile,
) -> Result<ConnectionStatus, ErrorDto> {
    state
        .engine
        .forget_connection_credential(profile)
        .await
        .map_err(structured_to_dto)
}
#[tauri::command]
async fn start_explorer_read(
    state: tauri::State<'_, AppState>,
    request: StartExplorerRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .start_explorer_read(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(structured_to_dto)
}

#[tauri::command]
async fn start_solana_read_batch(
    state: tauri::State<'_, AppState>,
    request: StartSolanaBatchRequest,
) -> Result<interface::SolanaBatchDto, ErrorDto> {
    let batch = state
        .engine
        .start_solana_batch(request)
        .await
        .map_err(structured_to_dto)?;
    interface::solana_batch_dto(&batch).map_err(structured_to_dto)
}
#[tauri::command]
async fn get_solana_read_batch(
    state: tauri::State<'_, AppState>,
    operation_id: i64,
) -> Result<interface::SolanaBatchDto, ErrorDto> {
    let batch = state
        .engine
        .get_solana_batch(OperationId(operation_id))
        .await
        .map_err(structured_to_dto)?;
    interface::solana_batch_dto(&batch).map_err(structured_to_dto)
}

#[tauri::command]
fn describe_evm_abi(
    request: engine::domain::evm_tools::DescribeAbiRequest,
) -> Result<engine::domain::evm_tools::AbiDescription, ErrorDto> {
    interface::describe_evm_abi(request).map_err(structured_to_dto)
}
#[tauri::command]
fn convert_evm_units(
    request: engine::domain::evm_tools::ConvertUnitsRequest,
) -> Result<engine::domain::evm_tools::EvmUnits, ErrorDto> {
    interface::convert_evm_units(request).map_err(structured_to_dto)
}

#[tauri::command]
fn describe_evm_codec_signature(
    request: engine::domain::evm_tools::DescribeCodecRequest,
) -> Result<engine::domain::evm_tools::AbiCodecSchema, ErrorDto> {
    interface::describe_evm_codec_signature(request).map_err(structured_to_dto)
}
#[tauri::command]
fn encode_evm_abi(
    request: engine::domain::evm_tools::EncodeAbiRequest,
) -> Result<engine::domain::evm_tools::AbiCodecResult, ErrorDto> {
    interface::encode_evm_abi(request).map_err(structured_to_dto)
}
#[tauri::command]
fn decode_evm_abi(
    request: engine::domain::evm_tools::DecodeAbiRequest,
) -> Result<engine::domain::evm_tools::AbiCodecResult, ErrorDto> {
    interface::decode_evm_abi(request).map_err(structured_to_dto)
}
