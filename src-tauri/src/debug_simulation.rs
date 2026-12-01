use engine::interface::debug_simulation::{
    DebugSimulationPage, PrepareDebugSimulationRequest, PreparedDebugSimulation,
    ReadDebugSimulationRequest,
};
use engine::interface::{self, ErrorDto};

#[tauri::command]
pub(crate) fn prepare_debug_simulation(
    request: PrepareDebugSimulationRequest,
) -> Result<PreparedDebugSimulation, ErrorDto> {
    interface::debug_simulation::prepare_debug_simulation(request).map_err(crate::structured_to_dto)
}

#[tauri::command]
pub(crate) async fn read_debug_simulation(
    state: tauri::State<'_, crate::AppState>,
    request: ReadDebugSimulationRequest,
) -> Result<DebugSimulationPage, ErrorDto> {
    state
        .engine
        .read_debug_simulation(request)
        .await
        .map_err(crate::structured_to_dto)
}
