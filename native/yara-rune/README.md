# YARA 2, the native client

This is YARA 2, the native Rust client YARA is released as, built on [Rune](https://github.com/anomalyco/rune) and the Dionysus UI Kit (DUK) client contracts from DigitalRust. It rebuilds every screen the Vue app shows with the Rust daemon, in the same REM "Night ops" look, against the same daemon and the same loopback REST/WebSocket API. It covers the trial in issues [#2](https://github.com/FreeTAKTeam/YARA/issues/2) to [#4](https://github.com/FreeTAKTeam/YARA/issues/4).

`package.sh` builds the release bundles; [RELEASE-NOTES.md](RELEASE-NOTES.md) says how to install and run them.

## Screens

Each Vue screen visible in Rust-daemon mode has a Rust counterpart. The Vue sources are in `src/frontend/components/`; the Rust ones are in `src/`.

| Screen | Vue | Rust | What it has |
|---|---|---|---|
| Splash | `electron/loading.html` | `shell.rs` | YARA's mark, a scanning bar and what it waits for, until the daemon answers. YARA starts its bundled daemon itself (`local.rs`). |
| Welcome | none | `screens/welcome.rs` | The first start only: what YARA found on this computer to start from (a YARA backup, the installed YARA for a portable one, MeshChat, Sideband, Nomad Network, lxmd), the best match chosen, another file or a pasted key, or a new identity. |
| Frame | `App.vue` | `shell.rs` | Masthead with logo, page title, Announce and Sync as icon buttons (their names show on hover), New message, and the Mesh tile, in one row. Pressing the Mesh tile opens the network view. The Mesh tile is a dot (green connected, amber connecting, red out of reach) whose ring pulses for 2 s after the daemon sends anything. Rail with Messages (and the unread count), Settings and About. |
| Mesh network | `network-visualiser/NetworkVisualiser.vue` | `screens/network.rs` | Opened by pressing the Mesh tile. This device, its interfaces (ringed green online, red offline) and every announced LXMF peer and Nomad Network node (diamonds) the daemon has a path to, around the interface that path uses: DigitalRust's GalaxyView, one cluster per interface. Press a node for its details (aspect, destination, hops and interface, last announce) and Open chat; press an interface's label to fold it. Update and Auto update (5 s), as MeshChat. Needs a daemon with `/api/v1/path-table`; with an older one it shows interfaces only and says so. |
| Messages | `messages/*`, `IdentityCard.vue` | `screens/messages.rs` | See below. |
| Settings → Interfaces | `settings/NetworkSettingsPage.vue`, `interfaces/InterfacesPage.vue`, `Interface.vue`, `TransportPanel.vue`, `ImportInterfacesModal.vue` | `screens/settings.rs` | See below. |
| Settings → Propagation | `propagation-nodes/PropagationNodesPage.vue` | `screens/propagation.rs` | The selected node, with Sync now and Stop using. Manual address entry. The node list with search, Use / In use, and sync status. |
| Add / Edit interface | `interfaces/AddInterfacePage.vue`, `RNodePresetSelect.vue` | `screens/interface_form.rs` | See below. |
| About | `about/AboutPage.vue` | `screens/about.rs` | Brand panel; Version (which YARA this is, its platform, and Check for Updates, which asks GitHub for the newest YARA 2 release and offers Download); App info (daemon version, config path with Show in Folder, database rows when present); Reticulum status; My addresses; Credits with links. |
| Manage identities | `electron/identity-manager.js` | `screens/identities.rs`, `profiles.rs` | The identity profiles in `identity-profiles.json` (shared with YARA 1.x) with their LXMF addresses; Use one for the next start; import an identity file or a MeshChat folder as a separate profile or in place of the current one (kept as a backup); Restart Now. |
| Profile icon | `profile/ProfileIconPage.vue`, `ColourPickerDropdown.vue` | `screens/profile.rs` | Background and icon colours (swatches and hex), search over all 7,447 Material Design Icons, the current icon highlighted, and remove icon. |

**Messages:**
- **Sidebar:** Conversations, Announces and Contacts tabs (each shows its count on hover) with search, unread / failed / new marks, and empty states.
- **Contacts:** "Add to Contacts" / "Remove from Contacts" in a conversation's ⋮ menu. The Contacts tab lists them by name (the newest announce's, else the name saved) and short address; pressing one opens its chat, and its ⋮ menu has Remove from Contacts. The daemon keeps no contact list, so YARA saves them in `yara-2-contacts.json` in the YARA folder, per identity (by its LXMF address).
- **My identity card:** name, address, last announce, and "Edit identity", which opens Settings › Identity. Announcing is in the masthead.
- **Settings › Identity:** display name, identity hash and LXMF address, profile icon, and Manage identities.
- **Conversation:**
  - The header shows path, SNR and stamp cost, each of which explains itself when pressed, plus a ⋮ menu (add to / remove from contacts, custom display name, delete history).
  - The paged history has delivery states with Cancel and Retry, and per-message Delete.
  - A right click on a message, or the Menu key (Shift+F10) on one of its controls, opens a menu with Copy, which puts the message's text on the clipboard.
  - Attachments are files, images, voice messages (Play/Stop; Codec2 1200–3200 and Opus) and telemetry.
  - The composer takes files, an image at Low/Medium/High/Original quality and a voice message (Add Voice: Codec2 1200, Codec2 3200 or Opus, as MeshChat offers), has a delivery-method menu, and asks before sending anything over 900 KB.
