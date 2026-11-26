//! Registering atc as the system's default browser.

#[cfg(not(target_os = "linux"))]
use crate::Result;

/// MIME types atc handles.
pub const MIME_TYPES: [&str; 4] = [
    "x-scheme-handler/http",
    "x-scheme-handler/https",
    "text/html",
    "application/xhtml+xml",
];

#[cfg(target_os = "linux")]
mod linux {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use super::MIME_TYPES;
    use crate::config::{create_private_dir, expand_home, state_dir};
    use crate::{Error, Result};

    const DESKTOP_ID: &str = "atc.desktop";

    fn applications_dir() -> PathBuf {
        match std::env::var_os("XDG_DATA_HOME") {
            Some(d) if !d.is_empty() => PathBuf::from(d).join("applications"),
            _ => expand_home("~/.local/share/applications"),
        }
    }

    fn previous_file() -> PathBuf {
        state_dir().join("previous-defaults")
    }

    fn manual_hint() -> String {
        format!(
            "set your browser as default by hand, e.g. xdg-mime default brave-origin.desktop {}",
            MIME_TYPES.join(" ")
        )
    }

    /// The .desktop file content for the given atc binary.
    pub fn desktop_entry(exe: &Path) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nName=atc\nGenericName=Link router\n\
             Comment=Opens links in the right browser profile\nExec={} open %U\n\
             Terminal=false\nNoDisplay=true\nCategories=Network;WebBrowser;\nMimeType={};\n",
            exe.display(),
            MIME_TYPES.join(";")
        )
    }

    /// Writes atc.desktop and makes it the handler for web links. Remembers
    /// the previous handlers once, so [`uninstall`] can restore them.
    /// Running it again is safe.
    pub fn install(exe: &Path, dry_run: bool, log: &mut dyn FnMut(String)) -> Result<()> {
        // xdg-open's generic launcher (used on Hyprland, sway, ...) splits
        // Exec= on whitespace and ignores quoting, so such paths can't work.
        let s = exe.to_string_lossy();
        if s.chars()
            .any(|c| c.is_whitespace() || "\"'\\$`%".contains(c))
        {
            return Err(Error::new(format!(
                "the atc path \"{s}\" contains spaces or special characters, which xdg-open can't launch; \
                 install atc somewhere like ~/.local/bin and pass --exec"
            )));
        }
        let desktop = applications_dir().join(DESKTOP_ID);
        log(format!("write {}", desktop.display()));
        if !dry_run {
            fs::create_dir_all(applications_dir())?;
            fs::write(&desktop, desktop_entry(exe))?;
        }

        if !previous_file().exists() {
            let lines: Vec<String> = MIME_TYPES
                .iter()
                .filter_map(|t| {
                    let prev = query_default(t)?;
                    (prev != DESKTOP_ID).then(|| format!("{t}={prev}"))
                })
                .collect();
            if lines.is_empty() {
                log("warning: could not read the current default browser; `atc uninstall` won't be able to restore it".into());
            } else {
                log(format!(
                    "remember previous handlers in {}: {}",
                    previous_file().display(),
                    lines.join(", ")
                ));
                if !dry_run {
                    create_private_dir(&state_dir())?;
                    fs::write(previous_file(), lines.join("\n") + "\n")?;
                }
            }
        }

        let mut args = vec!["default", DESKTOP_ID];
        args.extend(MIME_TYPES);
        run(dry_run, log, "xdg-mime", &args)?;
        if which("update-desktop-database") {
            let dir = applications_dir();
            let _ = run(
                dry_run,
                log,
                "update-desktop-database",
                &[&dir.to_string_lossy()],
            );
        }
        Ok(())
    }

    /// Restores the remembered handlers and removes atc.desktop.
    pub fn uninstall(dry_run: bool, log: &mut dyn FnMut(String)) -> Result<()> {
        let data = fs::read_to_string(previous_file())
            .map_err(|e| Error::new(format!("no remembered handlers ({e}); {}", manual_hint())))?;
        let mut by_handler: Vec<(String, Vec<String>)> = Vec::new();
        for line in data.lines() {
            let Some((t, handler)) = line.trim().split_once('=') else {
                continue;
            };
            match by_handler.iter_mut().find(|(h, _)| h == handler) {
                Some((_, types)) => types.push(t.into()),
                None => by_handler.push((handler.into(), vec![t.into()])),
            }
        }
        if by_handler.is_empty() {
            return Err(Error::new(format!(
                "{} lists no handlers; {}",
                previous_file().display(),
                manual_hint()
            )));
        }
        for (handler, types) in &by_handler {
            let mut args = vec!["default", handler.as_str()];
            args.extend(types.iter().map(String::as_str));
            run(dry_run, log, "xdg-mime", &args)?;
        }
        let desktop = applications_dir().join(DESKTOP_ID);
        log(format!(
            "remove {} and {}",
            desktop.display(),
            previous_file().display()
        ));
        if !dry_run {
            let _ = fs::remove_file(desktop);
            let _ = fs::remove_file(previous_file());
        }
        Ok(())
    }

    fn query_default(mime: &str) -> Option<String> {
        let out = Command::new("xdg-mime")
            .args(["query", "default", mime])
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !s.is_empty()).then_some(s)
    }

    fn which(name: &str) -> bool {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
    }

    fn run(dry_run: bool, log: &mut dyn FnMut(String), name: &str, args: &[&str]) -> Result<()> {
        log(format!("run {name} {}", args.join(" ")));
        if dry_run {
            return Ok(());
        }
        let out = Command::new(name)
            .args(args)
            .output()
            .map_err(|e| Error::new(format!("{name}: {e}")))?;
        if !out.status.success() {
            return Err(Error::new(format!(
                "{name}: {}: {}{}",
                out.status,
                String::from_utf8_lossy(&out.stdout).trim(),
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub use linux::{desktop_entry, install, uninstall};

/// On macOS a default browser must be an .app bundle that declares the
/// http/https URL schemes and receives links as Apple Events, so there is
/// nothing to install from the command line (`docs/adr/0004-macos-app-shim.md`).
#[cfg(not(target_os = "linux"))]
pub fn install(_exe: &std::path::Path, _dry_run: bool, _log: &mut dyn FnMut(String)) -> Result<()> {
    Err(unsupported())
}

#[cfg(not(target_os = "linux"))]
pub fn uninstall(_dry_run: bool, _log: &mut dyn FnMut(String)) -> Result<()> {
    Err(unsupported())
}

#[cfg(not(target_os = "linux"))]
fn unsupported() -> crate::Error {
    crate::Error::new(
        "install is not available on this OS: on macOS, build the app with `make macos-app` and pick it in System Settings (see README)",
    )
}
