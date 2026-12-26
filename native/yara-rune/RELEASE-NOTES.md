YARA v2.0.0-beta.4 is the fourth beta of YARA 2, the native Rust rebuild of the YARA chat client. It fixes the Topics list staying empty on some Reticulum Community Hubs.

**This is a beta for Linux x64, Raspberry Pi OS 64-bit, Windows x64 and macOS (Apple Silicon and Intel).** YARA 2 develops on the `main` branch, which no longer carries YARA 1; YARA 1.x stays available from its `v1.*` tags.

## What's new since beta.3

- **Topics list on hubs that don't answer Links:** listing a hub's topics, subscribing and leaving are now sent to the hub as a single-packet (opportunistic) LXMF message. In beta.3 they needed a Reticulum Link first; when a hub did not answer the Link request, the list stayed empty and ended in "The hub did not answer in time".

Topics themselves arrived in beta.3: a Topics tab lists the topics of a Reticulum Community Hub (RCH), a subscribed topic chats as a "# name" conversation in Messages, and Settings has a Topics tab to pick the hub ([beta.3 notes](https://github.com/FreeTAKTeam/YARA/releases/tag/v2.0.0-beta.3)).

## Running it

| Platform | Download | Start with |
|---|---|---|
| Linux x64 | `YARA-2.0.0-beta.4-linux-x64.tar.gz` (40.1 MB, daemon included) | `./yara-2` |
| Raspberry Pi OS 64-bit (Pi 4/5) | `YARA-2.0.0-beta.4-linux-arm64.tar.gz` (38.1 MB) | `./yara-2` |
| Windows 10/11 x64 | `YARA-2.0.0-beta.4-windows-x64.zip` (48.4 MB) | `yara-2.cmd` |
| macOS 11+, Apple Silicon | `YARA-2.0.0-beta.4-macos-arm64.zip` | `YARA 2.app` |
| macOS 11+, Intel | `YARA-2.0.0-beta.4-macos-x64.zip` | `YARA 2.app` |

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

## Not in this beta

- **No installer:** there is no `.deb` and no Windows installer; Windows SmartScreen will warn about the unsigned files.
- **Images:** Low/Medium/High images are sent as JPEG instead of WebP.
- **Voice:** Codec2 700C, 450 and 450PWB clips can be saved but not played.
- **The mesh view on YARA 1.x's daemon:** when YARA 2 opens on an older daemon without the path table, the view shows interfaces only and says so; without announce aspects, every peer is a plain Peer.

## What is checked

**Tests:**
- 85 automated tests of the client, including the controller contract, mouse clicks on rendered views, screen-reader names, the palette's contrast, contacts and reaching the Topics screens.
- **Topics against a real hub**, by a person on Linux x64 with this beta's daemon: the topic list loaded, subscribing worked and two posts into a topic were delivered.
- Two live-daemon tests against the bundled daemon (Fabric v0.19.0 with YARA's patches):
  - every screen loads from a real daemon;
  - two peers exchange a message, which arrives once through the live update.
- The daemon's hub-topic tests pass with YARA's four patches; its other tests were last run for beta.3, with three.

**Not checked:**
- **This beta's builds** have not been opened by a person yet on Linux, Windows, Raspberry Pi or macOS. The macOS builds come from GitHub's macOS runners, are signed ad hoc and are not notarized.
- **Screen reader:** not checked by a person.
- **Physical radios:** not tested here.

The bundled daemon is Fabric v0.19.0 (`637763c4`) with YARA's contact-name, voice-send, path-wait and hub-command patches; its tag and commit are in `FABRIC_VERSION` in each download.

This is an unsigned beta. Back up `~/.yara` before trying it. Voice calls and NomadNet are outside YARA's scope.
