//! Thin transport mapping for the current ABI directory.

use engine::domain::abi_directory::{
    AbiDirectoryScan, AbiDocument, ReadAbiFileRequest, ReadDirectoryAbiRequest,
    ScanAbiDirectoryRequest,
};
use engine::interface::ErrorDto;

use crate::{structured_to_dto, AppState};

#[tauri::command]
pub(crate) async fn scan_abi_directory(
    state: tauri::State<'_, AppState>,
    request: ScanAbiDirectoryRequest,
) -> Result<AbiDirectoryScan, ErrorDto> {
    state
        .engine
        .scan_abi_directory(request)
        .await
        .map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) async fn read_directory_abi(
    state: tauri::State<'_, AppState>,
    request: ReadDirectoryAbiRequest,
) -> Result<AbiDocument, ErrorDto> {
    state
        .engine
        .read_directory_abi(request)
        .await
        .map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) async fn read_abi_file(
    state: tauri::State<'_, AppState>,
    request: ReadAbiFileRequest,
) -> Result<AbiDocument, ErrorDto> {
    state
        .engine
        .read_abi_file(request)
        .await
        .map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) async fn read_directory_deployment(
    state: tauri::State<'_, AppState>,
    request: engine::domain::abi_directory::ReadDirectoryDeploymentRequest,
) -> Result<engine::domain::abi_directory::DirectoryDeployment, ErrorDto> {
    state
        .engine
        .read_directory_deployment(request)
        .await
        .map_err(structured_to_dto)
}
