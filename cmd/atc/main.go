// atc routes links to the right browser profile, like Arc's Air Traffic
// Control, for Chromium-based browsers. Register it as the default browser
// (`atc install`) and write rules in ~/.config/atc/config.toml.
package main

import (
	"errors"
	"flag"
	"fmt"
	"net/url"
	"os"
	"path/filepath"
	"slices"
	"sort"
	"strings"
	"time"

	"github.com/janbiasi/atc/internal/browser"
	"github.com/janbiasi/atc/internal/config"
	"github.com/janbiasi/atc/internal/install"
	"github.com/janbiasi/atc/internal/opener"
	"github.com/janbiasi/atc/internal/route"
	"github.com/janbiasi/atc/internal/source"
)

var version = "dev"

const usage = `atc - open links in the right browser profile

usage:
  atc open [--source APP]... URL...   route and open links (what the system calls)
  atc test [--source APP]... URL...   show where links would go, open nothing
  atc check                           validate the config against this machine
  atc profiles                        list installed browsers and their profiles
  atc init                            print a starter config for this machine
  atc install [--dry-run] [--exec PATH]   make atc the default browser
  atc uninstall [--dry-run]           restore the previous default browser
  atc version

config: %s (overlay: %s)
log:    %s
`

func main() {
	if len(os.Args) < 2 {
		fmt.Fprintf(os.Stderr, usage, config.Path(), config.LocalPath(), logPath())
		os.Exit(2)
	}
	cmd, args := os.Args[1], os.Args[2:]
	var err error
	switch cmd {
	case "open":
		err = cmdOpen(args, false)
	case "test":
		err = cmdOpen(args, true)
	case "check":
		err = cmdCheck()
	case "profiles":
		err = cmdProfiles()
	case "init":
		err = cmdInit()
	case "install":
		err = cmdInstall(args)
	case "uninstall":
		err = cmdUninstall(args)
	case "version", "--version":
		fmt.Println("atc", version)
	case "help", "-h", "--help":
		fmt.Printf(usage, config.Path(), config.LocalPath(), logPath())
	default:
		if looksLikeURL(cmd) {
			err = cmdOpen(os.Args[1:], false)
		} else {
			fmt.Fprintf(os.Stderr, "atc: unknown command %q\n\n"+usage, cmd, config.Path(), config.LocalPath(), logPath())
			os.Exit(2)
		}
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, "atc:", err)
		os.Exit(1)
	}
}

type multiFlag []string

func (m *multiFlag) String() string     { return strings.Join(*m, ",") }
func (m *multiFlag) Set(v string) error { *m = append(*m, v); return nil }

// ---- open / test ----

func cmdOpen(args []string, dryRun bool) error {
	fs := flag.NewFlagSet("open", flag.ContinueOnError)
	var sources multiFlag
	fs.Var(&sources, "source", "name of the app that opened the link (repeatable; default: detected)")
	fs.BoolVar(&dryRun, "dry-run", dryRun, "print the decision, open nothing")
	if err := fs.Parse(args); err != nil {
		return err
	}
	if fs.NArg() == 0 {
		return errors.New("no URL given")
	}
	if len(sources) == 0 {
		sources = source.Ancestors()
	}

	cfg, warnings, cfgErr := config.Load()
	for _, w := range warnings {
		logf("warning: %s", w)
	}
	if cfgErr != nil {
		// Never lose a link because of a broken config: route everything to
		// the detected default browser instead.
		logf("config error, using fallback browser: %v", cfgErr)
		cfg = &config.Config{}
	}

	var failed bool
	for _, raw := range fs.Args() {
		u, err := parseArg(raw)
		if err != nil {
			logf("skip an argument: %v", err)
			failed = true
			continue
		}
		d := route.Route(cfg, u, sources)
		if dryRun {
			printDecision(cfg, u, sources, d)
			continue
		}
		if err := (opener.Opener{Config: cfg, Log: logf}).Open(u, d); err != nil {
			logf("could not open %s: %v", u, err)
			failed = true
		}
	}
	if failed {
		return errors.New("some links could not be opened (see log)")
	}
	return nil
}

