//! A short-lived index of the sidebar data already in this window.
//! Freeze the order and the connection identity until the card closes.
//! Partial queries only filter this snapshot. No requests go to a Core.

use super::{Align, Rect, Style, Theme, card, score};
use crate::app::{connection::Connection, icons::Icon, sidebar::Bar};

pub struct Terminal {
    pub route: Connection,
    pub id: u32,
    title: String,
    folder: String,
    app: String,
    index: Index,
    status: String,
    status_label: &'static str,
    icon: Icon,
    unread: bool,
}

struct Index {
    title: String,
    folder: String,
    path: String,
    agent: String,
    context: String,
}

impl Index {
    fn new(title: &str, folder: &str, path: &str, agent: &str, context: &str) -> Self {
        Self {
            title: fold(title),
            folder: fold(folder),
            path: fold(path),
            agent: fold(agent),
            context: fold(context),
        }
    }

    fn score(&self, word: &str) -> Option<usize> {
        // Searching for "dev" should not match every checkout in ~/Developer.
        // A slash explicitly asks to look further up the path.
        let main = if word.contains('/') {
            self.path
                .contains(word)
                .then_some(4)
                .or_else(|| self.title.contains(word).then_some(2))
        } else {
            score(word, &self.title, &self.folder, &self.agent)
        };
        if self.context.contains(word) {
            Some(main.unwrap_or(4).min(4))
        } else {
            main
        }
    }
}

fn fold(value: &str) -> String {
    if value.is_ascii() {
        return value.to_ascii_lowercase();
    }
    value
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| {
            Some(match c {
                '\u{300}'..='\u{36f}' => return None,
                'ç' => 'c',
                'ğ' => 'g',
                'ı' => 'i',
                'ş' => 's',
                'ä' | 'á' | 'â' | 'à' | 'ã' | 'å' => 'a',
                'é' | 'ë' | 'ê' | 'è' => 'e',
                'í' | 'ï' | 'î' | 'ì' => 'i',
                'ñ' => 'n',
                'ö' | 'ó' | 'ô' | 'ò' | 'õ' => 'o',
                'ü' | 'ú' | 'û' | 'ù' => 'u',
                other => other,
            })
        })
        .collect()
}

fn computer(route: &Connection) -> &str {
    if route.remote() {
        route.name()
    } else if cfg!(target_os = "macos") {
        "This Mac"
    } else {
        "This computer"
    }
}

fn status_words(status: &str) -> (&'static str, &'static str) {
    match status {
        "working" => ("Working", "working running çalışıyor"),
        "blocked" => (
            "Waiting for you",
            "blocked waiting attention yanıtını bekliyor",
        ),
        "error" => ("Error", "error failed attention hata başarısız"),
        "done" => ("Done", "done finished completed bitti tamamlandı"),
        "idle" => ("Idle", "idle boşta"),
        "exited" => ("Exited", "exited stopped sonlandı durdu"),
        _ => ("", ""),
    }
}

impl Terminal {
    pub fn new(route: &Connection, bar: &Bar, id: u32) -> Self {
        let facts = bar.terminal_facts(id);
        let mut context = format!("{} {} #{id}", route.name(), computer(route));
        let mut status = "";
        let mut kind = "";
        let mut app = "";
        let mut icon = Icon::Prompt;
        let unread = bar.needs(id);
        if bar.browsers.anchor(id).is_some() {
            icon = Icon::Browser;
            app = "Browser";
            context += " chromium web tarayıcı";
        } else if let Some(facts) = facts {
            status = if facts.exited.is_some() {
                "exited"
            } else {
                &facts.status
            };
            app = &facts.app;
            if !status.is_empty() && status != "exited" {
                icon = Icon::Agent;
            }
            if status == "blocked" {
                kind = &facts.kind;
            }
            for value in [&facts.program, &facts.message, kind] {
                context.push(' ');
                context.push_str(value);
            }
            context.push(' ');
            context.push_str(status_words(status).1);
            context += match kind {
                "question" => " reply soru",
                "permission" => " izin approval onay",
                "auth" => " sign in giriş",
                _ => "",
            };
        }
        if unread {
            context += " unread okunmamış";
        }
        if bar.pinned(id) {
            context += " pinned sabitlenmiş";
        }
        let title = bar.name(id).into_owned();
        let folder = bar.folder_label(id);
        let path = bar.works_in(id).unwrap_or_default();
        let index = Index::new(&title, &folder, path, app, &context);
        Self {
            route: route.clone(),
            id,
            title,
            folder,
            app: app.to_owned(),
            index,
            status: status.to_owned(),
            status_label: match kind {
                "question" => "Needs a reply",
                "permission" => "Needs approval",
                "auth" => "Sign in required",
                _ => status_words(status).0,
            },
            icon,
            unread,
        }
    }

