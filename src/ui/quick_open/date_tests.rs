//! A date in Quick Open means the journal day
//! (`spec/68-quickopen-content-search.md` §4.3 and §4.6, AC-QO20a).

use super::*;
use crate::core::document::Block;

const DAY_KEY: &str = "2025_02_03";
const DATE_QUERIES: [&str; 4] = ["2025-02-03", "2025_02_03", "  2025-02-03 ", " 2025_02_03  "];

fn add_page(document: &mut Document, name: &str, text: &str) {
    document.get_or_create_page(name.to_string());
    let block = Block::with_text(text);
    let id = block.id;
    document.insert_block(block);
    document.add_root_block_to_page(&PageKey::from_name(name), id);
}

fn add_day(document: &mut Document, title: &str) {
    document.get_or_create_page_with_key(PageKey::from_name(DAY_KEY), title.to_string());
}

fn search(document: &Document, query: &str) -> QuickOpenState {
    let mut index = LinkIndex::new();
    index.rebuild_from_document(document);
    let mut state = QuickOpenState::new(20);
    state.set_input_with_index(query.to_string(), document, Some(&index));
    state
}

fn page_keys(state: &QuickOpenState) -> Vec<&str> {
    state
        .results
        .iter()
        .filter_map(|result| match result {
            QuickOpenResult::Page { page_key, .. } => Some(page_key.as_str()),
            _ => None,
        })
        .collect()
}

fn offers_create(state: &QuickOpenState) -> bool {
    state
        .results
        .iter()
        .any(|result| matches!(result, QuickOpenResult::CreateNewPage { .. }))
}

fn assert_day_first(state: &QuickOpenState, context: &str) {
    assert!(
        matches!(
            state.results.first(),
            Some(QuickOpenResult::Page { page_key, tier: 0, .. }) if page_key.as_str() == DAY_KEY
        ),
        "{context}: {:?}",
        state.results
    );
}

#[test]
fn existing_day_is_first_and_nothing_is_offered() {
    for title in ["2025-02-03", "Monday, 3 February 2025"] {
        let mut document = Document::new();
        add_day(&mut document, title);
        add_page(&mut document, "Meeting 2025-02-03", "a");
        add_page(&mut document, "2025-02-03", "b");
        document.get_or_create_page("Aliased".to_string());
        document.add_property_block(
            &PageKey::from_name("Aliased"),
            "alias:: 2025-02-03, 2025_02_03",
        );
        for query in DATE_QUERIES {
            let state = search(&document, query);
            assert_day_first(&state, &format!("{title} / {query:?}"));
            assert!(!offers_create(&state), "{title} / {query:?}");
            assert!(
                page_keys(&state).contains(&"aliased"),
                "{title} / {query:?}: {:?}",
                state.results
            );
        }
    }
}

#[test]
fn existing_day_stays_first_when_results_are_limited() {
    let mut document = Document::new();
    add_day(&mut document, "Monday");
    add_page(&mut document, "2025-02-03", "a");
    let mut state = QuickOpenState::with_tasks(1, true, "2025-02-03 tasks".to_string());
    state.set_input("2025-02-03".to_string(), &document);
    assert_day_first(&state, "limit");
}

#[test]
fn month_in_either_form_is_a_prefix_match() {
    let mut document = Document::new();
    add_day(&mut document, "Monday");
    for query in ["2025-02", "2025_02"] {
        let state = search(&document, query);
        assert!(
            matches!(
                state.results.first(),
                Some(QuickOpenResult::Page { page_key, tier: 1, .. })
                    if page_key.as_str() == DAY_KEY
            ),
            "{query}: {:?}",
            state.results
        );
    }
}

#[test]
fn missing_day_is_offered_although_a_normal_page_has_the_date_as_name() {
    let mut document = Document::new();
    add_page(&mut document, "2025-02-03", "a");
    for query in DATE_QUERIES {
        let state = search(&document, query);
        assert!(offers_create(&state), "{query:?}");
    }
    assert_eq!(page_keys(&search(&document, "2025-02-03")), ["2025-02-03"]);
}

#[test]
fn linked_day_without_page_is_found() {
    let mut document = Document::new();
    add_page(&mut document, "Notes", "See [[2025-02-03]]");
    for query in DATE_QUERIES {
        let state = search(&document, query);
        assert_day_first(&state, query);
        assert!(offers_create(&state), "{query:?}");
    }
}

#[test]
fn impossible_date_is_a_plain_name() {
    let mut document = Document::new();
    add_day(&mut document, "Monday");
    let state = search(&document, "2025-02-30");
    assert!(page_keys(&state).is_empty());
    assert!(offers_create(&state));
    add_page(&mut document, "2025-02-30", "a");
    assert!(!offers_create(&search(&document, "2025-02-30")));
}
