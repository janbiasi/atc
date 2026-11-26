// Package config loads atc's rule file.
//
// The config lives at ~/.config/atc/config.toml on every OS (also on macOS,
// on purpose: it keeps one path for dotfiles managers like stow). atc never
// writes to it, so it is safe to symlink into a dotfiles repo.
//
// An optional config.local.toml next to it is merged on top: its rules are
// evaluated first and its [default]/[browsers] entries override. Keep
// machine-specific bits there and leave it out of version control.
package config

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"strings"

	"github.com/BurntSushi/toml"
)

// Target names a browser and a profile in it. Profile is the name shown in the
// browser's profile menu (e.g. "Work") or a profile directory ("Profile 1").
type Target struct {
	Browser string `toml:"browser"`
	Profile string `toml:"profile"`
}

// Browser overrides or defines a browser. All fields are optional for the
// built-in browsers (brave, brave-origin, chrome, chromium, vivaldi, edge).
type Browser struct {
	Command     string   `toml:"command"`       // executable path or name in $PATH
	UserDataDir string   `toml:"user_data_dir"` // folder that holds "Local State"
	Args        []string `toml:"args"`          // extra arguments before the URL
}

// Rule routes matching links to a target. A rule matches when any of its URL
// patterns matches AND any of its source patterns matches; an empty list
// does not constrain. The first matching rule wins.
type Rule struct {
	Name    string   `toml:"name"`
	URL     []string `toml:"url"`
	Source  []string `toml:"source"`
	Browser string   `toml:"browser"` // defaults to default.browser
	Profile string   `toml:"profile"`
}

// Label is a human-readable rule name for logs.
func (r Rule) Label(i int) string {
	if r.Name != "" {
		return r.Name
	}
	return fmt.Sprintf("rule #%d", i+1)
}

type Config struct {
	Default  Target             `toml:"default"`
	Browsers map[string]Browser `toml:"browsers"`
	Rules    []Rule             `toml:"rules"`

	// Files that were actually loaded, for diagnostics.
	Files []string `toml:"-"`
}

// Dir returns the config directory: $XDG_CONFIG_HOME/atc, else ~/.config/atc.
func Dir() string {
	if d := os.Getenv("XDG_CONFIG_HOME"); d != "" {
		return filepath.Join(d, "atc")
	}
	return filepath.Join(home(), ".config", "atc")
}

// Path returns the main config file, honouring $ATC_CONFIG.
func Path() string {
	if p := os.Getenv("ATC_CONFIG"); p != "" {
		return ExpandHome(p)
	}
	return filepath.Join(Dir(), "config.toml")
}

// LocalPath returns the machine-local overlay next to the main config.
func LocalPath() string {
	return filepath.Join(filepath.Dir(Path()), "config.local.toml")
}

// StateDir returns $XDG_STATE_HOME/atc, else ~/.local/state/atc (all OSes).
func StateDir() string {
	if d := os.Getenv("XDG_STATE_HOME"); d != "" {
		return filepath.Join(d, "atc")
	}
	return filepath.Join(home(), ".local", "state", "atc")
}

// Load reads the main config and the local overlay. Missing files are not an
// error: atc then routes everything to the detected default browser.
// Warnings report unknown keys (usually typos).
func Load() (cfg *Config, warnings []string, err error) {
	cfg = &Config{}
	main, w, err := loadFile(Path())
	if err != nil {
		return cfg, nil, err
	}
	warnings = append(warnings, w...)
	local, w, err := loadFile(LocalPath())
	if err != nil {
		// A broken overlay should not throw away a valid shared config.
		warnings = append(warnings, fmt.Sprintf("ignoring broken overlay: %v", err))
		local = nil
	}
	warnings = append(warnings, w...)
	if main != nil {
		cfg = main
		cfg.Files = []string{Path()}
	}
	if local != nil {
		cfg.merge(local)
		cfg.Files = append(cfg.Files, LocalPath())
	}
	cfg.normalize()
	return cfg, warnings, nil
}

func loadFile(path string) (*Config, []string, error) {
	data, err := os.ReadFile(path)
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil, nil
	}
	if err != nil {
		return nil, nil, err
	}
	var c Config
	md, err := toml.Decode(string(data), &c)
	if err != nil {
		return nil, nil, fmt.Errorf("%s: %w", path, err)
	}
	var warnings []string
	for _, k := range md.Undecoded() {
		warnings = append(warnings, fmt.Sprintf("%s: unknown key %q", path, k.String()))
	}
	return &c, warnings, nil
}

func (c *Config) merge(o *Config) {
	if o.Default.Browser != "" {
		c.Default.Browser = o.Default.Browser
	}
	if o.Default.Profile != "" {
		c.Default.Profile = o.Default.Profile
	}
	if c.Browsers == nil {
		c.Browsers = map[string]Browser{}
	}
	for name, b := range o.Browsers {
		base := c.Browsers[name]
		if b.Command != "" {
			base.Command = b.Command
		}
		if b.UserDataDir != "" {
			base.UserDataDir = b.UserDataDir
		}
		if b.Args != nil {
			base.Args = b.Args
		}
		c.Browsers[name] = base
	}
	c.Rules = append(append([]Rule{}, o.Rules...), c.Rules...)
}

func (c *Config) normalize() {
	for i := range c.Rules {
		if c.Rules[i].Browser == "" {
			c.Rules[i].Browser = c.Default.Browser
		}
	}
}

// Validate reports config problems that don't depend on the machine.
func (c *Config) Validate() []string {
	var problems []string
	for i, r := range c.Rules {
		if len(r.URL) == 0 && len(r.Source) == 0 {
			problems = append(problems, fmt.Sprintf("%s: needs at least one url or source pattern", r.Label(i)))
		}
		if r.Browser == "" && r.Profile == "" {
			problems = append(problems, fmt.Sprintf("%s: needs a profile or browser", r.Label(i)))
		}
	}
	return problems
}

// ExpandHome replaces a leading "~/" with the home directory.
func ExpandHome(p string) string {
	if p == "~" {
		return home()
	}
	if strings.HasPrefix(p, "~/") {
		return filepath.Join(home(), p[2:])
	}
	return p
}

func home() string {
	h, err := os.UserHomeDir()
	if err != nil {
		return "."
	}
	return h
}
