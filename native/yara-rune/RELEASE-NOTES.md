YARA v2.0.0-beta.1 is the first beta of YARA 2, the native Rust rebuild of the YARA chat client. It adds a view of the mesh network, announces your identity on its own, and makes the bundled daemon use far less memory.

**This is a beta for Linux x64, Raspberry Pi OS 64-bit, Windows x64 and macOS (Apple Silicon and Intel).** YARA 1.x continues on the `main` branch; YARA 2 develops on the `yara-2` branch.

## What's new since alpha.3

- **Mesh network view:** **Network** in the rail (or the Mesh tile) shows this device, its interfaces and every LXMF peer and Nomad Network node the daemon has a path to, grouped by the interface the path uses.
  - **Levels:** the fitted view shows each group as a bubble. Zooming in brings one hop into focus at a time, and the Galaxy and Hop 1, 2… buttons jump straight to a level.
  - **Kinds:** peers are coloured and shaped by what they announce: LXMF peer, Nomad Network node, propagation node, telephony or other. A legend counts each kind.
  - **Recency:** a star is nearly white just after the peer announced and darkens to nearly black after 12 hours.
  - **Peer icons:** peers that picked an icon show it on their star.
  - **Details:** a node's details include its path, and LXMF peers have **Open chat**. **Update** and **Auto update** work as in MeshChat.
- **Automatic announce:** YARA 2 announces your identity every 6 hours by default. Change it in Settings › Identity (Off, or 1, 3, 6, 12 or 24 hours); the change applies after **Restart Now**.
- **Missing libraries are named:** on Linux, if the Vulkan loader, a Vulkan driver or ALSA is missing, `yara-2` lists what is missing and how to install it, in a dialog when started from the desktop. `yara-2 --check-deps` checks without starting, and `install-linux.sh` runs that check.
- **Less memory:** the bundled daemon starts with two worker threads and without transparent huge pages, and it keeps stored announces on disk instead of in memory. Idle, it used 47.4 MB of anonymous memory before the thread and huge-page change and 12.6 MB after it.

Everything else is as in alpha.3: fast lists on a busy mesh, voice messages, identity management, the Outdoor style and frosted glass, and the daemon run inside the app ([alpha.3 notes](https://github.com/FreeTAKTeam/YARA/releases/tag/v2.0.0-alpha.3)).

## Running it

| Platform | Download | Start with |
|---|---|---|
| Linux x64 | `YARA-2.0.0-beta.1-linux-x64.tar.gz` (39.4 MB, daemon included) | `./yara-2` |
| Raspberry Pi OS 64-bit (Pi 4/5) | `YARA-2.0.0-beta.1-linux-arm64.tar.gz` (37.5 MB) | `./yara-2` |
| Windows 10/11 x64 | `YARA-2.0.0-beta.1-windows-x64.zip` (47.8 MB) | `yara-2.cmd` |
| macOS 11+, Apple Silicon | `YARA-2.0.0-beta.1-macos-arm64.zip` | `YARA 2.app` |
| macOS 11+, Intel | `YARA-2.0.0-beta.1-macos-x64.zip` | `YARA 2.app` |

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

## Not in this beta

- **No installer:** there is no `.deb` and no Windows installer; Windows SmartScreen will warn about the unsigned files.
- **Images:** Low/Medium/High images are sent as JPEG instead of WebP.
- **Voice:** Codec2 700C, 450 and 450PWB clips can be saved but not played.
- **The mesh view on YARA 1.x's daemon:** when YARA 2 opens on an older daemon without the path table, the view shows interfaces only and says so; without announce aspects, every peer is a plain Peer.

## What is checked

**Tests:**
- 75 automated tests of the client, including the controller contract, mouse clicks on rendered views, screen-reader names, the palette's contrast and how mesh peers are told apart.
- Two live-daemon tests against the bundled daemon:
  - every screen loads from a real daemon;
  - two peers exchange a message, which arrives once through the live update.
- The daemon serves each announce's aspect and the path table the mesh view uses.
- The daemon's own tests pass with YARA's three patches.

**By hand:** used on Linux (GNOME on Wayland) through YARA 2's development.

**Not checked:**
- **Windows, Raspberry Pi and macOS** builds of this beta have not been opened by a person yet. The macOS builds come from GitHub's macOS runners, are signed ad hoc and are not notarized.
- **The memory figures** were measured on Linux only.
- **Screen reader:** not checked by a person.
- **Physical radios:** not tested here.

The bundled daemon is LXMF-rs `f7d3935e` (main after v0.17.0, with peer icons, announce aspects, the path table and the memory fixes) with YARA's contact-name, voice-send and path-wait patches.

This is an unsigned beta. Back up `~/.yara` before trying it. Voice calls and NomadNet are outside YARA's scope.
