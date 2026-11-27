#!/bin/sh
# Installs or updates atc from its GitHub releases.
#
#   curl -fsSL https://github.com/janbiasi/atc/releases/latest/download/install.sh | sh
#
# Options:
#   --update   update an existing install; skip registering atc as the
#              default browser (`atc update` runs this)
#   --check    only report whether an update is available
#
# Environment:
#   ATC_VERSION   release to install, e.g. v0.2.0 (default: the latest)
#   ATC_BIN_DIR   where the atc command goes (default: ~/.local/bin)
#   ATC_APP_DIR   macOS: where atc.app goes (default: ~/Applications)
#   ATC_NO_REGISTER=1  don't make atc the default browser after installing
#   ATC_NO_ATTESTATION=1  skip the build attestation check (see below)
#
# Linux gets a static binary; macOS (Apple Silicon) gets atc.app plus an
# `atc` symlink. Downloads are checked against the release's SHA256SUMS and,
# when gh is installed and logged in, against the build attestation that the
# release workflow signed. Files are swapped in with a rename, so a failed run
# leaves the old install.
#
# Everything runs from main, called on the last line, so a download cut off
# halfway through runs nothing.

set -eu

say() { printf 'atc-install: %s\n' "$*"; }
die() { printf 'atc-install: error: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "this needs $1"; }

usage() {
	sed -n '2,22s/^# \{0,1\}//p' "$0" 2>/dev/null || true
}

# Prints the release target for this machine, e.g. x86_64-unknown-linux-musl.
# ATC_TARGET overrides it (used by the tests).
detect_target() {
	if [ -n "${ATC_TARGET:-}" ]; then
		echo "$ATC_TARGET"
		return
	fi
	arch=$(uname -m)
	case $arch in
		x86_64 | amd64) arch=x86_64 ;;
		aarch64 | arm64) arch=aarch64 ;;
		*) die "unsupported CPU: $arch" ;;
	esac
	case $(uname -s) in
		Linux) echo "$arch-unknown-linux-musl" ;;
		Darwin)
			[ "$arch" = aarch64 ] || die "only Apple Silicon Macs are supported for now"
			echo "aarch64-apple-darwin"
			;;
		*) die "unsupported OS: $(uname -s)" ;;
	esac
}

fetch() {
	curl --proto '=https,file' --tlsv1.2 -fsSL "$1" -o "$2" || die "download failed: $1"
}

# The tag of the latest release, resolved from GitHub's /releases/latest
# redirect so no API token or JSON parsing is needed.
latest_tag() {
	url=$(curl --proto '=https' --tlsv1.2 -fsSLI -o /dev/null -w '%{url_effective}' \
		"https://github.com/$repo/releases/latest") || die "cannot reach GitHub"
	tag=${url##*/}
	case $tag in
		v[0-9]*) echo "$tag" ;;
		*) die "no release found for $repo" ;;
	esac
}

sha256() {
	if command -v sha256sum >/dev/null 2>&1; then
		sha256sum "$1" | cut -d' ' -f1
	elif command -v shasum >/dev/null 2>&1; then
		shasum -a 256 "$1" | cut -d' ' -f1
	else
		die "this needs sha256sum or shasum"
	fi
}

# Checks $1 against the build provenance attestation that release.yml signed
# for this tag. The checksum only proves the download matches SHA256SUMS,
# which sits in the same release; the attestation proves this repository's
# release workflow built it. It needs gh, new enough and logged in; without
# that, the checksum is the only check.
verify_attestation() {
	[ -z "${ATC_NO_ATTESTATION:-}" ] || return 0
	skip="checked the SHA256 checksum only"
	if ! command -v gh >/dev/null 2>&1; then
		say "gh not found; $skip"
		return 0
	fi
	for flag in --signer-workflow --source-ref --deny-self-hosted-runners; do
		if ! gh attestation verify --help 2>/dev/null | grep -q -- "$flag"; then
			say "gh is too old to verify build attestations; $skip"
			return 0
		fi
	done
	rc=0
	gh attestation verify "$1" --repo "$repo" \
		--signer-workflow "$repo/.github/workflows/release.yml" \
		--source-ref "refs/tags/$tag" --deny-self-hosted-runners \
		>/dev/null 2>"$tmp/gh.err" || rc=$?
	case $rc in
		0) say "verified the build attestation" ;;
		# gh's exit code for "not logged in".
		4) say "gh isn't logged in; $skip" ;;
		*)
			cat "$tmp/gh.err" >&2
			die "build attestation check failed for $asset; nothing was changed
  (if gh can't reach GitHub or Sigstore, ATC_NO_ATTESTATION=1 skips this check)"
			;;
	esac
}

