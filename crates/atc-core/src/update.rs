//! Updating an install made by `install.sh`.
//!
//! atc has no network code of its own: updating downloads the current
//! `install.sh` with curl and runs it with `--update`, so installing and
//! updating are one code path. It only runs on request (`atc update`), never
//! while routing a link.
//!
//! Before running the script it checks the script's build attestation with
//! `gh`, by the same rules `install.sh` applies to the release it installs.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::{create_private_dir, state_dir};
use crate::{Error, Result};

/// Where `install.sh` is published; `ATC_INSTALL_URL` overrides it.
pub const INSTALL_URL: &str = "https://github.com/janbiasi/atc/releases/latest/download/install.sh";

/// The repository whose release workflow must have built `install.sh`;
/// `ATC_REPO` overrides it, as it does for `install.sh`.
pub const REPO: &str = "janbiasi/atc";

/// The workflow that builds and attests releases, relative to the repository.
pub const RELEASE_WORKFLOW: &str = ".github/workflows/release.yml";

/// What `install.sh` recorded about the install it made.
#[derive(Debug, Clone, PartialEq)]
pub struct Install {
    pub version: String,
    /// The `atc` command (on macOS a symlink into the app).
    pub bin: PathBuf,
    /// macOS: the installed `atc.app`.
    pub app: Option<PathBuf>,
}

/// `~/.local/state/atc/installed-by`, written by `install.sh`.
pub fn record_path() -> PathBuf {
    state_dir().join("installed-by")
}

/// Reads the install record. Fails when atc wasn't installed by
/// `install.sh` (no record), so a package-manager install is never touched.
pub fn read_record(path: &Path) -> Result<Install> {
    let data = fs::read_to_string(path).map_err(|_| {
        Error::new(format!(
            "atc wasn't installed with install.sh (no {}); update it the way you installed it",
            path.display()
        ))
    })?;
    let mut version = String::new();
    let mut bin = None;
    let mut app = None;
    for line in data.lines() {
        match line.split_once('=') {
            Some(("version", v)) => version = v.trim().to_string(),
            Some(("bin", v)) => bin = Some(PathBuf::from(v.trim())),
            Some(("app", v)) => app = Some(PathBuf::from(v.trim())),
            _ => {}
        }
    }
    let bin = bin.ok_or_else(|| Error::new(format!("{} has no bin= line", path.display())))?;
    Ok(Install { version, bin, app })
}

/// Fails unless `exe` (the running atc) is the binary the record describes.
pub fn check_owned(install: &Install, exe: &Path) -> Result<()> {
    let same = match (fs::canonicalize(&install.bin), fs::canonicalize(exe)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same {
        Ok(())
    } else {
        Err(Error::new(format!(
            "this atc ({}) isn't the one install.sh installed ({}); update it the way you installed it",
            exe.display(),
            install.bin.display()
        )))
    }
}

/// Downloads `install.sh`, checks its attestation and runs it with
/// `--update` (and `--check` if `check_only`), pointed at the recorded
/// install. Its output goes straight to the terminal; `say` gets atc's own
/// notes.
pub fn run_installer(install: &Install, check_only: bool, say: &mut dyn FnMut(&str)) -> Result<()> {
    let url = env::var("ATC_INSTALL_URL").unwrap_or_else(|_| INSTALL_URL.to_string());
    // Not the shared temp dir: another user could swap the script there
    // between download and run. The state dir is private (0700).
    let dir = state_dir();
    create_private_dir(&dir)?;
    let script = dir.join(format!("install-{}.sh", std::process::id()));
    let result = download(&url, &script)
        .and_then(|()| verify_attestation(&script, say))
        .and_then(|()| {
            let mut cmd = Command::new("sh");
            cmd.arg(&script).arg("--update");
            if check_only {
                cmd.arg("--check");
            }
            if let Some(dir) = install.bin.parent() {
                cmd.env("ATC_BIN_DIR", dir);
            }
            if let Some(dir) = install.app.as_deref().and_then(Path::parent) {
                cmd.env("ATC_APP_DIR", dir);
            }
            let status = cmd
                .status()
                .map_err(|e| Error::new(format!("cannot run sh: {e}")))?;
            if status.success() {
                Ok(())
            } else {
                Err(Error::new(format!("the installer failed ({status})")))
            }
        });
    let _ = fs::remove_file(&script);
    result
}

/// Checks `script` against the build provenance attestation that the
/// release workflow signed for it. The latest release's `install.sh` comes
/// with no checksum worth having (it would sit in the same release), so the
/// attestation is the only proof that this repository built it.
///
/// Like `install.sh`, it needs `gh`, new enough and logged in; without that
/// it says so and goes on. `ATC_NO_ATTESTATION` skips it, for when gh can't
/// reach GitHub or Sigstore. Any other failure stops the update before the
/// script runs.
fn verify_attestation(script: &Path, say: &mut dyn FnMut(&str)) -> Result<()> {
    if env::var_os("ATC_NO_ATTESTATION").is_some_and(|v| !v.is_empty()) {
        return Ok(());
    }
    let unchecked = "running install.sh without checking its build attestation";
    let Ok(help) = Command::new("gh")
        .args(["attestation", "verify", "--help"])
        .output()
    else {
        say(&format!("gh not found; {unchecked}"));
        return Ok(());
    };
    let help = String::from_utf8_lossy(&help.stdout);
    if !VERIFY_FLAGS.iter().all(|f| help.contains(f)) {
        say(&format!(
            "gh is too old to verify build attestations; {unchecked}"
        ));
        return Ok(());
    }
    let repo = env::var("ATC_REPO").unwrap_or_else(|_| REPO.to_string());
    let out = Command::new("gh")
        .args(verify_args(script, &repo))
        .output()
        .map_err(|e| Error::new(format!("cannot run gh: {e}")))?;
    match out.status.code() {
        Some(0) => {
            say("verified install.sh's build attestation");
            Ok(())
        }
        // gh's exit code for "not logged in".
        Some(4) => {
            say(&format!("gh isn't logged in; {unchecked}"));
            Ok(())
        }
        _ => Err(Error::new(format!(
            "install.sh failed its build attestation check, so it didn't run:\n{}\n\
             (if gh can't reach GitHub or Sigstore, ATC_NO_ATTESTATION=1 skips this check)",
            String::from_utf8_lossy(&out.stderr).trim_end()
        ))),
    }
}

/// The flags `verify_args` needs from `gh attestation verify`.
const VERIFY_FLAGS: [&str; 2] = ["--signer-workflow", "--deny-self-hosted-runners"];

/// `gh attestation verify` for `script`. It must come from `repo`'s release
/// workflow on a GitHub-hosted runner. Unlike `install.sh`, which knows the
/// tag it installs, this can't pin `--source-ref`: the script is the latest
/// release's, whichever tag that is.
fn verify_args(script: &Path, repo: &str) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["attestation".into(), "verify".into(), script.into()];
    for a in [
        "--repo",
        repo,
        "--signer-workflow",
        &format!("{repo}/{RELEASE_WORKFLOW}"),
        "--deny-self-hosted-runners",
    ] {
        args.push(a.into());
    }
    args
}

