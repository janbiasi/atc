package browser

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/janbiasi/atc/internal/config"
)

func fixture(t *testing.T) Spec {
	t.Helper()
	dir := t.TempDir()
	ls := `{"profile":{"info_cache":{
		"Default":{"name":"Personal"},
		"Profile 1":{"name":"Work"},
		"Profile 2":{"name":"Client"},
		"Profile 3":{"name":"client"}}}}`
	if err := os.WriteFile(filepath.Join(dir, "Local State"), []byte(ls), 0o644); err != nil {
		t.Fatal(err)
	}
	return Spec{Name: "test", Commands: []string{"/bin/true"}, UserDataDir: dir}
}

func TestResolveProfile(t *testing.T) {
	s := fixture(t)
	cases := []struct {
		want, dir, err string
	}{
		{"", "", ""},
		{"Work", "Profile 1", ""},
		{"work", "Profile 1", ""},
		{"Profile 1", "Profile 1", ""},
		{"Default", "Default", ""},
		{"Client", "", "several profiles"},
		{"Nope", "", "has no profile"},
	}
	for _, c := range cases {
		dir, err := s.ResolveProfile(c.want)
		if dir != c.dir || (c.err == "") != (err == nil) || (err != nil && !strings.Contains(err.Error(), c.err)) {
			t.Errorf("ResolveProfile(%q) = %q, %v; want %q, %q", c.want, dir, err, c.dir, c.err)
		}
	}
}

func TestResolveProfileWithoutLocalState(t *testing.T) {
	s := Spec{Name: "x", UserDataDir: t.TempDir()}
	if dir, err := s.ResolveProfile("Profile 4"); err != nil || dir != "Profile 4" {
		t.Errorf("folder name should pass through: %q %v", dir, err)
	}
	if _, err := s.ResolveProfile("Work"); err == nil {
		t.Error("display name without Local State should fail")
	}
}

func TestLookupOverrides(t *testing.T) {
	s, err := Lookup("chromium", map[string]config.Browser{"chromium": {Command: "/opt/x/chromium", Args: []string{"--new-window"}}})
	if err != nil {
		t.Fatal(err)
	}
	if s.Commands[0] != "/opt/x/chromium" || s.UserDataDir == "" || s.Args[0] != "--new-window" {
		t.Errorf("override not applied: %+v", s)
	}
	if _, err := Lookup("netscape", nil); err == nil {
		t.Error("unknown browser should fail")
	}
	if _, err := Lookup("mine", map[string]config.Browser{"mine": {Command: "/usr/bin/mine"}}); err != nil {
		t.Errorf("custom browser: %v", err)
	}
}

func TestCommandRefusesLoop(t *testing.T) {
	dir := t.TempDir()
	xdg := filepath.Join(dir, "xdg-open")
	if err := os.WriteFile(xdg, []byte("#!/bin/sh\n"), 0o755); err != nil {
		t.Fatal(err)
	}
	s := Spec{Name: "loop", Commands: []string{xdg}}
	if _, _, err := s.Command("", "https://example.com"); err == nil {
		t.Error("xdg-open as browser command should be refused")
	}
}

func TestCommand(t *testing.T) {
	s := fixture(t)
	s.Args = []string{"--new-window"}
	exe, args, err := s.Command("Profile 1", "https://example.com")
	if err != nil {
		t.Fatal(err)
	}
	got := exe + " " + strings.Join(args, "|")
	if got != "/bin/true --profile-directory=Profile 1|--new-window|https://example.com" {
		t.Errorf("got %q", got)
	}
}
