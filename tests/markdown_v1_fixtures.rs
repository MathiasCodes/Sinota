//! Executable expectations for task 188A's Markdown v1 fixtures.
//!
//! Native fixtures: every "Required logical interpretation" of the catalogue
//! (`tests/fixtures/markdown-v1/README.md`) is asserted explicitly, and each
//! fixture goes through `PageFile::save_to_file` / `PageFile::load_from_file`
//! on disk. Foreign fixtures record what the tolerant parser loads and what
//! one save writes; the Alpha does not guard saves of foreign Markdown.
//! Backlink and task semantics are covered by the tests the catalogue names.

use sinota::core::document::{BlockId, BlockType, PageKey};
use sinota::core::markdown::parser::parse_markdown_file_for_normal_page;
use sinota::core::persistence::{PageFile, StoredBlock, display_name_from_filename, page_filename};
use std::fs;
use std::path::{Path, PathBuf};

const ID: &str = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";

fn fixture_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/markdown-v1")
        .join(relative)
}

/// Copies a fixture into a temporary directory under its own file name and
/// returns the directory guard with the copy's path.
fn isolated_copy(relative: &str) -> (tempfile::TempDir, PathBuf) {
    let source = fixture_path(relative);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(source.file_name().unwrap());
    fs::copy(&source, &path).unwrap();
    (dir, path)
}

/// Line-ending-neutral view; line endings are covered by
/// `src/core/persistence/line_ending_tests.rs`.
fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn load(relative: &str) -> PageFile {
    let (_dir, path) = isolated_copy(relative);
    PageFile::load_from_file(&path).unwrap()
}

/// Order-preserving semantic view of a loaded page: no temporary block IDs.
#[derive(Debug, PartialEq, Eq)]
struct Node {
    property: bool,
    text: String,
    permanent_id: Option<BlockId>,
    collapsed: bool,
    children: Vec<Node>,
}

fn node(file: &PageFile, id: &BlockId) -> Node {
    let block = &file.blocks[id];
    Node {
        property: block.block_type == BlockType::Property,
        text: block.text.clone(),
        permanent_id: file.permanent_block_ids.contains(id).then_some(*id),
        collapsed: block.collapsed,
        children: block.children.iter().map(|c| node(file, c)).collect(),
    }
}

fn semantics(file: &PageFile) -> Vec<Node> {
    file.page
        .root_blocks
        .iter()
        .map(|id| node(file, id))
        .collect()
}

fn root(file: &PageFile, index: usize) -> &StoredBlock {
    &file.blocks[&file.page.root_blocks[index]]
}

fn child<'a>(file: &'a PageFile, block: &StoredBlock, index: usize) -> &'a StoredBlock {
    &file.blocks[&block.children[index]]
}

fn root_id(file: &PageFile, index: usize) -> BlockId {
    file.page.root_blocks[index]
}

fn permanent_id() -> BlockId {
    BlockId::from_str(ID).unwrap()
}

const NATIVE_FIXTURES: [&str; 10] = [
    "pages/Hierarchy.md",
    "pages/Numbered List.md",
    "pages/Properties and Links.md",
    "pages/Reserved Metadata.md",
    "pages/Tasks.md",
    "pages/Fenced Code.md",
    "pages/Empty.md",
    "pages/Work%2FAlpha.md",
    "pages/Literal%252FSlug.md",
    "pages/Unicode.md",
];

#[test]
fn native_v1_fixtures_round_trip_through_the_disk_with_stable_semantics() {
    let mut cases: Vec<&str> = NATIVE_FIXTURES.to_vec();
    cases.push("journals/2026_10_27.md");

    for relative in cases {
        let (dir, path) = isolated_copy(relative);
        let original = fs::read(&path).unwrap();
        let loaded = PageFile::load_from_file(&path).unwrap();
        assert_eq!(
            original,
            fs::read(&path).unwrap(),
            "load_from_file does not write: {relative}"
        );
        let before = semantics(&loaded);

        let first_path = dir.path().join("out-1.md");
        loaded.save_to_file(&first_path).unwrap();
        let first_bytes = fs::read(&first_path).unwrap();
        let reloaded = load_as(&first_path, &path);
        assert_eq!(
            before,
            semantics(&reloaded),
            "semantic round trip: {relative}"
        );
        assert_eq!(reloaded.page.display_name, loaded.page.display_name);

        let second_path = dir.path().join("out-2.md");
        reloaded.save_to_file(&second_path).unwrap();
        assert_eq!(
            first_bytes,
            fs::read(&second_path).unwrap(),
            "idempotent serialisation: {relative}"
        );
    }
}

