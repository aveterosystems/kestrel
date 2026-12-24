#!/bin/sh
# Fails if a Rust file under crates/ has more than 500 lines. AGENTS.md asks for a split at 400.
set -eu
cd "$(dirname "$0")/.."
limit=500

# Files still to be split, and tables of data. Take a file off when it is short enough.
allowed="
crates/kicad/src/board.rs
crates/kicad/src/schematic.rs
crates/kicad/src/tree.rs
crates/kicad/tests/boards.rs
crates/kicad/tests/schematics.rs
crates/model/src/board.rs
crates/nets/src/graph.rs
crates/render/src/geo.rs
crates/render/src/labels.rs
crates/render/src/render.rs
crates/render/src/scene.rs
crates/render/src/sheet/draw.rs
crates/render/src/three/frame.rs
crates/render/src/three/render.rs
crates/sim/src/heat.rs
crates/sim/src/power.rs
crates/sim/src/solve.rs
crates/sim/src/tree.rs
crates/step/src/face.rs
"

long=$(find crates -name '*.rs' -type f -exec awk -v limit="$limit" \
    'END { if (NR > limit) print FILENAME " has " NR " lines" }' {} \; | while read -r file rest; do
    echo "$allowed" | grep -qxF "$file" || echo "$file $rest"
done | sort)
[ -z "$long" ] && exit
echo "$long"
echo "Split these: no file may have more than $limit lines."
exit 1
