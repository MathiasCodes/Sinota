#!/usr/bin/env bash
set -euo pipefail

tag=${1:?usage: assert-release-absent.sh <tag>}
: "${GH_REPO:?GH_REPO must name the repository}"

set +e
response=$(gh api --include "repos/$GH_REPO/releases/tags/$tag" 2>&1)
status=$?
set -e

if [[ $status -eq 0 ]]; then
  echo "Release $tag already exists." >&2
  exit 1
fi
http_status=$(printf '%s\n' "$response" | awk '/^HTTP\/[0-9.]+[[:space:]]+[0-9]{3}([[:space:]]|$)/ { status=$2 } END { print status }')
if [[ $http_status != 404 ]]; then
  printf 'Could not establish that release %s is absent; gh api exited %s: %s\n' "$tag" "$status" "$response" >&2
  exit 1
fi

# The tag lookup does not see draft releases, so list all releases as well.
set +e
tags=$(gh api "repos/$GH_REPO/releases" --paginate --jq '.[].tag_name' 2>&1)
status=$?
set -e
if [[ $status -ne 0 ]]; then
  printf 'Could not list releases to check %s; gh api exited %s: %s\n' "$tag" "$status" "$tags" >&2
  exit 1
fi
if printf '%s\n' "$tags" | grep -Fxq -- "$tag"; then
  echo "Release $tag already exists (possibly a draft)." >&2
  exit 1
fi