fn download(url: &str, to: &Path) -> Result<()> {
    let status = Command::new("curl")
        .args(["--proto", "=https,file", "--tlsv1.2", "-fsSL", "-o"])
        .arg(to)
        .arg(url)
        .status()
        .map_err(|e| Error::new(format!("updating needs curl: {e}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::new(format!("cannot download {url} ({status})")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_against_the_release_workflow() {
        let args = verify_args(Path::new("/s/install-1.sh"), "someone/atc");
        let args: Vec<_> = args.iter().map(|a| a.to_string_lossy()).collect();
        assert_eq!(
            args.join(" "),
            "attestation verify /s/install-1.sh --repo someone/atc \
             --signer-workflow someone/atc/.github/workflows/release.yml --deny-self-hosted-runners"
        );
        for flag in VERIFY_FLAGS {
            assert!(
                args.iter().any(|a| a == flag),
                "{flag} is probed but not used"
            );
        }
    }

    #[test]
    fn reads_record() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("installed-by");
        fs::write(
            &p,
            "installer=install.sh\nversion=0.2.0\nbin=/u/.local/bin/atc\napp=/u/Applications/atc.app\n",
        )
        .unwrap();
        let i = read_record(&p).unwrap();
        assert_eq!(i.version, "0.2.0");
        assert_eq!(i.bin, Path::new("/u/.local/bin/atc"));
        assert_eq!(i.app.as_deref(), Some(Path::new("/u/Applications/atc.app")));
    }

    #[test]
    fn missing_record_means_not_ours() {
        let dir = tempfile::tempdir().unwrap();
        let err = read_record(&dir.path().join("none")).unwrap_err();
        assert!(
            err.to_string().contains("wasn't installed with install.sh"),
            "{err}"
        );
    }

    #[test]
    fn owned_only_by_the_recorded_binary() {
        let dir = tempfile::tempdir().unwrap();
        let ours = dir.path().join("atc");
        let other = dir.path().join("other-atc");
        fs::write(&ours, "").unwrap();
        fs::write(&other, "").unwrap();
        let install = Install {
            version: "0.1.0".into(),
            bin: ours.clone(),
            app: None,
        };
        assert!(check_owned(&install, &ours).is_ok());
        assert!(check_owned(&install, &other).is_err());
        #[cfg(unix)]
        {
            let link = dir.path().join("link");
            std::os::unix::fs::symlink(&ours, &link).unwrap();
            assert!(
                check_owned(&install, &link).is_ok(),
                "a symlink to the binary counts"
            );
        }
    }
}
