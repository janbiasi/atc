#!/bin/sh
# Builds atc.app (UNTESTED). Run on a Mac with Xcode command line tools:
#   ./build/package/macos/build.sh && cp -R dist/atc.app ~/Applications/
# Then open it once and pick "atc" in System Settings > Desktop & Dock >
# Default web browser.
set -eu
cd "$(dirname "$0")/../../.."
here=build/package/macos
app=dist/atc.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$here/Info.plist" "$app/Contents/Info.plist"
swiftc -O "$here/main.swift" -o "$app/Contents/MacOS/atc-shim"
go build -o "$app/Contents/MacOS/atc" ./cmd/atc
codesign --force --deep --sign - "$app"
echo "built $app"
