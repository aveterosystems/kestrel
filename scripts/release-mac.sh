#!/usr/bin/env bash
# Builds a release for macOS on this Mac, for when GitHub has none free, and adds it to the release:
# release-mac.sh v0.1.0
set -euo pipefail
cd "$(dirname "$0")/.."
tag=${1:?Say which version, such as v0.1.0}
[ "$(uname -sm)" = "Darwin arm64" ] || { echo "This needs a Mac with an Apple processor."; exit 1; }

# Built from the tag in a folder of its own, so that nothing unfinished here gets into it.
git fetch --quiet origin "refs/tags/$tag:refs/tags/$tag"
here=$PWD
work=$(mktemp -d)
trap 'cd "$here"; git worktree remove --force "$work/source"; rm -rf "$work"' EXIT
git worktree add --quiet --detach "$work/source" "$tag"
cd "$work/source"
VERSION=${tag#v} scripts/package.sh
scripts/launch-check.sh
GH_REPO=aveterosystems/kestrel scripts/release-add.sh "$tag" target/package/*
