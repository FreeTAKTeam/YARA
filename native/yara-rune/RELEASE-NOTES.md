YARA v2.0.0 is the first full release of YARA 2, the native Rust rebuild of the YARA chat client. It bundles the newest Reticulum daemon, Fabric v0.21.0.

**It runs on Linux x64, Raspberry Pi OS 64-bit, Windows x64 and macOS (Apple Silicon and Intel).** YARA 2 develops on the `main` branch; YARA 1.x stays available from its `v1.*` tags.

## What YARA 2 is

A superfast, lightweight Reticulum chat client: one native window and one bundled daemon, with no browser engine, Python or Node.js.

- **Chat:** conversations, announces and contacts, with files, images and voice messages.
- **Topics:** subscribe to the topics of a Reticulum Community Hub (RCH) and chat in them from Messages.
- **Mesh view:** press the Mesh tile to see your interfaces and the peers your node has a path to.
- **Your MeshChat or YARA 1.x identity and history** carry over.

## What's new since beta.4

- **Copy and paste with the mouse:** a right click on a message copies its text, and a right click in any text field offers Cut, Copy, Paste and Select All.
- **goTenna Mesh (Linux):** Settings has a goTenna Mesh tab to connect a goTenna radio, see its battery and read and send public Shouts. It needs the separate goTenna radio service running on the same computer ([how to start it](https://github.com/FreeTAKTeam/YARA/blob/v2.0.0/native/yara-rune/README.md#gotenna-mesh-on-linux)). goTenna and LXMF messages stay separate.
- **Ubuntu 22.04 (Linux x64):** the bundled daemon now supports it. Beta.4's needed glibc 2.36, newer than Ubuntu 22.04 has.
- **ChromeOS guide:** YARA 2 has been installed successfully on a Chromebook; the [ChromeOS installation walkthrough](https://github.com/FreeTAKTeam/YARA/blob/main/docs/chromeos.md) shows how.
- **Bundled daemon:** Fabric v0.21.0 replaces v0.19.0 ([v0.21.0 notes](https://github.com/FreeTAKTeam/LXMF-rs/releases/tag/v0.21.0), [v0.20.0 notes](https://github.com/FreeTAKTeam/LXMF-rs/releases/tag/v0.20.0)):
  - **Security:** a Link that is not open yet, or already closed, no longer sends or accepts data under an all-zero key. Earlier YARA 2 builds are affected, so updating is recommended.
  - **Finding peers:** nodes that relay for others find destinations faster, and a peer that restarted is reachable again sooner.
  - **RNS 1.6.2 network stamps:** announces, path requests and Link requests carry the stamps that peers enforcing them ask for.
  - **Slow peers:** a peer that stops reading no longer holds up the whole node.

## Running it

| Platform | Download | Start with |
|---|---|---|
| Linux x64 | `YARA-2.0.0-linux-x64.tar.gz` (40.3 MB) | `./yara-2` |
| Raspberry Pi OS 64-bit (Pi 4/5) | `YARA-2.0.0-linux-arm64.tar.gz` (38.3 MB) | `./yara-2` |
| Windows 10/11 x64 | `YARA-2.0.0-windows-x64.zip` (48.8 MB) | `yara-2.cmd` |
| macOS 11+, Apple Silicon | `YARA-2.0.0-macos-arm64.zip` | `YARA 2.app` |
| macOS 11+, Intel | `YARA-2.0.0-macos-x64.zip` | `YARA 2.app` |

Extract the archive, then start YARA 2 from the extracted folder. On Linux, `./install-linux.sh` installs it for your user instead: YARA 2 then appears among your applications with its icon, and `yara-2` works from a terminal (`./install-linux.sh --uninstall` removes it). On macOS, the app is not notarized: the first time, Control-click **YARA 2.app** and choose **Open**.

**On a Chromebook,** YARA 2 runs inside ChromeOS's Linux environment and has been installed there successfully. Follow the [ChromeOS installation walkthrough](https://github.com/FreeTAKTeam/YARA/blob/main/docs/chromeos.md).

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

## Known limits

- **No installer:** there is no `.deb` and no Windows installer. The builds are not signed by a developer certificate, so Windows SmartScreen and macOS Gatekeeper will warn.
- **Images:** Low/Medium/High images are sent as JPEG instead of WebP.
- **Voice:** Codec2 700C, 450 and 450PWB clips can be saved but not played.
- **The mesh view on YARA 1.x's daemon:** when YARA 2 opens on an older daemon without the path table, the view shows interfaces only and says so; without announce aspects, every peer is a plain Peer.
- **Outside YARA's scope:** voice calls and NomadNet pages.

## What is checked

**Tests:**
- 94 automated tests of the client, including the controller contract, mouse clicks on rendered views, screen-reader names, the palette's contrast, contacts and Topics.
- Two live-daemon tests against the bundled daemon (Fabric v0.21.0 with YARA's patches), on Linux x64:
  - every screen loads from a real daemon;
  - two peers exchange a message, which arrives once through the live update.
  - a profile written by beta.4's daemon opens on the new one with its conversations, and again after a restart.
- The daemon's own tests pass with YARA's four patches (its MeshChat API, its storage and RPC library, and the daemon itself).

**Not checked:**
- **These builds** have not been opened by a person yet on Windows, Raspberry Pi or macOS. The macOS builds come from GitHub's macOS runners, are signed ad hoc and are not notarized.
- **Topics against a real hub** were last checked by a person with beta.4 and Fabric v0.19.0.
- **Screen reader:** not checked by a person.
- **Physical radios,** goTenna included: not tested for this release.

The bundled daemon is Fabric v0.21.0 (`63bb68eb`) with YARA's contact-name, voice-send, path-wait and hub-command patches; its tag and commit are in `FABRIC_VERSION` in each download.

Back up `~/.yara` before updating: the new daemon may convert its database, and older YARA builds should not open a converted one.
