//! `Enter` and `Shift+Enter` on a date in Quick Open
//! (`spec/68-quickopen-content-search.md` §5.2 and §5.3).

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use super::*;
use crate::core::config::{AppConfig, PersistenceConfig};
use crate::core::document::{Block, PageKey, PageOrigin};
use crate::core::view_state::ViewTarget;
use crate::ui::input::NormalizedModifiers;

pub(super) const DAY_KEY: &str = "2025_02_03";
const DAY_TITLE: &str = "03.02.2025";

pub(super) struct Fixture {
    pub(super) executor: CommandExecutor,
    pub(super) runtime: AppRuntimeState,
    index: Rc<RefCell<LinkIndex>>,
    workspace: tempfile::TempDir,
    pub(super) picker: QuickOpenState,
}

impl Fixture {
    /// An open `Start` page next to the given pages.
    pub(super) fn new(pages: &[(&str, &str)]) -> Self {
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(index.clone(), 1000);
        executor.set_persistence_context(
            "workspace".into(),
            PersistenceConfig {
                journal_title_template: "%d.%m.%Y".to_string(),
                ..PersistenceConfig::default()
            },
        );
        for (name, text) in [("Start", "start")].iter().chain(pages) {
            executor.document.get_or_create_page(name.to_string());
            let block = Block::with_text(text);
            let id = block.id;
            executor.document.insert_block(block);
            executor
                .document
                .add_root_block_to_page(&PageKey::from_name(name), id);
        }
        index.borrow_mut().rebuild_from_document(&executor.document);
        assert!(
            executor
                .execute(Command::OpenPageByName {
                    query: "Start".into()
                })
                .success
        );
        let mut config = AppConfig::load_from_path(Path::new(
            "/tmp/sinota-test-quick-open-date-nonexistent-config.toml",
        ));
        config.reload.enabled = false;
        let runtime =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        let mut picker = QuickOpenState::new(20);
        picker.open(&executor.document);
        Self {
            executor,
            runtime,
            index,
            workspace: tempfile::tempdir().unwrap(),
            picker,
        }
    }

    fn add_day(&mut self) {
        self.executor
            .document
            .get_or_create_page_with_key(PageKey::from_name(DAY_KEY), DAY_TITLE.to_string());
    }

    pub(super) fn query(&mut self, query: &str) {
        self.picker.set_input_with_index(
            query.to_string(),
            &self.executor.document,
            Some(&self.index.borrow()),
        );
    }

    pub(super) fn select(&mut self, wanted: impl Fn(&QuickOpenResult) -> bool) {
        for _ in 0..20 {
            if self.picker.selected_result().is_some_and(&wanted) {
                return;
            }
            self.picker.move_selection(1);
        }
        panic!("result not offered for {:?}", self.picker.input());
    }

    pub(super) fn enter(&mut self, shift: bool) {
        let key = NormalizedKey {
            code: NormalizedKeyCode::Enter,
            modifiers: NormalizedModifiers {
                shift,
                ..NormalizedModifiers::default()
            },
        };
        assert!(dispatch_quick_open_key_event(
            &key,
            &mut self.executor,
            &mut self.runtime,
            &self.index,
            &mut self.picker,
            self.workspace.path(),
        ));
        assert!(!self.picker.is_open());
    }

    fn page_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .executor
            .document
            .pages()
            .filter(|page| !page.is_default())
            .map(|page| page.key.as_str().to_string())
            .collect();
        keys.sort();
        keys
    }

    fn shown_target(&self, shift: bool) -> ViewTarget {
        if shift {
            assert_eq!(
                self.executor.current_view_target(),
                ViewTarget::SinglePage(PageKey::from_name("Start"))
            );
            self.executor.pane_state.reference().unwrap().target.clone()
        } else {
            self.executor.current_view_target()
        }
    }

    fn assert_day_opened(&self, shift: bool, pages: &[&str]) {
        assert_eq!(self.page_keys(), pages);
        assert_eq!(self.shown_target(shift), ViewTarget::JournalStream);
        let page = self
            .executor
            .document
            .get_page(&PageKey::from_name(DAY_KEY))
            .unwrap();
        assert_eq!(page.display_name, DAY_TITLE);
        assert!(matches!(page.origin, PageOrigin::LocalJournal));
    }
}

pub(super) fn is_create(result: &QuickOpenResult) -> bool {
    matches!(result, QuickOpenResult::CreateNewPage { .. })
}

#[test]
fn enter_on_an_existing_day_opens_it() {
    for shift in [false, true] {
        for query in ["2025-02-03", " 2025_02_03 "] {
            let mut fixture = Fixture::new(&[]);
            fixture.add_day();
            fixture.query(query);
            fixture.enter(shift);
            fixture.assert_day_opened(shift, &[DAY_KEY, "start"]);
        }
    }
}

#[test]
fn enter_on_the_create_row_creates_only_the_journal_day() {
    for shift in [false, true] {
        for query in ["2025-02-03", " 2025_02_03 "] {
            let mut fixture = Fixture::new(&[]);
            fixture.query(query);
            fixture.select(is_create);
            fixture.enter(shift);
            fixture.assert_day_opened(shift, &[DAY_KEY, "start"]);
        }
    }
}

#[test]
fn create_row_creates_the_day_next_to_a_normal_page_of_that_name() {
    for shift in [false, true] {
        let mut fixture = Fixture::new(&[("2025-02-03", "old")]);
        fixture.query("2025-02-03");
        fixture.select(is_create);
        fixture.enter(shift);
        fixture.assert_day_opened(shift, &["2025-02-03", DAY_KEY, "start"]);
    }
}

#[test]
fn enter_on_a_linked_day_without_page_creates_the_journal_day() {
    for shift in [false, true] {
        let mut fixture = Fixture::new(&[("Notes", "See [[2025-02-03]]")]);
        fixture.query("2025-02-03");
        assert!(matches!(
            fixture.picker.selected_result(),
            Some(QuickOpenResult::Page { .. })
        ));
        fixture.enter(shift);
        fixture.assert_day_opened(shift, &[DAY_KEY, "notes", "start"]);
    }
}

#[test]
fn normal_page_named_like_a_date_can_still_be_opened() {
    for shift in [false, true] {
        for day_exists in [false, true] {
            let mut fixture = Fixture::new(&[("2025-02-03", "old")]);
            if day_exists {
                fixture.add_day();
            }
            let before = fixture.page_keys();
            fixture.query("2025-02-03");
            fixture.select(|result| {
                matches!(
                    result,
                    QuickOpenResult::Page { page_key, .. } if page_key.as_str() == "2025-02-03"
                )
            });
            fixture.enter(shift);
            assert_eq!(
                fixture.shown_target(shift),
                ViewTarget::SinglePage(PageKey::from_name("2025-02-03"))
            );
            assert_eq!(fixture.page_keys(), before);
        }
    }
}

#[test]
fn enter_without_a_selected_result_never_creates_a_normal_page_for_a_date() {
    for shift in [false, true] {
        let mut fixture = Fixture::new(&[]);
        fixture.add_day();
        fixture.query("2025-02-03");
        fixture.picker.results.clear();
        assert!(fixture.picker.selected_result().is_none());
        fixture.enter(shift);
        fixture.assert_day_opened(shift, &[DAY_KEY, "start"]);
    }
}
