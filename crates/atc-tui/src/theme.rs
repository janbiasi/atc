//! The TUI's colors: atc's own palette in 256 colors, one for dark and one
//! for light terminals, or the terminal's 16 (`base = "terminal"`). Both can
//! be changed per role in `theme.toml` next to the config. `NO_COLOR` wins
//! over everything, and the marks (✓ ✗ ·) carry the meaning without color.
//! See `docs/adr/0010-tui-theme.md`.

use std::path::Path;

use ratatui::style::{Color, Modifier, Style};
use serde::Deserialize;

/// The styles the TUI draws with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub ok: Style,
    pub bad: Style,
    pub warn: Style,
    pub accent: Style,
    pub dim: Style,
    pub strong: Style,
    /// The selected row.
    pub selected: Style,
    /// The active tab of each view: Test, Log, Machine.
    pub tabs: [Style; 3],
}

impl Palette {
    /// atc's own colors, from the logo: violet for atc itself, and the
    /// cyan, pink and amber ends of its three routes for the three tabs.
    pub fn atc(mode: Mode) -> Self {
        let fg = |dark: u8, light: u8| {
            Style::new().fg(Color::Indexed(match mode {
                Mode::Dark => dark,
                Mode::Light => light,
            }))
        };
        Palette {
            ok: fg(114, 28),
            bad: fg(203, 160),
            warn: fg(214, 136),
            accent: fg(141, 63),
            dim: fg(244, 243),
            strong: Style::new().add_modifier(Modifier::BOLD),
            selected: Style::new().bg(Color::Indexed(match mode {
                Mode::Dark => 238,
                Mode::Light => 253,
            })),
            tabs: [fg(45, 32), fg(205, 162), fg(214, 136)],
        }
    }

    /// The terminal's 16 colors, so the user's terminal theme decides.
    pub fn terminal() -> Self {
        Palette {
            ok: Style::new().fg(Color::Green),
            bad: Style::new().fg(Color::Red),
            warn: Style::new().fg(Color::Yellow),
            accent: Style::new().fg(Color::Magenta),
            dim: Style::new().add_modifier(Modifier::DIM),
            strong: Style::new().add_modifier(Modifier::BOLD),
            selected: Style::new().bg(Color::Blue),
            tabs: [
                Style::new().fg(Color::Cyan),
                Style::new().fg(Color::Magenta),
                Style::new().fg(Color::Yellow),
            ],
        }
    }

    /// No colors at all, for `NO_COLOR` (<https://no-color.org>).
    pub fn plain() -> Self {
        Palette {
            ok: Style::new(),
            bad: Style::new().add_modifier(Modifier::BOLD),
            warn: Style::new().add_modifier(Modifier::BOLD),
            accent: Style::new().add_modifier(Modifier::BOLD),
            dim: Style::new().add_modifier(Modifier::DIM),
            strong: Style::new().add_modifier(Modifier::BOLD),
            selected: Style::new().add_modifier(Modifier::REVERSED),
            tabs: [Style::new(); 3],
        }
    }
}

/// Whether the terminal has a dark or a light background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Dark,
    Light,
}

/// What the TUI knows about the terminal before it reads the theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    /// The background the terminal reported, if it answered.
    pub detected: Option<Mode>,
    pub no_color: bool,
}

