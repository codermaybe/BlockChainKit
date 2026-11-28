//! Bounded inspection of durable evidence. No operation is started or replayed.

use super::{Engine, storage_error};
use crate::domain::error::{ErrorCode, StructuredError, invalid_request};
use crate::domain::operation::{ArtifactRef, OperationId};
use serde_json::json;
use std::time::Duration;

const MAX_PAGE_BYTES: u32 = 32 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactEncoding {
    Utf8,
    Hex,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactPage {
    pub operation_id: OperationId,
    pub artifact: ArtifactRef,
    /// Offsets and limits refer to source bytes, including for hex output.
    pub offset: u64,
    pub next_offset: Option<u64>,
    pub encoding: ArtifactEncoding,
    pub content: String,
}

impl Engine {
    /// Inspect one page of a managed artifact owned by an existing Operation.
    /// Every page verifies the complete stored file before returning content.
    /// UTF-8 pages end at a character boundary; binary pages use lowercase hex.
    /// Limits are source bytes (4..=32768), so hex content can be twice as long.
    /// A full reader returns a capacity error rather than queuing more work.
    /// A request times out after 10 seconds; an unfinished filesystem read keeps
    /// its capacity slot, since timing out cannot cancel blocking file I/O.
    pub async fn artifact_page(
        &self,
        operation: OperationId,
        artifact_id: i64,
        offset: u64,
        limit: u32,
    ) -> Result<ArtifactPage, StructuredError> {
        if operation.0 <= 0 || artifact_id <= 0 || !(4..=MAX_PAGE_BYTES).contains(&limit) {
            return Err(invalid_request(
                "artifact reads require positive ids and a page limit of 4..=32768 source bytes",
            ));
        }
        let permit = self
            .inner
            .artifact_read_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| {
                StructuredError::new(
                    ErrorCode::Unsupported,
                    "artifact read capacity has been reached",
                )
                .with_detail(json!({ "kind": "capacity" }))
            })?;
        let store = self.inner.store.clone();
        // A caller disappearing must not release capacity while its blocking
        // filesystem worker is still reading and hashing up to 16 MiB.
        let reader = tokio::spawn(async move {
            let _permit = permit;
            if store
                .get_record(operation)
                .await
                .map_err(storage_error)?
                .is_none()
            {
                return Err(StructuredError::new(
                    ErrorCode::UnknownOperation,
                    "artifact operation does not exist",
                ));
            }
            let (artifact, bytes) = store
                .read_owned_artifact(operation, artifact_id)
                .await
                .map_err(storage_error)?
                .ok_or_else(|| {
                    invalid_request("artifact does not exist in the requested operation")
                })?;
            page_from_verified_bytes(operation, artifact, bytes, offset, limit)
        });
        tokio::time::timeout(READ_TIMEOUT, reader)
            .await
            .map_err(|_| {
                StructuredError::new(ErrorCode::RequestTimeout, "artifact read timed out")
                    .with_detail(
                        json!({ "stage": "artifact_read", "after_ms": READ_TIMEOUT.as_millis() }),
                    )
            })?
            .map_err(|_| {
                StructuredError::new(ErrorCode::Storage, "artifact reader stopped unexpectedly")
            })?
    }
}

fn page_from_verified_bytes(
    operation_id: OperationId,
    artifact: ArtifactRef,
    bytes: Vec<u8>,
    offset: u64,
    limit: u32,
) -> Result<ArtifactPage, StructuredError> {
    if offset > bytes.len() as u64 {
        return Err(invalid_request(
            "artifact offset is past the end of the file",
        ));
    }
    let start = offset as usize;
    let mut end = (start + limit as usize).min(bytes.len());
    let (encoding, content) = match std::str::from_utf8(&bytes) {
        Ok(text) => {
            if !text.is_char_boundary(start) {
                return Err(invalid_request(
                    "artifact offset is not a UTF-8 character boundary",
                ));
            }
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            (ArtifactEncoding::Utf8, text[start..end].to_owned())
        }
        Err(_) => (ArtifactEncoding::Hex, hex::encode(&bytes[start..end])),
    };
    Ok(ArtifactPage {
        operation_id,
        artifact,
        offset,
        next_offset: (end < bytes.len()).then_some(end as u64),
        encoding,
        content,
    })
}
