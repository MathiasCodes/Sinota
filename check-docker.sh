#!/usr/bin/env bash
#
# check-docker.sh - Run check.sh inside a Rust Docker container
#
# Compatibility: Linux, macOS, Git Bash on Windows
# Requirements: bash 4+, docker (running engine), git, sed, tar
#
# Usage: check-docker.sh [OPTIONS] [CHECK_OPTIONS...]
#        Use -h or --help for detailed usage
#
# Version: 1.1.0
# Date: 2026-10-30

set -Eeuo pipefail
IFS=$'\n\t'

readonly SCRIPT_NAME="check-docker.sh"
readonly SCRIPT_VERSION="1.1.0"
readonly TARGET_VOLUME="sinota-target"
readonly REGISTRY_VOLUME="sinota-cargo"

IMAGE="${SINOTA_RUST_IMAGE:-}"
PULL=0
INFO_ACTION=""
REPO_ROOT=""
CHECK_ARGS=()

show_help() {
    printf '%s\n' \
        "Usage: check-docker.sh [OPTIONS] [CHECK_OPTIONS...]" \
        "" \
        "Run ./check.sh in a Rust container for machines without a local Rust" \
        "toolchain. The working tree (without target/) is copied into the" \
        "container with tar instead of being bind-mounted, because file access" \
        "across the Windows/WSL boundary is slow; check.sh only reads, so" \
        "nothing is copied back. Build output and the Cargo registry live in" \
        "the Docker volumes $TARGET_VOLUME and $REGISTRY_VOLUME, so the local" \
        "target/ directory is left untouched." \
        "" \
        "The image defaults to rust:<rust-version> from Cargo.toml. The host's" \
        "core.autocrlf setting is passed into the container so that a CRLF" \
        "checkout on Windows is not reported as modified." \
        "" \
        "Options:" \
        "  -i, --image IMAGE  Use IMAGE instead of the default Rust image" \
        "                     (also settable via SINOTA_RUST_IMAGE)" \
        "  -p, --pull         Pull the image before running" \
        "  -h, --help         Show this help message and exit" \
        "  -V, --version      Show version and exit" \
        "" \
        "All other arguments are passed to check.sh (for example --docs or" \
        "--verbose). Use -- to pass arguments that clash with the options above." \
        "" \
        "Examples:" \
        "  ./check-docker.sh" \
        "  ./check-docker.sh --verbose" \
        "  ./check-docker.sh --pull -- --help"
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

parse_options() {
    while [[ $# -gt 0 ]]; do
        case "$1" in
            -i|--image)
                [[ $# -ge 2 && -n "$2" ]] || usage_error "$1 requires an image name"
                IMAGE="$2"
                shift
                ;;
            --image=*)
                IMAGE="${1#--image=}"
                [[ -n "$IMAGE" ]] || usage_error "--image requires an image name"
                ;;
            -p|--pull)
                PULL=1
                ;;
            -h|--help)
                INFO_ACTION=help
                ;;
            -V|--version)
                INFO_ACTION=version
                ;;
            --)
                shift
                CHECK_ARGS+=("$@")
                return 0
                ;;
            *)
                CHECK_ARGS+=("$1")
                ;;
        esac
        shift
    done
    return 0
}

resolve_repository() {
    local source_path source_dir

    source_path="${BASH_SOURCE[0]}"
    case "$source_path" in
        */*) source_dir="${source_path%/*}" ;;
        *) source_dir="." ;;
    esac
    REPO_ROOT=$(cd -P -- "$source_dir" && pwd -P) || fail "could not resolve the script directory"
    [[ -f "$REPO_ROOT/Cargo.toml" ]] || fail "Cargo.toml is missing from the repository root"
    [[ -x "$REPO_ROOT/check.sh" ]] || fail "check.sh is missing or not executable"
}

check_requirements() {
    command -v docker >/dev/null 2>&1 || fail "docker is not installed"
    command -v git >/dev/null 2>&1 || fail "git is not installed"
    command -v tar >/dev/null 2>&1 || fail "tar is not installed"
    docker info >/dev/null 2>&1 || fail "the Docker engine is not running"
}

# Print the default image derived from rust-version in Cargo.toml.
default_image() {
    local version

    version=$(sed -n 's/^rust-version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$REPO_ROOT/Cargo.toml")
    [[ -n "$version" ]] || fail "rust-version is missing from Cargo.toml"
    printf 'rust:%s\n' "$version"
}

main() {
    local autocrlf inner

    parse_options "$@"

    case "$INFO_ACTION" in
        help) show_help; exit 0 ;;
        version) show_version; exit 0 ;;
    esac

    resolve_repository
    check_requirements

    if [[ -z "$IMAGE" ]]; then
        IMAGE=$(default_image)
    fi
    autocrlf=$(git -C "$REPO_ROOT" config --get core.autocrlf || true)

    if [[ "$PULL" -eq 1 ]]; then
        docker pull "$IMAGE" || fail "could not pull $IMAGE"
    fi

    # Runs inside the container; positional parameters are the check.sh arguments.
    # tar keeps modification times, so the build in the target volume stays
    # incremental.
    inner='set -e
tar -xf - -C /work --no-same-owner
cd /work
if ! log=$(rustup component add rustfmt clippy 2>&1); then
    printf "%s\n" "$log" >&2
    exit 1
fi
export CARGO_INSTALL_ROOT=/usr/local/cargo/registry/tools
export PATH="$CARGO_INSTALL_ROOT/bin:$PATH"
# cargo-deny needs a newer compiler than the project toolchain; the binary is
# cached in the registry volume. check.sh then fetches the advisory database
# on every Docker run, so the container needs network access.
skip_deny=0
for arg in "$@"; do
    case "$arg" in
        -d|--docs) skip_deny=1 ;;
    esac
done
if [ "$skip_deny" -eq 0 ] && ! cargo deny --version 2>/dev/null | grep -q "0\.22\.3"; then
    printf "Installing cargo-deny 0.22.3 (first run only)\n"
    if ! log=$(rustup toolchain install stable --profile minimal 2>&1); then
        printf "%s\n" "$log" >&2
        exit 1
    fi
    if ! log=$(cargo +stable install --locked cargo-deny --version 0.22.3 2>&1); then
        printf "%s\n" "$log" >&2
        exit 1
    fi
fi
git config --global --add safe.directory /work
if [ -n "$SINOTA_AUTOCRLF" ]; then
    git config --global core.autocrlf "$SINOTA_AUTOCRLF"
fi
exec bash ./check.sh "$@"'

    printf 'Running check.sh in %s\n' "$IMAGE"
    # MSYS_NO_PATHCONV stops Git Bash from rewriting the container paths.
    tar -C "$REPO_ROOT" --exclude=./target -cf - . |
        MSYS_NO_PATHCONV=1 docker run --rm -i \
            -v "$TARGET_VOLUME:/work/target" \
            -v "$REGISTRY_VOLUME:/usr/local/cargo/registry" \
            -e "SINOTA_AUTOCRLF=$autocrlf" \
            "$IMAGE" \
            bash -c "$inner" check-docker "${CHECK_ARGS[@]}"
}

main "$@"
