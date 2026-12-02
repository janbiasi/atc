//! Drawing the TUI, with the styles from [`crate::theme`]. Marks (✓ ✗ ·)
//! carry the meaning on their own, so `NO_COLOR` loses nothing.

use atc_core::browser::Found;
use atc_core::config::Rule;
use atc_core::route::{self, Check};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Cell, Padding, Paragraph, Row, Table, TableState, Wrap};

use crate::app::{App, Eval, Focus, Machine, View};
use crate::logtail;

/// The gap between boxes, in rows and columns alike.
const GAP: u16 = 1;

pub fn render(app: &App, f: &mut Frame) {
    let area = f.area().inner(Margin::new(1, 1));
    let [header, _, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(GAP),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(area);
    render_header(app, f, header);
    match app.view {
        View::Test => render_test(app, f, body),
        View::Log => render_log(app, f, body),
        View::Machine => render_machine(app, f, body),
    }
    render_footer(app, f, footer);
}

fn render_header(app: &App, f: &mut Frame, area: Rect) {
    let p = &app.palette;
    let logo = Line::from(Span::styled(
        " ATC ",
        p.accent.add_modifier(Modifier::BOLD | Modifier::REVERSED),
    ));
    let mut spans = Vec::new();
    for (i, v) in View::ALL.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("   "));
        }
        let style = if *v == app.view {
            let tab = p.tabs.get(i).copied().unwrap_or(p.accent);
            tab.add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            p.dim
        };
        spans.push(Span::styled(
            format!("{} {}", i.saturating_add(1), v.title()),
            style,
        ));
    }
    let tabs = Line::from(spans);

    let loaded = &app.loaded;
    let state = if loaded.error.is_some() {
        Span::styled("config error, see 3 Machine", p.bad)
    } else if loaded.cfg.files.is_empty() {
        Span::styled("no config", p.warn)
    } else {
        let names: Vec<String> = loaded
            .cfg
            .files
            .iter()
            .filter_map(|f| f.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .collect();
        let rules = loaded.cfg.rules.len();
        Span::styled(
            format!("{} · {rules} rule{}", names.join(" + "), plural(rules)),
            p.dim,
        )
    };
    let state = Line::from(state).right_aligned();

    // The tabs sit in the middle when there is room on both sides, else
    // right after the logo. The config state gives way to the tabs.
    let width = |l: &Line| u16::try_from(l.width()).unwrap_or(u16::MAX);
    let (logo_w, tabs_w, state_w) = (width(&logo), width(&tabs), width(&state));
    let left = logo_w.saturating_add(2);
    let centered = area.width.saturating_sub(tabs_w) / 2;
    let fits =
        |x: u16| x.saturating_add(tabs_w).saturating_add(2) <= area.width.saturating_sub(state_w);
    let x = if centered >= left && fits(centered) {
        centered
    } else {
        left
    };
    f.render_widget(logo, area);
    if fits(x) {
        f.render_widget(state, area);
    }
    let tabs_area = Rect {
        x: area.x.saturating_add(x),
        width: area.width.saturating_sub(x),
        ..area
    };
    f.render_widget(tabs, tabs_area);
}

