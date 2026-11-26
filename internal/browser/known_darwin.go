package browser

import (
	"os"
	"path/filepath"
)

// UNTESTED: paths follow each vendor's usual layout. Override command and
// user_data_dir in the config if a browser lives elsewhere.
func known() []Spec {
	h, _ := os.UserHomeDir()
	support := filepath.Join(h, "Library", "Application Support")
	app := func(name string) []string {
		bin := filepath.Join(name+".app", "Contents", "MacOS", name)
		return []string{
			filepath.Join("/Applications", bin),
			filepath.Join(h, "Applications", bin),
		}
	}
	return []Spec{
		{Name: "brave", Commands: app("Brave Browser"), UserDataDir: filepath.Join(support, "BraveSoftware", "Brave-Browser")},
		{Name: "brave-origin", Commands: app("Brave Origin"), UserDataDir: filepath.Join(support, "BraveSoftware", "Brave-Origin")},
		{Name: "chrome", Commands: app("Google Chrome"), UserDataDir: filepath.Join(support, "Google", "Chrome")},
		{Name: "chromium", Commands: app("Chromium"), UserDataDir: filepath.Join(support, "Chromium")},
		{Name: "vivaldi", Commands: app("Vivaldi"), UserDataDir: filepath.Join(support, "Vivaldi")},
		{Name: "edge", Commands: app("Microsoft Edge"), UserDataDir: filepath.Join(support, "Microsoft Edge")},
	}
}
