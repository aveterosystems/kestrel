#!/bin/sh
# Fetches KiCad's source, for its demo and test projects, and its footprint generator, for the package sizes that its
# library was made from. They stay outside this repository because their licences vary. About 1.5 GB.
set -eu
dir="${ECAD_CORPUS:-$HOME/.cache/ecad-corpus}"
mkdir -p "$dir"
if [ ! -d "$dir/generator" ]; then
    # As it was when the library of KiCad 10.0.0 came out.
    git clone --shallow-since=2026-02-15 https://gitlab.com/kicad/libraries/kicad-footprint-generator.git "$dir/generator"
    git -C "$dir/generator" checkout -q b7e6f6c03a157ed88538e76522c4c7de7afbb707
fi
[ -d "$dir/kicad" ] && { echo "Already in $dir/kicad"; exit; }
git clone --depth 1 --branch 10.0 https://gitlab.com/kicad/code/kicad.git "$dir/kicad"
