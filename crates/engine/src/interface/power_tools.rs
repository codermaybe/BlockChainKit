//! Offline, bounded local tools. Secret inputs/results never enter Operation records.
use crate::domain::error::StructuredError;
pub use crate::domain::power_tools::*;

pub fn power_tool(request: PowerToolRequest) -> Result<PowerToolResult, StructuredError> {
    crate::adapters::power_tools::run(request)
}
pub fn signature_components(
    request: SignatureComponentsRequest,
) -> Result<SignatureComponents, StructuredError> {
    crate::adapters::power_tools::signature_components(request)
}
pub fn derive_ephemeral_accounts(
    request: DeriveAccountsRequest,
) -> Result<DerivedAccounts, StructuredError> {
    crate::adapters::power_tools::derive_accounts(request)
}
