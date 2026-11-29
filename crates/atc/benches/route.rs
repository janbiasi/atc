//! Times `atc test` as a fresh process per link, the way the system starts
//! atc: process start, config load and routing, without launching anything.
//! It runs the binary cargo built for this bench, which is optimized like a
//! release build. A fresh process matters: atc's glob regression cost 211ms
//! per link as a process but only 6ms when timed in a warm loop.
//!
//! `atc test` never launches a browser. Everything runs in a temp dir, and on
//! Linux PATH holds only a stub browser, so nothing real is even found. On
//! macOS atc looks for browsers in /Applications instead; the bench is
//! untested there (CI runs it on Linux).
//!
//! `make bench` runs it. Flags (after `--`):
//!   --against ATC  also time another atc binary (e.g. the base commit's),
//!                  alternating with this one every run so machine noise
//!                  hits both alike
//!   --out FILE     also append the markdown table to FILE
//!
//! Report only: shared CI runners are too noisy to fail a build on.

use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Each case runs for about this long, within the iteration bounds below.
const BUDGET: Duration = Duration::from_millis(600);
const MIN_ITERS: usize = 20;
const MAX_ITERS: usize = 1000;

struct Case {
    name: &'static str,
    config: String,
    args: &'static [&'static str],
}

/// Median and p90 of one binary on one case.
#[derive(Clone, Copy)]
struct Stats {
    median: Duration,
    p90: Duration,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i.saturating_add(1)))
            .map(PathBuf::from)
    };
    let head = PathBuf::from(env!("CARGO_BIN_EXE_atc"));
    let base = flag("--against");
    let dir = tempfile::tempdir().unwrap_or_else(|e| fail(&format!("temp dir: {e}")));
    let results: Vec<(&str, Stats, Option<Stats>)> = cases()
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let (h, b) = run(c, &dir.path().join(i.to_string()), &head, base.as_deref());
            (c.name, h, b)
        })
        .collect();

    let table = render(&results);
    print!("{table}");
    if let Some(p) = flag("--out") {
        let old = fs::read_to_string(&p).unwrap_or_default();
        write(&p, &format!("{old}{table}"));
    }
}

