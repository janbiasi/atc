//! Deciding where a link goes. Pure: no I/O and no OS calls, so the router,
//! the config editor and a future native host can all share it.

use std::sync::OnceLock;

use regex::Regex;
use serde::Deserialize;
use url::Url;

use crate::config::{Config, Rule};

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
        if matches_any(&r.url, |p: &UrlPattern| match_url(p, u))
            && matches_any(&r.source, |p: &String| match_source(p, sources))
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
fn matches_any<P>(patterns: &[P], matches: impl Fn(&P) -> bool) -> bool {
    patterns.is_empty() || patterns.iter().any(matches)
}

/// How one of a rule's pattern lists fared against a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// The list is empty, so it doesn't constrain.
    Any,
    /// The pattern at this index is the first that matched.
    Hit(usize),
    /// No pattern matched.
    Miss,
}

impl Check {
    pub fn passed(self) -> bool {
        self != Check::Miss
    }
}

/// How one rule fared against a link: its URL patterns and its source
/// patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleCheck {
    pub url: Check,
    pub source: Check,
}

impl RuleCheck {
    /// True when the rule matches the link (both lists passed).
    pub fn matched(self) -> bool {
        self.url.passed() && self.source.passed()
    }

    /// One line on why `rule` (the rule this check is for) matched or not,
    /// e.g. `no url pattern matches` or `url "github.com", source "slack"`.
    pub fn reason(self, rule: &Rule) -> String {
        match (self.url, self.source) {
            (Check::Miss, Check::Miss) => "no url and no source pattern matches".into(),
            (Check::Miss, _) => "no url pattern matches".into(),
            (_, Check::Miss) => "no source pattern matches".into(),
            (url, source) => {
                let mut parts = Vec::new();
                if let Check::Hit(i) = url
                    && let Some(p) = rule.url.get(i)
                {
                    parts.push(format!("url \"{}\"", p.as_str()));
                }
                if let Check::Hit(i) = source
                    && let Some(p) = rule.source.get(i)
                {
                    parts.push(format!("source \"{p}\""));
                }
                if parts.is_empty() {
                    "matches every link".into()
                } else {
                    parts.join(", ")
                }
            }
        }
    }
}

/// Checks each rule in config order against a link, to show why [`route`]
/// picks the rule it does: the first rule whose check matched. Unlike
/// `route`, it also checks the source patterns of a rule whose URL patterns
/// missed.
///
/// The iterator is lazy. Stop at the first match unless every rule is
/// needed: checking a rule compiles its `re:` patterns.
pub fn explain<'a>(
    cfg: &'a Config,
    u: &'a Url,
    sources: &'a [String],
) -> impl Iterator<Item = RuleCheck> + 'a {
    cfg.rules.iter().map(move |r| RuleCheck {
        url: check(&r.url, |p| match_url(p, u)),
        source: check(&r.source, |p| match_source(p, sources)),
    })
}

fn check<P>(patterns: &[P], matches: impl Fn(&P) -> bool) -> Check {
    if patterns.is_empty() {
        return Check::Any;
    }
    patterns
        .iter()
        .position(matches)
        .map_or(Check::Miss, Check::Hit)
}

/// A rule's URL pattern as written in the config (see [`match_url`]).
///
/// A `re:` pattern is compiled the first time it is needed and kept, so it
/// is never compiled twice. Not at load: compiling costs ~0.2ms per pattern
/// on musl, and a link that an early rule claims shouldn't pay for the
/// regexes in later rules.
#[derive(Debug, Clone, Deserialize)]
#[serde(from = "String")]
pub struct UrlPattern {
    raw: String,
    /// The compiled `re:` pattern, or why it doesn't compile.
    re: OnceLock<Result<Regex, String>>,
}

impl UrlPattern {
    /// The pattern exactly as written.
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    /// Why a `re:` pattern doesn't compile. Such a pattern never matches.
    pub fn error(&self) -> Option<&str> {
        self.regex()?.as_ref().err().map(String::as_str)
    }