- **Text fields, on every screen:** Ctrl+V (Cmd+V on macOS) pastes, and a right click offers Cut, Copy, Paste and Select All. On Windows and macOS that menu is the system's; elsewhere YARA draws it.
- **Compose by LXMF address:** from New message or "Enter an LXMF address".

**Interfaces:**
- **Layout:** the Interfaces / Propagation / Identity / Appearance tab bar and the "Restart YARA to apply…" banner, with Restart Now when YARA runs its own daemon.
- **Appearance › Style:** Night ops (REM), Outdoor (the R3AKT UAS HUD palette: black-green with phosphor green), or Follow system, which uses Outdoor while the system is light and Night ops while it is dark. The choice is saved in `yara-2-style` in the YARA folder, for every profile; `YARA_STYLE=night|outdoor|system` overrides it. The window icon is green in Outdoor. On macOS it changes at once, and with Follow system it follows the system's appearance. On Linux and Windows a window keeps the icon it opened with, and Follow system keeps the Night ops icon. GNOME shows the installed desktop entry's icon, not the window's.
- **Window buttons in the app:** as in YARA 1.x, the masthead is the window's titlebar: drag it to move the window, double-click it to maximize. On Windows and GNOME (Wayland), YARA draws its own minimize, maximize and close at the masthead's right end, as rectangles as tall as its buttons. macOS keeps its traffic lights. KDE, Sway, Hyprland and X11 keep their own frame. `RUNE_LINUX_FRAME=0` keeps the desktop's frame on GNOME too.
- **Motion:** a new screen fades and slides in, a conversation slides in when opened, and the highlight of the current tab or rail item glides to the one picked. Selected items glow. Rune shortens all of it to fades under the system's Reduce Motion.
- **Appearance › Glass effect:** Night ops' frosted glass: REM's 26 px grid and two blue glows behind blurred panels and bars that let 18% of the page through (cards 9%). Text stays at least 4.5:1 where the glows are brightest. Auto (the default) turns it off on a Raspberry Pi and when the window draws on the CPU (Mesa's llvmpipe, which the Pi's start script picks); On and Off override that. Outdoor never uses it. The choice is saved in `yara-2-glass`; `YARA_GLASS=auto|on|off` overrides it. In a debug build on llvmpipe, glass raised the 95th-percentile frame time from 24 ms to 90 ms.
- **List:** enabled interfaces, then disabled ones. Each has a status and traffic line, polled every second.
- **Per interface:** enable/disable, plus a ⋮ menu with edit, export and delete.
- **List actions:** Add, Import (preview, then choose which interfaces) and Export.
- **Transport panel:** forwarding on or off, and discovered replication nodes with Connect.

**Add / Edit interface:**
- **Community Interfaces:** the card with all 23 servers.
- **Types:** all 12 interface types, each with every field.
- **RNode:** radio presets, frequency in GHz/MHz/kHz, the link budget, and RNodeMulti sub-interfaces.
- **Shared sections:** I2P peers, KISS/AX.25, IFAC, and mode/bitrate.

