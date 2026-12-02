//! The TUI's state and how keys and time change it. Drawing lives in `ui`,
//! so everything here can be tested without a terminal.
//!
//! Read-only: the TUI loads the config the way the router does and never
//! writes it, the log or anything else.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use atc_core::browser::{self, Found};
use atc_core::config::{self, Config};
use atc_core::opener::{self, Attempt};
use atc_core::route::{self, Decision, RuleCheck};
use atc_core::{Result, native};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use url::Url;

use crate::input::Input;
use crate::logtail::LogTail;
use crate::theme::{self, Look, Palette};

/// How often the config files are checked for changes.
const WATCH_EVERY: Duration = Duration::from_secs(1);
/// How long a status message stays in the footer.
const STATUS_FOR: Duration = Duration::from_secs(3);
/// Rows a page key moves.
const PAGE: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Test,
    Log,
    Machine,
}

impl View {
    pub const ALL: [View; 3] = [View::Test, View::Log, View::Machine];

    pub fn title(self) -> &'static str {
        match self {
            View::Test => "Test",
            View::Log => "Log",
            View::Machine => "Machine",
        }
    }
}

/// Which part of the Test view takes keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Url,
    Source,
    Rules,
}

impl Focus {
    /// The other text field.
    fn other(self) -> Focus {
        match self {
            Focus::Url => Focus::Source,
            Focus::Source | Focus::Rules => Focus::Url,
        }
    }
}

/// A move in the current view.
#[derive(Debug, Clone, Copy)]
enum Step {
    Up(usize),
    Down(usize),
    Top,
    Bottom,
}

/// What `atc tui` was started with.
#[derive(Debug, Default, Clone)]
pub struct Options {
    pub url: Option<String>,
    pub sources: Vec<String>,
}

/// Where the TUI reads from.
#[derive(Debug, Clone)]
pub struct Paths {
    /// The main config; the overlay is found next to it.
    pub config: PathBuf,
    pub log: PathBuf,
    /// The TUI's colors, `theme.toml` next to the config.
    pub theme: PathBuf,
}

/// The config as the router would load it right now.
#[derive(Debug, Default)]
pub struct Loaded {
    pub cfg: Config,
    pub warnings: Vec<String>,
    /// Why the config doesn't load. The router then sends every link to the
    /// detected browser, and so does the playground.
    pub error: Option<String>,
}

impl Loaded {
    pub fn from(result: Result<(Config, Vec<String>)>) -> Self {
        match result {
            Ok((cfg, warnings)) => Loaded {
                cfg,
                warnings,
                error: None,
            },
            Err(e) => Loaded {
                error: Some(e.to_string()),
                ..Loaded::default()
            },
        }
    }
}

/// A link typed into the playground.
#[derive(Debug, Clone)]
pub struct Link {
    /// The string the browser would get.
    pub handed: String,
    pub url: Url,
    /// Set when the TUI read the input differently from how the router
    /// would, e.g. by adding a missing scheme.
    pub note: Option<String>,
}

/// Where the playground's link goes, and why.
#[derive(Debug)]
pub struct Eval {
    pub link: Link,
    pub sources: Vec<String>,
    /// Every rule's check, in config order.
    pub checks: Vec<RuleCheck>,
    pub decision: Decision,
    /// The targets the router would try, in order, each with its command
    /// line or why it can't start. The router stops at the first command
    /// that launches.
    /// The command line is the executable and the arguments, quoted.
    pub attempts: Vec<(Attempt, std::result::Result<Vec<String>, String>)>,
}

/// What the Machine view shows.
#[derive(Debug)]
pub struct Machine {
    pub targets: Vec<(String, Result<Attempt>)>,
    pub problems: Vec<String>,
    pub browsers: Vec<(String, Found)>,
    /// Each browser's native host manifest and whether it exists.
    pub hosts: Vec<(String, PathBuf, bool)>,
}

impl Machine {
    fn survey(cfg: &Config) -> Self {
        Machine {
            targets: opener::check_targets(cfg),
            problems: cfg.validate(),
            browsers: browser::survey(&cfg.browsers),
            hosts: native::manifest_paths(cfg)
                .into_iter()
                .map(|(b, p)| {
                    let ok = p.is_file();
                    (b, p, ok)
                })
                .collect(),
        }
    }
}

