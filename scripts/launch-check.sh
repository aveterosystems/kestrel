#!/usr/bin/env bash
# Unpacks what package.sh made and starts the program in it, as after a download. Fails unless its window
# opens, the checks of its first board finish and frames are drawn. Then it installs the package over a copy of itself,
# as a nightly does to update, and that has to start as well.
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

starts() {
    ECAD_SETTINGS="$work/settings.json" "$1" --measure >"$work/said" 2>&1 &
    pid=$!
    for _ in $(seq 240); do
        # The app only says this after it has drawn for a while.
        if grep -q "between frames" "$work/said"; then
            head -3 "$work/said"
            kill "$pid" 2>/dev/null || true
            wait "$pid" 2>/dev/null || true
            pid=
            return
        fi
        kill -0 "$pid" 2>/dev/null || break
        sleep 1
    done
    echo "It did not start, or drew nothing. What it said:"
    cat "$work/said"
    exit 1
}

starts "${program[0]}"
echo "It starts."

package=(target/package/*)
cp "${program[0]}" "$work/packed"
mkdir "$work/installed"
if [ "$(uname -s)" = Darwin ]; then
    ditto "$work"/disk/*.app "$work/installed/It.app"
    # An image that is open already can't be opened in another place.
    hdiutil detach -quiet -force "$work/disk"
    installed=("$work"/installed/It.app/Contents/MacOS/*)
    # Shows afterwards whether the app was replaced.
    old="$work/installed/It.app/Contents/old"
    touch "$old"
else
    installed=("$work/installed/$(basename "${program[0]}")")
    cp "${program[0]}" "${installed[0]}"
    printf old >>"${installed[0]}"
fi
"${installed[0]}" --update-from "${package[0]}"
if [ -e "${old:-}" ] || ! cmp "$work/packed" "${installed[0]}"; then
    echo "The update did not replace the program."
    exit 1
fi
starts "${installed[0]}"
echo "It updates itself."
