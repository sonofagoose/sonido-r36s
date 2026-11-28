#!/usr/bin/env bash
set -euo pipefail
ZIG="/home/moth/Projects/gameguy/.tools/zig/zig"
if [ ! -x "$ZIG" ]; then
  echo "error: zig not found at $ZIG" >&2
  exit 1
fi
args=()
for a in "$@"; do
  case "$a" in
    -Wl,--fix-cortex-a53-843419|--fix-cortex-a53-843419|-fuse-ld=*|-B*gcc-ld*)
      continue
      ;;
  esac
  args+=("$a")
done
exec "$ZIG" cc -target aarch64-linux-gnu.2.30 -mcpu=cortex_a35 "${args[@]}"
