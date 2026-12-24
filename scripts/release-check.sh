#!/usr/bin/env bash
# Fails unless a tag may become a release: it names the version in Cargo.toml, is on main, and passed its checks there.
set -euo pipefail
cd "$(dirname "$0")/.."
tag=$1

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
[ "$tag" = "v$version" ] || { echo "The tag is $tag, but Cargo.toml says $version."; exit 1; }
git merge-base --is-ancestor HEAD origin/main || { echo "$tag is not on main."; exit 1; }

# The Mac is left out: GitHub often has none free, and it is tested by hand before each pull request.
passed=$(gh api "repos/$GITHUB_REPOSITORY/commits/$(git rev-parse HEAD)/check-runs?filter=latest&per_page=100" \
    --jq '.check_runs[] | select(.conclusion == "success") | .name')
for check in lint "test (ubuntu-latest)" "test (windows-latest)"; do
    grep -qxF "$check" <<<"$passed" || { echo "'$check' has not passed on main for $tag. Run this again once it has."; exit 1; }
done
echo "$tag may be released."
