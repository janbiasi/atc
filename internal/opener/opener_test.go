package opener

import (
	"errors"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/janbiasi/atc/internal/config"
	"github.com/janbiasi/atc/internal/route"
)

// fakeBrowser defines a custom browser "fake" backed by a user data dir with
// the given profiles, so nothing real is looked up or launched.
func fakeBrowser(t *testing.T) *config.Config {
	t.Helper()
	dir := t.TempDir()
	ls := `{"profile":{"info_cache":{"Default":{"name":"Personal"},"Profile 1":{"name":"Work"}}}}`
	if err := os.WriteFile(filepath.Join(dir, "Local State"), []byte(ls), 0o644); err != nil {
		t.Fatal(err)
	}
	return &config.Config{
		Default:  config.Target{Browser: "fake", Profile: "Personal"},
		Browsers: map[string]config.Browser{"fake": {Command: "/bin/true", UserDataDir: dir}},
	}
}

func TestAttemptsDeduplicates(t *testing.T) {
	cfg := &config.Config{Default: config.Target{Browser: "b", Profile: ""}}
	got := Attempts(cfg, route.Decision{Rule: -1, RuleLabel: "default", Browser: "b"})
	if len(got) != 2 || got[0].Why != "default" || got[1].Browser != "" {
		t.Errorf("got %+v", got)
	}
}

func TestOpenFallsBackToDefaultProfile(t *testing.T) {
	cfg := fakeBrowser(t)
	var launched []string
	var logs []string
	o := Opener{
		Config: cfg,
		Launch: func(exe string, args []string) error {
			launched = append(launched, strings.Join(args, " "))
			return nil
		},
		Log: func(f string, a ...any) { logs = append(logs, f) },
	}
	u, _ := url.Parse("https://ghost.example/secret?token=abc")
	d := route.Decision{Rule: 0, RuleLabel: "ghost", Browser: "fake", Profile: "Does Not Exist"}
	if err := o.Open(u, d); err != nil {
		t.Fatal(err)
	}
	if len(launched) != 1 || launched[0] != "--profile-directory=Default https://ghost.example/secret?token=abc" {
		t.Errorf("launched %q", launched)
	}
	if len(logs) != 2 {
		t.Errorf("want a failure and a success log line, got %q", logs)
	}
}

func TestOpenTriesEveryAttempt(t *testing.T) {
	cfg := fakeBrowser(t)
	calls := 0
	o := Opener{Config: cfg, Launch: func(string, []string) error { calls++; return errors.New("boom") }}
	u, _ := url.Parse("https://example.com/")
	err := o.Open(u, route.Decision{Rule: 0, RuleLabel: "r", Browser: "fake", Profile: "Work"})
	// Work, Personal, browser only; the detected browser may not exist here.
	if err == nil || calls < 3 {
		t.Errorf("calls=%d err=%v", calls, err)
	}
}

func TestRedact(t *testing.T) {
	for in, want := range map[string]string{
		"https://user:pw@example.com:8443/reset?token=x": "https://example.com",
		"file:///home/u/page.html":                       "file:",
	} {
		u, _ := url.Parse(in)
		if got := Redact(u); got != want {
			t.Errorf("Redact(%q) = %q, want %q", in, got, want)
		}
	}
}
