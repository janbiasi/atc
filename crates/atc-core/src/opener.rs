//! Turns a routing decision into a running browser, falling back so that a
//! link is never dropped (`docs/adr/0003-never-drop-a-link.md`).

use std::fmt;
use std::path::Path;

use url::Url;

use crate::browser::{self, Spec};
use crate::config::Config;
use crate::route::Decision;
use crate::{Error, Result};

/// One target to try. An empty `browser` means the detected browser.
#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    /// Rule label or fallback step, for the log.
    pub why: String,
    pub browser: String,
    pub profile: String,
}

impl fmt::Display for Attempt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = if self.browser.is_empty() {
            "<detected>"
        } else {
            &self.browser
        };
        if self.profile.is_empty() {
            f.write_str(b)
        } else {
            write!(f, "{b}/{}", self.profile)
        }
    }
}

/// The targets to try for a decision, in order and without duplicates: the
/// decided target, the default target, the default browser without a
/// profile, then the detected browser.
pub fn attempts(cfg: &Config, d: &Decision) -> Vec<Attempt> {
    let attempt = |why: &str, browser: &str, profile: &str| Attempt {
        why: why.into(),
        browser: browser.into(),
        profile: profile.into(),
    };
    let mut all = vec![attempt(&d.rule_label, &d.browser, &d.profile)];
    if d.rule.is_some() {
        all.push(attempt(
            "fallback: default",
            &cfg.default.browser,
            &cfg.default.profile,
        ));
    }
    all.push(attempt("fallback: browser only", &cfg.default.browser, ""));
    all.push(attempt("fallback: detected browser", "", ""));

    let mut out: Vec<Attempt> = Vec::new();
    for a in all {
        if !out
            .iter()
            .any(|o| o.browser == a.browser && o.profile == a.profile)
        {
            out.push(a);
        }
    }
    out
}

/// Looks up a browser by name; an empty name means the detected browser.
pub fn spec(cfg: &Config, name: &str) -> Result<Spec> {
    if name.is_empty() {
        browser::detect(&cfg.browsers)
    } else {
        browser::lookup(name, &cfg.browsers)
    }
}

/// Resolves a browser and profile name to the command line that opens
/// `link` there.
pub fn command(
    cfg: &Config,
    browser_name: &str,
    profile: &str,
    link: &str,
) -> Result<(std::path::PathBuf, Vec<String>)> {
    let spec = spec(cfg, browser_name)?;
    let dir = spec.resolve_profile(profile)?;
    spec.command(&dir, link)
}

/// Tries each attempt for `d` until one launches. `link` is the string
/// handed to the browser, exactly as received; `u` is its parsed form, used
/// for the log. `launch` is [`browser::launch`] outside of tests.
pub fn open(
    cfg: &Config,
    link: &str,
    u: &Url,
    d: &Decision,
    launch: impl Fn(&Path, &[String]) -> Result<()>,
    mut log: impl FnMut(String),
) -> Result<()> {
    let mut errors = Vec::new();
    for a in attempts(cfg, d) {
        let result =
            command(cfg, &a.browser, &a.profile, link).and_then(|(exe, args)| launch(&exe, &args));
        match result {
            Ok(()) => {
                log(format!("{} -> {a} ({})", redact(u), a.why));
                return Ok(());
            }
            Err(e) => {
                log(format!("{}: {} failed: {e}", redact(u), a.why));
                errors.push(e.to_string());
            }
        }
    }
    Err(Error::new(errors.join("\n")))
}

/// Keeps only scheme and host, for logs: paths and queries of external
/// links often carry login or reset tokens.
pub fn redact(u: &Url) -> String {
    match u.host_str() {
        Some(h) if !h.is_empty() => format!("{}://{h}", u.scheme()),
        _ => format!("{}:", u.scheme()),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::browser::tests::fixture;
    use crate::config::{Browser, Target};

    /// A config whose default browser "fake" is a stub with two profiles.
    fn fake(dir: &Path) -> Config {
        let spec = fixture(dir, &[("Default", "Personal"), ("Profile 1", "Work")]);
        let mut cfg = Config {
            default: Target {
                browser: "fake".into(),
                profile: "Personal".into(),
            },
            ..Config::default()
        };
        cfg.browsers.insert(
            "fake".into(),
            Browser {
                command: spec.commands[0].clone(),
                user_data_dir: dir.to_string_lossy().into_owned(),
                args: None,
            },
        );
        cfg
    }

    fn decision(rule: Option<usize>, label: &str, browser: &str, profile: &str) -> Decision {
        Decision {
            rule,
            rule_label: label.into(),
            browser: browser.into(),
            profile: profile.into(),
        }
    }

    #[test]
    fn attempts_are_deduplicated() {
        let cfg = Config {
            default: Target {
                browser: "b".into(),
                profile: String::new(),
            },
            ..Config::default()
        };
        let got = attempts(&cfg, &decision(None, "default", "b", ""));
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0].why, "default");
        assert_eq!(got[1].browser, "");
    }

    #[test]
    fn falls_back_to_default_profile() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = fake(dir.path());
        let launched = RefCell::new(Vec::new());
        let mut logs = Vec::new();
        let link = "https://ghost.example/secret?token=abc";
        let u = Url::parse(link).unwrap();
        open(
            &cfg,
            link,
            &u,
            &decision(Some(0), "ghost", "fake", "Does Not Exist"),
            |_, args| {
                launched.borrow_mut().push(args.join(" "));
                Ok(())
            },
            |line| logs.push(line),
        )
        .unwrap();
        assert_eq!(
            *launched.borrow(),
            ["--profile-directory=Default https://ghost.example/secret?token=abc"]
        );
        assert_eq!(logs.len(), 2, "a failure and a success line: {logs:?}");
        assert!(
            logs.iter().all(|l| !l.contains("token")),
            "log leaks the path: {logs:?}"
        );
    }

    #[test]
    fn tries_every_attempt() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = fake(dir.path());
        let calls = RefCell::new(0);
        let u = Url::parse("https://example.com/").unwrap();
        let result = open(
            &cfg,
            u.as_str(),
            &u,
            &decision(Some(0), "r", "fake", "Work"),
            |_, _| {
                *calls.borrow_mut() += 1;
                Err(Error::new("boom"))
            },
            |_| {},
        );
        // Work, Personal, browser only; the detected browser may not exist here.
        assert!(result.is_err());
        assert!(*calls.borrow() >= 3, "calls = {}", calls.borrow());
    }

    #[test]
    fn redacts_to_scheme_and_host() {
        for (input, want) in [
            (
                "https://user:pw@example.com:8443/reset?token=x",
                "https://example.com",
            ),
            ("file:///home/u/page.html", "file:"),
        ] {
            assert_eq!(redact(&Url::parse(input).unwrap()), want, "{input}");
        }
    }
}
