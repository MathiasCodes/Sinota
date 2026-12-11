#!/usr/bin/env bash
#
# check.sh - Run all repository checks before a commit
#
# Compatibility: Linux, macOS, Git Bash on Windows
# Requirements: bash 4+, git, awk, comm, grep, mktemp, od, rm, sort, tail;
#               cargo (with rustfmt and clippy) and cargo-deny unless --docs
#               is used
#
# Usage: check.sh [OPTIONS]
#        Use -h or --help for detailed usage
#
# Version: 2.0.0
# Date: 2026-10-09

set -Eeuo pipefail
IFS=$'\n\t'

readonly SCRIPT_NAME="check.sh"
readonly SCRIPT_VERSION="2.0.0"

DOCS_ONLY=0
VERBOSE=0
INFO_ACTION=""
REPO_ROOT=""
TEMP_DIR=""

show_help() {
    printf '%s\n' \
        "Usage: check.sh [OPTIONS]" \
        "" \
        "Run the repository checks. Read-only apart from Cargo build output." \
        "" \
        "Default checks, in order:" \
        "  whitespace           git diff --check for worktree and index" \
        "  spec references      spec/ paths resolve; spec/README.md lists every spec" \
        "  localization         single-locale installation invariants" \
        "  format               cargo fmt --check" \
        "  generated references COMMANDS.md, STANDARD_KEYMAP.md, keymap.example.toml" \
        "  dependencies         cargo deny check licenses advisories (needs cargo-deny)" \
        "  clippy               cargo clippy --all-targets --all-features, warnings denied" \
        "  tests                cargo test" \
        "" \
        "Options:" \
        "  -d, --docs       Run only whitespace and spec reference checks" \
        "                   (for changes without Rust or generated-file impact)" \
        "  -v, --verbose    Show progress details" \
        "  -h, --help       Show this help message and exit" \
        "  -V, --version    Show version and exit" \
        "" \
        "Examples:" \
        "  ./check.sh" \
        "  ./check.sh --docs"
}

show_version() {
    printf '%s %s\n' "$SCRIPT_NAME" "$SCRIPT_VERSION"
}

usage_error() {
    printf 'Error: %s\n' "$1" >&2
    printf 'Try %s --help for more information.\n' "$SCRIPT_NAME" >&2
    exit 2
}

fail() {
    printf 'Error: %s\n' "$1" >&2
    exit 1
}

verbose() {
    if [[ "$VERBOSE" -eq 1 ]]; then
        printf '%s\n' "$1"
    fi
    return 0
}

parse_options() {
    local original_count=$#

    while [[ $# -gt 0 ]]; do
        case "$1" in
            -d|--docs)
                DOCS_ONLY=1
                ;;
            -v|--verbose)
                VERBOSE=1
                ;;
            -h|--help)
                INFO_ACTION=help
                ;;
            -V|--version)
                INFO_ACTION=version
                ;;
            -*)
                usage_error "unknown option: $1"
                ;;
            *)
                usage_error "unexpected argument: $1"
                ;;
        esac
        shift
    done

    if [[ -n "$INFO_ACTION" && "$original_count" -ne 1 ]]; then
        usage_error "help and version options must be used alone"
    fi
}

cleanup_temp() {
    if [[ -z "$TEMP_DIR" ]]; then
        return 0
    fi

    if [[ -d "$TEMP_DIR" && "$TEMP_DIR" != "/" && "$TEMP_DIR" != "$REPO_ROOT" ]]; then
        case "$TEMP_DIR/" in
            "$REPO_ROOT/"*)
                printf 'Error: refusing to remove a temporary path inside the repository\n' >&2
                ;;
            *)
                rm -rf -- "$TEMP_DIR"
                ;;
        esac
    fi
    TEMP_DIR=""
}

prepare_temp() {
    local candidate physical temp_base

    if [[ -n "$TEMP_DIR" ]]; then
        return 0
    fi

    temp_base="${TMPDIR:-/tmp}"
    temp_base=$(cd -P -- "$temp_base" && pwd -P) || fail "could not resolve the temporary base directory"
    case "$temp_base/" in
        "$REPO_ROOT/"*)
            fail "temporary base directory must be outside the repository"
            ;;
    esac

    candidate=$(mktemp -d "$temp_base/sinota-check.XXXXXX") || \
        fail "could not create a temporary directory"
    TEMP_DIR="$candidate"
    trap cleanup_temp EXIT
    trap 'exit 1' HUP INT TERM
    physical=$(cd -P -- "$TEMP_DIR" && pwd -P) || fail "could not resolve the temporary directory"
    TEMP_DIR="$physical"

    case "$TEMP_DIR/" in
        "$REPO_ROOT/"*)
            fail "temporary directory must be outside the repository"
            ;;
    esac
}

