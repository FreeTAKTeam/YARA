# YARA native client prototype (experimental)

This is an opt-in native Rust frontend for YARA, built on [Rune](https://github.com/anomalyco/rune) through the Dionysus UI Kit (DUK) client contracts from DigitalRust. It covers the trial in issues [#2](https://github.com/FreeTAKTeam/YARA/issues/2) (shell), [#3](https://github.com/FreeTAKTeam/YARA/issues/3) (daemon adapter) and the core of [#4](https://github.com/FreeTAKTeam/YARA/issues/4) (chat screen). It is not a commitment to Rune and not a replacement for the app.

The Electron/Vue app is still the YARA you install and use. This folder is not packaged and changes nothing outside itself.

It is one chat-first window, in the Yara theme (DUK §5, on REM Night ops), that connects to the same daemon and the same loopback REST/WebSocket API the Electron app uses. The window has:

- **Conversations**, with a search over the peers already loaded, and a "Heard nearby" section listing announced peers you haven't talked to yet.
- **The message history** of the open conversation, with a delivery state on every message.
- **A composer** for sending text.
- **The daemon's status:** connecting, connected, or out of reach since a given time.

## How it is built

| Part | File | What it does |
|---|---|---|
| View | `src/main.rs` | Draws the window. Every press becomes a `Gesture` on `ChatClient`. The view never calls an endpoint or decides what an answer means. |
| Controller and state | `src/chat.rs` | Turns each gesture into one call. It keeps each answer apart: data, empty, refused, failed, or out of reach. |
| Adapter | `src/daemon.rs` | Implements DUK's `Transport` for the daemon's API on a worker thread (blocking HTTP). A second thread listens on `/ws`. |

The rules the client follows:

- **The daemon owns all message state.** A WebSocket event (`lxmf.delivery` or `lxmf_message_*`) only triggers a fresh read. The client never patches messages itself, so it can't show a duplicate.
- **After a reconnect, everything is read again.**
- **A late answer never replaces a newer one.**
- **Delivery wording follows the daemon's state.** A successful local POST shows as *Queued*. *Sent*, *Delivered* and *Failed* appear only when the daemon reports them.
- **No automatic retries of a send.** If a send is refused, fails, or gets no answer, the draft stays. A missing answer says the message may or may not be queued.
- **Earlier data stays visible while the daemon is out of reach**, marked with the time it was received. A failure is never shown as an empty list.

## Build and run

You need:

- Rust 1.99.1. `rust-toolchain.toml` selects it, and rustup installs it on first use.
- Read access to the private `FreeTAKTeam/DigitalRust` repository through your git credentials. `.cargo/config.toml` makes cargo fetch with the git CLI.
- A Vulkan driver. Mesa's lavapipe is enough for headless runs.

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

Only one writer should use a profile at a time. The native client and the Electron UI can both talk to the same daemon, as two browser tabs would. Don't start a second daemon on the same profile.

### Two disposable peers

To try it without your real profile, `two-peers.sh` starts two throwaway daemons in a folder you name, joined over loopback TCP. It uses the `reticulumd` from the Electron build (`dist/linux-unpacked`), or the binary named by `RETICULUMD`. It also needs the built frontend in `public/`, which the daemon serves. It prints both addresses and the exact commands for the window and the live test.

```bash
bash two-peers.sh /tmp/yara-peers
```

Then open one window per peer:

```bash
cargo run -- --daemon 127.0.0.1:9441
```

```bash
cargo run -- --daemon 127.0.0.1:9442
```

### Headless renders and tests

Render a scene without a window, to a PNG and an AccessKit tree. The scenes are `list`, `chat`, `empty`, `loading`, `out-of-reach` and `failed-send`; each feeds the client recorded daemon answers and touches no daemon.

```bash
cargo run -- --scene chat --snap /tmp/chat.png --tree /tmp/tree.json --settle
```

```bash
cargo test
```

```bash
bash evidence.sh
```

The live test needs the two peers running, and takes its addresses from the line `two-peers.sh` prints. It sends from A to B through the native client. It checks that A reaches *Delivered*, and that B's open conversation shows the message exactly once, brought in by the WebSocket event alone.

## Fallback

Use the app as before: a release build, or from source as in [Run from source](../../docs/rust-poc.md#run-from-source) (`./scripts/run-rust-poc.sh` or `npm run electron:rust-poc`). Nothing in this folder is involved, and deleting it removes the experiment completely.

## Pins

| What | Revision |
|---|---|
| Rune, rune-kit and the 8 patched forks | `c8424ac797a2a7097a3530607c9ecadef37deec6`, the revision DigitalRust qualified in `clients/dionysus-rune-spike/PHASE0.md` |
| DigitalRust (`digitalrust-core`, `digitalrust-client-core`) | `dfbb7c32ccaba9c8128b7928c82be57c8f7abae4` (main) |
| Adapter | `ureq` 3 (HTTP, no TLS), `tungstenite` 0.29 (WebSocket, no TLS), `serde_json` |
| Daemon | The `reticulumd` bundled with the Electron build. Its API is unchanged and untouched. |
| Rust | 1.99.1 |

The forks are winit, sctk-adwaita, parley_engine, wgpu-hal, naga, accesskit_windows, accesskit_macos and accesskit_atspi_common. They must sit in the root `[patch.crates-io]`, which is why this is a separate Cargo workspace with its own `Cargo.lock`. Bump all ten pins together.

Features: rune-kit and the adapter crates are built with `default-features = false`, so there is no TLS stack. Rune is built with its defaults.

Licenses: Rune is MIT or Apache-2.0, and DigitalRust is EPL-2.0. It is used as a dependency here, and no code is copied from it.

## Evidence (Linux x86_64, 2026-11-28)

| Check | Result | Where |
|---|---|---|
| Builds and runs | **Shown.** `cargo build --locked`. The window ran against a live daemon, both under Xvfb and on Wayland. | `evidence/live-before.png`, `live-after.png` |
| Two peers exchange text through the native client | **Shown.** A sends, A shows *Delivered*, and B's open conversation gets the message from the WebSocket event, once. Run against fresh profiles made by `two-peers.sh`. | `evidence/live-test.txt`, test `two_daemons_exchange_text_with_live_updates` |
| Works alongside the Electron app | **Shown at the API level.** Messages sent with curl, in the same request shape the Vue UI uses, appeared in the native window. Both clients are served by the same daemon. | `live-after.png` (conversation marked unread by B's message) |
| Distinct states | **Shown.** Loading, empty, a failure that is not an empty list, out of reach with earlier data and its time, a lost send that keeps the draft and isn't retried, a refused send that keeps the draft, and a late answer ignored. | `evidence/*.png`, `tests.txt` |
| Separation of view, controller and adapter | **Shown.** The view raises gestures only. `ChatClient` implements DUK's `Controller`, and the adapter implements DUK's `Transport`. | `src/`, test `the_controller_raises_send_message_for_the_selected_peer` |
| No WebView, JavaScript runtime, GTK or Skia | **Shown** for Linux x86_64, Windows MSVC and macOS arm64, using `cargo tree`. The Linux binary links only libc and libm. | `evidence/dependencies.txt`, `crates-*.txt` |
| C compiled at build time | **Found.** `cc` is a build dependency of blake3, psm and stacker, and on Linux also wayland-backend. This contradicts PHASE0's "no `cc` crate anywhere". It is not a rendering engine. | `evidence/dependencies.txt` |
| Keyboard | **Shown.** Tab goes Search, then each conversation and nearby peer, then Message, then Send. Return opens a peer. An empty draft disables Send. | `evidence/tests.txt` |
| Screen reader exposure | **Shown over AT-SPI** (the interface Orca uses), on a private bus. You get the connection status, every peer and its unread state, each message with its time and delivery state, and the composer. Status lines are polite live regions. | `evidence/atspi-tree-chat.txt`, `tree-chat.json` |
| Electron app and daemon unchanged | **Shown.** No file outside `native/` changed except a pointer in `docs/rust-poc.md`. | `git diff --stat` |

The AT-SPI tree came from DigitalRust's probe, run on an isolated D-Bus and Xvfb, with a two-line wrapper that runs `target/debug/yara-rune --scene chat`:

```bash
dbus-run-session -- bash ../DigitalRust/clients/dionysus-rune-spike/a11y_probe.sh WRAPPER
```

## Gaps

- **Not tested yet:**
  - The interoperability check with the real Electron window side by side. It was only checked through the same API calls.
  - A radio (RNode) path, and a real screen reader with a person: Orca, NVDA/Narrator or VoiceOver.
  - Windows, macOS, Android and Raspberry Pi. Only their dependency trees were resolved. Windows comes first, for the benchmark in [issue #5](https://github.com/FreeTAKTeam/YARA/issues/5).
- **History:** the newest 100 messages only, no paging and no virtualized list (marked `shortcut:` in `daemon.rs`).
- **Not in this prototype from #4:** peer details, spring transitions, reduced-motion mode, responsive panels, attachments, and marking a conversation as read.
- **Messages are sent "direct" only.** There is no propagation-node fallback.
- **Theme**
  - The REM fonts (Rajdhani, Chakra Petch) are not loaded. YARA ships them only as `.woff2`, and Rune takes font files in `AppSpec::fonts`, so the window uses Rune's Inter.
  - The primary action's cyan gradient is a solid accent.
- **Times are shown in UTC.** The local time zone isn't read.
- **The adapter maps the MeshChat API onto `Transport`'s CRUD shape.** Live events arrive outside `Transport`, because `digitalrust-client-core` has no event-stream contract. That gap, the Yara theme and the chat widgets should go upstream to DigitalRust rather than becoming a YARA-only kit.
