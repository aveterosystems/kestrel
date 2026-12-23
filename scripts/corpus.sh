#!/bin/sh
# Fetches KiCad's source, for its demo and test projects. They stay outside this repository
# because their licences vary. About 1.5 GB.
set -eu
dir="${ECAD_CORPUS:-$HOME/.cache/ecad-corpus}"
[ -d "$dir/kicad" ] && { echo "Already in $dir/kicad"; exit; }
mkdir -p "$dir"
git clone --depth 1 --branch 10.0 https://gitlab.com/kicad/code/kicad.git "$dir/kicad"
