//! Transaction diagnostics use the existing durable read Operation lifecycle.

use engine::domain::transaction_debug::StartTransactionDebugRequest;
use engine::interface::{self, ErrorDto, OperationDto};

use crate::{structured_to_dto, AppState};

#[tauri::command]
pub(crate) async fn start_transaction_debug(
    state: tauri::State<'_, AppState>,
    request: StartTransactionDebugRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .start_transaction_debug(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) async fn start_call_debug(
    state: tauri::State<'_, AppState>,
    request: engine::domain::transaction_debug::StartCallDebugRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .start_call_debug(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(structured_to_dto)
}