**Dialogs:** alert, confirm and prompt, with the same texts as the web build (`main.rs`).

### goTenna Mesh on Linux

Start the goTenna Rust radio service before opening **Settings → goTenna Mesh**.
From the `gotenna-test` checkout on the same machine:

```bash
cargo +stable build --manifest-path rust-backend/Cargo.toml --release
./rust-backend/target/release/gotenna-web-backend --host 127.0.0.1 --port 8766
```

Use **Scan for radios**, then choose the radio's **Connect** button. YARA shows
battery status and the service's public Shout history. Use **Send public
Shout** to transmit. An accepted Shout means the radio accepted the command.
goTenna and LXMF are separate conversations with no automatic forwarding.
For maps, location pins and diagnostics, build the service's web UI
(`npm --prefix webui ci` and `npm --prefix webui run build` in `gotenna-test`)
and choose **Open map and radio tools**. Both clients share the same radio
session. Disconnect in either client or stop the foreground service with Ctrl+C.

**Not rebuilt, on purpose:**
- **Hidden when YARA runs the Rust daemon:** Nomad Network, Network visualiser, Tools/Ping, the Python-only Settings page and Calls. Their daemon routes don't exist there.

## Fixed instead of copied

The specs of the Vue screens found some web bugs. The native screens do the intended thing:
- **Dismissing Community Interfaces:** sends `{"config":{…}}`. The web build's flat body always fails on the Rust daemon.
- **TCP servers saved with `host`/`port`:** they show their address and live status.
- **Profile icon names:** names round-trip. In the web build, 255 icons save names that peers can't resolve.
- **Times:** the "Received" time shows a real date in the computer's time zone, not "Invalid date".
- **Duplicates:** a message that arrives over the WebSocket can't be shown twice. History is reread from the daemon instead.
- **Restart messages:** they always say "Restart YARA" (not "MeshChat").

## Dionysus controllers

Every view emits a typed `Gesture` to the one client controller that governs it (`src/controllers.rs`):
- **Raise:** the controller checks the gesture's syntax and raises an `Action`.
  - A missing target is refused before anything is sent.
  - So is empty required text: a message, an interface name, a node address.
- **Dispatch:** the screen's `dispatch` carries the action out. That is UI flow, or one request to the daemon.
- **Views stay thin:** they never call the daemon, an action function or a file dialog. Actions ask for dialogs and clipboard writes, and the frame loop carries them out.
- **Enforced by tests:** `views_only_emit_gestures_to_their_controller` fails on any hand-written handler. `a_click_raises_the_governing_controllers_action` clicks real buttons and checks which action they raised.

| Controller | Screen | Actions |
|---|---|---|
| `ShellClient` | Masthead, rail, dialogs | `go`, `sync`, `new_message`, `modal_ok`, `modal_cancel` |
| `MessagesClient` | Messages | See below |
| `InterfacesClient` | Settings hub and Interfaces | See below |
| `InterfaceFormClient` | Add / Edit interface | `set_option`, `toggle_select`, `close_select`, `toggle_check`, `toggle_section`, `reload_ports`, `add_peer`, `remove_peer`, `add_sub`, `remove_sub`, `use_community`, `hide_community`, `save_interface` |
| `PropagationClient` | Propagation | `use_node`, `stop_node`, `use_address`, `sync_now`, `reload_nodes` |
| `AboutClient` | About | `check_updates`, `show_in_folder`, `open_link` |
| `WelcomeClient` | Welcome | `choose_source`, `other_file`, `paste_key`, `start` |
| `ProfileClient` | Profile icon | `toggle_swatches`, `pick_colour`, `choose_icon`, `remove_icon` |

**`MessagesClient` actions:**
- Lists and identity: `open`, `set_tab`, `toggle_identity`, `announce`, `save_display_name`, `compose`.
- Conversation: `custom_name`, `delete_history`, `close`, `open_menu`, `explain`.
- Messages: `cancel_message`, `retry_message`, `delete_message`, `open_message_menu`, `copy_message`, `close_message_menu`, `toggle_actions`, `view_image`, `close_viewer`, `save_attachment`, `load_previous`.
- Composer: `send_message`, `set_method`, `remove_image`, `remove_file`, `add_files`, `add_image`.

