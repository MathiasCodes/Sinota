//! `.gitignore` is changed while Sinota runs (`spec/95-persistence.md` §2.1.1).
//! The events of `queue` do not respect it, like those of a watcher whose former
//! rules excluded nothing.

use super::external_rename_tests::{drain, named_pages, queue};
use super::*;

const ID: &str = "77777777-7777-4777-8777-777777777777";

fn write(session: &Session, path: &str, content: &str) {
    std::fs::write(session.root.join(path), content).unwrap();
}

/// Write the `.gitignore` in `folder` and process the event for it.
fn change_rules(session: &mut Session, folder: &str, rules: &str) {
    let root: PathBuf = session.root.join(folder).components().collect();
    std::fs::write(root.join(".gitignore"), rules).unwrap();
    let event = FileEvent::IgnoreRulesChanged(root);
    session.runtime_state.pending_file_events.push_back(event);
    drain(session);
}

fn alert(session: &Session) -> Option<&str> {
    let alert = session.executor.status_alert();
    alert.map(|alert| alert.message.as_str())
}

#[test]
fn files_no_longer_ignored_are_loaded() {
    for (root, folder, rules) in [("", "pages", ".gitignore"), ("kb", "kb", "kb/.gitignore")] {
        let hidden = format!("{folder}/Hidden.md");
        let mut session = Session::with_files(
            &[
                (rules, "Hidden.md\nStill.md\n"),
                (&format!("{folder}/Foo.md"), "- text\n"),
                (&hidden, "- hidden\n"),
                (&format!("{folder}/Still.md"), "- still\n"),
            ],
            "foo",
        );
        session.edit();
        assert_eq!(named_pages(&session), ["foo"], "{root}");

        change_rules(&mut session, root, "Still.md\n");

        assert_eq!(named_pages(&session), ["foo", "hidden"], "{root}");
        assert_eq!(text_of(&session, "hidden").as_deref(), Some("hidden"));
        assert_eq!(session.page_text(), "edited text", "{root}");
        assert_eq!(alert(&session), None, "{root}");
        session.key = PageKey::from_name("hidden");
        session.edit();
        session.save();
        assert_eq!(session.file(&hidden), "- edited hidden\n", "{root}");
    }
}

#[test]
fn a_file_ignored_since_is_not_loaded() {
    for (root, folder) in [("", "pages"), ("kb", "kb")] {
        let source = format!("{folder}/Foo.md");
        let content = format!("- text\n  id:: {ID}\n");
        let mut session = Session::with_files(&[(&source, &content)], "foo");
        change_rules(&mut session, root, "New.md\n");

        // The block moves to the ignored file, which must not take it.
        write(&session, &format!("{folder}/New.md"), &content);
        queue(&mut session, CREATED, &[&format!("{folder}/New.md")]);
        drain(&mut session);

        assert_eq!(named_pages(&session), ["foo"], "{root}");
        assert_eq!(session.page_text(), "text", "{root}");
        assert_eq!(alert(&session), None, "{root}");
    }
}

/// An ignored file with the name of a page is no duplicate to warn about.
#[test]
fn an_ignored_file_with_the_name_of_a_page_is_skipped() {
    let mut session = Session::new("pages/Foo.md", "foo");
    change_rules(&mut session, "kb", "*.md\n");
    write(&session, "kb/Foo.md", "- other\n");

    queue(&mut session, CREATED, &["kb/Foo.md"]);
    drain(&mut session);

    assert_eq!(session.page_text(), "text");
    assert_eq!(alert(&session), None);
    assert!(session.runtime_state.duplicate_paths.is_empty());
}

#[test]
fn a_loaded_page_ignored_since_keeps_its_text_and_follows_its_file() {
    for path in ["pages/Foo.md", "kb/Foo.md"] {
        let root = if path.starts_with("kb") { "kb" } else { "" };
        let mut session = Session::new(path, "foo");
        session.edit();

        change_rules(&mut session, root, "*.md\n");

        assert_eq!(session.page_text(), "edited text", "{path}");
        session.save();
        assert_eq!(session.file(path), "- edited text\n", "{path}");
        write(&session, path, "- changed\n");
        queue(&mut session, CHANGED, &[path]);
        drain(&mut session);
        assert_eq!(session.page_text(), "changed", "{path}");
        assert_eq!(alert(&session), None, "{path}");
    }
}

/// The platform reports only the folder.
#[test]
fn a_loaded_page_ignored_since_follows_a_replaced_folder() {
    for present in [true, false] {
        let mut session = Session::new("kb/build/Foo.md", "foo");
        change_rules(&mut session, "kb", "build/\n");
        write(&session, "kb/build/Other.md", "- other\n");
        let file = session.root.join("kb/build/Foo.md");
        if present {
            std::fs::write(file, "- replaced\n").unwrap();
        } else {
            std::fs::remove_file(file).unwrap();
        }

        let event = FileEvent::FolderChanged(session.root.join("kb/build"));
        session.runtime_state.pending_file_events.push_back(event);
        drain(&mut session);

        let expected = present.then_some("replaced");
        assert_eq!(text_of(&session, "foo").as_deref(), expected);
        assert_eq!(text_of(&session, "other"), None);
        assert_eq!(alert(&session), None);
    }
}

