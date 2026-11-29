use crate::{structured_to_dto, AppState};
use engine::{
    domain::address_book::{AddressLabel, DeleteAddressLabelRequest},
    interface::ErrorDto,
};
#[tauri::command]
pub(crate) async fn address_labels(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<AddressLabel>, ErrorDto> {
    state
        .engine
        .address_labels()
        .await
        .map_err(structured_to_dto)
}
#[tauri::command]
pub(crate) async fn save_address_label(
    state: tauri::State<'_, AppState>,
    request: AddressLabel,
) -> Result<AddressLabel, ErrorDto> {
    state
        .engine
        .save_address_label(request)
        .await
        .map_err(structured_to_dto)
}
#[tauri::command]
pub(crate) async fn delete_address_label(
    state: tauri::State<'_, AppState>,
    request: DeleteAddressLabelRequest,
) -> Result<(), ErrorDto> {
    state
        .engine
        .delete_address_label(request)
        .await
        .map_err(structured_to_dto)
}