fn render_footer(app: &App, f: &mut Frame, area: Rect) {
    let keys: &[(&str, &str)] = match (app.view, app.editing()) {
        (_, true) => &[
            ("Esc", "done"),
            ("Tab", "other field"),
            ("^U", "clear"),
            ("^C", "quit"),
        ],
        (View::Test, false) => &[
            ("i", "link"),
            ("s", "source"),
            ("j/k", "rule"),
            ("h/l", "tabs"),
            ("e", "edit config"),
            ("r", "reload"),
            ("q", "quit"),
        ],
        (View::Log, false) => &[
            ("j/k", "scroll"),
            ("G", "follow"),
            ("h/l", "tabs"),
            ("q", "quit"),
        ],
        (View::Machine, false) => &[
            ("j/k", "scroll"),
            ("e", "edit config"),
            ("r", "check again"),
            ("h/l", "tabs"),
            ("q", "quit"),
        ],
    };
    let p = &app.palette;
    let mut spans = Vec::new();
    for (key, what) in keys {
        spans.push(Span::styled(*key, p.strong));
        spans.push(Span::styled(format!(" {what}   "), p.dim));
    }
    let hints = Line::from(spans);
    let Some((msg, _)) = &app.status else {
        f.render_widget(hints, area);
        return;
    };
    let status = Span::styled(msg.clone(), p.accent);
    // A message too long to sit beside the hints replaces them for a moment.
    if hints.width().saturating_add(status.width()) < usize::from(area.width) {
        f.render_widget(hints, area);
        f.render_widget(Line::from(status).right_aligned(), area);
    } else {
        f.render_widget(Line::from(status), area);
    }
}

// ---- Test ----

fn render_test(app: &App, f: &mut Frame, area: Rect) {
    let [fields, rest] = Layout::vertical([Constraint::Length(3), Constraint::Fill(1)])
        .spacing(GAP)
        .areas(area);
    let [url_area, source_area] = Layout::horizontal([Constraint::Fill(3), Constraint::Fill(1)])
        .spacing(GAP)
        .areas(fields);
    render_url(app, f, url_area);
    render_source(app, f, source_area);

    if rest.width >= 110 {
        let [rules, side] =
            Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                .spacing(GAP)
                .areas(rest);
        let decision = decision_text(app, side.width.saturating_sub(4));
        let height = wrapped_height(&decision, side.width.saturating_sub(4)).saturating_add(2);
        let [dec, detail] = Layout::vertical([Constraint::Length(height), Constraint::Fill(1)])
            .spacing(GAP)
            .areas(side);
        render_rules(app, f, rules);
        render_decision(app, f, dec, decision);
        render_detail(app, f, detail);
    } else {
        // Stacked: the decision first, then every rule if it fits, then
        // the rule detail if there is room for it; spare rows go to the
        // rules.
        let decision = decision_text(app, rest.width.saturating_sub(4));
        let needed = wrapped_height(&decision, rest.width.saturating_sub(4)).saturating_add(2);
        let dec_height = needed.min(rest.height.saturating_sub(5));
        let left = rest
            .height
            .saturating_sub(dec_height)
            .saturating_sub(GAP * 2);
        let rules_need = rules_height(app).min(left);
        let detail_height = match detail_height(app).min(left.saturating_sub(rules_need)) {
            h if h >= 4 => h,
            _ => 0,
        };
        let [rules, dec, detail] = Layout::vertical([
            Constraint::Length(left.saturating_sub(detail_height)),
            Constraint::Length(dec_height),
            Constraint::Length(detail_height),
        ])
        .spacing(GAP)
        .areas(rest);
        render_rules(app, f, rules);
        render_decision(app, f, dec, decision);
        render_detail(app, f, detail);
    }
}

/// Rows the rules table needs to show every rule: borders, header, rules.
fn rules_height(app: &App) -> u16 {
    let rows = app.loaded.cfg.rules.len().max(1).saturating_add(3);
    u16::try_from(rows).unwrap_or(u16::MAX)
}

/// Rows the selected rule's detail needs: borders, the target, each
/// pattern and the result.
fn detail_height(app: &App) -> u16 {
    let Some(r) = app.loaded.cfg.rules.get(app.selected) else {
        return 3;
    };
    let rows = 3usize
        .saturating_add(r.url.len().max(1))
        .saturating_add(r.source.len().max(1))
        .saturating_add(usize::from(matches!(app.eval, Ok(Some(_)))));
    u16::try_from(rows).unwrap_or(u16::MAX)
}

/// A bordered box with one column of padding inside.
fn boxed<'a>() -> Block<'a> {
    Block::bordered().padding(Padding::horizontal(1))
}

