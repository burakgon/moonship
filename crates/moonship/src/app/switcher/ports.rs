//! One confirmation surface for a preview. No listener starts while browsing.
use super::super::icons::Icon;
use super::{Align, Card, Connection, Mark, Port, Rect, Style, Theme, card};
use crate::bridge::preview::Server;

pub(in crate::app) struct Local {
    pub route: Connection,
    pub anchor: u32,
    pub name: String,
}

pub(in crate::app) struct Menu {
    pub previous: usize,
    pub path: Option<String>,
    pub route: Connection,
    pub server: Server,
    pub secure: bool,
    pub port: Option<Port>,
    pub local: Option<Local>,
    pub feedback: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub(in crate::app) enum PortAction {
    Moonship,
    Browser,
    Copy,
    Stop,
}

impl Menu {
    fn items(&self) -> impl Iterator<Item = PortAction> {
        use PortAction::*;
        // A network transition must never move Stop under a selection.
        [
            self.local.as_ref().map(|_| Moonship),
            Some(Browser),
            Some(Copy),
            self.port.as_ref().map(|_| Stop),
        ]
        .into_iter()
        .flatten()
    }

    pub(super) fn actions(&self) -> Vec<u32> {
        self.items().map(|a| a as u32).collect()
    }
    pub fn action(&self, id: u32) -> Option<PortAction> {
        self.items().find(|a| *a as u32 == id)
    }

    pub(in crate::app) fn labels(&self, item: PortAction) -> (&'static str, String) {
        use PortAction::*;
        let destination = || {
            self.port.as_ref().map_or_else(
                || {
                    if self.route.remote() {
                        "Only on this computer".into()
                    } else {
                        self.server.url(self.secure)
                    }
                },
                |p| p.url(self.secure),
            )
        };
        match item {
            Moonship => (
                "Open in Moonship",
                self.local
                    .as_ref()
                    .map_or_else(String::new, |l| format!("Local  ·  {}", l.name)),
            ),
            Browser => ("Open in default browser", destination()),
            Copy => (
                if self.feedback == Some("URL copied") {
                    "URL copied"
                } else if self.route.remote() && self.port.is_none() {
                    "Forward and copy URL"
                } else {
                    "Copy URL"
                },
                destination(),
            ),
            Stop => (
                "Stop forwarding",
                "Disconnect open tabs from this port".into(),
            ),
        }
    }
}

pub(super) fn matches(rows: &[Port], query: &str) -> Vec<u32> {
    let query = super::super::search::fold(query);
    rows.iter()
        .enumerate()
        .filter_map(|(i, port)| {
            let haystack = super::super::search::fold(&format!(
                "{} {} {} {} local:{} remote:{} localhost:{}",
                port.route.name(),
                port.server.runtime,
                port.address(),
                port.server.endpoint(),
                port.local,
                port.server.port,
                port.server.port
            ));
            query
                .split_whitespace()
                .all(|term| haystack.contains(term))
                .then_some(i as u32)
        })
        .collect()
}

struct Row<'a> {
    title: &'a str,
    note: &'a str,
    danger: bool,
    icon: Icon,
}

impl Row<'_> {
    fn draw(&self, rect: Rect, chosen: bool, theme: &Theme, p: &mut card::Paint<'_, '_>) {
        let c = &theme.chrome;
        let tint = c.status[if self.danger { 4 } else { 1 }];
        if chosen {
            p.fill(rect, 9., card::tint(tint, 33));
        }
        let mut inner = p.inset(rect, 10., 0.);
        if inner.width >= p.px(238.) {
            let d = p.px(26.).min(rect.height);
            let icon = Rect {
                x: inner.x,
                y: rect.y + (rect.height - d) / 2,
                width: d,
                height: d,
            };
            p.fill(icon, 8., card::tint(tint, 24));
            p.icon(icon, self.icon, tint);
            inner.x += d + p.px(9.);
            inner.width -= d + p.px(9.);
        }
        let color = if self.danger { tint } else { c.label };
        if rect.height < p.px(39.) {
            p.text(inner, self.title, Style::Title, Align::Start, color);
            return;
        }
        let h = p.px(18.);
        let middle = rect.y + rect.height / 2;
        p.text(
            Rect {
                y: middle - h,
                height: h,
                ..inner
            },
            self.title,
            Style::Title,
            Align::Start,
            color,
        );
        p.text(
            Rect {
                y: middle,
                height: h,
                ..inner
            },
            self.note,
            Style::Note,
            Align::Start,
            c.secondary,
        );
    }
}