func printDecision(cfg *config.Config, u *url.URL, sources []string, d route.Decision) {
	fmt.Printf("url:      %s\n", u)
	fmt.Printf("sources:  %s\n", strings.Join(sources, " < "))
	fmt.Printf("rule:     %s\n", d.RuleLabel)
	exe, args, err := opener.Command(cfg, d.Browser, d.Profile, u.String())
	if err != nil {
		fmt.Printf("target:   %s  (ERROR: %v; would fall back)\n\n", opener.Attempt{Browser: d.Browser, Profile: d.Profile}, err)
		return
	}
	name := d.Browser
	if spec, err := opener.Spec(cfg, name); err == nil {
		name = spec.Name
	}
	fmt.Printf("target:   %s\n", opener.Attempt{Browser: name, Profile: d.Profile})
	fmt.Printf("command:  %s %s\n\n", exe, quoteArgs(args))
}

func quoteArgs(args []string) string {
	out := make([]string, len(args))
	for i, a := range args {
		if strings.ContainsAny(a, " \t\"'") {
			a = fmt.Sprintf("%q", a)
		}
		out[i] = a
	}
	return strings.Join(out, " ")
}

func looksLikeURL(s string) bool {
	return strings.Contains(s, "://") || strings.HasPrefix(s, "about:")
}

// parseArg accepts URLs and local file paths (passed for text/html files).
func parseArg(raw string) (*url.URL, error) {
	if !looksLikeURL(raw) {
		if abs, err := filepath.Abs(raw); err == nil {
			if _, err := os.Stat(abs); err == nil {
				return &url.URL{Scheme: "file", Path: abs}, nil
			}
		}
	}
	u, err := url.Parse(raw)
	if err != nil {
		return nil, err
	}
	if u.Scheme == "" {
		return nil, errors.New("not a URL or existing file")
	}
	return u, nil
}

// ---- check ----

func cmdCheck() error {
	cfg, warnings, err := config.Load()
	if err != nil {
		return err
	}
	if len(cfg.Files) == 0 {
		fmt.Printf("no config at %s: every link goes to the detected browser\n", config.Path())
	}
	for _, f := range cfg.Files {
		fmt.Println("loaded", f)
	}
	problems := cfg.Validate()
	var machine []string

	check := func(label, b, p string) {
		spec, err := opener.Spec(cfg, b)
		if err == nil {
			_, err = spec.Executable()
		}
		if err == nil {
			_, err = spec.ResolveProfile(p)
		}
		if err != nil {
			machine = append(machine, fmt.Sprintf("%s: %v", label, err))
			return
		}
		fmt.Printf("ok   %-24s -> %s\n", label, opener.Attempt{Browser: spec.Name, Profile: p})
	}
	check("default", cfg.Default.Browser, cfg.Default.Profile)
	for i, r := range cfg.Rules {
		check(r.Label(i), r.Browser, r.Profile)
	}
	for _, w := range warnings {
		fmt.Println("warn", w)
	}
	for _, m := range machine {
		fmt.Println("warn", m, "(links for it fall back to the default)")
	}
	for _, p := range problems {
		fmt.Println("err ", p)
	}
	if len(problems) > 0 {
		return fmt.Errorf("%d config error(s)", len(problems))
	}
	return nil
}

// ---- profiles / init ----

