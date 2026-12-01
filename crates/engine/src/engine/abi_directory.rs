//! Temporary directory discovery. Filesystem workers cannot publish snapshots.
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::json;

use super::{Engine, credential_error};
use crate::domain::abi_directory::*;
use crate::domain::error::{ErrorCode, StructuredError, invalid_request};
use crate::domain::plan::prepare_endpoint;
use crate::ports::abi_files::AbiFilesPort;

const WORK_BUDGET: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct DirectoryState {
    requested_scan_id: Option<String>,
    requested_root: Option<String>,
    current: Option<Arc<AbiDirectoryScan>>,
}

fn stale() -> StructuredError {
    invalid_request("ABI directory selection is stale; scan and select the file again")
        .with_detail(json!({"kind":"stale"}))
}

impl Engine {
    async fn abi_file_work<T, F>(&self, work: F) -> Result<T, StructuredError>
    where
        T: Send + 'static,
        F: FnOnce(&dyn AbiFilesPort, Instant) -> Result<T, StructuredError> + Send + 'static,
    {
        let files = self.inner.abi_files.clone().ok_or_else(|| {
            StructuredError::new(
                ErrorCode::Unsupported,
                "Local ABI file services are unavailable",
            )
        })?;
        let permit = self
            .inner
            .abi_file_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| {
                StructuredError::new(
                    ErrorCode::Unsupported,
                    "ABI file capacity reached; wait for the current work to finish",
                )
                .with_detail(json!({"kind":"capacity"}))
            })?;
        let deadline = Instant::now() + WORK_BUDGET;
        let worker = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let result = work(files.as_ref(), deadline)?;
            if Instant::now() >= deadline {
                return Err(StructuredError::new(
                    ErrorCode::RequestTimeout,
                    "ABI file work exceeded its time budget",
                ));
            }
            Ok(result)
        });
        tokio::time::timeout(WORK_BUDGET, worker)
            .await
            .map_err(|_| {
                StructuredError::new(
                    ErrorCode::RequestTimeout,
                    "ABI file work exceeded its time budget",
                )
            })?
            .map_err(|_| {
                StructuredError::new(ErrorCode::Storage, "ABI file worker stopped unexpectedly")
            })?
    }

    // Reuse the write-input collision guard for every active connection binding.
    // Caller-controlled names and paths must not become a credential echo channel.
    pub(super) async fn abi_redactions(&self) -> Result<Vec<String>, StructuredError> {
        let bindings: Vec<_> = self
            .inner
            .connection_bindings
            .lock()
            .await
            .iter()
            .map(|((_, endpoint), binding)| (endpoint.clone(), binding.reference.clone()))
            .collect();
        let mut redactions = Vec::new();
        for (endpoint, reference) in bindings {
            let secret = self
                .inner
                .credentials
                .resolve(&reference)
                .await
                .map_err(credential_error)?;
            if endpoint.contains("{credential}") {
                redactions.extend(prepare_endpoint(&endpoint, Some(secret.expose()))?.redactions);
            } else {
                redactions.push(secret.expose().to_owned());
                redactions.push(
                    url::form_urlencoded::byte_serialize(secret.expose().as_bytes()).collect(),
                );
            }
        }
        Ok(redactions)
    }

    pub(super) fn guard_abi_value(
        value: &impl Serialize,
        secrets: &[String],
    ) -> Result<(), StructuredError> {
        if secrets.is_empty() {
            return Ok(());
        }
        let value = serde_json::to_value(value)
            .map_err(|_| invalid_request("Cannot validate ABI content"))?;
        if super::preparations::public_input_conflicts(&value, secrets, 0) {
            return Err(invalid_request(
                "Contract ABI content conflicts with connection credential material",
            ));
        }
        Ok(())
    }

    /// A new request invalidates the old snapshot before filesystem work starts.
    /// Only the most recently requested scan can become the current directory.
    pub async fn scan_abi_directory(
        &self,
        request: ScanAbiDirectoryRequest,
    ) -> Result<AbiDirectoryScan, StructuredError> {
        let scan_id = uuid::Uuid::new_v4().to_string();
        {
            let mut state = self.inner.abi_directory.lock().await;
            state.requested_scan_id = Some(scan_id.clone());
            state.requested_root = Some(request.root.clone());
            state.current = None;
        }
        let index = self
            .abi_file_work(move |files, deadline| files.scan(request, deadline))
            .await?;
        let scan = AbiDirectoryScan {
            scan_id,
            root: index.root,
            revision: index.revision,
            entries: index.entries,
            skipped: index.skipped,
            deployments: index.deployments,
        };
        Self::guard_abi_value(&scan, &self.abi_redactions().await?)?;
        let mut state = self.inner.abi_directory.lock().await;
        if state.requested_scan_id.as_deref() != Some(&scan.scan_id) {
            return Err(stale());
        }
        state.current = Some(Arc::new(scan.clone()));
        Ok(scan)
    }

    pub async fn read_directory_abi(
        &self,
        request: ReadDirectoryAbiRequest,
    ) -> Result<AbiDocument, StructuredError> {
        let scan = {
            let state = self.inner.abi_directory.lock().await;
            state
                .current
                .as_ref()
                .filter(|scan| scan.scan_id == request.scan_id)
                .cloned()
                .ok_or_else(stale)?
        };
        let entry = scan
            .entries
            .iter()
            .find(|entry| entry.relative_path == request.relative_path)
            .cloned()
            .ok_or_else(|| {
                invalid_request("Selected ABI file is absent from the current directory scan")
                    .with_detail(json!({"kind":"not_found"}))
            })?;
        if entry.file_digest != request.expected_file_digest {
            return Err(stale());
        }
        let root = scan.root.clone();
        let document = self
            .abi_file_work(move |files, deadline| {
                files.read_directory_entry(&root, &entry, deadline)
            })
            .await?;
        Self::guard_abi_value(&document, &self.abi_redactions().await?)?;
        let state = self.inner.abi_directory.lock().await;
        if state.current.as_ref().map(|current| &current.scan_id) != Some(&scan.scan_id) {
            return Err(stale());
        }
        Ok(document)
    }

    pub async fn read_abi_file(
        &self,
        request: ReadAbiFileRequest,
    ) -> Result<AbiDocument, StructuredError> {
        let document = self
            .abi_file_work(move |files, deadline| files.read_file(request, deadline))
            .await?;
        Self::guard_abi_value(&document, &self.abi_redactions().await?)?;
        Ok(document)
    }
}

