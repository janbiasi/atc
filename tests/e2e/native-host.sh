#!/bin/bash
# End-to-end test of the native host with a stub browser: speaks the
# native-messaging protocol to atc the way the browser does, one message per
# process. Nothing real is launched and all XDG dirs point into a temp dir.
set -u
ATC="$1"
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
T=$(mktemp -d)
UDD="$T/cfg/BraveSoftware/Brave-Origin"
mkdir -p "$T/bin" "$T/cfg/atc" "$UDD"
cat > "$T/bin/brave-origin" <<STUB
#!/bin/sh
printf '%s\n' "\$*" >> "$T/launched"
STUB
chmod +x "$T/bin/brave-origin"
cat > "$UDD/Local State" <<'J'
{"profile":{"info_cache":{"Default":{"name":"Personal"},"Profile 1":{"name":"Work"}}}}
J
cat > "$T/cfg/atc/config.toml" <<'C'
[default]
browser = "brave-origin"
profile = "Personal"

[[rules]]
name = "jira"
url = ["*.atlassian.net"]
profile = "Work"

[[rules]]
name = "ghost"
url = ["ghost.example"]
profile = "Does Not Exist"
C
ID=$(sed -n 's/^pub const EXTENSION_ID: &str = "\(.*\)";/\1/p' "$ROOT/crates/atc-core/src/native.rs")
run() { env -i HOME="$T" PATH="$T/bin:/usr/bin" XDG_CONFIG_HOME="$T/cfg" XDG_STATE_HOME="$T/state" XDG_DATA_HOME="$T/data" "$ATC" "$@" 2>/dev/null; }

# Prints one frame: a little-endian 32-bit length, then the JSON. Assumes a
# little-endian machine, which is every Linux box atc runs on.
frame() {
  n=${#1}
  printf '%b' "\\$(printf %03o $((n & 255)))\\$(printf %03o $((n >> 8 & 255)))\\$(printf %03o $((n >> 16 & 255)))\\000"
  printf '%s' "$1"
}
# Sends one message to the host as the browser would and prints the reply
# without its length prefix.
ask() { frame "$1" | run "chrome-extension://$ID/" | tail -c +5; }

fails=0
pass() { echo "PASS $1"; }
fail() { echo "FAIL $1"; fails=$((fails + 1)); }
has() { case "$1" in *"$2"*) pass "$3" ;; *) fail "$3: got '$1'" ;; esac; }
launches() { got=$(wc -l < "$T/launched" 2>/dev/null || echo 0); if [ "$got" -eq "$1" ]; then pass "$2"; else fail "$2: $got launches, want $1"; fi; }

here() { printf '{"browser":"brave-origin","profile":"%s"}' "$1"; }
route() { ask "{\"type\":\"route\",\"url\":\"$1\",\"here\":$(here "$2")}"; }

has "$(ask '{"type":"hello"}')" '"name":"brave-origin","profiles":[{"dir":"Default","name":"Personal"},{"dir":"Profile 1","name":"Work"}]' "hello lists browsers and profiles"

has "$(route 'https://Acme.atlassian.net/browse/X-1?token=secret' Default)" '"type":"moved"' "rule match in Personal -> moved"
launches 1 "moved link was launched"
has "$(cat "$T/launched")" "--profile-directory=Profile 1 https://Acme.atlassian.net/browse/X-1?token=secret" "browser gets the URL as received"

has "$(route 'https://acme.atlassian.net/' 'Profile 1')" '"type":"stay"' "already in the rule's profile -> stay"
has "$(route 'https://example.com/' 'Profile 1')" '"type":"stay"' "no rule in Work -> stay, not the default target"
has "$(route 'https://ghost.example/' Default)" '"type":"stay"' "missing profile -> stay, no fallback"
has "$(ask '{"type":"bogus"}')" '"type":"error"' "unknown request -> error reply"
launches 1 "nothing else was launched"

has "$(frame '{"type":"hello"}' | run native-host | tail -c +5)" '"type":"hello"' "atc native-host serves too"

out=$(run install --dry-run --exec /opt/atc/bin/atc)
has "$out" "write $UDD/NativeMessagingHosts/io.github.janbiasi.atc.json" "install --dry-run lists the host manifest"
if [ -e "$UDD/NativeMessagingHosts" ]; then fail "dry run wrote files"; else pass "dry run writes nothing"; fi

MANIFEST="$UDD/NativeMessagingHosts/io.github.janbiasi.atc.json"
run native-host install --exec /opt/atc/bin/atc >/dev/null
has "$(cat "$MANIFEST" 2>/dev/null)" '"path": "/opt/atc/bin/atc"' "native-host install writes only the host manifest"
if [ -e "$T/data/applications/atc.desktop" ]; then fail "native-host install touched the default browser"; else pass "native-host install leaves the default browser alone"; fi
run native-host uninstall >/dev/null
if [ -e "$MANIFEST" ]; then fail "native-host uninstall left the manifest"; else pass "native-host uninstall removes it"; fi

out=$(run pair --dry-run brave-origin)
has "$out" "\"--profile-directory=Profile 1\" chrome-extension://$ID/options.html#browser=brave-origin&profile=Profile+1" "pair opens the pairing page in each profile, told which"
launches 1 "pair --dry-run launches nothing"
has "$(env -i HOME="$T" PATH="$T/bin:/usr/bin" XDG_CONFIG_HOME="$T/cfg" XDG_STATE_HOME="$T/state" "$ATC" pair --dry-run nosuch 2>&1)" "installed: brave-origin" "pair with an unknown browser lists the installed ones"

key=$(sed -n 's/.*"key": "\(.*\)",/\1/p' "$ROOT/extension/manifest.json")
from_key=$(printf '%s' "$key" | base64 -d | sha256sum | head -c 32 | tr 0-9a-f a-p)
if [ "$from_key" = "$ID" ]; then pass "extension key matches EXTENSION_ID"; else fail "extension key gives ID $from_key, code has $ID"; fi

if grep -q "token" "$T/state/atc/atc.log"; then fail "log contains a URL path"; else pass "log keeps scheme and host only"; fi
echo "--- log:"; cut -d' ' -f2- "$T/state/atc/atc.log"
rm -rf "$T"
exit $((fails > 0))
