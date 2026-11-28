#!/usr/bin/env python3
"""Live 3.5mm TRRS mic / capture meter for R36S (RK817 codec)."""
import math
import os
import select
import signal
import struct
import subprocess
import sys
import time

DURATION = int(sys.argv[1]) if len(sys.argv) > 1 else 45
RATE = 48000
CHUNK_FRAMES = 2400  # 50 ms (~20 fps meter)
CHUNK_BYTES = CHUNK_FRAMES * 2 * 2  # 2ch * S16_LE


def set_mic(on: bool) -> None:
    subprocess.run(
        ["amixer", "-q", "cset", "numid=2", "1" if on else "0"],
        check=False,
    )


def get_playback_path() -> str:
    try:
        out = subprocess.check_output(
            ["amixer", "cget", "numid=1"], text=True, stderr=subprocess.DEVNULL
        )
        items = {}
        val = None
        for line in out.splitlines():
            line = line.strip()
            if line.startswith("; Item #"):
                rest = line[len("; Item #"):]
                idx, label = rest.split(" ", 1)
                items[idx] = label.strip("'")
            elif line.startswith(": values="):
                val = line.split("=", 1)[1].strip()
        return items.get(val, str(val))
    except Exception:
        return "?"


def db(val: float) -> float:
    return 20.0 * math.log10(max(val, 1e-9) / 32768.0)


def bar(db_val: float, width: int = 44) -> str:
    # Map -72 dBFS .. 0 dBFS to 0 .. width
    norm = max(0.0, min(1.0, (db_val + 72.0) / 72.0))
    fill = int(round(norm * width))
    return "#" * fill + "." * (width - fill)


def open_gamepad():
    try:
        import evdev
        for path in ("/dev/input/event2", "/dev/input/event3"):
            if os.path.exists(path):
                dev = evdev.InputDevice(path)
                if "Gamepad" in dev.name or "joypad" in dev.name.lower():
                    return dev
    except Exception:
        pass
    return None


