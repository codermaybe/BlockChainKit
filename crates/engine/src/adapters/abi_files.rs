//! Reads existing compiler JSON only. Project files and configuration are never executed.
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::domain::abi_directory::*;
use crate::domain::error::{ErrorCode, StructuredError, invalid_request};
use crate::domain::plan::{Address, digest_hex, normalize_network};
mod deployments;
use crate::ports::abi_files::AbiFilesPort;

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SCAN_BYTES: u64 = 256 * 1024 * 1024;
const MAX_VISITED: usize = 8192;
const MAX_DEPTH: usize = 8;

#[derive(Default)]
pub struct LocalAbiFiles;

fn fail(kind: &str, message: &str) -> StructuredError {
    invalid_request(message).with_detail(json!({"kind":kind}))
}

fn deadline_check(deadline: Instant) -> Result<(), StructuredError> {
    if Instant::now() >= deadline {
        return Err(StructuredError::new(
            ErrorCode::RequestTimeout,
            "ABI file work exceeded its time budget",
        ));
    }
    Ok(())
}

fn text(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

fn path_text(path: &Path) -> Result<String, StructuredError> {
    path.to_str()
        .filter(|value| text(value, 4096))
        .map(str::to_owned)
        .ok_or_else(|| {
            fail(
                "path",
                "ABI paths must be bounded Unicode paths without control characters",
            )
        })
}

fn relative(path: &str) -> Result<PathBuf, StructuredError> {
    if !text(path, 4096) || path.contains('\\') {
        return Err(fail(
            "path",
            "Artifact paths must use bounded relative paths",
        ));
    }
    let path = Path::new(path);
    if path
        .components()
        .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(fail(
            "path",
            "ABI paths must remain inside the selected directory",
        ));
    }
    Ok(path.into())
}

fn root_path(root: &str) -> Result<PathBuf, StructuredError> {
    if !text(root, 4096) || !Path::new(root).is_absolute() {
        return Err(fail("path", "Select an absolute ABI directory"));
    }
    let canonical =
        fs::canonicalize(root).map_err(|_| fail("io", "Cannot open the selected ABI directory"))?;
    if !canonical.is_dir() {
        return Err(fail("path", "The selected ABI root is not a directory"));
    }
    path_text(&canonical)?;
    Ok(canonical)
}

fn excluded(name: &str) -> bool {
    matches!(
        name,
        "build-info" | "cache" | "node_modules" | ".git" | ".svn"
    )
}

// Reject every symlink component before opening, then verify the canonical scope
// again after opening. Non-regular files are never treated as compiler output.
fn checked_path(root: &Path, path: &Path) -> Result<PathBuf, StructuredError> {
    let mut current = root.to_path_buf();
    for component in path.components() {
        let Component::Normal(part) = component else {
            if component == Component::CurDir {
                continue;
            }
            return Err(fail("path", "ABI path leaves the selected directory"));
        };
        current.push(part);
        let metadata = fs::symlink_metadata(&current)
            .map_err(|_| fail("io", "An ABI source is unavailable"))?;
        if metadata.file_type().is_symlink() {
            return Err(fail(
                "symlink",
                "Symbolic links are not read as ABI sources",
            ));
        }
    }
    let canonical =
        fs::canonicalize(&current).map_err(|_| fail("io", "An ABI source is unavailable"))?;
    if !canonical.starts_with(root) {
        return Err(fail("path", "ABI path leaves the selected directory"));
    }
    Ok(canonical)
}

