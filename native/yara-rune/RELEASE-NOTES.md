YARA v2.0.0-alpha.3 is the third build of YARA 2, the native Rust rebuild of the YARA chat client. It makes YARA 2 smooth on a busy mesh: alpha.2 could drop to about 18 frames a second there, even on a fast computer.

**This is an alpha for Linux x64, Raspberry Pi OS 64-bit, Windows x64 and macOS (Apple Silicon and Intel).** YARA 1.x stays the supported version; it continues on the `main` branch and YARA 2 develops on the `yara-2` branch.

## What's new since alpha.2

- **Smooth on a busy mesh:** the Announces and Conversations lists and the chat history now build only the rows you can see.
  - **Announces:** with the 500 peers a busy mesh lists, YARA 2 built every one of them, about 18,000 elements, and each frame took about 55 ms. Now a frame takes about 3 ms.
  - **Chat history:** scrolling costs about 40% less per frame. It no longer slows down as older messages load: with 810 messages loaded, a frame costs what it does with 30.
  - **Images** in a conversation are decoded only while they are on screen.

Everything else is as in alpha.2: voice messages, identity management, the Outdoor style and frosted glass, window buttons in the top bar, and the daemon run inside the app ([alpha.2 notes](https://github.com/FreeTAKTeam/YARA/releases/tag/v2.0.0-alpha.2)).

## Running it

| Platform | Download | Start with |
|---|---|---|
| Linux x64 | `YARA-2.0.0-alpha.3-linux-x64.tar.gz` (39.2 MB, daemon included) | `./yara-2` |
| Raspberry Pi OS 64-bit (Pi 4/5) | `YARA-2.0.0-alpha.3-linux-arm64.tar.gz` (37.3 MB) | `./yara-2` |
| Windows 10/11 x64 | `YARA-2.0.0-alpha.3-windows-x64.zip` (47.5 MB) | `yara-2.cmd` |
| macOS 11+, Apple Silicon | `YARA-2.0.0-alpha.3-macos-arm64.zip` (36.6 MB) | `YARA 2.app` |
| macOS 11+, Intel | `YARA-2.0.0-alpha.3-macos-x64.zip` (38.8 MB) | `YARA 2.app` |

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
- **Linux:** glibc 2.35 or newer (Debian 12, Raspberry Pi OS Bookworm, Ubuntu 22.04 or newer), ALSA's `libasound.so.2` (on every desktop and on Raspberry Pi OS), and a Vulkan driver (Mesa), on Wayland or X11. If any is missing, YARA 2 says which and how to install it instead of not opening; `yara-2 --check-deps` checks without starting.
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

**Speed:** measured on Linux (Intel Arc graphics) with Rune's frame trace: the Announces tab against a real mesh daemon with 500 peers, and scrolling a 2,000-message conversation from YARA's benchmark profile.

**By hand:** used on Linux (GNOME on Wayland) through YARA 2's development.

**Not checked:**
- **Windows, Raspberry Pi and macOS** builds of this alpha have not been opened by a person yet, and the speed-up was measured on Linux only. The macOS builds come from GitHub's macOS runners, are signed ad hoc and are not notarized.
- **The send-after-start fix** passes the daemon's tests but has not been tried with real peers yet.
- **Screen reader:** not checked by a person.
- **Physical radios:** not tested here.

The bundled daemon is LXMF-rs v0.17.0 (`99fc770e`) with YARA's contact-name, voice-send and path-wait patches.

This is an unsigned alpha. Back up `~/.yara` before trying it. Voice calls and NomadNet are outside YARA's scope.
