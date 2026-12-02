//! atc routes links to the right browser profile, like Arc's Air Traffic
//! Control, for Chromium-based browsers. Register it as the default browser
//! (`atc install`) and write rules in `~/.config/atc/config.toml`.
//!
//! This binary is the router: argument parsing and output only. Everything
//! else lives in `atc-core`.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use atc_core::config::{self, Config};
use atc_core::opener::{self, Attempt};
use atc_core::{Error, Result, browser, install, native, route, source, update};
use url::Url;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() -> String {
    format!(
        "atc - open links in the right browser profile

usage:
  atc open [--source APP]... URL...   route and open links (what the system calls)
  atc test [--source APP]... URL...   show where links would go, open nothing
  atc tui [--source APP]... [URL]     try rules, follow the log, check this machine
  atc check                           validate the config against this machine
  atc profiles                        list installed browsers and their profiles
  atc init                            print a starter config for this machine
  atc install [--dry-run] [--exec PATH]   make atc the default browser
  atc uninstall [--dry-run]           restore the previous default browser
  atc update [--check]                update an install made by install.sh
  atc pair [--dry-run] [BROWSER]...   open the extension's pairing page in every profile
  atc native-host                     serve the browser extension (the browser runs this)
  atc native-host install [--dry-run] [--exec PATH]   register only the extension's host
  atc native-host uninstall [--dry-run]
  atc version

config: {} (overlay: {})
log:    {}
",
        config::path().display(),
        config::local_path().display(),
        config::log_path().display()
    )
}

