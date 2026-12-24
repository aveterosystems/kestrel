#!/usr/bin/env bash
# Unpacks what package.sh made and starts the program in it, as after a download. Fails unless its window
# opens, the checks of its first board finish and frames are drawn.
set -euo pipefail
cd "$(dirname "$0")/.."

work=$(mktemp -d)
pid=
finish() {
    [ -z "$pid" ] || kill "$pid" 2>/dev/null || true
    [ -z "$pid" ] || wait "$pid" 2>/dev/null || true
    [ ! -d "$work/disk" ] || hdiutil detach -quiet -force "$work/disk" || true
    rm -rf "$work"
}
trap finish EXIT

case "$(uname -s)" in
Darwin)
    hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/disk" target/package/*.dmg
    codesign --verify --strict "$work"/disk/*.app
    program=("$work"/disk/*.app/Contents/MacOS/*)
    ;;
Linux)
    tar -xzf target/package/*.tar.gz -C "$work"
    program=("$work"/*/bin/*)
    ;;
*)
    powershell -Command "Expand-Archive -Path target/package/*.zip -DestinationPath '$(cygpath -w "$work")'"
    program=("$work"/*/*.exe)
    ;;
esac

ECAD_SETTINGS="$work/settings.json" "${program[0]}" --measure >"$work/said" 2>&1 &
pid=$!
for _ in $(seq 240); do
    # The app only says this after it has drawn for a while.
    if grep -q "between frames" "$work/said"; then
        head -3 "$work/said"
        echo "It starts."
        exit
    fi
    kill -0 "$pid" 2>/dev/null || break
    sleep 1
done
echo "It did not start, or drew nothing. What it said:"
cat "$work/said"
exit 1