fn read_bytes(root: &Path, path: &Path, deadline: Instant) -> Result<Vec<u8>, StructuredError> {
    deadline_check(deadline)?;
    let canonical = checked_path(root, path)?;
    let before =
        fs::metadata(&canonical).map_err(|_| fail("io", "Cannot inspect the ABI source"))?;
    if !before.is_file() {
        return Err(fail("path", "ABI source must be a regular file"));
    }
    if before.len() > MAX_FILE_BYTES {
        return Err(fail(
            "oversized",
            "Compiler JSON exceeds the 8 MiB file limit",
        ));
    }
    let file = File::open(&canonical).map_err(|_| fail("io", "Cannot read the ABI source"))?;
    let opened = file
        .metadata()
        .map_err(|_| fail("io", "Cannot inspect the opened ABI source"))?;
    if !opened.is_file() || checked_path(root, path)? != canonical {
        return Err(fail(
            "stale",
            "ABI source changed while opening it; scan the directory again",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if before.dev() != opened.dev() || before.ino() != opened.ino() {
            return Err(fail(
                "stale",
                "ABI source changed while opening it; scan the directory again",
            ));
        }
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| fail("io", "Cannot read the ABI source"))?;
    deadline_check(deadline)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(fail(
            "oversized",
            "Compiler JSON exceeds the 8 MiB file limit",
        ));
    }
    if checked_path(root, path)? != canonical {
        return Err(fail(
            "stale",
            "ABI source changed during reading; scan the directory again",
        ));
    }
    Ok(bytes)
}

fn normalize_abi(
    value: &Value,
) -> Result<(String, String, u32, u32, Vec<AbiSelector>), StructuredError> {
    if !value.is_array() {
        return Err(fail("invalid_abi", "ABI must be a JSON array"));
    }
    let abi =
        serde_json::to_string(value).map_err(|_| fail("invalid_abi", "Cannot encode ABI JSON"))?;
    if abi.len() > MAX_ABI_BYTES {
        return Err(fail("oversized", "ABI exceeds 256 KiB"));
    }
    let description = super::evm_abi::describe_abi(&abi)
        .map_err(|error| error.with_detail(json!({"kind":"invalid_abi"})))?;
    let digest = digest_hex(&abi);
    Ok((
        abi,
        digest,
        description.functions.len() as u32,
        description.events.len() as u32,
        description
            .functions
            .iter()
            .map(|function| AbiSelector {
                selector: function.selector.clone(),
                signature: function.signature.clone(),
            })
            .collect(),
    ))
}

fn parse_file(
    root: &Path,
    relative_path: &str,
    bytes: &[u8],
) -> Result<(AbiDocument, AbiEntry), StructuredError> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| fail("invalid_json", "Compiler output is not valid JSON"))?;
    let abi_value = if value.is_array() {
        &value
    } else {
        value
            .get("abi")
            .ok_or_else(|| fail("non_abi", "JSON does not contain an ABI"))?
    };
    let (abi, abi_digest, function_count, event_count, selectors) = normalize_abi(abi_value)?;
    let fallback = Path::new(relative_path)
        .file_stem()
        .and_then(|part| part.to_str())
        .unwrap_or("Contract");
    let contract_name = value
        .get("contractName")
        .and_then(Value::as_str)
        .unwrap_or(fallback)
        .to_owned();
    let source_name = value
        .get("sourceName")
        .and_then(Value::as_str)
        .or_else(|| {
            value
                .pointer("/metadata/settings/compilationTarget")
                .and_then(Value::as_object)
                .filter(|targets| targets.len() == 1)
                .and_then(|targets| targets.keys().next().map(String::as_str))
        })
        .map(str::to_owned);
    if !text(&contract_name, 256) || source_name.as_ref().is_some_and(|name| !text(name, 1024)) {
        return Err(fail(
            "metadata",
            "Compiler source metadata exceeds its limits",
        ));
    }
    let file_digest = hex::encode(Sha256::digest(bytes));
    let entry = AbiEntry {
        relative_path: relative_path.into(),
        contract_name: contract_name.clone(),
        source_name: source_name.clone(),
        abi_digest: abi_digest.clone(),
        file_digest: file_digest.clone(),
        function_count,
        event_count,
        selectors,
    };
    let source = AbiSource {
        root: path_text(root)?,
        relative_path: relative_path.into(),
        contract_name,
        source_name,
        file_digest,
    };
    Ok((
        AbiDocument {
            abi,
            abi_digest,
            source: Some(source),
        },
        entry,
    ))
}

