#!/usr/bin/env bash
# Adds packages to the draft of a release, and publishes it once it has one for every system:
# release-add.sh v0.1.0 target/package/*
# GH_REPO chooses another repository.
set -euo pipefail
cd "$(dirname "$0")/.."
tag=$1
shift

draft=$(gh release view "$tag" --json isDraft --jq .isDraft 2>/dev/null || echo none)
case $draft in
none)
    early=()
    case $tag in v0.*) early=(--prerelease) ;; esac
    # GitHub would list only what came after the last nightly.
    before=$(gh release list --limit 100 --json tagName --jq 'map(select(.tagName | startswith("v")))[0].tagName // ""')
    gh release create "$tag" --draft --verify-tag --title "Kestrel ${tag#v}" \
        --notes-file packaging/release-notes.md --generate-notes ${before:+--notes-start-tag "$before"} \
        ${early[@]+"${early[@]}"}
    ;;
false)
    echo "$tag is out already. Make a new version instead of changing one people have."
    exit 1
    ;;
esac
gh release upload "$tag" "$@" --clobber

there=$(gh release view "$tag" --json assets --jq '.assets[].name')
for system in windows linux macos; do
    if ! grep -q -- "-$system-" <<<"$there"; then
        echo "$tag stays a draft: it has nothing for $system yet."
        [ $system != macos ] || echo "If GitHub has no Mac, run this on one: scripts/release-mac.sh $tag"
        exit
    fi
done
gh release edit "$tag" --draft=false
echo "$tag is out."
