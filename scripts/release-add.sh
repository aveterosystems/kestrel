#!/usr/bin/env bash
# Adds packages to the draft of a release, and makes the draft if there is none of this commit:
# release-add.sh v0.1.0 <commit> target/package/*
# GH_REPO chooses another repository.
set -euo pipefail
cd "$(dirname "$0")/.."
tag=$1
commit=$2
shift 2

draft=$(gh release view "$tag" --json isDraft,targetCommitish --jq '"\(.isDraft) \(.targetCommitish)"' 2>/dev/null || echo none)
case $draft in
"true $commit") ;;
false*)
    echo "$tag is out already. Make a new version instead of changing one people have."
    exit 1
    ;;
*)
    # The draft of another candidate for the same version gives way to this one.
    [ "$draft" = none ] || gh release delete "$tag" --yes
    early=()
    case $tag in v0.*) early=(--prerelease) ;; esac
    # GitHub would list only what came after the last nightly.
    before=$(gh release list --limit 100 --exclude-drafts --json tagName \
        --jq 'map(select(.tagName | startswith("v")))[0].tagName // ""')
    git show "$commit:packaging/release-notes.md" |
        gh release create "$tag" --draft --target "$commit" --title "Kestrel ${tag#v}" --notes-file - \
            --generate-notes ${before:+--notes-start-tag "$before"} ${early[@]+"${early[@]}"} >/dev/null
    ;;
esac
[ -e "${1:-}" ] && gh release upload "$tag" "$@" --clobber

there=$(gh release view "$tag" --json assets --jq '.assets[].name')
page=$(gh release view "$tag" --json url --jq .url)
missing=
for system in windows linux macos; do
    grep -q -- "-$system-" <<<"$there" || missing+=" $system"
done
if [ -n "$missing" ]; then
    echo "Don't publish $tag yet: its draft has nothing for$missing. $page"
    echo "GitHub may have had no computer free. Run the failed job again, or for macOS run \`scripts/release-mac.sh $tag\` on a Mac."
else
    echo "The draft of $tag is ready: $page"
    echo "Read it, then choose **Edit** and **Publish release**."
fi
