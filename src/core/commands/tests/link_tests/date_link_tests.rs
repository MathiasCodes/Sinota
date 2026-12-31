//! A link to a date means the journal day, as in the link index
//! (`spec/65-link-navigation.md` §2.1 "Special case: Journal pages").

use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::{AppConfig, PersistenceConfig};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey, PageOrigin};
use crate::core::index::LinkIndex;
use crate::core::page_query::{PageMatchSource, PageQueryOptions, resolve_page_query_with_index};
use crate::core::view_mode::ViewMode;
use crate::core::view_state::ViewTarget;
use std::cell::RefCell;
use std::rc::Rc;

const DAY_KEY: &str = "2025_02_03";
const HYPHEN_NAME: &str = "2025-02-03";
const TEMPLATE: &str = "Day %d.%m.%Y";
const TITLE: &str = "Day 03.02.2025";
const LINKS: [&str; 4] = [
    "[[2025-02-03]]",
    "[[2025_02_03]]",
    "[[ 2025-02-03 ]]",
    "[[ 2025_02_03 ]]",
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Entry {
    Follow,
    FollowInReferencePane,
    OpenFirst,
}

const ENTRIES: [Entry; 3] = [
    Entry::Follow,
    Entry::FollowInReferencePane,
    Entry::OpenFirst,
];

/// An executor on the page `Source`, whose only block is `text`.
fn executor(text: &str) -> (CommandExecutor, BlockId) {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let config = PersistenceConfig {
        journal_title_template: TEMPLATE.to_string(),
        ..PersistenceConfig::default()
    };
    executor.set_persistence_context("workspace".into(), config);
    let block = add_page(&mut executor, "Source", text);
    executor.view_mode = ViewMode::single_page(PageKey::from_name("Source"));
    (executor, block)
}

fn add_page(executor: &mut CommandExecutor, name: &str, text: &str) -> BlockId {
    let key = executor
        .document
        .get_or_create_page(name.to_string())
        .key
        .clone();
    let block = executor.document.create_block_with_text(text);
    executor.document.add_root_block_to_page(&key, block);
    block
}

/// Add one of [`RIVALS`] with its only block, which is a property block for the
/// alias.
fn add_rival(executor: &mut CommandExecutor, name: &str, text: &str) -> BlockId {
    let is_alias = text.starts_with("alias:: ");
    let block = if is_alias {
        let key = executor
            .document
            .get_or_create_page(name.to_string())
            .key
            .clone();
        executor.document.add_property_block(&key, text).unwrap()
    } else {
        add_page(executor, name, text)
    };
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    if is_alias {
        for query in [HYPHEN_NAME, DAY_KEY] {
            let resolution = resolve_page_query_with_index(
                &executor.document,
                Some(&executor.link_index.borrow()),
                query,
                PageQueryOptions::default(),
            );
            let selected = resolution.selected.unwrap();
            assert_eq!(selected.page_key, PageKey::from_name(name), "{query}");
            assert_eq!(selected.source, PageMatchSource::Alias, "{query}");
        }
    }
    block
}

fn assert_rival_unchanged(
    executor: &CommandExecutor,
    name: &str,
    block: BlockId,
    text: &str,
    case: &str,
) {
    let page = executor
        .document
        .get_page(&PageKey::from_name(name))
        .unwrap();
    assert_eq!(page.root_blocks, [block], "{case}");
    let block = executor.document.get_block(&block).unwrap();
    assert_eq!(block.text_content(), text, "{case}");
}

fn add_day(executor: &mut CommandExecutor) {
    executor
        .document
        .get_or_create_page_with_key(PageKey::from_name(DAY_KEY), "Kept title".to_string());
    let block = executor.document.create_block_with_text("day");
    executor
        .document
        .add_root_block_to_page(&PageKey::from_name(DAY_KEY), block);
}

fn follow(executor: &mut CommandExecutor, block: BlockId, entry: Entry) {
    let command = match entry {
        Entry::OpenFirst => {
            executor.editor_mode = EditorMode::Select {
                selected_block: Some(block),
                multi_block_selection: None,
                table_row_selection: None,
            };
            Command::OpenFirstLink
        }
        Entry::Follow | Entry::FollowInReferencePane => {
            executor.editor_mode = EditorMode::Edit {
                cursor: Cursor::new(block, 3),
                char_selection: None,
            };
            if entry == Entry::Follow {
                Command::FollowLink
            } else {
                Command::FollowLinkInReferencePane
            }
        }
    };
    assert!(executor.execute(command).success, "{entry:?}");
}

fn assert_opened(executor: &CommandExecutor, entry: Entry, key: &str, case: &str) {
    let key = PageKey::from_name(key);
    if entry == Entry::FollowInReferencePane {
        assert_eq!(
            executor.pane_state.reference().unwrap().target,
            ViewTarget::SinglePage(key),
            "{case}"
        );
    } else {
        assert_eq!(executor.view_mode, ViewMode::single_page(key), "{case}");
    }
}

fn page_keys(executor: &CommandExecutor) -> Vec<String> {
    let mut keys: Vec<String> = executor
        .document
        .pages()
        .map(|page| page.key.as_str().to_string())
        .collect();
    keys.sort();
    keys
}

/// Pages which the ordinary lookup of the link text would find.
const RIVALS: [(&str, &str); 4] = [
    ("", ""),
    (HYPHEN_NAME, "normal page"),
    ("Other", "alias:: 2025-02-03, 2025_02_03"),
    ("Meeting 2025-02-03 and 2025_02_03", "meeting"),
];

#[test]
fn a_date_link_opens_the_existing_day_and_changes_nothing() {
    for link in LINKS {
        for entry in ENTRIES {
            for (rival, rival_text) in RIVALS {
                let case = format!("{link} {entry:?} {rival}");
                let (mut executor, block) = executor(link);
                let rival_block =
                    (!rival.is_empty()).then(|| add_rival(&mut executor, rival, rival_text));
                add_day(&mut executor);
                executor.document.clear_all_dirty_flags();
                let pages = page_keys(&executor);

                follow(&mut executor, block, entry);

                assert_opened(&executor, entry, DAY_KEY, &case);
                assert_eq!(page_keys(&executor), pages, "{case}");
                assert!(executor.document.get_dirty_pages().is_empty(), "{case}");
                if let Some(block) = rival_block {
                    assert_rival_unchanged(&executor, rival, block, rival_text, &case);
                }
                assert!(executor.status_alert.is_none(), "{case}");
            }
        }
    }
}

#[test]
fn a_date_link_creates_the_missing_day_only() {
    for link in LINKS {
        for entry in ENTRIES {
            for (rival, rival_text) in RIVALS {
                let case = format!("{link} {entry:?} {rival}");
                let (mut executor, block) = executor(link);
                let rival_block =
                    (!rival.is_empty()).then(|| add_rival(&mut executor, rival, rival_text));
                executor.document.clear_all_dirty_flags();
                let mut pages = page_keys(&executor);
                pages.push(DAY_KEY.to_string());
                pages.sort();

                follow(&mut executor, block, entry);

                assert_opened(&executor, entry, DAY_KEY, &case);
                assert_eq!(page_keys(&executor), pages, "{case}");
                let day = executor
                    .document
                    .get_page(&PageKey::from_name(DAY_KEY))
                    .unwrap();
                assert_eq!(day.display_name, TITLE, "{case}");
                assert!(matches!(day.origin, PageOrigin::LocalJournal), "{case}");
                assert_eq!(day.root_blocks.len(), 1, "{case}");
                assert_eq!(executor.document.get_dirty_pages().len(), 1, "{case}");
                if let Some(block) = rival_block {
                    assert_rival_unchanged(&executor, rival, block, rival_text, &case);
                }
                assert!(executor.status_alert.is_none(), "{case}");
            }
        }
    }
}

fn mounted_executor(link: &str) -> (CommandExecutor, BlockId) {
    let (mut executor, block) = executor(link);
    executor
        .document
        .get_page_mut(&PageKey::from_name("Source"))
        .unwrap()
        .origin = PageOrigin::Mounted {
        mount_alias: "kb".to_string(),
        relative_path: "Source.md".into(),
    };
    (executor, block)
}

#[test]
fn a_date_link_in_a_mounted_page_opens_the_existing_day() {
    for link in LINKS {
        for entry in ENTRIES {
            let case = format!("{link} {entry:?}");
            let (mut executor, block) = mounted_executor(link);
            add_page(&mut executor, HYPHEN_NAME, "normal page");
            add_day(&mut executor);
            executor.document.clear_all_dirty_flags();

            follow(&mut executor, block, entry);

            assert_opened(&executor, entry, DAY_KEY, &case);
            assert!(executor.document.get_dirty_pages().is_empty(), "{case}");
        }
    }
}

#[test]
fn a_date_link_in_a_mounted_page_is_a_plain_name_without_the_day() {
    for entry in ENTRIES {
        // A page of that name is looked up.
        let (mut executor, block) = mounted_executor("[[2025-02-03]]");
        add_page(&mut executor, HYPHEN_NAME, "normal page");
        let pages = page_keys(&executor);
        follow(&mut executor, block, entry);
        assert_opened(&executor, entry, HYPHEN_NAME, "lookup");
        assert_eq!(page_keys(&executor), pages);

        // Else it is created in the same mount.
        let (mut executor, block) = mounted_executor("[[2025-02-03]]");
        follow(&mut executor, block, entry);
        assert_opened(&executor, entry, HYPHEN_NAME, "create");
        let page = executor
            .document
            .get_page(&PageKey::from_name(HYPHEN_NAME))
            .unwrap();
        assert!(matches!(
            &page.origin,
            PageOrigin::Mounted { mount_alias, .. } if mount_alias == "kb"
        ));
        assert!(
            executor
                .document
                .get_page(&PageKey::from_name(DAY_KEY))
                .is_none()
        );
    }
}

#[test]
fn an_impossible_date_is_an_ordinary_page_name() {
    for entry in ENTRIES {
        let (mut executor, block) = executor("[[2025-02-30]]");
        follow(&mut executor, block, entry);

        assert_opened(&executor, entry, "2025-02-30", "impossible date");
        assert!(
            executor
                .document
                .get_page(&PageKey::from_name("2025_02_30"))
                .is_none()
        );
    }
}

#[test]
fn saving_after_a_date_link_writes_the_journal_file_only() {
    for entry in ENTRIES {
        let workspace = tempfile::tempdir().unwrap();
        let config = AppConfig::default();
        let (mut executor, block) = executor("[[2025-02-03]]");
        executor.document.clear_all_dirty_flags();

        follow(&mut executor, block, entry);
        crate::core::persistence::save_dirty_pages(
            &mut executor.document,
            workspace.path(),
            &config,
        )
        .unwrap();

        let files = |directory: &str| -> Vec<String> {
            std::fs::read_dir(workspace.path().join(directory))
                .map(|entries| {
                    entries
                        .map(|file| file.unwrap().file_name().into_string().unwrap())
                        .collect()
                })
                .unwrap_or_default()
        };
        assert_eq!(
            files(&config.persistence.journal_directory),
            [format!("{DAY_KEY}.md")],
            "{entry:?}"
        );
        assert!(
            files(&config.persistence.pages_directory).is_empty(),
            "{entry:?}"
        );
    }
}
