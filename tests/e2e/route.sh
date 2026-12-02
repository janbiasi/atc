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
# Like run, but prints stderr instead of stdout.
run_err() { { env -i HOME="$T" PATH="$T/bin:/usr/bin" XDG_CONFIG_HOME="$T/cfg" XDG_STATE_HOME="$T/state" "$ATC" "$@" >/dev/null; } 2>&1; }
wait_launch() { for _ in $(seq 50); do [ "$(wc -l < "$T/launched" 2>/dev/null || echo 0)" -ge "$1" ] && return; sleep 0.05; done; }
fails=0
pass() { echo "PASS $1"; }
fail() { echo "FAIL $1"; fails=$((fails + 1)); }
expect() { wait_launch "$1"; got=$(sed -n "${1}p" "$T/launched"); if [ "$got" = "$2" ]; then pass "$3"; else fail "$3: got '$got' want '$2'"; fi; }

PATH=/usr/bin run open https://acme.atlassian.net/browse/X-1; expect 1 "--profile-directory=Profile 1 https://acme.atlassian.net/browse/X-1" "url rule -> Work"
run open --source Slack https://example.com/;                 expect 2 "--profile-directory=Profile 1 https://example.com/" "source rule -> Work"
run open https://example.com/;                                expect 3 "--profile-directory=Default https://example.com/" "no rule -> default profile"
run open "https://ghost.example/x?token=secret";                             expect 4 "--profile-directory=Default https://ghost.example/x?token=secret" "missing profile -> falls back to default"
run open https://a.atlassian.net/ https://b.example/;         expect 5 "--profile-directory=Profile 1 https://a.atlassian.net/" "two URLs (1)"
                                                              expect 6 "--profile-directory=Default https://b.example/" "two URLs (2)"
run https://bare.atlassian.net/;                              expect 7 "--profile-directory=Profile 1 https://bare.atlassian.net/" "bare URL without subcommand (\$BROWSER=atc)"
run open --source foo --source slack https://repeat.example/; expect 8 "--profile-directory=Profile 1 https://repeat.example/" "repeated --source"
run open https://Example.COM;                                 expect 9 "--profile-directory=Default https://Example.COM" "browser gets the URL as received"
out=$(run test --source slack https://example.com/)
if printf '%s\n' "$out" | grep -q '^rules:    skip  jira  no url pattern matches$' \
  && printf '%s\n' "$out" | grep -q '^          match chat  source "slack"$'; then
  pass "test explains each rule up to the match"
else fail "test explains each rule up to the match: $out"; fi
if err=$(run_err tui </dev/null); then fail "tui without a terminal should fail"
elif printf '%s' "$err" | grep -q "needs a terminal"; then pass "tui without a terminal fails clearly"
else fail "tui without a terminal fails clearly: $err"; fi
echo "[default" > "$T/cfg/atc/config.toml"
run open https://broken.example/;                             expect 10 "https://broken.example/" "broken config -> detected browser, no profile"
if run check >/dev/null; then fail "check should fail on broken config"; else pass "check fails on broken config"; fi
for _ in 1 2 3; do run profiles | head -c0; done 2>"$T/pipe.err"
"$ATC" profiles 2>>"$T/pipe.err" | head -c0
if grep -q panicked "$T/pipe.err"; then fail "a closed pipe makes atc panic"; else pass "a closed pipe ends atc quietly"; fi
if grep -q "token" "$T/state/atc/atc.log"; then fail "log contains a URL path"; else pass "log keeps scheme and host only"; fi
echo "--- log:"; cut -d' ' -f2- "$T/state/atc/atc.log"
rm -rf "$T"
exit $((fails > 0))