pub(super) fn draw_port(
    port: &Port,
    rect: Rect,
    chosen: bool,
    theme: &Theme,
    p: &mut card::Paint<'_, '_>,
) {
    Row {
        title: &format!(
            ":{}  ·  {}  ·  {}",
            port.server.port,
            port.route.name(),
            port.server.runtime
        ),
        note: &if port.route.stale() {
            format!("{}  ·  Offline", port.address())
        } else {
            port.address()
        },
        danger: false,
        icon: Icon::Server,
    }
    .draw(rect, chosen, theme, p);
}

impl Card {
    pub fn back_at(&self, x: f64, y: f64) -> bool {
        self.field.contains(x, y)
    }

    pub(super) fn detail_marks(
        &self,
        menu: &Menu,
        theme: &Theme,
        chosen: Option<u32>,
        marks: &mut Vec<Mark<'_>>,
    ) {
        let mut p = card::Paint {
            scale: self.scale,
            marks,
        };
        let c = &theme.chrome;
        let header = p.inset(
            self.field,
            if self.field.width < p.px(240.) {
                10.
            } else {
                15.
            },
            0.,
        );
        let scheme = if menu.secure { "HTTPS" } else { "HTTP" };
        let title = format!(
            "‹   {scheme} :{}  ·  {}",
            menu.server.port,
            menu.route.name()
        );
        let feedback = menu
            .feedback
            .filter(|s| *s != "URL copied")
            .or_else(|| menu.route.stale().then_some("Computer offline"));
        if let Some(label) = feedback {
            let h = header.height / 2;
            p.text(
                Rect {
                    height: h,
                    y: header.y + p.px(2.),
                    ..header
                },
                &title,
                Style::Title,
                Align::Start,
                c.label,
            );
            p.text(
                Rect {
                    height: h,
                    y: header.y + h - p.px(2.),
                    ..header
                },
                label,
                Style::Note,
                Align::Start,
                c.status[4],
            );
        } else {
            p.text(header, &title, Style::Heading, Align::Start, c.label);
        }
        let rule = self.px(0.5).max(1);
        p.fill(
            Rect {
                y: self.field.y + self.field.height - rule,
                height: rule,
                ..self.field
            },
            0.,
            c.rule,
        );
        for &(id, rect) in &self.rows {
            if let Some(action) = menu.action(id) {
                let (title, note) = menu.labels(action);
                Row {
                    title,
                    note: &note,
                    danger: action == PortAction::Stop,
                    icon: match action {
                        PortAction::Moonship => Icon::Browser,
                        PortAction::Browser => Icon::Detach,
                        PortAction::Copy => Icon::Copy,
                        PortAction::Stop => Icon::Power,
                    },
                }
                .draw(rect, chosen == Some(id), theme, &mut p);
            }
        }
        if self.footer > 0 {
            let footer = Rect {
                y: self.card.y + self.card.height - self.footer,
                height: self.footer,
                ..self.field
            };
            p.fill(
                Rect {
                    height: rule,
                    ..footer
                },
                0.,
                c.rule,
            );
            let hint = if footer.width >= p.px(298.) {
                "↑↓  Select      ↩  Choose      Esc  Back"
            } else {
                "↑↓      ↩      Esc  Back"
            };
            p.text(footer, hint, Style::Note, Align::Center, c.secondary);
        }
    }
}
