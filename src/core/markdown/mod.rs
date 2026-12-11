// Markdown module - Markdown parsing and serialization
//
// This module handles conversion between Markdown files and the internal
// document model, supporting Logseq-compatible syntax.
//
// Primary spec: spec/95-persistence.md

pub mod parser;
pub mod serializer;

// Re-export only the main entry points used by persistence layer
pub use parser::parse_markdown_file;
pub use parser::parse_markdown_file_for_normal_page;
// REFACTOR2: serialize_to_markdown_with_properties is deprecated
// Properties are now stored as blocks, use serialize_to_markdown() instead
