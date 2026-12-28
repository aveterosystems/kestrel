#!/usr/bin/env bash
# Finds the nightly that brought a merged pull request, and the version that it would be released as:
# release-choose.sh 190
# If it can't be released, it says why on the pull request. GH_REPO chooses another repository.
set -euo pipefail
cd "$(dirname "$0")/.."
number=$1
refuse() {
    echo "$1" >&2
    gh pr comment "$number" --body "No release was made. $1" >&2
    exit 1
}
again="Then take the label off and put it on again."

merged=$(gh pr view "$number" --json mergeCommit --jq '.mergeCommit.oid // ""')
[ -n "$merged" ] || refuse "This isn't merged. Merge it and try the nightly. $again"
git merge-base --is-ancestor "$merged" origin/main || refuse "This was merged into another branch than main."
# The first that has it. Not `head`, which ends the list early and with it the script.
nightly=$(git tag --contains "$merged" --sort=version:refname --list 'nightly-v*' | sed -n 1p)
[ -n "$nightly" ] || refuse "No nightly has this yet, so nobody has tried it. Wait for the next one and try it. $again"
commit=$(git rev-parse "$nightly^{commit}")

# The Mac is left out: GitHub often has none free, and it is tested by hand before each pull request.
passed=$(gh api "repos/$GH_REPO/commits/$commit/check-runs?filter=latest&per_page=100" \
    --jq '.check_runs[] | select(.conclusion == "success") | .name')
for check in lint "test (ubuntu-latest)" "test (windows-latest)"; do
    grep -qxF "$check" <<<"$passed" || refuse "The check \`$check\` hasn't passed on main for $nightly. If it is still running, wait for it. $again"
done

# An alpha takes the next number that is free. A version without one is released as it is.
version=$(git show "$commit:Cargo.toml" | sed -n 's/^version = "\(.*\)"/\1/p' | sed -n 1p)
while git rev-parse -q --verify "refs/tags/v$version" >/dev/null; do
    [[ $version == *-*.* ]] || refuse "$version is out already. Set the next version in Cargo.toml, in a pull request."
    version=${version%.*}.$((${version##*.} + 1))
done
echo "commit=$commit"
echo "version=$version"
echo "nightly=$nightly"
