//! Thin offline-tool IPC adapter. CPU work never blocks the WebView thread.
use engine::interface::{ErrorDto, power_tools::*};

#[tauri::command]
pub(crate) async fn power_tool(request: PowerToolRequest) -> Result<PowerToolResult, ErrorDto> {
    tauri::async_runtime::spawn_blocking(move || {
        engine::interface::power_tools::power_tool(request)
    })
    .await
    .map_err(|_| {
        crate::structured_to_dto(engine::domain::error::invalid_request(
            "local computation stopped",
        ))
    })?
    .map_err(crate::structured_to_dto)
}
#[tauri::command]
pub(crate) async fn signature_components(
    request: SignatureComponentsRequest,
) -> Result<SignatureComponents, ErrorDto> {
    tauri::async_runtime::spawn_blocking(move || {
        engine::interface::power_tools::signature_components(request)
    })
    .await
    .map_err(|_| {
        crate::structured_to_dto(engine::domain::error::invalid_request(
            "signature inspection stopped",
        ))
    })?
    .map_err(crate::structured_to_dto)
}
#[tauri::command]
pub(crate) async fn derive_ephemeral_accounts(
    request: DeriveAccountsRequest,
) -> Result<DerivedAccounts, ErrorDto> {
    tauri::async_runtime::spawn_blocking(move || {
        engine::interface::power_tools::derive_ephemeral_accounts(request)
    })
    .await
    .map_err(|_| {
        crate::structured_to_dto(engine::domain::error::invalid_request(
            "ephemeral derivation stopped",
        ))
    })?
    .map_err(crate::structured_to_dto)
}
#[tauri::command]
pub(crate) async fn vanity_start(
    state: tauri::State<'_, crate::AppState>,
    request: VanityRequest,
) -> Result<VanityStarted, ErrorDto> {
    state
        .engine
        .start_vanity(request)
        .await
        .map_err(crate::structured_to_dto)
}
#[tauri::command]
pub(crate) fn vanity_poll(
    state: tauri::State<'_, crate::AppState>,
    job_id: String,
) -> Result<VanityProgress, ErrorDto> {
    state
        .engine
        .poll_vanity(&job_id)
        .map_err(crate::structured_to_dto)
}
#[tauri::command]
pub(crate) async fn vanity_cancel(
    state: tauri::State<'_, crate::AppState>,
    job_id: String,
) -> Result<VanityProgress, ErrorDto> {
    state
        .engine
        .cancel_vanity(&job_id)
        .await
        .map_err(crate::structured_to_dto)
}
