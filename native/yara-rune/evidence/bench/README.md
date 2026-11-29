# Native Rune client vs Electron/Vue YARA: performance (issue #5)

Date: 2026-11-28. **Result: every target is met with a wide margin on Linux. Windows was not measured.**

## Results against the targets

Medians of 5 runs each. Electron and native runs alternated which went first. "Frontend" leaves out the daemon. "Whole app" includes it.

| Target (issue #5) | Electron / Vue | Native Rune | Change | Met |
|---|---|---|---|---|
| **Memory, frontend, 60% lower.** PSS (shared pages split between processes, so nothing is counted twice), idle | 308.9 MiB, 10 processes | 49.3 MiB, 1 process | **−84%** | Yes |
| Same, after loading history | 326.4 MiB | 67.7 MiB | **−79%** | Yes |
| **Startup, 50% faster.** Launch to usable chat, whole app (daemon start included) | 0.672 s | 0.078 s | **−88%** | Yes |
| Same, frontend only (after the daemon answers) | 0.307 s | 0.054 s | **−82%** | Yes |
| **Distribution, 50% smaller.** Frontend, unpacked | 435.3 MB | 42.5 MB | **−90%** | Yes |
| Same, xz-compressed | 105.8 MB | 12.6 MB | **−88%** | Yes |
| **60 FPS on declared hardware.** 3 s of scrolling a 2,000-message conversation | 0 of 905 frames missed vsync (interval p99 16.8 ms) | 0 of 784 frames over the 16.7 ms budget (frame CPU p50 1.7 ms, p99 8.6 ms, max 11.7 ms) | | Yes, both |

**Other measurements:**

| Measurement | Electron / Vue | Native Rune | Change |
|---|---|---|---|
| Whole app memory, idle (frontend + daemon PSS) | 385.8 MiB | 117.7 MiB | −70% |
| CPU, idle | 0.7% | 0.2% | −71% |
| CPU time for the same 3 s scroll | 0.97 s (120 messages loaded) | 0.70 s (180 messages loaded) | −28%, with more work done |
| Opening the 2,000-message conversation (click to newest page shown) | 30 ms | 33 ms | Same: the daemon's answer dominates |
| Daemon PSS (same binary) | 76.9 MiB | 68.4 MiB | Not a frontend difference |

**Spread across runs:**

| Measurement | Electron | Native |
|---|---|---|
| Idle PSS | 297–309 MiB | 49.1–49.5 MiB |
| Usable | 0.665–0.808 s | 0.071–0.106 s |

The per-run values are in `raw.json`, and the medians and percentiles in `summary.json`.

## How it was measured

- **Machine:**
  - Intel Core Ultra 7 165H (22 threads), 30 GiB RAM.
  - Ubuntu 26.04.1, kernel 7.0.0-44, GNOME on Wayland, a 1920×1080 display.
  - Rune renders on the Intel Arc iGPU, which is also the compositor's GPU.
  - The two side-by-side windows from earlier were open but idle during the runs.
- **Builds:**
  - **Electron:** the packaged YARA in `dist/linux-unpacked`, Electron 44.4.5 / Chromium 152. It is **v1.0.0-beta.2**, the build on this machine; the source is now at beta.4.
  - **Native:** `cargo build --release` at YARA `fd64d1e` plus this work, Rust 1.99.1, Rune `c8424ac7`.
  - **Native interaction runs** (opening and scrolling) use the same build plus Rune's `tooling` feature (`--features bench`), which adds its window script and frame trace.
- **Backend:** the same `reticulumd` bundled with that Electron build (sha256 `3a5ec2b5bf1c3a74…`), on the same disposable profile. Each run started the daemon fresh.
- **Data:** `bench/seed.sh` builds the profile: one conversation of 2,000 delivered messages, two thirds incoming, with a second disposable peer over loopback TCP.
- **Workload:** `bench/bench.py`, standard-library Python. Each run does the following.
  1. **Start:**
     - Electron is launched as installed. Its launcher starts the daemon.
     - Native: the daemon is started with the launcher's exact arguments, then the native client once the daemon answers.
  2. **Usable chat:** the conversation list and the identity name are on screen.
     - Electron is checked through the DevTools protocol (DOM text).
     - Native prints a marker when both have arrived (`YARA_BENCH=1`).
  3. **Idle:** 2 s to settle, then 10 s measured. Report PSS/RSS from `/proc/*/smaps_rollup` and CPU from `/proc/*/stat`, summed over the frontend's process tree with `reticulumd` left out.
  4. **Open:** open the big conversation and time until its newest page shows.
     - Electron is clicked through the DevTools protocol.
     - Native gets a real click from Rune's window script.
  5. **Scroll:** 3 s of scrolling up, one 120-point step every 33 ms. Loaded memory is read after it.
     - Electron sets `scrollTop` in the page.
     - Native receives real wheel events from the window script.

## Reading the frame numbers

- **Electron:** the figure is `requestAnimationFrame` intervals. That loop asks for a frame every vsync, so a steady 16.7 ms means no missed frames.
- **Native:** Rune draws only when something changes, so its intervals follow the input. That is one frame per wheel step, about every 33 ms; its p50 interval of 28 ms is input pacing, not lateness.
  - The comparable figure is per-frame CPU time against the 16.7 ms budget. Not one of 784 frames went over it.
  - Five gaps of 50–88 ms happened while pages were loading. No frame was being drawn then, and Rune records present times only on macOS, so whether the display skipped anything there is not measured.

## Not covered

- **Platforms:**
  - **Windows:** not measured. The issue asks for Windows and Linux first.
  - **Raspberry Pi and macOS:** not measured. There is no native build for them yet.
- **Electron version:** the build compared is beta.2. A beta.4 Electron build would need `npm ci` and `npm run dist`.
- **Package format:** sizes are compared as folders and archives, not as installer packages. There is no native `.deb` or AppImage yet. The Electron beta.2 `.deb`, whole app, is 136.1 MB.
- **Frame-time methods differ:** Electron is measured by vsync-paced `requestAnimationFrame` intervals with programmatic scrolling, the native client by per-frame CPU time with real wheel input. Both answer "does it keep 60 FPS", but they are not the same instrument.
- **Not repeated:** the measurement under Xvfb, and a cold page cache. Every run here had the files already in cache.

## Go / no-go

**Go, on performance:** every hypothesis in issue #5 holds on this Linux machine, by more than the target:
- memory 79–84% lower against the 60% target;
- startup 82–88% faster against 50%;
- distribution 88–90% smaller against 50%;
- 60 FPS held.

As issue #5 says, meeting these targets does not by itself approve the renderer.

**Open conditions before adoption:**
1. The same measurements on Windows.
2. A beta.4 Electron baseline.
3. A real screen-reader check with a person.
4. Input checked on Wayland by a person.
5. The DUK gaps reported upstream to DigitalRust:
   - `Transport` records can't carry nested fields;
   - there is no event-stream contract;
   - there is no shared DUK Rune theme or widget crate;
   - three rune-kit callbacks need adapters to fit the controller contract.

## Reproduce

```bash
bash bench/seed.sh
```

```bash
cargo build --release
```

```bash
cargo build --release --features bench --target-dir target/bench
```

```bash
python3 bench/bench.py --runs 5 --out evidence/bench
```