check_requirements() {
    local tool
    local tools=(git awk comm grep mktemp od rm sort tail)

    if [[ "${BASH_VERSINFO[0]}" -lt 4 ]]; then
        fail "Bash 4 or newer is required"
    fi

    if [[ "$DOCS_ONLY" -eq 0 ]]; then
        tools+=(cargo)
    fi

    for tool in "${tools[@]}"; do
        command -v "$tool" >/dev/null 2>&1 || fail "$tool is required but was not found"
    done

    if [[ "$DOCS_ONLY" -eq 0 ]]; then
        cargo deny --version >/dev/null 2>&1 || \
            fail "cargo-deny is required but was not found (install: cargo +stable install --locked cargo-deny --version 0.22.3, or a prebuilt package; see SETUP.md)"
    fi
}

resolve_repository() {
    local source_path source_dir git_root

    source_path="${BASH_SOURCE[0]}"
    case "$source_path" in
        */*) source_dir="${source_path%/*}" ;;
        *) source_dir="." ;;
    esac
    REPO_ROOT=$(cd -P -- "$source_dir" && pwd -P) || fail "could not resolve the script directory"

    check_requirements
    git_root=$(git -C "$REPO_ROOT" rev-parse --show-toplevel 2>/dev/null) || \
        fail "script root is not a Git repository"
    # Git Bash reports C:/... while pwd reports /c/...; compare physical paths.
    git_root=$(cd -P -- "$git_root" && pwd -P) || fail "could not resolve the Git root"
    [[ "$git_root" == "$REPO_ROOT" ]] || fail "Git root does not match the script root"

    [[ -f "$REPO_ROOT/Cargo.toml" ]] || fail "Cargo.toml is missing from the repository root"
    cd -P -- "$REPO_ROOT"
}

# Run one named check; the check either succeeds or exits via fail().
# Arguments: $1 stage name, $2... command
run_stage() {
    local stage="$1"
    shift

    printf '==> %s\n' "$stage"
    "$@" || fail "$stage check failed"
    return 0
}

check_whitespace() {
    git diff --check || fail "worktree changes contain whitespace errors"
    git diff --cached --check || fail "staged changes contain whitespace errors"
}

# Write lines matching an extended regular expression as path:line:text.
# Arguments: $1 output file, $2 pattern, $3... pathspecs
grep_references() {
    local output="$1" pattern="$2" status=0
    shift 2

    git -c core.quotepath=off grep --untracked -I -n -E "$pattern" -- "$@" >"$output" || status=$?
    [[ "$status" -le 1 ]] || fail "git grep failed while scanning for spec references"
    return 0
}

# Check that spec/ references resolve and that spec/README.md lists every
# top-level spec exactly once in the form "| [<file>](<file>) |".
check_spec_references() {
    local all="$TEMP_DIR/paths-all" deleted="$TEMP_DIR/paths-deleted"
    local existing="$TEMP_DIR/paths-existing" root_refs="$TEMP_DIR/refs-root"
    local relative_refs="$TEMP_DIR/refs-relative" violations="$TEMP_DIR/violations"
    local count

    git -c core.quotepath=off ls-files --cached --others --exclude-standard | LC_ALL=C sort -u >"$all"
    git -c core.quotepath=off ls-files --deleted | LC_ALL=C sort -u >"$deleted"
    LC_ALL=C comm -23 "$all" "$deleted" >"$existing"

    grep_references "$root_refs" 'spec/[A-Za-z0-9_./-]*\.(md|toml|py)' .
    grep_references "$relative_refs" '[0-9][0-9][0-9]?-[a-z0-9-]+\.md' ':(glob)spec/*.md'

    awk -v existing="$existing" -v relative="$relative_refs" '
        function scan(text, pattern, boundary, prefix, rule,    rest, offset, ref, before) {
            rest = text
            offset = 0
            while (match(rest, pattern)) {
                ref = substr(rest, RSTART, RLENGTH)
                before = offset + RSTART > 1 ? substr(text, offset + RSTART - 1, 1) : ""
                if ((before == "" || before !~ boundary) && !((prefix ref) in exists)) {
                    print path ":" line ": " rule ": " ref
                }
                offset += RSTART + RLENGTH - 1
                rest = substr(rest, RSTART + RLENGTH)
            }
        }

        FILENAME == existing { exists[$0] = 1; next }

        {
            split_at = index($0, ":")
            path = substr($0, 1, split_at - 1)
            rest = substr($0, split_at + 1)
            split_at = index(rest, ":")
            line = substr(rest, 1, split_at - 1)
            text = substr(rest, split_at + 1)
            sub(/\r$/, "", text)
            if (FILENAME == relative) {
                scan(text, "[0-9][0-9][0-9]?-[a-z0-9-]+[.]md", "[A-Za-z0-9_/.-]", "spec/", "spec-relative")
            } else {
                scan(text, "spec/[A-Za-z0-9_./-]*[A-Za-z0-9_-][.](md|toml|py)", "[A-Za-z0-9_./-]", "", "missing file")
            }
        }
    ' "$existing" "$root_refs" "$relative_refs" >"$violations"

    if [[ ! -f spec/README.md ]]; then
        printf 'spec/README.md: index is missing\n' >>"$violations"
    else
        awk -v existing="$existing" '
            FILENAME == existing {
                if ($0 ~ /^spec\/[^\/]+[.]md$/ && $0 != "spec/README.md") {
                    specs[substr($0, 6)] = 1
                }
                next
            }

            {
                sub(/\r$/, "")
                if ($0 !~ /^\| \[[^]]*\]\([^)]*\) \|/) next
                row = substr($0, 4)
                label = row
                sub(/\].*$/, "", label)
                target = row
                sub(/^[^]]*\]\(/, "", target)
                sub(/\).*$/, "", target)
                if (label != target) {
                    print "spec/README.md:" FNR ": index row: link text differs from target: " label
                }
                rows[target]++
                row_line[target] = FNR
            }

            END {
                for (spec in specs) {
                    if (rows[spec] + 0 != 1) {
                        print "spec/README.md: index row: " spec " is listed " rows[spec] + 0 " times"
                    }
                }
                for (target in rows) {
                    if (!(target in specs)) {
                        print "spec/README.md:" row_line[target] ": index row: no such spec: " target
                    }
                }
            }
        ' "$existing" spec/README.md >>"$violations"
    fi

    if [[ -s "$violations" ]]; then
        LC_ALL=C sort -t: -k1,1 -k2,2n "$violations" | uniq >&2
        count=$(LC_ALL=C sort -u "$violations" | awk 'END { print NR }')
        fail "$count spec reference problem(s) found"
    fi
    verbose "Spec references and index are consistent"
}

check_localization() {
    local records kind field2 field3 field4 field5 field6
    local setter_count=0 setter_path="" setter_line=0
    local caller_core_count=0 caller_core_line=0 caller_external_count=0
    local caller_external_path="" caller_external_line=0
    local setter_declaration_count=0 setter_declaration_line=0 setter_closing_line=0
    local caller_declaration_count=0 caller_declaration_line=0 caller_closing_line=0
    local seam_count seam_line seam_missing
    local -a rust_files=()

    if [[ -z "$TEMP_DIR" ]]; then
        prepare_temp
    fi
    verbose "Validating single-locale installation invariants"

    while IFS= read -r path; do
        rust_files+=("$path")
    done < <(git ls-files '*.rs')
    [[ "${#rust_files[@]}" -gt 0 ]] || fail "L-SETTER: no tracked Rust sources found"

    records="$TEMP_DIR/localization.records"
    awk '
        function count_matches(text, needle,    position, found, count) {
            position = 1
            while ((found = index(substr(text, position), needle)) > 0) {
                count++
                position += found + length(needle) - 1
            }
            return count
        }

        function record_installations(kind, token, text,    position, found) {
            position = 1
            while ((found = index(substr(text, position), token)) > 0) {
                installation_kind[++installation_count] = kind
                installation_file[installation_count] = FILENAME
                installation_line[installation_count] = FNR
                position += found + length(token) - 1
            }
        }

        function finish_translation() {
            if (translation_value !~ /(^|[[:space:],])locale[[:space:]]*=/) {
                print "EXPLICIT\t" translation_file "\t" translation_start
            }
            translation_pending = 0
            translation_open = 0
            translation_depth = 0
            translation_value = ""
        }

        function finish_seam(seam_id) {
            if (seam_value[seam_id] !~ /locale:[[:space:]]*&str/) {
                seam_missing[seam_id]++
            }
            seam_pending[seam_id] = 0
            seam_open[seam_id] = 0
            seam_depth[seam_id] = 0
            seam_value[seam_id] = ""
        }

        BEGIN {
            seam_file[1] = "src/ui/git_status_formatter.rs"
            seam_signature[1] = "pub fn format_git_status("
            seam_name[1] = "format_git_status"
            seam_file[2] = "src/ui/git_status_formatter.rs"
            seam_signature[2] = "pub fn format_optional_git_status("
            seam_name[2] = "format_optional_git_status"
            seam_file[3] = "src/ui/which_key.rs"
            seam_signature[3] = "pub(crate) fn from_snapshot("
            seam_name[3] = "from_snapshot"
            seam_file[4] = "src/ui/which_key.rs"
            seam_signature[4] = "pub(crate) fn layout("
            seam_name[4] = "WhichKeyModel::layout"
            seam_file[5] = "src/ui/which_key.rs"
            seam_signature[5] = "fn candidate_label("
            seam_name[5] = "candidate_label"
            seam_file[6] = "src/ui/which_key.rs"
            seam_signature[6] = "fn localized_namespace_label("
            seam_name[6] = "localized_namespace_label"
            seam_file[7] = "src/ui/which_key.rs"
            seam_signature[7] = "fn localized_registry_label("
            seam_name[7] = "localized_registry_label"
        }

        FNR == 1 {
            if (translation_pending && FILENAME != translation_file) {
                print "EXPLICIT\t" translation_file "\t" translation_start
                translation_pending = 0
            }
            for (seam_index = 1; seam_index <= 7; seam_index++) {
                if (seam_pending[seam_index] && FILENAME != seam_file[seam_index]) {
                    seam_missing[seam_index]++
                    seam_pending[seam_index] = 0
                }
            }
        }

        {
            sub(/\r$/, "")
            if ($0 ~ /^[[:space:]]*\/\//) {
                next
            }

            if (!(FILENAME in test_attribute) && $0 ~ /^[[:space:]]*#\[cfg\(test\)\]/) {
                test_attribute[FILENAME] = FNR
            }

            if (FILENAME == "src/core/i18n.rs") {
                matches = count_matches($0, "pub fn init_i18n(")
                if (matches > 0) {
                    if (setter_declaration_count == 0) {
                        setter_declaration_line = FNR
                    }
                    setter_declaration_count += matches
                }
                if (setter_declaration_line > 0 && setter_closing_line == 0 && FNR > setter_declaration_line && $0 == "}") {
                    setter_closing_line = FNR
                }
            }

            if (FILENAME == "src/app/bootstrap.rs") {
                matches = count_matches($0, "fn initialize_i18n(")
                if (matches > 0) {
                    if (caller_declaration_count == 0) {
                        caller_declaration_line = FNR
                    }
                    caller_declaration_count += matches
                }
                if (caller_declaration_line > 0 && caller_closing_line == 0 && FNR > caller_declaration_line && $0 == "}") {
                    caller_closing_line = FNR
                }
            }

            record_installations("L-SETTER", "rust_i18n::set_locale", $0)
            record_installations("L-CALLER", "init_i18n", $0)

            if (FILENAME == "src/ui/git_status_formatter.rs" || FILENAME == "src/ui/which_key.rs") {
                if (translation_pending) {
                    translation_value = translation_value " "
                }
                for (character = 1; character <= length($0); character++) {
                    if (!translation_pending && substr($0, character, 14) == "rust_i18n::t!(") {
                        translation_pending = 1
                        translation_file = FILENAME
                        translation_start = FNR
                        translation_value = ""
                        translation_open = 0
                        translation_depth = 0
                    }
                    if (translation_pending) {
                        current = substr($0, character, 1)
                        translation_value = translation_value current
                        if (current == "(") {
                            translation_open = 1
                            translation_depth++
                        } else if (current == ")" && translation_open) {
                            translation_depth--
                            if (translation_depth == 0) {
                                finish_translation()
                            }
                        }
                    }
                }
            }

            for (seam_index = 1; seam_index <= 7; seam_index++) {
                if (FILENAME != seam_file[seam_index]) {
                    continue
                }
                if (seam_pending[seam_index]) {
                    seam_value[seam_index] = seam_value[seam_index] " "
                }
                for (character = 1; character <= length($0); character++) {
                    if (!seam_pending[seam_index] && substr($0, character, length(seam_signature[seam_index])) == seam_signature[seam_index]) {
                        seam_count[seam_index]++
                        seam_line[seam_index] = FNR
                        seam_pending[seam_index] = 1
                        seam_open[seam_index] = 1
                        seam_depth[seam_index] = 1
                        seam_value[seam_index] = seam_signature[seam_index]
                        character += length(seam_signature[seam_index]) - 1
                        continue
                    }
                    if (seam_pending[seam_index]) {
                        current = substr($0, character, 1)
                        seam_value[seam_index] = seam_value[seam_index] current
                        if (current == "(") {
                            seam_open[seam_index] = 1
                            seam_depth[seam_index]++
                        } else if (current == ")" && seam_open[seam_index]) {
                            seam_depth[seam_index]--
                            if (seam_depth[seam_index] == 0) {
                                finish_seam(seam_index)
                            }
                        }
                    }
                }
            }
        }

        END {
            if (translation_pending) {
                print "EXPLICIT\t" translation_file "\t" translation_start
            }
            for (seam_index = 1; seam_index <= 7; seam_index++) {
                if (seam_pending[seam_index]) {
                    seam_missing[seam_index]++
                }
                print "SEAM\t" seam_name[seam_index] "\t" seam_file[seam_index] "\t" seam_count[seam_index] + 0 "\t" seam_line[seam_index] + 0 "\t" seam_missing[seam_index] + 0
            }
            print "CONTEXT\tL-SETTER\t" setter_declaration_count + 0 "\t" setter_declaration_line + 0 "\t" setter_closing_line + 0
            print "CONTEXT\tL-CALLER\t" caller_declaration_count + 0 "\t" caller_declaration_line + 0 "\t" caller_closing_line + 0
            for (event = 1; event <= installation_count; event++) {
                classification = "production"
                attribute_line = 0
                if (installation_file[event] ~ /^tests\//) {
                    classification = "tests"
                } else if (test_attribute[installation_file[event]] > 0 && installation_line[event] > test_attribute[installation_file[event]]) {
                    classification = "cfg"
                    attribute_line = test_attribute[installation_file[event]]
                }
                print "INSTALL\t" installation_kind[event] "\t" installation_file[event] "\t" installation_line[event] "\t" classification "\t" attribute_line
            }
        }
    ' "${rust_files[@]}" >"$records" || fail "localization source scan failed"

    while IFS=$'\t' read -r kind field2 field3 field4 field5 field6; do
        case "$kind" in
            EXPLICIT)
                fail "L-EXPLICIT-T: $field2:$field3 rust_i18n::t! invocation lacks locale ="
                ;;
            SEAM)
                seam_count="$field4"
                seam_line="$field5"
                seam_missing="$field6"
                [[ "$seam_count" == "1" ]] || \
                    fail "L-SEAM: $field3:$seam_line declaration $field2 occurs $seam_count times"
                [[ "$seam_missing" == "0" ]] || \
                    fail "L-SEAM: $field3:$seam_line declaration $field2 lacks locale: &str"
                ;;
            CONTEXT)
                if [[ "$field2" == "L-SETTER" ]]; then
                    setter_declaration_count="$field3"
                    setter_declaration_line="$field4"
                    setter_closing_line="$field5"
                else
                    caller_declaration_count="$field3"
                    caller_declaration_line="$field4"
                    caller_closing_line="$field5"
                fi
                ;;
            INSTALL)
                if [[ "$field5" == "cfg" ]]; then
                    fail "L-TEST-INSTALL: $field3:$field4 is test-side; governing #[cfg(test)] attribute is at $field3:$field6"
                fi
                if [[ "$field5" == "tests" ]]; then
                    fail "L-TEST-INSTALL: $field3:$field4 is test-side by tests/ integration-test path classification"
                fi
                if [[ "$field2" == "L-SETTER" ]]; then
                    ((setter_count += 1))
                    setter_path="$field3"
                    setter_line="$field4"
                elif [[ "$field3" == "src/core/i18n.rs" ]]; then
                    ((caller_core_count += 1))
                    caller_core_line="$field4"
                else
                    ((caller_external_count += 1))
                    caller_external_path="$field3"
                    caller_external_line="$field4"
                fi
                ;;
        esac
    done <"$records"

    [[ "$setter_count" == "1" ]] || \
        fail "L-SETTER: src/core/i18n.rs:$setter_declaration_line expected one executable rust_i18n::set_locale occurrence, found $setter_count"
    [[ "$setter_path" == "src/core/i18n.rs" ]] || \
        fail "L-SETTER: $setter_path:$setter_line must be in src/core/i18n.rs"
    [[ "$setter_declaration_count" == "1" && "$setter_closing_line" -gt "$setter_declaration_line" ]] || \
        fail "L-SETTER: src/core/i18n.rs:$setter_declaration_line requires one pub fn init_i18n declaration with a closing brace"
    [[ "$setter_line" -gt "$setter_declaration_line" && "$setter_line" -lt "$setter_closing_line" ]] || \
        fail "L-SETTER: $setter_path:$setter_line must be inside pub fn init_i18n"

    [[ "$caller_core_count" == "1" && "$caller_core_line" == "$setter_declaration_line" ]] || \
        fail "L-CALLER: src/core/i18n.rs:$caller_core_line requires the single init_i18n definition occurrence"
    [[ "$caller_external_count" == "1" ]] || \
        fail "L-CALLER: src/app/bootstrap.rs:$caller_declaration_line expected one executable init_i18n caller outside src/core/i18n.rs, found $caller_external_count"
    [[ "$caller_external_path" == "src/app/bootstrap.rs" ]] || \
        fail "L-CALLER: $caller_external_path:$caller_external_line must be in src/app/bootstrap.rs"
    [[ "$caller_declaration_count" == "1" && "$caller_closing_line" -gt "$caller_declaration_line" ]] || \
        fail "L-CALLER: src/app/bootstrap.rs:$caller_declaration_line requires one fn initialize_i18n declaration with a closing brace"
    [[ "$caller_external_line" -gt "$caller_declaration_line" && "$caller_external_line" -lt "$caller_closing_line" ]] || \
        fail "L-CALLER: $caller_external_path:$caller_external_line must be inside fn initialize_i18n"

    verbose "Single-locale installation validation passed"
}

check_final_lf() {
    local path="$1"
    tail -c 2 "$path" | od -An -t u1 | awk '
        { for (field=1; field<=NF; field++) { previous=last; last=$field; count++ } }
        END { exit !(count >= 1 && last == 10 && (count == 1 || previous != 10)) }
    '
}

check_file_bytes() {
    local display_path="$1" actual_path="$2" source="$3"

    if LC_ALL=C grep -q $'\r' "$actual_path"; then
        fail "$display_path: $source contains CR bytes"
    fi
    check_final_lf "$actual_path" || fail "$display_path: $source must contain exactly one final LF"
}

check_generated() {
    local path attributes index_file index=0
    local generated_paths=(COMMANDS.md STANDARD_KEYMAP.md keymap.example.toml)

    verbose "Validating generated command and keymap references"
    for path in "${generated_paths[@]}"; do
        git ls-files --error-unmatch -- "$path" >/dev/null 2>&1 || fail "$path: generated file is not tracked"
        [[ -f "$path" ]] || fail "$path: generated worktree file is missing"

        attributes=$(git check-attr text eol -- "$path") || fail "$path: could not read Git attributes"
        [[ "$attributes" == "$path: text: set"$'\n'"$path: eol: lf" ]] || \
            fail "$path: expected Git attributes text eol=lf"

        index_file="$TEMP_DIR/index-$index"
        git show ":$path" >"$index_file" || fail "$path: could not read the index content"
        check_file_bytes "$path" "$index_file" "index content"
        check_file_bytes "$path" "$path" "worktree content"
        ((index += 1))
    done

    cargo run --locked --quiet --bin generate_command_references -- --check || \
        fail "generate_command_references --check failed"
    verbose "Generated reference validation passed"
}

main() {
    parse_options "$@"

    case "$INFO_ACTION" in
        help) show_help; exit 0 ;;
        version) show_version; exit 0 ;;
    esac

    resolve_repository
    prepare_temp

    run_stage "whitespace" check_whitespace
    run_stage "spec references" check_spec_references
    if [[ "$DOCS_ONLY" -eq 1 ]]; then
        printf 'All documentation checks passed\n'
        return 0
    fi

    run_stage "localization" check_localization
    run_stage "format" cargo fmt --check
    run_stage "generated references" check_generated
    run_stage "dependencies" cargo deny --locked check licenses advisories
    run_stage "clippy" cargo clippy --locked --quiet --all-targets --all-features -- -D warnings
    run_stage "tests" cargo test --locked --quiet --features tui-runtime-tests
    printf 'All checks passed\n'
}

main "$@"
