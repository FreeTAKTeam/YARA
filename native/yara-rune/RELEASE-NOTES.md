YARA v2.0.0-alpha.1 is the first build of YARA 2: the same chat client, rebuilt as a native Rust application. The Electron/Vue frontend is replaced by a native window drawn with [Rune](https://github.com/anomalyco/rune) through the Dionysus UI Kit from DigitalRust. The daemon, its API and your profile are unchanged.

**This is an alpha for Linux x64, Raspberry Pi OS 64-bit, Windows x64 and macOS (Apple Silicon and Intel).** YARA 1.x stays the supported version; it continues on the `main` branch and YARA 2 develops on the `yara-2` branch.

## What changes

- **Native client.** One Rust executable draws every YARA screen.
  - There is no browser engine and no Node.js. Nothing is embedded except fonts and icons.
  - It talks to the same `reticulumd` over the same loopback REST/WebSocket API as YARA 1.x.
- **Every YARA 1.x screen is rebuilt in the same REM look:**
  - **Messages:** conversations and announces with search, and your identity card.
  - **Conversations:** paged history with delivery states, Cancel/Retry/Delete, attachments, a delivery-method menu and a custom display name.
  - **Settings → Interfaces:** transport, import/export, and Add/Edit with every interface type and RNode presets.
  - **Settings → Propagation**, **About**, and **Profile icon** (all Material Design Icons).
- **Dionysus controllers.** Every view sends what you do to the controller that governs it. The controller checks it before anything is sent; then the screen asks the daemon. The daemon stays the authority for every message and setting.
- **Fixed instead of copied** (each failed in 1.x):
  - Dismissing Community Interfaces now saves.
  - TCP servers saved with host/port show their address and status.
  - Every profile icon name now reaches peers.
  - Message details show real dates.
  - A message arriving live can't appear twice.

## Measured against YARA 1.x

Same machine, the same daemon and a profile with 2,000 messages; medians of 5 runs on Linux. The full method and raw data are in [`native/yara-rune/evidence/bench`](https://github.com/FreeTAKTeam/YARA/blob/yara-2/native/yara-rune/evidence/bench/README.md).

| | YARA 1.x (Electron) | YARA 2 alpha |
|---|---|---|
| Frontend memory, idle (PSS) | 309 MiB | 49 MiB (−84%) |
| Launch to usable chat | 0.67 s | 0.08 s (−88%) |
| Frontend download, compressed | 105.8 MB | 12.6 MB (−88%) |
| Scrolling 2,000 messages | 60 FPS | 60 FPS (frame CPU p99 8.6 ms) |

## Running it

| Platform | Download | Start with |
|---|---|---|
| Linux x64 | `YARA-2.0.0-alpha.1-linux-x64.tar.gz` (37.5 MB, daemon included; the YARA 1.x `.deb` is 136 MB) | `./yara-2` |
| Raspberry Pi OS 64-bit (Pi 4/5) | `YARA-2.0.0-alpha.1-linux-arm64.tar.gz` (35.7 MB) | `./yara-2` |
| Windows 10/11 x64 | `YARA-2.0.0-alpha.1-windows-x64.zip` (45.4 MB) | `yara-2.cmd` |
| macOS 11+, Apple Silicon | `YARA-2.0.0-alpha.1-macos-arm64.zip` (34.9 MB) | `YARA 2.app` |
| macOS 11+, Intel | `YARA-2.0.0-alpha.1-macos-x64.zip` (36.9 MB) | `YARA 2.app` |

Extract the archive, then start YARA 2 from the extracted folder. On Linux, `./install-linux.sh` installs it for your user instead: YARA 2 then appears among your applications with its icon, and `yara-2` works from a terminal (`./install-linux.sh --uninstall` removes it). On macOS, the app is not notarized: the first time, Control-click **YARA 2.app** and choose **Open**.

**If YARA 1.x is running,** the native window opens on its daemon, so you can use both side by side on the same messages.

**Otherwise** it starts the bundled daemon on your YARA profile (`~/.yara` on Linux and macOS, `%USERPROFILE%\.yara` on Windows, or the identity you selected in YARA 1.x) and stops it when the window closes. Your existing YARA profile is used as it is, with your identity and history.

**First start without a YARA profile**, as YARA 1.x's first launch does:
- If one MeshChat profile is found, its identity and message history are imported automatically. MeshChat's files are only read; close MeshChat first.
- Otherwise YARA 2 starts with a new identity.
- Either way, the new profile connects to YARA's default R3AKT backbone server.
- With several MeshChat profiles, set `YARA_MESHCHAT_IDENTITY` to the identity file to import. `YARA_IMPORT_MESHCHAT=0` skips the import.

`RUST_POC_STATE_DIR` and `RUST_POC_BIND` choose another profile folder and port, as for YARA 1.x.

**Needs:**
- **Linux:** glibc 2.35 or newer (Debian 12, Raspberry Pi OS Bookworm, Ubuntu 22.04, or newer) and a Vulkan driver (Mesa), on Wayland or X11. On a Pi 4/5, start it with Mesa's CPU renderer: `WGPU_ADAPTER_NAME=llvmpipe ./yara-2` (the Pi's `v3dv` GPU driver draws this alpha garbled, [#6](https://github.com/FreeTAKTeam/YARA/issues/6); the next build does this by itself).
- **Windows:** Windows 10 or 11 with a Direct3D 12 or Vulkan graphics driver.
- **macOS:** macOS 11 Big Sur or newer (Metal).

## Not in this alpha

- **No installer:** there is no `.deb` and no Windows installer; Windows SmartScreen will warn about the unsigned files.
- **Identities:** to manage identities, use YARA 1.x's **Manage identities**; YARA 2 follows the identity selected there.
- **Restart:** "Restart Now" is not offered; close and reopen YARA after interface changes.
- **Audio:** received clips can be saved but not played.
- **Images:** Low/Medium/High images are sent as JPEG instead of WebP.
- **Times:** times are shown in UTC.

## What is checked

**Tests and measurements:**
- 51 automated tests, including the controller contract, mouse clicks on rendered views and screen-reader names.
- Two live-daemon tests:
  - every screen loads from a real daemon;
  - two peers exchange a message, which arrives once through the live update.
- Benchmark runs on Linux under GNOME/Wayland.
- **Used by hand on Linux and on Windows** (2026-11-29): it works on both.

**Not checked:**
- **Input:** real mouse and keyboard input was exercised under X11. On Wayland it ran only through the app's own scripted input.
- **Screen reader:** not checked by a person.
- **Untested here:** physical radios.
- **macOS builds come from GitHub's macOS runners** (the `yara-2-macos` workflow). Their tests pass there, but no person has opened the app on a Mac yet. The app is signed ad hoc, not with a developer ID, and is not notarized.
- **Raspberry Pi:** the arm64 build runs on a Raspberry Pi 500 (Raspberry Pi OS Bookworm) with CPU rendering, as above. With a very large saved path table the daemon can need more than 15 s to start, and this alpha's launcher gives up at 15 s ([#7](https://github.com/FreeTAKTeam/YARA/issues/7)); the next build waits for as long as the daemon is starting. The Windows build has now been run by hand on Windows and works; it imports only Windows system DLLs. The Windows build uses the GNU toolchain, where YARA 1.x uses MSVC.

The bundled daemon is LXMF-rs commit `1e0e7ef1d6a4e7a5e5832bee1e139a1e15673f45` with YARA's history-import, Backbone Client and contact-name patches, the same as YARA 1.0.0-beta.4.

**Known issue:** a daemon started by `yara-2` stops when the window closes. One started by YARA 1.x keeps running until YARA 1.x quits.

This is an unsigned alpha. Back up `~/.yara` before trying it. Voice calls and NomadNet are outside YARA's scope.
