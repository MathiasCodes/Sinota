//! Recovered pages whose files took block IDs from each other while Sinota was
//! not running (`spec/96-file-reload.md` §3.3).

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::super::*;
use crate::core::document::{BlockId, BlockIdType, PageKey};
use crate::core::persistence::{recovery_artifact_path_for_tests, write_recovery_artifact};

const ID_A: &str = "11111111-1111-4111-8111-111111111111";
const ID_B: &str = "22222222-2222-4222-8222-222222222222";
const ID_C: &str = "33333333-3333-4333-8333-333333333333";

fn page_path(workspace: &Path, name: &str) -> PathBuf {
    workspace.join("pages").join(format!("{name}.md"))
}

fn write_page(workspace: &Path, name: &str, text: &str, id: &str) {
    fs::create_dir_all(workspace.join("pages")).unwrap();
    fs::write(
        page_path(workspace, name),
        format!("- {text}\n  id:: {id}\n"),
    )
    .unwrap();
}

fn rename_page(workspace: &Path, from: &str, to: &str) {
    fs::rename(page_path(workspace, from), page_path(workspace, to)).unwrap();
}

/// Give each of the pages `names` unsaved text and write the recovery artifact,
/// which lists them in this order. A page without a file is a new one.
fn leave_unsaved(workspace: &Path, names: &[&str]) {
    let mut document = load_document(workspace, &AppConfig::default()).unwrap();
    for name in names {
        let page_key = PageKey::from_name(name);
        if document.get_page(&page_key).is_none() {
            document.get_or_create_page((*name).to_string());
            let block_id = document.create_block_with_text("new");
            assert!(document.add_root_block_to_page(&page_key, block_id));
        }
        let block_id = document.get_page(&page_key).unwrap().root_blocks[0];
        let block = document.get_block_mut(&block_id).unwrap();
        block.insert_text(0, "unsaved ");
        document.mark_page_dirty(&page_key);
    }
    assert_eq!(
        write_recovery_artifact(&document, workspace).unwrap(),
        names.len()
    );

    let path = recovery_artifact_path_for_tests(workspace);
    let mut artifact: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    artifact["pages"]
        .as_array_mut()
        .unwrap()
        .sort_by_key(|page| {
            let key = PageKey::from_name(page["key"].as_str().unwrap());
            names
                .iter()
                .position(|name| PageKey::from_name(name) == key)
        });
    fs::write(&path, serde_json::to_vec(&artifact).unwrap()).unwrap();
}

fn open(workspace: &Path) -> WorkspaceOpenPreparation {
    prepare_workspace_open(workspace, &AppConfig::default()).unwrap()
}

fn assert_permanent_block(document: &Document, name: &str, id: &str, text: &str) {
    let page = document.get_page(&PageKey::from_name(name)).unwrap();
    assert!(!page.dirty, "{name} should be clean");
    let block = document.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(block.id, BlockId::from_str(id).unwrap(), "ID on {name}");
    assert_eq!(block.id_type, BlockIdType::Permanent);
    assert_eq!(block.text_content(), text);
}

/// One warning and one copy with the unsaved text for each of `names`.
fn assert_copies(preparation: &WorkspaceOpenPreparation, names_and_texts: &[(&str, &str)]) {
    let conflicts = &preparation.recovered_conflicts;
    assert_eq!(conflicts.len(), names_and_texts.len());
    for (conflict, (name, text)) in conflicts.iter().zip(names_and_texts) {
        assert_eq!(conflict.page_name, *name);
        assert!(conflict.copy.display_name.starts_with(name));
        let copy = fs::read_to_string(&conflict.copy.path).unwrap();
        assert_eq!(copy, format!("- {text}\n"));
    }
}

#[test]
fn swapped_files_keep_their_block_ids() {
    for order in [["A", "B"], ["B", "A"]] {
        let workspace = TempDir::new().unwrap();
        let root = workspace.path();
        write_page(root, "A", "a", ID_A);
        write_page(root, "B", "b", ID_B);
        leave_unsaved(root, &order);
        rename_page(root, "A", "tmp");
        rename_page(root, "B", "A");
        rename_page(root, "tmp", "B");

        let preparation = open(root);

        assert_permanent_block(&preparation.document, "A", ID_B, "b");
        assert_permanent_block(&preparation.document, "B", ID_A, "a");
        let text = |name: &str| {
            if name == "A" {
                "unsaved a"
            } else {
                "unsaved b"
            }
        };
        assert_copies(&preparation, &order.map(|name| (name, text(name))));
    }
}

