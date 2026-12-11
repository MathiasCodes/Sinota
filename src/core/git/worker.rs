// Public API for future features
#![allow(dead_code)]

// Git status background worker
//
// This module provides a background worker that periodically polls Git status
// and sends updates via a channel. Runs in a background thread to never block
// the main event loop.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::status::{GitRootStatusSnapshot, aggregate_root_statuses};
use super::{
    GitOperationError, GitStatus, compute_status_for_content_root, discover_participating_git_roots,
};

/// Git status update event
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitStatusUpdate {
    pub status: Option<GitStatus>,
    pub root_statuses: Vec<GitRootStatusSnapshot>,
    /// Optional operation error for Alert system display
    pub operation_error: Option<GitOperationError>,
}

/// Git status worker for background polling
///
/// Polls Git status periodically in a background thread and sends updates
/// via a channel. The main thread can check for updates using `try_recv()`.
/// The main thread can also trigger an immediate status check using `trigger_check()`.
pub struct GitWorker {
    /// Receiver for status updates from background thread
    receiver: Receiver<GitStatusUpdate>,
    /// Sender for status updates (to send immediate Offline status)
    status_sender: Sender<GitStatusUpdate>,
    /// Sender to trigger immediate status checks
    trigger_sender: Sender<()>,
    /// Join handle for background thread (for graceful shutdown)
    thread_handle: Option<JoinHandle<()>>,
    /// Flag indicating whether a Git operation is currently running
    is_running: Arc<AtomicBool>,
    /// Flag indicating the worker thread should shut down
    should_shutdown: Arc<AtomicBool>,
}

impl GitWorker {
    /// Create a new Git worker for the given repository
    ///
    /// Spawns a background thread that polls Git status periodically and sends
    /// updates via a channel. The main thread can check for updates using `try_recv()`.
    ///
    /// # Arguments
    /// * `repo_path` - Path to the Git repository
    /// * `poll_interval_secs` - Polling interval in seconds
    ///
    /// # Returns
    /// * `Ok(GitWorker)` if the worker was created successfully
    /// * `Err(String)` if the repository cannot be detected
    pub fn new(repo_path: PathBuf, poll_interval_secs: u64) -> Result<Self, String> {
        // Create channel for updates from background thread to main thread
        let (status_sender, receiver) = channel();

        // Create channel for triggering immediate status checks
        let (trigger_sender, trigger_receiver) = channel();

        // Create shared running state flag
        let is_running = Arc::new(AtomicBool::new(false));
        let should_shutdown = Arc::new(AtomicBool::new(false));

        // Clone status_sender for background thread
        let status_sender_clone = status_sender.clone();
        let shutdown_flag = should_shutdown.clone();

        // Spawn background thread for Git status polling
        let thread_handle = thread::spawn(move || {
            poll_git_status(
                repo_path,
                status_sender_clone,
                trigger_receiver,
                poll_interval_secs,
                shutdown_flag,
            );
        });

        Ok(Self {
            receiver,
            status_sender,
            trigger_sender,
            thread_handle: Some(thread_handle),
            is_running,
            should_shutdown,
        })
    }

    /// Try to receive a status update (non-blocking)
    ///
    /// Returns `Some(GitStatusUpdate)` if an update is available, `None` otherwise.
    pub fn try_recv(&self) -> Option<GitStatusUpdate> {
        self.receiver.try_recv().ok()
    }

    /// Trigger an immediate status check
    ///
    /// Sends a signal to the background thread to perform a status check immediately,
    /// without waiting for the next periodic poll. This is useful for triggering
    /// status updates after save operations.
    ///
    /// This is a non-blocking operation. The status update will be sent via the
    /// normal channel and can be received using `try_recv()`.
    pub fn trigger_check(&self) {
        // Ignore send errors (channel might be disconnected if worker is shutting down)
        let _ = self.trigger_sender.send(());
    }

    /// Set offline mode
    ///
    /// Sends an immediate `GitStatus::Offline` update to the status bar.
    /// This is used when auto-pull on workspace load fails due to network error
    /// or merge conflict.
    ///
    /// # Arguments
    /// * `offline` - `true` to set offline mode, `false` is ignored (use trigger_check instead)
    pub fn set_offline_mode(&self, offline: bool) {
        if offline {
            // Startup pull failures aggregate to Git: Error (spec CROG-3).
            let update = GitStatusUpdate {
                status: Some(GitStatus::Error("startup pull failed".to_string())),
                root_statuses: Vec::new(),
                operation_error: None,
            };
            let _ = self.status_sender.send(update);
        }
    }

