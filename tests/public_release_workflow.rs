use serde_yaml::Value;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::process::Command;

const WORKFLOW_PATH: &str = ".github/workflows/release.yml";

fn workflow() -> Value {
    let source = fs::read_to_string(WORKFLOW_PATH)
        .unwrap_or_else(|error| panic!("{WORKFLOW_PATH}: {error}"));
    serde_yaml::from_str(&source)
        .unwrap_or_else(|error| panic!("{WORKFLOW_PATH}: invalid YAML: {error}"))
}

fn text(value: &Value) -> &str {
    value.as_str().expect("workflow value must be a string")
}

#[test]
fn release_is_manual_default_branch_only_and_write_permission_is_publish_only() {
    let root = workflow();
    let triggers = root["on"].as_mapping().expect("triggers must be a mapping");
    assert_eq!(triggers.len(), 1);
    assert!(triggers.contains_key(Value::String("workflow_dispatch".to_owned())));
    assert_eq!(root["permissions"]["contents"].as_str(), Some("read"));

    let jobs = root["jobs"].as_mapping().expect("jobs must be defined");
    assert_eq!(jobs.len(), 3);
    for (name, job) in jobs {
        let name = text(name);
        let write = job["permissions"]["contents"].as_str() == Some("write");
        assert_eq!(write, name == "publish", "write permission only in publish");
    }
    let validate_guard = text(&root["jobs"]["validate"]["steps"][0]["run"]);
    assert!(validate_guard.contains("GITHUB_REF"));
    assert!(validate_guard.contains("default_branch") || validate_guard.contains("DEFAULT_BRANCH"));

    let build = &root["jobs"]["build"];
    assert_eq!(text(&build["needs"]), "validate");
    let publish = &root["jobs"]["publish"];
    let needs: Vec<&str> = publish["needs"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(text)
        .collect();
    assert_eq!(needs, ["validate", "build"]);
}

#[test]
fn release_has_no_private_assumptions_and_builds_both_platforms_from_one_commit() {
    let source = fs::read_to_string(WORKFLOW_PATH).unwrap();
    assert!(!source.contains("secrets."));
    assert!(!source.contains("--draft"));
    assert!(source.contains("windows-latest"));
    // The Linux build leg is pinned: the README states its glibc floor.
    let matrix = workflow()["jobs"]["build"]["strategy"]["matrix"]["include"].clone();
    let linux = matrix
        .as_sequence()
        .unwrap()
        .iter()
        .find(|entry| entry["artifact"].as_str() == Some("release-package-linux-x64"))
        .expect("Linux build leg");
    assert_eq!(linux["os"].as_str(), Some("ubuntu-24.04"));
    assert_eq!(source.matches("ref: ${{ github.sha }}").count(), 3);
    assert!(source.contains("cargo build --locked --release"));
    assert!(source.contains("sinota-windows-x64-"));
    assert!(source.contains("sinota-linux-x64-"));
    assert!(source.contains("tar -tzf"));
    assert!(source.contains("--verify-tag"));
    assert!(source.contains("--prerelease"));
    assert!(source.contains("manual resolution is required"));
    assert!(include_str!("../.github/scripts/reserve-release-tag.sh").contains("sha=$commit"));
}

#[test]
fn release_steps_are_ordered_so_failures_create_no_tag_or_release() {
    let source = fs::read_to_string(WORKFLOW_PATH).unwrap();
    let validate = source.find("validate-release-version.sh").unwrap();
    let build = source.find("cargo build --locked --release").unwrap();
    let upload = source.find("actions/upload-artifact@").unwrap();
    let repeat = source.find("Repeat duplicate checks").unwrap();
    let download = source.find("actions/download-artifact@").unwrap();
    let verify = source
        .find("Verify downloaded packages before tag reservation")
        .unwrap();
    let reserve = source.find("reserve-release-tag.sh").unwrap();
    let publish = source.find("gh release create").unwrap();
    assert!(validate < build && build < upload && upload < repeat);
    assert!(repeat < download && download < verify);
    assert!(verify < reserve && reserve < publish);
    let step = &source[verify..reserve];
    assert!(step.contains("sinota-windows-x64-$version.zip"));
    assert!(step.contains("sinota-linux-x64-$version.tar.gz"));
    assert!(step.contains("unzip -Z1"));
    assert!(step.contains("tar -tzf"));
    assert!(step.contains("test -f"));
    // Tag creation and release creation appear only after the build job.
    assert_eq!(source.matches("reserve-release-tag.sh").count(), 1);
    assert_eq!(source.matches("gh release create").count(), 1);
}

#[test]
fn every_platform_runs_tests_before_packaging_and_publish_needs_both_builds() {
    let root = workflow();
    let steps = root["jobs"]["build"]["steps"].as_sequence().unwrap();
    let position = |needle: &str| {
        steps
            .iter()
            .position(|step| step["run"].as_str().is_some_and(|run| run.contains(needle)))
            .unwrap_or_else(|| panic!("build job has no step running {needle}"))
    };
    let test = position("cargo test --locked");
    let build = position("cargo build --locked --release");
    let windows = position("Compress-Archive");
    let linux = position("tar -C target/release");
    assert!(test < build && build < windows && build < linux);
    // The test step runs on every matrix entry; publish is blocked unless
    // both build legs succeed (`needs: [validate, build]`).
    assert!(steps[test]["if"].is_null());
    let needs = root["jobs"]["publish"]["needs"].as_sequence().unwrap();
    assert!(needs.iter().any(|need| need.as_str() == Some("build")));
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

#[cfg(unix)]
fn mock(dir: &std::path::Path, name: &str, body: &str) {
    let path = dir.join(name);
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
fn run_validation(
    version: &str,
    lock_version: &str,
    (tag_response, tag_status): (&str, &str),
    release_response: &str,
    release_status: &str,
) -> (bool, String) {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    let work = dir.path().join("work");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&work).unwrap();
    // Mocked `gh`: the tag ref lookup answers with tag_response/tag_status, the
    // release list is empty, the release lookup answers with release_*.
    mock(
        &bin,
        "gh",
        &format!(
            "#!/bin/sh\nfor arg do\n  case \"$arg\" in\n    --paginate) exit 0 ;;\n    */git/ref/tags/*) printf '%s\\n' '{tag_response}'; exit {tag_status} ;;\n  esac\ndone\nprintf '%s\\n' '{release_response}'\nexit {release_status}\n"
        ),
    );
    fs::write(
        work.join("Cargo.toml"),
        format!("[package]\nname = \"sinota\"\nversion = \"{version}\"\n"),
    )
    .unwrap();
    fs::write(
        work.join("Cargo.lock"),
        format!("[[package]]\nname = \"sinota\"\nversion = \"{lock_version}\"\n"),
    )
    .unwrap();
    let script = std::env::current_dir()
        .unwrap()
        .join(".github/scripts/validate-release-version.sh");
    let output_file = dir.path().join("output");
    let output = Command::new("bash")
        .arg(script)
        .current_dir(&work)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("GH_REPO", "owner/repository")
        .env("GITHUB_OUTPUT", &output_file)
        .output()
        .unwrap();
    let written = fs::read_to_string(&output_file).unwrap_or_default();
    (output.status.success(), written)
}

#[test]
#[cfg(unix)]
fn version_validation_accepts_only_completed_unused_versions() {
    let free = ("HTTP/2.0 404 Not Found", "1");
    let tag_free = free;
    let (ok, out) = run_validation("0.188.0", "0.188.0", tag_free, free.0, free.1);
    assert!(ok);
    assert!(out.contains("version=0.188.0") && out.contains("tag=v0.188.0"));

    let rejected = [
        run_validation(
            "0.188.0-initiative",
            "0.188.0-initiative",
            tag_free,
            free.0,
            free.1,
        ),
        run_validation("1.0.0", "1.0.0", tag_free, free.0, free.1),
        run_validation("0.188.0", "0.187.0", tag_free, free.0, free.1),
        // Existing tag.
        run_validation("0.188.0", "0.188.0", ("{}", "0"), free.0, free.1),
        // Inconclusive tag lookups.
        run_validation(
            "0.188.0",
            "0.188.0",
            ("HTTP/2.0 401 Unauthorized", "1"),
            free.0,
            free.1,
        ),
        run_validation(
            "0.188.0",
            "0.188.0",
            ("HTTP/2.0 500 Internal Server Error", "1"),
            free.0,
            free.1,
        ),
        run_validation(
            "0.188.0",
            "0.188.0",
            ("connection reset", "1"),
            free.0,
            free.1,
        ),
        // Existing release.
        run_validation("0.188.0", "0.188.0", tag_free, "{}", "0"),
        // Inconclusive release lookup.
        run_validation("0.188.0", "0.188.0", tag_free, "HTTP/2.0 500 Error", "1"),
    ];
    for (index, (ok, out)) in rejected.iter().enumerate() {
        assert!(!ok, "case {index} must fail");
        assert!(out.is_empty(), "case {index} must write no outputs");
    }
}

#[test]
#[cfg(unix)]
fn release_absence_helper_accepts_only_explicit_404() {
    let dir = tempfile::tempdir().unwrap();
    mock(
        dir.path(),
        "gh",
        "#!/bin/sh\nfor arg do\n  if [ \"$arg\" = --paginate ]; then\n    printf '%s\\n' \"${MOCK_LIST:-}\"\n    exit \"${MOCK_LIST_STATUS:-0}\"\n  fi\ndone\nprintf '%s\\n' \"$@\" > \"$MOCK_ARGS\"\nprintf '%s\\n' \"$MOCK_RESPONSE\"\nexit \"$MOCK_STATUS\"\n",
    );
    // The tag lookup says 404, but the release list decides (draft releases).
    for (list, list_status, succeeds) in [
        ("", "0", true),
        ("v0.187.0\nv0.189.0", "0", true),
        ("v0.187.0\nv0.188.0", "0", false),
        ("v0.188.0", "0", false),
        ("", "1", false),
    ] {
        let output = Command::new("bash")
            .args([".github/scripts/assert-release-absent.sh", "v0.188.0"])
            .env("PATH", format!("{}:/usr/bin:/bin", dir.path().display()))
            .env("GH_REPO", "owner/repository")
            .env("MOCK_RESPONSE", "HTTP/2.0 404 Not Found")
            .env("MOCK_STATUS", "1")
            .env("MOCK_LIST", list)
            .env("MOCK_LIST_STATUS", list_status)
            .env("MOCK_ARGS", dir.path().join("lookup-args"))
            .output()
            .unwrap();
        assert_eq!(
            output.status.success(),
            succeeds,
            "release list: {list:?} status {list_status}"
        );
    }
    for (response, status, succeeds) in [
        ("HTTP/2.0 404 Not Found", "1", true),
        (
            "HTTP/2.0 401 Unauthorized\n{\"message\":\"HTTP 404 Not Found\"}",
            "1",
            false,
        ),
        ("release exists", "0", false),
        ("HTTP/2.0 403 Forbidden", "1", false),
        ("HTTP/2.0 500 Internal Server Error", "1", false),
        ("connection reset", "1", false),
    ] {
        let output = Command::new("bash")
            .args([".github/scripts/assert-release-absent.sh", "v0.188.0"])
            .env("PATH", format!("{}:/usr/bin:/bin", dir.path().display()))
            .env("GH_REPO", "owner/repository")
            .env("MOCK_RESPONSE", response)
            .env("MOCK_STATUS", status)
            .env("MOCK_ARGS", dir.path().join("lookup-args"))
            .output()
            .unwrap();
        assert_eq!(output.status.success(), succeeds, "response: {response}");
        let args = fs::read_to_string(dir.path().join("lookup-args")).unwrap();
        assert!(
            args.lines()
                .any(|argument| argument == "repos/owner/repository/releases/tags/v0.188.0")
        );
    }
}

#[test]
#[cfg(unix)]
fn tag_reservation_rejects_concurrent_creation_and_second_run() {
    let dir = tempfile::tempdir().unwrap();
    mock(
        dir.path(),
        "gh",
        "#!/bin/sh\nset -eu\n[ \"$1\" = api ] || exit 2\nprintf '%s\\n' \"$@\" > \"$MOCK_ARGS\"\nif [ \"${RACE_CREATE:-0}\" = 1 ]; then touch \"$REMOTE_TAG\"; exit 1; fi\n[ ! -e \"$REMOTE_TAG\" ] || exit 1\ntouch \"$REMOTE_TAG\"\n",
    );
    let remote = dir.path().join("remote-tag");
    let invoke = |race: &str| {
        Command::new("bash")
            .args([
                ".github/scripts/reserve-release-tag.sh",
                "v0.188.0",
                "0123456789abcdef",
            ])
            .env("PATH", format!("{}:/usr/bin:/bin", dir.path().display()))
            .env("GH_REPO", "owner/repository")
            .env("REMOTE_TAG", &remote)
            .env("MOCK_ARGS", dir.path().join("reserve-args"))
            .env("RACE_CREATE", race)
            .output()
            .unwrap()
    };
    assert!(invoke("0").status.success());
    let args = fs::read_to_string(dir.path().join("reserve-args")).unwrap();
    assert!(
        args.lines()
            .any(|argument| argument == "repos/owner/repository/git/refs")
    );
    assert!(
        !invoke("0").status.success(),
        "second reservation must fail"
    );
    fs::remove_file(&remote).unwrap();
    assert!(!invoke("1").status.success());
    assert!(remote.exists(), "the concurrent tag is never removed");
}
