# YARA native shell (experimental)

This is an opt-in native Rust frontend for YARA, built on [Rune](https://github.com/anomalyco/rune) through the Dionysus UI Kit (DUK) client contracts from DigitalRust. It is the renderer qualification experiment of [issue #2](https://github.com/FreeTAKTeam/YARA/issues/2), not a commitment to Rune and not a replacement for the app.

The Electron/Vue app is still the YARA you install and use. This folder is not packaged and changes nothing outside itself.

The shell opens a window with the Yara theme (DUK §5, on REM Night ops): a conversation pane with search, a message pane, a composer and a status line. It does not talk to the daemon yet; that is [issue #3](https://github.com/FreeTAKTeam/YARA/issues/3). Until then it says so, and Send keeps your draft and reports that nothing was sent.

## Build and run

You need:

- Rust 1.99.1. `rust-toolchain.toml` selects it, and rustup installs it on first use.
- Read access to the private `FreeTAKTeam/DigitalRust` repository through your git credentials. `.cargo/config.toml` makes cargo fetch with the git CLI.
- A Vulkan driver. Mesa's lavapipe is enough for headless runs.

```bash
cd native/yara-rune
```

```bash
cargo run
```

Render without a window, to a PNG and an AccessKit tree:

```bash
cargo run -- --scene not-sent --snap /tmp/not-sent.png --tree /tmp/tree.json --settle
```

The scenes are `draft` (text typed in the composer) and `not-sent` (Send pressed). With no `--scene` you get the starting state.

Run the tests, then regenerate everything in `evidence/`:

```bash
cargo test
```

```bash
bash evidence.sh
```

## Fallback

Use the app as before: a release build, or from source as in [Run from source](../../docs/rust-poc.md#run-from-source) (`./scripts/run-rust-poc.sh` or `npm run electron:rust-poc`). Nothing in this folder is involved, and deleting it removes the experiment completely.

## Pins

| What | Revision |
|---|---|
| Rune, rune-kit and the 8 patched forks | `c8424ac797a2a7097a3530607c9ecadef37deec6`, the revision DigitalRust qualified in `clients/dionysus-rune-spike/PHASE0.md` |
| DigitalRust (`digitalrust-core`, `digitalrust-client-core`) | `dfbb7c32ccaba9c8128b7928c82be57c8f7abae4` (main) |
| Rust | 1.99.1 |

The forks are winit, sctk-adwaita, parley_engine, wgpu-hal, naga, accesskit_windows, accesskit_macos and accesskit_atspi_common. They must sit in the root `[patch.crates-io]`, which is why this is a separate Cargo workspace with its own `Cargo.lock`. Bump all ten pins together.

Features: rune-kit is built with `default-features = false`, and rune with its defaults.

Licenses: Rune is MIT or Apache-2.0, and DigitalRust is EPL-2.0. It is used as a dependency here, and no code is copied from it.

## Evidence (Linux x86_64, 2026-11-28)

| Check | Result | Where |
|---|---|---|
| Builds with pinned dependencies and shows a Rune/DUK shell | **Shown.** `cargo build --locked`. The window opens on Wayland. | `evidence/shell.png`, `draft.png`, `not-sent.png` |
| Uses DUK's public contracts | **Shown.** The view only emits a `Gesture`. `ChatClient` implements `digitalrust_client_core::controller::Controller` and raises the `send_message` action. Nothing Rune-specific crosses that contract. | `src/main.rs`, test `the_controller_raises_send_message_with_the_draft` |
| No WebView, JavaScript runtime, GTK or Skia | **Shown** for Linux x86_64, Windows MSVC and macOS arm64, using `cargo tree`. The Linux binary links only libc and libm; GPU and windowing libraries load at run time (OS boundary). | `evidence/dependencies.txt`, `crates-*.txt` |
| C compiled at build time | **Found.** `cc` is a build dependency of blake3, psm and stacker, and on Linux also wayland-backend. This contradicts PHASE0's "no `cc` crate anywhere". It is not a rendering engine. | `evidence/dependencies.txt` |
| Keyboard | **Shown.** Tab goes Search, then Message, then Send, then wraps. Typing and Return on Send work with keys alone. An empty draft disables Send, and Send then takes no focus. | `evidence/tests.txt` |
| Screen reader exposure | **Shown over AT-SPI** (the interface Orca uses), on a private bus. Headings, named entries, the Send button and the status line are all exposed. The status line is a polite live region. | `evidence/atspi-tree-shell.txt`, `tree-*.json` |
| Electron app and daemon unchanged | **Shown.** No file outside `native/` changed except a pointer in `docs/rust-poc.md`. | `git diff --stat` |

The AT-SPI tree came from DigitalRust's probe, run on an isolated D-Bus and Xvfb:

```bash
dbus-run-session -- bash ../DigitalRust/clients/dionysus-rune-spike/a11y_probe.sh "$PWD/target/debug/yara-rune"
```

## Gaps

- **No real screen-reader check.** It needs a person using Orca, NVDA/Narrator or VoiceOver.
- **Windows, macOS, Android and Raspberry Pi** were not built or run. Only the dependency trees were resolved. Windows comes first, for the benchmark in [issue #5](https://github.com/FreeTAKTeam/YARA/issues/5).
- **Theme**
  - The REM fonts (Rajdhani, Chakra Petch) are not loaded. YARA ships them only as `.woff2`, and Rune takes font files in `AppSpec::fonts`, so the shell uses Rune's Inter.
  - The primary action's cyan gradient is a solid accent.
  - There is no backdrop blur, which DUK §5 drops anyway.
- **No reusable DUK Rune theme or widget crate in DigitalRust.** The Yara `Kit` is defined here, the same way DigitalRust's own Rune client defines its Dafrion theme. That theme and the chat widgets belong upstream once there is a place for them, rather than becoming a YARA-only kit.
- **No daemon connection, history or live events yet.** That is issue #3.
