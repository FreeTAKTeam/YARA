#!/usr/bin/env bash
# Packages a YARA 2 build: the native client, the yara-2 start script, a daemon and the web assets it
# serves, with every license. Usage:
#   bash package.sh PLATFORM RETICULUMD [NATIVE_BINARY]
# PLATFORM: linux-x64, linux-arm64 (Raspberry Pi OS 64-bit), windows-x64, macos-arm64 or macos-x64.
# macOS bundles are built on a Mac (the yara-2-macos workflow): NATIVE_BINARY is then target/release/yara-rune.
# RETICULUMD: the latest Fabric release (`scripts/fabric-ref.sh`), LXMF-rs, built with YARA's patches
#   (`scripts/apply-fabric-patches.sh`; docs/rust-poc.md, "Run from source"), for PLATFORM. build/rust/FABRIC_VERSION
#   must hold "<tag> <commit>" of that build: it goes into the package.
#   Its meshchat-import (same build, --bin meshchat-import) must sit beside it: YARA 2's first start uses it
#   to bring a MeshChat identity and history in.
# NATIVE_BINARY: default this crate's `cargo zigbuild` output for PLATFORM (target/zig/<triple>/release).
#
# Every binary is cross-built with cargo zigbuild. Linux builds target glibc 2.36, so they run on
# Debian 12, Raspberry Pi OS Bookworm, Ubuntu 22.04 and newer. zig's sysroot has no libxkbcommon (and,
# on x64, no libbz2): the linker gets a folder holding only those, and does not check their own glibc
# needs, since the target system supplies them at run time (nothing from libxkbcommon ends up linked):
# Voice messages link ALSA (libasound.so.2, present on every Linux desktop and on Raspberry Pi OS): the
# same folder holds it, and a one-line alsa.pc tells alsa-sys's pkg-config probe to link it.
#   linux-x64:   mkdir -p target/zig-libs && ln -sf /usr/lib/x86_64-linux-gnu/libxkbcommon.so.0 target/zig-libs/libxkbcommon.so \
#                  && ln -sf /usr/lib/x86_64-linux-gnu/libbz2.so.1.0 target/zig-libs/libbz2.so \
#                  && ln -sf /usr/lib/x86_64-linux-gnu/libasound.so.2 target/zig-libs/libasound.so \
#                  && printf 'Name: alsa\nDescription: ALSA\nVersion: 1.2\nLibs: -lasound\nCflags:\n' > target/zig-libs/alsa.pc
#                PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_PATH=$PWD/target/zig-libs RUSTFLAGS="-L $PWD/target/zig-libs -C link-arg=-Wl,--allow-shlib-undefined" \
#                  cargo zigbuild --release --locked --target x86_64-unknown-linux-gnu.2.36 --target-dir target/zig
#   linux-arm64: (an arm64 libasound stand-in: every function and variable the x64 library exports, as empty stubs
#                 named libasound.so.2; the Pi's real library is used at run time)
#                mkdir -p target/zig-libs-arm64 && echo 'void yara_link_stub(void) {}' > target/zig-libs-arm64/stub.c \
#                  && zig cc -shared -target aarch64-linux-gnu.2.36 -o target/zig-libs-arm64/libxkbcommon.so target/zig-libs-arm64/stub.c \
#                  && nm -D --defined-only /usr/lib/x86_64-linux-gnu/libasound.so.2 | awk '$2=="T"{sub(/@.*/,"",$3); print "void " $3 "(void) {}"}
#                       $2=="D"||$2=="R"{sub(/@.*/,"",$3); print "char " $3 "[64];"}' | sort -u > target/zig-libs-arm64/asound-stub.c \
#                  && zig cc -shared -target aarch64-linux-gnu.2.36 -Wl,-soname,libasound.so.2 -o target/zig-libs-arm64/libasound.so target/zig-libs-arm64/asound-stub.c \
#                  && cp target/zig-libs/alsa.pc target/zig-libs-arm64/
#                PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_PATH=$PWD/target/zig-libs-arm64 RUSTFLAGS="-L $PWD/target/zig-libs-arm64 -C link-arg=-Wl,--allow-shlib-undefined" \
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
  macos-arm64 | macos-x64) triple=; exe= ;;
  *) echo "unknown platform $platform: linux-x64, linux-arm64, windows-x64, macos-arm64 or macos-x64" >&2; exit 1 ;;
