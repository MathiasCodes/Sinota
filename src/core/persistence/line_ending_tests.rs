//! Line-ending preservation on save (spec/95-persistence.md §9.1.1).

use std::path::{Path, PathBuf};

use super::*;
use crate::core::config::AppConfig;
use crate::core::document::LineEnding;

/// Content in Sinota's own serialised form (LF) covering frontmatter,
/// properties, multi-line blocks and fenced code.
const RICH_LF_SOURCE: &str = "title:: Demo\n- First line\n  second line\n\n  after blank\n- ```rust\n  fn main() {\n      body();\n  }\n  ```\n    - child\n      key:: value\n- Plain\n";

fn native() -> LineEnding {
    if cfg!(windows) {
        LineEnding::Crlf
    } else {
        LineEnding::Lf
    }
}

fn to_crlf(text: &str) -> String {
    text.replace('\n', "\r\n")
}

fn page_path(workspace: &Path, name: &str) -> PathBuf {
    workspace.join("pages").join(format!("{name}.md"))
}

fn write_page(workspace: &Path, name: &str, bytes: &str) -> PathBuf {
    let path = page_path(workspace, name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, bytes).unwrap();
    path
}

fn read_bytes(path: &Path) -> String {
    String::from_utf8(std::fs::read(path).unwrap()).unwrap()
}

/// Sinota's canonical LF rendering of `RICH_LF_SOURCE`.
fn canonical_lf(workspace: &Path) -> String {
    let path = write_page(workspace, "Canonical", RICH_LF_SOURCE);
    let config = AppConfig::default();
    let mut document = load_document(workspace, &config).unwrap();
    let key = PageKey::from_name("Canonical");
    document.mark_page_dirty(&key);
    save_page(&mut document, &key, workspace, &config).unwrap();
    let canonical = read_bytes(&path);
    std::fs::remove_file(&path).unwrap();
    assert!(!canonical.contains('\r'));
    canonical
}

fn edit_plain_block(document: &mut Document, key: &PageKey, suffix: &str) {
    let plain_id = document
        .blocks_for_page(key)
        .into_iter()
        .find(|block| block.text_content() == "Plain")
        .map(|block| block.id)
        .expect("plain block");
    let block = document.get_block_mut(&plain_id).unwrap();
    let end = block.text_content().len();
    block.insert_text(end, suffix);
    document.mark_page_dirty(key);
}

#[test]
fn loading_crlf_file_keeps_block_text_free_of_carriage_returns() {
    let workspace = tempfile::tempdir().unwrap();
    let canonical = canonical_lf(workspace.path());
    write_page(workspace.path(), "Rich", &to_crlf(&canonical));

    let document = load_document(workspace.path(), &AppConfig::default()).unwrap();
    let key = PageKey::from_name("Rich");

    assert_eq!(
        document.get_page(&key).unwrap().line_ending,
        LineEnding::Crlf
    );
    let blocks = document.blocks_for_page(&key);
    assert!(blocks.len() >= 5, "expected rich page structure");
    for block in blocks {
        assert!(
            !block.text_content().contains('\r'),
            "block text must not contain \\r: {:?}",
            block.text_content()
        );
    }
}

#[test]
fn saving_unchanged_crlf_and_lf_pages_reproduces_original_bytes() {
    let workspace = tempfile::tempdir().unwrap();
    let canonical = canonical_lf(workspace.path());
    let crlf_path = write_page(workspace.path(), "Crlf", &to_crlf(&canonical));
    let lf_path = write_page(workspace.path(), "Lf", &canonical);
    let config = AppConfig::default();

    let mut document = load_document(workspace.path(), &config).unwrap();
    for name in ["Crlf", "Lf"] {
        let key = PageKey::from_name(name);
        document.mark_page_dirty(&key);
        save_page(&mut document, &key, workspace.path(), &config).unwrap();
    }

    assert_eq!(read_bytes(&crlf_path), to_crlf(&canonical));
    assert_eq!(read_bytes(&lf_path), canonical);
}

