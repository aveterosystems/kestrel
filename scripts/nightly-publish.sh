#!/usr/bin/env bash
# Publishes a nightly from its packages, and removes those of the oldest: nightly-publish.sh 0.1.0-nightly.20261228.57 packages/*
# GH_REPO chooses another repository.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$1
shift
# The program asks for the 30 newest releases, and the last real one has to stay among them.
kept=20

[ -e "${1:-}" ] || { echo "There is no package to publish."; exit 1; }
# Not `v…`, which is what a release goes by: those who run one must not be told of a nightly.
tag=nightly-v$version
nightlies() {
    gh release list --limit 100 --json tagName,publishedAt \
        --jq 'map(select(.tagName | startswith("nightly-v"))) | sort_by(.publishedAt) | reverse | .[].tagName'
}

# Not `head`, which ends the list early and with it the script.
before=$(nightlies | sed -n 1p)
# The program lists the nightlies by it, for going back to one.
title="Nightly ${version##*.}: $(git log -1 --format=%s)"
gh release create "$tag" "$@" --prerelease --target "$(git rev-parse HEAD)" --title "$title" \
    --notes-file packaging/nightly-notes.md --generate-notes ${before:+--notes-start-tag "$before"}
echo "$tag is out."

nightlies | tail -n +$((kept + 1)) | while read -r old; do
    # Its tag stays, so that a release can still be made from it.
    gh release delete "$old" --yes
done