esac
native=${3:-$here/target/${triple:+zig/$triple/}release/yara-rune$exe}
importer="$(dirname "$daemon")/meshchat-import$exe"
[ -x "$importer" ] || [ -f "$importer" ] || { echo "No meshchat-import beside $daemon: build it with the daemon (--bin meshchat-import)" >&2; exit 1; }
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)
name="YARA-$version-$platform"
[ -f "$repo/build/rust/FABRIC_VERSION" ] || { echo "Write build/rust/FABRIC_VERSION (\"<tag> <commit>\" of the daemon's Fabric build) first" >&2; exit 1; }
[ -f "$repo/public/index.html" ] || { echo "Build the frontend first (npm run build-frontend): the daemon serves public/" >&2; exit 1; }
out="$here/target/package"
rm -rf "${out:?}/$name" && mkdir -p "$out/$name/licenses"
if [[ "$platform" == macos-* ]]; then
  # YARA 2.app: the start script is the app's executable, beside the client and the daemon.
  app="$out/$name/YARA 2.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  install -m 755 "$native" "$app/Contents/MacOS/yara-rune"
  install -m 755 "$daemon" "$app/Contents/MacOS/reticulumd"
  install -m 755 "$importer" "$app/Contents/MacOS/meshchat-import"
  install -m 755 "$here/yara-2.sh" "$app/Contents/MacOS/yara-2"
  cp -r "$repo/public" "$app/Contents/Resources/public"
  iconset="$out/YARA.iconset"
  rm -rf "$iconset" && mkdir -p "$iconset"
  for px in 16 32 128 256 512; do
    sips -z $px $px "$here/assets/icons/yara-mac-1000.png" --out "$iconset/icon_${px}x${px}.png" > /dev/null
    sips -z $((px * 2)) $((px * 2)) "$here/assets/icons/yara-mac-1000.png" --out "$iconset/icon_${px}x${px}@2x.png" > /dev/null
  done
  iconutil -c icns "$iconset" -o "$app/Contents/Resources/YARA.icns"
  cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>YARA 2</string>
  <key>CFBundleDisplayName</key><string>YARA 2</string>
  <key>CFBundleIdentifier</key><string>org.freetakteam.yara2</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleExecutable</key><string>yara-2</string>
  <key>CFBundleIconFile</key><string>YARA</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
  # Unsigned by a developer: an ad-hoc signature, which Apple Silicon needs to run the binaries at all.
  codesign --force --deep --sign - "$app"
  cp "$repo/LICENSE" "$out/$name/licenses/YARA-LICENSE"
  cp "$repo/build/rust/LICENSE-LXMF-rs" "$out/$name/licenses/LXMF-rs-LICENSE"
  cp "$here"/fonts/*-OFL.txt "$here/assets/mdi-LICENSE" "$here"/assets/licenses/* "$out/$name/licenses/"
  cp "$here/RELEASE-NOTES.md" "$out/$name/README.md"
  cp "$repo/build/rust/FABRIC_VERSION" "$out/$name/"
  file="$name.zip"
  rm -f "$out/$file" && ditto -c -k --keepParent "$out/$name" "$out/$file"
  (cd "$out" && shasum -a 256 "$file" > "$file.sha256")
  echo "$out/$file"
  exit 0
fi
install -m 755 "$native" "$out/$name/yara-rune$exe"
install -m 755 "$daemon" "$out/$name/reticulumd$exe"
install -m 755 "$importer" "$out/$name/meshchat-import$exe"
if [ -n "$exe" ]; then
  cp "$here/yara-2.cmd" "$out/$name/"
else
  install -m 755 "$here/yara-2.sh" "$out/$name/yara-2"
  install -m 755 "$here/install-linux.sh" "$out/$name/install-linux.sh"
  mkdir -p "$out/$name/icons" && cp "$here"/assets/icons/*.png "$out/$name/icons/"
fi
cp -r "$repo/public" "$out/$name/public"
cp "$repo/LICENSE" "$out/$name/licenses/YARA-LICENSE"
cp "$repo/build/rust/LICENSE-LXMF-rs" "$out/$name/licenses/LXMF-rs-LICENSE"
cp "$here"/fonts/*-OFL.txt "$here/assets/mdi-LICENSE" "$here"/assets/licenses/* "$out/$name/licenses/"
cp "$here/RELEASE-NOTES.md" "$out/$name/README.md"
cp "$repo/build/rust/FABRIC_VERSION" "$out/$name/"
if [ -n "$exe" ]; then
  file="$name.zip"
  rm -f "$out/$file" && (cd "$out" && zip -qr "$file" "$name")
else
  file="$name.tar.gz"
  tar -C "$out" -czf "$out/$file" "$name"
fi
(cd "$out" && sha256sum "$file" > "$file.sha256")
echo "$out/$file"
