//! Only the release text scrolls. Its actions and the restart policy
//! stay visible. Measure paragraphs at layout time, never on each frame.
use super::*;
use crate::app::{
    card::{self, Paint, tint},
    multiline,
    releases::{self, Entry, Notes},
};
use desktop::font::Font;
use std::fmt::Write as _;

#[derive(Clone, Copy)]
enum Kind {
    Version(Version),
    Heading,
    Bullet,
    Text,
    Hint,
    Error,
    Rule,
}

struct Row {
    rect: Rect,
    kind: Kind,
    text: String,
}

pub(super) struct Layout {
    pub(super) size: (usize, usize),
    pub(super) scale: f64,
    card: Rect,
    head: Rect,
    body: Rect,
    footer: Rect,
    buttons: Vec<(Action, Rect)>,
    short: bool,
    reminder: Vec<String>,
    rows: Vec<Row>,
    height: i32,
}

impl Page {
    fn title(&self) -> String {
        match self.stage {
            None => "What’s New",
            Some(Stage::Checking) => "Checking for updates…",
            Some(Stage::Available(_)) => "Update available",
            Some(Stage::Fetching(_)) => "Downloading update…",
            Some(Stage::Ready(_)) => "Ready to install",
            Some(Stage::Installing(_)) => "Installing update…",
            Some(Stage::Installed(_)) => "Update installed",
            Some(Stage::Replaced(v)) => return format!("Installed · {v}"),
            Some(Stage::Manual) => "Update by hand",
            Some(Stage::Failed(_)) => "Couldn’t update",
            Some(Stage::Quiet | Stage::Newest) => "You’re up to date",
        }.into()
    }

    fn reminder(&self) -> Option<&'static str> {
        match self.stage {
            Some(Stage::Installed(_)) => Some("Reopen Moonship to finish the update."),
            Some(Stage::Replaced(_)) if self.blocked => {
                Some("Save edits and finish drafts to restart.")
            }
            Some(Stage::Replaced(_)) => Some("Save your work, including browser tabs, before restarting."),
            Some(Stage::Ready(_)) if self.blocked => {
                Some("Installs on quit. Save edits and finish drafts first.")
            }
            Some(Stage::Available(_)) if self.blocked => {
                Some("Save edits and finish drafts to install now.")
            }
            Some(Stage::Ready(_)) => Some("Installs on quit. Save open work before restarting."),
            Some(Stage::Available(_)) => {
                Some("Save your work. Moonship will download and restart.")
            }
            Some(Stage::Installing(_)) => Some("Your terminal programs will keep running."),
            _ => None,
        }
    }

    fn label(&self, action: Action, compact: bool) -> &'static str {
        match action {
            Action::GitHub => "GitHub ↗",
            Action::Close => "Close",
            Action::Check if matches!(self.stage, Some(Stage::Failed(_))) => "Try again",
            Action::Check if compact => "Check now",
            Action::Check => "Check for updates",
            Action::Retry if compact => "Retry",
            Action::Retry => "Retry notes",
            Action::Install(_) if compact => "Install",
            Action::Install(_) => "Install now",
            Action::Restart(_) => "Restart",
        }
    }
}