    pub fn label(&self, active: &Connection) -> String {
        if self.route.same(active) {
            self.id.to_string()
        } else {
            format!("{}.{}", self.route.name(), self.id)
        }
    }

    pub fn rank(items: &[Self], query: &str) -> Vec<u32> {
        let normalized = fold(query);
        let mut required = None;
        let mut words = Vec::new();
        for word in normalized.split_whitespace() {
            if let Some(number) = word
                .strip_prefix('#')
                .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
            {
                let Ok(id) = number.parse::<u32>() else {
                    return Vec::new();
                };
                if number != id.to_string() || required.is_some_and(|other| other != id) {
                    return Vec::new();
                }
                required = Some(id);
            } else {
                words.push(word);
            }
        }
        if words.is_empty() && required.is_none() {
            return (0..items.len() as u32).collect();
        }
        let mut found: Vec<_> = items
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                if required.is_some_and(|id| id != entry.id) {
                    return None;
                }
                let total: usize = words
                    .iter()
                    .map(|word| entry.index.score(word))
                    .sum::<Option<_>>()?;
                Some((i as u32, total))
            })
            .collect();
        found.sort_by_key(|&(_, value)| value);
        found.into_iter().map(|(i, _)| i).collect()
    }

    pub fn draw(
        &self,
        rect: Rect,
        chosen: bool,
        available: bool,
        theme: &Theme,
        p: &mut card::Paint<'_, '_>,
    ) {
        let c = &theme.chrome;
        if chosen {
            p.fill(
                rect,
                9.,
                card::tint(c.status[1], if available { 33 } else { 17 }),
            );
        }
        let tint = if available {
            theme.status_label(&self.status)
        } else {
            c.secondary
        };
        let inset = p.inset(rect, 10., 0.);
        let mut x = inset.x;
        let end = x + inset.width;
        // A narrow card still has to name the computer and explain the
        // action. Let the text use the icon's column on small windows.
        if inset.width >= p.px(250.) {
            let d = p.px(28.);
            let icon = Rect {
                x,
                y: rect.y + (rect.height - d) / 2,
                width: d,
                height: d,
            };
            p.fill(
                icon,
                8.,
                card::tint(tint, if self.unread { 44 } else { 24 }),
            );
            p.icon(icon, self.icon, tint);
            x += d + p.px(9.);
        }
        let middle = rect.y + rect.height / 2;
        let title = Rect {
            x,
            y: middle - p.px(18.),
            height: p.px(18.),
            width: (end - x).max(0),
        };
        let status = if available {
            self.status_label
        } else {
            "Unavailable"
        };
        let show_status = !status.is_empty() && title.width >= p.px(200.);
        let flag = p.px(match status {
            "Needs a reply" | "Unavailable" => 88.,
            "Needs approval" | "Sign in required" => 101.,
            _ => 64.,
        });
        let room = if show_status {
            title.width - flag - p.px(6.)
        } else {
            title.width
        };
        p.text(
            Rect {
                width: room,
                ..title
            },
            &self.title,
            Style::Title,
            Align::Start,
            if available { c.label } else { c.secondary },
        );
        if show_status {
            p.text(
                Rect {
                    x: end - flag,
                    width: flag,
                    ..title
                },
                status,
                Style::Note,
                Align::End,
                tint,
            );
        }
        let mut parts = vec![computer(&self.route).to_owned(), format!("#{}", self.id)];
        if !show_status && !available {
            parts.insert(0, "Unavailable".to_owned());
        } else if !show_status && !status.is_empty() {
            parts.push(status.into());
        }
        if !self.app.is_empty() && self.app != self.title {
            parts.push(match self.app.as_str() {
                "codex" => "Codex".into(),
                "claude" => "Claude".into(),
                _ => self.app.clone(),
            });
        }
        if !self.folder.is_empty() {
            parts.push(self.folder.clone());
        }
        p.text(
            Rect {
                y: middle,
                height: p.px(17.),
                ..title
            },
            &parts.join("  ·  "),
            Style::Note,
            Align::Start,
            c.secondary,
        );
    }
}
