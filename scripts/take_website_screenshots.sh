#!/usr/bin/env bash
# Takes the website's whole-window screenshots from the app itself, using only the Sample
# Gallery, with a throwaway home folder so no real albums, folders or photos can appear.
# Usage: scripts/take_website_screenshots.sh <output folder>
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$(mkdir -p "${1:?output folder}" && cd "$1" && pwd)"
PICCRAFT_RELEASE=1 cargo build --release --manifest-path "$ROOT/app/Cargo.toml"
DEMO="/Users/Shared/PicCraft-demo"
mkdir -p "$DEMO"
touch "$DEMO/.piccraft-demo"
# The app draws at 1.8 times, so these are 1240 points wide. Needs a screen at least 2232 wide.
for shot in library:2232x1350 tagging:2232x1350 viewer:2232x1350 filtered:2232x1350 \
            ratings-menu:2232x1296 sorted:2232x1296; do
  name="${shot%%:*}"
  HOME="$DEMO" PICCRAFT_SHOT="$name" PICCRAFT_SHOT_SIZE="${shot##*:}" \
    "$ROOT/app/target/release/piccraft" --screenshot "$OUT/$name.png"
  echo "took $name"
done
