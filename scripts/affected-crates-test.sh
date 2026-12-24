#!/bin/sh
# Checks affected-crates.sh against changes whose answer is known.
set -eu
cd "$(dirname "$0")"

# The answer may be a shell pattern, as crates that build on others come and go.
expect() {
    got=$(printf '%s\n' $1 | ./affected-crates.sh)
    case $got in
    $2) return ;;
    esac
    echo "For $1 it said '$got' instead of '$2'."
    exit 1
}

expect "README.md docs/PLAN.md design/mockup/app.js" ""
expect "README.md crates/app/src/main.rs" "-p ecad-app"
# The crate itself, one that builds on it, and one that builds on that.
expect "crates/connect/src/lib.rs" "*-p ecad-connect*"
expect "crates/connect/src/lib.rs" "*-p ecad-check*"
expect "crates/connect/src/lib.rs" "*-p ecad-update*"
expect "crates/app/src/main.rs Cargo.lock" "--workspace"
expect "vendor/gpui/src/app.rs" "--workspace"
