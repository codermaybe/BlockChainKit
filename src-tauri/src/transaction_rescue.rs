use crate::{structured_to_dto, AppState};
use engine::{
    domain::transaction_rescue::StartTransactionRescueRequest,
    interface::{self, ErrorDto, OperationDto},
};
#[tauri::command]
pub(crate) async fn start_transaction_rescue(
    state: tauri::State<'_, AppState>,
    request: StartTransactionRescueRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .start_transaction_rescue(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(structured_to_dto)
}
