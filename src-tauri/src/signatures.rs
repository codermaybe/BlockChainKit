//! Message-only signature commands; no raw sign_hash or network dispatcher.
use engine::domain::signatures::*;
use engine::interface::{self, ErrorDto, OperationDto};

#[tauri::command]
pub(crate) async fn inspect_signature_message(
    request: MessageIntent,
) -> Result<SignaturePreview, ErrorDto> {
    tauri::async_runtime::spawn_blocking(move || {
        engine::interface::signatures::inspect_signature_message(request)
    })
    .await
    .map_err(|_| {
        crate::structured_to_dto(engine::domain::error::invalid_request(
            "message inspection stopped",
        ))
    })?
    .map_err(crate::structured_to_dto)
}

#[tauri::command]
pub(crate) async fn recover_message_signer(
    request: RecoverSignatureRequest,
) -> Result<RecoveredSignature, ErrorDto> {
    tauri::async_runtime::spawn_blocking(move || {
        engine::interface::signatures::recover_message_signer(request)
    })
    .await
    .map_err(|_| {
        crate::structured_to_dto(engine::domain::error::invalid_request(
            "signature recovery stopped",
        ))
    })?
    .map_err(crate::structured_to_dto)
}

#[tauri::command]
pub(crate) async fn prepare_message_signature(
    state: tauri::State<'_, crate::AppState>,
    request: PrepareSignatureRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .prepare_message_signature(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(crate::structured_to_dto)
}

#[tauri::command]
pub(crate) async fn execute_message_signature(
    state: tauri::State<'_, crate::AppState>,
    request: ExecuteSignatureRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .execute_message_signature(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(crate::structured_to_dto)
}