func cmdProfiles() error {
	cfg, _, err := config.Load()
	if err != nil {
		cfg = &config.Config{}
	}
	names := browser.KnownNames()
	for n := range cfg.Browsers {
		if !slices.Contains(names, n) {
			names = append(names, n)
		}
	}
	for _, n := range names {
		spec, err := browser.Lookup(n, cfg.Browsers)
		if err != nil {
			fmt.Printf("%s: %v\n", n, err)
			continue
		}
		exe, err := spec.Executable()
		if err != nil {
			continue // not installed
		}
		fmt.Printf("%s (%s)\n", n, exe)
		profiles, err := spec.Profiles()
		if err != nil {
			fmt.Printf("  no profiles found in %s\n", spec.UserDataDir)
			continue
		}
		for _, p := range profiles {
			fmt.Printf("  %-12s %s\n", p.Dir, p.Name)
		}
	}
	return nil
}

func cmdInit() error {
	cfg, _, err := config.Load()
	if err != nil {
		cfg = &config.Config{}
	}
	spec, err := browser.Detect(cfg.Browsers)
	if err != nil {
		return err
	}
	profiles, _ := spec.Profiles()
	sort.Slice(profiles, func(i, j int) bool { return profiles[i].Dir < profiles[j].Dir })
	def := "Default"
	var list []string
	for _, p := range profiles {
		if p.Dir == "Default" {
			def = p.Name
		}
		list = append(list, fmt.Sprintf("#   %q (%s)", p.Name, p.Dir))
	}
	fmt.Printf(`# atc config - save as %s
# Profiles are referenced by the name shown in the browser, so the same file
# works on machines where the profile folders differ.
#
# Profiles of %s on this machine:
%s

[default]
browser = %q
profile = %q

# First matching rule wins. url patterns:
#   "example.com"        the domain and its subdomains
#   "*.example.com"      subdomains only
#   "example.com/team"   that path and below
#   "re:^https://..."    regular expression on the full URL
# source matches the app that opened the link (see "atc test URL").

# [[rules]]
# name = "work"
# url = ["*.atlassian.net", "github.com/my-org"]
# profile = "Work"

# [[rules]]
# name = "chat links"
# source = ["slack", "teams*"]
# profile = "Work"
`, config.Path(), spec.Name, strings.Join(list, "\n"), spec.Name, def)
	return nil
}

// ---- install ----

func cmdInstall(args []string) error {
	fs := flag.NewFlagSet("install", flag.ContinueOnError)
	dry := fs.Bool("dry-run", false, "print what would be done")
	exe := fs.String("exec", "", "path of the atc binary to register (default: this binary)")
	if err := fs.Parse(args); err != nil {
		return err
	}
	path := *exe
	if path == "" {
		var err error
		if path, err = os.Executable(); err != nil {
			return err
		}
	}
	if !filepath.IsAbs(path) {
		return fmt.Errorf("--exec must be an absolute path, got %q", path)
	}
	return install.Install(path, *dry, func(s string) { fmt.Println(s) })
}

func cmdUninstall(args []string) error {
	fs := flag.NewFlagSet("uninstall", flag.ContinueOnError)
	dry := fs.Bool("dry-run", false, "print what would be done")
	if err := fs.Parse(args); err != nil {
		return err
	}
	return install.Uninstall(*dry, func(s string) { fmt.Println(s) })
}

// ---- logging ----

func logPath() string { return filepath.Join(config.StateDir(), "atc.log") }

// logf writes to stderr and appends to the log file (rotated at 1 MiB).
func logf(format string, a ...any) {
	line := fmt.Sprintf(format, a...)
	fmt.Fprintln(os.Stderr, line)
	p := logPath()
	if st, err := os.Stat(p); err == nil && st.Size() > 1<<20 {
		_ = os.Rename(p, p+".old")
	}
	if err := os.MkdirAll(filepath.Dir(p), 0o700); err != nil {
		return
	}
	f, err := os.OpenFile(p, os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0o600)
	if err != nil {
		return
	}
	// Logging is best effort: a failed write must not stop a link from opening.
	_, _ = fmt.Fprintf(f, "%s %s\n", time.Now().Format(time.RFC3339), line)
	_ = f.Close()
}