#[test]
fn editing_crlf_and_lf_pages_keeps_their_style_apart_from_the_edit() {
    let workspace = tempfile::tempdir().unwrap();
    let canonical = canonical_lf(workspace.path());
    let crlf_path = write_page(workspace.path(), "Crlf", &to_crlf(&canonical));
    let lf_path = write_page(workspace.path(), "Lf", &canonical);
    let config = AppConfig::default();
    let edited = canonical.replace("- Plain\n", "- Plain edited\n");
    assert_ne!(edited, canonical);

    let mut document = load_document(workspace.path(), &config).unwrap();
    for name in ["Crlf", "Lf"] {
        let key = PageKey::from_name(name);
        edit_plain_block(&mut document, &key, " edited");
        save_page(&mut document, &key, workspace.path(), &config).unwrap();
    }

    assert_eq!(read_bytes(&crlf_path), to_crlf(&edited));
    assert_eq!(read_bytes(&lf_path), edited);
}

#[test]
fn mixed_and_line_ending_free_pages_are_saved_in_platform_native_style() {
    let workspace = tempfile::tempdir().unwrap();
    let mixed_path = write_page(workspace.path(), "Mixed", "- one\r\n- two\n- three\n");
    let single_path = write_page(workspace.path(), "Single", "- only");
    let config = AppConfig::default();

    let mut document = load_document(workspace.path(), &config).unwrap();
    for name in ["Mixed", "Single"] {
        let key = PageKey::from_name(name);
        assert_eq!(document.get_page(&key).unwrap().line_ending, native());
        document.mark_page_dirty(&key);
        save_page(&mut document, &key, workspace.path(), &config).unwrap();
    }

    assert_eq!(
        read_bytes(&mixed_path),
        native().apply("- one\n- two\n- three\n")
    );
    assert_eq!(read_bytes(&single_path), native().apply("- only\n"));
}

#[test]
fn new_page_is_saved_in_platform_native_style() {
    let workspace = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let mut document = Document::new();
    let key = document.get_or_create_page("Fresh".to_string()).key.clone();
    let first = document.create_block_with_text("first");
    let second = document.create_block_with_text("second");
    document.add_root_block_to_page(&key, first);
    document.add_root_block_to_page(&key, second);

    save_page(&mut document, &key, workspace.path(), &config).unwrap();

    assert_eq!(
        read_bytes(&page_path(workspace.path(), "Fresh")),
        native().apply("- first\n- second\n")
    );
}

#[test]
fn crlf_save_records_signature_of_written_bytes_and_is_not_an_external_change() {
    let workspace = tempfile::tempdir().unwrap();
    let path = write_page(workspace.path(), "Crlf", "- one\r\n- Plain\r\n");
    let config = AppConfig::default();
    let mut document = load_document(workspace.path(), &config).unwrap();
    let key = PageKey::from_name("Crlf");

    edit_plain_block(&mut document, &key, " edited");
    let prepared = prepare_page_save(&mut document, &key, workspace.path(), &config).unwrap();
    assert_eq!(prepared.rendered_markdown, "- one\r\n- Plain edited\r\n");
    let signature = write_prepared_page_save(&prepared).unwrap().unwrap();
    assert_eq!(signature.size_bytes, prepared.expected_size_bytes);
    assert_eq!(signature.content_hash, prepared.expected_content_hash);
    assert_eq!(
        signature.size_bytes,
        std::fs::metadata(&path).unwrap().len()
    );
    // The save pipeline records the written signature when it applies the
    // completion; without it the next save would see the write as external.
    {
        let page = document.get_page_mut(&key).unwrap();
        page.file_signature = Some(signature);
        page.last_local_save_signature = Some(signature);
    }

    save_page(&mut document, &key, workspace.path(), &config).unwrap();
    let page = document.get_page(&key).unwrap();
    assert!(!is_externally_modified(page, &path));

    // A real external change is still detected.
    std::fs::write(&path, "- one\r\n- changed outside\r\n- extra\r\n").unwrap();
    let page = document.get_page(&key).unwrap();
    assert!(is_externally_modified(page, &path));
}

