#!/usr/bin/env bash
# Builds the program for the system this runs on, and packs it into target/package.
# CARGO chooses another cargo, and VERSION another version than that in Cargo.toml. That of a nightly makes it a second
# app, with a name, an icon and settings of its own.
set -euo pipefail
cd "$(dirname "$0")/.."

name=$(sed -n 's/^const PRODUCT: &str = "\(.*\)";/\1/p' crates/app/src/main.rs)
version=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
icon=icon
if [[ $version == *-nightly.* ]]; then
    name="$name Nightly" icon=nightly
fi
ECAD_CHANGE=$(git log -1 --abbrev=8 --format="%h %s")
export ECAD_NAME=$name ECAD_VERSION=$version ECAD_ICON=$icon ECAD_CHANGE
# As in the names of files, which hold no space.
file=${name// /-}
command=$(tr '[:upper:]' '[:lower:]' <<<"$file")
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
    cp "packaging/macos/$icon.icns" "$app/Resources/icon.icns"
    licences "$app/Resources/licences"
    sed "s/@NAME@/$name/g; s/@FILE@/$file/g; s/@VERSION@/$version/g" packaging/macos/Info.plist >"$app/Info.plist"
    # shortcut: signed for nobody, so macOS warns about a downloaded copy. Upgrade with an Apple developer certificate.
    codesign --force --sign - "$out/$name/$name.app"
    ln -s /Applications "$out/$name/Applications"
    hdiutil create -quiet -volname "$name" -srcfolder "$out/$name" -format UDZO "$out/$file-macos-$(uname -m).dmg"
    ;;
Linux)
    # Laid out so that it can be unpacked over ~/.local or /usr/local.
    mkdir -p "$out/$name/bin" "$out/$name/share/applications" "$out/$name/share/icons/hicolor/scalable/apps"
    cp target/release/ecad-app "$out/$name/bin/$command"
    # What is for a debugger makes it five times as large. The names in a crash report stay.
    strip --strip-debug "$out/$name/bin/$command"
    sed "s/@NAME@/$name/g; s/@COMMAND@/$command/g" packaging/linux/app.desktop >"$out/$name/share/applications/$command.desktop"
    cp "design/logo/$icon.svg" "$out/$name/share/icons/hicolor/scalable/apps/$command.svg"
    licences "$out/$name/share/doc/$command"
    tar -czf "$out/$file-linux-$(uname -m).tar.gz" -C "$out" "$name"
    ;;
*)
    cp target/release/ecad-app.exe "$out/$name/$name.exe"
    licences "$out/$name/licences"
    powershell -Command "Compress-Archive -Path '$out/$name' -DestinationPath '$out/$file-windows-x86_64.zip'"
    ;;
esac
rm -r "${out:?}/${name:?}"
ls -lh "$out"
