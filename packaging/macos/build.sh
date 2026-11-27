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

# The same icon with a dark appearance, as an asset catalog compiled into
# Assets.car (needs Xcode for actool). Info.plist names it with
# CFBundleIconName; macOS versions without dark icons use atc.icns.
xcassets=dist/atc.xcassets
appiconset=$xcassets/AppIcon.appiconset
rm -rf "$xcassets"
mkdir -p "$appiconset"
printf '{"info":{"version":1,"author":"xcode"}}\n' >"$xcassets/Contents.json"
images=
for s in 16 32 128 256 512; do
	for scale in 1 2; do
		px=$((s * scale))
		for variant in light dark; do
			if [ "$variant" = dark ]; then
				src="$png/atc-dark-$px.png"
				name="dark-${s}x${s}@${scale}x.png"
				appearance=',"appearances":[{"appearance":"luminosity","value":"dark"}]'
			else
				src="$png/atc-$px.png"
				name="${s}x${s}@${scale}x.png"
				appearance=
			fi
			cp "$src" "$appiconset/$name"
			images="$images${images:+,}{\"idiom\":\"mac\",\"size\":\"${s}x${s}\",\"scale\":\"${scale}x\",\"filename\":\"$name\"$appearance}"
		done
	done
done
printf '{"images":[%s],"info":{"version":1,"author":"xcode"}}\n' "$images" >"$appiconset/Contents.json"
xcrun actool "$xcassets" --compile "$app/Contents/Resources" --platform macosx \
	--minimum-deployment-target 11.0 --app-icon AppIcon \
	--output-partial-info-plist dist/atc-assets.plist >/dev/null
rm -rf "$xcassets" dist/atc-assets.plist

swiftc -O "$here/main.swift" -o "$app/Contents/MacOS/atc-shim"
cargo build --locked --release -p atc
cp target/release/atc "$app/Contents/MacOS/atc"
codesign --force --deep --sign - "$app"
echo "built $app"
