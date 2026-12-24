#!/usr/bin/env bash
# Prints the licence of every crate the program is built from on this system, which each copy of it has to come with.
set -euo pipefail
cd "$(dirname "$0")/.."

system=$(rustc -vV | tr -d '\r' | sed -n 's/^host: //p')
echo "Kestrel is built with the work of others, listed here with their licences."
"${CARGO:-cargo}" metadata --locked --format-version 1 --filter-platform "$system" | jq -r '
    .packages[] | select(.name | startswith("ecad-") | not) | [
        "\(.name) \(.version), \(.license // "see below")\(if .authors == [] then "" else ", by \(.authors | join(", "))" end)\(if .repository then ", \(.repository)" else "" end)",
        (.manifest_path | gsub("\\\\"; "/") | rtrimstr("/Cargo.toml"))
    ] | @tsv' | tr -d '\r' | while IFS=$'\t' read -r crate folder; do
    printf '\n%s\n%s\n' "================================================================================" "$crate"
    find "$folder" -maxdepth 1 -type f \( -iname 'licen[cs]e*' -o -iname 'unlicen[cs]e*' -o -iname 'copying*' -o -iname 'notice*' \) | sort | while read -r file; do
        # Where a crate may be used under either, MIT is the shorter one.
        case $(basename "$file") in
        *APACHE* | *Apache*) [ ! -e "$folder/LICENSE-MIT" ] || continue ;;
        esac
        printf '\n'
        cat "$file"
    done
done
