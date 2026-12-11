#!/usr/bin/env bash
#
# migrate-to-single-repo.sh - One-time snapshot of this repository as a new
#                             root commit in a local checkout of the public
#                             Sinota repository
#
# Compatibility: Linux, macOS, Git Bash on Windows
# Requirements: bash 4+, git, dirname, mktemp, rm, sed, sort
#
# The snapshot contains the files tracked at the chosen commit, minus the
# exclusion list below. Untracked and ignored files are never part of it.
#
# This script never pushes, never touches the remote, and never replaces the
# target's .git directory. It creates one new commit without a parent in the
# target and moves the target's current branch to it. The previous branch tip
# stays reachable through the reflog until the reflog expires.
#
# Usage: migrate-to-single-repo.sh --commit <rev> --target <checkout> [--apply]
#        Use -h or --help for detailed usage

set -Eeuo pipefail

readonly SCRIPT_NAME="migrate-to-single-repo.sh"
readonly COMMIT_MESSAGE="Import development snapshot"

# Exclusion list approved by the user on 2026-12-08, extended on 2026-12-10.
# One path per line.
# An entry ending in "/" excludes the whole directory; any other entry
# excludes exactly that file.
EXCLUDED_PATHS=(
    ".vscode/"                                # Personal editor settings
    "build-and-run.sh"                        # Personal helper
    "publish.sh"                              # Personal local deployment
    "docs/public-alpha-readiness-report.md"   # Internal analysis
    "docs/alpha-audit.md"                     # Private audit record
)

REV=""
TARGET=""
APPLY=0
TEMP_DIR=""

show_help() {
    printf '%s\n' \
        "Usage: $SCRIPT_NAME --commit <rev> --target <checkout> [--apply]" \
        "" \
        "Build a snapshot of this repository as one new root commit in a local" \
        "checkout of the public repository. Without --apply it is a dry run:" \
        "it prints the complete file list and the difference against the" \
        "target's current tree and writes nothing." \
        "" \
        "Options:" \
        "  --commit <rev>      Source commit (tracked files at this commit)" \
        "  --target <path>     Local checkout of the public repository" \
        "  --apply             Create the parentless commit in the target" \
        "  -h, --help          Show this help message and exit" \
        "" \
        "Refuses a target that is this repository, is not a Git checkout on a" \
        "branch, or has uncommitted changes. Never pushes."
}

die() {
    printf 'Error: %s\n' "$1" >&2
    exit 1
}

cleanup() {
    if [[ -n "$TEMP_DIR" && -d "$TEMP_DIR" ]]; then
        rm -rf "$TEMP_DIR"
    fi
}
trap cleanup EXIT

# Nothing inherited from the caller may redirect Git to another repository.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY \
    GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_COMMON_DIR

