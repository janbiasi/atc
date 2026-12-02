//! The TUI driven with keys and drawn into a buffer, against a stub
//! browser and a config in a temp dir.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::{App, Focus, Options, Paths, View};
use crate::theme::{Look, Mode, Palette};
use crate::ui;

const CONFIG: &str = r#"
[default]
browser = "fake"
profile = "Personal"

[[rules]]
name = "jira"
url = ["*.atlassian.net"]
profile = "Work"

[[rules]]
name = "chat"
source = ["slack"]
profile = "Work"

[[rules]]
name = "ghost"
url = ["ghost.example", "re:[broken"]
profile = "Does Not Exist"
"#;

/// A temp dir with a stub browser "fake" (profiles Personal and Work) and
/// a config using it.
fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let exe = d.join("fake-browser");
    fs::write(&exe, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::create_dir(d.join("data")).unwrap();
    fs::write(
        d.join("data/Local State"),
        r#"{"profile":{"info_cache":{"Default":{"name":"Personal"},"Profile 1":{"name":"Work"}}}}"#,
    )
    .unwrap();
    let browsers = format!(
        "\n[browsers.fake]\ncommand = \"{}\"\nuser_data_dir = \"{}\"\n",
        exe.display(),
        d.join("data").display()
    );
    fs::write(d.join("config.toml"), format!("{CONFIG}{browsers}")).unwrap();
    dir
}

fn app(dir: &Path, url: Option<&str>) -> App {
    App::new(
        Options {
            url: url.map(String::from),
            sources: Vec::new(),
        },
        Paths {
            config: dir.join("config.toml"),
            log: dir.join("state/atc.log"),
            theme: dir.join("theme.toml"),
        },
        Look {
            detected: Some(Mode::Dark),
            no_color: false,
        },
    )
}

fn draw(app: &App, width: u16, height: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(width, height)).unwrap();
    t.draw(|f| ui::render(app, f)).unwrap();
    let buf = t.backend().buffer();
    let mut out = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

fn press(app: &mut App, code: KeyCode) {
    app.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn typing(app: &mut App, s: &str) {
    for c in s.chars() {
        press(app, KeyCode::Char(c));
    }
}

fn winner(app: &App) -> Option<usize> {
    app.eval.as_ref().ok()?.as_ref()?.decision.rule
}

#[test]
fn shows_the_winning_rule_and_its_command() {
    let dir = fixture();
    let app = app(dir.path(), Some("https://acme.atlassian.net/browse/X-1"));
    assert_eq!(app.focus, Focus::Rules, "a link given on the command line");
    assert_eq!(winner(&app), Some(0));
    let screen = draw(&app, 130, 30);
    assert!(screen.contains("▶"), "{screen}");
    assert!(screen.contains("✓ fake/Work"), "{screen}");
    assert!(
        screen.contains("\"--profile-directory=Profile 1\""),
        "{screen}"
    );
    assert!(
        screen.contains("browse/X-1"),
        "the whole command shows:\n{screen}"
    );
    assert!(
        screen.contains("match: url \"*.atlassian.net\""),
        "{screen}"
    );
}

#[test]
fn narrow_terminals_stack_the_panes() {
    let dir = fixture();
    let app = app(dir.path(), Some("https://example.com/"));
    let screen = draw(&app, 70, 34);
    for want in ["Rules", "Decision", "Rule jira", "none matched"] {
        assert!(screen.contains(want), "{want} missing:\n{screen}");
    }
    // Too small to be useful, but it must not panic.
    draw(&app, 10, 4);
}

#[test]
fn small_terminals_show_the_winner_and_command() {
    let dir = fixture();
    let app = app(dir.path(), Some("https://acme.atlassian.net/x"));
    for (w, h) in [(80, 24), (100, 30)] {
        let screen = draw(&app, w, h);
        println!("{w}x{h}:\n{screen}");
        if h >= 30 {
            assert!(screen.contains("Rule jira"), "{screen}");
        }
        for want in ["▶", "✓ fake/Work", "Profile 1", "if not   fake/Personal"] {
            assert!(
                screen.contains(want),
                "{want} missing at {w}x{h}:\n{screen}"
            );
        }
        assert_eq!(
            screen.matches("https://acme.atlassian.net/x").count(),
            2,
            "the link field and the end of the command at {w}x{h}:\n{screen}"
        );
    }
}

#[test]
fn typing_routes_on_every_key() {
    let dir = fixture();
    let mut app = app(dir.path(), None);
    assert_eq!(app.focus, Focus::Rules, "starts in normal mode");
    assert!(matches!(app.eval, Ok(None)));
    press(&mut app, KeyCode::Char('i'));
    assert_eq!(app.focus, Focus::Url);
    typing(&mut app, "example.com");
    assert_eq!(winner(&app), None, "no rule for it");
    let note = app
        .eval
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .link
        .note
        .clone();
    assert_eq!(note.as_deref(), Some("read as https://example.com"));

    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Source);
    typing(&mut app, "slack");
    assert_eq!(winner(&app), Some(1), "the source rule");

    app.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    assert_eq!(winner(&app), None, "source cleared");
    press(&mut app, KeyCode::Char('q'));
    assert!(!app.quit, "q is text inside a field");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.focus, Focus::Rules);
    press(&mut app, KeyCode::Char('q'));
    assert!(app.quit);
}

