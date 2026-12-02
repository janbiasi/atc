//! `atc tui`: a terminal UI for trying rules, following the log and
//! checking this machine. It goes through `atc-core` like every other entry
//! point, and it is read-only: nothing it does writes the config, the log or
//! any other file, and typed links stay in memory.

mod app;
mod input;
mod logtail;
#[cfg(test)]
mod tests;
mod theme;
mod ui;

use std::io::{self, IsTerminal};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use atc_core::{Error, Result, config};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{EnterAlternateScreen, enable_raw_mode};

pub use app::Options;
use app::{App, Paths};
use theme::{Look, Mode};

/// How long to wait for a key before checking the config and the log.
const TICK: Duration = Duration::from_millis(250);

/// Runs the TUI until the user quits.
pub fn run(opts: Options) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(Error::new("atc tui needs a terminal"));
    }
    let config = config::path();
    let paths = Paths {
        theme: config.with_file_name("theme.toml"),
        config,
        log: config::log_path(),
    };
    let mut look = Look::from_env();
    if theme::wants_detection(&paths.theme, look.no_color) {
        look.detected = detect_background();
    }
    let mut app = App::new(opts, paths, look);
    let mut terminal = match ratatui::try_init() {
        Ok(t) => t,
        Err(e) => {
            ratatui::restore();
            return Err(Error::new(format!("can't set up the terminal: {e}")));
        }
    };
    // Bracketed paste delivers a pasted link as one event instead of one
    // key per character. Not every terminal supports it, so a failure is
    // fine.
    let _ = execute!(io::stdout(), EnableBracketedPaste);
    // A reply to the background query that came in too late would read as
    // keys, and could open the editor.
    while event::poll(Duration::ZERO).unwrap_or(false) {
        let _ = event::read();
    }
    let result = event_loop(&mut terminal, &mut app);
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    result.map_err(Error::from)
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut App) -> io::Result<()> {
    while !app.quit {
        terminal.draw(|f| ui::render(app, f))?;
        if event::poll(TICK)? {
            match event::read()? {
                Event::Key(k) => app.key(k),
                Event::Paste(s) => app.paste(&s),
                _ => {}
            }
        }
        if let Some(path) = app.edit.take() {
            let outcome = suspended(terminal, || open_in_editor(&path))?;
            match outcome {
                Ok(()) => app.reload("back from the editor, config reloaded"),
                Err(e) => app.reload(&e),
            }
        }
        app.tick(Instant::now());
    }
    Ok(())
}

/// Asks the terminal whether its background is dark or light. Terminals
/// that don't answer get the dark palette, or `background` in the theme.
fn detect_background() -> Option<Mode> {
    use terminal_colorsaurus::{QueryOptions, ThemeMode, theme_mode};
    match theme_mode(QueryOptions::default()).ok()? {
        ThemeMode::Dark => Some(Mode::Dark),
        ThemeMode::Light => Some(Mode::Light),
    }
}

/// Gives the terminal back to the shell while `f` runs, e.g. an editor,
/// then takes it over again.
fn suspended<T>(terminal: &mut DefaultTerminal, f: impl FnOnce() -> T) -> io::Result<T> {
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    ratatui::try_restore()?;
    let out = f();
    enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)?;
    let _ = execute!(io::stdout(), EnableBracketedPaste);
    // Repaint everything. Not `clear`: it asks the terminal where the cursor
    // is, which not every terminal answers.
    let size = terminal.size()?;
    terminal.resize(ratatui::layout::Rect::new(0, 0, size.width, size.height))?;
    Ok(out)
}

/// Runs the user's editor on `path` and waits for it. The error is a
/// message for the status line.
fn open_in_editor(path: &Path) -> std::result::Result<(), String> {
    let var = |k: &str| std::env::var(k).ok();
    let words = editor_command(var("VISUAL"), var("EDITOR"));
    let Some((exe, args)) = words.split_first() else {
        return Err("no editor".into());
    };
    match Command::new(exe).args(args).arg(path).status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("{exe} exited with {s}")),
        Err(e) => Err(format!("can't start {exe}: {e} (set $EDITOR)")),
    }
}

/// The editor to run: `$VISUAL`, then `$EDITOR`, then vi. The variable may
/// carry arguments ("code --wait"), split at spaces like most tools do.
fn editor_command(visual: Option<String>, editor: Option<String>) -> Vec<String> {
    [visual, editor]
        .into_iter()
        .flatten()
        .map(|v| v.split_whitespace().map(String::from).collect::<Vec<_>>())
        .find(|w| !w.is_empty())
        .unwrap_or_else(|| vec!["vi".to_string()])
}

#[cfg(test)]
mod editor_tests {
    use super::editor_command;

    #[test]
    fn picks_visual_then_editor_then_vi() {
        let s = |v: &str| Some(v.to_string());
        assert_eq!(editor_command(s("nvim"), s("nano")), ["nvim"]);
        assert_eq!(editor_command(s(" "), s("code --wait")), ["code", "--wait"]);
        assert_eq!(editor_command(None, None), ["vi"]);
    }
}
