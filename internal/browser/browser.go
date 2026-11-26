// Package browser knows where Chromium-based browsers live, reads their
// profiles and launches them in a given profile.
package browser

import (
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"sort"
	"strings"

	"github.com/janbiasi/atc/internal/config"
)

// Spec is a browser after merging the built-in entry with config overrides.
type Spec struct {
	Name        string
	Commands    []string // candidates: absolute paths or names looked up in $PATH
	UserDataDir string
	Args        []string
}

// Known lists the built-in browsers for this OS, in detection order.
func Known() []Spec { return known() }

// Lookup merges the built-in browser called name with overrides from cfg.
// Browsers that exist only in the config need at least a command.
func Lookup(name string, overrides map[string]config.Browser) (Spec, error) {
	var spec Spec
	found := false
	for _, k := range known() {
		if k.Name == name {
			spec, found = k, true
			break
		}
	}
	if o, ok := overrides[name]; ok {
		if !found {
			spec = Spec{Name: name}
			found = true
		}
		if o.Command != "" {
			spec.Commands = []string{config.ExpandHome(o.Command)}
		}
		if o.UserDataDir != "" {
			spec.UserDataDir = config.ExpandHome(o.UserDataDir)
		}
		if o.Args != nil {
			spec.Args = o.Args
		}
	}
	if !found {
		return Spec{}, fmt.Errorf("unknown browser %q (built-in: %s; or define [browsers.%s] with a command)", name, strings.Join(KnownNames(), ", "), name)
	}
	if len(spec.Commands) == 0 {
		return Spec{}, fmt.Errorf("browser %q has no command", name)
	}
	return spec, nil
}

// KnownNames returns the built-in browser names.
func KnownNames() []string {
	var names []string
	for _, k := range known() {
		names = append(names, k.Name)
	}
	return names
}

// Detect returns the first built-in browser (after overrides) that is
// installed and has been run at least once (has a "Local State" file).
func Detect(overrides map[string]config.Browser) (Spec, error) {
	for _, k := range known() {
		spec, err := Lookup(k.Name, overrides)
		if err != nil {
			continue
		}
		if _, err := spec.Executable(); err != nil {
			continue
		}
		if _, err := os.Stat(filepath.Join(spec.UserDataDir, "Local State")); err != nil {
			continue
		}
		return spec, nil
	}
	return Spec{}, errors.New("no supported browser found; set [default] browser in the config")
}

// Executable returns the first candidate command that exists.
func (s Spec) Executable() (string, error) {
	for _, c := range s.Commands {
		if strings.ContainsRune(c, os.PathSeparator) {
			if st, err := os.Stat(c); err == nil && !st.IsDir() {
				return c, nil
			}
			continue
		}
		if p, err := exec.LookPath(c); err == nil {
			return p, nil
		}
	}
	return "", fmt.Errorf("%s: none of %s found", s.Name, strings.Join(s.Commands, ", "))
}

// Profile is one browser profile: its folder name and its display name.
type Profile struct {
	Dir  string
	Name string
}

// Profiles reads the profile list from the browser's "Local State" file.
func (s Spec) Profiles() ([]Profile, error) {
	data, err := os.ReadFile(filepath.Join(s.UserDataDir, "Local State"))
	if err != nil {
		return nil, err
	}
	var ls struct {
		Profile struct {
			InfoCache map[string]struct {
				Name string `json:"name"`
			} `json:"info_cache"`
		} `json:"profile"`
	}
	if err := json.Unmarshal(data, &ls); err != nil {
		return nil, fmt.Errorf("%s: Local State: %w", s.Name, err)
	}
	var out []Profile
	for dir, info := range ls.Profile.InfoCache {
		out = append(out, Profile{Dir: dir, Name: info.Name})
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Dir < out[j].Dir })
	return out, nil
}

var profileDirRe = regexp.MustCompile(`^(Default|Profile \d+)$`)

// ResolveProfile turns a display name or folder name into a folder name.
// An empty want means "let the browser pick" and returns "".
func (s Spec) ResolveProfile(want string) (string, error) {
	if want == "" {
		return "", nil
	}
	profiles, err := s.Profiles()
	if err != nil {
		if profileDirRe.MatchString(want) {
			return want, nil // can't verify, but it looks like a folder name
		}
		return "", fmt.Errorf("%s: cannot read profiles to resolve %q: %w", s.Name, want, err)
	}
	for _, p := range profiles {
		if p.Dir == want {
			return p.Dir, nil
		}
	}
	var hits []Profile
	for _, p := range profiles {
		if strings.EqualFold(p.Name, want) {
			hits = append(hits, p)
		}
	}
	switch len(hits) {
	case 1:
		return hits[0].Dir, nil
	case 0:
		var names []string
		for _, p := range profiles {
			names = append(names, fmt.Sprintf("%q", p.Name))
		}
		return "", fmt.Errorf("%s has no profile %q (have: %s)", s.Name, want, strings.Join(names, ", "))
	default:
		var dirs []string
		for _, p := range hits {
			dirs = append(dirs, fmt.Sprintf("%q", p.Dir))
		}
		return "", fmt.Errorf("%s: several profiles are called %q (%s); use the folder name instead", s.Name, want, strings.Join(dirs, ", "))
	}
}

// Command builds the command line that opens urls in profileDir.
func (s Spec) Command(profileDir string, urls ...string) (string, []string, error) {
	exe, err := s.Executable()
	if err != nil {
		return "", nil, err
	}
	if err := guardLoop(exe); err != nil {
		return "", nil, err
	}
	var args []string
	if profileDir != "" {
		args = append(args, "--profile-directory="+profileDir)
	}
	args = append(args, s.Args...)
	args = append(args, urls...)
	return exe, args, nil
}

// guardLoop refuses commands that would hand the link back to the system's
// URL handler, which may be atc itself.
func guardLoop(exe string) error {
	base := filepath.Base(exe)
	switch base {
	case "xdg-open", "gio", "open", "atc", "kde-open", "gnome-open", "exo-open":
		return fmt.Errorf("refusing to launch %s: it would hand the link back to the default browser (atc)", exe)
	}
	if self, err := os.Executable(); err == nil && sameFile(self, exe) {
		return fmt.Errorf("refusing to launch %s: that is atc itself", exe)
	}
	return nil
}

func sameFile(a, b string) bool {
	sa, err1 := os.Stat(a)
	sb, err2 := os.Stat(b)
	return err1 == nil && err2 == nil && os.SameFile(sa, sb)
}

// Launch starts the browser and does not wait for it. A running browser
// receives the URL through its single-instance socket and the new process
// exits right away.
func Launch(exe string, args []string) error {
	cmd := exec.Command(exe, args...)
	cmd.Stdin, cmd.Stdout, cmd.Stderr = nil, nil, nil
	detach(cmd)
	if err := cmd.Start(); err != nil {
		return err
	}
	return cmd.Process.Release()
}