/// Loads `content_path` as if it had the file name of `named_like`, because the
/// page identity (journal or normal page) comes from the file name.
fn load_as(content_path: &Path, named_like: &Path) -> PageFile {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(named_like.file_name().unwrap());
    fs::copy(content_path, &path).unwrap();
    PageFile::load_from_file(&path).unwrap()
}

#[test]
fn native_fixtures_are_saved_unchanged_except_the_reserved_metadata_normalisation() {
    for relative in NATIVE_FIXTURES.iter().chain(&["journals/2026_10_27.md"]) {
        if *relative == "pages/Reserved Metadata.md" {
            continue;
        }
        let loaded = load(relative);
        let original = fs::read_to_string(fixture_path(relative)).unwrap();
        let expected = lf(&original);
        assert_eq!(
            lf(&loaded.to_file_content()),
            expected,
            "canonical form: {relative}"
        );
    }
}

#[test]
fn hierarchy_fixture_interpretation() {
    let file = load("pages/Hierarchy.md");
    assert_eq!(file.page.root_blocks.len(), 2);
    let first = root(&file, 0);
    assert_eq!(first.text, "Root\nSecond line of root");
    assert_eq!(first.children.len(), 2);
    let first_child = child(&file, first, 0);
    assert_eq!(first_child.text, "First child");
    assert_eq!(first_child.children.len(), 1);
    assert_eq!(child(&file, first_child, 0).text, "Grandchild");
    assert!(child(&file, first_child, 0).children.is_empty());
    let second_child = child(&file, first, 1);
    assert_eq!(second_child.text, "Second child\nChild continuation");
    assert!(second_child.children.is_empty());
    assert_eq!(root(&file, 1).text, "Next root");
    assert!(root(&file, 1).children.is_empty());
}

#[test]
fn numbered_list_fixture_keeps_the_numbering_lines_as_text() {
    let file = load("pages/Numbered List.md");
    assert_eq!(file.page.root_blocks.len(), 3);
    let property = root(&file, 0);
    assert_eq!(property.block_type, BlockType::Property);
    assert_eq!(property.text, "list:: numbered");
    let owner = root(&file, 1);
    assert_eq!(owner.text, "Shopping\nlist:: numbered");
    assert_eq!(child(&file, owner, 0).text, "Milk");
    assert_eq!(child(&file, owner, 1).text, "Bread");
    assert_eq!(root(&file, 2).text, "Steps");
}

#[test]
fn properties_and_links_fixture_interpretation() {
    let file = load("pages/Properties and Links.md");
    assert_eq!(file.page.root_blocks.len(), 5);
    let frontmatter: Vec<_> = (0..3)
        .map(|i| {
            (
                root(&file, i).block_type.clone(),
                root(&file, i).text.as_str(),
            )
        })
        .collect();
    assert_eq!(
        frontmatter,
        [
            (BlockType::Property, "tags:: project, notes"),
            (BlockType::Property, "alias:: Alias One, Alias Two"),
            (BlockType::Property, "status:: active"),
        ]
    );
    let referenced = root(&file, 3);
    assert_eq!(
        referenced.text,
        "Referenced block links to [[Work/Alpha]]\nowner:: Alice\ncustom:: untouched"
    );
    assert!(referenced.collapsed);
    assert_eq!(file.permanent_block_ids.len(), 1);
    assert!(file.permanent_block_ids.contains(&root_id(&file, 3)));
    assert_eq!(root_id(&file, 3), permanent_id());
    assert_eq!(root(&file, 4).text, format!("Link to (({ID}))"));
    assert!(!root(&file, 4).collapsed);
}

#[test]
fn reserved_metadata_fixture_interpretation_and_false_state_normalisation() {
    let file = load("pages/Reserved Metadata.md");
    assert_eq!(file.page.root_blocks.len(), 3);
    assert_eq!(
        root(&file, 0).text,
        "Block with valid permanent ID\nowner:: Alice"
    );
    assert!(root(&file, 0).collapsed);
    assert_eq!(root_id(&file, 0), permanent_id());
    assert_eq!(
        root(&file, 1).text,
        format!(
            "Block with unrecognised metadata-shaped text\nid:: not-a-uuid\nID:: {ID}\nCollapsed:: true"
        )
    );
    assert!(!root(&file, 1).collapsed);
    assert!(!file.permanent_block_ids.contains(&root_id(&file, 1)));
    assert_eq!(
        root(&file, 2).text,
        "Block with explicit non-collapsed state"
    );
    assert!(!root(&file, 2).collapsed);
    assert_eq!(file.permanent_block_ids.len(), 1);

    let saved = lf(&file.to_file_content());
    assert!(!saved.contains("collapsed:: false"));
    let expected = lf(&fs::read_to_string(fixture_path("pages/Reserved Metadata.md")).unwrap())
        .replace("  collapsed:: false\n", "");
    assert_eq!(saved, expected);
}

