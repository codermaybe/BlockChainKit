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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selectors: Vec<AbiSelector>,
}

/// Filesystem result before the Engine assigns a current-snapshot identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AbiDirectoryIndex {
    pub root: String,
    pub revision: String,
    pub entries: Vec<AbiEntry>,
    pub skipped: AbiSkipped,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deployments: Vec<DirectoryDeployment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbiDirectoryScan {
    pub scan_id: String,
    pub root: String,
    pub revision: String,
    pub entries: Vec<AbiEntry>,
    pub skipped: AbiSkipped,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deployments: Vec<DirectoryDeployment>,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryDeployment {
    pub relative_path: String,
    pub file_digest: String,
    pub contract_name: String,
    pub address: String,
    pub chain_id: String,
    pub transaction_hash: Option<String>,
    pub abi_paths: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadDirectoryDeploymentRequest {
    pub scan_id: String,
    pub relative_path: String,
    pub expected_file_digest: String,
    pub address: String,
    pub expected_network: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbiSelector {
    pub selector: String,
    pub signature: String,
}

/// Compiler metadata is read only after the same snapshot/digest checks as ABI selection.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DirectoryArtifact {
    pub source: AbiSource,
    pub storage_layout: Option<serde_json::Value>,
    pub deployed_bytecode: Option<serde_json::Value>,
    pub immutable_references: Option<serde_json::Value>,
    pub link_references: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchRuntimeRequest {
    pub code: String,
    pub candidates: Vec<ReadDirectoryAbiRequest>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RuntimeMatch {
    pub source: AbiSource,
    pub confidence: String,
    pub masked_bytes: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct RuntimeMatches {
    pub matches: Vec<RuntimeMatch>,
    pub ambiguous: bool,
    pub warnings: Vec<String>,
}
