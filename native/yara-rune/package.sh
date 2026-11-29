#!/usr/bin/env bash
# Packages the YARA 2 Linux x64 alpha: the native client, the yara-2 start script, a daemon and the
# web assets it serves, with every license. Usage:
#   bash package.sh RETICULUMD [NATIVE_BINARY]
# RETICULUMD: LXMF-rs 1e0e7ef1 built with YARA's patches (docs/rust-poc.md, "Run from source").
# NATIVE_BINARY: default the glibc 2.36 build. Both binaries are built that way so they run on Debian 12,
# Ubuntu 22.04 and newer; zig's sysroot lacks libxkbcommon/libbz2, so the linker gets a folder with only
# those, and does not check their own (newer) glibc needs, since the target system supplies them at run time:
#   mkdir -p target/zig-libs && ln -sf /usr/lib/x86_64-linux-gnu/libxkbcommon.so.0 target/zig-libs/libxkbcommon.so \
#     && ln -sf /usr/lib/x86_64-linux-gnu/libbz2.so.1.0 target/zig-libs/libbz2.so
#   export RUSTFLAGS="-L $PWD/target/zig-libs -C link-arg=-Wl,--allow-shlib-undefined"
#   cargo zigbuild --release --locked --target x86_64-unknown-linux-gnu.2.36 --target-dir target/zig
#   (in LXMF-rs:) cargo zigbuild --release --locked -p reticulumd --bin reticulumd --target x86_64-unknown-linux-gnu.2.36
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
daemon=${1:?usage: bash package.sh RETICULUMD [NATIVE_BINARY]}
native=${2:-$here/target/zig/x86_64-unknown-linux-gnu/release/yara-rune}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)
name="YARA-$version-linux-x64"
[ -f "$repo/public/index.html" ] || { echo "Build the frontend first (npm run build-frontend): the daemon serves public/" >&2; exit 1; }
out="$here/target/package"
rm -rf "${out:?}/$name" && mkdir -p "$out/$name/licenses"
install -m 755 "$native" "$out/$name/yara-rune"
install -m 755 "$daemon" "$out/$name/reticulumd"
install -m 755 "$here/yara-2.sh" "$out/$name/yara-2"
cp -r "$repo/public" "$out/$name/public"
cp "$repo/LICENSE" "$out/$name/licenses/YARA-LICENSE"
cp "$repo/build/rust/LICENSE-LXMF-rs" "$out/$name/licenses/LXMF-rs-LICENSE"
cp "$here"/fonts/*-OFL.txt "$here/assets/mdi-LICENSE" "$out/$name/licenses/"
cp "$here/RELEASE-NOTES.md" "$out/$name/README.md"
tar -C "$out" -czf "$out/$name.tar.gz" "$name"
(cd "$out" && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
echo "$out/$name.tar.gz"
