//! The native host: the browser extension sends links clicked inside the
//! browser here, and atc moves the ones a rule sends to another target
//! (`docs/adr/0009-in-browser-routing.md`).
//!
//! The browser starts the host once per message, passes the extension's
//! origin as the first argument, and talks to it over stdin/stdout. Every
//! message is UTF-8 JSON preceded by its length as a 32-bit native-endian
//! integer. stdout carries only these frames.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::browser;
use crate::config::Config;
use crate::opener::{self, Attempt, redact};
use crate::route;
use crate::{Error, Result};

/// The native-messaging host name the extension connects to.
pub const HOST_NAME: &str = "io.github.janbiasi.atc";

/// The extension's ID, pinned by the `key` in `extension/manifest.json`.
/// The host manifest admits only this origin.
pub const EXTENSION_ID: &str = "fcobndelpkknfinjiekjpiigdnidmgpn";

/// Chromium refuses host messages over 1 MB; its own messages to the host
/// may be up to 64 MiB, but a link never comes close.
const MAX_REPLY: usize = 1 << 20;
const MAX_REQUEST: usize = 1 << 20;

/// True if `arg` is the caller origin the browser passes to a native host.
pub fn is_caller_origin(arg: &str) -> bool {
    arg.starts_with("chrome-extension://")
}

/// Reads one frame. `None` means the browser closed stdin between frames.
pub fn read_frame(r: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_ne_bytes(len) as usize;
    if len > MAX_REQUEST {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("message of {len} bytes is too large"),
        ));
    }
    let mut buf = vec![0; len];
    r.read_exact(&mut buf)?;
    Ok(Some(buf))
}

/// Writes one frame and flushes it.
pub fn write_frame(w: &mut impl Write, msg: &[u8]) -> io::Result<()> {
    if msg.len() > MAX_REPLY {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("reply of {} bytes is too large", msg.len()),
        ));
    }
    w.write_all(&(msg.len() as u32).to_ne_bytes())?;
    w.write_all(msg)?;
    w.flush()
}

/// Where the extension runs, as chosen on its pairing page: a browser name
/// and a profile folder.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Here {
    pub browser: String,
    pub profile: String,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    /// Asks for the installed browsers and their profiles, for pairing.
    Hello,
    /// A link clicked inside the browser, in the profile `here`.
    Route { url: String, here: Here },
}

