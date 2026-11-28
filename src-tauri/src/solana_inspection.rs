use crate::{structured_to_dto, AppState};
use engine::{
    domain::solana_inspection::StartSolanaInspectionRequest,
    interface::{self, ErrorDto, OperationDto},
};
#[tauri::command]
pub(crate) async fn start_solana_inspection(
    state: tauri::State<'_, AppState>,
    request: StartSolanaInspectionRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .start_solana_inspection(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(structured_to_dto)
}
