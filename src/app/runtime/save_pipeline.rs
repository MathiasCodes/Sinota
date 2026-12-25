use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};

use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::document::{FileSignature, PageKey};
use crate::core::file_watcher::FileEvent;
use crate::core::git::GitWorker;
use crate::core::logging::LogLevel;
use crate::core::persistence::{
    PageWriteOutcome, PreparedPageSave, SaveConflict, SaveWarning, prepare_page_save,
    write_prepared_page_save_checked,
};
use crate::core::view_mode::ViewMode;

use super::conflict_resolution::register_save_conflict;
use super::state::{AppRuntimeState, PendingLocalSave};

#[derive(Debug, Clone)]
struct PreparedAutosavePage {
    prepared: PreparedPageSave,
    dirty_generation: u64,
}

#[derive(Debug, Clone)]
struct PreparedAutosaveRequest {
    pages: Vec<PreparedAutosavePage>,
}

#[derive(Debug)]
struct CompletedAutosavePage {
    page_key: PageKey,
    dirty_generation: u64,
    signature: Option<FileSignature>,
    warnings: Vec<SaveWarning>,
}

#[derive(Debug)]
struct AutosaveCompletion {
    total_pages: usize,
    requested_pages: Vec<RequestedAutosavePage>,
    saved_pages: Vec<CompletedAutosavePage>,
    /// Pages whose file diverged from the agreed base right before the write;
    /// nothing was written for them.
    conflicts: Vec<SaveConflict>,
    error: Option<String>,
}

#[derive(Debug, Clone)]
struct RequestedAutosavePage {
    page_key: PageKey,
    dirty_generation: u64,
}

enum SaveWorkerRequest {
    Autosave(PreparedAutosaveRequest),
    Shutdown,
}

pub(crate) struct SavePipeline {
    request_sender: Sender<SaveWorkerRequest>,
    completion_receiver: Receiver<AutosaveCompletion>,
    thread_handle: Option<JoinHandle<()>>,
    autosave_in_flight: bool,
    queued_autosave: Option<PreparedAutosaveRequest>,
}

impl Drop for SavePipeline {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl SavePipeline {
    pub(crate) fn new() -> Self {
        let (request_sender, request_receiver) = channel();
        let (completion_sender, completion_receiver) = channel();
        let thread_handle =
            thread::spawn(move || run_save_worker(request_receiver, completion_sender));

        Self {
            request_sender,
            completion_receiver,
            thread_handle: Some(thread_handle),
            autosave_in_flight: false,
            queued_autosave: None,
        }
    }

    fn start_autosave(&mut self, request: PreparedAutosaveRequest) -> Result<(), String> {
        self.request_sender
            .send(SaveWorkerRequest::Autosave(request))
            .map_err(|err| format!("autosave worker unavailable: {}", err))?;
        self.autosave_in_flight = true;
        Ok(())
    }

    fn try_recv_completion(&mut self) -> Option<AutosaveCompletion> {
        let completion = self.completion_receiver.try_recv().ok()?;
        self.autosave_in_flight = false;
        Some(completion)
    }

    fn wait_for_completion(&mut self) -> Option<AutosaveCompletion> {
        if !self.autosave_in_flight {
            return None;
        }

        let completion = self.completion_receiver.recv().ok()?;
        self.autosave_in_flight = false;
        Some(completion)
    }

    fn has_in_flight_autosave(&self) -> bool {
        self.autosave_in_flight
    }

    fn has_queued_autosave(&self) -> bool {
        self.queued_autosave.is_some()
    }

    fn queue_autosave(&mut self, request: PreparedAutosaveRequest) {
        self.queued_autosave = Some(request);
    }

    fn take_queued_autosave(&mut self) -> Option<PreparedAutosaveRequest> {
        self.queued_autosave.take()
    }

    fn clear_queued_autosave(&mut self) {
        self.queued_autosave = None;
    }

    pub(crate) fn shutdown(&mut self) {
        let _ = self.request_sender.send(SaveWorkerRequest::Shutdown);
        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
        }
    }
}

pub(crate) fn process_autosave_pipeline(
    config: &AppConfig,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    git_worker: Option<&GitWorker>,
) {
    while let Some(completion) = runtime_state.save_pipeline.try_recv_completion() {
        apply_autosave_completion(config, executor, runtime_state, git_worker, completion);
        start_queued_autosave(runtime_state);
    }
}

