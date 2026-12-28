#!/usr/bin/env bash
# Whether it is time for a nightly: succeeds if the newest one is six hours old and more than documents changed since.
# GH_REPO chooses another repository.
set -euo pipefail
cd "$(dirname "$0")/.."

newest=$(gh release list --limit 100 --json tagName,publishedAt \
    --jq 'map(select(.tagName | startswith("nightly-v"))) | max_by(.publishedAt) // empty | "\(.tagName) \(.publishedAt)"')
[ -n "$newest" ] || exit 0
read -r tag published <<<"$newest"

if (($(date +%s) - $(date -d "$published" +%s) < 6 * 60 * 60)); then
    echo "Not yet. $tag came out at $published."
    exit 1
fi
if git diff --quiet "$tag" HEAD -- . ':(exclude)docs' ':(exclude,glob)*.md'; then
    echo "Nothing to try has changed since $tag."
    exit 1
fi