    /// Set the running state
    ///
    /// This should be called before starting a Git operation (set to `true`)
    /// and after the operation completes (set to `false`).
    ///
    /// # Arguments
    /// * `running` - `true` if a Git operation is running, `false` otherwise
    pub fn set_running(&self, running: bool) {
        self.is_running.store(running, Ordering::SeqCst);
    }

    /// Check if a Git operation is currently running
    ///
    /// Returns `true` if a Git operation is in progress, `false` otherwise.
    pub fn is_running(&self) -> bool {
        self.is_running.load(Ordering::SeqCst)
    }

    /// Get a clone of the running state flag
    ///
    /// This is used to pass the flag to background threads for Git operations.
    pub fn get_running_flag(&self) -> Arc<AtomicBool> {
        self.is_running.clone()
    }

    /// Get a clone of the trigger sender
    ///
    /// This is used to pass the trigger sender to background threads so they can
    /// trigger a status check after completing their operations.
    pub fn get_trigger_sender(&self) -> Sender<()> {
        self.trigger_sender.clone()
    }

    pub fn get_status_sender(&self) -> Sender<GitStatusUpdate> {
        self.status_sender.clone()
    }

    pub fn send_operation_error(&self, operation_error: GitOperationError) {
        let _ = self.status_sender.send(GitStatusUpdate {
            status: None,
            root_statuses: Vec::new(),
            operation_error: Some(operation_error),
        });
    }

    /// Shutdown the worker and join the background thread
    ///
    /// This will unpark the background thread and wait for it to exit.
    /// After calling this, the worker cannot be used anymore.
    pub fn shutdown(mut self) {
        self.should_shutdown.store(true, Ordering::SeqCst);
        let _ = self.trigger_sender.send(());
        if let Some(handle) = self.thread_handle.take() {
            // Wait for thread to exit
            let _ = handle.join();
        }
    }
}

/// Poll Git status in a loop
///
/// This function runs in a background thread and polls Git status periodically.
/// It sends updates via the channel whenever the status changes.
/// It also listens for trigger signals to perform immediate status checks.
fn poll_git_status(
    repo_path: PathBuf,
    sender: Sender<GitStatusUpdate>,
    trigger_receiver: Receiver<()>,
    poll_interval_secs: u64,
    should_shutdown: Arc<AtomicBool>,
) {
    let poll_interval = Duration::from_secs(poll_interval_secs);
    let mut last_status: Option<GitStatus> = None;

    let initial_update = build_git_status_update(&repo_path);
    if initial_update.status.is_some() {
        if sender.send(initial_update.clone()).is_err() {
            return;
        }
        last_status = initial_update.status;
    }

    loop {
        if should_shutdown.load(Ordering::SeqCst) {
            break;
        }
        // Wait for either a trigger signal or timeout (periodic poll)
        // recv_timeout returns Ok(()) if triggered, Err(Timeout) if timed out
        let _ = trigger_receiver.recv_timeout(poll_interval);
        if should_shutdown.load(Ordering::SeqCst) {
            break;
        }

        // Perform status check (either triggered or periodic)
        let update = build_git_status_update(&repo_path);
        let aggregated = update.status.clone();
        if last_status != aggregated {
            if sender.send(update).is_err() {
                break;
            }
            last_status = aggregated;
        }
    }
}

fn build_git_status_update(workspace_root: &Path) -> GitStatusUpdate {
    let participating_roots = discover_participating_git_roots(workspace_root);
    let mut root_statuses = Vec::new();

    for root in participating_roots {
        let status = match git2::Repository::open(&root.repository_root_path) {
            Ok(repo) => match compute_status_for_content_root(&repo, &root.content_root_path) {
                Ok(status) => status,
                Err(err) => GitStatus::Error(err.message),
            },
            Err(err) => GitStatus::Error(err.message().to_string()),
        };
        root_statuses.push(GitRootStatusSnapshot {
            alias: root.alias,
            status,
        });
    }

    GitStatusUpdate {
        status: aggregate_root_statuses(&root_statuses),
        root_statuses,
        operation_error: None,
    }
}

// Note: Worker tests are omitted because they require long sleep() calls
// which make the test suite slow. The worker will be tested through
// integration testing in the TUI.