pub(crate) fn maybe_schedule_autosave(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    if runtime_state.save_pipeline.has_in_flight_autosave()
        && runtime_state.save_pipeline.has_queued_autosave()
    {
        return;
    }

    let Some(request) = prepare_autosave_request(
        &mut executor.document,
        workspace_dir,
        config,
        &runtime_state.conflict_blocked_pages,
        &runtime_state.pending_file_events,
    )
    .unwrap_or_else(|error| {
        crate::log_event!(
            LogLevel::Warn,
            "AUTOSAVE_PREPARE_FAILED",
            "error" => error.to_string()
        );
        None
    }) else {
        return;
    };

    if runtime_state.save_pipeline.has_in_flight_autosave() {
        if !runtime_state.save_pipeline.has_queued_autosave() {
            runtime_state.save_pipeline.queue_autosave(request);
        }
        return;
    }

    if let Err(error) = start_autosave_request(runtime_state, request) {
        crate::log_event!(
            LogLevel::Warn,
            "AUTOSAVE_QUEUE_FAILED",
            "error" => error
        );
    }
}

pub(crate) fn flush_autosave_pipeline(
    config: &AppConfig,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    git_worker: Option<&GitWorker>,
) {
    runtime_state.save_pipeline.clear_queued_autosave();

    while let Some(completion) = runtime_state.save_pipeline.wait_for_completion() {
        apply_autosave_completion(config, executor, runtime_state, git_worker, completion);
    }
}

fn run_save_worker(
    request_receiver: Receiver<SaveWorkerRequest>,
    completion_sender: Sender<AutosaveCompletion>,
) {
    // Signatures this worker wrote itself. The main thread learns about them
    // only when it applies a completion, so a queued follow-up request must
    // not treat them as external changes.
    let mut written_signatures: HashMap<PathBuf, FileSignature> = HashMap::new();
    while let Ok(request) = request_receiver.recv() {
        match request {
            SaveWorkerRequest::Autosave(request) => {
                let completion = execute_autosave_request(request, &mut written_signatures);
                if completion_sender.send(completion).is_err() {
                    break;
                }
            }
            SaveWorkerRequest::Shutdown => break,
        }
    }
}

fn execute_autosave_request(
    request: PreparedAutosaveRequest,
    written_signatures: &mut HashMap<PathBuf, FileSignature>,
) -> AutosaveCompletion {
    let total_pages = request.pages.len();
    let requested_pages = requested_pages_from_request(&request);
    let mut saved_pages = Vec::new();
    let mut conflicts = Vec::new();

    for page in request.pages {
        let known_own: Vec<FileSignature> = written_signatures
            .get(&page.prepared.path)
            .copied()
            .into_iter()
            .collect();
        match write_prepared_page_save_checked(&page.prepared, &known_own) {
            Ok(PageWriteOutcome::Written(signature)) => {
                if let Some(signature) = signature {
                    written_signatures.insert(page.prepared.path.clone(), signature);
                }
                saved_pages.push(CompletedAutosavePage {
                    page_key: page.prepared.page_key,
                    dirty_generation: page.dirty_generation,
                    signature,
                    warnings: page.prepared.warnings,
                });
            }
            Ok(PageWriteOutcome::Conflict(kind)) => conflicts.push(SaveConflict {
                page_key: page.prepared.page_key,
                kind,
            }),
            Err(error) => {
                return AutosaveCompletion {
                    total_pages,
                    requested_pages,
                    saved_pages,
                    conflicts,
                    error: Some(error.to_string()),
                };
            }
        }
    }

    AutosaveCompletion {
        total_pages,
        requested_pages,
        saved_pages,
        conflicts,
        error: None,
    }
}

fn prepare_autosave_request(
    document: &mut crate::core::document::Document,
    workspace_dir: &Path,
    config: &AppConfig,
    conflict_blocked_pages: &HashMap<PageKey, std::time::Instant>,
    pending_file_events: &VecDeque<FileEvent>,
) -> Result<Option<PreparedAutosaveRequest>, crate::core::persistence::PersistenceError> {
    // A page with an unresolved save conflict is never written. Neither is one
    // with a waiting deletion: a save pending again before every tick would
    // defer it without end.
    let deletion_waiting: HashSet<&str> = pending_file_events
        .iter()
        .filter_map(|event| match event {
            FileEvent::Deleted(key) => Some(key.as_str()),
            _ => None,
        })
        .collect();
    let dirty_pages: Vec<(PageKey, u64)> = document
        .get_dirty_pages()
        .into_iter()
        .filter(|page| !conflict_blocked_pages.contains_key(&page.key))
        .filter(|page| !deletion_waiting.contains(page.key.as_str()))
        .map(|page| (page.key.clone(), page.dirty_generation))
        .collect();

    if dirty_pages.is_empty() {
        return Ok(None);
    }

    let mut pages = Vec::with_capacity(dirty_pages.len());
    for (page_key, dirty_generation) in dirty_pages {
        let prepared = prepare_page_save(document, &page_key, workspace_dir, config)?;
        pages.push(PreparedAutosavePage {
            prepared,
            dirty_generation,
        });
    }

    Ok(Some(PreparedAutosaveRequest { pages }))
}

