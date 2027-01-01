#!/usr/bin/env bash
# Downloads the CC0 cricket models the batter is baked from, checks them
# against pinned hashes, bakes him into figures.bin, and models his gloves in
# gloves.bin. Both are committed, so this only needs running to change him. The
# man already in figures.bin is kept, and a batter already there is replaced.
#
# The models are cached in ~/lightglts/mint. Needs curl, shasum, Blender, and
# python3 with numpy.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="${LIGHTGLTS:-$HOME/lightglts}/mint"

MODELS=(
  "cricket-player-character 765a283927ced3edc0e025d4f113c472f43378a0f6d5f43c5df98fabb9d78459"
  "cricket-helmet ed79b38eb0de0b7f8702b1bc0fe2683959e1bc017451e72b267182d8dfdbded7"
  "cricket-pads 5153656f4c9280070dadf06e95cbb5da5fdb3b4fe59e726f2d3f970f44dd740a"
)

mkdir -p "$CACHE"
for model in "${MODELS[@]}"; do
  read -r name want <<<"$model"
  glb="$CACHE/$name.glb"
  if [[ ! -f "$glb" ]]; then
    curl -fsSL -o "$glb.part" "https://mint.gg/free-3d-models/download/$name"
    mv "$glb.part" "$glb"
  fi
  got="$(shasum -a 256 "$glb" | cut -d' ' -f1)"
  if [[ "$got" != "$want" ]]; then
    echo "error: $glb has sha256 $got, expected $want" >&2
    exit 1
  fi
done

blender -b --factory-startup --python-exit-code 1 -P "$ROOT/scripts/bake_batter.py" -- \
  "$ROOT/crates/art/assets/figures.bin" "$CACHE"
python3 "$ROOT/scripts/loosen_clothes.py" "$ROOT/crates/art/assets/figures.bin"
blender -b --factory-startup --python-exit-code 1 -P "$ROOT/scripts/bake_gloves.py" -- \
  "$ROOT/crates/art/src/gloves.bin"
