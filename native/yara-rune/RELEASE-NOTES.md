YARA v2.0.0-alpha.2 is the second build of YARA 2, the native Rust rebuild of the YARA chat client. This alpha adds voice messages, identity management, an Outdoor style and frosted glass, puts the window buttons inside YARA's own top bar, and runs the daemon inside the app. It also moves the daemon to LXMF-rs v0.17.0, with a fix for messages that failed when sent right after YARA started.

**This is an alpha for Linux x64, Raspberry Pi OS 64-bit, Windows x64 and macOS (Apple Silicon and Intel).** YARA 1.x stays the supported version; it continues on the `main` branch and YARA 2 develops on the `yara-2` branch.

## What's new since alpha.1

- **Messages:**
  - **Voice messages:** record, send and play them. Codec2 and Opus are supported, as in MeshChat.
  - **Sending right after start works:** a message sent while YARA is still finding a route to the peer now waits for the route, for up to 2 minutes. Before, it failed with "Link delivery attempts exhausted".
  - **Opening a conversation by address** shows the right peer. Before, it could show whichever peer announced first.
  - **Times** are shown in your computer's time zone, not UTC.
- **Identities:**
  - **Settings › Identity:** your display name, identity hash and LXMF address, your profile icon, and **Manage identities**.
  - **Manage identities**, as in YARA 1.x: keep several identities as separate profiles, import an identity file or a MeshChat folder, and pick the one YARA starts with. YARA 1.x's profiles are used as they are.
  - **Restart Now** applies interface and identity changes without closing YARA yourself.