impl AbiFilesPort for LocalAbiFiles {
    fn scan(
        &self,
        request: ScanAbiDirectoryRequest,
        deadline: Instant,
    ) -> Result<AbiDirectoryIndex, StructuredError> {
        deadline_check(deadline)?;
        let root = root_path(&request.root)?;
        let mut queue = VecDeque::from([(PathBuf::new(), 0)]);
        let mut entries = Vec::new();
        let mut deployments = Vec::new();
        let mut skipped = AbiSkipped::default();
        let mut visited = 0;
        let mut total_bytes = 0u64;
        while let Some((directory, depth)) = queue.pop_front() {
            deadline_check(deadline)?;
            let directory_path = checked_path(&root, &directory)?;
            for item in fs::read_dir(directory_path)
                .map_err(|_| fail("io", "Cannot enumerate the artifact directory"))?
            {
                deadline_check(deadline)?;
                visited += 1;
                if visited > MAX_VISITED {
                    return Err(fail(
                        "capacity",
                        "ABI scan exceeds 8192 filesystem entries; choose a narrower directory",
                    ));
                }
                let item = item.map_err(|_| fail("io", "Cannot enumerate an artifact entry"))?;
                let Some(name) = item.file_name().to_str().map(str::to_owned) else {
                    skipped.invalid += 1;
                    continue;
                };
                if excluded(&name) {
                    skipped.ignored += 1;
                    continue;
                }
                let kind = item
                    .file_type()
                    .map_err(|_| fail("io", "Cannot inspect an artifact entry"))?;
                if kind.is_symlink() {
                    skipped.symlinks += 1;
                    continue;
                }
                let path = directory.join(&name);
                if kind.is_dir() {
                    if depth >= MAX_DEPTH {
                        return Err(fail(
                            "capacity",
                            "ABI scan exceeds 8 directory levels; choose a narrower directory",
                        ));
                    }
                    queue.push_back((path, depth + 1));
                    continue;
                }
                if !kind.is_file()
                    || path.extension().and_then(|value| value.to_str()) != Some("json")
                {
                    skipped.ignored += 1;
                    continue;
                }
                let relative_path = path_text(&path)?
                    .replace('\\', "/")
                    .trim_start_matches("./")
                    .to_owned();
                let size = item
                    .metadata()
                    .map_err(|_| fail("io", "Cannot inspect compiler JSON"))?
                    .len();
                if size > MAX_FILE_BYTES {
                    skipped.oversized += 1;
                    continue;
                }
                if total_bytes.saturating_add(size) > MAX_SCAN_BYTES {
                    return Err(fail(
                        "capacity",
                        "ABI scan exceeds 256 MiB; choose a narrower directory",
                    ));
                }
                let parsed = read_bytes(&root, &path, deadline).and_then(|bytes| {
                    total_bytes = total_bytes.saturating_add(bytes.len() as u64);
                    if total_bytes > MAX_SCAN_BYTES {
                        return Err(fail("capacity", "ABI scan exceeds 256 MiB"));
                    }
                    deployments::discover(&relative_path, &bytes, &mut deployments)?;
                    parse_file(&root, &relative_path, &bytes)
                });
                match parsed {
                    Ok((_, entry)) => {
                        if entries.len() >= MAX_DIRECTORY_ENTRIES {
                            return Err(fail(
                                "capacity",
                                "Directory contains more than 2048 ABIs; choose a narrower directory",
                            ));
                        }
                        entries.push(entry);
                    }
                    Err(error) => match error.detail.get("kind").and_then(Value::as_str) {
                        Some("non_abi") => skipped.non_abi += 1,
                        Some("oversized") => skipped.oversized += 1,
                        Some("symlink") => skipped.symlinks += 1,
                        Some("io" | "stale" | "path" | "capacity") => return Err(error),
                        _ if error.code == ErrorCode::RequestTimeout => return Err(error),
                        _ => skipped.invalid += 1,
                    },
                }
            }
        }
        deadline_check(deadline)?;
        if entries.is_empty() {
            return Err(
                invalid_request("No valid ABI files were found in the selected directory")
                    .with_detail(json!({"kind":"no_abi_files","skipped":skipped})),
            );
        }
        entries.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
        deployments::bind_abis(&mut deployments, &entries);
        let revision = digest_hex(&json!([entries, skipped, deployments]).to_string());
        let directory = AbiDirectoryIndex {
            root: path_text(&root)?,
            revision,
            entries,
            skipped,
            deployments,
        };
        if serde_json::to_vec(&directory)
            .map_err(|_| fail("invalid", "Cannot encode directory index"))?
            .len()
            > MAX_DIRECTORY_INDEX_BYTES
        {
            return Err(fail(
                "capacity",
                "Directory index exceeds 2 MiB; choose a narrower directory",
            ));
        }
        Ok(directory)
    }

