//! Where Chromium-based browsers live, their profiles, and launching them in
//! a given profile.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::{self, expand_home};
use crate::{Error, Result};

/// A browser after merging the built-in entry with config overrides.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub name: String,
    /// Candidates: absolute paths, or names looked up in `$PATH`.
    pub commands: Vec<String>,
    pub user_data_dir: PathBuf,
    pub args: Vec<String>,
}

/// One browser profile: its folder name and its display name.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub dir: String,
    pub name: String,
}

/// The built-in browsers for this OS, in detection order.
pub fn known() -> Vec<Spec> {
    known_os()
}

/// The built-in browser names.
pub fn known_names() -> Vec<String> {
    known().into_iter().map(|s| s.name).collect()
}

/// The built-in browser names, then the ones only the config defines.
pub fn all_names(overrides: &BTreeMap<String, config::Browser>) -> Vec<String> {
    let mut names = known_names();
    for n in overrides.keys() {
        if !names.contains(n) {
            names.push(n.clone());
        }
    }
    names
}

/// What this machine has of a browser atc knows about.
#[derive(Debug)]
pub enum Found {
    /// Its command exists. `profiles` fails when the browser has no
    /// readable `Local State`, e.g. because it never ran.
    Installed {
        spec: Spec,
        exe: PathBuf,
        profiles: Result<Vec<Profile>>,
    },
    NotInstalled,
    /// The config defines it badly.
    Invalid(Error),
}

/// Every browser from [`all_names`] and what this machine has of it.
pub fn survey(overrides: &BTreeMap<String, config::Browser>) -> Vec<(String, Found)> {
    all_names(overrides)
        .into_iter()
        .map(|n| {
            let found = match lookup(&n, overrides) {
                Err(e) => Found::Invalid(e),
                Ok(spec) => match spec.executable() {
                    Err(_) => Found::NotInstalled,
                    Ok(exe) => Found::Installed {
                        profiles: spec.profiles(),
                        spec,
                        exe,
                    },
                },
            };
            (n, found)
        })
        .collect()
}

/// Merges the built-in browser called `name` with overrides from the config.
/// Browsers that exist only in the config need at least a command.
pub fn lookup(name: &str, overrides: &BTreeMap<String, config::Browser>) -> Result<Spec> {
    let mut spec = known().into_iter().find(|k| k.name == name);
    if let Some(o) = overrides.get(name) {
        let s = spec.get_or_insert_with(|| Spec {
            name: name.into(),
            commands: vec![],
            user_data_dir: PathBuf::new(),
            args: vec![],
        });
        if !o.command.is_empty() {
            s.commands = vec![expand_home(&o.command).to_string_lossy().into_owned()];
        }
        if !o.user_data_dir.is_empty() {
            s.user_data_dir = expand_home(&o.user_data_dir);
        }
        if let Some(args) = &o.args {
            s.args = args.clone();
        }
    }
    let spec = spec.ok_or_else(|| {
        Error::new(format!(
            "unknown browser \"{name}\" (built-in: {}; or define [browsers.{name}] with a command)",
            known_names().join(", ")
        ))
    })?;
    if spec.commands.is_empty() {
        return Err(Error::new(format!("browser \"{name}\" has no command")));
    }
    Ok(spec)
}

/// The first built-in browser (after overrides) that is installed and has
/// been run at least once (has a `Local State` file).
pub fn detect(overrides: &BTreeMap<String, config::Browser>) -> Result<Spec> {
    known()
        .iter()
        .filter_map(|k| lookup(&k.name, overrides).ok())
        .find(|s| s.executable().is_ok() && s.user_data_dir.join("Local State").is_file())
        .ok_or_else(|| {
            Error::new("no supported browser found; set [default] browser in the config")
        })
}

