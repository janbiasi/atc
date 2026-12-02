//! Loading atc's rule file.
//!
//! The config lives at `~/.config/atc/config.toml` on every OS, macOS
//! included, so one path works for dotfiles managers like stow
//! (`docs/adr/0002-dotfiles-friendly-config.md`). The router only reads it.
//!
//! An optional `config.local.toml` next to it (the overlay) is merged on top:
//! its rules are evaluated first and its `[default]` / `[browsers]` entries
//! override.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::route::UrlPattern;
use crate::{Error, Result};

/// A browser and a profile in it. `profile` is the name shown in the
/// browser's profile menu (e.g. "Work") or a profile folder ("Profile 1").
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Target {
    pub browser: String,
    pub profile: String,
}

/// Overrides or defines a browser. All fields are optional for the built-in
/// browsers (brave, brave-origin, chrome, chromium, vivaldi, edge).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Browser {
    /// Executable path or name in `$PATH`.
    pub command: String,
    /// Folder that holds `Local State`.
    pub user_data_dir: String,
    /// Extra arguments before the URL.
    pub args: Option<Vec<String>>,
}

/// Routes matching links to a target. A rule matches when one of its URL
/// patterns AND one of its source patterns match; an empty list does not
/// constrain. The first matching rule wins (`docs/adr/0006-rule-matching-semantics.md`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub name: String,
    pub url: Vec<UrlPattern>,
    pub source: Vec<String>,
    /// Defaults to `default.browser`.
    pub browser: String,
    pub profile: String,
}

impl Rule {
    /// Human-readable rule name for logs; `index` is the rule's position.
    pub fn label(&self, index: usize) -> String {
        if self.name.is_empty() {
            format!("rule #{}", index.saturating_add(1))
        } else {
            self.name.clone()
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Config {
    pub default: Target,
    pub browsers: BTreeMap<String, Browser>,
    pub rules: Vec<Rule>,
    /// Files that were actually loaded, for diagnostics.
    #[serde(skip)]
    pub files: Vec<PathBuf>,
}

/// `$XDG_CONFIG_HOME/atc`, else `~/.config/atc`.
pub fn dir() -> PathBuf {
    match env::var_os("XDG_CONFIG_HOME") {
        Some(d) if !d.is_empty() => PathBuf::from(d).join("atc"),
        _ => home().join(".config").join("atc"),
    }
}

/// The main config file, honouring `$ATC_CONFIG`.
pub fn path() -> PathBuf {
    match env::var("ATC_CONFIG") {
        Ok(p) if !p.is_empty() => expand_home(&p),
        _ => dir().join("config.toml"),
    }
}

/// The overlay next to a main config file.
pub fn local_path_for(main: &Path) -> PathBuf {
    main.parent()
        .unwrap_or(Path::new("."))
        .join("config.local.toml")
}

/// The overlay next to the main config.
pub fn local_path() -> PathBuf {
    local_path_for(&path())
}

/// `$XDG_STATE_HOME/atc`, else `~/.local/state/atc` (all OSes).
pub fn state_dir() -> PathBuf {
    match env::var_os("XDG_STATE_HOME") {
        Some(d) if !d.is_empty() => PathBuf::from(d).join("atc"),
        _ => home().join(".local").join("state").join("atc"),
    }
}

/// The router's log, in [`state_dir`]. It records scheme and host only.
pub fn log_path() -> PathBuf {
    state_dir().join("atc.log")
}

/// Creates `dir` (and parents) readable only by the user, for state like
/// the log, which names the sites a user opens.
pub fn create_private_dir(dir: &Path) -> io::Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir)
}

/// Reads the main config and its overlay; see [`load_from`].
pub fn load() -> Result<(Config, Vec<String>)> {
    load_from(&path())
}

/// Reads the config at `main` and the overlay next to it. Missing files are
/// not an error: atc then routes everything to the detected browser. A
/// broken overlay is reported as a warning and ignored, so a valid shared
/// config still applies. Warnings also report unknown keys (usually typos).
pub fn load_from(main: &Path) -> Result<(Config, Vec<String>)> {
    let mut warnings = Vec::new();
    let mut cfg = match load_file(main, &mut warnings)? {
        Some(c) => Config {
            files: vec![main.to_path_buf()],
            ..c
        },
        None => Config::default(),
    };
    let local = local_path_for(main);
    match load_file(&local, &mut warnings) {
        Ok(Some(o)) => {
            cfg.merge(o);
            cfg.files.push(local);
        }
        Ok(None) => {}
        Err(e) => warnings.push(format!("ignoring broken overlay: {e}")),
    }
    cfg.normalize();
    Ok((cfg, warnings))
}

fn load_file(path: &Path, warnings: &mut Vec<String>) -> Result<Option<Config>> {
    let data = match fs::read_to_string(path) {
        Ok(d) => d,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::new(format!("{}: {e}", path.display()))),
    };
    let fail = |e: &dyn std::fmt::Display| Error::new(format!("{}: {e}", path.display()));
    let de = toml::Deserializer::parse(&data).map_err(|e| fail(&e))?;
    let mut unknown = Vec::new();
    let cfg: Config = serde_ignored::deserialize(de, |key| unknown.push(key.to_string()))
        .map_err(|e| fail(&e))?;
    for key in unknown {
        warnings.push(format!("{}: unknown key \"{key}\"", path.display()));
    }
    Ok(Some(cfg))
}

