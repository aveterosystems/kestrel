#!/usr/bin/env bash
# Says which nightly is the newest if it has no package for a system, and nothing if it has: nightly-without.sh macos
# GH_REPO chooses another repository.
set -euo pipefail
system=$1

tag=$(gh release list --limit 100 --json tagName,publishedAt \
    --jq 'map(select(.tagName | startswith("nightly-v"))) | max_by(.publishedAt).tagName // ""')
[ -n "$tag" ] || exit 0
there=$(gh release view "$tag" --json assets --jq '.assets[].name')
if ! grep -q -- "-$system-" <<<"$there"; then
    echo "tag=$tag"
    echo "version=${tag#nightly-v}"
fi
