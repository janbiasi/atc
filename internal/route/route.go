// Package route decides where a link goes. It is pure: no I/O, no OS calls,
// so the CLI, a future macOS app shim and a future browser-extension host
// can all share it.
package route

import (
	"net/url"
	"path"
	"regexp"
	"slices"
	"strings"

	"github.com/janbiasi/atc/internal/config"
)

// Decision is where a URL should open. Rule is -1 when no rule matched and
// the default target was used.
type Decision struct {
	Rule      int
	RuleLabel string
	Browser   string
	Profile   string
}

// Route returns the first matching rule's target, else the default target.
// sources are the names of the app that opened the link and its ancestors.
func Route(cfg *config.Config, u *url.URL, sources []string) Decision {
	for i, r := range cfg.Rules {
		if matchesAny(r.URL, func(p string) bool { return MatchURL(p, u) }) &&
			matchesAny(r.Source, func(p string) bool { return matchSource(p, sources) }) {
			return Decision{Rule: i, RuleLabel: r.Label(i), Browser: r.Browser, Profile: r.Profile}
		}
	}
	return Decision{Rule: -1, RuleLabel: "default", Browser: cfg.Default.Browser, Profile: cfg.Default.Profile}
}

// matchesAny is true for an empty pattern list (no constraint).
func matchesAny(patterns []string, match func(string) bool) bool {
	return len(patterns) == 0 || slices.ContainsFunc(patterns, match)
}

// MatchURL matches a pattern against a parsed URL.
//
//	example.com          example.com and any subdomain, any path
//	*.example.com        subdomains only
//	example.com/team     path /team and everything below it
//	example.com/*/wiki   * matches any characters, including "/"
//	re:^https://x\.com/  regular expression on the full URL
//
// A leading scheme ("https://") in a pattern is ignored. Host matching is
// case-insensitive and ignores the port.
func MatchURL(pattern string, u *url.URL) bool {
	if rest, ok := strings.CutPrefix(pattern, "re:"); ok {
		re, err := regexp.Compile(rest)
		return err == nil && re.MatchString(u.String())
	}
	if i := strings.Index(pattern, "://"); i >= 0 {
		pattern = pattern[i+3:]
	}
	hostPat, pathPat, hasPath := strings.Cut(pattern, "/")
	if !matchHost(strings.ToLower(hostPat), strings.ToLower(u.Hostname())) {
		return false
	}
	if !hasPath || pathPat == "" || pathPat == "*" {
		return true
	}
	return matchPath("/"+pathPat, u.EscapedPath())
}

func matchHost(pat, host string) bool {
	if host == "" || pat == "" {
		return false
	}
	if strings.Contains(pat, "*") {
		return glob(pat, host)
	}
	return host == pat || strings.HasSuffix(host, "."+pat)
}

func matchPath(pat, p string) bool {
	if p == "" {
		p = "/"
	}
	if strings.Contains(pat, "*") {
		return glob(pat, p)
	}
	pat = strings.TrimSuffix(pat, "/")
	return p == pat || strings.HasPrefix(p, pat+"/") || pat == ""
}

// matchSource matches a case-insensitive glob against any source name.
func matchSource(pat string, sources []string) bool {
	pat = strings.ToLower(pat)
	for _, s := range sources {
		if ok, _ := path.Match(pat, strings.ToLower(s)); ok {
			return true
		}
	}
	return false
}

// glob matches s against a pattern where * means "any characters".
func glob(pat, s string) bool {
	parts := strings.Split(pat, "*")
	var b strings.Builder
	b.WriteString("^")
	for i, part := range parts {
		if i > 0 {
			b.WriteString(".*")
		}
		b.WriteString(regexp.QuoteMeta(part))
	}
	b.WriteString("$")
	return regexp.MustCompile(b.String()).MatchString(s)
}