impl Engine {
    pub async fn read_directory_deployment(
        &self,
        request: ReadDirectoryDeploymentRequest,
    ) -> Result<DirectoryDeployment, StructuredError> {
        let network = crate::domain::plan::normalize_network(&request.expected_network)?;
        let address = crate::domain::plan::Address::parse(&request.address)?;
        let scan = {
            let state = self.inner.abi_directory.lock().await;
            state
                .current
                .as_ref()
                .filter(|scan| scan.scan_id == request.scan_id)
                .cloned()
                .ok_or_else(stale)?
        };
        let entry = scan
            .deployments
            .iter()
            .find(|entry| {
                entry.relative_path == request.relative_path
                    && entry.file_digest == request.expected_file_digest
                    && entry.address == address.as_str()
                    && entry.chain_id == network
            })
            .cloned()
            .ok_or_else(|| {
                invalid_request("Deployment is absent, stale, or belongs to another chain")
            })?;
        let root = scan.root.clone();
        let checked = entry.clone();
        self.abi_file_work(move |files, deadline| {
            files.verify_deployment(&root, &checked, deadline)
        })
        .await?;
        Self::guard_abi_value(&entry, &self.abi_redactions().await?)?;
        if self
            .inner
            .abi_directory
            .lock()
            .await
            .current
            .as_ref()
            .is_none_or(|current| current.scan_id != scan.scan_id)
        {
            return Err(stale());
        }
        Ok(entry)
    }
}

impl Engine {
    pub(super) async fn freeze_trace_candidates(
        &self,
        selection: &crate::domain::abi_directory::ReadDirectoryAbiRequest,
    ) -> Result<Vec<crate::domain::transaction_debug::FrozenTraceCandidateAbi>, StructuredError>
    {
        use crate::domain::{
            abi_directory::{AbiSource, ReadDirectoryAbiRequest},
            transaction_debug::FrozenTraceCandidateAbi,
        };
        let state = self.inner.abi_directory.lock().await;
        let scan = state
            .current
            .as_ref()
            .filter(|scan| scan.scan_id == selection.scan_id)
            .ok_or_else(|| invalid_request("Trace ABI directory changed; scan and select again"))?;
        let candidates: Vec<_> = scan
            .entries
            .iter()
            .filter(|entry| !entry.selectors.is_empty())
            .map(|entry| FrozenTraceCandidateAbi {
                source: AbiSource {
                    root: scan.root.clone(),
                    relative_path: entry.relative_path.clone(),
                    contract_name: entry.contract_name.clone(),
                    source_name: entry.source_name.clone(),
                    file_digest: entry.file_digest.clone(),
                },
                selection: ReadDirectoryAbiRequest {
                    scan_id: scan.scan_id.clone(),
                    relative_path: entry.relative_path.clone(),
                    expected_file_digest: entry.file_digest.clone(),
                },
                selectors: entry.selectors.clone(),
            })
            .collect();
        if candidates
            .iter()
            .map(|entry| entry.selectors.len())
            .sum::<usize>()
            > 8192
            || serde_json::to_vec(&candidates).map_or(usize::MAX, |bytes| bytes.len()) > 512 * 1024
        {
            return Err(invalid_request(
                "Trace selector index exceeds 8192 functions or 512 KiB; select a narrower ABI directory",
            ));
        }
        Ok(candidates)
    }
}