/// Width of the labels in the decision and rule panes.
const LABEL: usize = 9;

/// `words` after a dim `label`, wrapped at word boundaries to `width`, with
/// the following lines indented under the first word. A word longer than
/// a line is left to the paragraph's own wrapping.
fn hanging(
    app: &App,
    label: &str,
    words: &[String],
    style: Style,
    width: usize,
) -> Vec<Line<'static>> {
    let room = width.saturating_sub(LABEL).max(10);
    let mut rows: Vec<String> = Vec::new();
    let mut row = String::new();
    for w in words {
        let len = row.chars().count().saturating_add(w.chars().count());
        if !row.is_empty() && len >= room {
            rows.push(std::mem::take(&mut row));
        }
        if !row.is_empty() {
            row.push(' ');
        }
        row.push_str(w);
    }
    rows.push(row);
    rows.into_iter()
        .enumerate()
        .map(|(i, r)| {
            let head = if i == 0 { label } else { "" };
            Line::from(vec![
                Span::styled(format!("{head:<LABEL$}"), app.palette.dim),
                Span::styled(r, style),
            ])
        })
        .collect()
}

/// About how many rows `text` takes when wrapped to `width`. Word wrapping
/// can take a row more than this per line, so each line gets one spare
/// column.
fn wrapped_height(text: &Text, width: u16) -> u16 {
    let width = usize::from(width.max(2)).saturating_sub(1);
    let rows: usize = text
        .lines
        .iter()
        .map(|l| l.width().div_ceil(width).max(1))
        .sum();
    u16::try_from(rows).unwrap_or(u16::MAX)
}

fn field_block<'a>(app: &App, title: &'a str, focused: bool) -> Block<'a> {
    let style = if focused {
        app.palette.accent
    } else {
        app.palette.dim
    };
    boxed()
        .border_style(style)
        .title(Span::styled(format!(" {title} "), app.palette.strong))
}

/// A text field with its cursor, or a dim placeholder while it is empty.
fn render_field(
    app: &App,
    f: &mut Frame,
    area: Rect,
    block: Block,
    input: &crate::input::Input,
    focused: bool,
    placeholder: &str,
) {
    let inner = block.inner(area);
    f.render_widget(block, area);
    let (shown, col) = input.view(usize::from(inner.width.saturating_sub(1)));
    if shown.is_empty() {
        f.render_widget(Span::styled(placeholder, app.palette.dim), inner);
    } else {
        f.render_widget(Span::raw(shown), inner);
    }
    if focused {
        let col = u16::try_from(col).unwrap_or(u16::MAX);
        f.set_cursor_position(Position::new(inner.x.saturating_add(col), inner.y));
    }
}

fn render_url(app: &App, f: &mut Frame, area: Rect) {
    let focused = app.focus == Focus::Url;
    let mut block = field_block(app, "Link", focused);
    match &app.eval {
        Err(e) => block = block.title_bottom(Span::styled(format!(" {e} "), app.palette.bad)),
        Ok(Some(Eval { link, .. })) => {
            if let Some(note) = &link.note {
                block = block.title_bottom(Span::styled(format!(" {note} "), app.palette.warn));
            }
        }
        Ok(None) => {}
    }
    render_field(
        app,
        f,
        area,
        block,
        &app.url,
        focused,
        "press i to type a link, or paste one",
    );
}

fn render_source(app: &App, f: &mut Frame, area: Rect) {
    let focused = app.focus == Focus::Source;
    let mut block = field_block(app, "Source", focused);
    let sources = app.sources();
    if sources.len() > 1 {
        block = block.title_bottom(Span::styled(
            format!(" checked as {} ", sources.join(" < ")),
            app.palette.dim,
        ));
    }
    render_field(app, f, area, block, &app.source, focused, "e.g. slack");
}