def main() -> None:
    tty = None
    try:
        tty = open("/dev/tty1", "w", buffering=1)
    except Exception:
        tty = sys.stderr

    stop = False

    def handle_sig(_sig, _frame):
        nonlocal stop
        stop = True

    signal.signal(signal.SIGINT, handle_sig)
    signal.signal(signal.SIGTERM, handle_sig)

    set_mic(True)
    dev = open_gamepad()
    proc = subprocess.Popen(
        [
            "arecord",
            "-q",
            "-D",
            "hw:0,0",
            "-f",
            "S16_LE",
            "-r",
            str(RATE),
            "-c",
            "2",
            "-t",
            "raw",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    )

    t0 = time.monotonic()
    last_path_check = 0.0
    pb_path = get_playback_path()

    # Running stats
    max_rms = [-999.0, -999.0]
    min_rms = [0.0, 0.0]
    max_pk = [-999.0, -999.0]
    max_abs = [0, 0]
    frames_seen = 0
    history_r = []

    try:
        tty.write("\033[2J\033[?25l")
        while not stop:
            elapsed = time.monotonic() - t0
            if elapsed >= DURATION:
                break

            # Poll gamepad non-blocking
            if dev is not None:
                rlist, _, _ = select.select([dev.fd], [], [], 0)
                if rlist:
                    for ev in dev.read():
                        # EV_KEY = 1, value = 1 (press)
                        if ev.type == 1 and ev.value == 1:
                            # START (315) or SELECT (314) or BTN_SOUTH (304) quits
                            if ev.code in (315, 314, 304, 1):
                                stop = True
                                break
                            # Top/Left/Right face buttons reset peak hold
                            if ev.code in (305, 307, 308):
                                max_rms = [-999.0, -999.0]
                                min_rms = [0.0, 0.0]
                                max_pk = [-999.0, -999.0]
                                max_abs = [0, 0]
                if stop:
                    break

            raw = proc.stdout.read(CHUNK_BYTES)
            if not raw or len(raw) < CHUNK_BYTES:
                break
            frames_seen += 1

            samples = struct.unpack(f"<{CHUNK_FRAMES * 2}h", raw)
            cur_rms = [0.0, 0.0]
            cur_pk = [0.0, 0.0]
            cur_dc = [0.0, 0.0]
            for ch in (0, 1):
                s = samples[ch::2]
                mean = sum(s) / len(s)
                cur_dc[ch] = mean
                sq = 0.0
                pk = 0.0
                for x in s:
                    v = abs(x - mean)
                    sq += v * v
                    if v > pk:
                        pk = v
                rms = math.sqrt(sq / len(s))
                rdb = db(rms)
                pdb = db(pk)
                cur_rms[ch] = rdb
                cur_pk[ch] = pdb
                if rdb > max_rms[ch]:
                    max_rms[ch] = rdb
                if rdb < min_rms[ch]:
                    min_rms[ch] = rdb
                if pdb > max_pk[ch]:
                    max_pk[ch] = pdb
                m_abs = max(abs(min(s)), abs(max(s)))
                if m_abs > max_abs[ch]:
                    max_abs[ch] = m_abs

            if frames_seen % 5 == 0:
                history_r.append(round(cur_rms[1], 1))

            now = time.monotonic()
            if now - last_path_check > 1.0:
                pb_path = get_playback_path()
                last_path_check = now

            rem = max(0, int(DURATION - elapsed))
            verdict = "SIGNAL DETECTED!!" if (max_pk[1] > -35.0 or max_pk[0] > -35.0) else "listening... tap/talk/play into mic!"
            screen = (
                "\033[H"
                "================================================================\n"
                "   HANDY  -  3.5mm TRRS MIC / LINE-IN LIVE TEST  (Black 134)    \n"
                "================================================================\n"
                f"  Jack Playback Path: {pb_path:<8}   Time left: {rem:2d}s   \n"
                f"  Status: {verdict:<52}\n"
                "----------------------------------------------------------------\n"
                "\n"
                f"  LEFT   RMS: {cur_rms[0]:6.1f} dB   Peak: {cur_pk[0]:6.1f} dB   Max: {max_pk[0]:6.1f} dB\n"
                f"  [{bar(cur_rms[0])}]  DC:{cur_dc[0]:6.1f}   \n"
                "\n"
                f"  RIGHT  RMS: {cur_rms[1]:6.1f} dB   Peak: {cur_pk[1]:6.1f} dB   Max: {max_pk[1]:6.1f} dB\n"
                f"  [{bar(cur_rms[1])}]  DC:{cur_dc[1]:6.1f}   \n"
                "\n"
                "----------------------------------------------------------------\n"
                "  Scale: -72 dBFS (left)  ------------------>   0 dBFS (clip)   \n"
                "  Controls:                                                     \n"
                "    START / SELECT / B  = finish test                           \n"
                "    A / X / Y           = reset max peak hold                   \n"
                "================================================================\n"
            )
            tty.write(screen)
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=2)
        except Exception:
            proc.kill()
        set_mic(False)
        try:
            tty.write("\033[?25h\033[2J\033[H")
            if tty is not sys.stderr:
                tty.close()
        except Exception:
            pass

    print("=== MIC TEST SUMMARY ===")
    print(f"duration_s={time.monotonic() - t0:.1f} chunks={frames_seen} playback_path={pb_path}")
    print(f"LEFT:  rms_range=[{min_rms[0]:.1f}, {max_rms[0]:.1f}] dBFS  max_peak={max_pk[0]:.1f} dBFS  max_abs={max_abs[0]}")
    print(f"RIGHT: rms_range=[{min_rms[1]:.1f}, {max_rms[1]:.1f}] dBFS  max_peak={max_pk[1]:.1f} dBFS  max_abs={max_abs[1]}")
    print(f"RIGHT_RMS_TIMELINE (every 0.25s): {history_r}")


if __name__ == "__main__":
    main()
