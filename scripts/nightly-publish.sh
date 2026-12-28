#!/usr/bin/env bash
# Publishes a nightly from its packages, and removes the oldest ones: nightly-publish.sh 0.1.0-nightly.20261228.57 packages/*
# GH_REPO chooses another repository.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$1
shift
# The program asks for the 30 newest releases, and the last real one has to stay among them.
kept=10

[ -e "${1:-}" ] || { echo "There is no package to publish."; exit 1; }
# Not `v…`, which is what a release goes by: those who run one must not be told of a nightly.
tag=nightly-v$version
nightlies() {
    gh release list --limit 100 --json tagName,publishedAt \
        --jq 'map(select(.tagName | startswith("nightly-v"))) | sort_by(.publishedAt) | reverse | .[].tagName'
}

before=$(nightlies | head -1)
gh release create "$tag" "$@" --prerelease --target "$(git rev-parse HEAD)" --title "Kestrel Nightly $version" \
    --notes-file packaging/nightly-notes.md --generate-notes ${before:+--notes-start-tag "$before"}
echo "$tag is out."

nightlies | tail -n +$((kept + 1)) | while read -r old; do
    gh release delete "$old" --yes --cleanup-tag
done