    fn read_directory_entry(
        &self,
        directory_root: &str,
        entry: &AbiEntry,
        deadline: Instant,
    ) -> Result<AbiDocument, StructuredError> {
        let root = root_path(directory_root)?;
        if root != Path::new(directory_root) {
            return Err(fail(
                "stale",
                "ABI directory changed since discovery; select its current location explicitly",
            ));
        }
        let path = relative(&entry.relative_path)?;
        let bytes = read_bytes(&root, &path, deadline)?;
        if hex::encode(Sha256::digest(&bytes)) != entry.file_digest {
            return Err(fail(
                "stale",
                "ABI file changed since discovery; scan the directory again",
            ));
        }
        let (document, current) = parse_file(&root, &entry.relative_path, &bytes)?;
        if current != *entry {
            return Err(fail(
                "stale",
                "Compiler output changed since discovery; scan the directory before selecting it",
            ));
        }
        Ok(document)
    }

    fn read_artifact(
        &self,
        directory_root: &str,
        entry: &AbiEntry,
        deadline: Instant,
    ) -> Result<DirectoryArtifact, StructuredError> {
        let root = root_path(directory_root)?;
        if root != Path::new(directory_root) {
            return Err(fail("stale", "Artifact directory changed; scan again"));
        }
        let bytes = read_bytes(&root, &relative(&entry.relative_path)?, deadline)?;
        if hex::encode(Sha256::digest(&bytes)) != entry.file_digest {
            return Err(fail("stale", "Artifact changed; scan and select again"));
        }
        let (document, current) = parse_file(&root, &entry.relative_path, &bytes)?;
        if current != *entry {
            return Err(fail("stale", "Artifact metadata changed; scan again"));
        }
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|_| fail("invalid_json", "Invalid compiler artifact JSON"))?;
        let runtime = value.get("deployedBytecode")
            .or_else(|| value.pointer("/evm/deployedBytecode"));
        let result = DirectoryArtifact {
            source: document.source.ok_or_else(|| fail("metadata", "Missing artifact provenance"))?,
            storage_layout: value.get("storageLayout").cloned(),
            deployed_bytecode: runtime.cloned(),
            immutable_references: runtime.and_then(|v| v.get("immutableReferences"))
                .or_else(|| value.get("immutableReferences")).cloned(),
            link_references: runtime.and_then(|v| v.get("linkReferences"))
                .or_else(|| value.get("deployedLinkReferences")).cloned(),
        };
        if serde_json::to_vec(&result).map_or(usize::MAX, |v| v.len()) > 2 * 1024 * 1024 {
            return Err(fail("oversized", "Selected compiler metadata exceeds 2 MiB"));
        }
        Ok(result)
    }

    fn verify_deployment(
        &self,
        directory_root: &str,
        entry: &DirectoryDeployment,
        deadline: Instant,
    ) -> Result<(), StructuredError> {
        let root = root_path(directory_root)?;
        if root != Path::new(directory_root) {
            return Err(fail("stale", "Deployment directory changed; scan again"));
        }
        let bytes = read_bytes(&root, &relative(&entry.relative_path)?, deadline)?;
        if hex::encode(Sha256::digest(&bytes)) != entry.file_digest {
            return Err(fail("stale", "Deployment record changed; scan again"));
        }
        let mut discovered = Vec::new();
        deployments::discover(&entry.relative_path, &bytes, &mut discovered)?;
        if !discovered.iter().any(|item| {
            item.address == entry.address
                && item.chain_id == entry.chain_id
                && item.contract_name == entry.contract_name
        }) {
            return Err(fail(
                "stale",
                "Deployment record no longer contains this selection",
            ));
        }
        Ok(())
    }

    fn read_file(
        &self,
        request: ReadAbiFileRequest,
        deadline: Instant,
    ) -> Result<AbiDocument, StructuredError> {
        let path = Path::new(&request.path);
        if !text(&request.path, 4096) || !path.is_absolute() {
            return Err(fail("path", "Choose an absolute ABI JSON file path"));
        }
        let parent = path
            .parent()
            .ok_or_else(|| fail("path", "ABI file needs a parent directory"))?;
        let root = root_path(&path_text(parent)?)?;
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .ok_or_else(|| fail("path", "ABI file needs a Unicode name"))?;
        let bytes = read_bytes(&root, &relative(name)?, deadline)?;
        parse_file(&root, name, &bytes).map(|(document, _)| document)
    }
}
