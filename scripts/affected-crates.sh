#!/bin/sh
# Reads changed paths, one a line, and prints which crates cargo has to test for them: the ones they
# are in and all that build on those, as `-p` arguments. Prints `--workspace` if a path outside the
# crates changed, and nothing if only documents did.
set -eu
cd "$(dirname "$0")/.."

changed=$(sed -E 's,^(crates/[^/]+)/.*,\1,' | grep -vE '^(docs|design)/|^[^/]+\.md$|^LICENSE$' | sort -u) || exit 0
metadata=$(cargo metadata --no-deps --locked --format-version 1)

# Without a newline at the end, which would be two characters on Windows.
echo "$metadata" | jq -j --arg changed "$changed" '
    def with_dependents($crates):
        . as $names
        | [$crates[] | select(.name as $name | any($names[]; . == $name))
            // select(any(.needs[]; . as $need | any($names[]; . == $need))) | .name] as $more
        | if ($more | length) == length then . else $more | with_dependents($crates) end;

    ($changed | split("\n")) as $changed
    | [.packages[] | {
        name,
        folder: ("crates/" + (.manifest_path | split("[/\\\\]"; "")[-2])),
        needs: [.dependencies[] | select(.path) | .name]
    }] as $crates
    | if any($changed[]; startswith("crates/") | not) then "--workspace"
      else [$crates[] | select(.folder as $folder | any($changed[]; . == $folder)) | .name]
          | with_dependents($crates) | map("-p " + .) | join(" ")
      end'