impl Spec {
    /// The first candidate command that exists.
    pub fn executable(&self) -> Result<PathBuf> {
        for c in &self.commands {
            if c.contains('/') {
                let p = PathBuf::from(c);
                if is_executable(&p) {
                    return Ok(p);
                }
                continue;
            }
            if let Some(paths) = env::var_os("PATH")
                && let Some(p) = env::split_paths(&paths)
                    .map(|d| d.join(c))
                    .find(|p| is_executable(p))
            {
                return Ok(p);
            }
        }
        Err(Error::new(format!(
            "{}: none of {} found",
            self.name,
            self.commands.join(", ")
        )))
    }

    /// Reads the profile list from the browser's `Local State` file.
    pub fn profiles(&self) -> Result<Vec<Profile>> {
        let data = fs::read_to_string(self.user_data_dir.join("Local State"))?;
        let ls: serde_json::Value = serde_json::from_str(&data)
            .map_err(|e| Error::new(format!("{}: Local State: {e}", self.name)))?;
        let mut out: Vec<Profile> = ls
            .pointer("/profile/info_cache")
            .and_then(|v| v.as_object())
            .map(|cache| {
                cache
                    .iter()
                    .map(|(dir, info)| Profile {
                        dir: dir.clone(),
                        name: info["name"].as_str().unwrap_or_default().to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by(|a, b| a.dir.cmp(&b.dir));
        Ok(out)
    }

    /// Turns a display name or folder name into a folder name. An empty
    /// `want` means "let the browser pick" and returns "".
    pub fn resolve_profile(&self, want: &str) -> Result<String> {
        if want.is_empty() {
            return Ok(String::new());
        }
        let profiles = match self.profiles() {
            Ok(p) => p,
            // Can't verify, but it looks like a folder name.
            Err(_) if looks_like_profile_dir(want) => return Ok(want.into()),
            Err(e) => {
                return Err(Error::new(format!(
                    "{}: cannot read profiles to resolve \"{want}\": {e}",
                    self.name
                )));
            }
        };
        if profiles.iter().any(|p| p.dir == want) {
            return Ok(want.into());
        }
        let want_lower = want.to_lowercase();
        let hits: Vec<&Profile> = profiles
            .iter()
            .filter(|p| p.name.to_lowercase() == want_lower)
            .collect();
        match hits.as_slice() {
            [one] => Ok(one.dir.clone()),
            [] => {
                let names: Vec<String> =
                    profiles.iter().map(|p| format!("\"{}\"", p.name)).collect();
                Err(Error::new(format!(
                    "{} has no profile \"{want}\" (have: {})",
                    self.name,
                    names.join(", ")
                )))
            }
            many => {
                let dirs: Vec<String> = many.iter().map(|p| format!("\"{}\"", p.dir)).collect();
                Err(Error::new(format!(
                    "{}: several profiles are called \"{want}\" ({}); use the folder name instead",
                    self.name,
                    dirs.join(", ")
                )))
            }
        }
    }

    /// The command line that opens `url` in `profile_dir`.
    pub fn command(&self, profile_dir: &str, url: &str) -> Result<(PathBuf, Vec<String>)> {
        let exe = self.executable()?;
        guard_loop(&exe)?;
        let mut args = Vec::new();
        if !profile_dir.is_empty() {
            args.push(format!("--profile-directory={profile_dir}"));
        }
        args.extend(self.args.iter().cloned());
        args.push(url.into());
        Ok((exe, args))
    }
}

fn looks_like_profile_dir(s: &str) -> bool {
    s == "Default"
        || s.strip_prefix("Profile ")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Refuses commands that would hand the link back to the system's URL
/// handler, which may be atc itself.
fn guard_loop(exe: &Path) -> Result<()> {
    let base = exe.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if matches!(
        base,
        "xdg-open" | "gio" | "open" | "atc" | "kde-open" | "gnome-open" | "exo-open"
    ) {
        return Err(Error::new(format!(
            "refusing to launch {}: it would hand the link back to the default browser (atc)",
            exe.display()
        )));
    }
    if let Ok(me) = env::current_exe()
        && same_file(&me, exe)
    {
        return Err(Error::new(format!(
            "refusing to launch {}: that is atc itself",
            exe.display()
        )));
    }
    Ok(())
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

/// Starts the browser and does not wait for it. A running browser receives
/// the URL through its single-instance socket and the new process exits
/// right away.
pub fn launch(exe: &Path, args: &[String]) -> Result<()> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut cmd);
    cmd.spawn()
        .map(drop)
        .map_err(|e: io::Error| Error::new(format!("{}: {e}", exe.display())))
}

/// Puts the browser in its own session so it outlives atc and is not tied
/// to the terminal or app that opened the link.
#[cfg(unix)]
#[expect(unsafe_code, reason = "pre_exec and setsid are unsafe")]
fn detach(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    let new_session = || {
        // SAFETY: setsid(2) takes no arguments and only moves the calling
        // process into a new session.
        if unsafe { libc::setsid() } == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    };
    // SAFETY: the closure runs in the forked child before exec and only
    // calls setsid(2), which is async-signal-safe.
    unsafe {
        cmd.pre_exec(new_session);
    }
}

#[cfg(not(unix))]
fn detach(_cmd: &mut Command) {}

#[cfg(target_os = "linux")]
fn known_os() -> Vec<Spec> {
    let cfg = match env::var_os("XDG_CONFIG_HOME") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => expand_home("~/.config"),
    };
    let spec = |name: &str, commands: &[&str], dir: &[&str]| Spec {
        name: name.into(),
        commands: commands.iter().map(|s| s.to_string()).collect(),
        user_data_dir: dir.iter().fold(cfg.clone(), |p, d| p.join(d)),
        args: vec![],
    };
    vec![
        spec(
            "brave",
            &["brave", "brave-browser", "brave-browser-stable"],
            &["BraveSoftware", "Brave-Browser"],
        ),
        spec(
            "brave-origin",
            &["brave-origin"],
            &["BraveSoftware", "Brave-Origin"],
        ),
        spec(
            "chrome",
            &["google-chrome-stable", "google-chrome"],
            &["google-chrome"],
        ),
        spec("chromium", &["chromium", "chromium-browser"], &["chromium"]),
        spec("vivaldi", &["vivaldi-stable", "vivaldi"], &["vivaldi"]),
        spec(
            "edge",
            &["microsoft-edge-stable", "microsoft-edge"],
            &["microsoft-edge"],
        ),
    ]
}

/// UNTESTED: paths follow each vendor's usual layout. Override `command` and
/// `user_data_dir` in the config if a browser lives elsewhere.
#[cfg(target_os = "macos")]
fn known_os() -> Vec<Spec> {
    let home = expand_home("~");
    let support = home.join("Library").join("Application Support");
    let spec = |name: &str, app: &str, dir: &[&str]| {
        let bin = PathBuf::from(format!("{app}.app"))
            .join("Contents")
            .join("MacOS")
            .join(app);
        Spec {
            name: name.into(),
            commands: [
                Path::new("/Applications").join(&bin),
                home.join("Applications").join(&bin),
            ]
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
            user_data_dir: dir.iter().fold(support.clone(), |p, d| p.join(d)),
            args: vec![],
        }
    };
    vec![
        spec(
            "brave",
            "Brave Browser",
            &["BraveSoftware", "Brave-Browser"],
        ),
        spec(
            "brave-origin",
            "Brave Origin",
            &["BraveSoftware", "Brave-Origin"],
        ),
        spec("chrome", "Google Chrome", &["Google", "Chrome"]),
        spec("chromium", "Chromium", &["Chromium"]),
        spec("vivaldi", "Vivaldi", &["Vivaldi"]),
        spec("edge", "Microsoft Edge", &["Microsoft Edge"]),
    ]
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn known_os() -> Vec<Spec> {
    vec![]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An executable stub file in `dir`, usable as a browser command.
    pub(crate) fn stub(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    }

    /// A browser whose `Local State` lists the given (dir, name) profiles.
    pub(crate) fn fixture(dir: &Path, profiles: &[(&str, &str)]) -> Spec {
        let cache: serde_json::Map<String, serde_json::Value> = profiles
            .iter()
            .map(|(d, n)| (d.to_string(), serde_json::json!({ "name": n })))
            .collect();
        let ls = serde_json::json!({ "profile": { "info_cache": cache } });
        fs::write(dir.join("Local State"), ls.to_string()).unwrap();
        Spec {
            name: "test".into(),
            commands: vec![stub(dir, "browser").to_string_lossy().into_owned()],
            user_data_dir: dir.to_path_buf(),
            args: vec![],
        }
    }

    #[test]
    fn resolve_profile() {
        let dir = tempfile::tempdir().unwrap();
        let s = fixture(
            dir.path(),
            &[
                ("Default", "Personal"),
                ("Profile 1", "Work"),
                ("Profile 2", "Client"),
                ("Profile 3", "client"),
            ],
        );
        let cases = [
            ("", Ok("")),
            ("Work", Ok("Profile 1")),
            ("work", Ok("Profile 1")),
            ("Profile 1", Ok("Profile 1")),
            ("Default", Ok("Default")),
            ("Client", Err("several profiles")),
            ("Nope", Err("has no profile")),
        ];
        for (want, expected) in cases {
            match (s.resolve_profile(want), expected) {
                (Ok(dir), Ok(e)) => assert_eq!(dir, e, "resolve_profile({want:?})"),
                (Err(err), Err(e)) => assert!(
                    err.to_string().contains(e),
                    "resolve_profile({want:?}) = {err}"
                ),
                (got, e) => panic!("resolve_profile({want:?}) = {got:?}, want {e:?}"),
            }
        }
    }

    #[test]
    fn resolve_profile_without_local_state() {
        let dir = tempfile::tempdir().unwrap();
        let s = Spec {
            name: "x".into(),
            commands: vec![],
            user_data_dir: dir.path().into(),
            args: vec![],
        };
        assert_eq!(s.resolve_profile("Profile 4").unwrap(), "Profile 4");
        assert!(s.resolve_profile("Work").is_err());
    }

    #[test]
    fn lookup_overrides() {
        let mut o = BTreeMap::new();
        o.insert(
            "chromium".to_string(),
            config::Browser {
                command: "/opt/x/chromium".into(),
                args: Some(vec!["--new-window".into()]),
                ..Default::default()
            },
        );
        let s = lookup("chromium", &o).unwrap();
        assert_eq!(s.commands, ["/opt/x/chromium"]);
        assert_eq!(s.args, ["--new-window"]);
        assert!(lookup("netscape", &BTreeMap::new()).is_err());

        let mut custom = BTreeMap::new();
        custom.insert(
            "mine".to_string(),
            config::Browser {
                command: "/usr/bin/mine".into(),
                ..Default::default()
            },
        );
        assert!(lookup("mine", &custom).is_ok());
    }

    #[test]
    fn command_refuses_loop() {
        let dir = tempfile::tempdir().unwrap();
        let xdg = stub(dir.path(), "xdg-open");
        let s = Spec {
            name: "loop".into(),
            commands: vec![xdg.to_string_lossy().into_owned()],
            user_data_dir: dir.path().into(),
            args: vec![],
        };
        assert!(s.command("", "https://example.com").is_err());
    }

    #[test]
    fn command_line() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = fixture(dir.path(), &[("Default", "Personal")]);
        s.args = vec!["--new-window".into()];
        let (exe, args) = s.command("Profile 1", "https://example.com").unwrap();
        assert_eq!(exe, dir.path().join("browser"));
        assert_eq!(
            args,
            [
                "--profile-directory=Profile 1",
                "--new-window",
                "https://example.com"
            ]
        );
    }
}
