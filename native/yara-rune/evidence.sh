#!/usr/bin/env bash
# Regenerates evidence/ headless (no window): screenshots, the AccessKit tree, tests and the dependency check.
# Needs a Vulkan device (lavapipe is enough). Run from anywhere: bash evidence.sh
set -euo pipefail
cd "$(dirname "$0")"
e=evidence
cargo build --locked
app=target/debug/yara-rune
snap() { env -u DISPLAY -u WAYLAND_DISPLAY "$app" "$@" --settle > /dev/null; }
rm -f $e/*.png $e/tree-*.json
# Every scene the app registers (`--scene NAME`), one PNG each; the chat also as an AccessKit tree.
for sc in $(grep -oE '^    \("[a-z0-9-]+"' src/scenes.rs | tr -d ' ("'); do snap --scene "$sc" --snap "$e/$sc.png"; done
snap --scene chat --snap $e/chat.png --tree $e/tree-chat.json
cargo test --locked 2>&1 | grep -E '^test |test result' > $e/tests.txt

# Prohibited engines (issue #2): no WebView, JavaScript runtime, GTK or Skia, per target.
for t in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-apple-darwin; do
  cargo tree --locked -e normal,build --target "$t" --prefix none --format '{p}' | sed 's/ (\*)//; s/ (proc-macro)//' | sort -u > "$e/crates-$t.txt"
  bad=$(grep -E -i '^(wry|webkit|webview|tao|gtk|gdk|glib|cairo|skia|v8|deno|boa_engine|quickjs|rquickjs|servo|cef) ' "$e/crates-$t.txt" || true)
  # Not an engine, but C/assembly compiled at build time: name who needs it.
  native=$(cargo tree --locked -e normal,build --target "$t" -i cc --depth 1 --prefix none --format '{p}' 2>/dev/null | grep -v '^cc ' | sort -u | tr '\n' ',' || true)
  echo "$t: $(wc -l < "$e/crates-$t.txt") crates; prohibited engines: ${bad:-none}; cc build scripts for: ${native:-none}"
done | tee $e/dependencies.txt
ldd "$app" | sed 's/ (0x[0-9a-f]*)//' >> $e/dependencies.txt
