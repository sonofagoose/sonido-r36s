# Handy

**Pocket Sonido Synth & Bitwig Studio Companion** for the **R36S-V12 (Black unit `134`)**, built in Rust with the **Sonido Night** vector-arcade aesthetic.

## Two Worlds, One Handheld (`SELECT` or `START` Drawer)

### 1. Pocket Sonido Synth (Default Boot Mode — 100% Standalone!)
Runs **zero-latency 48 kHz stereo synthesis + full Sonido FX Rigs** directly out of Black's 3.5 mm jack (or built-in speaker with automatic 180 Hz RK817 speaker shaping):
- **5 upgraded `sonido-synth` engines (`MultiSynth<8>` — 12 factory patches):**
  - `ANALOG` (Polyphonic dual-osc + sub + SVF + unison + dual LFO: Juno Warm, Acid Squelch, Supersaw, Sub Velvet)
  - `FM-4OP` (4-op DX FM with dynamic modulation-index ADSR: DX Glass EP, Iron Bell, FM Pluck Bass)
  - `MODAL` (Struck & bowed physical resonator: Vibraphone, Crystal Bowl, Kalimba)
  - `WAVETABLE` (Morphing vowel/glass/organ/PWM wavetable: Vocal Morph)
  - `PLUCK` (Karplus-Strong physical string: Silk Harp)
- **Full Sonido Multi-FX Rigs (`sonido-patch::PatchPlayer` + `sonido-rigs`):**
  - All 6 factory rigs (*Shimmer Cathedral*, *Fuzz Lab*, *Space Echo*, *Harmonic Sculptor*, *Amp Stack*, *Granular Drift*) + Dry + auto-loaded custom `.json` patches from `/roms/ports/handy/patches/` or `~/.local/share/sonido/patches/`.
- **Euclidean Arpeggiator + Chord Hold:**
  - `L2` toggles Arp (`Up`, `Down`, `Up-Down`, `Random`, `Chord Pulse`, `Euclidean K/N`); `R2` latches chords hands-free so both thumbs can sculpt synth timbre and morph FX A↔B live!
- **Built for R36S's exact buttons (no `L3/R3` required!):**
  - **Hold `FN`** at any time for the live on-screen **Button Guide** overlay.
  - **`START`** opens the **Mode Picker Drawer** (`PLAY | SYNTH | FX RIG | ARP | BITWIG`).
  - **`SELECT`** cycles smoothly across `PLAY → SYNTH → FX RIG → ARP → BITWIG`.

### 2. Bitwig Studio Dual-XY MIDI Companion
- **Auto-starts & stops with Bitwig Studio:** `~/.local/bin/bitwig-studio` and `~/.local/share/applications/com.bitwig.BitwigStudio.desktop` launch `handy-bridge` silently before Bitwig boots and terminate it automatically when Bitwig quits.
- **Bitwig API 19 Controller Script** (`bitwig/Handy.control.js`) auto-discovers `"Handy: MIDI"` via PipeWire, maps dual XY sticks (`NUDGE` / `PAD` / 8 s Gesture Looper) to Cursor Device Remote Controls 1–8, and streams live Track/Device/Parameter names back to Black's screen.

## Quick Commands

```bash
# Try Pocket Sonido live on your laptop right now (with PipeWire audio + keyboard!)
cargo run --release -p handy-device -- --windowed

# Run full workspace tests (includes offline render of all 6 Sonido factory rigs)
cargo test --workspace

# Cross-compile for Black (aarch64, zero ARM sysroot)
cargo build --release --target aarch64-unknown-linux-gnu -p handy-device

# Deploy to Black (unit 134 ONLY — when Black is plugged in)
./scripts/deploy.sh 134
```

### Laptop Preview Keyboard Map (`--windowed`)
- **D-Pad (Chords 1–4 / Menu):** `H / J / U / K`
- **Face Pads (`Y / B / X / A`):** `F / Space / G / Left Shift`
- **Shoulders (`L1 / R1 / L2 / R2`):** `Q / E / Z / R`
- **Left Stick / Right Stick:** `WASD` / `Arrow Keys`
- **`SELECT` / `START` / Hold `FN` Guide:** `Tab` / `Enter` / `Left Ctrl`