fn mark<'a>(app: &App, c: Option<Check>) -> Span<'a> {
    let p = &app.palette;
    match c {
        Some(Check::Hit(_)) => Span::styled("✓", p.ok),
        Some(Check::Miss) => Span::styled("✗", p.bad),
        Some(Check::Any) => Span::styled("·", p.dim),
        None => Span::raw(" "),
    }
}

fn target(browser: &str, profile: &str) -> String {
    let b = if browser.is_empty() {
        "<detected>"
    } else {
        browser
    };
    if profile.is_empty() {
        b.to_string()
    } else {
        format!("{b}/{profile}")
    }
}

fn render_rules(app: &App, f: &mut Frame, area: Rect) {
    let p = &app.palette;
    let focused = app.focus == Focus::Rules;
    let block = boxed()
        .border_style(if focused { p.accent } else { p.dim })
        .title(Span::styled(" Rules ", p.strong))
        .title(Span::styled("first match wins ", p.dim).into_right_aligned_line());
    let rules = &app.loaded.cfg.rules;
    if rules.is_empty() {
        f.render_widget(
            Paragraph::new(Span::styled(
                "No rules: every link goes to the default target.",
                p.dim,
            ))
            .block(block)
            .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }
    let eval = app.eval.as_ref().ok().and_then(|e| e.as_ref());
    let winner = eval.and_then(|e| e.decision.rule);
    let rows = rules.iter().enumerate().map(|(i, r)| {
        let check = eval.and_then(|e| e.checks.get(i)).copied();
        let after = winner.is_some_and(|w| i > w);
        let won = winner == Some(i);
        let style = if won {
            p.ok.add_modifier(Modifier::BOLD)
        } else if after {
            p.dim
        } else {
            Style::new()
        };
        Row::new(vec![
            Cell::from(if won { "▶" } else { " " }),
            Cell::from(format!("{}", i.saturating_add(1))),
            Cell::from(r.label(i)),
            Cell::from(mark(app, check.map(|c| c.url))),
            Cell::from(mark(app, check.map(|c| c.source))),
            Cell::from(target(&r.browser, &r.profile)),
        ])
        .style(style)
    });
    let header = Row::new(["", "#", "rule", "url", "src", "target"]).style(p.dim);
    let table = Table::new(
        rows,
        [
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Fill(1),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Fill(1),
        ],
    )
    .header(header)
    .block(block)
    .row_highlight_style(p.selected);
    let mut state = TableState::default().with_selected(Some(app.selected));
    f.render_stateful_widget(table, area, &mut state);
}

/// Where the link goes: the rule, the target and its command, and the
/// fallbacks behind it.
fn decision_text(app: &App, width: u16) -> Text<'static> {
    let width = usize::from(width);
    let p = &app.palette;
    let mut lines = Vec::new();
    if let Some(e) = &app.loaded.error {
        lines.push(Line::from(Span::styled(
            format!("config error, so links go to the detected browser: {e}"),
            p.bad,
        )));
    }
    let eval = match &app.eval {
        Ok(Some(e)) => e,
        Ok(None) => {
            lines.push(Line::from(Span::styled(
                "Type a link above to see where atc sends it.",
                p.dim,
            )));
            return Text::from(lines);
        }
        Err(_) => {
            lines.push(Line::from(Span::styled(
                "Not a link yet: atc gets full URLs, like https://example.com/page.",
                p.dim,
            )));
            return Text::from(lines);
        }
    };
    let rule = match eval.decision.rule {
        Some(_) => eval.decision.rule_label.clone(),
        None => "none matched, so the default target".into(),
    };
    lines.push(Line::from(vec![
        Span::styled("rule     ", p.dim),
        Span::styled(rule, p.strong),
    ]));
    let mut launched = false;
    let mut later = Vec::new();
    for (a, cmd) in &eval.attempts {
        let shown = target(&a.browser, &a.profile);
        if launched {
            later.push(shown);
            continue;
        }
        match cmd {
            Ok(cmd) => {
                launched = true;
                lines.push(Line::from(vec![
                    Span::styled("opens    ", p.dim),
                    Span::styled(format!("✓ {shown}"), p.ok.add_modifier(Modifier::BOLD)),
                    Span::styled(format!("  ({})", a.why), p.dim),
                ]));
                lines.extend(hanging(app, "command", cmd, Style::new(), width));
            }
            Err(e) => {
                let mut words = vec![format!("✗ {shown}:")];
                words.extend(e.split(' ').map(String::from));
                lines.extend(hanging(app, "skips", &words, p.bad, width));
            }
        }
    }
    if !launched {
        lines.push(Line::from(Span::styled(
            "nothing on this machine can open it",
            p.bad,
        )));
    }
    if !later.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("if not   ", p.dim),
            Span::styled(later.join(" → "), p.dim),
        ]));
    }
    Text::from(lines)
}

