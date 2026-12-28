#!/usr/bin/env bash
# The version of a nightly: that of the release it leads to, the day, and the number of the run: nightly-version.sh 57
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
next=${version%%-*}
# A release that is out is followed by the next one. An alpha is followed by the release itself.
[ "$next" != "$version" ] || next=${version%.*}.$((${version##*.} + 1))
echo "$next-nightly.$(date -u +%Y%m%d).$1"
