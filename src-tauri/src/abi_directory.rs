//! Thin transport mapping for the current ABI directory.

use engine::domain::abi_directory::{
    AbiDirectoryScan, AbiDocument, ReadAbiFileRequest, ReadDirectoryAbiRequest,
    ScanAbiDirectoryRequest,
};
use engine::interface::ErrorDto;

use crate::{structured_to_dto, AppState};

#[tauri::command]
pub(crate) async fn scan_abi_directory(
    state: tauri::State<'_, AppState>,
    request: ScanAbiDirectoryRequest,
) -> Result<AbiDirectoryScan, ErrorDto> {
    state
        .engine
        .scan_abi_directory(request)
        .await
        .map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) async fn read_directory_abi(
    state: tauri::State<'_, AppState>,
    request: ReadDirectoryAbiRequest,
) -> Result<AbiDocument, ErrorDto> {
    state
        .engine
        .read_directory_abi(request)
        .await
        .map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) async fn read_abi_file(
    state: tauri::State<'_, AppState>,
    request: ReadAbiFileRequest,
) -> Result<AbiDocument, ErrorDto> {
    state
        .engine
        .read_abi_file(request)
        .await
        .map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) async fn read_directory_deployment(
    state: tauri::State<'_, AppState>,
    request: engine::domain::abi_directory::ReadDirectoryDeploymentRequest,
) -> Result<engine::domain::abi_directory::DirectoryDeployment, ErrorDto> {
    state
        .engine
        .read_directory_deployment(request)
        .await
        .map_err(structured_to_dto)
}

use std::sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU64, Ordering}, mpsc};
use std::time::{Duration, Instant};
use notify::{Watcher, RecursiveMode};
use serde::{Deserialize, Serialize};
use tauri::Emitter;

