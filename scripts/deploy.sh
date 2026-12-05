#!/usr/bin/env bash
# Cross-compile handy-device for R36S (Purple 164 or Black 134) and deploy to /roms/ports/.
set -euo pipefail

ROOT="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
R36S="${R36S_CRADLE:-$ROOT/../r36s-cradle}/tools/cradle-host"
[ -x "$R36S" ] || R36S="/home/moth/Projects/gameguy/probe/tools/r36s.sh"

UNIT="${1:-}"
if [ -z "$UNIT" ]; then
  UNITS="$("$R36S" list 2>/dev/null | awk '{print $2}')"
  if grep -qx "134" <<<"$UNITS"; then
    UNIT="134"
  else
    UNIT="$(head -n1 <<<"$UNITS")"
  fi
fi
if [ -z "$UNIT" ]; then
  echo "no R36S unit connected (pass unit number like 134 or 164, or connect one console)" >&2
  exit 1
fi

cd "$ROOT"
echo "==> Building handy-device (aarch64-unknown-linux-gnu, release)..."
cargo build --release --target aarch64-unknown-linux-gnu -p handy-device

echo "==> Building handy-bridge (host, release)..."
cargo build --release -p handy-bridge

echo "==> Deploying to R36S unit $UNIT via $(basename "$R36S")..."
"$R36S" ssh "$UNIT" 'mkdir -p /roms/ports/handy'
"$R36S" push "$UNIT" "$ROOT/target/aarch64-unknown-linux-gnu/release/handy-device" /roms/ports/handy/handy-device
if "$R36S" ssh "$UNIT" '[ -d /opt/cradle/apps ]' 2>/dev/null; then
  "$R36S" push "$UNIT" "$ROOT/port/Handy.sh" /tmp/Handy.sh
  "$R36S" ssh "$UNIT" 'sudo install -m 755 /tmp/Handy.sh /opt/cradle/apps/Handy.sh && rm -f /tmp/Handy.sh && chmod +x /roms/ports/handy/handy-device'
  echo "==> Deployed cleanly to unit $UNIT: /opt/cradle/apps/Handy.sh (Cradle)"
else
  "$R36S" push "$UNIT" "$ROOT/port/Handy.sh" /roms/ports/Handy.sh
  "$R36S" ssh "$UNIT" 'chmod +x /roms/ports/handy/handy-device /roms/ports/Handy.sh'
  echo "==> Deployed cleanly to unit $UNIT: /roms/ports/Handy.sh"
fi