#[test]
fn tasks_fixture_interpretation() {
    let file = load("pages/Tasks.md");
    assert_eq!(file.page.root_blocks.len(), 4);
    let texts: Vec<&str> = (0..4).map(|i| root(&file, i).text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "TODO Review proposal\ndue:: 2026-10-27\npriority:: high",
            "TODO Submit expenses\ndue:: [[2026-10-27]]",
            "DOING Write release notes\npriority:: normal",
            "DONE Archive notes\npriority:: low",
        ]
    );
    // Due-date backlinks (plain: none, linked: one) and priority parsing are
    // asserted by `plain_due_never_creates_journal_backlinks_after_save_and_reload`
    // and `linked_due_backlinks_track_move_undo_redo_remove_and_persistence`
    // in `src/core/commands/editing/task_properties.rs` and by
    // `src/core/format/task_metadata.rs`.
}

#[test]
fn fenced_code_fixture_interpretation() {
    let file = load("pages/Fenced Code.md");
    assert_eq!(file.page.root_blocks.len(), 2);
    let code = root(&file, 0);
    assert_eq!(
        code.text,
        "```rust\nfn main() {\n    println!(\"Hello\");\n}\n- this line is code, not a child block\nid:: this line is code, not metadata\n```"
    );
    assert!(file.permanent_block_ids.is_empty());
    assert_eq!(code.children.len(), 1);
    assert_eq!(
        child(&file, code, 0).text,
        "An actual child after the fence"
    );
    let prose = root(&file, 1);
    assert_eq!(prose.text, "Prose with quote syntax");
    let quote = child(&file, prose, 0);
    assert_eq!(quote.text, "> An attributed quote");
    assert_eq!(child(&file, quote, 0).text, "-- [[Seneca]]");
}

#[test]
fn journal_fixture_interpretation() {
    let file = load("journals/2026_10_27.md");
    assert!(PageKey::from_name(&file.page.key).is_journal());
    assert_eq!(file.page.key, "2026_10_27");
    assert_eq!(file.page.root_blocks.len(), 3);
    assert_eq!(root(&file, 0).block_type, BlockType::Property);
    assert_eq!(root(&file, 0).text, "tags:: journal, work");
    let daily = root(&file, 1);
    assert_eq!(daily.text, "Daily journal");
    assert_eq!(daily.children.len(), 1);
    assert_eq!(
        child(&file, daily, 0).text,
        "TODO Check the format contract\ndue:: [[2026-10-27]]"
    );
    assert_eq!(
        root(&file, 2).text,
        "Later entry\nText after a hard line break"
    );
    // The journal UI hiding `tags::` is covered by
    // `test_property_rendering_journal_page` in
    // `src/ui/tests/page_tests/property_rendering_tests.rs` and by
    // `tests/integration_journal_properties.rs`; here only the on-disk
    // preservation is asserted.
    assert!(lf(&file.to_file_content()).starts_with("tags:: journal, work\n- Daily journal\n"));
}

#[test]
fn empty_fixture_interpretation() {
    let file = load("pages/Empty.md");
    assert_eq!(file.page.root_blocks.len(), 1);
    assert_eq!(root(&file, 0).text, "");
    assert!(root(&file, 0).children.is_empty());
    assert_eq!(lf(&file.to_file_content()), "- \n");
}

#[test]
fn namespaced_fixture_interpretation() {
    let file = load("pages/Work%2FAlpha.md");
    assert_eq!(file.page.display_name, "Work/Alpha");
    assert_eq!(
        PageKey::from_name(&file.page.display_name).as_str(),
        "work/alpha"
    );
    assert_eq!(file.page.root_blocks.len(), 2);
    assert_eq!(root(&file, 0).block_type, BlockType::Property);
    assert_eq!(root(&file, 0).text, "alias:: Alpha Project");
    let namespace = root(&file, 1);
    assert_eq!(namespace.text, "Namespace page");
    assert_eq!(namespace.children.len(), 1);
    assert_eq!(child(&file, namespace, 0).text, "A nested block");
}

#[test]
fn literal_percent_fixture_interpretation() {
    let file = load("pages/Literal%252FSlug.md");
    assert_eq!(file.page.display_name, "Literal%2FSlug");
    assert_eq!(
        PageKey::from_name(&file.page.display_name).as_str(),
        "literal%2fslug"
    );
    assert_eq!(file.page.root_blocks.len(), 1);
    assert_eq!(
        root(&file, 0).text,
        "A literal percent-encoded-looking display name"
    );
}

