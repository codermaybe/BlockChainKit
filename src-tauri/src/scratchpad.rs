use engine::domain::scratchpad::{ScratchpadRequest, ScratchpadResult};
use engine::interface::ErrorDto;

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
