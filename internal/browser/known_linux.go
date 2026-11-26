package browser

import (
	"os"
	"path/filepath"
)

func known() []Spec {
	cfg := os.Getenv("XDG_CONFIG_HOME")
	if cfg == "" {
		h, _ := os.UserHomeDir()
		cfg = filepath.Join(h, ".config")
	}
	return []Spec{
		{Name: "brave", Commands: []string{"brave", "brave-browser", "brave-browser-stable"}, UserDataDir: filepath.Join(cfg, "BraveSoftware", "Brave-Browser")},
		{Name: "brave-origin", Commands: []string{"brave-origin"}, UserDataDir: filepath.Join(cfg, "BraveSoftware", "Brave-Origin")},
		{Name: "chrome", Commands: []string{"google-chrome-stable", "google-chrome"}, UserDataDir: filepath.Join(cfg, "google-chrome")},
		{Name: "chromium", Commands: []string{"chromium", "chromium-browser"}, UserDataDir: filepath.Join(cfg, "chromium")},
		{Name: "vivaldi", Commands: []string{"vivaldi-stable", "vivaldi"}, UserDataDir: filepath.Join(cfg, "vivaldi")},
		{Name: "edge", Commands: []string{"microsoft-edge-stable", "microsoft-edge"}, UserDataDir: filepath.Join(cfg, "microsoft-edge")},
	}
}
