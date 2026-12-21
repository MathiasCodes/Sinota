use serde_yaml::Value;
use std::fs;
use std::process::Command;

const RELEASE_PATH: &str = ".github/workflows/release.yml";
const CI_PATH: &str = ".github/workflows/ci.yml";
const RELEASE_TOOLS: &str = "MathiasCodes/release-tools/.github/workflows/";

fn workflow(path: &str) -> Value {
    let source = fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    serde_yaml::from_str(&source).unwrap_or_else(|error| panic!("{path}: invalid YAML: {error}"))
}

fn text(value: &Value) -> &str {
    value.as_str().expect("workflow value must be a string")
}

/// The single job of a caller workflow and the reusable workflow it uses,
/// split into path and pinned reference.
fn only_job(root: &Value) -> (&Value, &str, &str) {
    let jobs = root["jobs"].as_mapping().expect("jobs must be defined");
    assert_eq!(jobs.len(), 1, "a caller workflow has exactly one job");
    let job = jobs.values().next().unwrap();
    let (path, reference) = text(&job["uses"])
        .split_once('@')
        .expect("uses must carry a reference");
    (job, path, reference)
}

#[test]
fn release_starts_only_on_version_tags_and_calls_the_shared_workflow() {
    let root = workflow(RELEASE_PATH);
    let triggers = root["on"].as_mapping().expect("triggers must be a mapping");
    assert_eq!(triggers.len(), 1);
    let push = &root["on"]["push"];
    assert!(push["branches"].is_null(), "no branch pushes");
    let tags: Vec<&str> = push["tags"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(text)
        .collect();
    assert_eq!(tags, ["v[0-9]+.[0-9]+.[0-9]+*"]);

    let (job, path, _) = only_job(&root);
    assert_eq!(path, format!("{RELEASE_TOOLS}rust-release.yml"));
    assert_eq!(text(&job["with"]["binary"]), "sinota");
    assert_eq!(text(&job["with"]["display-name"]), "Sinota");
}

#[test]
fn release_grants_only_what_the_shared_workflow_requests_and_uses_no_secrets() {
    let root = workflow(RELEASE_PATH);
    let permissions = root["permissions"].as_mapping().unwrap();
    assert_eq!(permissions.len(), 3);
    assert_eq!(root["permissions"]["contents"].as_str(), Some("write"));
    assert_eq!(root["permissions"]["id-token"].as_str(), Some("write"));
    assert_eq!(root["permissions"]["attestations"].as_str(), Some("write"));
    let source = fs::read_to_string(RELEASE_PATH).unwrap();
    assert!(!source.contains("secrets"));
}

#[test]
fn ci_calls_the_shared_workflow_read_only_with_cargo_deny() {
    let root = workflow(CI_PATH);
    let permissions = root["permissions"].as_mapping().unwrap();
    assert_eq!(permissions.len(), 1);
    assert_eq!(root["permissions"]["contents"].as_str(), Some("read"));
    let (job, path, _) = only_job(&root);
    assert_eq!(path, format!("{RELEASE_TOOLS}rust-ci.yml"));
    assert_eq!(job["with"]["cargo-deny"].as_bool(), Some(true));
}

#[test]
fn ci_and_release_use_the_same_release_tools_commit_and_toolchain() {
    let ci = workflow(CI_PATH);
    let release = workflow(RELEASE_PATH);
    let (ci_job, _, ci_reference) = only_job(&ci);
    let (release_job, _, release_reference) = only_job(&release);
    assert_eq!(ci_reference, release_reference);
    assert_eq!(
        text(&ci_job["with"]["toolchain"]),
        text(&release_job["with"]["toolchain"])
    );
}

#[test]
fn every_workflow_action_is_pinned_to_a_full_commit_sha() {
    let mut checked = 0;
    for entry in fs::read_dir(".github/workflows").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("yml") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for line in source.lines() {
            let Some(rest) = line
                .trim_start()
                .strip_prefix("- uses:")
                .or_else(|| line.trim_start().strip_prefix("uses:"))
            else {
                continue;
            };
            let reference = rest.split('#').next().unwrap().trim();
            let sha = reference.rsplit_once('@').map(|(_, sha)| sha);
            assert!(
                sha.is_some_and(|sha| sha.len() == 40
                    && sha
                        .chars()
                        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))),
                "{}: `uses: {reference}` must pin a 40-character commit SHA",
                path.display()
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "no uses: lines found");
}

#[test]
fn version_flag_prints_the_line_the_release_workflow_expects() {
    // rust-release.yml requires `<binary> --version` to print
    // `<binary> <version>`.
    let output = Command::new(env!("CARGO_BIN_EXE_sinota"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("sinota {}\n", env!("CARGO_PKG_VERSION"))
    );
}
