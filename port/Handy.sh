#!/bin/bash
# Handy launcher for ArkOS4Clone / PortMaster Ports menu (Purple 164 & Black 134 R36S).
# Pins dw-mci storage IRQs to core 3, grants RT audio priority, auto-detects the laptop
# USB-Ethernet peer (10.36.<unit>.2), and runs handy-device on cores 0-2.
set -u
HERE="$(dirname "$(readlink -f "$0")")"
BIN="$HERE/handy/handy-device"
LOG="$HERE/handy/handy-last.log"

if [ ! -x "$BIN" ]; then
  echo "handy-device binary missing at $BIN" | tee "$LOG"
  sleep 3
  exit 1
fi

# Pin storage interrupts away from cores 0-2 if we have sudo
DW_IRQS=$(awk '/dw-mci/{gsub(":","",$1); print $1}' /proc/interrupts 2>/dev/null || true)
restore_irqs() {
  for q in $DW_IRQS; do
    echo 0-3 | sudo tee "/proc/irq/$q/smp_affinity_list" >/dev/null 2>&1 || true
  done
}
trap restore_irqs EXIT
for q in $DW_IRQS; do
  echo 3 | sudo tee "/proc/irq/$q/smp_affinity_list" >/dev/null 2>&1 || true
done

# Auto-detect laptop peer IP from our own USB gadget IP (10.36.<unit>.1 -> 10.36.<unit>.2)
PEER_ARGS=()
if [[ " $* " != *" --peer "* ]]; then
  DEV_IP=$(ip -4 -o addr show 2>/dev/null | awk '{print $4}' | grep -Eo '^10\.36\.[0-9]+\.1' | head -n1 || true)
  if [ -n "$DEV_IP" ]; then
    PEER_ARGS=(--peer "${DEV_IP%.1}.2:36134")
  fi
fi

# Allow SCHED_FIFO RT audio thread (prio 30) on cores 0-2
sudo -n prlimit --pid $$ --rtprio=40:40 >/dev/null 2>&1 || true

export SDL_VIDEODRIVER=kmsdrm
exec taskset -c 0-2 "$BIN" --fullscreen "${PEER_ARGS[@]}" "$@" 2>&1 | tee "$LOG"
