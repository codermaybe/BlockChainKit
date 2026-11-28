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
