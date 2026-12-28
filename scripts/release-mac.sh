#!/usr/bin/env bash
# Builds a release for macOS on this Mac, for when GitHub has none free, and adds it to the draft:
# release-mac.sh v0.1.0
set -euo pipefail
cd "$(dirname "$0")/.."
tag=${1:?Say which version, such as v0.1.0}
[ "$(uname -sm)" = "Darwin arm64" ] || { echo "This needs a Mac with an Apple processor."; exit 1; }

export GH_REPO=aveterosystems/kestrel
# Its tag is only made when it is published.
commit=$(gh release view "$tag" --json targetCommitish --jq .targetCommitish)
git fetch --quiet origin "$commit"
here=$PWD
# Built in a folder of its own, so that nothing unfinished here gets into it.
work=$(mktemp -d)
trap 'cd "$here"; git worktree remove --force "$work/source"; rm -rf "$work"' EXIT
git worktree add --quiet --detach "$work/source" "$commit"
cd "$work/source"
VERSION=${tag#v} scripts/package.sh
scripts/launch-check.sh
"$here/scripts/release-add.sh" "$tag" "$commit" "$PWD"/target/package/*
