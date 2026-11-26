package route

import (
	"net/url"
	"testing"

	"github.com/janbiasi/atc/internal/config"
)

func mustURL(t *testing.T, s string) *url.URL {
	t.Helper()
	u, err := url.Parse(s)
	if err != nil {
		t.Fatal(err)
	}
	return u
}

func TestMatchURL(t *testing.T) {
	cases := []struct {
		pattern, url string
		want         bool
	}{
		{"github.com", "https://github.com/", true},
		{"github.com", "https://GITHUB.com:443/x", true},
		{"github.com", "https://gist.github.com/x", true},
		{"github.com", "https://notgithub.com/", false},
		{"github.com", "https://evil.com/?q=github.com", false},
		{"github.com", "https://github.com.evil.com/", false},
		{"*.atlassian.net", "https://acme.atlassian.net/browse/X-1", true},
		{"*.atlassian.net", "https://atlassian.net/", false},
		{"github.com/acme", "https://github.com/acme", true},
		{"github.com/acme", "https://github.com/acme/repo/pulls", true},
		{"github.com/acme", "https://github.com/acme-other", false},
		{"github.com/acme/", "https://github.com/acme/repo", true},
		{"github.com/acme*", "https://github.com/acme-other", true},
		{"github.com/*/wiki", "https://github.com/acme/repo/wiki", true},
		{"github.com/*/wiki", "https://github.com/acme/repo/issues", false},
		{"https://github.com/acme", "http://github.com/acme/x", true},
		{"re:^https://github\\.com/acme/", "https://github.com/acme/x", true},
		{"re:^https://github\\.com/acme/", "http://github.com/acme/x", false},
		{"re:[invalid", "https://github.com/", false},
		{"github.com", "file:///home/user/github.com", false},
		{"github.com", "mailto:someone@github.com", false},
	}
	for _, c := range cases {
		if got := MatchURL(c.pattern, mustURL(t, c.url)); got != c.want {
			t.Errorf("MatchURL(%q, %q) = %v, want %v", c.pattern, c.url, got, c.want)
		}
	}
}

func TestRoute(t *testing.T) {
	cfg := &config.Config{
		Default: config.Target{Browser: "brave", Profile: "Personal"},
		Rules: []config.Rule{
			{Name: "slack-github", URL: []string{"github.com"}, Source: []string{"slack"}, Browser: "brave", Profile: "Work"},
			{Name: "jira", URL: []string{"*.atlassian.net"}, Browser: "brave", Profile: "Work"},
			{Name: "from-teams", Source: []string{"teams*"}, Browser: "chrome", Profile: "Client"},
		},
	}
	cases := []struct {
		url     string
		sources []string
		rule    string
		profile string
	}{
		{"https://github.com/x", []string{"Slack", "systemd"}, "slack-github", "Work"},
		{"https://github.com/x", []string{"kitty"}, "default", "Personal"},
		{"https://acme.atlassian.net/", nil, "jira", "Work"},
		{"https://example.com/", []string{"teams-for-linux"}, "from-teams", "Client"},
		{"https://example.com/", nil, "default", "Personal"},
	}
	for _, c := range cases {
		d := Route(cfg, mustURL(t, c.url), c.sources)
		if d.RuleLabel != c.rule || d.Profile != c.profile {
			t.Errorf("Route(%q, %v) = %s/%s, want %s/%s", c.url, c.sources, d.RuleLabel, d.Profile, c.rule, c.profile)
		}
	}
}