fn apply_autosave_completion(
    config: &AppConfig,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    git_worker: Option<&GitWorker>,
    completion: AutosaveCompletion,
) {
    if let Some(error) = completion.error.as_deref() {
        crate::log_event!(
            LogLevel::Warn,
            "AUTOSAVE_FAILED",
            "error" => error,
            "saved_pages" => completion.saved_pages.len(),
            "requested_pages" => completion.total_pages
        );
    }

    clear_pending_local_saves(runtime_state, &completion.requested_pages);

    for conflict in &completion.conflicts {
        crate::log_event!(
            LogLevel::Warn,
            "SAVE_CONFLICT_DETECTED",
            "page" => conflict.page_key.as_str(),
            "kind" => format!("{:?}", conflict.kind),
            "boundary" => "autosave"
        );
        register_save_conflict(runtime_state, &conflict.page_key);
    }

    let mut repaired_frontmatter = false;
    for saved_page in completion.saved_pages {
        runtime_state
            .conflict_copy_records
            .remove(&saved_page.page_key);
        runtime_state
            .conflict_blocked_pages
            .remove(&saved_page.page_key);
        if let Some(page_mut) = executor.document.get_page_mut(&saved_page.page_key)
            && let Some(signature) = saved_page.signature
        {
            page_mut.mtime = Some(signature.modified);
            page_mut.file_signature = Some(signature);
            page_mut.last_local_save_signature = Some(signature);
        }
        executor
            .document
            .mark_page_clean_if_generation(&saved_page.page_key, saved_page.dirty_generation);
        // The file mtime has moved — invalidate the status-bar page_stats cache
        // so the next render recomputes `last_modified` from the fresh signature.
        // We only care when the saved page is the one currently being displayed.
        if saved_page.signature.is_some()
            && matches!(
                &executor.view_mode,
                ViewMode::SinglePage(current) if current == &saved_page.page_key
            )
        {
            executor.page_stats_dirty = true;
        }
        repaired_frontmatter |= saved_page
            .warnings
            .iter()
            .any(|warning| matches!(warning, SaveWarning::RepairedFrontmatterChildren { .. }));
    }

    if repaired_frontmatter {
        executor.set_status_warning(
            rust_i18n::t!("persistence.alert.frontmatter_children_repaired").to_string(),
        );
    }

    if completion.error.is_none() && executor.document.dirty_page_count() == 0 {
        runtime_state.last_change_time = None;
    }

    let autosave_fully_caught_up =
        completion.error.is_none() && executor.document.dirty_page_count() == 0;

    if completion.error.is_none()
        && completion.total_pages > 0
        && let Some(worker) = git_worker
    {
        worker.trigger_check();
    }

    if autosave_fully_caught_up
        && completion.total_pages > 0
        && config.git.enabled
        && config.git.auto_commit_push_on_autosave
    {
        runtime_state.pending_autosave_git_sync = true;
    }
}

fn start_queued_autosave(runtime_state: &mut AppRuntimeState) {
    if runtime_state.save_pipeline.has_in_flight_autosave() {
        return;
    }

    let Some(request) = runtime_state.save_pipeline.take_queued_autosave() else {
        return;
    };

    if let Err(error) = start_autosave_request(runtime_state, request) {
        crate::log_event!(
            LogLevel::Warn,
            "AUTOSAVE_QUEUE_FAILED",
            "error" => error
        );
    }
}

fn requested_pages_from_request(request: &PreparedAutosaveRequest) -> Vec<RequestedAutosavePage> {
    request
        .pages
        .iter()
        .map(|page| RequestedAutosavePage {
            page_key: page.prepared.page_key.clone(),
            dirty_generation: page.dirty_generation,
        })
        .collect()
}

fn register_pending_local_saves(
    runtime_state: &mut AppRuntimeState,
    request: &PreparedAutosaveRequest,
) {
    for page in &request.pages {
        runtime_state.pending_local_saves.insert(
            page.prepared.page_key.clone(),
            PendingLocalSave {
                dirty_generation: page.dirty_generation,
                content_hash: page.prepared.expected_content_hash,
                size_bytes: page.prepared.expected_size_bytes,
            },
        );
    }
}

fn clear_pending_local_saves(
    runtime_state: &mut AppRuntimeState,
    requested_pages: &[RequestedAutosavePage],
) {
    for requested_page in requested_pages {
        if runtime_state
            .pending_local_saves
            .get(&requested_page.page_key)
            .is_some_and(|pending| pending.dirty_generation == requested_page.dirty_generation)
        {
            runtime_state
                .pending_local_saves
                .remove(&requested_page.page_key);
        }
    }
}

fn start_autosave_request(
    runtime_state: &mut AppRuntimeState,
    request: PreparedAutosaveRequest,
) -> Result<(), String> {
    let requested_pages = requested_pages_from_request(&request);
    register_pending_local_saves(runtime_state, &request);

    if let Err(error) = runtime_state.save_pipeline.start_autosave(request) {
        clear_pending_local_saves(runtime_state, &requested_pages);
        return Err(error);
    }

    Ok(())
}

#[cfg(test)]
#[path = "tests/save_pipeline_tests.rs"]
mod tests;
