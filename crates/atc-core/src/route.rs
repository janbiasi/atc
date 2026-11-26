//! Deciding where a link goes. Pure: no I/O and no OS calls, so the router,
//! the config editor and a future native host can all share it.

use regex::Regex;
use url::Url;

use crate::config::Config;

/// Where a URL should open. `rule` is `None` when no rule matched and the
/// default target was used.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub rule: Option<usize>,
    pub rule_label: String,
    pub browser: String,
    pub profile: String,
}

/// Returns the first matching rule's target, else the default target.
/// `sources` are the names of the app that opened the link and its ancestors.
pub fn route(cfg: &Config, u: &Url, sources: &[String]) -> Decision {
    for (i, r) in cfg.rules.iter().enumerate() {
        if matches_any(&r.url, |p| match_url(p, u))
            && matches_any(&r.source, |p| match_source(p, sources))
        {
            return Decision {
                rule: Some(i),
                rule_label: r.label(i),
                browser: r.browser.clone(),
                profile: r.profile.clone(),
            };
        }
    }
    Decision {
        rule: None,
        rule_label: "default".into(),
        browser: cfg.default.browser.clone(),
        profile: cfg.default.profile.clone(),
    }
}

/// True for an empty pattern list (no constraint).
fn matches_any(patterns: &[String], matches: impl Fn(&str) -> bool) -> bool {
    patterns.is_empty() || patterns.iter().any(|p| matches(p))
}

/// Matches a pattern against a parsed URL.
///
/// ```text
/// example.com          example.com and any subdomain, any path
/// *.example.com        subdomains only
/// example.com/team     path /team and everything below it
/// example.com/*/wiki   * matches any characters, including "/"
/// re:^https://x\.com/  regular expression on the full URL
/// ```
///
/// A leading scheme ("https://") in a pattern is ignored. Host matching is
/// case-insensitive and ignores the port.
pub fn match_url(pattern: &str, u: &Url) -> bool {
    if let Some(re) = pattern.strip_prefix("re:") {
        return Regex::new(re).is_ok_and(|re| re.is_match(u.as_str()));
    }
    let pattern = match pattern.find("://") {
        Some(i) => &pattern[i + 3..],
        None => pattern,
    };
    let (host_pat, path_pat) = match pattern.split_once('/') {
        Some((h, p)) => (h, Some(p)),
        None => (pattern, None),
    };
    let host = u.host_str().unwrap_or("").to_lowercase();
    if !match_host(&host_pat.to_lowercase(), &host) {
        return false;
    }
    match path_pat {
        None | Some("") | Some("*") => true,
        Some(p) => match_path(&format!("/{p}"), u.path()),
    }
}

fn match_host(pat: &str, host: &str) -> bool {
    if host.is_empty() || pat.is_empty() {
        return false;
    }
    if pat.contains('*') {
        return glob(pat, host);
    }
    host == pat || host.ends_with(&format!(".{pat}"))
}

fn match_path(pat: &str, path: &str) -> bool {
    let path = if path.is_empty() { "/" } else { path };
    if pat.contains('*') {
        return glob(pat, path);
    }
    let pat = pat.trim_end_matches('/');
    pat.is_empty() || path == pat || path.starts_with(&format!("{pat}/"))
}

/// Matches a case-insensitive glob against any source name.
fn match_source(pat: &str, sources: &[String]) -> bool {
    let pat = pat.to_lowercase();
    sources.iter().any(|s| glob(&pat, &s.to_lowercase()))
}

/// Matches `s` against a pattern where `*` means "any characters".
fn glob(pat: &str, s: &str) -> bool {
    let body: Vec<String> = pat.split('*').map(regex::escape).collect();
    Regex::new(&format!("^{}$", body.join(".*"))).is_ok_and(|re| re.is_match(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Rule, Target};

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn match_url_table() {
        let cases = [
            ("github.com", "https://github.com/", true),
            ("github.com", "https://GITHUB.com:443/x", true),
            ("github.com", "https://gist.github.com/x", true),
            ("github.com", "https://notgithub.com/", false),
            ("github.com", "https://evil.com/?q=github.com", false),
            ("github.com", "https://github.com.evil.com/", false),
            (
                "*.atlassian.net",
                "https://acme.atlassian.net/browse/X-1",
                true,
            ),
            ("*.atlassian.net", "https://atlassian.net/", false),
            ("github.com/acme", "https://github.com/acme", true),
            (
                "github.com/acme",
                "https://github.com/acme/repo/pulls",
                true,
            ),
            ("github.com/acme", "https://github.com/acme-other", false),
            ("github.com/acme/", "https://github.com/acme/repo", true),
            ("github.com/acme*", "https://github.com/acme-other", true),
            (
                "github.com/*/wiki",
                "https://github.com/acme/repo/wiki",
                true,
            ),
            (
                "github.com/*/wiki",
                "https://github.com/acme/repo/issues",
                false,
            ),
            ("https://github.com/acme", "http://github.com/acme/x", true),
            (
                r"re:^https://github\.com/acme/",
                "https://github.com/acme/x",
                true,
            ),
            (
                r"re:^https://github\.com/acme/",
                "http://github.com/acme/x",
                false,
            ),
            ("re:[invalid", "https://github.com/", false),
            ("github.com", "file:///home/user/github.com", false),
            ("github.com", "mailto:someone@github.com", false),
        ];
        for (pattern, u, want) in cases {
            assert_eq!(
                match_url(pattern, &url(u)),
                want,
                "match_url({pattern:?}, {u:?})"
            );
        }
    }

    #[test]
    fn route_table() {
        let rule = |name: &str, url: &[&str], source: &[&str], browser: &str, profile: &str| Rule {
            name: name.into(),
            url: url.iter().map(|s| s.to_string()).collect(),
            source: source.iter().map(|s| s.to_string()).collect(),
            browser: browser.into(),
            profile: profile.into(),
        };
        let cfg = Config {
            default: Target {
                browser: "brave".into(),
                profile: "Personal".into(),
            },
            rules: vec![
                rule("slack-github", &["github.com"], &["slack"], "brave", "Work"),
                rule("jira", &["*.atlassian.net"], &[], "brave", "Work"),
                rule("from-teams", &[], &["teams*"], "chrome", "Client"),
            ],
            ..Config::default()
        };
        let cases: [(&str, &[&str], &str, &str); 5] = [
            (
                "https://github.com/x",
                &["Slack", "systemd"],
                "slack-github",
                "Work",
            ),
            ("https://github.com/x", &["kitty"], "default", "Personal"),
            ("https://acme.atlassian.net/", &[], "jira", "Work"),
            (
                "https://example.com/",
                &["teams-for-linux"],
                "from-teams",
                "Client",
            ),
            ("https://example.com/", &[], "default", "Personal"),
        ];
        for (u, sources, label, profile) in cases {
            let sources: Vec<String> = sources.iter().map(|s| s.to_string()).collect();
            let d = route(&cfg, &url(u), &sources);
            assert_eq!(
                (d.rule_label.as_str(), d.profile.as_str()),
                (label, profile),
                "route({u:?}, {sources:?})"
            );
        }
    }
}