#[test]
fn unicode_fixture_interpretation() {
    let file = load("pages/Unicode.md");
    assert_eq!(file.page.root_blocks.len(), 1);
    let block = root(&file, 0);
    assert_eq!(
        block.text,
        "Gr\u{fc}\u{df}e aus M\u{fc}nchen \u{2014} caf\u{e9}\nCaf\u{e9} and Cafe\u{301} remain distinct sequences\n\nAnother paragraph with \u{4e2d}\u{6587} and \u{65e5}\u{672c}\u{8a9e}"
    );
    assert_eq!(block.children.len(), 1);
    assert_eq!(
        child(&file, block, 0).text,
        "Kind: \u{1f6f0}\u{fe0f} Satellit"
    );
}

#[test]
fn native_v1_filename_escapes_are_distinct() {
    assert_eq!(page_filename("Work/Alpha"), "Work%2FAlpha.md");
    assert_eq!(page_filename("Literal%2FSlug"), "Literal%252FSlug.md");
    assert_eq!(display_name_from_filename("Work%2FAlpha.md"), "Work/Alpha");
    assert_eq!(
        display_name_from_filename("Literal%252FSlug.md"),
        "Literal%2FSlug"
    );
}

#[test]
fn reserved_metadata_and_non_metadata_are_distinguished() {
    let source =
        "- One\n  owner:: Alice\n  id:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31\n  collapsed:: true\n";
    let parsed = parse_markdown_file_for_normal_page(source);
    assert_eq!(parsed.blocks.len(), 1);
    let block = &parsed.blocks[0];
    assert_eq!(block.text, "One\nowner:: Alice");
    assert_eq!(block.properties["collapsed"], "true");
    assert_eq!(
        block.properties["id"],
        "7932eb1d-027d-4df5-a4eb-54b2e98bbf31"
    );
}

#[test]
fn backtick_code_fence_preserves_literal_bullet_and_metadata() {
    let source = "- ```rust\n  - literal bullet\n  id:: literal ID\n  ```\n    - actual child\n";
    let parsed = parse_markdown_file_for_normal_page(source);
    assert_eq!(parsed.blocks.len(), 1);
    let root = &parsed.blocks[0];
    assert_eq!(root.children.len(), 1);
    assert!(root.text.contains("- literal bullet"));
    assert!(root.text.contains("id:: literal ID"));
    assert!(root.properties.is_empty());
}

#[test]
fn native_v1_frontmatter_blank_separator_is_intentionally_normalised() {
    let source = "tags:: project\nalias:: Notes\n\n- One\n";
    let saved = lf(&PageFile::from_markdown(source, "Notes", "Notes").to_file_content());
    assert_eq!(saved, "tags:: project\nalias:: Notes\n- One\n");
    let after = parse_markdown_file_for_normal_page(&saved);
    assert_eq!(after.frontmatter, ["tags:: project", "alias:: Notes"]);
    assert_eq!(after.blocks.len(), 1);
    assert_eq!(after.blocks[0].text, "One");
}

