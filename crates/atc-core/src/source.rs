//! Which app opened a link.

/// Process names from atc's parent up to (not including) init, e.g.
/// `[xdg-open, slack, systemd]`. Each process contributes its comm name and
/// its executable's file name when they differ.
///
/// Links routed through xdg-desktop-portal (Flatpak apps) show the portal,
/// not the app.
#[cfg(target_os = "linux")]
pub fn ancestors() -> Vec<String> {
    use std::fs;
    use std::path::Path;

    let mut names: Vec<String> = Vec::new();
    let mut add = |n: &str| {
        let n = n.trim();
        if !n.is_empty() && !names.iter().any(|x| x == n) {
            names.push(n.to_string());
        }
    };
    let mut pid = std::os::unix::process::parent_id();
    for _ in 0..64 {
        if pid <= 1 {
            break;
        }
        let dir = Path::new("/proc").join(pid.to_string());
        if let Ok(comm) = fs::read_to_string(dir.join("comm")) {
            add(&comm);
        }
        if let Ok(exe) = fs::read_link(dir.join("exe")) {
            let exe = exe.to_string_lossy();
            let exe = exe.trim_end_matches(" (deleted)");
            add(exe.rsplit('/').next().unwrap_or(exe));
        }
        pid = parent_of(&dir);
    }
    names
}

/// Reads the `PPid` field from `/proc/<pid>/status`.
#[cfg(target_os = "linux")]
fn parent_of(dir: &std::path::Path) -> u32 {
    std::fs::read_to_string(dir.join("status"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("PPid:"))
                .and_then(|v| v.trim().parse().ok())
        })
        .unwrap_or(0)
}

/// Not available here. On macOS links arrive as Apple Events, and the
/// sending app is read from the event by the .app shim, which passes it to
/// `atc open --source <app>`.
#[cfg(not(target_os = "linux"))]
pub fn ancestors() -> Vec<String> {
    Vec::new()
}
