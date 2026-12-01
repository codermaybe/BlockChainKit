use crate::{structured_to_dto, AppState};
use engine::{
    domain::contract_target::{ContractTarget, SaveContractTarget, TargetContext},
    interface::ErrorDto,
};
#[tauri::command]
pub(crate) async fn contract_targets(
    state: tauri::State<'_, AppState>,
    request: TargetContext,
) -> Result<Vec<ContractTarget>, ErrorDto> {
    state
        .engine
        .contract_targets(request)
        .await
        .map_err(structured_to_dto)
}
#[tauri::command]
pub(crate) async fn save_contract_target(
    state: tauri::State<'_, AppState>,
    request: SaveContractTarget,
) -> Result<ContractTarget, ErrorDto> {
    state
        .engine
        .save_contract_target(request)
        .await
        .map_err(structured_to_dto)
}
#[tauri::command]
pub(crate) async fn delete_contract_target(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<(), ErrorDto> {
    state
        .engine
        .delete_contract_target(id)
        .await
        .map_err(structured_to_dto)
}
