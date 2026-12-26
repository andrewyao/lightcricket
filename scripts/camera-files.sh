#!/usr/bin/env bash
# Trunk runs this after each build. With LIGHTCRICKET_CAMERA set it adds what
# finds the player in a webcam's picture; otherwise the build has none of it.

set -euo pipefail

[[ -n "${LIGHTCRICKET_CAMERA:-}" ]] || exit 0
HERE="$(cd "$(dirname "$0")" && pwd)"
"$HERE/fetch-vision.sh"
cp -R "$HERE"/../crates/client/{watch.mjs,watch-worker.mjs,watch-place.mjs,watch-draw.mjs,vision} "$TRUNK_STAGING_DIR"