#[test]
fn vim_keys_and_arrows_move_around() {
    let dir = fixture();
    let mut app = app(dir.path(), Some("https://acme.atlassian.net/"));
    for (key, view) in [
        (KeyCode::Char('l'), View::Log),
        (KeyCode::Right, View::Machine),
        (KeyCode::Char('l'), View::Test),
        (KeyCode::Char('h'), View::Machine),
        (KeyCode::Left, View::Log),
        (KeyCode::Char('1'), View::Test),
    ] {
        press(&mut app, key);
        assert_eq!(app.view, view, "after {key:?}");
    }
    assert_eq!(app.selected, 0);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.selected, 2);
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.selected, 2, "stops at the last rule");
    press(&mut app, KeyCode::Char('k'));
    assert_eq!(app.selected, 1);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.selected, 0, "Enter goes back to the winner");

    // i edits the link from any view; h and l are text there.
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Char('i'));
    assert_eq!((app.view, app.focus), (View::Test, Focus::Url));
    typing(&mut app, "hl");
    assert_eq!(app.view, View::Test);
    assert!(app.url.text().ends_with("hl"));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.focus, Focus::Rules);
}

#[test]
fn e_asks_to_edit_the_config() {
    let dir = fixture();
    let mut app = app(dir.path(), None);
    press(&mut app, KeyCode::Char('e'));
    assert_eq!(app.edit, Some(dir.path().join("config.toml")));
    app.edit = None;
    press(&mut app, KeyCode::Char('E'));
    assert_eq!(app.edit, Some(dir.path().join("config.local.toml")));
    app.edit = None;
    press(&mut app, KeyCode::Char('i'));
    press(&mut app, KeyCode::Char('e'));
    assert_eq!(app.edit, None, "e is text in a field");
}

#[test]
fn shows_the_fallback_for_a_missing_profile() {
    let dir = fixture();
    let mut app = app(dir.path(), Some("https://ghost.example/x?token=abc"));
    assert_eq!(winner(&app), Some(2));
    press(&mut app, KeyCode::End);
    let screen = draw(&app, 130, 30);
    assert!(screen.contains("✗ fake/Does Not Exist"), "{screen}");
    assert!(screen.contains("✓ fake/Personal"), "{screen}");
    assert!(screen.contains("invalid regex"), "{screen}");
}

#[test]
fn explains_rules_after_the_winner() {
    let dir = fixture();
    let mut app = app(dir.path(), Some("https://acme.atlassian.net/"));
    app.source = crate::input::Input::new("slack");
    app.recompute();
    press(&mut app, KeyCode::Down);
    let screen = draw(&app, 130, 30);
    assert!(
        screen.contains("not reached, rule 1 matched first;"),
        "{screen}"
    );
    assert!(screen.contains("would match"), "{screen}");
}

#[test]
fn machine_view_checks_targets() {
    let dir = fixture();
    let mut app = app(dir.path(), None);
    assert!(app.machine.is_none(), "surveyed only when shown");
    app.focus = Focus::Rules;
    press(&mut app, KeyCode::Char('3'));
    assert_eq!(app.view, View::Machine);
    let screen = draw(&app, 130, 40);
    for want in [
        "loaded ",
        "default  → fake/Personal",
        "ghost",
        "fake",
        "Profile 1",
        "invalid regex",
    ] {
        assert!(screen.contains(want), "{want} missing:\n{screen}");
    }
}