impl Layout {
    pub(super) fn new(page: &Page, size: (usize, usize), scale: f64) -> Self {
        let px = |n: f64| (n * scale).round() as i32;
        let width = (size.0 as i32 - px(20.)).clamp(0, px(636.));
        let height = (size.1 as i32 - px(24.)).clamp(0, px(648.));
        let card = Rect {
            x: (size.0 as i32 - width) / 2,
            y: (size.1 as i32 - height) / 2,
            width,
            height,
        };
        let compact = width < px(430.);
        let pad = px(if compact { 14. } else { 24. });
        let column = Rect {
            x: card.x + pad,
            width: (width - 2 * pad).max(0),
            ..card
        };
        let head = Rect {
            height: px(if compact { 66. } else { 60. }).min(height / 3),
            ..column
        };
        let actions = page.actions();
        let short = column.width < px(if actions.len() > 3 { 394. } else { 330. });
        let stack = column.width < px(if actions.len() > 3 { 300. } else { 225. });
        let mut reminder = Vec::new();
        if let Some(note) = page.reminder() {
            let room = (column.width as f64 / scale - 3.).max(12.);
            for range in multiline::display_lines(note, room).into_iter().take(2) {
                reminder.push(note[range].trim().to_owned());
            }
        }
        let message = match reminder.len() {
            0 => 0,
            1 => px(30.),
            _ => px(42.),
        };
        let h = (px(if stack { 92. } else { 58. }) + message).min(height * 2 / 5);
        let footer = Rect {
            y: card.y + card.height - h,
            height: h,
            ..column
        };
        let body = Rect {
            y: head.y + head.height + px(6.),
            height: (footer.y - head.y - head.height - px(12.)).max(0),
            ..column
        };
        // Keep GitHub and Retry on the leading edge. Close and the
        // primary action stay together, moving to a second line if needed.
        let gap = px(if short { 4. } else { 8. });
        let rows = if stack { 2 } else { 1 };
        let room = (h - message).max(0);
        let bh = px(30.).min((room - gap * (rows - 1)).max(0) / rows);
        let by = footer.y + message.min(h) + (room - bh * rows - gap * (rows - 1)).max(0) / 2;
        let width = |a: &Action| {
            let (full, small) = match a {
                Action::GitHub => (78., 78.),
                Action::Close => (76., 54.),
                Action::Retry => (94., 51.),
                Action::Check => (142., 84.),
                Action::Install(_) => (100., 60.),
                Action::Restart(_) => (88., 60.),
            };
            let desired = px(if short { small } else { full });
            if stack {
                ((column.width - gap) / 2).max(0).min(desired)
            } else {
                desired
            }
        };
        let mut buttons = Vec::with_capacity(actions.len());
        let leading = actions.partition_point(|a| matches!(a, Action::GitHub | Action::Retry));
        let groups = [&actions[..leading], &actions[leading..]];
        for (i, group) in groups.into_iter().enumerate() {
            let used = group.iter().map(width).sum::<i32>() + gap * (group.len() as i32 - 1);
            let mut x = column.x
                + if i == 0 {
                    0
                } else {
                    (column.width - used).max(0)
                };
            let y = by + if stack && i == 1 { bh + gap } else { 0 };
            for &a in group {
                let w = width(&a);
                buttons.push((
                    a,
                    Rect {
                        x,
                        y,
                        width: w,
                        height: bh,
                    },
                ));
                x += w + gap;
            }
        }
        let mut out = Self {
            size,
            scale,
            card,
            head,
            body,
            footer,
            buttons,
            short,
            reminder,
            rows: Vec::new(),
            height: 0,
        };
        out.populate(page);
        out
    }

    fn px(&self, n: f64) -> i32 {
        (n * self.scale).round() as i32
    }

    fn add(&mut self, kind: Kind, text: &str, line: f64, indent: f64) {
        let start = self.px(indent);
        let rect = Rect {
            x: self.body.x + start,
            y: self.height,
            width: (self.body.width - start - self.px(3.)).max(0),
            height: self.px(line),
        };
        self.height += rect.height;
        self.rows.push(Row {
            rect,
            kind,
            text: text.to_owned(),
        });
    }

    fn paragraph(&mut self, kind: Kind, text: &str, font: Option<&Font>) {
        let bullet = matches!(kind, Kind::Bullet);
        let indent = if bullet { 16. } else { 0. };
        let room = (self.body.width as f64 / self.scale - indent - 6.).max(18.);
        let width = |s: &str| {
            font.and_then(|f| f.line(s))
                .map_or_else(|| multiline::width(s) * 1.16, |l| l.bounds().0)
        };
        let ranges = multiline::lines_in(text, room, font, width);
        for (i, range) in ranges.into_iter().enumerate() {
            let style = if i > 0 && bullet { Kind::Text } else { kind };
            self.add(style, text[range].trim_end(), 21., indent);
        }
        self.height += self.px(8.);
    }

    fn release(&mut self, n: &Notes, body: Option<&Font>, heading: Option<&Font>) {
        if !self.rows.is_empty() {
            self.height += self.px(12.);
            self.add(Kind::Rule, "", 1., 0.);
            self.height += self.px(14.);
        }
        let mut label = format!("Moonship {}", n.version);
        if !n.date.is_empty() {
            let _ = write!(label, "    ·    {}", n.date);
        }
        self.add(Kind::Version(n.version), &label, 25., 0.);
        for entry in &n.entries {
            match entry {
                Entry::Heading(s) => {
                    self.height += self.px(9.);
                    self.paragraph(Kind::Heading, s, heading);
                }
                Entry::Change(s) => self.paragraph(Kind::Bullet, s, body),
            }
        }
    }

