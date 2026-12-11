use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::core::document::PageKey;

/// Retry state for a single page that failed to reload.
///
/// Tracks retry attempts and implements exponential backoff.
#[derive(Debug, Clone)]
struct RetryState {
    /// Number of retry attempts so far
    attempts: u32,

    /// Time of last retry attempt
    last_attempt: Instant,

    /// Error message from last attempt
    last_error: String,
}

impl RetryState {
    /// Create a new retry state with the given error message.
    fn new(error: String) -> Self {
        Self {
            attempts: 1,
            last_attempt: Instant::now(),
            last_error: error,
        }
    }

    /// Calculate the backoff duration for the next retry.
    ///
    /// Uses exponential backoff: 2^(attempts-1) seconds, capped at 60 seconds.
    /// First retry waits 1 second, then 2s, 4s, ...
    fn backoff_duration(&self) -> Duration {
        let exponent = self.attempts.saturating_sub(1);
        let base_seconds = 2u64.saturating_pow(exponent);
        let capped_seconds = base_seconds.min(60);
        Duration::from_secs(capped_seconds)
    }

    /// Check if enough time has passed to retry.
    fn should_retry(&self) -> bool {
        self.last_attempt.elapsed() >= self.backoff_duration()
    }

    /// Record a new retry attempt with the given error.
    fn record_attempt(&mut self, error: String) {
        self.attempts += 1;
        self.last_attempt = Instant::now();
        self.last_error = error;
    }
}

/// Manager for tracking retry state across multiple pages.
///
/// Maintains retry state for pages that failed to reload due to I/O errors.
/// Implements exponential backoff to avoid hammering the file system.
#[derive(Debug, Clone, Default)]
pub struct RetryManager {
    /// Map of page keys to their retry state
    retries: HashMap<PageKey, RetryState>,
}

impl RetryManager {
    /// Create a new empty retry manager.
    pub fn new() -> Self {
        Self {
            retries: HashMap::new(),
        }
    }

    /// Check if a page should be retried.
    ///
    /// Returns true if:
    /// - The page has no retry state (first attempt), OR
    /// - The page has retry state and enough time has passed for backoff
    pub fn should_retry(&self, page_key: &PageKey) -> bool {
        match self.retries.get(page_key) {
            None => true, // First attempt
            Some(state) => state.should_retry(),
        }
    }

    /// Record a failed reload attempt for a page.
    ///
    /// If this is the first failure, creates new retry state.
    /// If the page already has retry state, increments the attempt counter.
    pub fn record_failure(&mut self, page_key: &PageKey, error: String) {
        match self.retries.get_mut(page_key) {
            None => {
                // First failure - create new retry state
                self.retries
                    .insert(page_key.clone(), RetryState::new(error));
            }
            Some(state) => {
                // Subsequent failure - record attempt
                state.record_attempt(error);
            }
        }
    }

    /// Clear retry state for a page (called after successful reload).
    pub fn clear(&mut self, page_key: &PageKey) {
        self.retries.remove(page_key);
    }

    /// Get the number of retry attempts for a page.
    ///
    /// Returns 0 if the page has no retry state.
    pub fn retry_count(&self, page_key: &PageKey) -> u32 {
        self.retries.get(page_key).map(|s| s.attempts).unwrap_or(0)
    }

    /// Get the last error message for a page.
    ///
    /// Returns None if the page has no retry state.
    pub fn last_error(&self, page_key: &PageKey) -> Option<&str> {
        self.retries.get(page_key).map(|s| s.last_error.as_str())
    }
}