**`InterfacesClient` actions:**
- Hub and list: `show_tab`, `add_interface`, `export_all`, `toggle_interface_menu`, `close_menu`.
- Per interface: `enable_interface`, `disable_interface`, `edit_interface`, `export_interface`, `delete_interface`, `show_signature`.
- Transport and discovery: `enable_transport`, `disable_transport`, `toggle_discovered`, `reload_discovery`, `enable_discovery`, `connect_node`.
- Import: `open_import`, `close_import`, `choose_file`, `pick_import`, `select_all`, `deselect_all`, `import_selected`.

Three rune-kit callbacks also hand over a `Tx`: `Select::on_choose`, `TextInput::on_submit` and `on_link`. Each has a one-line adapter that only fires the matching gesture.

## How it is built

| Part | File | What it does |
|---|---|---|
| Frame and app state | `main.rs`, `shell.rs` | Routes screens. Keeps one request registry (`Ui::fetch`), the dialogs and the timers. |
| Screens | `screens/*.rs` | Each owns its state, its actions (the requests) and its view. Views never call the daemon; they call actions. |
| Lists | `chat.rs` | Conversations and announces through DUK's `Transport` and `ChatClient` (DUK `Controller`), reread whole and never patched. |
| Text field menu | `field_menu.rs` | Cut, Copy, Paste and Select All on a right click in a field, where the system draws no menu for it. |
| Adapter | `daemon.rs` | DUK `Transport` for the lists, plain JSON requests for everything else, and the `/ws` listener. All run on worker threads. |
| Look | `rem.rs`, `mdi.rs`, `fonts/`, `assets/` | REM tokens and surfaces, the Rajdhani and Chakra Petch fonts, Heroicons, and Material Design Icons. |

The rules the client follows:
- **The daemon owns the data.** A WebSocket event only triggers a fresh read.
- **No automatic retries:** a send, or any change, is never sent again on its own.
- **Drafts stay until the daemon takes them.**
- **States stay distinct:** a failure never shows as an empty list, and loading, empty, refused, failed and out of reach each look different.
- **Late answers are dropped:** a late answer never replaces a newer one.

## Build and run

You need:

- Rust 1.99.1. `rust-toolchain.toml` selects it.
- Read access to the private `FreeTAKTeam/DigitalRust` repository. `.cargo/config.toml` makes cargo fetch with the git CLI.
- A Vulkan driver. Mesa's lavapipe is enough for headless runs.
- On Linux, ALSA's development files for voice messages: `libasound2-dev` (Debian, Ubuntu, Raspberry Pi OS) or `alsa-lib-devel` (Fedora).

```bash
cd native/yara-rune
```

Against your running YARA (the default address is `127.0.0.1:9337`):

```bash
cargo run
```

Against another daemon:

```bash
cargo run -- --daemon 127.0.0.1:9441
```

The native client and the web UI can use the same daemon at the same time, as two browser tabs would. Don't start a second daemon on the same profile.

### Two disposable peers

`two-peers.sh` starts two throwaway daemons joined over loopback TCP. It uses `build/rust/reticulumd` (the daemon `package.sh` bundles), or the binary named by `RETICULUMD`. It prints both addresses and the exact commands for the window and the live tests.

```bash
bash two-peers.sh /tmp/yara-peers
```

### Headless renders and tests

Each screen and state has a scene that feeds recorded daemon answers and touches no daemon. `evidence.sh` renders all of them into `evidence/`.

```bash
cargo run -- --scene chat --snap /tmp/chat.png --settle
```

```bash
cargo test
```

```bash
bash evidence.sh
```

The two live tests need the peers from `two-peers.sh`:

- **Every screen loads:** every screen loads its data from a real daemon with no error.
- **Live exchange:** A sends to B through the native client. A reaches *Delivered*, and B's open conversation shows the message exactly once, brought in by the WebSocket event.

## Releases (YARA 2)

YARA 2 is developed on `main`; YARA 1.x (Electron) remains in the `v1.*` tags. The release notes are in `RELEASE-NOTES.md`.

`package.sh` assembles one folder per platform and wraps it:

