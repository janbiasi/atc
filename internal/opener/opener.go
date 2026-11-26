// Package opener turns a routing decision into a running browser, falling
// back so that a link is never dropped (docs/adr/0003-never-drop-a-link.md).
// The CLI uses it today; the macOS shim reaches it through the CLI, and a
// future native host or GUI can call it directly.
package opener

import (
	"errors"
	"net/url"

	"github.com/janbiasi/atc/internal/browser"
	"github.com/janbiasi/atc/internal/config"
	"github.com/janbiasi/atc/internal/route"
)

// Attempt is one target to try. An empty Browser means the detected browser.
type Attempt struct {
	Why     string // rule label or fallback step, for the log
	Browser string
	Profile string
}

func (a Attempt) String() string {
	b := a.Browser
	if b == "" {
		b = "<detected>"
	}
	if a.Profile == "" {
		return b
	}
	return b + "/" + a.Profile
}

// Attempts lists the targets to try for a decision, in order and without
// duplicates: the decided target, the default target, the default browser
// without a profile, then the detected browser.
func Attempts(cfg *config.Config, d route.Decision) []Attempt {
	all := []Attempt{{d.RuleLabel, d.Browser, d.Profile}}
	if d.Rule >= 0 {
		all = append(all, Attempt{"fallback: default", cfg.Default.Browser, cfg.Default.Profile})
	}
	all = append(all, Attempt{"fallback: browser only", cfg.Default.Browser, ""})
	all = append(all, Attempt{"fallback: detected browser", "", ""})

	var out []Attempt
	seen := map[[2]string]bool{}
	for _, a := range all {
		key := [2]string{a.Browser, a.Profile}
		if !seen[key] {
			seen[key] = true
			out = append(out, a)
		}
	}
	return out
}

// Spec looks up a browser by name; an empty name means the detected browser.
func Spec(cfg *config.Config, name string) (browser.Spec, error) {
	if name == "" {
		return browser.Detect(cfg.Browsers)
	}
	return browser.Lookup(name, cfg.Browsers)
}

// Command resolves a browser and profile name to the command line that opens
// rawURL there.
func Command(cfg *config.Config, browserName, profile, rawURL string) (string, []string, error) {
	spec, err := Spec(cfg, browserName)
	if err != nil {
		return "", nil, err
	}
	dir, err := spec.ResolveProfile(profile)
	if err != nil {
		return "", nil, err
	}
	return spec.Command(dir, rawURL)
}

// Opener launches links. Launch and Log default to browser.Launch and a no-op.
type Opener struct {
	Config *config.Config
	Launch func(exe string, args []string) error
	Log    func(format string, a ...any)
}

// Open tries each attempt for d until one launches.
func (o Opener) Open(u *url.URL, d route.Decision) error {
	launch, log := o.Launch, o.Log
	if launch == nil {
		launch = browser.Launch
	}
	if log == nil {
		log = func(string, ...any) {}
	}
	var errs []error
	for _, a := range Attempts(o.Config, d) {
		exe, args, err := Command(o.Config, a.Browser, a.Profile, u.String())
		if err == nil {
			err = launch(exe, args)
		}
		if err == nil {
			log("%s -> %s (%s)", Redact(u), a, a.Why)
			return nil
		}
		log("%s: %s failed: %v", Redact(u), a.Why, err)
		errs = append(errs, err)
	}
	return errors.Join(errs...)
}

// Redact keeps only scheme and host, for logs: paths and queries of
// external links often carry login or reset tokens.
func Redact(u *url.URL) string {
	if u.Host == "" {
		return u.Scheme + ":"
	}
	return u.Scheme + "://" + u.Hostname()
}