#[test]
fn log_view_follows_the_log_without_creating_it() {
    let dir = fixture();
    let mut app = app(dir.path(), None);
    let log = dir.path().join("state/atc.log");
    app.tick(Instant::now());
    assert!(!log.exists() && !log.parent().unwrap().exists());

    app.view = View::Log;
    assert!(draw(&app, 100, 12).contains("No log lines yet"));

    fs::create_dir(log.parent().unwrap()).unwrap();
    fs::write(
        &log,
        "2026-11-26T22:05:26Z https://acme.atlassian.net -> fake/Work (jira)\n\
         2026-11-26T22:05:27Z https://ghost.example: ghost failed: no profile\n",
    )
    .unwrap();
    app.tick(Instant::now());
    let screen = draw(&app, 100, 12);
    assert!(screen.contains("2026-11-26 22:05:26"), "{screen}");
    assert!(
        screen.contains("https://acme.atlassian.net → fake/Work"),
        "{screen}"
    );
    assert!(screen.contains("following"), "{screen}");
}

#[test]
fn reloads_the_config_when_it_changes() {
    let dir = fixture();
    let mut app = app(dir.path(), Some("https://example.org/"));
    assert_eq!(winner(&app), None);
    let path = dir.path().join("config.toml");
    let cfg = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        format!("{cfg}\n[[rules]]\nname = \"org\"\nurl = [\"example.org\"]\nprofile = \"Work\"\n"),
    )
    .unwrap();
    app.tick(Instant::now() + Duration::from_secs(2));
    assert_eq!(winner(&app), Some(3));
    assert!(app.status.is_some());

    fs::write(&path, "[default\n").unwrap();
    app.tick(Instant::now() + Duration::from_secs(4));
    assert!(app.loaded.error.is_some());
    assert_eq!(winner(&app), None, "a broken config routes like the router");
    assert!(draw(&app, 130, 30).contains("config error"));
}

#[test]
fn paste_replaces_the_link() {
    let dir = fixture();
    let mut app = app(dir.path(), Some("https://example.com/"));
    app.paste("https://acme.atlassian.net/x\n");
    assert_eq!(app.url.text(), "https://acme.atlassian.net/x");
    assert_eq!(winner(&app), Some(0));
}

#[test]
fn no_color_keeps_the_marks() {
    let dir = fixture();
    let mut app = app(dir.path(), Some("https://acme.atlassian.net/"));
    app.palette = Palette::plain();
    let screen = draw(&app, 130, 30);
    assert!(screen.contains("✓ fake/Work"), "{screen}");
}

#[test]
fn theme_file_colors_the_tui_and_reports_mistakes() {
    use ratatui::style::Color;

    let dir = fixture();
    let theme = dir.path().join("theme.toml");
    fs::write(&theme, "[dark]\nselected = 33\n").unwrap();
    let mut app = app(dir.path(), Some("https://acme.atlassian.net/"));
    assert_eq!(app.theme_error, None);
    let mut t = Terminal::new(TestBackend::new(130, 30)).unwrap();
    t.draw(|f| ui::render(&app, f)).unwrap();
    let buf = t.backend().buffer();
    assert!(
        buf.content().iter().any(|c| c.bg == Color::Indexed(33)),
        "the selected row uses the theme's color"
    );

    // An edit is picked up like a config edit; a mistake keeps the TUI up.
    fs::write(&theme, "[dark]\nselected = 999\n").unwrap();
    app.tick(Instant::now() + Duration::from_secs(2));
    let status = app
        .status
        .as_ref()
        .map(|(s, _)| s.clone())
        .unwrap_or_default();
    assert!(status.contains("theme.toml: selected = 999"), "{status}");
    assert_eq!(app.palette, Palette::atc(Mode::Dark));
    press(&mut app, KeyCode::Char('3'));
    let screen = draw(&app, 130, 30);
    assert!(screen.contains("using the default colors"), "{screen}");
}

#[test]
fn header_centers_the_tabs_when_there_is_room() {
    let dir = fixture();
    let app = app(dir.path(), None);
    for width in [130usize, 60, 45] {
        let screen = draw(&app, width as u16, 30);
        // Row 1, without the one-column margin on each side.
        let row: Vec<char> = screen.lines().nth(1).unwrap_or_default().chars().collect();
        let header: String = row[1..width - 1].iter().collect();
        assert!(header.starts_with(" ATC "), "{header}");
        let at = |s: &str| header.split(s).next().map(|b| b.chars().count()).unwrap();
        let tabs = at("1 Test");
        let tabs_end = at("3 Machine") + "3 Machine".len();
        if width == 130 {
            assert!(header.contains("config.toml · 3 rules"), "{header}");
            let after = width - 2 - tabs_end;
            assert!(tabs.abs_diff(after) <= 1, "centered: {header}");
        } else {
            // No room to center: the tabs move next to the logo, and the
            // config state gives way when even that is too tight.
            assert_eq!(tabs, " ATC ".len() + 2, "{header}");
            assert_eq!(header.contains("config.toml"), width == 60, "{header}");
        }
    }
}