impl Look {
    pub fn from_env() -> Self {
        Look {
            detected: None,
            no_color: std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct File {
    base: Base,
    background: Background,
    dark: Roles,
    light: Roles,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Base {
    #[default]
    Atc,
    Terminal,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Background {
    #[default]
    Auto,
    Dark,
    Light,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Roles {
    ok: Option<Value>,
    bad: Option<Value>,
    warn: Option<Value>,
    accent: Option<Value>,
    dim: Option<Value>,
    strong: Option<Value>,
    selected: Option<Value>,
    tab_test: Option<Value>,
    tab_log: Option<Value>,
    tab_machine: Option<Value>,
}

/// A color as written in the file: a name, `#rrggbb` or a number 0-255.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Value {
    Number(i64),
    Text(String),
}

impl Value {
    fn color(&self, role: &str) -> Result<Color, String> {
        let parsed = match self {
            Value::Number(n) => u8::try_from(*n).ok().map(Color::Indexed),
            Value::Text(s) => s.parse().ok(),
        };
        parsed.ok_or_else(|| {
            let shown = match self {
                Value::Number(n) => n.to_string(),
                Value::Text(s) => format!("{s:?}"),
            };
            format!("{role} = {shown}: use a color name, \"#rrggbb\" or a number from 0 to 255")
        })
    }
}

/// True when the TUI should ask the terminal for its background: colors
/// are on and the theme file doesn't name the background.
pub fn wants_detection(path: &Path, no_color: bool) -> bool {
    !no_color && read(path).map_or(true, |f| f.background == Background::Auto)
}

/// The palette for `look` and the theme file at `path`. A missing file
/// means the defaults. A broken one also means the defaults, plus a message
/// for the user; the TUI never fails to start over its colors.
pub fn load(path: &Path, look: Look) -> (Palette, Option<String>) {
    if look.no_color {
        return (Palette::plain(), None);
    }
    match read(path).and_then(|f| palette(&f, look)) {
        Ok(p) => (p, None),
        Err(e) => {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            let name = name.unwrap_or_else(|| "theme".into());
            (
                palette(&File::default(), look).unwrap_or_else(|_| Palette::terminal()),
                Some(format!("{name}: {e}")),
            )
        }
    }
}

fn read(path: &Path) -> Result<File, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).map_err(|e| e.message().to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(File::default()),
        Err(e) => Err(e.to_string()),
    }
}

fn palette(f: &File, look: Look) -> Result<Palette, String> {
    let mode = match f.background {
        Background::Auto => look.detected.unwrap_or(Mode::Dark),
        Background::Dark => Mode::Dark,
        Background::Light => Mode::Light,
    };
    let mut p = match f.base {
        Base::Atc => Palette::atc(mode),
        Base::Terminal => Palette::terminal(),
    };
    let roles = match mode {
        Mode::Dark => &f.dark,
        Mode::Light => &f.light,
    };
    let fg = |style: &mut Style, role: &str, v: &Option<Value>| -> Result<(), String> {
        if let Some(v) = v {
            // A color replaces the faint look of `dim` in the terminal base.
            let mut s = Style::new().fg(v.color(role)?);
            s.add_modifier = style.add_modifier.difference(Modifier::DIM);
            *style = s;
        }
        Ok(())
    };
    fg(&mut p.ok, "ok", &roles.ok)?;
    fg(&mut p.bad, "bad", &roles.bad)?;
    fg(&mut p.warn, "warn", &roles.warn)?;
    fg(&mut p.accent, "accent", &roles.accent)?;
    fg(&mut p.dim, "dim", &roles.dim)?;
    fg(&mut p.strong, "strong", &roles.strong)?;
    let [test, log, machine] = &mut p.tabs;
    fg(test, "tab_test", &roles.tab_test)?;
    fg(log, "tab_log", &roles.tab_log)?;
    fg(machine, "tab_machine", &roles.tab_machine)?;
    if let Some(v) = &roles.selected {
        p.selected = Style::new().bg(v.color("selected")?);
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: Look = Look {
        detected: Some(Mode::Dark),
        no_color: false,
    };
    const LIGHT: Look = Look {
        detected: Some(Mode::Light),
        no_color: false,
    };

    fn with(text: &str, look: Look) -> (Palette, Option<String>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.toml");
        std::fs::write(&path, text).unwrap();
        load(&path, look)
    }

    #[test]
    fn no_file_means_atc_colors_for_the_background() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.toml");
        assert_eq!(load(&path, DARK), (Palette::atc(Mode::Dark), None));
        assert_eq!(load(&path, LIGHT), (Palette::atc(Mode::Light), None));
        let unknown = Look {
            detected: None,
            no_color: false,
        };
        assert_eq!(load(&path, unknown).0, Palette::atc(Mode::Dark));
        assert!(wants_detection(&path, false));
        assert!(!wants_detection(&path, true));
    }

    #[test]
    fn roles_override_per_background() {
        let text =
            "[dark]\naccent = 33\nselected = \"#202020\"\ntab_log = 1\n[light]\nok = \"blue\"\n";
        let (dark, err) = with(text, DARK);
        assert_eq!(err, None);
        assert_eq!(dark.accent, Style::new().fg(Color::Indexed(33)));
        assert_eq!(dark.selected, Style::new().bg(Color::Rgb(0x20, 0x20, 0x20)));
        assert_eq!(dark.ok, Palette::atc(Mode::Dark).ok);
        assert_eq!(dark.tabs[1], Style::new().fg(Color::Indexed(1)));
        assert_eq!(dark.tabs[0], Palette::atc(Mode::Dark).tabs[0]);
        let (light, _) = with(text, LIGHT);
        assert_eq!(light.ok, Style::new().fg(Color::Blue));
        assert_eq!(light.accent, Palette::atc(Mode::Light).accent);
    }

    #[test]
    fn terminal_base_is_the_16_colors() {
        let (p, err) = with("base = \"terminal\"\n", LIGHT);
        assert_eq!((p, err), (Palette::terminal(), None));
        let (p, _) = with("base = \"terminal\"\n[dark]\ndim = 8\n", DARK);
        assert_eq!(p.dim, Style::new().fg(Color::Indexed(8)));
    }

    #[test]
    fn background_can_be_set_by_hand() {
        let (p, _) = with("background = \"light\"\n", DARK);
        assert_eq!(p, Palette::atc(Mode::Light));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.toml");
        std::fs::write(&path, "background = \"light\"\n").unwrap();
        assert!(!wants_detection(&path, false));
    }

    #[test]
    fn mistakes_fall_back_with_a_message() {
        for (text, want) in [
            ("[dark]\naccent = 300\n", "accent = 300"),
            ("[dark]\nok = \"chartreuse\"\n", "ok = \"chartreuse\""),
            ("[dark]\nfancy = 1\n", "fancy"),
            ("base = \"neon\"\n", "neon"),
            ("not toml", ""),
        ] {
            let (p, err) = with(text, DARK);
            assert_eq!(p, Palette::atc(Mode::Dark), "{text}");
            let err = err.unwrap_or_default();
            assert!(
                err.starts_with("theme.toml: ") && err.contains(want),
                "{text}: {err}"
            );
        }
    }

    #[test]
    fn no_color_wins_over_the_file() {
        let look = Look {
            detected: Some(Mode::Dark),
            no_color: true,
        };
        let (p, err) = with("[dark]\naccent = 33\n", look);
        assert_eq!((p, err), (Palette::plain(), None));
        let [t1, t2, t3] = p.tabs;
        for s in [
            p.ok, p.bad, p.warn, p.accent, p.dim, p.strong, p.selected, t1, t2, t3,
        ] {
            assert_eq!((s.fg, s.bg), (None, None), "{s:?}");
        }
    }
}
