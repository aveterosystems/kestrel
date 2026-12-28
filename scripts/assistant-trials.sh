#!/bin/sh
# Has the assistant make a board from each brief in crates/app/src/assistant/trial/briefs, and scores what comes out:
#   scripts/assistant-trials.sh <a new folder> [how many of each brief, 2 if left out] [only these briefs...]
# It runs on the Claude account of whoever starts it, at about $3 and 6 minutes a board. Needs a Mac with KiCad.
# To compare two versions, run it on each and then:
#   TRY_SCORED=<folder>,<folder> cargo test --release -p ecad-app trial::score::boards -- --ignored --nocapture
set -eu
out=$1
runs=${2:-2}
[ $# -gt 2 ] && shift 2 || set --
[ -e "$out" ] && { echo "$out is there already."; exit 1; }
cd "$(dirname "$0")/../crates/app"
briefs=src/assistant/trial/briefs
[ $# -gt 0 ] || set -- $(cd "$briefs" && ls *.txt | sed 's/\.txt$//')
mkdir -p "$out"
out=$(cd "$out" && pwd)
# A copy, so that the checkout can go on changing.
cp "$(cargo test --release -p ecad-app --no-run --message-format=json | sed -n 's/.*"executable":"\([^"]*ecad_app[^"]*\)".*/\1/p' | tail -1)" "$out/trial"

one() {
    run="$out/$1-$2"
    mkdir -p "$run/documents" "$run/session"
    cp "$briefs/$1.txt" "$run/brief.txt"
    # What is known of a good answer isn't for the assistant.
    sed '/^===$/,$d' "$briefs/$1.txt" >"$run/said.txt"
    TRY_BRIEF="$run/said.txt" TRY_FOLDER="$run/board" TRY_DOCUMENTS="$run/documents" TRY_SESSION="$run/session" \
        "$out/trial" a_board_from_a_brief --ignored --nocapture >"$run/log.txt" 2>&1 || echo "$1-$2 failed, see $run/log.txt"
}

started=0
for number in $(seq "$runs"); do
    for brief in "$@"; do
        one "$brief" "$number" &
        started=$((started + 1))
        # Three side by side: more slow each other down, and use up the account's limit at once.
        [ $((started % 3)) -eq 0 ] && wait
    done
done
wait
TRY_SCORED="$out" "$out/trial" trial::score::boards --ignored --nocapture | tee "$out/scores.txt"
