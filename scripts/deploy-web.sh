#!/usr/bin/env bash
# Builds the client into the andrewyao.app site repo's public/cricket, with
# the iPhone app's support and privacy page at public/cricket/app. The site
# serves public/ as static files once its repo is pushed; there is no server
# part. This does NOT commit or push there: review the diff in the site repo
# and do that yourself (or run its scripts/deploy-all.sh cricket).
#
# Needs trunk and the wasm32-unknown-unknown target.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SITE_DIR="${ANDREWYAO_APP_DIR:-$ROOT/../andrewyao-app}"
CRICKET="$SITE_DIR/public/cricket"

if [[ ! -f "$SITE_DIR/wrangler.toml" ]]; then
  echo "error: no wrangler.toml in $SITE_DIR" >&2
  echo "       set ANDREWYAO_APP_DIR to the andrewyao.app checkout if it's elsewhere" >&2
  exit 1
fi
command -v trunk >/dev/null 2>&1 || { echo "error: trunk not found" >&2; exit 1; }

# Built aside and swapped in, so a failed build leaves the old client in place.
DIST="$(mktemp -d)"
trap 'rm -rf "$DIST"' EXIT
echo "==> Building the client"
(cd "$ROOT/crates/client" && trunk build --release --public-url /cricket/ --dist "$DIST")

echo "==> Copying the client into $CRICKET"
rm -rf "$CRICKET"
cp -R "$DIST" "$CRICKET"
cp -R "$ROOT/ios/site" "$CRICKET/app"

echo "==> The phone-bat relay deploys apart from the site: just relay"
echo "==> Done. Review the diff in $SITE_DIR and commit/push there yourself:"
echo "    cd $SITE_DIR && git status"
