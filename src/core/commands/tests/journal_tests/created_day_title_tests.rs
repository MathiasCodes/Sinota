//! A created journal day has the title of the user's template, as a loaded one
//! has, and an existing day keeps its title (`spec/95-persistence.md` §7.1).

use super::*;
use crate::core::config::PersistenceConfig;
use crate::core::document::{Page, PageOrigin};

const DEFAULT_TEMPLATE: &str = "%Y-%m-%d";
const DAY_KEY: &str = "2025_02_03";
const KEPT_TITLE: &str = "Kept title";

fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2025, 2, 3, 12, 0, 0).unwrap()
}

/// The day every command below creates or opens; it is also today.
fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2025, 2, 3).unwrap()
}

fn executor(template: &str) -> CommandExecutor {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();
    let config = PersistenceConfig {
        journal_title_template: template.to_string(),
        ..PersistenceConfig::default()
    };
    executor.set_persistence_context("workspace".into(), config);
    executor
}

/// Every command which can create a missing day, with what it needs before.
fn entry_commands() -> Vec<(&'static str, Command)> {
    let date = day();
    vec![
        ("plain", Command::OpenTodayJournal),
        ("plain", Command::OpenJournalDate { date }),
        ("plain", Command::OpenJournalAtDate { date }),
        ("plain", Command::JumpToJournalDate { date }),
        ("stream", Command::JumpToTodayAndEdit),
        ("plain", Command::ToggleJournalStream),
        ("anchor", Command::ToggleJournalStream),
        (
            "plain",
            Command::OpenPageByName {
                query: DAY_KEY.into(),
            },
        ),
        (
            "plain",
            Command::OpenPageByNameInReferencePane {
                query: DAY_KEY.into(),
                mount_alias: None,
            },
        ),
        ("link", Command::FollowLink),
        ("link", Command::FollowLinkInReferencePane),
    ]
}

fn prepare(executor: &mut CommandExecutor, setup: &str) {
    let yesterday = day().pred_opt().unwrap();
    match setup {
        // The stream shows an earlier day only.
        "stream" => {
            add_journal_page(&mut executor.document, yesterday);
            executor.view_mode = ViewMode::JournalStream {
                anchor_date: yesterday,
                loaded_range: DateRange::single(yesterday),
            };
        }
        // Leaving the stream opens the anchor day.
        "anchor" => {
            executor.view_mode = ViewMode::JournalStream {
                anchor_date: day(),
                loaded_range: DateRange::single(day()),
            };
        }
        "link" => {
            let block = executor.editor_mode.cursor().unwrap().block_id;
            executor.document.get_block_mut(&block).unwrap().text =
                TextBuffer::from_str(&format!("[[{DAY_KEY}]]"));
            executor.editor_mode = EditorMode::Edit {
                cursor: Cursor::new(block, 2),
                char_selection: None,
            };
        }
        _ => {}
    }
}

fn assert_created_with_title(template: &str) {
    let key = PageKey::from_name(DAY_KEY);
    let expected = format_journal_display_name(day(), template);
    for (setup, command) in entry_commands() {
        let entry = format!("{setup} {command:?}");
        let mut executor = executor(template);
        prepare(&mut executor, setup);
        assert!(executor.document.get_page(&key).is_none(), "{entry}");

        assert!(executor.execute(command).success, "{entry}");

        let page = executor
            .document
            .get_page(&key)
            .unwrap_or_else(|| panic!("day not created: {entry}"));
        assert_eq!(page.display_name, expected, "{entry}");
        assert!(page.dirty, "{entry}");
        assert!(page.local_path.is_none(), "{entry}");
        assert!(
            !matches!(page.origin, PageOrigin::Mounted { .. }),
            "{entry}"
        );
        assert_eq!(page.root_blocks.len(), 1, "{entry}");
        let block = executor.document.get_block(&page.root_blocks[0]).unwrap();
        assert_eq!(block.text_content(), "", "{entry}");
    }
}