#[test]
fn reload_after_external_style_change_uses_the_new_style_on_next_save() {
    let workspace = tempfile::tempdir().unwrap();
    let path = write_page(workspace.path(), "Switch", "- one\n- Plain\n");
    let config = AppConfig::default();
    let mut document = load_document(workspace.path(), &config).unwrap();
    let key = PageKey::from_name("Switch");
    assert_eq!(document.get_page(&key).unwrap().line_ending, LineEnding::Lf);

    std::fs::write(&path, "- one\r\n- Plain\r\n").unwrap();
    assert!(is_externally_modified(
        document.get_page(&key).unwrap(),
        &path
    ));
    crate::core::reload::reload_page(&mut document, &key, workspace.path(), None, &config).unwrap();
    assert_eq!(
        document.get_page(&key).unwrap().line_ending,
        LineEnding::Crlf
    );

    edit_plain_block(&mut document, &key, " edited");
    save_page(&mut document, &key, workspace.path(), &config).unwrap();

    assert_eq!(read_bytes(&path), "- one\r\n- Plain edited\r\n");
    assert!(!is_externally_modified(
        document.get_page(&key).unwrap(),
        &path
    ));
}

#[test]
fn page_file_save_to_file_uses_the_page_line_ending() {
    let workspace = tempfile::tempdir().unwrap();
    let source = write_page(workspace.path(), "Source", "- a\r\n- b\r\n");
    let page_file = PageFile::load_from_file(&source).unwrap();
    assert_eq!(page_file.line_ending, LineEnding::Crlf);

    let target = workspace.path().join("Target.md");
    page_file.save_to_file(&target).unwrap();

    assert_eq!(read_bytes(&target), "- a\r\n- b\r\n");
}

#[test]
fn recovered_page_keeps_its_non_native_line_ending_on_save() {
    // Use the non-native style so a recovered page falling back to the
    // platform-native style would be detected on every platform.
    let style = if cfg!(windows) {
        LineEnding::Lf
    } else {
        LineEnding::Crlf
    };
    assert_ne!(style, native());
    let workspace = tempfile::tempdir().unwrap();
    let path = write_page(
        workspace.path(),
        "Recover",
        &style.apply("- one\n- Plain\n"),
    );
    let config = AppConfig::default();
    let key = PageKey::from_name("Recover");

    let mut document = load_document(workspace.path(), &config).unwrap();
    edit_plain_block(&mut document, &key, " edited");
    assert_eq!(
        write_recovery_artifact(&document, workspace.path()).unwrap(),
        1
    );

    let mut restarted = load_document(workspace.path(), &config).unwrap();
    let recovered = recover_dirty_pages(&mut restarted, workspace.path()).unwrap();
    assert_eq!(recovered, vec![key.clone()]);
    assert_eq!(restarted.get_page(&key).unwrap().line_ending, style);

    save_page(&mut restarted, &key, workspace.path(), &config).unwrap();

    assert_eq!(
        read_bytes(&path),
        style.apply("- one\n- Plain edited\n").into_owned()
    );
}

/// A page as written by 0.177 after a CRLF paste: the pasted block text
/// `a\r\nb` was joined with LF, so `\r\n` appears only inside that block.
const LEGACY_MIXED_SOURCE: &str = "- first\n- a\r\n  b\n- last\n";

fn append_to_block(document: &mut Document, key: &PageKey, text: &str, suffix: &str) {
    let block_id = document
        .blocks_for_page(key)
        .into_iter()
        .find(|block| block.text_content() == text)
        .map(|block| block.id)
        .unwrap_or_else(|| panic!("block {text:?}"));
    let block = document.get_block_mut(&block_id).unwrap();
    let end = block.text_content().len();
    block.insert_text(end, suffix);
    document.mark_page_dirty(key);
}