fn main() -> ExitCode {
    restore_sigpipe();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((cmd, rest)) = args.split_first() else {
        eprint!("{}", usage());
        return ExitCode::from(2);
    };
    let result = match cmd.as_str() {
        "open" => cmd_open(rest, false),
        "test" => cmd_open(rest, true),
        "check" => cmd_check(),
        "profiles" => cmd_profiles(),
        "init" => cmd_init(),
        "install" => cmd_install(rest),
        "uninstall" => cmd_uninstall(rest),
        "update" => cmd_update(rest),
        // The browser starts a native host with the extension's origin as
        // the first argument. Checked before the URL arm below, which would
        // otherwise try to open the origin as a link.
        "native-host" => cmd_native_host_group(rest),
        _ if native::is_caller_origin(cmd) => cmd_native_host(),
        "pair" => cmd_pair(rest),
        "tui" => cmd_tui(rest),
        "version" | "--version" => {
            println!("atc {VERSION}");
            Ok(())
        }
        "help" | "-h" | "--help" => {
            print!("{}", usage());
            Ok(())
        }
        // `atc URL` works too, so atc can be used as $BROWSER.
        _ if opener::looks_like_url(cmd) => cmd_open(&args, false),
        _ => {
            eprint!("atc: unknown command \"{cmd}\"\n\n{}", usage());
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("atc: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Rust ignores SIGPIPE, so `atc profiles | head -1` would panic on the
/// closed pipe. Restoring the default makes atc exit quietly instead, like
/// other command-line tools.
#[cfg(unix)]
#[expect(unsafe_code, reason = "libc::signal is an FFI call")]
fn restore_sigpipe() {
    // SAFETY: runs first in main, before any other thread exists, and
    // SIG_DFL is a valid disposition for SIGPIPE.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

#[cfg(not(unix))]
fn restore_sigpipe() {}

/// Flags shared by the subcommands, parsed by hand to keep the binary small.
#[derive(Default)]
struct Flags {
    sources: Vec<String>,
    dry_run: bool,
    check: bool,
    exec: Option<String>,
    positional: Vec<String>,
}

fn parse_flags(args: &[String], allowed: &[&str]) -> Result<Flags> {
    let mut f = Flags::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (a.as_str(), None),
        };
        if name == "--" {
            f.positional.extend(it.by_ref().cloned());
            break;
        }
        if !name.starts_with("--") {
            f.positional.push(a.clone());
            continue;
        }
        if !allowed.contains(&name) {
            return Err(Error::new(format!("unknown flag {name}")));
        }
        let mut value = || {
            inline
                .clone()
                .or_else(|| it.next().cloned())
                .ok_or_else(|| Error::new(format!("{name} needs a value")))
        };
        match name {
            "--source" => f.sources.push(value()?),
            "--exec" => f.exec = Some(value()?),
            "--dry-run" => f.dry_run = true,
            "--check" => f.check = true,
            _ => unreachable!("flag listed as allowed but not handled"),
        }
    }
    Ok(f)
}

// ---- open / test ----

fn cmd_open(args: &[String], dry_run: bool) -> Result<()> {
    let mut flags = parse_flags(args, &["--source", "--dry-run"])?;
    flags.dry_run |= dry_run;
    if flags.positional.is_empty() {
        return Err(Error::new("no URL given"));
    }
    let sources = if flags.sources.is_empty() {
        source::ancestors()
    } else {
        flags.sources
    };

    let cfg = match config::load() {
        Ok((cfg, warnings)) => {
            for w in warnings {
                logln(&format!("warning: {w}"));
            }
            cfg
        }
        Err(e) => {
            // Never lose a link because of a broken config: route everything
            // to the detected browser instead.
            logln(&format!("config error, using fallback browser: {e}"));
            Config::default()
        }
    };

    let mut failed = false;
    for raw in &flags.positional {
        let (link, u) = match opener::parse_link(raw) {
            Ok(v) => v,
            Err(e) => {
                logln(&format!("skip an argument: {e}"));
                failed = true;
                continue;
            }
        };
        let d = route::route(&cfg, &u, &sources);
        if flags.dry_run {
            print_decision(&cfg, &link, &u, &sources, &d);
            continue;
        }
        if let Err(e) = opener::open(&cfg, &link, &u, &d, browser::launch, |l| logln(&l)) {
            logln(&format!("could not open {}: {e}", opener::redact(&u)));
            failed = true;
        }
    }
    if failed {
        return Err(Error::new("some links could not be opened (see log)"));
    }
    Ok(())
}

fn print_decision(cfg: &Config, link: &str, u: &Url, sources: &[String], d: &route::Decision) {
    println!("url:      {u}");
    println!("sources:  {}", sources.join(" < "));
    print_checks(cfg, u, sources);
    println!("rule:     {}", d.rule_label);
    let target = |browser: &str| Attempt {
        why: String::new(),
        browser: browser.into(),
        profile: d.profile.clone(),
    };
    match opener::command(cfg, &d.browser, &d.profile, link) {
        Err(e) => println!(
            "target:   {}  (ERROR: {e}; would fall back)\n",
            target(&d.browser)
        ),
        Ok((exe, args)) => {
            let name = opener::spec(cfg, &d.browser).map_or(d.browser.clone(), |s| s.name);
            println!("target:   {}", target(&name));
            println!("command:  {}\n", opener::command_line(&exe, &args));
        }
    }
}

/// The rules checked before the winner, each with why it was skipped, and
/// the winner with what matched. Written in one go: a config with hundreds
/// of rules would otherwise pay for a write per rule.
fn print_checks(cfg: &Config, u: &Url, sources: &[String]) {
    let mut lines = Vec::new();
    for (i, c) in route::explain(cfg, u, sources).enumerate() {
        let Some(r) = cfg.rules.get(i) else { break };
        let verdict = if c.matched() { "match" } else { "skip " };
        lines.push((verdict, r.label(i), c.reason(r)));
        if c.matched() {
            break;
        }
    }
    let width = lines.iter().map(|(_, l, _)| l.len()).max().unwrap_or(0);
    let mut out = String::new();
    for (n, (verdict, label, reason)) in lines.iter().enumerate() {
        let head = if n == 0 { "rules:" } else { "" };
        out.push_str(&format!("{head:<10}{verdict} {label:<width$}  {reason}\n"));
    }
    print!("{out}");
}

// ---- check ----

fn cmd_check() -> Result<()> {
    let (cfg, warnings) = config::load()?;
    if cfg.files.is_empty() {
        println!(
            "no config at {}: every link goes to the detected browser",
            config::path().display()
        );
    }
    for f in &cfg.files {
        println!("loaded {}", f.display());
    }
    let problems = cfg.validate();
    let mut machine = Vec::new();
    for (label, result) in opener::check_targets(&cfg) {
        match result {
            Ok(target) => println!("ok   {label:<24} -> {target}"),
            Err(e) => machine.push(format!("{label}: {e}")),
        }
    }
    for w in warnings {
        println!("warn {w}");
    }
    for m in machine {
        println!("warn {m} (links for it fall back to the default)");
    }
    for p in &problems {
        println!("err  {p}");
    }
    if !problems.is_empty() {
        return Err(Error::new(format!("{} config error(s)", problems.len())));
    }
    Ok(())
}

// ---- profiles / init ----

fn cmd_profiles() -> Result<()> {
    let cfg = config::load().map(|(c, _)| c).unwrap_or_default();
    for (n, found) in browser::survey(&cfg.browsers) {
        match found {
            browser::Found::Invalid(e) => println!("{n}: {e}"),
            browser::Found::NotInstalled => {}
            browser::Found::Installed {
                spec,
                exe,
                profiles,
            } => {
                println!("{n} ({})", exe.display());
                match profiles {
                    Ok(profiles) => {
                        for p in profiles {
                            println!("  {:<12} {}", p.dir, p.name);
                        }
                    }
                    Err(_) => println!("  no profiles found in {}", spec.user_data_dir.display()),
                }
            }
        }
    }
    Ok(())
}

fn cmd_init() -> Result<()> {
    let cfg = config::load().map(|(c, _)| c).unwrap_or_default();
    let spec = browser::detect(&cfg.browsers)?;
    let profiles = spec.profiles().unwrap_or_default();
    let default = profiles
        .iter()
        .find(|p| p.dir == "Default")
        .map_or("Default".to_string(), |p| p.name.clone());
    let list: Vec<String> = profiles
        .iter()
        .map(|p| format!("#   \"{}\" ({})", p.name, p.dir))
        .collect();
    print!(
        r#"# atc config - save as {path}
# Profiles are referenced by the name shown in the browser, so the same file
# works on machines where the profile folders differ.
#
# Profiles of {browser} on this machine:
{list}

[default]
browser = "{browser}"
profile = "{default}"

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
"#,
        path = config::path().display(),
        browser = spec.name,
        list = list.join("\n"),
    );
    Ok(())
}

// ---- install ----

/// The atc binary to register: `--exec` or this one. Must be absolute.
fn exec_path(exec: Option<String>) -> Result<PathBuf> {
    let exe = match exec {
        Some(p) => PathBuf::from(p),
        None => std::env::current_exe()?,
    };
    if !exe.is_absolute() {
        return Err(Error::new(format!(
            "--exec must be an absolute path, got \"{}\"",
            exe.display()
        )));
    }
    Ok(exe)
}

fn cmd_install(args: &[String]) -> Result<()> {
    let flags = parse_flags(args, &["--dry-run", "--exec"])?;
    let exe = exec_path(flags.exec)?;
    // The native-host manifests come first: they work on every OS, while
    // the default-browser registration below is Linux-only.
    let cfg = config::load().map(|(c, _)| c).unwrap_or_default();
    native::install(&cfg, &exe, flags.dry_run, &mut |s| println!("{s}"))?;
    install::install(&exe, flags.dry_run, &mut |s| println!("{s}"))
}

fn cmd_uninstall(args: &[String]) -> Result<()> {
    let flags = parse_flags(args, &["--dry-run"])?;
    let cfg = config::load().map(|(c, _)| c).unwrap_or_default();
    native::uninstall(&cfg, flags.dry_run, &mut |s| println!("{s}"));
    install::uninstall(flags.dry_run, &mut |s| println!("{s}"))
}

// ---- update ----

fn cmd_update(args: &[String]) -> Result<()> {
    let flags = parse_flags(args, &["--check"])?;
    let installed = update::read_record(&update::record_path())?;
    update::check_owned(&installed, &std::env::current_exe()?)?;
    update::run_installer(&installed, flags.check, &mut |s| eprintln!("atc: {s}"))
}

// ---- native host ----

/// `atc native-host` serves the extension; `install` and `uninstall` only
/// register the host with the browsers, leaving the default browser alone.
fn cmd_native_host_group(args: &[String]) -> Result<()> {
    let cfg = || config::load().map(|(c, _)| c).unwrap_or_default();
    match args.split_first() {
        None => cmd_native_host(),
        Some((sub, rest)) if sub == "install" => {
            let flags = parse_flags(rest, &["--dry-run", "--exec"])?;
            let exe = exec_path(flags.exec)?;
            native::install(&cfg(), &exe, flags.dry_run, &mut |s| println!("{s}"))
        }
        Some((sub, rest)) if sub == "uninstall" => {
            let flags = parse_flags(rest, &["--dry-run"])?;
            native::uninstall(&cfg(), flags.dry_run, &mut |s| println!("{s}"));
            Ok(())
        }
        Some((sub, _)) => Err(Error::new(format!(
            "unknown native-host command \"{sub}\" (install, uninstall, or none to serve)"
        ))),
    }
}

/// Opens the extension's pairing page in every profile (or only those of
/// the named browsers), each telling the page which profile it is in.
fn cmd_pair(args: &[String]) -> Result<()> {
    let flags = parse_flags(args, &["--dry-run"])?;
    let cfg = config::load().map(|(c, _)| c).unwrap_or_default();
    let targets = native::pair_targets(&cfg, &flags.positional);
    if targets.is_empty() {
        let mut found: Vec<String> = native::pair_targets(&cfg, &[])
            .into_iter()
            .map(|(b, _)| b)
            .collect();
        found.dedup();
        return Err(Error::new(if found.is_empty() {
            "no installed browser with profiles found".to_string()
        } else {
            format!(
                "no profiles for {} (installed: {})",
                flags.positional.join(", "),
                found.join(", ")
            )
        }));
    }
    for (browser_name, profile) in targets {
        let url = native::pairing_url(&browser_name, &profile.dir);
        let (exe, args) = opener::command(&cfg, &browser_name, &profile.dir, &url)?;
        println!("{browser_name}/{} ({})", profile.name, profile.dir);
        if flags.dry_run {
            println!("  {}", opener::command_line(&exe, &args));
        } else {
            browser::launch(&exe, &args)?;
        }
    }
    Ok(())
}

// ---- tui ----

fn cmd_tui(args: &[String]) -> Result<()> {
    let flags = parse_flags(args, &["--source"])?;
    let mut urls = flags.positional.into_iter();
    let url = urls.next();
    if let Some(extra) = urls.next() {
        return Err(Error::new(format!(
            "atc tui takes one URL, got another: \"{extra}\""
        )));
    }
    atc_tui::run(atc_tui::Options {
        url,
        sources: flags.sources,
    })
}

/// Serves the extension over stdin/stdout. stdout carries only protocol
/// frames, so everything else goes to stderr and the log.
fn cmd_native_host() -> Result<()> {
    let cfg = match config::load() {
        Ok((cfg, warnings)) => {
            for w in warnings {
                logln(&format!("warning: {w}"));
            }
            Some(cfg)
        }
        Err(e) => {
            logln(&format!("native host: config error, moving no links: {e}"));
            None
        }
    };
    native::serve(
        cfg.as_ref(),
        &mut io::stdin().lock(),
        &mut io::stdout().lock(),
        browser::launch,
        |l| logln(&l),
    )
}

// ---- logging ----

/// Writes to stderr and appends to the log file (rotated at 1 MiB). Best
/// effort: a failed write must not stop a link from opening.
fn logln(line: &str) {
    eprintln!("{line}");
    let _ = append_log(&config::log_path(), line);
}

fn append_log(p: &Path, line: &str) -> std::io::Result<()> {
    if fs::metadata(p).is_ok_and(|m| m.len() > 1 << 20) {
        let _ = fs::rename(p, p.with_extension("log.old"));
    }
    if let Some(dir) = p.parent() {
        config::create_private_dir(dir)?;
    }
    let mut opts = fs::OpenOptions::new();
    opts.append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    writeln!(opts.open(p)?, "{} {line}", utc_timestamp())
}

/// The current time as RFC 3339 in UTC, e.g. `2026-11-26T22:05:26Z`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "days since 1970 fit in 48 bits, so no step of the date math can overflow an i64"
)]
fn utc_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flags_repeat_and_inline() {
        let f = parse_flags(
            &strings(&[
                "--source",
                "Slack",
                "--source=com.tinyspeck.slackmacgap",
                "https://x.example",
            ]),
            &["--source", "--dry-run"],
        )
        .unwrap();
        assert_eq!(f.sources, ["Slack", "com.tinyspeck.slackmacgap"]);
        assert_eq!(f.positional, ["https://x.example"]);
        assert!(parse_flags(&strings(&["--bogus"]), &["--source"]).is_err());
        assert!(parse_flags(&strings(&["--source"]), &["--source"]).is_err());
    }

    #[test]
    fn append_log_creates_a_private_log() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("state/atc.log");
        append_log(&p, "https://example.com -> brave/Work (jira)").unwrap();
        append_log(&p, "second").unwrap();
        let text = fs::read_to_string(&p).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(lines[0].ends_with(" https://example.com -> brave/Work (jira)"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&p), 0o600);
            assert_eq!(mode(p.parent().unwrap()), 0o700);
        }
    }

    #[test]
    fn timestamp_shape() {
        let t = utc_timestamp();
        assert_eq!(t.len(), 20, "{t}");
        assert!(t.ends_with('Z') && t.as_bytes()[10] == b'T', "{t}");
    }
}
