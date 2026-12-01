//! Bounded, read-only compiler-output access. No builds or configuration execution.
use std::time::Instant;

use crate::domain::{abi_directory::*, error::StructuredError};

/// Blocking implementations must check the deadline between bounded units of work.
/// The Engine retains its concurrency permit until the worker actually exits.
pub trait AbiFilesPort: Send + Sync {
    fn scan(
        &self,
        request: ScanAbiDirectoryRequest,
        deadline: Instant,
    ) -> Result<AbiDirectoryIndex, StructuredError>;
    fn read_directory_entry(
        &self,
        root: &str,
        entry: &AbiEntry,
        deadline: Instant,
    ) -> Result<AbiDocument, StructuredError>;
    fn read_artifact(
        &self,
        _root: &str,
        _entry: &AbiEntry,
        _deadline: Instant,
    ) -> Result<DirectoryArtifact, StructuredError> {
        Err(crate::domain::error::invalid_request("Compiler metadata is unavailable"))
    }
    fn verify_deployment(
        &self,
        _root: &str,
        _entry: &DirectoryDeployment,
        _deadline: Instant,
    ) -> Result<(), StructuredError> {
        Err(crate::domain::error::invalid_request(
            "Deployment discovery is unavailable",
        ))
    }
    fn read_file(
        &self,
        request: ReadAbiFileRequest,
        deadline: Instant,
    ) -> Result<AbiDocument, StructuredError>;
}