| Platform | Install | Portable, one file | Built on |
|---|---|---|---|
| `linux-x64`, `linux-arm64` (Raspberry Pi OS 64-bit) | `.deb`, or `.tar.gz` with `install-linux.sh` | `.AppImage` | Linux |
| `windows-x64` | `-setup.exe` (`windows.nsi`) | `-portable.exe` (`windows.nsi`) | Linux, with `makensis` |
| `macos-arm64`, `macos-x64` | `.dmg` | the same app | GitHub's macOS runners |

Linux and Windows binaries are cross-built on Linux with `cargo zigbuild`. The daemon stays its own process in every format. Portable versions keep their data in a `YARA-data` folder beside the file if there is one (then on port 9338, so they never join the installed YARA's daemon), else in the usual YARA folder. The folder contains:
- the native client, built against glibc 2.35 with `cargo zigbuild`;
- on Linux, the start script (`yara-2.sh`), which checks the libraries and opens the client. The client starts the bundled daemon itself and stops it when it quits or restarts (on Linux also if the client crashes or is killed, via `setpriv --pdeathsig`);
- on Linux, `install-linux.sh` and the icons. It installs for the current user in `~/.local`, with a desktop entry named after the window's app id (`org.freetakteam.Yara2`), which is how GNOME shows the YARA icon;
- a `reticulumd` built from the pinned Fabric release (`scripts/fabric-ref.sh`) with YARA's patches, its tag and commit in `FABRIC_VERSION`;
- the web assets that daemon serves;
- every license.

The exact build commands for each platform are at the top of `package.sh`. Linux binaries need glibc 2.35 or newer (Debian 12, Raspberry Pi OS Bookworm, Ubuntu 22.04, and later) and ALSA's `libasound.so.2`, which desktops and Raspberry Pi OS install. Windows binaries import only Windows 10+ system DLLs.

```bash
bash package.sh windows-x64 /path/to/reticulumd.exe
```

## Pins and licenses

| What | Revision or source |
|---|---|
| Rune, rune-kit and the 8 patched forks | `c8424ac797a2a7097a3530607c9ecadef37deec6`, the revision DigitalRust qualified. `rune` is built with `native-file-dialog`: rfd over the XDG portal, no GTK. |
| DigitalRust (`digitalrust-core`, `digitalrust-client-core`) | `dfbb7c32ccaba9c8128b7928c82be57c8f7abae4` |
| Adapter | `ureq` 3 and `tungstenite` 0.29 on loopback, plus `serde_json`. `ureq` has rustls only for About's update check (GitHub). |
| Voice messages | `cpal` 0.18 (ALSA, WASAPI, CoreAudio), `codec2` 0.3 (LGPL-2.1 AND MIT; notice in `assets/licenses/`), `opus-pure` 0.2 (BSD-3-Clause). |
| Local time, profiles | `chrono` 0.4 (clock only) and `uuid` 1 |
| Attachments | `base64` 0.22 and `image` 0.25. Both were already in the tree through Rune. |
| Fonts | Rajdhani and Chakra Petch, SIL OFL 1.1 (`fonts/*-OFL.txt`). YARA's `.woff2` files were converted to TTF without changing the font data. |
| Icons | Material Design Icons from `@mdi/js` 7.4.47 (`assets/mdi.tsv`; Pictogrammers Free License in `assets/mdi-LICENSE`). Heroicons (MIT), as in the Vue app. |
| Daemon | Fabric (LXMF-rs) v0.23.0, `de0d7cf767086aa4515390f24f97613db112078d` (`scripts/fabric-ref.sh`), which includes the MeshChat history import, Backbone Client, peer icons, announce aspects and the path table, with YARA's four patches in `patches/`, applied by `scripts/apply-fabric-patches.sh` (`lxmf-rs-peer-names.patch` keeps contact names; `lxmf-rs-audio-send.patch` lets it send voice messages; `lxmf-rs-path-wait.patch` keeps a message sent just after start from failing before a path to the peer is found; `lxmf-rs-rch-opportunistic.patch` sends hub topic commands as a single packet). |
| Rust | 1.99.1 |

The Rune forks must sit in the root `[patch.crates-io]`, which is why this is its own Cargo workspace. Bump all ten pins together. DigitalRust is EPL-2.0 and is only a dependency here; no code is copied from it.

## Evidence (Linux x86_64, 2026-11-28)

| Check | Result | Where |
|---|---|---|
| Every screen renders | **Shown.** 21 scenes, from Messages through Profile icon. | `evidence/*.png` |
| Tests | **Shown.** 51 pass. They cover the adapter's mapping, every screen's flows through its controller, request bodies, mouse clicks raising the right action, controller refusals, keyboard paths and screen-reader names. | `evidence/tests.txt` |
| Live daemon | **Shown.** Every screen loads from a real daemon, and two peers exchange a message with live updates and no duplicate. | `evidence/live-test.txt` |
| The real window | **Shown with real input.** Under X11, injected mouse, keyboard and wheel events were used to open a conversation, type, send (delivered to the other peer), open Settings, the interface menu and the Add form, and scroll. | Run it yourself |
| Performance (issue #5) | **All targets met on Linux.** Frontend memory −84% idle (PSS), startup to usable chat −88%, frontend distribution −88% compressed, 60 FPS held while scrolling 2,000 messages. Windows was not measured. | [`evidence/bench/README.md`](evidence/bench/README.md) |
| Used by hand | **Shown on Linux, Windows and a Raspberry Pi 500** (2026-11-29). A person used the client on each and it works; on the Pi with CPU rendering (see Gaps). | — |
| Side by side | **Shown.** The packaged Electron YARA and the native client ran on one daemon; a rename in the native window appeared live in Electron. | `side-by-side.sh` |
| Screen reader exposure | **Shown over AT-SPI** (what Orca reads) for the chat screen. Peers, messages, delivery states, actions and composer are all named. Upper-case REM labels keep their natural-case names. | `evidence/atspi-tree-chat.txt`, `tree-chat.json` |
| No WebView, JavaScript runtime, GTK or Skia | **Shown** for Linux, Windows and macOS. The Linux binary links only libc and libm. | `evidence/dependencies.txt` |
| C compiled at build time | **Found.** `cc` is used by blake3, psm, stacker and, on Linux, wayland-backend. It is not a rendering engine. | `evidence/dependencies.txt` |
| Electron app and daemon unchanged | **Shown.** Nothing outside `native/` changed, except one pointer line in `docs/rust-poc.md`. | `git diff --stat` |

## Gaps

- **Not tested:**
  - Side by side with the Electron window. Only the shared API was checked.
  - A radio (RNode) path, and the write actions (add, import, delete) against a live daemon. They are tested with recorded answers only.
  - A real screen reader with a person.
  - macOS by a person, and Android. Windows and a Raspberry Pi 500 have been used by hand; their performance was not measured.
- **Raspberry Pi GPU:** with Mesa's `v3dv` driver (Pi 4/5) the window draws garbled on Wayland and loses glyphs on X11 ([#6](https://github.com/FreeTAKTeam/YARA/issues/6)). The start script therefore renders with Mesa's CPU driver (`WGPU_ADAPTER_NAME=llvmpipe`) when the V3D driver is loaded and llvmpipe is installed; about 1% of a core when idle. `YARA_GPU=1` tries the GPU anyway, and a `WGPU_ADAPTER_NAME` you set wins.
- **Voice messages:** Codec2 700C, 450 and 450PWB clips can't be played (the Rust codec2 lacks those modes); they can still be saved. As in MeshChat, a voice message is sent with a text. Playback and recording use the system's default sound devices.
- **Restart Now and identity changes** need YARA to run its bundled daemon (not `--daemon ADDR`, which only connects). A window opened on YARA 1.x's running daemon shows the restart note without the button.
- **Image re-encoding:** Low/Medium/High images are re-encoded as JPEG. The web build uses lossy WebP, which the `image` crate can't encode. Peers accept either.
- **Display name:** saved with `PATCH /api/v1/config`, not the WebSocket `config.set` the web build sends. The effect is the same.
- **History:** pages of 30 messages with "Load Previous" (`after_id`), not a virtualized list.
- **Sync button:** it doesn't spin while a sync started elsewhere is running.
- **Dialogs and menus:** Settings menus and the Import dialog draw over the content area, not the whole window. Number fields are text inputs.
- **Upstream to DigitalRust:**
  - `Transport` records can't carry nested fields (attachments), so message bodies go through plain requests.
  - There is no event-stream contract.
  - The REM theme and these widgets belong in a shared DUK Rune crate.