fn render_decision(app: &App, f: &mut Frame, area: Rect, text: Text<'static>) {
    let block = boxed()
        .border_style(app.palette.dim)
        .title(Span::styled(" Decision ", app.palette.strong));
    f.render_widget(
        Paragraph::new(text).block(block).wrap(Wrap { trim: false }),
        area,
    );
}

/// The selected rule's patterns, each marked with whether it matches.
fn render_detail(app: &App, f: &mut Frame, area: Rect) {
    let p = &app.palette;
    let Some(rule) = app.loaded.cfg.rules.get(app.selected) else {
        f.render_widget(
            boxed()
                .border_style(p.dim)
                .title(Span::styled(" Rule ", p.strong)),
            area,
        );
        return;
    };
    let block = boxed().border_style(p.dim).title(Span::styled(
        format!(" Rule {} ", rule.label(app.selected)),
        p.strong,
    ));
    let eval = app.eval.as_ref().ok().and_then(|e| e.as_ref());
    let mut lines = vec![Line::from(vec![
        Span::styled("target   ", p.dim),
        Span::raw(target(&rule.browser, &rule.profile)),
    ])];
    pattern_lines(app, &mut lines, "url", rule.url.len(), "any link", |i| {
        let pat = rule.url.get(i)?;
        let hit = eval.map(|e| route::match_url(pat, &e.link.url));
        let note = pat
            .error()
            .map(|e| format!("invalid regex, never matches: {e}"));
        Some((pat.as_str().to_string(), hit, note))
    });
    pattern_lines(
        app,
        &mut lines,
        "source",
        rule.source.len(),
        "any app",
        |i| {
            let pat = rule.source.get(i)?;
            let hit = eval.map(|e| route::match_source(pat, &e.sources));
            Some((pat.clone(), hit, None))
        },
    );
    if let Some(e) = eval {
        lines.push(result_line(app, rule, e));
    }
    f.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// One line per pattern, `label` on the first; `pattern(i)` gives its text,
/// whether it matches the link (`None` without a link) and a note.
fn pattern_lines(
    app: &App,
    lines: &mut Vec<Line<'static>>,
    label: &str,
    count: usize,
    empty: &str,
    pattern: impl Fn(usize) -> Option<(String, Option<bool>, Option<String>)>,
) {
    let p = &app.palette;
    let head = |first: bool| Span::styled(format!("{:<9}", if first { label } else { "" }), p.dim);
    if count == 0 {
        lines.push(Line::from(vec![
            head(true),
            Span::styled(empty.to_string(), p.dim),
        ]));
        return;
    }
    for i in 0..count {
        let Some((text, hit, note)) = pattern(i) else {
            continue;
        };
        let m = mark(
            app,
            hit.map(|h| if h { Check::Hit(0) } else { Check::Miss }),
        );
        let mut spans = vec![head(i == 0), m, Span::raw(" "), Span::raw(text)];
        if let Some(note) = note {
            spans.push(Span::styled(format!("  {note}"), p.bad));
        }
        lines.push(Line::from(spans));
    }
}

fn result_line(app: &App, rule: &Rule, e: &Eval) -> Line<'static> {
    let p = &app.palette;
    let check = e.checks.get(app.selected).copied();
    let head = Span::styled("result   ", p.dim);
    let Some(check) = check else {
        return Line::from(head);
    };
    let (text, style) = match e.decision.rule {
        Some(w) if w == app.selected => (format!("match: {}", check.reason(rule)), p.ok),
        Some(w) if w < app.selected => {
            let would = if check.matched() {
                "would match too"
            } else {
                "would not match either"
            };
            (
                format!(
                    "not reached, rule {} matched first; {would}",
                    w.saturating_add(1)
                ),
                p.dim,
            )
        }
        _ => (format!("skipped: {}", check.reason(rule)), p.warn),
    };
    Line::from(vec![head, Span::styled(text, style)])
}

