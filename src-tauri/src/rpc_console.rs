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