impl Config {
    fn merge(&mut self, o: Config) {
        if !o.default.browser.is_empty() {
            self.default.browser = o.default.browser;
        }
        if !o.default.profile.is_empty() {
            self.default.profile = o.default.profile;
        }
        for (name, b) in o.browsers {
            let base = self.browsers.entry(name).or_default();
            if !b.command.is_empty() {
                base.command = b.command;
            }
            if !b.user_data_dir.is_empty() {
                base.user_data_dir = b.user_data_dir;
            }
            if b.args.is_some() {
                base.args = b.args;
            }
        }
        let mut rules = o.rules;
        rules.append(&mut self.rules);
        self.rules = rules;
    }

    fn normalize(&mut self) {
        for r in &mut self.rules {
            if r.browser.is_empty() {
                r.browser = self.default.browser.clone();
            }
        }
    }

    /// Config problems that don't depend on the machine.
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (i, r) in self.rules.iter().enumerate() {
            if r.url.is_empty() && r.source.is_empty() {
                problems.push(format!(
                    "{}: needs at least one url or source pattern",
                    r.label(i)
                ));
            }
            if r.browser.is_empty() && r.profile.is_empty() {
                problems.push(format!("{}: needs a profile or browser", r.label(i)));
            }
            for p in &r.url {
                if let Some(e) = p.error() {
                    problems.push(format!(
                        "{}: invalid regex in \"{}\" (it never matches): {e}",
                        r.label(i),
                        p.as_str()
                    ));
                }
            }
        }
        problems
    }
}

/// Replaces a leading `~/` with the home directory.
pub fn expand_home(p: &str) -> PathBuf {
    if p == "~" {
        home()
    } else if let Some(rest) = p.strip_prefix("~/") {
        home().join(rest)
    } else {
        PathBuf::from(p)
    }
}

fn home() -> PathBuf {
    env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, content: &str) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, content).unwrap();
        p
    }

    #[test]
    fn merges_local_overlay() {
        let dir = tempfile::tempdir().unwrap();
        let main = write(
            dir.path(),
            "config.toml",
            r#"
[default]
browser = "brave"
profile = "Personal"

[browsers.brave]
args = ["--a"]

[[rules]]
name = "shared"
url = ["example.com"]
profile = "Work"
"#,
        );
        write(
            dir.path(),
            "config.local.toml",
            r#"
[default]
profile = "Home"

[browsers.brave]
command = "/opt/brave"

[[rules]]
name = "local"
url = ["example.org"]
profile = "Client"
browser = "chrome"

[[rules]]
priority = 1
"#,
        );
        let (cfg, warnings) = load_from(&main).unwrap();
        assert_eq!(cfg.default.browser, "brave");
        assert_eq!(cfg.default.profile, "Home");
        let b = &cfg.browsers["brave"];
        assert_eq!(b.command, "/opt/brave");
        assert_eq!(b.args.as_deref(), Some(&["--a".to_string()][..]));
        let names: Vec<_> = cfg.rules.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["local", "", "shared"]);
        assert_eq!(
            cfg.rules[2].browser, "brave",
            "rule browser defaults to default.browser"
        );
        assert_eq!(cfg.rules[0].browser, "chrome");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("priority"), "{warnings:?}");
        assert_eq!(cfg.validate().len(), 1, "{:?}", cfg.validate());
        assert_eq!(cfg.files.len(), 2);
    }

    #[test]
    fn invalid_regex_is_a_problem() {
        let dir = tempfile::tempdir().unwrap();
        let main = write(
            dir.path(),
            "config.toml",
            r#"
[default]
profile = "Personal"

[[rules]]
name = "broken"
url = ["re:[invalid", "example.com"]
profile = "Work"
"#,
        );
        let (cfg, _) = load_from(&main).unwrap();
        assert_eq!(cfg.rules[0].url[1].as_str(), "example.com");
        assert_eq!(
            cfg.validate(),
            [
                r#"broken: invalid regex in "re:[invalid" (it never matches): unclosed character class"#
            ]
        );
    }

    #[test]
    fn missing_config_is_fine() {
        let dir = tempfile::tempdir().unwrap();
        let (cfg, warnings) = load_from(&dir.path().join("none.toml")).unwrap();
        assert!(cfg.files.is_empty());
        assert!(warnings.is_empty());
    }

    #[test]
    fn broken_config_fails() {
        let dir = tempfile::tempdir().unwrap();
        let main = write(dir.path(), "config.toml", "[default\n");
        assert!(load_from(&main).is_err());
    }

    #[test]
    fn broken_overlay_keeps_main_config() {
        let dir = tempfile::tempdir().unwrap();
        let main = write(
            dir.path(),
            "config.toml",
            "[default]\nprofile = \"Personal\"\n",
        );
        write(dir.path(), "config.local.toml", "[default\n");
        let (cfg, warnings) = load_from(&main).unwrap();
        assert_eq!(cfg.default.profile, "Personal");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }
}