/// The watcher did not report the change, because the file was ignored.
#[test]
fn a_page_no_longer_ignored_takes_a_change_made_meanwhile() {
    let mut session = Session::new("pages/Foo.md", "foo");
    change_rules(&mut session, "", "*.md\n");
    write(&session, "pages/Foo.md", "- changed meanwhile\n");

    change_rules(&mut session, "", "Unrelated.md\n");

    assert_eq!(session.page_text(), "changed meanwhile");
    assert_eq!(alert(&session), None);
}

/// A Git pull brings the rules and the files in one go; the watcher may report
/// the files first.
#[test]
fn files_reported_before_the_new_rules_are_judged_by_them() {
    let mut session = Session::with_files(
        &[(".gitignore", "Shown.md\n"), ("pages/Foo.md", "- text\n")],
        "foo",
    );
    write(&session, "pages/Shown.md", "- shown\n");
    write(&session, "pages/Secret.md", "- secret\n");
    write(&session, ".gitignore", "Secret.md\n");
    queue(&mut session, CREATED, &["pages/Secret.md"]);
    let event = FileEvent::IgnoreRulesChanged(session.root.clone());
    session.runtime_state.pending_file_events.push_back(event);

    drain(&mut session);

    assert_eq!(named_pages(&session), ["foo", "shown"]);
}

#[test]
fn known_duplicates_are_not_reported_again() {
    let mut session = Session::new("pages/Foo.md", "foo");
    write(&session, "kb/Foo.md", "- other\n");
    queue(&mut session, CREATED, &["kb/Foo.md"]);
    drain(&mut session);
    assert!(alert(&session).is_some());
    session.executor.clear_status_alert();

    change_rules(&mut session, "kb", "Unrelated.md\n");

    assert_eq!(alert(&session), None);
    assert_eq!(session.page_text(), "text");
}

/// Look at the files again, past the backoff of a failed reload.
fn change_rules_again(session: &mut Session, rules: &str) -> Option<String> {
    session.executor.clear_status_alert();
    session.runtime_state.flash_message = None;
    session.runtime_state.retry_manager = crate::core::reload::RetryManager::new();
    change_rules(session, "", rules);
    alert(session).map(str::to_string)
}

#[test]
fn a_rejected_file_is_not_reported_again_by_changed_rules() {
    // A new file with the alias of another page, two duplicates of a page and
    // the changed file of a loaded page.
    let cases: [(&[&str], &str); 3] = [
        (&["pages/New.md"], "alias:: z\n\n- new\n"),
        (&["kb/Foo.md", "kb/sub/Foo.md"], "- other\n"),
        (&["pages/Foo.md"], "alias:: z\n\n- text\n"),
    ];
    for (paths, content) in cases {
        let files = [("pages/Foo.md", "- text\n"), ("kb/Z.md", "alias:: y\n")];
        let mut session = Session::with_files(&files, "foo");
        write(&session, "pages/Z.md", "- z\n");
        queue(&mut session, CREATED, &["pages/Z.md"]);
        drain(&mut session);
        for path in paths {
            session.executor.clear_status_alert();
            std::fs::create_dir_all(session.root.join(path).parent().unwrap()).unwrap();
            write(&session, path, content);
            queue(&mut session, CREATED, &[path]);
            drain(&mut session);
            assert!(alert(&session).is_some(), "{path}");
        }

        for rules in ["One.md\n", "Two.md\n"] {
            assert_eq!(change_rules_again(&mut session, rules), None, "{paths:?}");
        }
    }
}

#[test]
fn a_rejected_file_with_new_content_or_cause_is_reported_again() {
    for path in ["pages/New.md", "pages/Foo.md"] {
        let files = [("pages/Foo.md", "- text\n"), ("pages/Z.md", "- z\n")];
        let mut session = Session::with_files(&files, "foo");
        write(&session, "pages/Y.md", "- y\n");
        queue(&mut session, CREATED, &["pages/Y.md"]);
        drain(&mut session);
        write(&session, path, "alias:: z\n\n- one\n");
        queue(&mut session, CREATED, &[path]);
        drain(&mut session);
        assert!(alert(&session).is_some(), "{path}");

        // Other content, then the same content with another cause.
        write(&session, path, "alias:: z\n\n- another\n");
        let said = change_rules_again(&mut session, "One.md\n").unwrap();
        assert!(said.contains("'z'"), "{said}");
        write(&session, path, "alias:: y\n\n- another\n");
        let said = change_rules_again(&mut session, "Two.md\n").unwrap();
        assert!(said.contains("'y'"), "{said}");

        // Loaded once the cause is gone, and nothing is remembered.
        write(&session, path, "- free\n");
        assert_eq!(change_rules_again(&mut session, "Three.md\n"), None);
        assert!(session.runtime_state.rejected_files.is_empty(), "{path}");
    }
}
