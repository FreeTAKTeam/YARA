YARA v2.0.0-beta.3 is the third beta of YARA 2, the native Rust rebuild of the YARA chat client. It lets you follow Reticulum Community Hub topics like channels.

**This is a beta for Linux x64, Raspberry Pi OS 64-bit, Windows x64 and macOS (Apple Silicon and Intel).** YARA 1.x continues on the `main` branch; YARA 2 develops on the `yara-2` branch, which no longer carries YARA 1.

## What's new since beta.2

- **Topics:** a Topics tab lists the topics of a Reticulum Community Hub (RCH) and lets you subscribe to them.
  - **In Messages:** a subscribed topic chats as a "# name" conversation, showing the hub's history for that topic with each post labelled by its sender. Its menu shows it in Topics or leaves it.
  - **Choosing the hub:** Settings has a Topics tab to pick the hub. Hub requests get a longer timeout, since a hub can take a minute to answer over radio.
- **Bundled daemon:** YARA 2 now builds against Fabric's latest release, Fabric v0.19.0 ([notes](https://github.com/FreeTAKTeam/LXMF-rs/releases/tag/v0.19.0)):
  - **RNS 1.6.1 network stamps** on announces, path requests and Link requests, as Python RNS 1.6.1 makes and checks them.
  - **Announce queues drain** at the configured rate instead of piling up on slow interfaces.
  - **Hub topics as MeshChat channels:** the API the Topics tab uses.
  - The RPP share inbox is announced, and lxmf-runtime subscriptions resume from a cursor.

Everything else is as in beta.2: contacts, tab counts on hover, the mesh network view and automatic announce ([beta.2 notes](https://github.com/FreeTAKTeam/YARA/releases/tag/v2.0.0-beta.2)).

## Running it

| Platform | Download | Start with |
|---|---|---|
| Linux x64 | `YARA-2.0.0-beta.3-linux-x64.tar.gz` (40.1 MB, daemon included) | `./yara-2` |
| Raspberry Pi OS 64-bit (Pi 4/5) | `YARA-2.0.0-beta.3-linux-arm64.tar.gz` (38.1 MB) | `./yara-2` |
| Windows 10/11 x64 | `YARA-2.0.0-beta.3-windows-x64.zip` (48.4 MB) | `yara-2.cmd` |
| macOS 11+, Apple Silicon | `YARA-2.0.0-beta.3-macos-arm64.zip` | `YARA 2.app` |
| macOS 11+, Intel | `YARA-2.0.0-beta.3-macos-x64.zip` | `YARA 2.app` |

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
- 85 automated tests of the client, including the controller contract, mouse clicks on rendered views, screen-reader names, the palette's contrast, contacts and reaching the Topics screens. The Topics flow against a real hub was not tested here.
- Two live-daemon tests against the bundled daemon (Fabric v0.19.0 with YARA's patches):
  - every screen loads from a real daemon;
  - two peers exchange a message, which arrives once through the live update.
- The daemon's own tests pass with YARA's three patches (its MeshChat API and the daemon's unit tests).

**Not checked:**
- **This beta's builds** have not been opened by a person yet on Linux, Windows, Raspberry Pi or macOS. The macOS builds come from GitHub's macOS runners, are signed ad hoc and are not notarized.
- **Screen reader:** not checked by a person.
- **Physical radios:** not tested here.

The bundled daemon is Fabric v0.19.0 (`637763c4`) with YARA's contact-name, voice-send and path-wait patches; its tag and commit are in `FABRIC_VERSION` in each download.

This is an unsigned beta. Back up `~/.yara` before trying it. Voice calls and NomadNet are outside YARA's scope.
