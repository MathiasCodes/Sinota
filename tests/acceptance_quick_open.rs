use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::index::LinkIndex;
use sinota::ui::quick_open::QuickOpenState;
use std::cell::RefCell;
use std::rc::Rc;

/// S1 – Ctrl+K opens overlay (simulated via state)
#[test]
fn acceptance_s1_open_overlay() {
    let mut state = QuickOpenState::new(20);
    let doc = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000).document;

    assert!(!state.is_open());
    state.open(&doc);
    assert!(state.is_open());
    assert_eq!(state.input(), "");
    assert_eq!(state.selected, 0);
}

/// S2 – Filter and open existing page via Enter
#[test]
fn acceptance_s2_filter_and_open_existing() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let beta_key = sinota::core::document::PageKey::from_name("beta");
    exec.document.get_or_create_page("alpha".to_string());
    exec.document.get_or_create_page("beta".to_string());
    let beta_block = exec.document.create_block();
    exec.document.add_root_block_to_page(&beta_key, beta_block);

    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);
    for c in "be".chars() {
        state.insert_char(c, &exec.document);
    }
    let query = state.selected_query();
    let result = exec.execute(Command::OpenPageByName { query });
    assert!(result.success);

    let beta = exec.document.get_page_by_name("beta").unwrap();
    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode");
    assert_eq!(cursor.block_id, beta.root_blocks[0]);
    assert_eq!(cursor.byte_offset, 0);
}

/// S3 – Create new page when no match
#[test]
fn acceptance_s3_create_when_missing() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let mut state = QuickOpenState::new(20);
    state.open(&exec.document);
    for c in "zeta".chars() {
        state.insert_char(c, &exec.document);
    }

    let query = state.selected_query();
    let result = exec.execute(Command::OpenPageByName {
        query: query.clone(),
    });
    assert!(result.success);

    let page = exec.document.get_page_by_name(&query).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    let mode = exec.editor_mode();
    let cursor = mode.cursor().expect("Should be in Edit mode");
    assert_eq!(cursor.block_id, page.root_blocks[0]);
    assert_eq!(cursor.byte_offset, 0);
}

/// S4 – Escape closes overlay (simulated)
#[test]
fn acceptance_s4_escape_closes_overlay() {
    let mut state = QuickOpenState::new(20);
    let doc = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000).document;
    state.open(&doc);
    assert!(state.is_open());
    state.close();
    assert!(!state.is_open());
}
