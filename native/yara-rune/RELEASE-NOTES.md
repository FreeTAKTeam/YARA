YARA v2.0.0-beta.2 is the second beta of YARA 2, the native Rust rebuild of the YARA chat client. It lets you save peers as contacts.

**This is a beta for Linux x64, Raspberry Pi OS 64-bit, Windows x64 and macOS (Apple Silicon and Intel).** YARA 1.x continues on the `main` branch; YARA 2 develops on the `yara-2` branch.

## What's new since beta.1

- **Contacts:** a conversation's ⋮ menu has **Add to Contacts** (and **Remove from Contacts** once saved).
  - **Contacts tab:** beside Conversations and Announces, with search. Each contact shows its icon, name (from its newest announce, else the name saved) and short address; pressing one opens its chat, and its ⋮ menu has **Remove from Contacts**.
  - **Per identity:** the daemon keeps no contact list, so YARA saves contacts in `yara-2-contacts.json` in the YARA folder, one list for each identity.
- **Tab counts on hover:** the sidebar tabs say just Conversations, Announces and Contacts; hold the pointer over one to see how many it holds. The counts no longer crowd the tabs on a busy mesh.

Everything else is as in beta.1: the mesh network view, automatic announce, named missing libraries and the leaner daemon ([beta.1 notes](https://github.com/FreeTAKTeam/YARA/releases/tag/v2.0.0-beta.1)).

## Running it

| Platform | Download | Start with |
|---|---|---|
| Linux x64 | `YARA-2.0.0-beta.2-linux-x64.tar.gz` (39.5 MB, daemon included) | `./yara-2` |
| Raspberry Pi OS 64-bit (Pi 4/5) | `YARA-2.0.0-beta.2-linux-arm64.tar.gz` (37.5 MB) | `./yara-2` |
| Windows 10/11 x64 | `YARA-2.0.0-beta.2-windows-x64.zip` (47.8 MB) | `yara-2.cmd` |
| macOS 11+, Apple Silicon | `YARA-2.0.0-beta.2-macos-arm64.zip` | `YARA 2.app` |
| macOS 11+, Intel | `YARA-2.0.0-beta.2-macos-x64.zip` | `YARA 2.app` |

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
- 76 automated tests of the client, including the controller contract, mouse clicks on rendered views, screen-reader names, the palette's contrast, how mesh peers are told apart, and saving, listing and removing contacts.
- Two live-daemon tests against the bundled daemon:
  - every screen loads from a real daemon;
  - two peers exchange a message, which arrives once through the live update.
- The daemon serves each announce's aspect and the path table the mesh view uses.
- The daemon's own tests pass with YARA's three patches.

**By hand:**
- **Linux** (GNOME on Wayland): used through YARA 2's development; contacts were added, opened and removed by hand there.
- **Windows and Raspberry Pi:** beta.1 was used on both. This beta's builds for them are made the same way.

**Not checked:**
- **This beta on Windows and Raspberry Pi** has not been opened by a person yet (beta.1 was).
- **macOS** builds have not been opened by a person yet. They come from GitHub's macOS runners, are signed ad hoc and are not notarized.
- **The memory figures** were measured on Linux only.
- **Screen reader:** not checked by a person.
- **Physical radios:** not tested here.

The bundled daemon is LXMF-rs `f7d3935e` (main after v0.17.0, with peer icons, announce aspects, the path table and the memory fixes) with YARA's contact-name, voice-send and path-wait patches.

This is an unsigned beta. Back up `~/.yara` before trying it. Voice calls and NomadNet are outside YARA's scope.
