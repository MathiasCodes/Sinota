//! Pages replaced together (`spec/96-file-reload.md` §3.3).

use std::path::Path;

use super::super::*;
use crate::core::config::AppConfig;
use crate::core::document::Document;
use crate::core::persistence::load_document;

const FIRST: &str = "11111111-1111-4111-8111-111111111111";
const SECOND: &str = "22222222-2222-4222-8222-222222222222";

fn content(alias: &str, id: &str) -> String {
    format!("alias:: {alias}\n\n- text\n  id:: {id}\n")
}

/// The pages `a` and `b`, loaded, whose files then swap their content.
fn swapped() -> (tempfile::TempDir, Document, AppConfig, [PageKey; 2]) {
    let workspace = tempfile::tempdir().unwrap();
    let pages = workspace.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(pages.join("A.md"), content("uno", FIRST)).unwrap();
    std::fs::write(pages.join("B.md"), content("duo", SECOND)).unwrap();
    let config = AppConfig::load_from_path(Path::new("/tmp/sinota-test-group-none.toml"));
    let document = load_document(workspace.path(), &config).unwrap();
    std::fs::write(pages.join("A.md"), content("duo", SECOND)).unwrap();
    std::fs::write(pages.join("B.md"), content("uno", FIRST)).unwrap();
    let keys = [PageKey::from_name("a"), PageKey::from_name("b")];
    (workspace, document, config, keys)
}

fn assert_page(document: &Document, key: &PageKey, alias: &str, id: &str) {
    let id = BlockId::from_uuid(uuid::Uuid::parse_str(id).unwrap());
    assert!(
        document
            .get_block(&id)
            .is_some_and(|block| block.is_permanent())
    );
    assert_eq!(document.find_page_of_block(&id).unwrap().key, *key);
    assert_eq!(
        document.get_aliases_for_lookup(key),
        [PageKey::from_name(alias)]
    );
}

#[test]
fn swapped_ids_and_aliases_move_to_the_other_page() {
    let (workspace, mut document, config, keys) = swapped();

    reload_pages(&mut document, &keys, workspace.path(), None, &config).unwrap();

    assert_page(&document, &keys[0], "duo", SECOND);
    assert_page(&document, &keys[1], "uno", FIRST);
}

#[test]
fn one_page_alone_cannot_take_the_alias_of_another() {
    let (workspace, mut document, config, keys) = swapped();

    let result = reload_page(&mut document, &keys[0], workspace.path(), None, &config);

    assert!(matches!(result, Err(ReloadError::DuplicateConflict(_))));
}

#[test]
fn failure_of_one_page_leaves_the_document_unchanged() {
    let (workspace, mut document, config, keys) = swapped();
    std::fs::write(workspace.path().join("pages/B.md"), [0xff]).unwrap();

    let result = reload_pages(&mut document, &keys, workspace.path(), None, &config);

    assert!(result.is_err());
    assert_page(&document, &keys[0], "uno", FIRST);
    assert_page(&document, &keys[1], "duo", SECOND);
}

#[test]
fn owners_of_a_swapped_file_are_stale() {
    let (workspace, document, config, keys) = swapped();
    let path = workspace.path().join("pages/A.md");

    let owners = find_stale_owners(&document, &keys[0], &path, workspace.path(), &config);

    assert_eq!(owners.present, [keys[1].clone()]);
    assert!(owners.gone.is_empty());
}
