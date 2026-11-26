#!/bin/bash
# Through the real system path: atc install -> xdg-open URL -> atc.desktop -> atc -> stub.
set -u
ATC_SRC="$1"; T=$(mktemp -d)
mkdir -p "$T/bin" "$T/cfg/atc" "$T/cfg/BraveSoftware/Brave-Origin" "$T/my bin"
printf '#!/bin/sh\nprintf "%%s\\n" "$*" >> "%s/launched"\n' "$T" > "$T/bin/brave-origin"; chmod +x "$T/bin/brave-origin"
echo '{"profile":{"info_cache":{"Default":{"name":"Personal"},"Profile 1":{"name":"Work"}}}}' > "$T/cfg/BraveSoftware/Brave-Origin/Local State"
printf '[default]\nbrowser = "brave-origin"\nprofile = "Personal"\n[[rules]]\nurl = ["*.atlassian.net"]\nprofile = "Work"\n' > "$T/cfg/atc/config.toml"
echo '<html></html>' > "$T/page.html"
for d in x-www-browser firefox chromium chromium-browser google-chrome epiphany konqueror; do printf "#!/bin/sh\necho DECOY-%s \"\$*\" >> %s/launched\n" $d "$T" > "$T/bin/$d"; chmod +x "$T/bin/$d"; done
E="env -i WAYLAND_DISPLAY=atc-test-none HOME=$T PATH=$T/bin:/usr/bin XDG_CONFIG_HOME=$T/cfg XDG_DATA_HOME=$T/data XDG_DATA_DIRS=$T/data:/usr/share XDG_STATE_HOME=$T/state"
for exe in "$T/bin2/atc"; do
  mkdir -p "$(dirname "$exe")"; cp "$ATC_SRC" "$exe"; rm -f "$T/launched" "$T/state/atc/previous-defaults"
  $E "$exe" install --exec "$exe" >/dev/null 2>&1 || { echo "install failed for '$exe'"; continue; }
  $E xdg-open https://acme.atlassian.net/x >/dev/null 2>&1
  $E xdg-open "$T/page.html" >/dev/null 2>&1
  for i in $(seq 40); do [ -f "$T/launched" ] && [ "$(wc -l < "$T/launched")" -ge 2 ] && break; sleep 0.05; done
  echo "== exec path: '$exe'"; sed "s|$T|\$T|g" "$T/launched" 2>/dev/null || echo "(nothing launched)"
done
echo "== log:"; sed "s|$T|\$T|g" "$T/state/atc/atc.log" | cut -c27-; stat -c '%a %n' "$T/state/atc" "$T/state/atc/atc.log" | sed "s|$T|\$T|g"
rm -rf "$T"