#[test]
fn created_day_has_the_title_of_the_users_template() {
    assert_created_with_title(JOURNAL_DISPLAY_TEMPLATE);
}

#[test]
fn created_day_has_the_title_of_the_default_template() {
    assert_created_with_title(DEFAULT_TEMPLATE);
}

#[test]
fn opening_an_existing_day_keeps_its_title() {
    let key = PageKey::from_name(DAY_KEY);
    for (setup, command) in entry_commands() {
        let entry = format!("{setup} {command:?}");
        let debug = format!("{command:?}");
        let command_name = debug.split(' ').next().unwrap_or_default().to_string();
        let mut executor = executor(JOURNAL_DISPLAY_TEMPLATE);
        add_journal_page(&mut executor.document, day());
        executor.document.get_page_mut(&key).unwrap().display_name = KEPT_TITLE.to_string();
        prepare(&mut executor, setup);
        executor.document.clear_all_dirty_flags();
        let generation = executor.document.workspace_generation();

        assert!(executor.execute(command).success, "{entry}");

        let page = executor.document.get_page(&key).unwrap();
        assert_eq!(page.display_name, KEPT_TITLE, "{entry}");
        assert!(!page.dirty, "{entry}");
        // Opening into the reference pane takes blocks mutably, which raises
        // the generation whether or not anything changes.
        if !matches!(command_name.as_str(), "OpenPageByNameInReferencePane") {
            assert_eq!(
                executor.document.workspace_generation(),
                generation,
                "{entry}"
            );
        }
    }
}

/// A stored stream view whose block is gone falls back to its anchor day,
/// which may be gone too.
#[test]
fn stream_restore_fallback_titles_a_missing_day_and_keeps_an_existing_one() {
    let key = PageKey::from_name(DAY_KEY);
    let created = format_journal_display_name(day(), JOURNAL_DISPLAY_TEMPLATE);
    for (exists, expected) in [(false, created.as_str()), (true, KEPT_TITLE)] {
        let mut executor = executor(JOURNAL_DISPLAY_TEMPLATE);
        // Today exists, so entering the stream creates nothing else.
        add_journal_page(&mut executor.document, day().succ_opt().unwrap());
        executor.now_fn = || Utc.with_ymd_and_hms(2025, 2, 4, 12, 0, 0).unwrap();
        if exists {
            add_journal_page(&mut executor.document, day());
            executor.document.get_page_mut(&key).unwrap().display_name = KEPT_TITLE.to_string();
        }
        executor.view_mode = ViewMode::JournalStream {
            anchor_date: day(),
            loaded_range: DateRange::single(day()),
        };
        executor.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(BlockId::new(), 0),
            char_selection: None,
        };
        executor.save_current_view_state(0);
        executor.view_mode = ViewMode::single_page(PageKey::from_name(Page::DEFAULT_NAME));
        executor.document.clear_all_dirty_flags();

        assert!(executor.execute(Command::ToggleJournalStream).success);

        let page = executor.document.get_page(&key).unwrap();
        assert_eq!(page.display_name, expected);
        assert_eq!(page.dirty, !exists);
    }
}

/// A mount has no journal folder: loading its file gives the file name.
#[test]
fn a_date_link_in_a_mounted_page_keeps_the_name_as_title() {
    let mut executor = executor(JOURNAL_DISPLAY_TEMPLATE);
    prepare(&mut executor, "link");
    let source = PageKey::from_name(Page::DEFAULT_NAME);
    executor.document.get_page_mut(&source).unwrap().origin = PageOrigin::Mounted {
        mount_alias: "notes".to_string(),
        relative_path: "default.md".into(),
    };

    assert!(executor.execute(Command::FollowLink).success);

    let page = executor
        .document
        .get_page(&PageKey::from_name(DAY_KEY))
        .unwrap();
    assert_eq!(page.display_name, DAY_KEY);
    assert!(matches!(page.origin, PageOrigin::Mounted { .. }));
}