#[derive(Debug, PartialEq, Serialize)]
pub struct BrowserInfo {
    pub name: String,
    pub profiles: Vec<ProfileInfo>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct ProfileInfo {
    pub dir: String,
    pub name: String,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reply {
    Hello {
        version: String,
        browsers: Vec<BrowserInfo>,
    },
    /// Leave the tab alone.
    Stay {
        why: String,
    },
    /// The browser was started in `target`; the extension may close the tab.
    Moved {
        rule: String,
        target: String,
    },
    Error {
        error: String,
    },
}

/// What to do with a link clicked inside the browser.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Stay(String),
    Move(Attempt),
}

/// Decides whether a link clicked in `here` moves. Unlike external links,
/// only a matching rule moves a link, and there is no fallback: if the
/// rule's target can't be resolved, the link stays where it already is.
pub fn decide(cfg: &Config, u: &Url, here: &Here) -> Verdict {
    let d = route::route(cfg, u, std::slice::from_ref(&here.browser));
    if d.rule.is_none() {
        return Verdict::Stay("no rule matches".into());
    }
    let spec = match opener::spec(cfg, &d.browser) {
        Ok(s) => s,
        Err(e) => return Verdict::Stay(format!("{}: {e}", d.rule_label)),
    };
    let same_browser = spec.name == here.browser;
    if same_browser && d.profile.is_empty() {
        return Verdict::Stay(format!("{}: already in {}", d.rule_label, spec.name));
    }
    let dir = match spec.resolve_profile(&d.profile) {
        Ok(dir) => dir,
        Err(e) => return Verdict::Stay(format!("{}: {e}", d.rule_label)),
    };
    if same_browser && dir == here.profile {
        return Verdict::Stay(format!("{}: already here", d.rule_label));
    }
    Verdict::Move(Attempt {
        why: d.rule_label,
        browser: spec.name,
        profile: dir,
    })
}

/// Answers one request. `cfg` is `None` when the config couldn't be
/// loaded; then no link moves.
pub fn handle(
    cfg: Option<&Config>,
    req: Request,
    launch: &impl Fn(&Path, &[String]) -> Result<()>,
    log: &mut impl FnMut(String),
) -> Reply {
    match req {
        Request::Hello => Reply::Hello {
            version: env!("CARGO_PKG_VERSION").into(),
            browsers: installed(&cfg.cloned().unwrap_or_default()),
        },
        Request::Route { url, here } => {
            let Some(cfg) = cfg else {
                return Reply::Stay {
                    why: "config error (see atc check)".into(),
                };
            };
            let u = match Url::parse(&url) {
                Ok(u) => u,
                Err(e) => {
                    return Reply::Error {
                        error: format!("not a URL: {e}"),
                    };
                }
            };
            match decide(cfg, &u, &here) {
                Verdict::Stay(why) => Reply::Stay { why },
                Verdict::Move(a) => {
                    // The URL goes to the browser exactly as the extension saw it.
                    let launched = opener::command(cfg, &a.browser, &a.profile, &url)
                        .and_then(|(exe, args)| launch(&exe, &args));
                    match launched {
                        Ok(()) => {
                            log(format!("in-browser {} -> {a} ({})", redact(&u), a.why));
                            Reply::Moved {
                                rule: a.why.clone(),
                                target: a.to_string(),
                            }
                        }
                        Err(e) => {
                            log(format!("in-browser {}: {} failed: {e}", redact(&u), a.why));
                            Reply::Stay {
                                why: format!("{}: launch failed", a.why),
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Serves frames until the browser closes stdin.
pub fn serve(
    cfg: Option<&Config>,
    input: &mut impl Read,
    output: &mut impl Write,
    launch: impl Fn(&Path, &[String]) -> Result<()>,
    mut log: impl FnMut(String),
) -> Result<()> {
    while let Some(frame) = read_frame(input)? {
        let reply = match serde_json::from_slice::<Request>(&frame) {
            Ok(req) => handle(cfg, req, &launch, &mut log),
            Err(e) => Reply::Error {
                error: format!("bad request: {e}"),
            },
        };
        let json = serde_json::to_vec(&reply).map_err(|e| Error::new(e.to_string()))?;
        write_frame(output, &json)?;
    }
    Ok(())
}

/// The installed browsers (built-in and from the config) and their profiles.
fn installed(cfg: &Config) -> Vec<BrowserInfo> {
    let mut names = browser::known_names();
    names.extend(
        cfg.browsers
            .keys()
            .filter(|n| !names.contains(n))
            .cloned()
            .collect::<Vec<_>>(),
    );
    names
        .iter()
        .filter_map(|n| browser::lookup(n, &cfg.browsers).ok())
        .filter(|s| s.executable().is_ok())
        .map(|s| BrowserInfo {
            profiles: s
                .profiles()
                .unwrap_or_default()
                .into_iter()
                .map(|p| ProfileInfo {
                    dir: p.dir,
                    name: p.name,
                })
                .collect(),
            name: s.name,
        })
        .collect()
}

// ---- pairing ----

/// The extension's pairing page, told which browser and profile folder it
/// is opened in. `atc pair` opens it with `--profile-directory`, so the
/// page learns its profile from atc instead of guessing.
pub fn pairing_url(browser_name: &str, profile_dir: &str) -> String {
    let fragment = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("browser", browser_name)
        .append_pair("profile", profile_dir)
        .finish();
    format!("chrome-extension://{EXTENSION_ID}/options.html#{fragment}")
}

/// The profiles `atc pair` opens the pairing page in: every profile of
/// every installed browser, or of the named browsers only.
pub fn pair_targets(cfg: &Config, only: &[String]) -> Vec<(String, browser::Profile)> {
    installed(cfg)
        .into_iter()
        .filter(|b| only.is_empty() || only.contains(&b.name))
        .flat_map(|b| {
            let name = b.name;
            b.profiles.into_iter().map(move |p| {
                (
                    name.clone(),
                    browser::Profile {
                        dir: p.dir,
                        name: p.name,
                    },
                )
            })
        })
        .collect()
}

// ---- host manifests ----

/// The native-messaging manifest pointing the browser at `exe`.
#[expect(
    clippy::expect_used,
    reason = "a map of strings and JSON values always serializes"
)]
pub fn manifest(exe: &Path) -> String {
    let m = BTreeMap::from([
        ("name", serde_json::json!(HOST_NAME)),
        (
            "description",
            serde_json::json!("atc: open links in the right browser profile"),
        ),
        ("path", serde_json::json!(exe.to_string_lossy())),
        ("type", serde_json::json!("stdio")),
        (
            "allowed_origins",
            serde_json::json!([format!("chrome-extension://{EXTENSION_ID}/")]),
        ),
    ]);
    serde_json::to_string_pretty(&m).expect("a map of strings serializes") + "\n"
}

/// Where each installed browser looks for the manifest:
/// `<user data dir>/NativeMessagingHosts/<host name>.json`. Browsers whose
/// user data dir doesn't exist yet are skipped.
pub fn manifest_paths(cfg: &Config) -> Vec<(String, PathBuf)> {
    let mut names = browser::known_names();
    names.extend(
        cfg.browsers
            .keys()
            .filter(|n| !names.contains(n))
            .cloned()
            .collect::<Vec<_>>(),
    );
    names
        .iter()
        .filter_map(|n| browser::lookup(n, &cfg.browsers).ok())
        .filter(|s| s.user_data_dir.is_dir())
        .map(|s| {
            let p = s
                .user_data_dir
                .join("NativeMessagingHosts")
                .join(format!("{HOST_NAME}.json"));
            (s.name, p)
        })
        .collect()
}

/// Writes the host manifest for every installed browser.
pub fn install(cfg: &Config, exe: &Path, dry_run: bool, log: &mut dyn FnMut(String)) -> Result<()> {
    write_manifests(&manifest_paths(cfg), exe, dry_run, log)
}

/// Removes the host manifests. Missing files are fine.
pub fn uninstall(cfg: &Config, dry_run: bool, log: &mut dyn FnMut(String)) {
    remove_manifests(&manifest_paths(cfg), dry_run, log);
}

fn write_manifests(
    paths: &[(String, PathBuf)],
    exe: &Path,
    dry_run: bool,
    log: &mut dyn FnMut(String),
) -> Result<()> {
    let content = manifest(exe);
    for (name, p) in paths {
        log(format!("write {} ({name} native host)", p.display()));
        if dry_run {
            continue;
        }
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(p, &content).map_err(|e| Error::new(format!("{}: {e}", p.display())))?;
    }
    Ok(())
}

fn remove_manifests(paths: &[(String, PathBuf)], dry_run: bool, log: &mut dyn FnMut(String)) {
    for (_, p) in paths {
        if p.is_file() {
            log(format!("remove {}", p.display()));
            if !dry_run {
                let _ = fs::remove_file(p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::browser::tests::fixture;
    use crate::config::{Browser, Rule, Target};

    /// A browser "fake" with Personal and Work, defaulting to Personal, and
    /// rules sending Jira to Work and a ghost site to a missing profile.
    fn fake(dir: &Path) -> Config {
        let spec = fixture(dir, &[("Default", "Personal"), ("Profile 1", "Work")]);
        let rule = |name: &str, url: &str, profile: &str| Rule {
            name: name.into(),
            url: vec![url.into()],
            browser: "fake".into(),
            profile: profile.into(),
            ..Rule::default()
        };
        let mut cfg = Config {
            default: Target {
                browser: "fake".into(),
                profile: "Personal".into(),
            },
            rules: vec![
                rule("jira", "*.atlassian.net", "Work"),
                rule("ghost", "ghost.example", "Does Not Exist"),
                rule("any-fake", "anyprofile.example", ""),
            ],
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

    fn here(profile: &str) -> Here {
        Here {
            browser: "fake".into(),
            profile: profile.into(),
        }
    }

    fn verdict(cfg: &Config, u: &str, profile: &str) -> Verdict {
        decide(cfg, &Url::parse(u).unwrap(), &here(profile))
    }

    #[test]
    fn only_rules_move_links() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = fake(dir.path());
        assert!(
            matches!(
                verdict(&cfg, "https://example.com/", "Profile 1"),
                Verdict::Stay(_)
            ),
            "an unmatched link in Work must not go to the default target"
        );
        assert_eq!(
            verdict(&cfg, "https://acme.atlassian.net/browse/X-1", "Default"),
            Verdict::Move(Attempt {
                why: "jira".into(),
                browser: "fake".into(),
                profile: "Profile 1".into(),
            })
        );
    }

    #[test]
    fn stays_when_already_there_or_unresolvable() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = fake(dir.path());
        for (u, profile) in [
            ("https://acme.atlassian.net/", "Profile 1"),
            ("https://ghost.example/", "Default"),
            ("https://anyprofile.example/", "Profile 1"),
        ] {
            assert!(
                matches!(verdict(&cfg, u, profile), Verdict::Stay(_)),
                "{u} in {profile}"
            );
        }
    }

    #[test]
    fn source_is_the_browser() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = fake(dir.path());
        cfg.rules.insert(
            0,
            Rule {
                name: "from-chat".into(),
                source: vec!["slack".into()],
                browser: "fake".into(),
                profile: "Work".into(),
                ..Rule::default()
            },
        );
        cfg.rules.insert(
            0,
            Rule {
                name: "in-fake".into(),
                url: vec!["docs.example".into()],
                source: vec!["fak*".into()],
                browser: "fake".into(),
                profile: "Work".into(),
            },
        );
        assert!(matches!(
            verdict(&cfg, "https://chat.example/", "Default"),
            Verdict::Stay(_)
        ));
        assert!(matches!(
            verdict(&cfg, "https://docs.example/", "Default"),
            Verdict::Move(_)
        ));
    }

    #[test]
    fn launch_failure_stays_without_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = fake(dir.path());
        let calls = RefCell::new(0);
        let reply = handle(
            Some(&cfg),
            Request::Route {
                url: "https://acme.atlassian.net/x?token=abc".into(),
                here: here("Default"),
            },
            &|_: &Path, _: &[String]| {
                *calls.borrow_mut() += 1;
                Err(Error::new("boom"))
            },
            &mut |_| {},
        );
        assert!(matches!(reply, Reply::Stay { .. }), "{reply:?}");
        assert_eq!(*calls.borrow(), 1, "no fallback launches");
    }

    #[test]
    fn serve_moves_a_link_and_logs_only_the_host() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = fake(dir.path());
        let link = "https://Acme.atlassian.net/x?token=abc";
        let mut input = Vec::new();
        for req in [
            serde_json::json!({"type": "route", "url": link, "here": {"browser": "fake", "profile": "Default"}}),
            serde_json::json!({"type": "nonsense"}),
        ] {
            write_frame(&mut input, req.to_string().as_bytes()).unwrap();
        }
        let launched = RefCell::new(Vec::new());
        let mut logs = Vec::new();
        let mut output = Vec::new();
        serve(
            Some(&cfg),
            &mut input.as_slice(),
            &mut output,
            |_, args| {
                launched.borrow_mut().push(args.join(" "));
                Ok(())
            },
            |l| logs.push(l),
        )
        .unwrap();

        assert_eq!(
            *launched.borrow(),
            [format!("--profile-directory=Profile 1 {link}")]
        );
        let mut out = output.as_slice();
        let first: serde_json::Value =
            serde_json::from_slice(&read_frame(&mut out).unwrap().unwrap()).unwrap();
        assert_eq!(first["type"], "moved");
        assert_eq!(first["target"], "fake/Profile 1");
        let second: serde_json::Value =
            serde_json::from_slice(&read_frame(&mut out).unwrap().unwrap()).unwrap();
        assert_eq!(second["type"], "error");
        assert!(read_frame(&mut out).unwrap().is_none());
        assert!(logs.iter().all(|l| !l.contains("token")), "{logs:?}");
    }

    #[test]
    fn broken_config_moves_nothing() {
        let reply = handle(
            None,
            Request::Route {
                url: "https://acme.atlassian.net/".into(),
                here: here("Default"),
            },
            &|_: &Path, _: &[String]| panic!("must not launch"),
            &mut |_| {},
        );
        assert!(matches!(reply, Reply::Stay { .. }));
    }

    #[test]
    fn frames_round_trip_and_reject_oversize() {
        let mut buf = Vec::new();
        write_frame(&mut buf, b"{}").unwrap();
        assert_eq!(read_frame(&mut buf.as_slice()).unwrap().unwrap(), b"{}");
        let huge = ((MAX_REQUEST + 1) as u32).to_ne_bytes();
        assert!(read_frame(&mut huge.as_slice()).is_err());
        assert!(read_frame(&mut [1u8, 0].as_slice()).unwrap().is_none());
    }

    #[test]
    fn pairing_url_encodes_the_profile() {
        assert_eq!(
            pairing_url("brave", "Profile 1"),
            format!(
                "chrome-extension://{EXTENSION_ID}/options.html#browser=brave&profile=Profile+1"
            )
        );
    }

    #[test]
    fn pair_targets_filter_by_browser() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = fake(dir.path());
        let got: Vec<String> = pair_targets(&cfg, &["fake".into()])
            .into_iter()
            .map(|(b, p)| format!("{b}/{}", p.dir))
            .collect();
        assert_eq!(got, ["fake/Default", "fake/Profile 1"]);
        assert!(pair_targets(&cfg, &["nope".into()]).is_empty());
    }

    #[test]
    fn manifest_admits_only_the_extension() {
        let m: serde_json::Value =
            serde_json::from_str(&manifest(Path::new("/opt/atc/bin/atc"))).unwrap();
        assert_eq!(m["name"], HOST_NAME);
        assert_eq!(m["path"], "/opt/atc/bin/atc");
        assert_eq!(m["type"], "stdio");
        assert_eq!(
            m["allowed_origins"],
            serde_json::json!([format!("chrome-extension://{EXTENSION_ID}/")])
        );
    }

    #[test]
    fn manifest_paths_skip_missing_user_data_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = fake(dir.path());
        cfg.browsers.insert(
            "absent".into(),
            Browser {
                command: "/nonexistent/absent".into(),
                user_data_dir: dir.path().join("nope").to_string_lossy().into_owned(),
                args: None,
            },
        );
        let paths: Vec<PathBuf> = manifest_paths(&cfg)
            .into_iter()
            .filter(|(n, _)| n == "fake" || n == "absent")
            .map(|(_, p)| p)
            .collect();
        assert_eq!(
            paths,
            [dir.path()
                .join("NativeMessagingHosts")
                .join(format!("{HOST_NAME}.json"))]
        );
    }

    #[test]
    fn write_and_remove_manifests() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("NativeMessagingHosts").join("x.json");
        let paths = [("fake".to_string(), p.clone())];
        write_manifests(&paths, Path::new("/x/atc"), true, &mut |_| {}).unwrap();
        assert!(!p.exists(), "dry run writes nothing");
        write_manifests(&paths, Path::new("/x/atc"), false, &mut |_| {}).unwrap();
        assert!(fs::read_to_string(&p).unwrap().contains("\"/x/atc\""));
        remove_manifests(&paths, false, &mut |_| {});
        assert!(!p.exists());
    }
}