installed_version() {
	if [ -x "$bin_dir/atc" ]; then
		"$bin_dir/atc" version 2>/dev/null | awk '{ print $2 }'
	fi
}

install_binary() {
	mkdir -p "$bin_dir"
	cp "$tmp/atc" "$bin_dir/.atc.new.$$"
	chmod 755 "$bin_dir/.atc.new.$$"
	mv -f "$bin_dir/.atc.new.$$" "$bin_dir/atc"
}

install_app() {
	mkdir -p "$app_dir" "$bin_dir"
	rm -rf "$app_dir/.atc.app.new" "$app_dir/.atc.app.old"
	mv "$tmp/atc.app" "$app_dir/.atc.app.new"
	if [ -e "$app_dir/atc.app" ]; then
		mv "$app_dir/atc.app" "$app_dir/.atc.app.old"
	fi
	mv "$app_dir/.atc.app.new" "$app_dir/atc.app"
	rm -rf "$app_dir/.atc.app.old"
	ln -sf "$app_dir/atc.app/Contents/MacOS/atc" "$bin_dir/atc"
	lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
	if [ -x "$lsregister" ]; then
		"$lsregister" -f "$app_dir/atc.app" || true
	fi
}

# Records how atc was installed; `atc update` refuses to run without it, so
# it never overwrites a package-manager install.
write_record() {
	mkdir -p "$state_dir"
	chmod 700 "$state_dir"
	{
		echo "installer=install.sh"
		echo "version=$version"
		echo "bin=$bin_dir/atc"
		if [ "$is_mac" = 1 ]; then echo "app=$app_dir/atc.app"; fi
	} >"$state_dir/installed-by"
}

register() {
	if [ "$is_mac" = 1 ]; then
		say "open $app_dir/atc.app once, then pick atc in"
		say "System Settings > Desktop & Dock > Default web browser"
	else
		"$bin_dir/atc" install --exec "$bin_dir/atc"
	fi
}

main() {
	mode=install
	check=0
	for arg in "$@"; do
		case $arg in
			--update) mode=update ;;
			--check) check=1 ;;
			-h | --help)
				usage
				exit 0
				;;
			*) die "unknown option: $arg" ;;
		esac
	done

	need curl
	need tar
	need mktemp
	repo=${ATC_REPO:-janbiasi/atc}
	bin_dir=${ATC_BIN_DIR:-$HOME/.local/bin}
	app_dir=${ATC_APP_DIR:-$HOME/Applications}
	state_dir=${XDG_STATE_HOME:-$HOME/.local/state}/atc
	target=$(detect_target)
	is_mac=0
	case $target in *-apple-darwin) is_mac=1 ;; esac

	tag=${ATC_VERSION:-}
	[ -n "$tag" ] || tag=$(latest_tag)
	case $tag in v*) ;; *) tag=v$tag ;; esac
	version=${tag#v}
	installed=$(installed_version)

	if [ "$installed" = "$version" ] && { [ "$mode" = update ] || [ "$check" = 1 ]; }; then
		say "atc $version is up to date"
		exit 0
	fi
	if [ "$check" = 1 ]; then
		say "update available: ${installed:-not installed} -> $version"
		exit 0
	fi

	tmp=$(mktemp -d)
	trap 'rm -rf "$tmp"' EXIT
	asset=atc-$target.tar.gz
	base=${ATC_DOWNLOAD_BASE:-https://github.com/$repo/releases/download}
	say "downloading atc $version ($target)"
	fetch "$base/$tag/$asset" "$tmp/$asset"
	fetch "$base/$tag/SHA256SUMS" "$tmp/SHA256SUMS"
	expected=$(awk -v f="$asset" '$2 == f || $2 == "*" f { print $1 }' "$tmp/SHA256SUMS")
	[ -n "$expected" ] || die "$asset is not listed in SHA256SUMS"
	actual=$(sha256 "$tmp/$asset")
	[ "$actual" = "$expected" ] || die "checksum mismatch for $asset; nothing was changed"
	verify_attestation "$tmp/$asset"
	tar -xzf "$tmp/$asset" -C "$tmp"

	if [ "$is_mac" = 1 ]; then
		[ -d "$tmp/atc.app" ] || die "$asset does not contain atc.app"
		install_app
	else
		[ -f "$tmp/atc" ] || die "$asset does not contain atc"
		install_binary
	fi
	write_record
	say "installed atc $version to $bin_dir/atc${installed:+ (was $installed)}"

	if [ "$mode" = install ] && [ -z "${ATC_NO_REGISTER:-}" ]; then
		register
	fi
	case ":$PATH:" in
		*":$bin_dir:"*) ;;
		*) say "note: $bin_dir is not on your PATH" ;;
	esac
}

main "$@"
