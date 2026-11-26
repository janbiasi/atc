package config

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func write(t *testing.T, path, content string) {
	t.Helper()
	if err := os.WriteFile(path, []byte(content), 0o644); err != nil {
		t.Fatal(err)
	}
}

func TestLoadMergesLocalOverlay(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("ATC_CONFIG", filepath.Join(dir, "config.toml"))
	write(t, filepath.Join(dir, "config.toml"), `
[default]
browser = "brave"
profile = "Personal"

[browsers.brave]
args = ["--a"]

[[rules]]
name = "shared"
url = ["example.com"]
profile = "Work"
`)
	write(t, filepath.Join(dir, "config.local.toml"), `
[default]
profile = "Home"

[browsers.brave]
command = "/opt/brave"

[[rules]]
name = "local"
url = ["example.org"]
profile = "Client"
browser = "chrome"

[[rules]]
priority = 1
`)
	cfg, warnings, err := Load()
	if err != nil {
		t.Fatal(err)
	}
	if cfg.Default.Browser != "brave" || cfg.Default.Profile != "Home" {
		t.Errorf("default = %+v", cfg.Default)
	}
	if b := cfg.Browsers["brave"]; b.Command != "/opt/brave" || len(b.Args) != 1 {
		t.Errorf("browser override = %+v", b)
	}
	if len(cfg.Rules) != 3 || cfg.Rules[0].Name != "local" || cfg.Rules[2].Name != "shared" {
		t.Fatalf("rules order = %+v", cfg.Rules)
	}
	if cfg.Rules[2].Browser != "brave" || cfg.Rules[0].Browser != "chrome" {
		t.Errorf("rule browser defaults not applied: %+v", cfg.Rules)
	}
	if len(warnings) != 1 || !strings.Contains(warnings[0], "priority") {
		t.Errorf("warnings = %v", warnings)
	}
	if problems := cfg.Validate(); len(problems) != 1 {
		t.Errorf("validate = %v", problems)
	}
}

func TestLoadMissingIsFine(t *testing.T) {
	t.Setenv("ATC_CONFIG", filepath.Join(t.TempDir(), "none.toml"))
	cfg, _, err := Load()
	if err != nil || len(cfg.Files) != 0 {
		t.Errorf("cfg=%+v err=%v", cfg, err)
	}
}

func TestLoadBrokenFile(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("ATC_CONFIG", filepath.Join(dir, "config.toml"))
	write(t, filepath.Join(dir, "config.toml"), "[default\n")
	if _, _, err := Load(); err == nil {
		t.Error("broken TOML should fail")
	}
}

func TestBrokenOverlayKeepsMainConfig(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("ATC_CONFIG", filepath.Join(dir, "config.toml"))
	write(t, filepath.Join(dir, "config.toml"), "[default]\nprofile = \"Personal\"\n")
	write(t, filepath.Join(dir, "config.local.toml"), "[default\n")
	cfg, warnings, err := Load()
	if err != nil || cfg.Default.Profile != "Personal" || len(warnings) != 1 {
		t.Errorf("cfg=%+v warnings=%v err=%v", cfg.Default, warnings, err)
	}
}
