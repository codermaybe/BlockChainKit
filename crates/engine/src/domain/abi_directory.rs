//! A bounded, temporary directory snapshot. Compiler output remains user-owned.
use serde::{Deserialize, Serialize};

pub const MAX_DIRECTORY_ENTRIES: usize = 2048;
pub const MAX_ABI_BYTES: usize = 256 * 1024;
pub const MAX_DIRECTORY_INDEX_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScanAbiDirectoryRequest {
    pub root: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbiSkipped {
    pub non_abi: u32,
    pub invalid: u32,
    pub oversized: u32,
    pub symlinks: u32,
    pub ignored: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbiEntry {
    pub relative_path: String,
    pub contract_name: String,
    pub source_name: Option<String>,
    pub abi_digest: String,
    pub file_digest: String,
    pub function_count: u32,
    pub event_count: u32,
}

/// Filesystem result before the Engine assigns a current-snapshot identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AbiDirectoryIndex {
    pub root: String,
    pub revision: String,
    pub entries: Vec<AbiEntry>,
    pub skipped: AbiSkipped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbiDirectoryScan {
    pub scan_id: String,
    pub root: String,
    pub revision: String,
    pub entries: Vec<AbiEntry>,
    pub skipped: AbiSkipped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadDirectoryAbiRequest {
    pub scan_id: String,
    pub relative_path: String,
    pub expected_file_digest: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadAbiFileRequest {
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbiSource {
    pub root: String,
    pub relative_path: String,
    pub contract_name: String,
    pub source_name: Option<String>,
    pub file_digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbiDocument {
    pub abi: String,
    pub abi_digest: String,
    pub source: Option<AbiSource>,
}
