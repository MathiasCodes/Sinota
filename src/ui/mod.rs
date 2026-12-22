// UI module
//
// This module contains the terminal user interface components.

pub mod autocomplete;
pub mod callout_label;
pub mod code_copy_chooser;
pub mod command_list;
pub mod command_reference_generator;
pub mod git_status_formatter;
pub mod inline_images;
pub mod input;
pub mod keymap_config;
pub mod page_lifecycle_dialog;
pub mod page_search;
pub mod quick_open;
pub mod renderer;
pub mod status_bar;
pub mod stream_cache;
pub mod table_editor;
pub mod task_due_dialog;
pub mod task_priority_dialog;
pub mod template_picker;
pub mod test_utils;
pub mod text_input;
pub(crate) mod text_width;
pub mod tui;
pub mod which_key;
pub mod workspace_switcher;

#[cfg(test)]
mod tests;
