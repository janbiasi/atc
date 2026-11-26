#!/bin/bash
# Tests install.sh and `atc update` against fake releases served from
# file:// URLs, in a temporary HOME. Nothing is downloaded and nothing real
# is installed. Usage: tests/e2e/installer.sh path/to/atc
set -u
ATC="$1"
REPO=$(cd "$(dirname "$0")/../.." && pwd)
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
LINUX=x86_64-unknown-linux-musl
MAC=aarch64-apple-darwin

fails=0
pass() { echo "PASS $1"; }
fail() { echo "FAIL $1"; fails=$((fails + 1)); }
check() { if [ "$2" = "$3" ]; then pass "$1"; else fail "$1: got '$2' want '$3'"; fi; }

# make_release VERSION TARGET: a release dir with one asset whose fake atc
# reports VERSION and logs every other call to $T/calls.
make_release() {
	dir="$T/rel/v$1"
	stage="$T/stage-$1-$2"
	mkdir -p "$dir" "$stage"
	fake="$stage/atc"
	if [ "$2" = "$MAC" ]; then
		mkdir -p "$stage/atc.app/Contents/MacOS"
		fake="$stage/atc.app/Contents/MacOS/atc"
	fi
	# The single quotes are deliberate: $1 and $* belong to the fake binary.
	# shellcheck disable=SC2016
	printf '#!/bin/sh\nif [ "$1" = version ]; then echo "atc %s"; else echo "$*" >> %s/calls; fi\n' "$1" "$T" >"$fake"
	chmod 755 "$fake"
	if [ "$2" = "$MAC" ]; then
		tar -czf "$dir/atc-$2.tar.gz" -C "$stage" atc.app
	else
		tar -czf "$dir/atc-$2.tar.gz" -C "$stage" atc
	fi
	(cd "$dir" && sha256sum "atc-$2.tar.gz" >>SHA256SUMS)
}
make_release 0.1.0 $LINUX
make_release 0.2.0 $LINUX
make_release 0.3.0 $LINUX
echo "0000000000000000000000000000000000000000000000000000000000000000  atc-$LINUX.tar.gz" >"$T/rel/v0.3.0/SHA256SUMS"
make_release 0.2.0 $MAC

H="$T/home"
BIN="$H/.local/bin/atc"
STATE="$H/.local/state/atc"
mkdir -p "$H"
run() { env -i HOME="$H" PATH="$PATH" ATC_DOWNLOAD_BASE="file://$T/rel" ATC_TARGET="${TARGET:-$LINUX}" "$@" 2>&1; }
calls() { wc -l <"$T/calls" 2>/dev/null | tr -d ' ' || echo 0; }

# Fresh install.
TARGET=$LINUX run env ATC_VERSION=v0.1.0 sh "$REPO/install.sh" >"$T/out"
check "install puts atc in ~/.local/bin" "$("$BIN" version)" "atc 0.1.0"
check "install registers the default browser" "$(sed -n 1p "$T/calls")" "install --exec $BIN"
check "install records itself" "$(grep -c "^bin=$BIN\$\|^version=0.1.0\$" "$STATE/installed-by")" "2"
check "state dir is private" "$(stat -c '%a' "$STATE")" "700"

# --update with nothing new.
before=$(calls)
out=$(run env ATC_VERSION=v0.1.0 sh "$REPO/install.sh" --update)
check "update with nothing new says so" "$out" "atc-install: atc 0.1.0 is up to date"

# --check reports, changes nothing.
out=$(run env ATC_VERSION=v0.2.0 sh "$REPO/install.sh" --update --check)
check "check reports the update" "$out" "atc-install: update available: 0.1.0 -> 0.2.0"
check "check changes nothing" "$("$BIN" version)" "atc 0.1.0"

# A bad checksum leaves the old install.
run env ATC_VERSION=v0.3.0 sh "$REPO/install.sh" --update >"$T/out"
check "bad checksum fails" "$?" "1"
check "bad checksum keeps the old binary" "$("$BIN" version)" "atc 0.1.0"
check "bad checksum leaves no temp files" "$(find "$H/.local/bin" -name '.atc.new*' | wc -l)" "0"

# --update installs the new version and doesn't re-register.
run env ATC_VERSION=v0.2.0 sh "$REPO/install.sh" --update >"$T/out"
check "update installs the new version" "$("$BIN" version)" "atc 0.2.0"
check "update doesn't re-register" "$(calls)" "$before"

# macOS layout (exercised on Linux through ATC_TARGET).
MH="$T/machome"
mkdir -p "$MH"
env -i HOME="$MH" PATH="$PATH" ATC_DOWNLOAD_BASE="file://$T/rel" ATC_TARGET=$MAC ATC_VERSION=v0.2.0 \
	sh "$REPO/install.sh" >"$T/out" 2>&1
check "macOS: app in ~/Applications" "$("$MH/Applications/atc.app/Contents/MacOS/atc" version)" "atc 0.2.0"
check "macOS: atc command links into the app" "$(readlink "$MH/.local/bin/atc")" "$MH/Applications/atc.app/Contents/MacOS/atc"
check "macOS: records the app" "$(grep -c "^app=$MH/Applications/atc.app\$" "$MH/.local/state/atc/installed-by")" "1"
check "macOS: explains how to pick the default browser" "$(grep -c 'Default web browser' "$T/out")" "1"

# The real `atc update` hands off to install.sh.
RH="$T/realhome"
RBIN="$RH/.local/bin/atc"
mkdir -p "$(dirname "$RBIN")"
cp "$ATC" "$RBIN"
urun() { env -i HOME="$RH" PATH="$PATH" ATC_DOWNLOAD_BASE="file://$T/rel" ATC_TARGET=$LINUX \
	ATC_INSTALL_URL="file://$REPO/install.sh" ATC_VERSION=v0.2.0 "$RBIN" "$@" 2>&1; }
out=$(urun update)
check "atc update refuses without an install record" "$(echo "$out" | grep -c "wasn't installed with install.sh")" "1"
mkdir -p "$RH/.local/state/atc"
printf 'installer=install.sh\nversion=0.1.0\nbin=%s\n' "$RH/elsewhere/atc" >"$RH/.local/state/atc/installed-by"
out=$(urun update)
check "atc update refuses for a different binary" "$(echo "$out" | grep -c "isn't the one install.sh installed")" "1"
printf 'installer=install.sh\nversion=0.1.0\nbin=%s\n' "$RBIN" >"$RH/.local/state/atc/installed-by"
out=$(urun update --check)
check "atc update --check reports" "$(echo "$out" | grep -c 'update available: 0.1.0 -> 0.2.0')" "1"
urun update >"$T/out"
check "atc update installs the new version" "$("$RBIN" version)" "atc 0.2.0"

exit $((fails > 0))
