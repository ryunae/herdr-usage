//! Interactive view: one row per agent, details on Enter.
//! Keys: Up/Down or k/j move, Enter/Right/d details, Left/Esc/Backspace back, r refresh, q quit.
//! Works in narrow windows (columns drop out), with NO_COLOR (reverse video only) and in
//! non-UTF-8 terminals (ASCII bar).

use crate::model::Report;
use crate::{cache, providers, render, util};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use ratatui::{DefaultTerminal, Frame};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const MIN_W: u16 = 24;
const MIN_H: u16 = 5;

struct App {
    reports: Vec<Report>,
    sel: usize,
    detail: bool,
    loading: Option<Receiver<Vec<Report>>>,
    updated: Option<i64>,
    color: bool,
    glyphs: (char, char),
}

fn utf8_locale() -> bool {
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()))
        .is_some_and(|s| s.to_uppercase().replace('-', "").contains("UTF8"))
}

impl App {
    fn refresh(&mut self, force: bool) {
        if self.loading.is_some() {
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(cache::collect(&providers::all(), force));
        });
        self.loading = Some(rx);
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.loading
            && let Ok(r) = rx.try_recv()
        {
            self.reports = r;
            self.updated = Some(util::now());
            self.loading = None;
            self.sel = self.sel.min(self.reports.len().saturating_sub(1));
        }
    }

    fn row_style(&self, r: &Report, selected: bool) -> Style {
        if selected {
            return Style::default().add_modifier(Modifier::REVERSED);
        }
        match (self.color, r.primary()) {
            (true, Some(w)) => Style::default().fg(if w.percent < 50.0 {
                Color::Green
            } else if w.percent < 80.0 {
                Color::Yellow
            } else {
                Color::Red
            }),
            (true, None) => Style::default().add_modifier(Modifier::DIM),
            _ => Style::default(),
        }
    }

    fn draw(&self, f: &mut Frame) {
        let area = f.area();
        if area.width < MIN_W || area.height < MIN_H {
            f.render_widget(Paragraph::new("Window too small"), area);
            return;
        }
        let [head, body, foot] = Layout::vertical([Constraint::Length(2), Constraint::Min(1), Constraint::Length(1)]).areas(area);
        let w = area.width as usize - 1;
        let state = match (&self.loading, self.updated) {
            (Some(_), _) => "loading...".to_string(),
            (None, Some(t)) => format!("updated {}", render::when(Some(t)).rsplit(' ').next().unwrap_or("")),
            _ => String::new(),
        };
        let title = "Agent usage";
        let pad = w.saturating_sub(title.len() + state.len());
        f.render_widget(
            Paragraph::new(Line::from(format!("{title}{}{state}", " ".repeat(pad))).style(Style::default().add_modifier(Modifier::BOLD))),
            head,
        );

        let now = util::now();
        let (lines, footer): (Vec<Line>, &str) = if self.detail && !self.reports.is_empty() {
            let d = render::detail(&self.reports[self.sel], now);
            (d.into_iter().map(Line::from).collect(), "Esc back  r refresh  q quit")
        } else if self.reports.is_empty() {
            (
                vec![Line::from(if self.loading.is_some() {
                    "Loading..."
                } else {
                    "No supported agent CLI found."
                })],
                "r refresh  q quit",
            )
        } else {
            let height = body.height as usize;
            let top = (self.sel + 1).saturating_sub(height);
            let lines = self
                .reports
                .iter()
                .enumerate()
                .skip(top)
                .take(height)
                .map(|(i, r)| {
                    let text = format!("{:<w$}", render::row(r, w, now, self.glyphs));
                    Line::styled(text, self.row_style(r, i == self.sel))
                })
                .collect();
            (lines, "↑↓ move  Enter details  r refresh  q quit")
        };
        f.render_widget(Paragraph::new(lines), body);
        let footer = if footer.chars().count() < w { footer } else { "r q" };
        f.render_widget(Paragraph::new(footer).style(Style::default().add_modifier(Modifier::DIM)), foot);
    }

    /// Returns false to quit.
    fn key(&mut self, code: KeyCode, mods: KeyModifiers) -> bool {
        let n = self.reports.len();
        match code {
            KeyCode::Char('q') | KeyCode::Char('Q') => return false,
            KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => return false,
            KeyCode::Esc if !self.detail => return false,
            KeyCode::Char('r') | KeyCode::Char('R') => self.refresh(true),
            KeyCode::Up | KeyCode::Char('k') if n > 0 => self.sel = (self.sel + n - 1) % n,
            KeyCode::Down | KeyCode::Char('j') if n > 0 => self.sel = (self.sel + 1) % n,
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('d') if n > 0 => self.detail = true,
            KeyCode::Esc | KeyCode::Left | KeyCode::Backspace => self.detail = false,
            _ => {}
        }
        true
    }
}

fn event_loop(term: &mut DefaultTerminal, app: &mut App) -> std::io::Result<()> {
    loop {
        app.poll();
        term.draw(|f| app.draw(f))?;
        if event::poll(Duration::from_millis(200))?
            && let Event::Key(k) = event::read()?
            && k.kind == KeyEventKind::Press
            && !app.key(k.code, k.modifiers)
        {
            return Ok(());
        }
    }
}

pub fn run() -> std::io::Result<()> {
    let mut app = App {
        reports: vec![],
        sel: 0,
        detail: false,
        loading: None,
        updated: None,
        color: std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty()),
        glyphs: if utf8_locale() { ('█', '░') } else { ('#', '-') },
    };
    app.refresh(false);
    let mut term = ratatui::try_init()?;
    let res = event_loop(&mut term, &mut app);
    ratatui::restore();
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Source, Status, WEEK, Window};
    use ratatui::{Terminal, backend::TestBackend};

    fn app(reports: Vec<Report>) -> App {
        App {
            reports,
            sel: 0,
            detail: false,
            loading: None,
            updated: Some(0),
            color: false,
            glyphs: ('#', '-'),
        }
    }

    fn screen(app: &App, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| app.draw(f)).unwrap();
        let buf = t.backend().buffer().clone();
        (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn sample() -> Vec<Report> {
        vec![
            Report::ok(
                "codex",
                "Codex",
                None,
                vec![Window::new("Week", 15.0, Some(util::now() + 86_400), Some(WEEK))],
                Source::Api,
            ),
            Report::new("cline", "Cline", Status::NoInfo).note("No plan limits."),
        ]
    }

    #[test]
    fn draws_rows_and_details_and_handles_keys() {
        let mut a = app(sample());
        let s = screen(&a, 60, 8);
        assert!(s.contains("Agent usage") && s.contains("Codex") && s.contains("No limit info"));
        assert!(a.key(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(a.sel, 1);
        a.key(KeyCode::Enter, KeyModifiers::NONE);
        assert!(screen(&a, 60, 8).contains("Note:    No plan limits."));
        a.key(KeyCode::Esc, KeyModifiers::NONE);
        assert!(!a.detail);
        assert!(!a.key(KeyCode::Char('q'), KeyModifiers::NONE));
    }

    #[test]
    fn tiny_and_narrow_windows() {
        let a = app(sample());
        assert!(screen(&a, 20, 4).contains("Window too small"));
        let s = screen(&a, 26, 6);
        assert!(s.contains("Codex") && s.contains("15%"));
    }
}