/// Lays out a home with the config, a stub browser and its profiles in
/// `home`, then times `head` (and `base`, alternating) with the case's
/// arguments.
fn run(c: &Case, home: &Path, head: &Path, base: Option<&Path>) -> (Stats, Option<Stats>) {
    let (bin, cfg) = (home.join("bin"), home.join("cfg"));
    let profiles = cfg.join("BraveSoftware").join("Brave-Browser");
    for d in [&bin, &cfg.join("atc"), &profiles] {
        fs::create_dir_all(d).unwrap_or_else(|e| fail(&format!("{}: {e}", d.display())));
    }
    write(&cfg.join("atc").join("config.toml"), &c.config);
    write(
        &profiles.join("Local State"),
        r#"{"profile":{"info_cache":{"Default":{"name":"Personal"},"Profile 1":{"name":"Work"}}}}"#,
    );
    let stub = bin.join("brave");
    write(&stub, "#!/bin/sh\nexit 0\n");
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|e| fail(&format!("{}: {e}", stub.display())));

    let time = |exe: &Path| -> Result<Duration, String> {
        let t = Instant::now();
        let status = Command::new(exe)
            .args(c.args)
            .env_clear()
            .env("HOME", home)
            .env("PATH", &bin)
            .env("XDG_CONFIG_HOME", &cfg)
            .env("XDG_STATE_HOME", home.join("state"))
            .env("XDG_DATA_HOME", home.join("data"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let elapsed = t.elapsed();
        match status {
            Ok(s) if s.success() => Ok(elapsed),
            other => Err(format!(
                "{}: {} {:?} -> {other:?}",
                c.name,
                exe.display(),
                c.args
            )),
        }
    };
    // A base that fails a case (e.g. one using a flag it predates) drops out
    // of that case; only this build failing is an error.
    let mut base = base;
    let (mut h, mut b) = (Vec::new(), Vec::new());
    let mut time_base = |b: &mut Vec<Duration>| {
        if let Some(p) = base {
            match time(p) {
                Ok(d) => b.push(d),
                Err(e) => {
                    eprintln!("bench: dropping the base from this case: {e}");
                    base = None;
                }
            }
        }
    };
    let start = Instant::now();
    while h.len() < MIN_ITERS || (h.len() < MAX_ITERS && start.elapsed() < BUDGET) {
        // Swap the order every run, so neither binary always goes first.
        let base_first = h.len().is_multiple_of(2);
        if base_first {
            time_base(&mut b);
        }
        h.push(time(head).unwrap_or_else(|e| fail(&e)));
        if !base_first {
            time_base(&mut b);
        }
    }
    let base_ok = !b.is_empty() && b.len().saturating_add(1) >= h.len();
    (stats(h), base_ok.then(|| stats(b)))
}

fn stats(mut times: Vec<Duration>) -> Stats {
    times.sort();
    let at = |q: usize| {
        let i = times.len().saturating_mul(q).checked_div(100).unwrap_or(0);
        times.get(i).copied().unwrap_or_default()
    };
    Stats {
        median: at(50),
        p90: at(90),
    }
}

fn render(results: &[(&str, Stats, Option<Stats>)]) -> String {
    let mut t = String::from("### atc: time per link (fresh process)\n\n");
    let compared = results.iter().any(|(_, _, b)| b.is_some());
    if compared {
        t.push_str("| case | base median | median | change | p90 |\n");
        t.push_str("| --- | ---: | ---: | ---: | ---: |\n");
    } else {
        t.push_str("| case | median | p90 |\n");
        t.push_str("| --- | ---: | ---: |\n");
    }
    for (name, h, b) in results {
        let (m, p) = (fmt(h.median), fmt(h.p90));
        let row = match b {
            Some(b) => format!(
                "| {name} | {} | {m} | {} | {p} |",
                fmt(b.median),
                change(b.median, h.median)
            ),
            None if compared => format!("| {name} | – | {m} | – | {p} |"),
            None => format!("| {name} | {m} | {p} |"),
        };
        let _ = writeln!(t, "{row}");
    }
    t.push_str(if compared {
        "\nMedians of up to 1000 runs per case, each a new `atc test` process, with the \
         base and this build alternating. Report only: treat changes under ~20% as noise.\n"
    } else {
        "\nMedians of up to 1000 runs per case, each a new `atc test` process.\n"
    });
    t
}

/// The relative change from `old` to `new`, bold beyond ±20%.
fn change(old: Duration, new: Duration) -> String {
    let (old, new) = (old.as_secs_f64(), new.as_secs_f64());
    if old <= 0.0 {
        return "–".into();
    }
    let pct = (new / old - 1.0) * 100.0;
    let s = format!("{pct:+.0}%");
    if pct.abs() > 20.0 {
        format!("**{s}**")
    } else {
        s
    }
}

fn fmt(d: Duration) -> String {
    format!("{:.2} ms", d.as_secs_f64() * 1e3)
}

fn write(p: &Path, s: &str) {
    fs::write(p, s).unwrap_or_else(|e| fail(&format!("{}: {e}", p.display())));
}

fn fail(msg: &str) -> ! {
    eprintln!("bench: {msg}");
    std::process::exit(1)
}

const HEAD: &str = "[default]\nbrowser = \"brave\"\nprofile = \"Personal\"\n\n";

/// The configs and links measured. Names are the keys `--baseline` matches
/// on, so keep them stable.
fn cases() -> Vec<Case> {
    let small = format!(
        "{HEAD}{}",
        r#"[[rules]]
name = "jira"
url = ["*.atlassian.net"]
profile = "Work"

[[rules]]
name = "chat"
source = ["slack"]
profile = "Work"
"#
    );
    let example = format!(
        "{HEAD}{}",
        r#"[[rules]]
name = "work tools"
url = ["*.atlassian.net", "github.com/my-org", "*.sharepoint.com", "teams.microsoft.com"]
profile = "Work"

[[rules]]
name = "links from chat apps"
source = ["slack", "teams*"]
profile = "Work"

[[rules]]
name = "side project"
url = ["re:^https://([a-z]+\\.)?vercel\\.com/side-project"]
profile = "Work"
"#
    );
    vec![
        Case {
            name: "startup (atc version)",
            config: small.clone(),
            args: &["version"],
        },
        Case {
            name: "2 rules, url match",
            config: small,
            args: &[
                "test",
                "--source",
                "kitty",
                "https://acme.atlassian.net/browse/X-1",
            ],
        },
        Case {
            name: "example config, no match",
            config: example,
            args: &[
                "test",
                "--source",
                "zsh",
                "--source",
                "kitty",
                "https://nomatch.example/p",
            ],
        },
        Case {
            name: "25 rules, no match",
            config: generated(25),
            args: &["test", "--source", "x", "https://nomatch.example/p"],
        },
        // Real configs stay under ~100 rules with few regexes.
        Case {
            name: "100 rules, early match",
            config: generated(100),
            args: &["test", "--source", "x", "https://x.tenant1.example/"],
        },
        Case {
            name: "100 rules, last match",
            config: generated(100),
            args: &["test", "--source", "x", "https://deep.cdn99.example.com/p"],
        },
        // Far beyond real use; catches costs that grow badly with size.
        Case {
            name: "300 rules, last match",
            config: generated(300),
            args: &["test", "--source", "x", "https://deep.cdn299.example.com/p"],
        },
    ]
}

/// `n` rules with four URL patterns each (two `*` globs), a `re:` pattern on
/// every 50th rule (two per 100, like a real config) and a source glob on
/// every 10th.
fn generated(n: usize) -> String {
    let mut s = String::from(HEAD);
    for r in 0..n {
        let mut url = format!(
            r#""*.tenant{r}.example", "app{r}.example.org/team/{r}", "host{r}.example.net", "*.cdn{r}.example.com""#
        );
        if r.is_multiple_of(50) {
            let _ = write!(
                url,
                r#", "re:^https://([a-z]+\\.)?svc{r}\\.example\\.io/(a|b|c)[0-9]+""#
            );
        }
        let _ = write!(s, "[[rules]]\nname = \"rule {r}\"\nurl = [{url}]\n");
        if r.is_multiple_of(10) {
            let _ = writeln!(s, "source = [\"app{r}*\"]");
        }
        s.push_str("profile = \"Work\"\n\n");
    }
    s
}
