// Unified error handling for Sinota
//
// This module provides a unified error type that wraps all error types
// used throughout the application, enabling consistent error handling
// and better error messages.

use crate::core::document::BlockId;
use crate::core::persistence::PersistenceError;
use crate::core::reload::ReloadError;
use crate::render::wrap::RenderError;
use std::fmt;

/// Unified error type for Sinota operations
#[derive(Debug)]
pub enum SinotaError {
    /// Rendering error (wrapping, mapping, display)
    Render(RenderError),

    /// Persistence error (loading, saving documents)
    Persistence(PersistenceError),

    /// Page reload error (file watching, re-parsing)
    Reload(ReloadError),

    /// I/O error (file operations, terminal)
    Io(std::io::Error),

    /// Command execution error (operation failed)
    Command { command: String, reason: String },

    /// Navigation error (block not found, invalid traversal)
    Navigation { block_id: BlockId, context: String },

    /// Data integrity error (circular references, missing blocks)
    DataIntegrity { message: String },
}

impl fmt::Display for SinotaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SinotaError::Render(err) => {
                write!(
                    f,
                    "Render error in block {:?} (rev {}): {}",
                    err.block_id, err.revision, err.reason
                )
            }
            SinotaError::Persistence(err) => {
                write!(f, "Persistence error: {}", err)
            }
            SinotaError::Reload(err) => {
                write!(f, "Reload error: {:?}", err)
            }
            SinotaError::Io(err) => {
                write!(f, "I/O error: {}", err)
            }
            SinotaError::Command { command, reason } => {
                write!(f, "Command '{}' failed: {}", command, reason)
            }
            SinotaError::Navigation { block_id, context } => {
                write!(
                    f,
                    "Navigation error: block {:?} not found (context: {})",
                    block_id, context
                )
            }
            SinotaError::DataIntegrity { message } => {
                write!(f, "Data integrity error: {}", message)
            }
        }
    }
}

impl std::error::Error for SinotaError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SinotaError::Persistence(err) => match err {
                PersistenceError::Io(e) => Some(e),
                PersistenceError::Json(e) => Some(e),
                PersistenceError::LoadConflict(_) => None,
                PersistenceError::Disconnected(_) => None,
                _ => None,
            },
            SinotaError::Reload(ReloadError::Io(e)) => Some(e),
            SinotaError::Reload(_) => None,
            SinotaError::Io(err) => Some(err),
            _ => None,
        }
    }
}

// Conversion traits for automatic error conversion

impl From<RenderError> for SinotaError {
    fn from(err: RenderError) -> Self {
        SinotaError::Render(err)
    }
}

impl From<PersistenceError> for SinotaError {
    fn from(err: PersistenceError) -> Self {
        SinotaError::Persistence(err)
    }
}

impl From<ReloadError> for SinotaError {
    fn from(err: ReloadError) -> Self {
        SinotaError::Reload(err)
    }
}

impl From<std::io::Error> for SinotaError {
    fn from(err: std::io::Error) -> Self {
        SinotaError::Io(err)
    }
}

/// Result type alias for Sinota operations
pub type Result<T> = std::result::Result<T, SinotaError>;

/// Helper functions for creating specific error types
impl SinotaError {
    /// Create a command execution error
    pub fn command_failed(command: impl Into<String>, reason: impl Into<String>) -> Self {
        SinotaError::Command {
            command: command.into(),
            reason: reason.into(),
        }
    }

    /// Create a navigation error
    pub fn navigation_failed(block_id: BlockId, context: impl Into<String>) -> Self {
        SinotaError::Navigation {
            block_id,
            context: context.into(),
        }
    }

    /// Create a data integrity error
    pub fn data_integrity(message: impl Into<String>) -> Self {
        SinotaError::DataIntegrity {
            message: message.into(),
        }
    }
}