fn assert_no_carriage_return_in_blocks(document: &Document, key: &PageKey) {
    for block in document.blocks_for_page(key) {
        assert!(
            !block.text_content().contains('\r'),
            "block text must not contain \r: {:?}",
            block.text_content()
        );
    }
}

fn assert_uniform_native_line_endings(bytes: &str) {
    assert!(!bytes.contains("\r\r\n"), "file contains \r\r\n: {bytes:?}");
    let lf_only = bytes.replace("\r\n", "\n");
    assert!(!lf_only.contains('\r'), "stray \r in file: {bytes:?}");
    assert_eq!(bytes, native().apply(&lf_only), "mixed line endings");
}

#[test]
fn legacy_mixed_page_loads_without_carriage_returns_in_block_text() {
    let workspace = tempfile::tempdir().unwrap();
    let path = write_page(workspace.path(), "Legacy", LEGACY_MIXED_SOURCE);

    let page_file = PageFile::load_from_file(&path).unwrap();
    assert_eq!(page_file.line_ending, native());
    assert!(!page_file.to_markdown().contains('\r'));

    let document = load_document(workspace.path(), &AppConfig::default()).unwrap();
    let key = PageKey::from_name("Legacy");
    let mut texts: Vec<String> = document
        .blocks_for_page(&key)
        .into_iter()
        .map(|block| block.text_content().to_string())
        .collect();
    texts.sort();
    assert_eq!(texts, vec!["a\nb", "first", "last"]);
    assert_no_carriage_return_in_blocks(&document, &key);
}

#[test]
fn legacy_mixed_page_is_saved_uniformly_native_after_an_edit() {
    let workspace = tempfile::tempdir().unwrap();
    let path = write_page(workspace.path(), "Legacy", LEGACY_MIXED_SOURCE);
    let config = AppConfig::default();
    let key = PageKey::from_name("Legacy");

    let mut document = load_document(workspace.path(), &config).unwrap();
    append_to_block(&mut document, &key, "last", " edited");
    save_page(&mut document, &key, workspace.path(), &config).unwrap();

    let bytes = read_bytes(&path);
    assert_uniform_native_line_endings(&bytes);
    assert_eq!(bytes, native().apply("- first\n- a\n  b\n- last edited\n"));
}

#[test]
fn legacy_mixed_page_from_recovery_snapshot_is_saved_uniformly_native() {
    let workspace = tempfile::tempdir().unwrap();
    let path = write_page(workspace.path(), "Legacy", LEGACY_MIXED_SOURCE);
    let config = AppConfig::default();
    let key = PageKey::from_name("Legacy");

    let artifact_path = recovery_artifact_path_for_tests(workspace.path());
    std::fs::create_dir_all(artifact_path.parent().unwrap()).unwrap();
    let artifact = serde_json::json!({
        "version": 1,
        "pages": [{
            "key": key.as_str(),
            "display_name": "Legacy",
            "markdown": "- first\n- a\r\n  b\n- last edited\n",
        }],
    });
    std::fs::write(&artifact_path, serde_json::to_vec(&artifact).unwrap()).unwrap();

    let mut restarted = load_document(workspace.path(), &config).unwrap();
    let recovered = recover_dirty_pages(&mut restarted, workspace.path()).unwrap();
    assert_eq!(recovered, vec![key.clone()]);
    assert_eq!(restarted.get_page(&key).unwrap().line_ending, native());
    assert_no_carriage_return_in_blocks(&restarted, &key);

    save_page(&mut restarted, &key, workspace.path(), &config).unwrap();

    let bytes = read_bytes(&path);
    assert_uniform_native_line_endings(&bytes);
    assert_eq!(bytes, native().apply("- first\n- a\n  b\n- last edited\n"));
}
