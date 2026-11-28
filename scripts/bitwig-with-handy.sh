#!/usr/bin/env bash
# Launch Bitwig Studio with Handy's virtual MIDI bridge (`handy-bridge`) managed
# automatically: starts silently before Bitwig boots and stops cleanly when Bitwig exits.
set -euo pipefail

HANDY_ROOT="/home/moth/Projects/handy"
BRIDGE_BIN="$HANDY_ROOT/target/release/handy-bridge"
BRIDGE_LOG="${XDG_STATE_HOME:-$HOME/.local/state}/handy-bridge.log"
REAL_BITWIG="/usr/bin/bitwig-studio"

mkdir -p "$(dirname "$BRIDGE_LOG")"

# Build handy-bridge on first launch if missing
if [ ! -x "$BRIDGE_BIN" ] && command -v cargo >/dev/null 2>&1; then
  (cd "$HANDY_ROOT" && cargo build --release -p handy-bridge) >>"$BRIDGE_LOG" 2>&1 || true
fi

BRIDGE_PID=""
cleanup() {
  if [ -n "$BRIDGE_PID" ] && kill -0 "$BRIDGE_PID" 2>/dev/null; then
    kill -TERM "$BRIDGE_PID" 2>/dev/null || true
    for _ in 1 2 3 4 5; do
      kill -0 "$BRIDGE_PID" 2>/dev/null || break
      sleep 0.1
    done
    kill -KILL "$BRIDGE_PID" 2>/dev/null || true
  fi
}
trap cleanup EXIT INT TERM HUP

if [ -x "$BRIDGE_BIN" ] && ! pgrep -x handy-bridge >/dev/null 2>&1; then
  "$BRIDGE_BIN" >>"$BRIDGE_LOG" 2>&1 &
  BRIDGE_PID=$!
  # Brief pause so PipeWire registers "Handy: MIDI" before Bitwig scans MIDI ports
  sleep 0.35
fi

"$REAL_BITWIG" "$@"
