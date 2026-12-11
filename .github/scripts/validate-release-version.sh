#!/usr/bin/env bash
# Validates the package version for a public release and checks that neither
# the tag nor the release exists yet. Writes version and tag to GITHUB_OUTPUT.
set -euo pipefail

: "${GH_REPO:?GH_REPO must name the repository}"
output=${GITHUB_OUTPUT:-/dev/stdout}

version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml | head -n 1)
if [[ ! "$version" =~ ^0\.[0-9]+\.[0-9]+$ ]]; then
  echo "Version is not a completed 0.N.P release: ${version:-<not found>}" >&2
  exit 1
fi

lock_version=$(awk '/^name = "sinota"$/ { found=1; next } found && /^version = / { gsub(/"/, "", $3); print $3; exit }' Cargo.lock)
if [[ "$lock_version" != "$version" ]]; then
  echo "Cargo.lock does not contain sinota version $version (found: ${lock_version:-<none>})." >&2
  exit 1
fi

tag="v$version"
# Use the API (authenticated with GH_TOKEN): anonymous git access fails in
# private repositories.
set +e
response=$(gh api --include "repos/$GH_REPO/git/ref/tags/$tag" 2>&1)
status=$?
set -e
if [[ $status -eq 0 ]]; then
  echo "Tag $tag already exists." >&2
  exit 1
fi
http_status=$(printf '%s\n' "$response" | awk '/^HTTP\/[0-9.]+[[:space:]]+[0-9]{3}([[:space:]]|$)/ { status=$2 } END { print status }')
if [[ $http_status != 404 ]]; then
  printf 'Could not reliably check remote tag %s (HTTP status %s); gh api exited %s: %s\n' "$tag" "${http_status:-unknown}" "$status" "$response" >&2
  exit 1
fi

bash "$(dirname "$0")/assert-release-absent.sh" "$tag"

{
  echo "version=$version"
  echo "tag=$tag"
} >> "$output"