#[test]
fn rotated_files_keep_their_block_ids() {
    for order in [["A", "B", "C"], ["C", "B", "A"]] {
        let workspace = TempDir::new().unwrap();
        let root = workspace.path();
        write_page(root, "A", "a", ID_A);
        write_page(root, "B", "b", ID_B);
        write_page(root, "C", "c", ID_C);
        leave_unsaved(root, &order);
        rename_page(root, "A", "tmp");
        rename_page(root, "B", "A");
        rename_page(root, "C", "B");
        rename_page(root, "tmp", "C");

        let preparation = open(root);

        assert_permanent_block(&preparation.document, "A", ID_B, "b");
        assert_permanent_block(&preparation.document, "B", ID_C, "c");
        assert_permanent_block(&preparation.document, "C", ID_A, "a");
        let text = |name: &str| match name {
            "A" => "unsaved a",
            "B" => "unsaved b",
            _ => "unsaved c",
        };
        assert_copies(&preparation, &order.map(|name| (name, text(name))));
    }
}

#[test]
fn chain_of_renamed_files_keeps_the_block_ids() {
    for order in [["A", "B"], ["B", "A"]] {
        let workspace = TempDir::new().unwrap();
        let root = workspace.path();
        write_page(root, "A", "a", ID_A);
        write_page(root, "B", "b", ID_B);
        leave_unsaved(root, &order);
        rename_page(root, "B", "C");
        rename_page(root, "A", "B");

        let preparation = open(root);

        let document = &preparation.document;
        assert!(document.get_page(&PageKey::from_name("A")).is_none());
        assert_permanent_block(document, "B", ID_A, "a");
        assert_permanent_block(document, "C", ID_B, "b");
        let text = |name: &str| {
            if name == "A" {
                "unsaved a"
            } else {
                "unsaved b"
            }
        };
        assert_copies(&preparation, &order.map(|name| (name, text(name))));
    }
}

#[test]
fn page_whose_copy_cannot_be_written_does_not_keep_others_from_loading() {
    let workspace = TempDir::new().unwrap();
    let root = workspace.path();
    // The name of the copy is too long for the file system.
    let long = "L".repeat(240);
    write_page(root, "A", "a", ID_A);
    write_page(root, "B", "b", ID_B);
    write_page(root, &long, "c", ID_C);
    leave_unsaved(root, &[&long, "A", "B"]);
    rename_page(root, "A", "tmp");
    rename_page(root, "B", "A");
    rename_page(root, "tmp", "B");
    write_page(root, &long, "changed", ID_C);

    let preparation = open(root);

    let document = &preparation.document;
    assert_permanent_block(document, "A", ID_B, "b");
    assert_permanent_block(document, "B", ID_A, "a");
    assert_copies(&preparation, &[("A", "unsaved a"), ("B", "unsaved b")]);
    let page = document.get_page(&PageKey::from_name(&long)).unwrap();
    assert!(page.dirty);
    let block = document.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(block.text_content(), "unsaved c");
}

#[test]
fn page_with_rejected_file_does_not_keep_others_from_loading() {
    let workspace = TempDir::new().unwrap();
    let root = workspace.path();
    write_page(root, "A", "a", ID_A);
    write_page(root, "B", "b", ID_B);
    write_page(root, "C", "c", ID_C);
    // `Draft` exists only in the artifact, so only the reload of `C` finds that
    // the alias is taken.
    leave_unsaved(root, &["C", "A", "B", "Draft"]);
    rename_page(root, "A", "tmp");
    rename_page(root, "B", "A");
    rename_page(root, "tmp", "B");
    fs::write(page_path(root, "C"), "alias:: Draft\n\n- changed\n").unwrap();

    let preparation = open(root);

    let document = &preparation.document;
    assert_permanent_block(document, "A", ID_B, "b");
    assert_permanent_block(document, "B", ID_A, "a");
    assert_copies(
        &preparation,
        &[("C", "unsaved c"), ("A", "unsaved a"), ("B", "unsaved b")],
    );
    let pending: Vec<bool> = preparation
        .recovered_conflicts
        .iter()
        .map(|conflict| conflict.reload_pending)
        .collect();
    assert_eq!(pending, [true, false, false]);
    assert!(document.get_page(&PageKey::from_name("C")).unwrap().dirty);
}
