pub use crate::domain::local_tools::{
    Base64Content, Base64DecodeRequest, Base64DecodeResult as Base64DecodeDto,
};

/// Decode at most 96 KiB of standard Base64 into at most 64 KiB of bytes.
/// ASCII whitespace is ignored; padding and trailing bits must be canonical.
/// Empty input is valid. This local computation performs no I/O or recording.
pub fn decode_base64(
    request: Base64DecodeRequest,
) -> Result<Base64DecodeDto, crate::domain::error::StructuredError> {
    crate::adapters::local_base64::decode(request)
}

pub fn run_scratchpad(
    request: crate::domain::scratchpad::ScratchpadRequest,
) -> Result<crate::domain::scratchpad::ScratchpadResult, crate::domain::error::StructuredError> {
    crate::adapters::scratchpad::run(request)
}

pub fn read_draft_text(path: &str) -> Result<String, crate::domain::error::StructuredError> {
    crate::adapters::draft_text::read(path)
}

pub fn calculate_storage_slot(
    request: crate::domain::scratchpad::StorageSlotRequest,
) -> Result<crate::domain::scratchpad::StorageSlotResult, crate::domain::error::StructuredError> {
    crate::adapters::scratchpad::calculate_storage_slot(request)
}

pub fn decode_raw_transaction(
    request: crate::domain::scratchpad::RawTransactionRequest,
) -> Result<crate::domain::scratchpad::RawTransactionResult, crate::domain::error::StructuredError>
{
    crate::adapters::scratchpad::decode_raw_transaction(request)
}

pub fn predict_deployment_address(
    request: crate::domain::scratchpad::DeploymentAddressRequest,
) -> Result<crate::domain::scratchpad::DeploymentAddressResult, crate::domain::error::StructuredError>
{
    crate::adapters::scratchpad::predict_deployment_address(request)
}