impl Engine {
    /// A watch is bound to an already validated snapshot, never an arbitrary path.
    pub async fn abi_watch_root(&self, scan_id: &str) -> Result<String, StructuredError> {
        let state = self.inner.abi_directory.lock().await;
        state.current.as_ref().filter(|scan| scan.scan_id == scan_id)
            .map(|scan| scan.root.clone()).ok_or_else(stale)
    }

    /// Invalidate both in-flight reads and scans for the watched root before notifying UI.
    pub async fn invalidate_abi_watch(&self, root: &str) {
        let mut state = self.inner.abi_directory.lock().await;
        if state.current.as_ref().is_some_and(|scan| scan.root == root)
            || state.requested_root.as_deref() == Some(root) {
            state.current = None;
            state.requested_scan_id = None;
        }
    }

    pub async fn read_directory_artifact(
        &self,
        request: ReadDirectoryAbiRequest,
    ) -> Result<DirectoryArtifact, StructuredError> {
        let scan = {
            let state = self.inner.abi_directory.lock().await;
            state.current.as_ref().filter(|scan| scan.scan_id == request.scan_id)
                .cloned().ok_or_else(stale)?
        };
        let entry = scan.entries.iter().find(|entry| entry.relative_path == request.relative_path
            && entry.file_digest == request.expected_file_digest).cloned().ok_or_else(stale)?;
        let root = scan.root.clone();
        let artifact = self.abi_file_work(move |files, deadline| files.read_artifact(&root, &entry, deadline)).await?;
        Self::guard_abi_value(&artifact, &self.abi_redactions().await?)?;
        if self.inner.abi_directory.lock().await.current.as_ref().is_none_or(|current| current.scan_id != scan.scan_id) {
            return Err(stale());
        }
        Ok(artifact)
    }

    pub async fn plan_storage_layout(
        &self,
        mut request: crate::interface::storage_layout::StorageLayoutRequest,
    ) -> Result<crate::interface::storage_layout::StoragePlan, StructuredError> {
        if request.layout.is_some() == request.selection.is_some() {
            return Err(invalid_request("Supply exactly one of raw layout or current artifact selection"));
        }
        if let Some(selection) = request.selection.take() {
            request.layout = self.read_directory_artifact(selection).await?.storage_layout;
            if request.layout.is_none() {
                return Err(invalid_request("Selected artifact contains no storageLayout. Foundry: enable extra_output storageLayout and rebuild explicitly. Hardhat: import the storageLayout object from artifacts/build-info output.contracts[sourceName][contractName]; plain Hardhat ABI artifacts generally omit it. Configs/builds are never executed automatically."));
            }
        }
        crate::interface::storage_layout::plan_storage_layout(request)
    }

    pub async fn match_runtime_bytecode(&self, request: MatchRuntimeRequest) -> Result<RuntimeMatches, StructuredError> {
        let code = crate::interface::contract_resolver::bytes(&request.code)?;
        if request.candidates.len() > 64 {
            return Err(invalid_request("Compare at most 64 explicitly selected local artifact candidates"));
        }
        let mut result = RuntimeMatches {
            matches: vec![], ambiguous: false,
            warnings: vec!["Local runtime similarity is not proof of ABI ownership; no ABI is recovered from chain or fetched remotely. Original call destination is unchanged.".into()],
        };
        let deadline = Instant::now() + WORK_BUDGET;
        let mut seen = std::collections::HashSet::new();
        let mut snapshot = None;
        for selection in request.candidates {
            if Instant::now() >= deadline { return Err(invalid_request("Runtime candidate comparison exceeded the 5 second work budget; narrow candidates")); }
            if snapshot.as_ref().is_some_and(|id| id != &selection.scan_id) { return Err(stale()); }
            snapshot = Some(selection.scan_id.clone());
            if !seen.insert(selection.relative_path.clone()) { continue; }
            let artifact = self.read_directory_artifact(selection).await?;
            if let Some((confidence, masked_bytes)) = crate::interface::contract_resolver::match_artifact(&code, &artifact)? {
                result.matches.push(RuntimeMatch { source: artifact.source, confidence, masked_bytes });
            }
        }
        if let Some(snapshot) = snapshot {
            if self.inner.abi_directory.lock().await.current.as_ref().is_none_or(|scan| scan.scan_id != snapshot) { return Err(stale()); }
        }
        result.ambiguous = result.matches.len() > 1;
        Ok(result)
    }
}
