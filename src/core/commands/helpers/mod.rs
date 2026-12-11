// Helper methods module
//
// This module contains helper methods used by command implementations:
// - navigation: Block navigation helpers (previous/next block, first/last in view)
// - stream: Journal stream logic helpers (extension checks, stream boundaries)
// - structure: Shared structure helpers (sibling lookup/insertion, subtree collection)
// - text: Text manipulation helpers (word boundaries, whitespace detection)
// - wrapping: Wrapping and visual position helpers

// Module declarations
// All helper methods use `pub(in crate::core::commands)` visibility,
// making them accessible to sibling modules (navigation, editing, etc.)
// without needing re-exports.
pub(super) mod navigation;
pub(super) mod stream;
pub(super) mod structure;
pub(super) mod text;
pub(super) mod wrapping;
