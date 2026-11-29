use engine::domain::scratchpad::{
    DeploymentAddressRequest, DeploymentAddressResult, RawTransactionRequest, RawTransactionResult,
    StorageSlotRequest, StorageSlotResult,
};
use engine::domain::scratchpad::{ScratchpadRequest, ScratchpadResult};
use engine::interface::ErrorDto;

#[tauri::command]
pub(crate) fn calculate_storage_slot(
    request: StorageSlotRequest,
) -> Result<StorageSlotResult, ErrorDto> {
    engine::interface::calculate_storage_slot(request).map_err(crate::structured_to_dto)
}

#[tauri::command]
pub(crate) fn decode_raw_transaction(
    request: RawTransactionRequest,
) -> Result<RawTransactionResult, ErrorDto> {
    engine::interface::decode_raw_transaction(request).map_err(crate::structured_to_dto)
}

#[tauri::command]
pub(crate) fn predict_deployment_address(
    request: DeploymentAddressRequest,
) -> Result<DeploymentAddressResult, ErrorDto> {
    engine::interface::predict_deployment_address(request).map_err(crate::structured_to_dto)
}

#[tauri::command]
pub(crate) fn run_scratchpad(request: ScratchpadRequest) -> Result<ScratchpadResult, ErrorDto> {
    engine::interface::run_scratchpad(request).map_err(crate::structured_to_dto)
}

#[tauri::command]
pub(crate) async fn read_draft_text(path: String) -> Result<String, ErrorDto> {
    tauri::async_runtime::spawn_blocking(move || engine::interface::read_draft_text(&path))
        .await
        .map_err(|_| {
            crate::structured_to_dto(engine::domain::error::invalid_request(
                "file reader stopped",
            ))
        })?
        .map_err(crate::structured_to_dto)
}
