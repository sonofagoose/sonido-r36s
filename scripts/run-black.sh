#!/usr/bin/env bash
# Launch handy-bridge on the laptop and Handy on a connected R36S (Purple 164 or Black 134).
set -euo pipefail

ROOT="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
R36S="/home/moth/Projects/gameguy/probe/tools/r36s.sh"
BRIDGE="$ROOT/target/release/handy-bridge"

UNIT=""
if [[ "${1:-}" =~ ^[0-9]+$ ]]; then
  UNIT="$1"
  shift
else
  UNIT="$("$R36S" list | awk '{print $2; exit}')"
fi
[ -n "$UNIT" ] || { echo "no R36S unit connected" >&2; exit 1; }

if [ ! -x "$BRIDGE" ]; then
  cargo build --release -p handy-bridge --manifest-path "$ROOT/Cargo.toml"
fi

echo "==> Starting handy-bridge (auto-discover <-> unit $UNIT)..."
"$BRIDGE" "$@" &
BRIDGE_PID=$!
trap 'kill "$BRIDGE_PID" 2>/dev/null || true' EXIT
sleep 0.4

echo "==> Launching Handy on unit $UNIT. Press FN + Start on the console (or Ctrl-C here) to exit."
"$R36S" run "$UNIT" /roms/ports/Handy.sh