while [[ $# -gt 0 ]]; do
    case "$1" in
        --commit)
            [[ $# -ge 2 ]] || die "Missing value for --commit"
            REV="$2"
            shift 2
            ;;
        --target)
            [[ $# -ge 2 ]] || die "Missing value for --target"
            TARGET="$2"
            shift 2
            ;;
        --apply)
            APPLY=1
            shift
            ;;
        -h|--help)
            show_help
            exit 0
            ;;
        *)
            printf 'Error: Unknown option: %s\n' "$1" >&2
            show_help >&2
            exit 2
            ;;
    esac
done

[[ -n "$REV" ]] || die "--commit is required"
[[ -n "$TARGET" ]] || die "--target is required"

for tool in git mktemp rm sort sed dirname; do
    command -v "$tool" >/dev/null 2>&1 || die "$tool is required but not installed"
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SOURCE_ROOT="$(git -C "$SCRIPT_DIR" rev-parse --show-toplevel)"
SOURCE_GIT_COMMON="$(cd "$SOURCE_ROOT" && cd "$(git rev-parse --git-common-dir)" && pwd -P)"
COMMIT="$(git -C "$SOURCE_ROOT" rev-parse --verify --quiet "${REV}^{commit}")" \
    || die "Not a commit in the source repository: $REV"

# --- Validate the target ---------------------------------------------------

[[ -d "$TARGET" ]] || die "Target is not a directory: $TARGET"
TARGET_ROOT="$(git -C "$TARGET" rev-parse --show-toplevel 2>/dev/null)" \
    || die "Target is not a Git checkout: $TARGET"
TARGET_REAL="$(cd "$TARGET" && pwd -P)"
TARGET_ROOT_REAL="$(cd "$TARGET_ROOT" && pwd -P)"
[[ "$TARGET_REAL" == "$TARGET_ROOT_REAL" ]] \
    || die "Target must be the top level of a checkout: $TARGET_ROOT"
TARGET_GIT_COMMON="$(cd "$TARGET_ROOT" && cd "$(git rev-parse --git-common-dir)" && pwd -P)"
SOURCE_REAL="$(cd "$SOURCE_ROOT" && pwd -P)"
if [[ "$TARGET_ROOT_REAL" == "$SOURCE_REAL" || "$TARGET_GIT_COMMON" == "$SOURCE_GIT_COMMON" ]]; then
    die "Target must not be the source repository"
fi
git -C "$TARGET_ROOT" symbolic-ref --quiet HEAD >/dev/null \
    || die "Target HEAD is detached; check out a branch first"
OLD_HEAD="$(git -C "$TARGET_ROOT" rev-parse --verify --quiet HEAD)" \
    || die "Target has no commits"
if [[ -n "$(GIT_OPTIONAL_LOCKS=0 git -C "$TARGET_ROOT" status --porcelain --untracked-files=all)" ]]; then
    die "Target has uncommitted changes; commit, stash or remove them first"
fi
TARGET_GIT_DIR="$(git -C "$TARGET_ROOT" rev-parse --absolute-git-dir)"

# --- Build the file set from the tracked files at the commit ---------------

is_excluded() {
    local path="$1" entry
    for entry in "${EXCLUDED_PATHS[@]}"; do
        if [[ "$entry" == */ ]]; then
            [[ "$path" == "$entry"* ]] && return 0
        else
            [[ "$path" == "$entry" ]] && return 0
        fi
    done
    return 1
}

declare -A NEW_ENTRY=()   # path -> "mode sha"
declare -A OLD_ENTRY=()   # path -> "mode sha"
declare -A EXCLUDED_HIT=()
EXCLUDED_COUNT=0

while IFS= read -r -d '' record; do
    meta="${record%%$'\t'*}"
    path="${record#*$'\t'}"
    read -r mode type sha <<<"$meta"
    [[ "$path" != *$'\n'* ]] || die "Path containing a newline is not supported: ${path//$'\n'/\\n}"
    [[ "$type" == "blob" ]] || die "Unsupported entry '$path' of type $type (submodules are not supported)"
    if is_excluded "$path"; then
        EXCLUDED_COUNT=$((EXCLUDED_COUNT + 1))
        for entry in "${EXCLUDED_PATHS[@]}"; do
            if [[ "$entry" == */ && "$path" == "$entry"* ]] || [[ "$path" == "$entry" ]]; then
                EXCLUDED_HIT["$entry"]=1
            fi
        done
        continue
    fi
    NEW_ENTRY["$path"]="$mode $sha"
done < <(git -C "$SOURCE_ROOT" ls-tree -r -z --full-tree "$COMMIT")

while IFS= read -r -d '' record; do
    meta="${record%%$'\t'*}"
    path="${record#*$'\t'}"
    read -r mode _type sha <<<"$meta"
    [[ "$path" != *$'\n'* ]] || die "Target path containing a newline is not supported: ${path//$'\n'/\\n}"
    OLD_ENTRY["$path"]="$mode $sha"
done < <(git -C "$TARGET_ROOT" ls-tree -r -z --full-tree HEAD)

[[ ${#NEW_ENTRY[@]} -gt 0 ]] || die "The snapshot would be empty"

# An ignored file of the target at a path the snapshot contains would be
# overwritten by the checkout without being part of any commit.
declare -A SNAPSHOT_DIR=()
for path in "${!NEW_ENTRY[@]}"; do
    parent="$path"
    while [[ "$parent" == */* ]]; do
        parent="${parent%/*}"
        SNAPSHOT_DIR["$parent"]=1
    done
done
while IFS= read -r -d '' path; do
    conflict=""
    if [[ -n "${NEW_ENTRY[$path]+x}" || -n "${SNAPSHOT_DIR[$path]+x}" ]]; then
        conflict=1
    else
        # A parent of the ignored path may be a snapshot file.
        parent="$path"
        while [[ "$parent" == */* ]]; do
            parent="${parent%/*}"
            if [[ -n "${NEW_ENTRY[$parent]+x}" ]]; then
                conflict=1
                break
            fi
        done
    fi
    [[ -z "$conflict" ]] || die "Ignored file in the target collides with a snapshot path: $path"
done < <(GIT_OPTIONAL_LOCKS=0 git -C "$TARGET_ROOT" ls-files -z --others --ignored --exclude-standard)

# --- Report (this is the dry run) ------------------------------------------

printf 'Source commit: %s\n' "$(git -C "$SOURCE_ROOT" log -1 --format='%h %s' "$COMMIT")"
printf 'Target:        %s (branch %s, tip %s)\n' "$TARGET_ROOT" \
    "$(git -C "$TARGET_ROOT" symbolic-ref --short HEAD)" \
    "$(git -C "$TARGET_ROOT" rev-parse --short HEAD)"
printf 'Author:        %s\n' "$(git -C "$TARGET_ROOT" var GIT_AUTHOR_IDENT 2>/dev/null || echo 'not configured')"
printf 'Committer:     %s\n' "$(git -C "$TARGET_ROOT" var GIT_COMMITTER_IDENT 2>/dev/null || echo 'not configured')"
printf '\nExcluded (%d tracked file(s)):\n' "$EXCLUDED_COUNT"
for entry in "${EXCLUDED_PATHS[@]}"; do
    if [[ -n "${EXCLUDED_HIT[$entry]:-}" ]]; then
        printf '  %s\n' "$entry"
    else
        printf '  %s (not tracked at this commit)\n' "$entry"
    fi
done

printf '\nSnapshot file list (%d files):\n' "${#NEW_ENTRY[@]}"
printf '%s\n' "${!NEW_ENTRY[@]}" | LC_ALL=C sort | sed 's/^/  /'

added=0
modified=0
removed=0
printf '\nDifference against the current target tree:\n'
while IFS= read -r path; do
    if [[ -z "${OLD_ENTRY[$path]+x}" ]]; then
        printf '  A %s\n' "$path"
        added=$((added + 1))
    elif [[ "${OLD_ENTRY[$path]}" != "${NEW_ENTRY[$path]}" ]]; then
        printf '  M %s\n' "$path"
        modified=$((modified + 1))
    fi
done < <(printf '%s\n' "${!NEW_ENTRY[@]}" | LC_ALL=C sort)
if [[ ${#OLD_ENTRY[@]} -gt 0 ]]; then
    while IFS= read -r path; do
        if [[ -z "${NEW_ENTRY[$path]+x}" ]]; then
            printf '  D %s\n' "$path"
            removed=$((removed + 1))
        fi
    done < <(printf '%s\n' "${!OLD_ENTRY[@]}" | LC_ALL=C sort)
fi
printf '  %d added, %d modified, %d deleted\n' "$added" "$modified" "$removed"

if [[ $APPLY -eq 0 ]]; then
    printf '\nDry run: nothing was written. Re-run with --apply to create the commit.\n'
    exit 0
fi

# --- Apply: copy blobs, build the tree from index info, commit without parent
#
# No working files are involved, so file mode, symlink, line-ending and
# export attribute settings cannot alter the committed content.

TEMP_DIR="$(mktemp -d)"
while IFS= read -r path; do
    read -r mode sha <<<"${NEW_ENTRY[$path]}"
    copied="$(git -C "$SOURCE_ROOT" cat-file blob "$sha" \
        | git --git-dir="$TARGET_GIT_DIR" hash-object -w --no-filters --stdin)"
    [[ "$copied" == "$sha" ]] || die "Blob hash changed while copying '$path'; nothing was changed"
done < <(printf '%s\n' "${!NEW_ENTRY[@]}" | LC_ALL=C sort)

for path in "${!NEW_ENTRY[@]}"; do
    read -r mode sha <<<"${NEW_ENTRY[$path]}"
    printf '%s %s 0\t%s\0' "$mode" "$sha" "$path"
done | GIT_INDEX_FILE="$TEMP_DIR/index" git --git-dir="$TARGET_GIT_DIR" update-index -z --index-info
TREE="$(GIT_INDEX_FILE="$TEMP_DIR/index" git --git-dir="$TARGET_GIT_DIR" write-tree)"

# The staged tree must equal the filtered source tree exactly.
declare -A STAGED=()
while IFS= read -r -d '' record; do
    meta="${record%%$'\t'*}"
    path="${record#*$'\t'}"
    read -r mode _type sha <<<"$meta"
    STAGED["$path"]="$mode $sha"
done < <(git --git-dir="$TARGET_GIT_DIR" ls-tree -r -z --full-tree "$TREE")
[[ ${#STAGED[@]} -eq ${#NEW_ENTRY[@]} ]] \
    || die "Staged tree has ${#STAGED[@]} files, expected ${#NEW_ENTRY[@]}; nothing was changed"
for path in "${!NEW_ENTRY[@]}"; do
    [[ "${STAGED[$path]:-}" == "${NEW_ENTRY[$path]}" ]] \
        || die "Staged content differs for '$path'; nothing was changed"
done

NEW_COMMIT="$(git --git-dir="$TARGET_GIT_DIR" commit-tree "$TREE" -m "$COMMIT_MESSAGE")"
git -C "$TARGET_ROOT" update-ref -m "snapshot: new root commit from single-repository migration" \
    HEAD "$NEW_COMMIT" "$OLD_HEAD"
git -C "$TARGET_ROOT" reset --hard --quiet HEAD

if git -C "$TARGET_ROOT" rev-parse --verify --quiet "HEAD^" >/dev/null; then
    die "New commit unexpectedly has a parent"
fi

printf '\nCreated root commit %s in %s.\n' "$NEW_COMMIT" "$TARGET_ROOT"
printf 'Previous branch tip: %s (reachable through the reflog).\n' "$OLD_HEAD"
printf 'To go back: git -C "%s" reset --hard %s\n' "$TARGET_ROOT" "$OLD_HEAD"
printf 'Nothing was pushed.\n'