/// Size and modification time of each config file, to notice edits.
type Stamp = Vec<Option<(Option<SystemTime>, u64)>>;

pub struct App {
    pub palette: Palette,
    pub look: Look,
    /// Why `theme.toml` was ignored, if it was.
    pub theme_error: Option<String>,
    pub paths: Paths,
    pub view: View,
    pub focus: Focus,
    pub url: Input,
    pub source: Input,
    pub loaded: Loaded,
    /// `Ok(None)` while the link field is empty.
    pub eval: std::result::Result<Option<Eval>, String>,
    /// The rule shown in the detail pane.
    pub selected: usize,
    pub log: LogTail,
    /// Lines scrolled up from the end of the log; 0 follows new lines.
    pub log_scroll: usize,
    pub machine: Option<Machine>,
    pub machine_scroll: usize,
    pub status: Option<(String, Instant)>,
    pub quit: bool,
    /// A config file to open in the user's editor. The event loop hands
    /// the terminal over, since the app itself can't.
    pub edit: Option<PathBuf>,
    stamp: Stamp,
    next_watch: Instant,
}

impl App {
    pub fn new(opts: Options, paths: Paths, look: Look) -> Self {
        let url = opts.url.unwrap_or_default();
        let mut app = App {
            palette: Palette::plain(),
            look,
            theme_error: None,
            log: LogTail::new(paths.log.clone()),
            view: View::Test,
            focus: Focus::Rules,
            url: Input::new(&url),
            source: Input::new(&opts.sources.join(" ")),
            loaded: Loaded::default(),
            eval: Ok(None),
            selected: 0,
            log_scroll: 0,
            machine: None,
            machine_scroll: 0,
            status: None,
            quit: false,
            edit: None,
            stamp: Vec::new(),
            next_watch: Instant::now(),
            paths,
        };
        app.load();
        app.log.poll();
        if let Some(e) = &app.theme_error {
            app.status = Some((e.clone(), Instant::now()));
        }
        app
    }

    /// The files whose edits reload the TUI.
    fn watched_files(&self) -> [PathBuf; 3] {
        [
            self.paths.config.clone(),
            config::local_path_for(&self.paths.config),
            self.paths.theme.clone(),
        ]
    }

    fn read_stamp(&self) -> Stamp {
        self.watched_files()
            .iter()
            .map(|p| fs::metadata(p).ok().map(|m| (m.modified().ok(), m.len())))
            .collect()
    }

    fn load(&mut self) {
        self.stamp = self.read_stamp();
        self.loaded = Loaded::from(config::load_from(&self.paths.config));
        (self.palette, self.theme_error) = theme::load(&self.paths.theme, self.look);
        self.machine = None;
        self.recompute();
        if self.view == View::Machine {
            self.survey();
        }
    }

    /// Loads the config again, e.g. after it changed on disk.
    pub fn reload(&mut self, why: &str) {
        self.load();
        let msg = match (&self.loaded.error, &self.theme_error) {
            (Some(_), _) => format!("{why}; the config has an error"),
            (None, Some(e)) => format!("{why}; {e}"),
            (None, None) => why.to_string(),
        };
        self.status = Some((msg, Instant::now()));
    }

    fn survey(&mut self) {
        self.machine = Some(Machine::survey(&self.loaded.cfg));
    }

    /// Notices config edits and new log lines. Called every loop turn.
    pub fn tick(&mut self, now: Instant) {
        if now >= self.next_watch {
            self.next_watch = now.checked_add(WATCH_EVERY).unwrap_or(now);
            if self.read_stamp() != self.stamp {
                self.reload("config changed, reloaded");
            }
        }
        let added = self.log.poll();
        if self.log_scroll > 0 {
            // Keep the lines on screen where they are.
            self.log_scroll = self.log_scroll.saturating_add(added);
        }
        if self
            .status
            .as_ref()
            .is_some_and(|(_, at)| now.saturating_duration_since(*at) > STATUS_FOR)
        {
            self.status = None;
        }
    }

    /// The sources typed into the source field: names separated by spaces,
    /// commas or `<`, the app that opened the link first.
    pub fn sources(&self) -> Vec<String> {
        self.source
            .text()
            .split(|c: char| c.is_whitespace() || c == ',' || c == '<')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    }

