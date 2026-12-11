#!/usr/bin/env bash
set -euo pipefail

tag=${1:?usage: reserve-release-tag.sh <tag> <commit>}
commit=${2:?usage: reserve-release-tag.sh <tag> <commit>}
: "${GH_REPO:?GH_REPO must name the repository}"

# GitHub's create-ref API fails if the name already exists; never update or force it.
if ! gh api --method POST "repos/$GH_REPO/git/refs" \
  -f "ref=refs/tags/$tag" -f "sha=$commit"; then
  echo "Could not reserve refs/tags/$tag at $commit; the tag may have been created concurrently. No existing tag was changed." >&2
  exit 1
fi
