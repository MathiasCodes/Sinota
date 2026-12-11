mod indent_outdent;
mod split_merge;
mod table_detection;

pub(crate) use table_detection::{
    extract_markdown_table_selection_text, first_markdown_table_segment,
    looks_like_markdown_table_candidate, selected_markdown_table_body_line_starts,
};