    /// Routes the playground's link again.
    pub fn recompute(&mut self) {
        let raw = self.url.text().trim();
        if raw.is_empty() {
            self.eval = Ok(None);
            return;
        }
        let link = match read_link(raw) {
            Ok(l) => l,
            Err(e) => {
                self.eval = Err(e);
                return;
            }
        };
        let sources = self.sources();
        let cfg = &self.loaded.cfg;
        let checks = route::explain(cfg, &link.url, &sources).collect();
        let decision = route::route(cfg, &link.url, &sources);
        let attempts = opener::attempts(cfg, &decision)
            .into_iter()
            .map(|a| {
                let cmd = opener::command(cfg, &a.browser, &a.profile, &link.handed)
                    .map(|(exe, args)| {
                        let mut words = vec![exe.display().to_string()];
                        words.extend(args.iter().map(|a| opener::quote_arg(a)));
                        words
                    })
                    .map_err(|e| e.to_string());
                (a, cmd)
            })
            .collect();
        if self.focus != Focus::Rules {
            self.selected = decision.rule.unwrap_or(0);
        }
        self.selected = self
            .selected
            .min(self.loaded.cfg.rules.len().saturating_sub(1));
        self.eval = Ok(Some(Eval {
            link,
            sources,
            checks,
            decision,
            attempts,
        }));
    }

    fn show(&mut self, view: View) {
        self.view = view;
        if view == View::Machine && self.machine.is_none() {
            self.survey();
        }
    }

    pub fn paste(&mut self, s: &str) {
        let field = match (self.view, self.focus) {
            (View::Test, Focus::Url | Focus::Rules) => {
                // Pasting a link anywhere in the Test view replaces it.
                if self.focus == Focus::Rules {
                    self.url = Input::default();
                    self.focus = Focus::Url;
                }
                &mut self.url
            }
            (View::Test, Focus::Source) => &mut self.source,
            _ => return,
        };
        field.paste(s);
        self.recompute();
    }

    /// Keys work like vim: in normal mode h/l (or ←/→) switch views and
    /// j/k (or ↓/↑) move; `i` or `/` edits the link and `s` the source,
    /// and Esc or Enter goes back to normal mode.
    pub fn key(&mut self, k: KeyEvent) {
        if k.kind == KeyEventKind::Release {
            return;
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if k.code == KeyCode::Char('c') && ctrl {
            self.quit = true;
            return;
        }
        if self.editing() {
            self.edit(k);
            return;
        }
        match k.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('h') | KeyCode::Left => self.step_view(false),
            KeyCode::Char('l') | KeyCode::Right => self.step_view(true),
            KeyCode::Char(c @ '1'..='9') => {
                let i = c.to_digit(10).and_then(|d| d.checked_sub(1)).unwrap_or(0) as usize;
                if let Some(v) = View::ALL.get(i) {
                    self.show(*v);
                }
            }
            KeyCode::Char('i' | '/') => {
                self.show(View::Test);
                self.focus = Focus::Url;
            }
            KeyCode::Char('s') => {
                self.show(View::Test);
                self.focus = Focus::Source;
            }
            KeyCode::Char('e') => self.edit = Some(self.paths.config.clone()),
            KeyCode::Char('E') => self.edit = Some(config::local_path_for(&self.paths.config)),
            KeyCode::Char('r') => {
                let why = if self.view == View::Machine {
                    "checked again"
                } else {
                    "config reloaded"
                };
                self.reload(why);
            }
            _ => {
                let step = match k.code {
                    KeyCode::Up | KeyCode::Char('k') => Step::Up(1),
                    KeyCode::Down | KeyCode::Char('j') => Step::Down(1),
                    KeyCode::PageUp => Step::Up(PAGE),
                    KeyCode::PageDown => Step::Down(PAGE),
                    KeyCode::Char('u') if ctrl => Step::Up(PAGE),
                    KeyCode::Char('d') if ctrl => Step::Down(PAGE),
                    KeyCode::Home | KeyCode::Char('g') => Step::Top,
                    KeyCode::End | KeyCode::Char('G') => Step::Bottom,
                    KeyCode::Enter if self.view == View::Test => {
                        // Back to the rule that won.
                        if let Ok(Some(e)) = &self.eval {
                            self.selected = e.decision.rule.unwrap_or(self.selected);
                        }
                        return;
                    }
                    _ => return,
                };
                self.step(step);
            }
        }
    }