/// One bounded watch per application; retained only for the directory page lifecycle.
#[derive(Default)]
pub(crate) struct AbiWatchState(Mutex<Option<AbiWatch>>, AtomicU64);
struct AbiWatch {
    id: String,
    stopped: Arc<AtomicBool>,
    wake: mpsc::SyncSender<()>,
    worker: Option<std::thread::JoinHandle<()>>,
    _watcher: notify::RecommendedWatcher,
}
impl Drop for AbiWatch {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = self.wake.try_send(());
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}
impl Drop for AbiWatchState {
    fn drop(&mut self) {
        if let Ok(slot) = self.0.get_mut() { slot.take(); }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StartAbiWatchRequest { scan_id: String }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StopAbiWatchRequest { watch_id: String }
#[derive(Clone, Serialize)]
pub(crate) struct AbiWatchStarted { watch_id: String, scan_id: String }
#[derive(Clone, Serialize)]
struct AbiWatchChanged { watch_id: String, scan_id: String, sequence: u64, kind: &'static str }
fn watch_error(message: &str) -> ErrorDto {
    structured_to_dto(engine::domain::error::invalid_request(message))
}

#[tauri::command]
pub(crate) async fn start_abi_watch(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    watches: tauri::State<'_, AbiWatchState>,
    request: StartAbiWatchRequest,
) -> Result<AbiWatchStarted, ErrorDto> {
    let root = state.engine.abi_watch_root(&request.scan_id).await.map_err(structured_to_dto)?;
    let stopped = Arc::new(AtomicBool::new(false));
    let failed = Arc::new(AtomicBool::new(false));
    // A burst can retain only one signal, never paths or compiler artifact contents.
    let (tx, rx) = mpsc::sync_channel::<()>(1);
    let wake = tx.clone();
    let callback_failed = failed.clone();
    let watched_root = std::path::PathBuf::from(&root);
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        match event {
            Ok(event) if matches!(event.kind, notify::EventKind::Access(_)) => return,
            Ok(event) if event.paths.iter().any(|path| path == &watched_root)
                && matches!(event.kind, notify::EventKind::Remove(_) | notify::EventKind::Modify(notify::event::ModifyKind::Name(_))) => {
                // A clean/rebuild can remove the native watch itself: explicitly report
                // failure so the page can require a rescan and restart, never fake liveness.
                callback_failed.store(true, Ordering::Release);
            }
            Err(_) => callback_failed.store(true, Ordering::Release),
            _ => (),
        }
        let _ = tx.try_send(());
    }).map_err(|_| watch_error("Native directory watching is unavailable on this filesystem"))?;
    watcher.watch(std::path::Path::new(&root), RecursiveMode::Recursive)
        .map_err(|_| watch_error("Cannot watch this ABI directory; check filesystem permissions"))?;
    // Reject a scan switched while native registration was in progress.
    state.engine.abi_watch_root(&request.scan_id).await.map_err(structured_to_dto)?;
    let started = AbiWatchStarted { watch_id: format!("{}:{}", request.scan_id, watches.inner().1.fetch_add(1, Ordering::Relaxed)), scan_id: request.scan_id };
    let engine = state.engine.clone();
    let thread_stopped = stopped.clone();
    let thread_id = started.watch_id.clone();
    let scan_id = started.scan_id.clone();
    let mut slot = watches.inner().0.lock().map_err(|_| watch_error("ABI watcher state is unavailable"))?;
    // Stop a previous lifecycle before publishing the replacement watch.
    slot.take();
    let worker = std::thread::Builder::new().name("abi-directory-watch".into()).spawn(move || {
        let mut sequence = 0u64;
        while !thread_stopped.load(Ordering::Acquire) {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(()) => (),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            let burst = Instant::now();
            // 200ms quiet debounce with a hard 1s burst ceiling, including continuous builds.
            while burst.elapsed() < Duration::from_secs(1) {
                if thread_stopped.load(Ordering::Acquire) { return; }
                if rx.recv_timeout(Duration::from_millis(200)).is_err() { break; }
            }
            if thread_stopped.load(Ordering::Acquire) { break; }
            tauri::async_runtime::block_on(engine.invalidate_abi_watch(&root));
            if thread_stopped.load(Ordering::Acquire) { break; }
            sequence = sequence.saturating_add(1);
            let _ = app.emit("abi-directory-changed", AbiWatchChanged {
                watch_id: thread_id.clone(), scan_id: scan_id.clone(), sequence,
                kind: if failed.swap(false, Ordering::AcqRel) { "error" } else { "changed" },
            });
        }
    }).map_err(|_| watch_error("Cannot start the native directory watch worker"))?;
    *slot = Some(AbiWatch { id: started.watch_id.clone(), stopped, wake, worker: Some(worker), _watcher: watcher });
    Ok(started)
}

#[tauri::command]
pub(crate) fn stop_abi_watch(
    watches: tauri::State<'_, AbiWatchState>,
    request: StopAbiWatchRequest,
) -> Result<(), ErrorDto> {
    let mut slot = watches.inner().0.lock().map_err(|_| watch_error("ABI watcher state is unavailable"))?;
    // An obsolete unmount must never stop a newer page lifecycle's watcher.
    if slot.as_ref().is_some_and(|watch| watch.id == request.watch_id) { slot.take(); }
    Ok(())
}

#[tauri::command]
pub(crate) async fn read_directory_artifact(
    state: tauri::State<'_, AppState>, request: ReadDirectoryAbiRequest,
) -> Result<engine::domain::abi_directory::DirectoryArtifact, ErrorDto> {
    state.engine.read_directory_artifact(request).await.map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) async fn plan_storage_layout(
    state: tauri::State<'_, AppState>,
    request: engine::interface::storage_layout::StorageLayoutRequest,
) -> Result<engine::interface::storage_layout::StoragePlan, ErrorDto> {
    state.engine.plan_storage_layout(request).await.map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) fn resolve_contract(
    request: engine::interface::contract_resolver::ResolveContractRequest,
) -> Result<engine::interface::contract_resolver::ContractResolution, ErrorDto> {
    engine::interface::contract_resolver::resolve_contract(request).map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) async fn match_runtime_bytecode(
    state: tauri::State<'_, AppState>, request: engine::domain::abi_directory::MatchRuntimeRequest,
) -> Result<engine::domain::abi_directory::RuntimeMatches, ErrorDto> {
    state.engine.match_runtime_bytecode(request).await.map_err(structured_to_dto)
}

#[tauri::command]
pub(crate) fn decode_storage_layout_word(
    request: engine::interface::storage_layout::DecodeStorageWordRequest,
) -> Result<serde_json::Value, ErrorDto> {
    engine::interface::storage_layout::decode_storage_layout_word(request).map_err(structured_to_dto)
}
