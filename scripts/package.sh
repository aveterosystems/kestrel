#!/usr/bin/env bash
# Builds the program for the system this runs on, and packs it into target/package.
# CARGO chooses another cargo.
set -euo pipefail
cd "$(dirname "$0")/.."

name=$(sed -n 's/^const NAME: &str = "\(.*\)";/\1/p' crates/app/src/main.rs)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
out=target/package
rm -rf ./target/package
mkdir -p "$out/$name"

# Without it, the program holds the folders of whoever built it.
export RUSTFLAGS="--remap-path-prefix=$PWD=/kestrel --remap-path-prefix=$HOME=/home"
# A new Windows does not have Microsoft's C library, so the program brings its own.
[ "${OS:-}" != Windows_NT ] || RUSTFLAGS+=" -C target-feature=+crt-static"
"${CARGO:-cargo}" build --release --locked -p ecad-app

# Puts all licences in the folder it is given.
licences() {
    mkdir -p "$1"
    cp LICENSE crates/{app,text}/fonts/*-OFL.txt "$1"
    cp crates/app/example/LICENSE "$1/RoyalBlue54L-Feather-CERN-OHL-P.txt"
    scripts/third-party-licences.sh >"$1/THIRD-PARTY.txt"
}

case "$(uname -s)" in
Darwin)
    app="$out/$name/$name.app/Contents"
    mkdir -p "$app/MacOS" "$app/Resources"
    cp target/release/ecad-app "$app/MacOS/$name"
    # Its notes for a debugger name the folders of whoever built it, and point at files only they have.
    strip -S "$app/MacOS/$name"
    cp packaging/macos/icon.icns "$app/Resources/"
    licences "$app/Resources/licences"
    sed "s/@NAME@/$name/g; s/@VERSION@/$version/g" packaging/macos/Info.plist >"$app/Info.plist"
    # shortcut: signed for nobody, so macOS warns about a downloaded copy. Upgrade with an Apple developer certificate.
    codesign --force --sign - "$out/$name/$name.app"
    ln -s /Applications "$out/$name/Applications"
    hdiutil create -quiet -volname "$name" -srcfolder "$out/$name" -format UDZO "$out/$name-macos-$(uname -m).dmg"
    ;;
Linux)
    # Laid out so that it can be unpacked over ~/.local or /usr/local.
    mkdir -p "$out/$name/bin" "$out/$name/share/applications" "$out/$name/share/icons/hicolor/scalable/apps"
    cp target/release/ecad-app "$out/$name/bin/kestrel"
    # What is for a debugger makes it five times as large. The names in a crash report stay.
    strip --strip-debug "$out/$name/bin/kestrel"
    cp packaging/linux/kestrel.desktop "$out/$name/share/applications/"
    cp design/logo/icon.svg "$out/$name/share/icons/hicolor/scalable/apps/kestrel.svg"
    licences "$out/$name/share/doc/kestrel"
    tar -czf "$out/$name-linux-$(uname -m).tar.gz" -C "$out" "$name"
    ;;
*)
    cp target/release/ecad-app.exe "$out/$name/$name.exe"
    licences "$out/$name/licences"
    powershell -Command "Compress-Archive -Path '$out/$name' -DestinationPath '$out/$name-windows-x86_64.zip'"
    ;;
esac
rm -r "${out:?}/${name:?}"
ls -lh "$out"
