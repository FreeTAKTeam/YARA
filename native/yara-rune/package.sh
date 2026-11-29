#!/usr/bin/env bash
# Packages a YARA 2 alpha: the native client, the yara-2 start script, a daemon and the web assets it
# serves, with every license. Usage:
#   bash package.sh PLATFORM RETICULUMD [NATIVE_BINARY]
# PLATFORM: linux-x64, linux-arm64 (Raspberry Pi OS 64-bit) or windows-x64.
# RETICULUMD: LXMF-rs 1e0e7ef1 built with YARA's patches (docs/rust-poc.md, "Run from source"), for PLATFORM.
# NATIVE_BINARY: default this crate's `cargo zigbuild` output for PLATFORM (target/zig/<triple>/release).
#
# Every binary is cross-built with cargo zigbuild. Linux builds target glibc 2.36, so they run on
# Debian 12, Raspberry Pi OS Bookworm, Ubuntu 22.04 and newer. zig's sysroot has no libxkbcommon (and,
# on x64, no libbz2): the linker gets a folder holding only those, and does not check their own glibc
# needs, since the target system supplies them at run time (nothing from libxkbcommon ends up linked):
#   linux-x64:   mkdir -p target/zig-libs && ln -sf /usr/lib/x86_64-linux-gnu/libxkbcommon.so.0 target/zig-libs/libxkbcommon.so \
#                  && ln -sf /usr/lib/x86_64-linux-gnu/libbz2.so.1.0 target/zig-libs/libbz2.so
#                RUSTFLAGS="-L $PWD/target/zig-libs -C link-arg=-Wl,--allow-shlib-undefined" \
#                  cargo zigbuild --release --locked --target x86_64-unknown-linux-gnu.2.36 --target-dir target/zig
#   linux-arm64: mkdir -p target/zig-libs-arm64 && echo 'void yara_link_stub(void) {}' > target/zig-libs-arm64/stub.c \
#                  && zig cc -shared -target aarch64-linux-gnu.2.36 -o target/zig-libs-arm64/libxkbcommon.so target/zig-libs-arm64/stub.c
#                RUSTFLAGS="-L $PWD/target/zig-libs-arm64 -C link-arg=-Wl,--allow-shlib-undefined" \
#                  cargo zigbuild --release --locked --target aarch64-unknown-linux-gnu.2.36 --target-dir target/zig
#   windows-x64: cargo zigbuild --release --locked --target x86_64-pc-windows-gnu --target-dir target/zig
# The daemon, in LXMF-rs, with the same RUSTFLAGS for Linux (bzip2 is compiled in on arm64):
#   cargo zigbuild --release --locked -p reticulumd --bin reticulumd --target <the same target>
#   (windows-x64 also needs CFLAGS_x86_64_pc_windows_gnu="-Wno-error=date-time -Wno-date-time" for mimalloc)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
platform=${1:?usage: bash package.sh PLATFORM RETICULUMD [NATIVE_BINARY]}
daemon=${2:?usage: bash package.sh PLATFORM RETICULUMD [NATIVE_BINARY]}
case "$platform" in
  linux-x64) triple=x86_64-unknown-linux-gnu; exe= ;;
  linux-arm64) triple=aarch64-unknown-linux-gnu; exe= ;;
  windows-x64) triple=x86_64-pc-windows-gnu; exe=.exe ;;
  *) echo "unknown platform $platform: linux-x64, linux-arm64 or windows-x64" >&2; exit 1 ;;
esac
native=${3:-$here/target/zig/$triple/release/yara-rune$exe}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)
name="YARA-$version-$platform"
[ -f "$repo/public/index.html" ] || { echo "Build the frontend first (npm run build-frontend): the daemon serves public/" >&2; exit 1; }
out="$here/target/package"
rm -rf "${out:?}/$name" && mkdir -p "$out/$name/licenses"
install -m 755 "$native" "$out/$name/yara-rune$exe"
install -m 755 "$daemon" "$out/$name/reticulumd$exe"
if [ -n "$exe" ]; then
  cp "$here/yara-2.cmd" "$here/yara-2.ps1" "$out/$name/"
else
  install -m 755 "$here/yara-2.sh" "$out/$name/yara-2"
fi
cp -r "$repo/public" "$out/$name/public"
cp "$repo/LICENSE" "$out/$name/licenses/YARA-LICENSE"
cp "$repo/build/rust/LICENSE-LXMF-rs" "$out/$name/licenses/LXMF-rs-LICENSE"
cp "$here"/fonts/*-OFL.txt "$here/assets/mdi-LICENSE" "$out/$name/licenses/"
cp "$here/RELEASE-NOTES.md" "$out/$name/README.md"
if [ -n "$exe" ]; then
  file="$name.zip"
  rm -f "$out/$file" && (cd "$out" && zip -qr "$file" "$name")
else
  file="$name.tar.gz"
  tar -C "$out" -czf "$out/$file" "$name"
fi
(cd "$out" && sha256sum "$file" > "$file.sha256")
echo "$out/$file"
