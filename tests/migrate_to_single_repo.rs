//! Integration tests for `migrate-to-single-repo.sh` (initiative 188J).
//!
//! Each test builds disposable source and target repositories in a temporary
//! directory and runs the script through `bash` (Git Bash on Windows).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SCRIPT: &str = "migrate-to-single-repo.sh";

fn git(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .expect("git must be installed")
}

fn git_ok(dir: &Path, args: &[&str]) -> String {
    let output = git(dir, args);
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn init_repo(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    git_ok(dir, &["init", "-q"]);
    git_ok(dir, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git_ok(dir, &["config", "user.name", "Test User"]);
    git_ok(dir, &["config", "user.email", "test@example.invalid"]);
    git_ok(dir, &["config", "commit.gpgsign", "false"]);
}

fn write(dir: &Path, relative: &str, content: &str) {
    let path = dir.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

struct Fixture {
    _temp: tempfile::TempDir,
    source: PathBuf,
    target: PathBuf,
}

fn fixture() -> Fixture {
    // Not the system temp directory: on Windows runners it is an 8.3 short
    // path, which the script's top-level comparison does not normalise.
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let source = temp.path().join("source");
    let target = temp.path().join("target");

    init_repo(&source);
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(SCRIPT),
        source.join(SCRIPT),
    )
    .unwrap();
    write(&source, ".vscode/settings.json", "{}\n");
    write(&source, "build-and-run.sh", "echo personal\n");
    write(&source, "publish.sh", "echo personal\n");
    write(
        &source,
        "docs/public-alpha-readiness-report.md",
        "internal\n",
    );
    write(&source, "docs/alpha-audit.md", "audit\n");
    write(&source, "docs/keep.md", "keep\n");
    write(&source, "src/lib.rs", "// code\n");
    write(&source, ".gitignore", "*.log\n");
    git_ok(&source, &["add", "-A"]);
    git_ok(&source, &["commit", "-q", "-m", "source"]);
    // Untracked and ignored-untracked files must never reach the snapshot.
    write(&source, "untracked.txt", "untracked\n");
    write(&source, "ignored.log", "ignored\n");

    init_repo(&target);
    write(&target, "LICENSE", "licence\n");
    git_ok(&target, &["add", "-A"]);
    git_ok(&target, &["commit", "-q", "-m", "licence"]);
    write(&target, "second.txt", "second\n");
    git_ok(&target, &["add", "-A"]);
    git_ok(&target, &["commit", "-q", "-m", "second"]);

    Fixture {
        _temp: temp,
        source,
        target,
    }
}

/// Path of the shell that runs the script.
///
/// `Command::new("bash")` on Windows searches the Windows system directory
/// before `PATH` (see the `std::process::Command` documentation), so it would
/// start the WSL launcher `System32\bash.exe`. Resolve Git Bash from the Git
/// installation instead (Git for Windows layout: `<root>/mingw64/libexec/git-core`
/// with `<root>/bin/bash.exe`).
fn bash_program() -> PathBuf {
    if !cfg!(windows) {
        return PathBuf::from("bash");
    }
    let exec_path = git_ok(Path::new("."), &["--exec-path"]);
    let exec_path = PathBuf::from(exec_path.trim());
    for root in exec_path.ancestors() {
        for relative in ["bin/bash.exe", "usr/bin/bash.exe"] {
            let candidate = root.join(relative);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    panic!(
        "Git Bash not found: no bin/bash.exe or usr/bin/bash.exe above `git --exec-path` ({})",
        exec_path.display()
    );
}

fn run_script(fixture: &Fixture, target: &Path, apply: bool) -> Output {
    let mut command = Command::new(bash_program());
    command
        .arg(SCRIPT)
        .args(["--commit", "HEAD", "--target"])
        .arg(target)
        .current_dir(&fixture.source)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE");
    if apply {
        command.arg("--apply");
    }
    command.output().expect("bash must be installed")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn describe(output: &Output) -> String {
    format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        stdout(output),
        stderr(output)
    )
}

const EXCLUDED: [&str; 5] = [
    ".vscode/settings.json",
    "build-and-run.sh",
    "publish.sh",
    "docs/public-alpha-readiness-report.md",
    "docs/alpha-audit.md",
];

#[test]
fn dry_run_lists_files_and_writes_nothing() {
    let fixture = fixture();
    let head = git_ok(&fixture.target, &["rev-parse", "HEAD"]);
    let index = git_ok(&fixture.target, &["ls-files", "-s"]);
    let reflog = git_ok(&fixture.target, &["reflog"]);

    let output = run_script(&fixture, &fixture.target, false);
    assert!(output.status.success(), "{}", describe(&output));
    let report = stdout(&output);
    assert!(report.contains("docs/keep.md"), "{}", describe(&output));
    assert!(report.contains("Dry run"), "{}", describe(&output));
    assert!(report.contains("D LICENSE"), "{}", describe(&output));

    assert_eq!(git_ok(&fixture.target, &["rev-parse", "HEAD"]), head);
    assert_eq!(git_ok(&fixture.target, &["ls-files", "-s"]), index);
    assert_eq!(git_ok(&fixture.target, &["reflog"]), reflog);
    assert_eq!(
        git_ok(&fixture.target, &["status", "--porcelain"]).trim(),
        ""
    );
}

#[test]
fn apply_creates_one_parentless_commit_with_the_filtered_tree() {
    let fixture = fixture();
    let old_head = git_ok(&fixture.target, &["rev-parse", "HEAD"])
        .trim()
        .to_owned();

    let output = run_script(&fixture, &fixture.target, true);
    assert!(output.status.success(), "{}", describe(&output));

    assert!(
        !git(&fixture.target, &["rev-parse", "--verify", "-q", "HEAD^"])
            .status
            .success(),
        "snapshot commit must have no parent"
    );
    assert_eq!(
        git_ok(&fixture.target, &["rev-list", "--count", "HEAD"]).trim(),
        "1"
    );

    let source_tree = git_ok(&fixture.source, &["ls-tree", "-r", "HEAD"]);
    let expected: Vec<&str> = source_tree
        .lines()
        .filter(|line| {
            !EXCLUDED
                .iter()
                .any(|path| line.ends_with(&format!("\t{path}")))
        })
        .collect();
    let target_tree = git_ok(&fixture.target, &["ls-tree", "-r", "HEAD"]);
    let actual: Vec<&str> = target_tree.lines().collect();
    assert_eq!(actual, expected);

    for excluded in EXCLUDED {
        assert!(!actual.iter().any(|line| line.ends_with(excluded)));
    }
    for absent in ["untracked.txt", "ignored.log", "LICENSE", "second.txt"] {
        assert!(!fixture.target.join(absent).exists(), "{absent} present");
    }

    let reflog = git_ok(&fixture.target, &["reflog", "--format=%H"]);
    assert!(reflog.contains(&old_head), "old tip missing from reflog");
    assert_eq!(
        git_ok(&fixture.target, &["status", "--porcelain"]).trim(),
        ""
    );
}

#[test]
fn refuses_the_source_repository_as_target() {
    let fixture = fixture();
    let output = run_script(&fixture, &fixture.source, true);
    assert!(!output.status.success(), "{}", describe(&output));
    assert!(
        stderr(&output).contains("must not be the source"),
        "{}",
        describe(&output)
    );
}

#[test]
fn refuses_an_ignored_target_file_that_collides_with_a_snapshot_directory() {
    let fixture = fixture();
    write(&fixture.target, ".gitignore", "docs\n");
    git_ok(&fixture.target, &["add", "-A"]);
    git_ok(&fixture.target, &["commit", "-q", "-m", "ignore docs"]);
    // Ignored file "docs" collides with the snapshot's docs/keep.md.
    write(&fixture.target, "docs", "ignored file\n");
    let head = git_ok(&fixture.target, &["rev-parse", "HEAD"]);

    let output = run_script(&fixture, &fixture.target, true);
    assert!(!output.status.success(), "{}", describe(&output));
    assert!(
        stderr(&output).contains("collides"),
        "{}",
        describe(&output)
    );
    assert_eq!(git_ok(&fixture.target, &["rev-parse", "HEAD"]), head);
}

#[test]
fn refuses_a_target_with_uncommitted_changes() {
    let fixture = fixture();
    let head = git_ok(&fixture.target, &["rev-parse", "HEAD"]);
    write(&fixture.target, "dirty.txt", "uncommitted\n");

    let output = run_script(&fixture, &fixture.target, true);
    assert!(!output.status.success(), "{}", describe(&output));
    assert!(
        stderr(&output).contains("uncommitted"),
        "{}",
        describe(&output)
    );
    assert_eq!(git_ok(&fixture.target, &["rev-parse", "HEAD"]), head);
}