    fn populate(&mut self, page: &Page) {
        let font = |style: Style| {
            let (size, weight) = style.font();
            Font::system(size, weight).ok()
        };
        let body = font(Style::Body);
        let heading = font(Style::Strong);
        self.height = self.px(8.);
        match &page.preview {
            Some(Preview::Loading) => {
                self.paragraph(Kind::Hint, "Loading release notes…", body.as_ref())
            }
            Some(Preview::Unavailable(reason)) => {
                self.paragraph(Kind::Error, reason, body.as_ref())
            }
            Some(Preview::Ready(n)) => self.release(n, body.as_ref(), heading.as_ref()),
            None => {
                if matches!(page.stage, Some(Stage::Manual)) {
                    self.paragraph(Kind::Hint, "This copy updates manually. Open GitHub to download a signed desktop release.", body.as_ref());
                }
                if let Some(Stage::Failed(reason)) = &page.stage {
                    let why: String = reason
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(280)
                        .collect();
                    self.paragraph(Kind::Error, &why, body.as_ref());
                }
                for n in releases::history() {
                    self.release(&n, body.as_ref(), heading.as_ref());
                }
            }
        }
        self.height += self.px(4.);
    }

    pub(super) fn at(&self, x: f64, y: f64) -> Option<Action> {
        self.buttons
            .iter()
            .find(|(_, r)| r.contains(x, y))
            .map(|(a, _)| *a)
    }

    pub(super) fn page(&self) -> f64 {
        (self.body.height as f64 / self.scale - 42.).max(21.)
    }
    pub(super) fn limit(&self) -> f64 {
        f64::from((self.height - self.body.height).max(0))
    }

    pub(super) fn track(&self) -> Rect {
        let width = self.px(13.);
        Rect {
            x: self.card.x + self.card.width - width,
            width,
            ..self.body
        }
    }

    pub(super) fn thumb(&self, offset: f64) -> Rect {
        let track = self.track();
        let h = f64::from(track.height);
        let height = ((h * h / f64::from(self.height.max(1))).round() as i32)
            .clamp(self.px(25.).min(track.height), track.height);
        let y = track.y
            + ((track.height - height) as f64 * offset / self.limit().max(1.)).round() as i32;
        Rect { y, height, ..track }
    }

    fn visible(&self, offset: f64) -> impl Iterator<Item = (&Row, Rect)> {
        let top = offset.round() as i32;
        self.rows.iter().filter_map(move |row| {
            let y = row.rect.y - top;
            (y >= 0 && y + row.rect.height <= self.body.height).then_some((
                row,
                Rect {
                    y: y + self.body.y,
                    ..row.rect
                },
            ))
        })
    }
}

impl Panel {
    pub(in crate::app::window) fn describe(&self, out: &mut String) {
        let l = &self.layout;
        let state = self
            .page
            .stage
            .as_ref()
            .and_then(Stage::shown)
            .map_or("installed", |s| s.0);
        let _ = writeln!(out, "notes {state} {} {}", l.card, self.selected.name());
        let _ = writeln!(
            out,
            "notes body {} {} {}",
            l.body,
            self.offset.round(),
            l.limit()
        );
        if l.limit() > 0. {
            let _ = writeln!(out, "notes thumb {}", l.thumb(self.offset));
        }
        for (action, r) in &l.buttons {
            let _ = writeln!(out, "notes {} {r}", action.name());
        }
        for (row, r) in l.visible(self.offset) {
            if let Kind::Version(v) = row.kind {
                let _ = writeln!(out, "release {v} {r}");
            }
        }
    }

