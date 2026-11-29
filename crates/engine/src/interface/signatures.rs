//! Typed local message inspection and EOA recovery boundary.
use crate::domain::{error::StructuredError, signatures::*};
pub fn inspect_signature_message(
    request: MessageIntent,
) -> Result<SignaturePreview, StructuredError> {
    crate::adapters::signatures::inspect(request)
}
pub fn recover_message_signer(
    request: RecoverSignatureRequest,
) -> Result<RecoveredSignature, StructuredError> {
    crate::adapters::signatures::recover(request)
}
