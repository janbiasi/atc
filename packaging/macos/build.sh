#!/bin/sh
# Builds atc.app (UNTESTED). Run on a Mac, in the devenv shell, with the
# Xcode command line tools installed:
#   make macos-app && cp -R dist/atc.app ~/Applications/
# Then open it once and pick "atc" in System Settings > Desktop & Dock >
# Default web browser.
set -eu
cd "$(dirname "$0")/../.."
here=packaging/macos
app=dist/atc.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$here/Info.plist" "$app/Contents/Info.plist"

# App icon: `make macos-app` runs `make icons` first; iconutil packs those
# PNGs (rendered from assets/icon/atc.svg) into .icns.
png=assets/icon/png
iconset=dist/atc.iconset
rm -rf "$iconset"
mkdir -p "$iconset"
for s in 16 32 128 256 512; do
	cp "$png/atc-$s.png" "$iconset/icon_${s}x${s}.png"
	cp "$png/atc-$((s * 2)).png" "$iconset/icon_${s}x${s}@2x.png"
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/atc.icns"
rm -rf "$iconset"

swiftc -O "$here/main.swift" -o "$app/Contents/MacOS/atc-shim"
cargo build --locked --release -p atc
cp target/release/atc "$app/Contents/MacOS/atc"
codesign --force --deep --sign - "$app"
echo "built $app"
