#!/usr/bin/env bash
# Cross-compile handy-device for R36S (Purple 164 or Black 134) and deploy to /roms/ports/.
set -euo pipefail

ROOT="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
R36S="/home/moth/Projects/gameguy/probe/tools/r36s.sh"

UNIT="${1:-}"
if [ -z "$UNIT" ]; then
  UNIT="$("$R36S" list | awk '{print $2; exit}')"
fi
if [ -z "$UNIT" ]; then
  echo "no R36S unit connected (pass unit number like 164 or 134, or connect one console)" >&2
  exit 1
fi

cd "$ROOT"
echo "==> Building handy-device (aarch64-unknown-linux-gnu, release)..."
cargo build --release --target aarch64-unknown-linux-gnu -p handy-device

echo "==> Building handy-bridge (host, release)..."
cargo build --release -p handy-bridge

echo "==> Deploying to R36S unit $UNIT..."
"$R36S" ssh "$UNIT" 'mkdir -p /roms/ports/handy'
"$R36S" push "$UNIT" "$ROOT/target/aarch64-unknown-linux-gnu/release/handy-device" /roms/ports/handy/handy-device
"$R36S" push "$UNIT" "$ROOT/port/Handy.sh" /roms/ports/Handy.sh
"$R36S" ssh "$UNIT" 'chmod +x /roms/ports/handy/handy-device /roms/ports/Handy.sh'

echo "==> Deployed cleanly to unit $UNIT: /roms/ports/Handy.sh"
