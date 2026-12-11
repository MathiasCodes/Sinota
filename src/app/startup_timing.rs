//! Startup timing record (spec/90-application-lifecycle.md §2.1.5).
//!
//! Collects the instants of the startup stage boundaries (§2.1.4) and, after
//! the first frame, appends one line to `.sinota/log/startup-timing.log`.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::Utc;

use crate::app::startup_progress::Stage;
use crate::core::logging::LogLevel;

pub(crate) const TIMING_FILE_NAME: &str = "startup-timing.log";
pub(crate) const MAX_TIMING_LINES: usize = 200;

const STAGES: [Stage; 5] = [
    Stage::Workspace,
    Stage::Git,
    Stage::Document,
    Stage::Editor,
    Stage::Tui,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StartupTimings {
    process_start: Instant,
    marks: [Option<Instant>; 5],
    pages: usize,
}

impl StartupTimings {
    pub(crate) fn new(process_start: Instant) -> Self {
        Self {
            process_start,
            marks: [None; 5],
            pages: 0,
        }
    }

    /// Records the start of `stage` now.
    pub(crate) fn mark(&mut self, stage: Stage) {
        self.mark_at(stage, Instant::now());
    }

    pub(crate) fn mark_at(&mut self, stage: Stage, at: Instant) {
        self.marks[stage_index(stage)] = Some(at);
    }

    pub(crate) fn set_pages(&mut self, pages: usize) {
        self.pages = pages;
    }

    /// Duration of `stage` in whole milliseconds; `None` when the stage did
    /// not occur. A stage ends at the next stage that occurred, the last one
    /// at the first frame.
    fn stage_ms(&self, stage: Stage, first_frame: Instant) -> Option<u128> {
        let index = stage_index(stage);
        let start = self.marks[index]?;
        let end = self.marks[index + 1..]
            .iter()
            .flatten()
            .copied()
            .next()
            .unwrap_or(first_frame);
        Some(end.saturating_duration_since(start).as_millis())
    }

    pub(crate) fn format_line(
        &self,
        timestamp: &str,
        version: &str,
        first_frame: Instant,
    ) -> String {
        let mut line = format!("{timestamp} version={version}");
        for stage in STAGES {
            let value = self
                .stage_ms(stage, first_frame)
                .map_or_else(|| "-".to_owned(), |ms| ms.to_string());
            line.push_str(&format!(" {}_ms={value}", stage.key()));
        }
        let total = first_frame
            .saturating_duration_since(self.process_start)
            .as_millis();
        line.push_str(&format!(" total_ms={total} pages={}", self.pages));
        line
    }

    /// Appends the timing line for a first frame drawn at `first_frame`.
    /// Failures are logged once as a warning and otherwise ignored.
    pub(crate) fn write_after_first_frame(&self, workspace_dir: &Path, first_frame: Instant) {
        let timestamp = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let line = self.format_line(&timestamp, env!("CARGO_PKG_VERSION"), first_frame);
        let path = timing_file_path(workspace_dir);
        if let Err(error) = append_trimmed(&path, &line, MAX_TIMING_LINES) {
            crate::log_event!(
                LogLevel::Warn,
                "STARTUP_TIMING_WRITE",
                "error" => error
            );
        }
    }
}

pub(crate) fn timing_file_path(workspace_dir: &Path) -> PathBuf {
    workspace_dir
        .join(".sinota")
        .join("log")
        .join(TIMING_FILE_NAME)
}

/// Appends `line` to the file at `path`, keeping at most `max_lines` lines.
pub(crate) fn append_trimmed(path: &Path, line: &str, max_lines: usize) -> io::Result<()> {
    let existing = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let mut lines: Vec<&str> = existing.lines().collect();
    lines.push(line);
    let keep_from = lines.len().saturating_sub(max_lines);
    let mut content = lines[keep_from..].join("\n");
    content.push('\n');
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, content)
}

fn stage_index(stage: Stage) -> usize {
    match stage {
        Stage::Workspace => 0,
        Stage::Git => 1,
        Stage::Document => 2,
        Stage::Editor => 3,
        Stage::Tui => 4,
    }
}