    /// True while a text field takes the keys.
    pub fn editing(&self) -> bool {
        self.view == View::Test && self.focus != Focus::Rules
    }

    fn step_view(&mut self, forward: bool) {
        let n = View::ALL.len();
        let at = View::ALL.iter().position(|v| *v == self.view).unwrap_or(0);
        let next = if forward {
            at.saturating_add(1).checked_rem(n).unwrap_or(0)
        } else {
            at.checked_sub(1).unwrap_or(n.saturating_sub(1))
        };
        if let Some(v) = View::ALL.get(next) {
            self.show(*v);
        }
    }

    fn edit(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        let field = if self.focus == Focus::Url {
            &mut self.url
        } else {
            &mut self.source
        };
        let before = field.text().to_string();
        match k.code {
            KeyCode::Char('u') if ctrl => field.kill_to_start(),
            KeyCode::Char('k') if ctrl => field.kill_to_end(),
            KeyCode::Char('w') if ctrl => field.delete_word(),
            KeyCode::Char('a') if ctrl => field.home(),
            KeyCode::Char('e') if ctrl => field.end(),
            KeyCode::Char(_) if ctrl => {}
            KeyCode::Char(c) => field.insert(c),
            KeyCode::Backspace if ctrl || alt => field.delete_word(),
            KeyCode::Backspace => field.backspace(),
            KeyCode::Delete => field.delete(),
            KeyCode::Left => field.left(),
            KeyCode::Right => field.right(),
            KeyCode::Home => field.home(),
            KeyCode::End => field.end(),
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Up | KeyCode::Down => {
                self.focus = self.focus.other();
            }
            KeyCode::Esc | KeyCode::Enter => self.focus = Focus::Rules,
            _ => {}
        }
        if field.text() != before {
            self.recompute();
        }
    }

    /// Moves the rule selection, or scrolls the log or the machine view.
    fn step(&mut self, step: Step) {
        let (pos, last) = match self.view {
            View::Test => (self.selected, self.loaded.cfg.rules.len().saturating_sub(1)),
            // The log counts from its end, so up is further from 0.
            View::Log => (self.log_scroll, self.log.lines().len().saturating_sub(1)),
            View::Machine => (
                self.machine_scroll,
                crate::ui::machine_lines(self).len().saturating_sub(1),
            ),
        };
        let (up, down) = if self.view == View::Log {
            (true, false)
        } else {
            (false, true)
        };
        let to = |towards_end: bool, n: usize| {
            if towards_end {
                pos.saturating_add(n).min(last)
            } else {
                pos.saturating_sub(n)
            }
        };
        let new = match step {
            Step::Up(n) => to(up, n),
            Step::Down(n) => to(down, n),
            Step::Top => {
                if up {
                    last
                } else {
                    0
                }
            }
            Step::Bottom => {
                if down {
                    last
                } else {
                    0
                }
            }
        };
        match self.view {
            View::Test => self.selected = new,
            View::Log => self.log_scroll = new,
            View::Machine => self.machine_scroll = new,
        }
    }
}

/// Reads the link field like the router reads its argument. Input without
/// a scheme, which apps never send but people type, is read as https.
fn read_link(raw: &str) -> std::result::Result<Link, String> {
    match opener::parse_link(raw) {
        Ok((handed, url)) => Ok(Link {
            handed,
            url,
            note: None,
        }),
        Err(e) => {
            if opener::looks_like_url(raw) || raw.contains(char::is_whitespace) {
                return Err(e.to_string());
            }
            let with_scheme = format!("https://{raw}");
            match Url::parse(&with_scheme) {
                Ok(url)
                    if url
                        .host_str()
                        .is_some_and(|h| h.contains('.') || h == "localhost") =>
                {
                    Ok(Link {
                        note: Some(format!("read as {with_scheme}")),
                        handed: with_scheme,
                        url,
                    })
                }
                _ => Err(e.to_string()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_link_adds_a_missing_scheme() {
        let l = read_link("github.com/acme").unwrap();
        assert_eq!(l.handed, "https://github.com/acme");
        assert_eq!(l.note.as_deref(), Some("read as https://github.com/acme"));

        let l = read_link("https://Example.com/x").unwrap();
        assert_eq!(l.handed, "https://Example.com/x", "kept as typed");
        assert_eq!(l.note, None);

        assert!(read_link("not a link").is_err());
        assert!(read_link("nodot").is_err());
    }
}
