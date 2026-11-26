#!/bin/bash
# End-to-end test of atc with a stub browser. Nothing real is launched:
# PATH only contains the stub, and all XDG dirs point into a temp dir.
set -u
ATC="$1"
T=$(mktemp -d)
mkdir -p "$T/bin" "$T/cfg/atc" "$T/cfg/BraveSoftware/Brave-Origin"
cat > "$T/bin/brave-origin" <<STUB
#!/bin/sh
printf '%s\n' "\$*" >> "$T/launched"
STUB
chmod +x "$T/bin/brave-origin"
cat > "$T/cfg/BraveSoftware/Brave-Origin/Local State" <<'J'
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
name = "chat"
source = ["slack"]
profile = "Work"

[[rules]]
name = "ghost"
url = ["ghost.example"]
profile = "Does Not Exist"
C
run() { env -i HOME="$T" PATH="$T/bin:/usr/bin" XDG_CONFIG_HOME="$T/cfg" XDG_STATE_HOME="$T/state" "$ATC" "$@" 2>/dev/null; }
wait_launch() { for i in $(seq 50); do [ "$(wc -l < "$T/launched" 2>/dev/null || echo 0)" -ge "$1" ] && return; sleep 0.05; done; }
expect() { wait_launch "$1"; got=$(sed -n "${1}p" "$T/launched"); if [ "$got" = "$2" ]; then echo "PASS $3"; else echo "FAIL $3: got '$got' want '$2'"; fi; }

PATH=/usr/bin run open https://acme.atlassian.net/browse/X-1; expect 1 "--profile-directory=Profile 1 https://acme.atlassian.net/browse/X-1" "url rule -> Work"
run open --source Slack https://example.com/;                 expect 2 "--profile-directory=Profile 1 https://example.com/" "source rule -> Work"
run open https://example.com/;                                expect 3 "--profile-directory=Default https://example.com/" "no rule -> default profile"
run open https://ghost.example/x;                             expect 4 "--profile-directory=Default https://ghost.example/x" "missing profile -> falls back to default"
run open https://a.atlassian.net/ https://b.example/;         expect 5 "--profile-directory=Profile 1 https://a.atlassian.net/" "two URLs (1)"
                                                              expect 6 "--profile-directory=Default https://b.example/" "two URLs (2)"
echo "[default" > "$T/cfg/atc/config.toml"
run open https://broken.example/;                             expect 7 "https://broken.example/" "broken config -> detected browser, no profile"
run check >/dev/null; [ $? -ne 0 ] && echo "PASS check fails on broken config" || echo "FAIL check should fail"
echo "--- log:"; cat "$T/state/atc/atc.log" | cut -c27-
rm -rf "$T"
