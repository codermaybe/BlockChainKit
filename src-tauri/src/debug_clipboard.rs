//! Clipboard is read only on an explicit command-palette gesture, never watched.
use engine::interface::ErrorDto;
use tauri_plugin_clipboard_manager::ClipboardExt;

#[tauri::command]
pub(crate) async fn read_debug_clipboard(app: tauri::AppHandle) -> Result<String, ErrorDto> {
    tauri::async_runtime::spawn_blocking(move || {
        let text = app.clipboard().read_text().map_err(|_| {
            crate::structured_to_dto(engine::domain::error::invalid_request(
                "Clipboard text is unavailable",
            ))
        })?;
        if text.len() > 131072 {
            return Err(crate::structured_to_dto(
                engine::domain::error::invalid_request("Clipboard text exceeds 128 KiB"),
            ));
        }
        Ok(text)
    })
    .await
    .map_err(|_| {
        crate::structured_to_dto(engine::domain::error::invalid_request(
            "Clipboard reader stopped",
        ))
    })?
}
