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
mkdir -p "$app/Contents/MacOS"
cp "$here/Info.plist" "$app/Contents/Info.plist"
swiftc -O "$here/main.swift" -o "$app/Contents/MacOS/atc-shim"
cargo build --locked --release -p atc
cp target/release/atc "$app/Contents/MacOS/atc"
codesign --force --deep --sign - "$app"
echo "built $app"