    /// `None` unless this is a `re:` pattern.
    fn regex(&self) -> Option<&Result<Regex, String>> {
        let src = self.raw.strip_prefix("re:")?;
        Some(self.re.get_or_init(|| {
            Regex::new(src).map_err(|e| {
                // A syntax error spans several lines and ends with the cause.
                let msg = e.to_string();
                let last = msg.lines().last().unwrap_or_default();
                last.strip_prefix("error: ").unwrap_or(last).to_string()
            })
        }))
    }
}

impl From<String> for UrlPattern {
    fn from(raw: String) -> Self {
        Self {
            raw,
            re: OnceLock::new(),
        }
    }
}

impl From<&str> for UrlPattern {
    fn from(raw: &str) -> Self {
        raw.to_string().into()
    }
}

/// Two patterns are equal when they are written the same.
impl PartialEq for UrlPattern {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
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
pub fn match_url(pattern: &UrlPattern, u: &Url) -> bool {
    if let Some(re) = pattern.regex() {
        return re.as_ref().is_ok_and(|re| re.is_match(u.as_str()));
    }
    let pattern = pattern.as_str();
    let pattern = pattern.split_once("://").map_or(pattern, |(_, rest)| rest);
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
pub fn match_source(pat: &str, sources: &[String]) -> bool {
    let pat = pat.to_lowercase();
    sources.iter().any(|s| glob(&pat, &s.to_lowercase()))
}

/// Matches `s` against a pattern where `*` means "any characters".
///
/// No regex: building one per match dominated routing time (~0.3ms each on
/// musl). The first and last parts anchor the ends; the parts between are
/// found left to right in what remains, and the leftmost hit is always safe
/// to take.
fn glob(pat: &str, s: &str) -> bool {
    let mut parts = pat.split('*');
    let first = parts.next().unwrap_or("");
    let Some(last) = parts.next_back() else {
        return s == pat;
    };
    // Stripping the suffix from what follows the prefix keeps the two from
    // sharing characters.
    let Some(mut rest) = s.strip_prefix(first).and_then(|r| r.strip_suffix(last)) else {
        return false;
    };
    for part in parts {
        match rest.split_once(part) {
            Some((_, after)) => rest = after,
            None => return false,
        }
    }
    true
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
                match_url(&pattern.into(), &url(u)),
                want,
                "match_url({pattern:?}, {u:?})"
            );
        }
    }

    #[test]
    fn url_pattern_compiles_regex_lazily() {
        let p = UrlPattern::from(r"re:^https://x\.com/");
        assert_eq!(p.as_str(), r"re:^https://x\.com/");
        assert!(p.re.get().is_none(), "not compiled before first use");
        assert!(match_url(&p, &url("https://x.com/a")));
        assert!(matches!(p.re.get(), Some(Ok(_))));
        assert_eq!(p.error(), None);

        let plain = UrlPattern::from("x.com");
        assert!(match_url(&plain, &url("https://x.com/")));
        assert_eq!(plain.error(), None);
        assert!(plain.re.get().is_none(), "plain patterns never compile");

        let bad = UrlPattern::from("re:[invalid");
        assert_eq!(bad.error(), Some("unclosed character class"));
        assert!(!match_url(&bad, &url("https://x.com/")));
    }

    #[test]
    fn glob_table() {
        let cases = [
            ("", "", true),
            ("", "a", false),
            ("*", "", true),
            ("*", "anything/at.all", true),
            ("**", "x", true),
            ("abc", "abc", true),
            ("abc", "abcd", false),
            ("abc*", "abcd", true),
            ("abc*", "ab", false),
            ("*.example.com", "a.b.example.com", true),
            ("*.example.com", "example.com", false),
            ("a*b*c", "abc", true),
            ("a*b*c", "axxbyyc", true),
            ("a*b*c", "acb", false),
            ("a**b", "ab", true),
            // Prefix and suffix may not share characters.
            ("ab*ba", "aba", false),
            ("ab*ba", "abba", true),
            ("a*a*a", "aa", false),
            ("a*a*a", "aaa", true),
            // A later part must not be matched inside the suffix.
            ("a*bc*c", "abc", false),
            ("a*bc*c", "abcc", true),
            ("/team/*/wiki", "/team/x/y/wiki", true),
            ("/team/*/wiki", "/team/wiki", false),
            // Regex metacharacters are literal.
            ("a.c", "abc", false),
            ("(x)+", "(x)+", true),
        ];
        for (pat, s, want) in cases {
            assert_eq!(glob(pat, s), want, "glob({pat:?}, {s:?})");
        }
    }

    #[test]
    fn route_table() {
        let rule = |name: &str, url: &[&str], source: &[&str], browser: &str, profile: &str| Rule {
            name: name.into(),
            url: url.iter().map(|&s| s.into()).collect(),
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
            assert_eq!(
                explain(&cfg, &url(u), &sources).position(RuleCheck::matched),
                d.rule,
                "explain and route disagree on {u:?}, {sources:?}"
            );
        }
    }

    #[test]
    fn explain_table() {
        use Check::{Any, Hit, Miss};
        let rule = |url: &[&str], source: &[&str]| Rule {
            url: url.iter().map(|&s| s.into()).collect(),
            source: source.iter().map(|s| s.to_string()).collect(),
            profile: "Work".into(),
            ..Rule::default()
        };
        let cfg = Config {
            rules: vec![
                rule(&["example.org", "github.com"], &["slack"]),
                rule(&["*.atlassian.net"], &[]),
                rule(&[], &["teams*", "slack"]),
            ],
            ..Config::default()
        };
        /// The url and source check of each rule.
        type Want = [(Check, Check); 3];
        let cases: [(&str, &[&str], Want); 3] = [
            (
                "https://github.com/x",
                &["Slack"],
                [(Hit(1), Hit(0)), (Miss, Any), (Any, Hit(1))],
            ),
            (
                "https://github.com/x",
                &["kitty"],
                [(Hit(1), Miss), (Miss, Any), (Any, Miss)],
            ),
            (
                "https://acme.atlassian.net/",
                &["slack"],
                [(Miss, Hit(0)), (Hit(0), Any), (Any, Hit(1))],
            ),
        ];
        for (u, sources, want) in cases {
            let sources: Vec<String> = sources.iter().map(|s| s.to_string()).collect();
            let got: Vec<(Check, Check)> = explain(&cfg, &url(u), &sources)
                .map(|c| (c.url, c.source))
                .collect();
            assert_eq!(got, want, "explain({u:?}, {sources:?})");
        }
    }

    #[test]
    fn reason_table() {
        use Check::{Any, Hit, Miss};
        let r = Rule {
            url: vec!["github.com".into()],
            source: vec!["slack".into()],
            ..Rule::default()
        };
        let cases = [
            (Hit(0), Hit(0), r#"url "github.com", source "slack""#),
            (Hit(0), Any, r#"url "github.com""#),
            (Any, Any, "matches every link"),
            (Miss, Hit(0), "no url pattern matches"),
            (Hit(0), Miss, "no source pattern matches"),
            (Miss, Miss, "no url and no source pattern matches"),
        ];
        for (url, source, want) in cases {
            assert_eq!(RuleCheck { url, source }.reason(&r), want);
        }
    }

    #[test]
    fn explain_is_lazy() {
        let cfg = Config {
            rules: vec![
                Rule {
                    url: vec!["example.com".into()],
                    ..Rule::default()
                },
                Rule {
                    url: vec![r"re:^https://x\.com/".into()],
                    ..Rule::default()
                },
            ],
            ..Config::default()
        };
        let u = url("https://example.com/");
        let first = explain(&cfg, &u, &[]).position(RuleCheck::matched);
        assert_eq!(first, Some(0));
        assert!(
            cfg.rules[1].url[0].re.get().is_none(),
            "a rule after the match was checked"
        );
    }
}
