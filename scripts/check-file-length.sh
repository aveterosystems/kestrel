#!/bin/sh
# Fails if a Rust file under crates/ has more than 500 lines. AGENTS.md asks for a split at 400.
set -eu
cd "$(dirname "$0")/.."
limit=500

# Files still to be split, and tables of data. Take a file off when it is short enough.
allowed="crates/spice/src/model/instance_params.rs"

long=$(find crates -name '*.rs' -type f -exec awk -v limit="$limit" \
    'END { if (NR > limit) print FILENAME " has " NR " lines" }' {} \; | while read -r file rest; do
    echo "$allowed" | grep -qxF "$file" || echo "$file $rest"
done | sort)
[ -z "$long" ] && exit
echo "$long"
echo "Split these: no file may have more than $limit lines."
exit 1