    pub(in crate::app::window) fn draw(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let l = &self.layout;
        let c = &theme.chrome;
        let accent = theme.status_label("working");
        let window = Rect {
            x: 0,
            y: 0,
            width: l.size.0 as i32,
            height: l.size.1 as i32,
        };
        marks.push(card::filled(window, 0., l.scale, [0, 0, 0, 96]));
        card::frame(l.card, l.scale, theme, marks);
        let mut p = Paint {
            scale: l.scale,
            marks,
        };
        let compact = l.card.width < p.px(430.);
        let current = Version::current();
        let version = match self.page.target() {
            Some(v) if !matches!(self.page.stage, Some(Stage::Replaced(_))) => format!("{current}  →  {v}"),
            _ => format!("Running  ·  {current}"),
        };
        let (head, detail, align) = if compact {
            let y = l.head.height * 3 / 5;
            (
                Rect {
                    y: l.head.y + p.px(3.),
                    height: y,
                    ..l.head
                },
                Rect {
                    y: l.head.y + y - p.px(4.),
                    height: l.head.height - y,
                    ..l.head
                },
                Align::Start,
            )
        } else {
            let w = l.head.width / 2;
            (
                Rect { width: w, ..l.head },
                Rect {
                    x: l.head.x + w,
                    width: w,
                    ..l.head
                },
                Align::End,
            )
        };
        p.text(
            head,
            &self.page.title(),
            Style::Dialog,
            Align::Start,
            c.label,
        );
        p.text(detail, &version, Style::Entry, align, c.secondary);
        let rule = p.px(0.5).max(1);
        for y in [l.head.y + l.head.height, l.footer.y] {
            p.fill(
                Rect {
                    y,
                    height: rule,
                    ..l.card
                },
                0.,
                c.rule,
            );
        }
        for (row, r) in l.visible(self.offset) {
            let (style, ink) = match row.kind {
                Kind::Version(_) => (Style::Title, accent),
                Kind::Heading => (Style::Strong, c.label),
                Kind::Rule => {
                    p.fill(Rect { height: rule, ..r }, 0., c.rule);
                    continue;
                }
                Kind::Bullet => {
                    let d = p.px(4.);
                    p.fill(
                        Rect {
                            x: r.x - p.px(14.),
                            y: r.y + (r.height - d) / 2,
                            width: d,
                            height: d,
                        },
                        2.,
                        tint(c.secondary, 190),
                    );
                    (Style::Body, c.label)
                }
                Kind::Text => (Style::Body, c.label),
                Kind::Hint => (Style::Body, c.secondary),
                Kind::Error => (Style::Body, theme.status_label("error")),
            };
            p.text(r, &row.text, style, Align::Start, ink);
        }
        if l.limit() > 0. {
            let rect = p.inset(l.thumb(self.offset), 4., 0.);
            p.fill(
                rect,
                3.,
                tint(c.secondary, if self.drag.is_some() { 210 } else { 105 }),
            );
        }
        for (i, note) in l.reminder.iter().enumerate() {
            let line = p.px(if l.reminder.len() > 1 { 17. } else { 25. });
            let rect = Rect {
                y: l.footer.y + p.px(5.) + i as i32 * line,
                height: line,
                ..l.footer
            };
            p.text(
                rect,
                note,
                Style::Note,
                Align::Start,
                if self.page.blocked {
                    theme.status_label("error")
                } else {
                    c.secondary
                },
            );
        }
        for &(action, r) in &l.buttons {
            let hovered = self.hover == Some(action);
            let focus = self.keyboard && self.selected == action;
            if focus {
                let outer = p.inset(r, -2., -2.);
                p.fill(outer, 8., tint(accent, 255));
            }
            let primary = matches!(action, Action::Install(_) | Action::Restart(_) | Action::Check);
            let ink = if primary {
                p.fill(r, 7., tint(theme.accent(), 255));
                if hovered {
                    p.fill(r, 7., tint(c.label, 32));
                }
                c.card
            } else {
                if focus {
                    p.fill(r, 7., tint(c.card, 255));
                }
                if hovered || action == Action::Close {
                    p.fill(r, 7., if hovered { c.edge } else { c.rule });
                }
                if action == Action::Close {
                    c.label
                } else {
                    accent
                }
            };
            if self.pressed == Some(action) && hovered {
                p.fill(r, 7., tint(c.label, 50));
            }
            p.text(
                r,
                self.page.label(action, l.short),
                Style::Entry,
                Align::Center,
                ink,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_never_cover_the_notes_or_one_another_even_on_retry() {
        let v = Version::parse("90.1.7").unwrap();
        for (width, height) in [
            (1280, 800),
            (820, 620),
            (389, 470),
            (320, 480),
            (288, 310),
            (660, 305),
        ] {
            for scale in [1., 1.5, 2.] {
                let size = (
                    (width as f64 * scale) as usize,
                    (height as f64 * scale) as usize,
                );
                for blocked in [true, false] {
                    let page = Page {
                        stage: Some(Stage::Ready(v)),
                        preview: Some(Preview::Unavailable("Connection lost.")),
                        blocked,
                        can_check: true,
                    };
                    let panel = Panel::new(page, size, scale);
                    let l = &panel.layout;
                    assert!(l.body.height >= l.px(65.));
                    assert!(l.buttons.iter().any(|(a, _)| *a == Action::Retry));
                    assert_eq!(
                        l.buttons.iter().any(|(a, _)| *a == Action::Install(v)),
                        !blocked
                    );
                    for (i, &(a, r)) in l.buttons.iter().enumerate() {
                        assert!(r.x >= l.footer.x && r.x + r.width <= l.footer.x + l.footer.width);
                        assert!(
                            r.y >= l.footer.y && r.y + r.height <= l.footer.y + l.footer.height
                        );
                        assert_eq!(
                            l.at(f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2)),
                            Some(a)
                        );
                        for (_, s) in &l.buttons[..i] {
                            assert!(
                                r.x >= s.x + s.width
                                    || s.x >= r.x + r.width
                                    || r.y >= s.y + s.height
                                    || s.y >= r.y + r.height
                            );
                        }
                    }
                }
            }
        }
    }
}