// ---- Log ----

fn render_log(app: &App, f: &mut Frame, area: Rect) {
    let p = &app.palette;
    let lines = app.log.lines();
    let state = if app.log_scroll == 0 {
        " following ".to_string()
    } else {
        format!(" {} newer lines below · G to follow ", app.log_scroll)
    };
    let block = boxed()
        .border_style(p.dim)
        .title(Span::styled(" Log ", p.strong))
        .title(
            Span::styled(format!("{} ", app.log.path().display()), p.dim).into_right_aligned_line(),
        )
        .title_bottom(Span::styled(state, p.dim));
    if lines.is_empty() {
        f.render_widget(
            Paragraph::new(Span::styled(
                "No log lines yet. atc writes one line for each link it opens, with scheme and host only.",
                p.dim,
            ))
            .block(block)
            .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }
    let height = usize::from(block.inner(area).height);
    let end = lines.len().saturating_sub(app.log_scroll);
    let start = end.saturating_sub(height);
    let shown: Vec<Line> = lines.range(start..end).map(|l| log_line(app, l)).collect();
    f.render_widget(Paragraph::new(shown).block(block), area);
}

fn log_line(app: &App, line: &str) -> Line<'static> {
    let p = &app.palette;
    let (ts, msg) = logtail::split(line);
    let mut spans = Vec::new();
    if !ts.is_empty() {
        let ts = ts.replace('T', " ").trim_end_matches('Z').to_string();
        spans.push(Span::styled(format!("{ts}  "), p.dim));
    }
    if msg.contains(" failed: ") || msg.starts_with("could not") || msg.contains("config error") {
        spans.push(Span::styled(msg.to_string(), p.bad));
    } else if msg.starts_with("warning") || msg.starts_with("skip") {
        spans.push(Span::styled(msg.to_string(), p.warn));
    } else if let Some((from, to)) = msg.split_once(" -> ") {
        let (to, why) = to.split_once(" (").map_or((to, ""), |(t, w)| (t, w));
        spans.push(Span::raw(from.to_string()));
        spans.push(Span::styled(" → ", p.dim));
        spans.push(Span::styled(to.to_string(), p.ok));
        if !why.is_empty() {
            spans.push(Span::styled(format!("  ({why}"), p.dim));
        }
    } else {
        spans.push(Span::raw(msg.to_string()));
    }
    Line::from(spans)
}

// ---- Machine ----

fn render_machine(app: &App, f: &mut Frame, area: Rect) {
    let p = &app.palette;
    let block = boxed()
        .border_style(p.dim)
        .title(Span::styled(" This machine ", p.strong))
        .title(Span::styled("what atc check sees ", p.dim).into_right_aligned_line());
    let lines = machine_lines(app);
    let top = app.machine_scroll.min(lines.len().saturating_sub(1));
    f.render_widget(
        Paragraph::new(lines)
            .block(block)
            .scroll((u16::try_from(top).unwrap_or(u16::MAX), 0)),
        area,
    );
}

