use std::io::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Workspace,
    Git,
    Document,
    Editor,
    Tui,
}

impl Stage {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Git => "git",
            Self::Document => "document",
            Self::Editor => "editor",
            Self::Tui => "tui",
        }
    }
}

pub(crate) struct Progress<W> {
    writer: W,
    enabled: bool,
    language: String,
}

impl<W: Write> Progress<W> {
    pub(crate) fn new(writer: W, is_terminal: bool, language: &str) -> Self {
        Self {
            writer,
            enabled: is_terminal,
            language: language.to_owned(),
        }
    }

    pub(crate) fn before_work<T>(&mut self, stage: Stage, work: impl FnOnce() -> T) -> T {
        if self.enabled {
            let message = rust_i18n::t!(
                format!("startup_progress.{}", stage.key()),
                locale = self.language.as_str()
            );
            if writeln!(self.writer, "{message}")
                .and_then(|()| self.writer.flush())
                .is_err()
            {
                self.enabled = false;
            }
        }
        work()
    }
}

pub(crate) fn emit(stage: Stage, language: &str) {
    use std::io::IsTerminal;
    let stdout = io::stdout();
    let mut progress = Progress::new(stdout.lock(), stdout.is_terminal(), language);
    progress.before_work(stage, || ());
}

pub(crate) fn prepare_editor<T>(language: &str, work: impl FnOnce() -> T) -> T {
    prepare_editor_with(|stage| emit(stage, language), work)
}

fn prepare_editor_with<T>(mut progress: impl FnMut(Stage), work: impl FnOnce() -> T) -> T {
    progress(Stage::Editor);
    work()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FlushWriter {
        bytes: Vec<u8>,
        events: std::rc::Rc<RefCell<Vec<&'static str>>>,
    }
    impl Write for FlushWriter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.bytes.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            self.events.borrow_mut().push("flush");
            Ok(())
        }
    }

    #[test]
    fn progress_flushes_before_startup_work_and_suppresses_redirected_output() {
        let events = std::rc::Rc::new(RefCell::new(Vec::new()));
        let writer = FlushWriter {
            bytes: Vec::new(),
            events: events.clone(),
        };
        let mut progress = Progress::new(writer, true, "en");
        progress.before_work(Stage::Workspace, || {
            assert_eq!(events.borrow().as_slice(), ["flush"]);
            events.borrow_mut().push("work");
        });
        assert_eq!(events.borrow().as_slice(), ["flush", "work"]);

        let writer = Vec::new();
        let mut redirected = Progress::new(writer, false, "en");
        redirected.before_work(Stage::Git, || {});
        assert!(redirected.writer.is_empty());
    }

    #[test]
    fn progress_translates_explicit_locales_and_continues_after_writer_failure() {
        assert_eq!(
            rust_i18n::t!("startup_progress.document", locale = "en"),
            "Loading document..."
        );
        assert_eq!(
            rust_i18n::t!("startup_progress.document", locale = "de"),
            "Dokument wird geladen..."
        );
        struct Failed;
        impl Write for Failed {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }
        let mut progress = Progress::new(Failed, true, "en");
        assert_eq!(progress.before_work(Stage::Git, || 42), 42);
    }

    #[test]
    fn first_run_editor_entry_emits_workspace_editor_and_tui_without_git_or_document() {
        let stages = std::cell::RefCell::new(vec![Stage::Workspace]);
        prepare_editor_with(
            |stage| stages.borrow_mut().push(stage),
            || stages.borrow_mut().push(Stage::Tui),
        );
        let stages = stages.into_inner();
        assert_eq!(stages, [Stage::Workspace, Stage::Editor, Stage::Tui]);
        assert!(!stages.contains(&Stage::Git));
        assert!(!stages.contains(&Stage::Document));
    }
}