/// What loading a foreign fixture yields and what one save writes. Opening
/// must never write; the save column is the observed, unguarded Alpha result.
struct ForeignCase {
    fixture: &'static str,
    roots: Vec<(BlockType, &'static str, usize)>,
    saved: &'static str,
}

#[test]
fn foreign_fixtures_record_load_result_and_single_save_output() {
    let cases = [
        ForeignCase {
            fixture: "foreign/Leading Heading.md",
            // The heading ends the frontmatter on a normal page and absorbs
            // the following unbulleted lines as one block.
            roots: vec![
                (
                    BlockType::Normal,
                    "# Heading written by another Markdown app\n\nParagraph without a Sinota bullet.",
                    0,
                ),
                (BlockType::Normal, "A bullet", 0),
            ],
            saved: "- # Heading written by another Markdown app\n  \n  Paragraph without a Sinota bullet.\n- A bullet\n",
        },
        ForeignCase {
            fixture: "foreign/Leading Prose.md",
            // Unbulleted prose is kept as property blocks and written back.
            roots: vec![
                (
                    BlockType::Property,
                    "A standalone introductory paragraph.",
                    0,
                ),
                (
                    BlockType::Property,
                    "Another line of prose before the first bullet.",
                    0,
                ),
                (BlockType::Normal, "A Sinota-looking block", 0),
            ],
            saved: "A standalone introductory paragraph.\nAnother line of prose before the first bullet.\n- A Sinota-looking block\n",
        },
        ForeignCase {
            fixture: "foreign/Mixed Preamble.md",
            roots: vec![
                (BlockType::Property, "tags:: imported", 0),
                (
                    BlockType::Property,
                    "This line is not a valid page property.",
                    0,
                ),
                (BlockType::Property, "alias:: External Notes", 0),
                (BlockType::Normal, "A block after the mixed preamble", 0),
            ],
            saved: "tags:: imported\nThis line is not a valid page property.\nalias:: External Notes\n- A block after the mixed preamble\n",
        },
        ForeignCase {
            fixture: "foreign/Tilde Fence.md",
            // Not recognised as a fence: the "bullet" becomes a child and the
            // closing fence line becomes continuation text of that child.
            roots: vec![(BlockType::Normal, "~~~rust", 1)],
            saved: "- ~~~rust\n    - This is intended as code, not a child\n      id:: also code in the foreign file\n      ~~~\n",
        },
        ForeignCase {
            fixture: "foreign/Extended Backtick Fence.md",
            // The tolerant detector toggles on three or more backticks, so
            // this fixture happens to survive unchanged.
            roots: vec![(
                BlockType::Normal,
                "````rust\n- This is intended as code under a longer foreign fence\ncollapsed:: true should remain literal code in its source format\n````",
                0,
            )],
            saved: "- ````rust\n  - This is intended as code under a longer foreign fence\n  collapsed:: true should remain literal code in its source format\n  ````\n",
        },
        ForeignCase {
            fixture: "foreign/YAML Frontmatter.md",
            // `---` and YAML keys become property blocks; the YAML list item
            // becomes a content block that swallows the closing `---`.
            roots: vec![
                (BlockType::Property, "---", 0),
                (BlockType::Property, "title: External document", 0),
                (BlockType::Property, "tags:", 0),
                (BlockType::Normal, "imported\n---", 0),
                (BlockType::Normal, "An ordinary bullet after YAML", 0),
            ],
            saved: "---\ntitle: External document\ntags:\n- imported\n  ---\n- An ordinary bullet after YAML\n",
        },
    ];

    for case in cases {
        let (_dir, path) = isolated_copy(case.fixture);
        let original = fs::read(&path).unwrap();
        let file = PageFile::load_from_file(&path).unwrap();
        assert_eq!(
            original,
            fs::read(&path).unwrap(),
            "load_from_file does not write: {}",
            case.fixture
        );

        let observed: Vec<_> = (0..file.page.root_blocks.len())
            .map(|i| {
                let block = root(&file, i);
                (
                    block.block_type.clone(),
                    block.text.clone(),
                    block.children.len(),
                )
            })
            .collect();
        let expected: Vec<_> = case
            .roots
            .iter()
            .map(|(kind, text, children)| (kind.clone(), (*text).to_owned(), *children))
            .collect();
        assert_eq!(observed, expected, "loaded structure: {}", case.fixture);

        file.save_to_file(&path).unwrap();
        assert_eq!(
            lf(&fs::read_to_string(&path).unwrap()),
            case.saved,
            "one save: {}",
            case.fixture
        );
    }
}

#[test]
fn foreign_fixture_saves_that_change_bytes_are_exactly_the_documented_ones() {
    let mut changed = Vec::new();
    for entry in fs::read_dir(fixture_path("foreign")).unwrap() {
        let path = entry.unwrap().path();
        let relative = format!("foreign/{}", path.file_name().unwrap().to_str().unwrap());
        let file = load(&relative);
        if lf(&file.to_file_content()) != lf(&fs::read_to_string(&path).unwrap()) {
            changed.push(path.file_name().unwrap().to_str().unwrap().to_owned());
        }
    }
    changed.sort();
    assert_eq!(
        changed,
        [
            "Leading Heading.md",
            "Tilde Fence.md",
            "YAML Frontmatter.md"
        ]
    );
}

#[test]
fn normal_page_heading_ends_frontmatter_while_journals_keep_every_line() {
    // spec/95-persistence.md PP7: comment lines stay property lines; on a
    // normal page the heading starts the first content block, on a journal
    // every unbulleted line stays a property line.
    let source = "tags:: project\nThis is a comment\n# Heading\nalias:: Alpha\n- Block\n";

    let normal = PageFile::from_markdown(source, "notes", "notes");
    assert_eq!(
        lf(&normal.to_file_content()),
        "tags:: project\nThis is a comment\n- # Heading\n  alias:: Alpha\n- Block\n"
    );

    let journal = PageFile::from_markdown(source, "2026_10_27", "2026_10_27");
    assert_eq!(lf(&journal.to_file_content()), source);
}
