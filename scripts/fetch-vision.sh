#!/usr/bin/env bash
# Downloads what finds the player in the camera's picture into
# crates/client/vision, checked against pinned hashes: MediaPipe's web runtime
# and its smallest pose model, both Apache 2.0. The game serves them itself.
#
# Needs curl, tar and shasum.

set -euo pipefail

OUT="$(cd "$(dirname "$0")/.." && pwd)/crates/client/vision"
RUNTIME="https://registry.npmjs.org/@mediapipe/tasks-vision/-/tasks-vision-1.5.0.tgz"
MODEL="https://storage.googleapis.com/mediapipe-models/pose_landmarker/pose_landmarker_lite/float16/1/pose_landmarker_lite.task"
HASHES="59929e1d1ee95287735ddd833b19cf4ac46d29bc7afddbbf6753c459690d574a  pose_landmarker_lite.task
841243fae6e875aabc14ee1578edb8ca3eb718aaa2914685dedb9ad198a5e43e  vision_bundle.mjs
359a23ccd39f2f4184bc5938d5788c859eff7f0760c36dc29b5facc3522210c8  vision_wasm_module_internal.js
9551169cf8ba633aef26ce709ec4fc9084540b119706440f66ce8f967418cf1a  vision_wasm_module_internal.wasm"

if [[ -d "$OUT" ]] && (cd "$OUT" && shasum -a 256 -c --status <<<"$HASHES" 2>/dev/null); then
  exit 0
fi
NEW="$(mktemp -d)"
trap 'rm -rf "$NEW"' EXIT
curl -fsSL "$RUNTIME" | tar xz -C "$NEW" --strip-components 1 \
  package/LICENSE package/vision_bundle.mjs \
  package/wasm/vision_wasm_module_internal.js package/wasm/vision_wasm_module_internal.wasm
mv "$NEW"/wasm/* "$NEW" && rmdir "$NEW/wasm"
curl -fsSL -o "$NEW/pose_landmarker_lite.task" "$MODEL"
(cd "$NEW" && shasum -a 256 -c --quiet <<<"$HASHES")
mkdir -p "$OUT"
cp "$NEW"/* "$OUT"
