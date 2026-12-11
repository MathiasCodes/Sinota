mod operations;
mod render;
mod state;

#[allow(unused_imports)]
pub(crate) use render::{render_table_editor_overlay, table_editor_overlay_area};
#[allow(unused_imports)]
pub use state::TableEditorState;

#[cfg(test)]
mod tests;
