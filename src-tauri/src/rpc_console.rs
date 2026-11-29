//! Thin transport for the independent Native RPC Console capability.
use crate::{structured_to_dto, AppState};
use engine::domain::rpc_console::{
    DescribeRpcConsoleRequest, RpcConsoleDescription, StartRpcConsoleRequest,
};
use engine::interface::{self, ErrorDto, OperationDto};

#[tauri::command]
pub(crate) fn describe_rpc_console(
    request: DescribeRpcConsoleRequest,
) -> Result<RpcConsoleDescription, ErrorDto> {
    engine::domain::rpc_console::describe(request).map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) async fn start_rpc_console(
    state: tauri::State<'_, AppState>,
    request: StartRpcConsoleRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .start_rpc_console(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) fn describe_dev_node_action(
    request: engine::domain::rpc_console::DevNodeAction,
) -> Result<RpcConsoleDescription, ErrorDto> {
    interface::rpc_console::describe_dev_node_action(request).map_err(structured_to_dto)
}
#[tauri::command]
pub(crate) fn inspect_rpc_json(
    request: engine::domain::rpc_console::InspectRpcJsonRequest,
) -> Result<engine::domain::rpc_console::RpcJsonPresentation, ErrorDto> {
    interface::rpc_console::inspect_rpc_json(request).map_err(structured_to_dto)
}
#[tauri::command]
pub(crate) async fn start_dev_node_action(
    state: tauri::State<'_, AppState>,
    request: engine::domain::rpc_console::StartDevNodeRequest,
) -> Result<OperationDto, ErrorDto> {
    state
        .engine
        .start_dev_node_action(request)
        .await
        .map(|record| interface::operation_dto(&record))
        .map_err(structured_to_dto)
}
#[tauri::command]
pub(crate) async fn recent_rpc_console(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<OperationDto>, ErrorDto> {
    state
        .engine
        .recent_rpc_console()
        .await
        .map(|records| records.iter().map(interface::operation_dto).collect())
        .map_err(structured_to_dto)
}
