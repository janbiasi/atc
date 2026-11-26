#!/bin/bash
# Through the real system path: atc install -> xdg-open URL -> atc.desktop -> atc -> stub.
set -u
ATC_SRC="$1"; T=$(mktemp -d)
mkdir -p "$T/bin" "$T/cfg/atc" "$T/cfg/BraveSoftware/Brave-Origin" "$T/my bin"
printf '#!/bin/sh\nprintf "%%s\\n" "$*" >> "%s/launched"\n' "$T" > "$T/bin/brave-origin"; chmod +x "$T/bin/brave-origin"
echo '{"profile":{"info_cache":{"Default":{"name":"Personal"},"Profile 1":{"name":"Work"}}}}' > "$T/cfg/BraveSoftware/Brave-Origin/Local State"
printf '[default]\nbrowser = "brave-origin"\nprofile = "Personal"\n[[rules]]\nurl = ["*.atlassian.net"]\nprofile = "Work"\n' > "$T/cfg/atc/config.toml"
echo '<html></html>' > "$T/page.html"
# A previous default browser for install to remember and uninstall to restore.
mkdir -p "$T/data/applications"
printf '[Desktop Entry]\nType=Application\nName=Previous\nExec=%s/bin/brave-origin %%U\nMimeType=x-scheme-handler/https;\n' "$T" > "$T/data/applications/previous.desktop"
printf '[Default Applications]\nx-scheme-handler/http=previous.desktop\nx-scheme-handler/https=previous.desktop\ntext/html=previous.desktop\n' > "$T/cfg/mimeapps.list"
for d in x-www-browser firefox chromium chromium-browser google-chrome epiphany konqueror; do printf "#!/bin/sh\necho DECOY-%s \"\$*\" >> %s/launched\n" $d "$T" > "$T/bin/$d"; chmod +x "$T/bin/$d"; done
# xdg-open and xdg-mime come from the caller's PATH (devenv's xdg-utils), so
# the test doesn't depend on what the machine has in /usr/bin.
XDG_BIN=$(dirname "$(command -v xdg-open)")
[ -x "$XDG_BIN/xdg-mime" ] || { echo "FAIL xdg-utils not on PATH"; exit 1; }
E="env -i WAYLAND_DISPLAY=atc-test-none HOME=$T PATH=$T/bin:$XDG_BIN:/usr/bin:/bin XDG_CONFIG_HOME=$T/cfg XDG_DATA_HOME=$T/data XDG_DATA_DIRS=$T/data:/usr/share XDG_STATE_HOME=$T/state"
fails=0
check() { if [ "$2" = "$3" ]; then echo "PASS $1"; else echo "FAIL $1: got '$2' want '$3'"; fails=$((fails + 1)); fi; }
exe="$T/bin2/atc"
mkdir -p "$(dirname "$exe")"; cp "$ATC_SRC" "$exe"
$E "$exe" install --exec "$exe" >/dev/null 2>&1; check "install" "$?" "0"
$E "$exe" install --exec "$T/my bin/atc" >/dev/null 2>&1; check "install rejects a path with spaces" "$?" "1"
$E xdg-open https://acme.atlassian.net/x >/dev/null 2>&1
$E xdg-open "$T/page.html" >/dev/null 2>&1
for _ in $(seq 40); do [ -f "$T/launched" ] && [ "$(wc -l < "$T/launched")" -ge 2 ] && break; sleep 0.05; done
check "xdg-open URL -> rule" "$(sed -n 1p "$T/launched" 2>/dev/null)" "--profile-directory=Profile 1 https://acme.atlassian.net/x"
check "xdg-open .html file -> default" "$(sed -n 2p "$T/launched" 2>/dev/null)" "--profile-directory=Default file://$T/page.html"
check "state dir is private" "$(stat -c '%a' "$T/state/atc")" "700"
check "log is private" "$(stat -c '%a' "$T/state/atc/atc.log")" "600"
$E "$exe" uninstall >/dev/null 2>&1; check "uninstall" "$?" "0"
check "uninstall restores the handler" "$($E xdg-mime query default x-scheme-handler/https)" "previous.desktop"
rm -rf "$T"
exit $((fails > 0))