pub(crate) fn machine_lines(app: &App) -> Vec<Line<'static>> {
    let p = &app.palette;
    let item = |m: &str, style: Style, text: String| {
        Line::from(vec![
            Span::raw("  "),
            Span::styled(m.to_string(), style),
            Span::raw(" "),
            Span::raw(text),
        ])
    };
    let heading = |t: &str| {
        Line::from(Span::styled(
            t.to_string(),
            p.accent.add_modifier(Modifier::BOLD),
        ))
    };
    let loaded = &app.loaded;
    let mut lines = vec![heading("Config")];
    if let Some(e) = &loaded.error {
        lines.push(item(
            "✗",
            p.bad,
            format!("{e} (links go to the detected browser)"),
        ));
    } else if loaded.cfg.files.is_empty() {
        lines.push(item(
            "!",
            p.warn,
            format!(
                "no config at {}: every link goes to the detected browser",
                app.paths.config.display()
            ),
        ));
    }
    for file in &loaded.cfg.files {
        lines.push(item("✓", p.ok, format!("loaded {}", file.display())));
    }
    for w in &loaded.warnings {
        lines.push(item("!", p.warn, w.clone()));
    }
    if let Some(e) = &app.theme_error {
        lines.push(item("!", p.warn, format!("{e} (using the default colors)")));
    }
    let Some(m) = &app.machine else {
        return lines;
    };
    for problem in &m.problems {
        lines.push(item("✗", p.bad, problem.clone()));
    }
    lines.push(Line::raw(""));
    lines.push(heading("Targets"));
    let width = m.targets.iter().map(|(l, _)| l.len()).max().unwrap_or(0);
    for (label, result) in &m.targets {
        lines.push(match result {
            Ok(t) => item("✓", p.ok, format!("{label:<width$}  → {t}")),
            Err(e) => item(
                "!",
                p.warn,
                format!("{label:<width$}  {e} (its links fall back to the default)"),
            ),
        });
    }
    lines.push(Line::raw(""));
    lines.push(heading("Browsers"));
    machine_browsers(app, m, &mut lines);
    lines.push(Line::raw(""));
    lines.push(heading("Extension host"));
    if m.hosts.is_empty() {
        lines.push(item("·", p.dim, "no browser data folder found".into()));
    }
    for (b, path, ok) in &m.hosts {
        lines.push(if *ok {
            item("✓", p.ok, format!("{b}: registered ({})", path.display()))
        } else {
            item(
                "·",
                p.dim,
                format!("{b}: not registered (atc native-host install)"),
            )
        });
    }
    lines
}

fn machine_browsers(app: &App, m: &Machine, lines: &mut Vec<Line<'static>>) {
    let p = &app.palette;
    let mut missing = Vec::new();
    for (name, found) in &m.browsers {
        match found {
            Found::NotInstalled => missing.push(name.clone()),
            Found::Invalid(e) => lines.push(Line::from(vec![
                Span::styled("  ✗ ", p.bad),
                Span::raw(format!("{name}: {e}")),
            ])),
            Found::Installed {
                spec,
                exe,
                profiles,
            } => {
                lines.push(Line::from(vec![
                    Span::styled("  ✓ ", p.ok),
                    Span::styled(name.clone(), p.strong),
                    Span::styled(format!("  {}", exe.display()), p.dim),
                ]));
                match profiles {
                    Ok(list) if !list.is_empty() => {
                        for prof in list {
                            lines.push(Line::from(vec![
                                Span::raw("      "),
                                Span::styled(format!("{:<12} ", prof.dir), p.dim),
                                Span::raw(prof.name.clone()),
                            ]));
                        }
                    }
                    _ => lines.push(Line::from(Span::styled(
                        format!(
                            "      no profiles found in {}",
                            spec.user_data_dir.display()
                        ),
                        p.dim,
                    ))),
                }
            }
        }
    }
    if !missing.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("  · not installed: {}", missing.join(", ")),
            p.dim,
        )));
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}