- **Look and feel:**
  - **Settings › Appearance › Style:** Night ops, Outdoor (R3AKT's field palette, black-green with phosphor green, amber and red, for use in daylight), or Follow system, which uses Outdoor while your system is light and Night ops while it is dark. The window icon turns green in Outdoor.
  - **Glass effect** (Night ops): REM's grid and blue glows behind see-through, frosted panels. Auto, the default, turns it off on a Raspberry Pi and when the window draws on the CPU.
  - **Window buttons inside the app**, as in YARA 1.x: the top bar is the window's title bar. Drag it to move the window. On Windows and GNOME, YARA draws its own minimize, maximize and close buttons in it; macOS keeps its traffic lights.
  - **Top bar:** Announce and Sync are icon buttons whose names show on hover. The **Mesh** tile shows the daemon's state as a dot (green, amber or red) and pulses while data arrives.
  - **Motion:** screens fade and slide in, a conversation slides in when opened, and the highlight of the current tab glides to the one you pick. Under the system's Reduce Motion these become fades.
  - A **splash screen** while the daemon starts.
- **About** describes the version and has **Check for Updates**, which looks for newer YARA 2 releases on GitHub.
- **One app:** YARA starts its bundled daemon itself and stops it when it quits or restarts. On Linux the daemon also stops if YARA crashes. In alpha.1 a start script ran both, and closing the window could leave the daemon running.
- **Daemon:** LXMF-rs v0.17.0. YARA's MeshChat history import and Backbone Client patches are now part of it. YARA adds three patches: contact names, sending voice messages, and waiting for a route before failing a send.
- **Raspberry Pi:**
  - The Pi's GPU driver draws YARA garbled ([#6](https://github.com/FreeTAKTeam/YARA/issues/6)), so on a Pi 4/5 YARA now uses Mesa's CPU renderer by itself. `YARA_GPU=1` tries the GPU anyway.
  - A slow daemon start no longer makes YARA give up after 15 s ([#7](https://github.com/FreeTAKTeam/YARA/issues/7)).
- **Windows:** the first start imports a MeshChat identity and history, as on Linux and macOS.

## Running it

| Platform | Download | Start with |
|---|---|---|
| Linux x64 | `YARA-2.0.0-alpha.2-linux-x64.tar.gz` (39.2 MB, daemon included) | `./yara-2` |
| Raspberry Pi OS 64-bit (Pi 4/5) | `YARA-2.0.0-alpha.2-linux-arm64.tar.gz` (37.3 MB) | `./yara-2` |
| Windows 10/11 x64 | `YARA-2.0.0-alpha.2-windows-x64.zip` (47.5 MB) | `yara-2.cmd` |
| macOS 11+, Apple Silicon | `YARA-2.0.0-alpha.2-macos-arm64.zip` (36.6 MB) | `YARA 2.app` |
| macOS 11+, Intel | `YARA-2.0.0-alpha.2-macos-x64.zip` (38.8 MB) | `YARA 2.app` |

Extract the archive, then start YARA 2 from the extracted folder. On Linux, `./install-linux.sh` installs it for your user instead: YARA 2 then appears among your applications with its icon, and `yara-2` works from a terminal (`./install-linux.sh --uninstall` removes it). On macOS, the app is not notarized: the first time, Control-click **YARA 2.app** and choose **Open**.

**If YARA 1.x is running,** YARA 2 opens on its daemon, so you can use both side by side on the same messages.

**Otherwise** YARA 2 starts its bundled daemon on your YARA profile (`~/.yara` on Linux and macOS, `%USERPROFILE%\.yara` on Windows, or the identity you selected) and stops it when it quits. Your existing YARA profile is used as it is, with your identity and history.

**First start without a YARA profile**, as YARA 1.x's first launch does:
- If one MeshChat profile is found, its identity and message history are imported automatically. MeshChat's files are only read; close MeshChat first.
- Otherwise YARA 2 starts with a new identity.
- Either way, the new profile connects to YARA's default R3AKT backbone server.
- With several MeshChat profiles, set `YARA_MESHCHAT_IDENTITY` to the identity file to import. `YARA_IMPORT_MESHCHAT=0` skips the import.

`RUST_POC_STATE_DIR` and `RUST_POC_BIND` choose another profile folder and port, as for YARA 1.x.

**Needs:**
- **Linux:** glibc 2.35 or newer (Debian 12, Raspberry Pi OS Bookworm, Ubuntu 22.04 or newer), ALSA's `libasound.so.2` (on every desktop and on Raspberry Pi OS), and a Vulkan driver (Mesa), on Wayland or X11.
- **Windows:** Windows 10 or 11 with a Direct3D 12 or Vulkan graphics driver.
- **macOS:** macOS 11 Big Sur or newer (Metal).

## Not in this alpha

- **No installer:** there is no `.deb` and no Windows installer; Windows SmartScreen will warn about the unsigned files.
- **Images:** Low/Medium/High images are sent as JPEG instead of WebP.
- **Voice:** Codec2 700C, 450 and 450PWB clips can be saved but not played.

## What is checked

**Tests:**
- 69 automated tests, including the controller contract, mouse clicks on rendered views, screen-reader names and the palette's contrast.
- Two live-daemon tests against LXMF-rs v0.17.0 with YARA's patches:
  - every screen loads from a real daemon;
  - two peers exchange a message, which arrives once through the live update.
- The daemon's own tests pass with the path-wait patch.

**By hand:** used on Linux (GNOME on Wayland) through this alpha's development, including the Style switch following the system's light/dark setting.

**Not checked:**
- **Windows, Raspberry Pi and macOS** builds of this alpha have not been opened by a person yet. Running the daemon inside the app is new in this alpha, so please report problems there. The macOS builds come from GitHub's macOS runners, are signed ad hoc and are not notarized.
- **The send-after-start fix** passes the daemon's tests but has not been tried with real peers yet.
- **Screen reader:** not checked by a person.
- **Physical radios:** not tested here.

The bundled daemon is LXMF-rs v0.17.0 (`99fc770e`) with YARA's contact-name, voice-send and path-wait patches.

This is an unsigned alpha. Back up `~/.yara` before trying it. Voice calls and NomadNet are outside YARA's scope.
