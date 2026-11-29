//! Pure console helpers are bounded, offline and do not record drafts.
use crate::domain::{error::StructuredError, rpc_console::*};
pub fn describe_dev_node_action(
    request: DevNodeAction,
) -> Result<RpcConsoleDescription, StructuredError> {
    crate::adapters::rpc_console_tools::dev_node_request(request)
}
pub fn inspect_rpc_json(
    request: InspectRpcJsonRequest,
) -> Result<RpcJsonPresentation, StructuredError> {
    crate::adapters::rpc_console_tools::inspect_json(request)
}
