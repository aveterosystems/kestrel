#!/usr/bin/env bash
# Fails unless a tag may become a release: it leads up to or is the version in Cargo.toml, and is on a nightly from main
# that passed its checks there.
set -euo pipefail
cd "$(dirname "$0")/.."
tag=$1

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
coming=${version%%-*}
[[ $tag == "v$coming" || $tag == "v$coming"-* ]] || { echo "The tag is $tag, but main is on its way to $coming."; exit 1; }
git merge-base --is-ancestor HEAD origin/main || { echo "$tag is not on main."; exit 1; }
nightly=$(git tag --points-at HEAD 'nightly-v*' | sed -n 1p)
[ -n "$nightly" ] || { echo "$tag is not on a nightly, so nobody has used it. Tag the commit of one."; exit 1; }

# The Mac is left out: GitHub often has none free, and it is tested by hand before each pull request.
passed=$(gh api "repos/$GITHUB_REPOSITORY/commits/$(git rev-parse HEAD)/check-runs?filter=latest&per_page=100" \
    --jq '.check_runs[] | select(.conclusion == "success") | .name')
for check in lint "test (ubuntu-latest)" "test (windows-latest)"; do
    grep -qxF "$check" <<<"$passed" || { echo "'$check' has not passed on main for $tag. Run this again once it has."; exit 1; }
done
echo "$tag may be released. It was $nightly."
