//! A short-lived index of the sidebar data already in this window.
//! Freeze the order and the connection identity until the card closes.
//! Partial queries only filter this snapshot. No requests go to a Core.

use super::{Align, Rect, Style, Theme, actions, aliases, card, priority, score};
use crate::app::{connection::Connection, icons::Icon, menus::Command, search::fold, sidebar::Bar};
use crate::app::{projects::Workspace, sidebar::documents::Document};

pub enum Destination {
    Terminal(u32),
    Workspace(String),
    Document { terminal: u32, key: u64 },
    /// A command of the menus, for those who look for it here.
    Command(Command),
}

pub struct Jump {
    pub route: Connection,
    pub destination: Destination,
    title: String,
    folder: String,
    app: String,
    index: Index,
    status: String,
    status_label: &'static str,
    icon: Icon,
    unread: bool,
    resume: Option<[String; 3]>,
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
        "blocked" => ("Waiting for you", "blocked waiting attention yanıtını bekliyor"),
        "error" => ("Error", "error failed attention hata başarısız"),
        "done" => ("Done", "done finished completed bitti tamamlandı"),
        "idle" => ("Idle", "idle boşta"),
        "exited" => ("Exited", "exited stopped sonlandı durdu"),
        _ => ("", ""),
    }
}

impl Jump {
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
                facts.attention_status()
            };
            app = &facts.app;
            if !status.is_empty() && status != "exited" {
                icon = Icon::Agent;
            }
            if status == "blocked" {
                kind = facts.attention_kind();
            }
            for value in [&facts.program, &facts.message, kind, facts.status.as_str()] {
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
        if let Some(question) = bar.chat_question(id) {
            context.push(' ');
            context.push_str(question);
        }
        if bar.pinned(id) {
            context += " pinned sabitlenmiş";
        }
        if let Some(ws) = bar.projects.workspace(id) {
            for value in [&ws.project, &ws.name, &ws.branch, &ws.issue] {
                context.push(' ');
                context.push_str(value);
            }
        }
        let mut title = bar.name(id).into_owned();
        let mut folder = bar.folder_label(id);
        let path = bar.works_in(id).unwrap_or_default();
        let index = Index::new(&title, &folder, path, app, &context);
        if let Some(ws) = bar.projects.workspace(id) {
            let generic = facts.is_some_and(|f| {
                f.name.is_empty() && !f.conversation && app.is_empty() && (title == f.program || f.title.is_empty())
            });
            if generic {
                let program = title;
                title = if ws.name != ws.branch { ws.title() } else { ws.project.clone() };
                if folder == title || folder == ws.project {
                    folder.clear()
                }
                if !program.is_empty() {
                    if !folder.is_empty() {
                        folder.push_str("  ·  ")
                    }
                    folder.push_str(&program);
                }
            } else if !ws.project.is_empty() && folder != ws.project && title != ws.project {
                let label = if ws.name != ws.branch { ws.title() } else { ws.project.clone() };
                folder = format!("{label}  ·  {folder}");
            } else if ws.name != ws.project && ws.name != ws.branch && ws.name != title {
                folder = ws.title();
            }
            if !ws.branch.is_empty() && ws.branch != folder && ws.branch != title {
                folder.push_str("  ·  ");
                folder.push_str(&ws.branch);
            }
        }
        if let Some(question) = bar.chat_question(id)
            && question != title
        {
            if !folder.is_empty() {
                folder.push_str("  ·  ");
            }
            folder.push_str(question);
        }
        Self {
            route: route.clone(),
            destination: Destination::Terminal(id),
            title,
            folder,
            app: app.to_owned(),
            index,
            status: status.to_owned(),
            status_label: match kind {
                _ if facts.is_some_and(|f| f.inferred && f.questions == 0) => match status {
                    "blocked" => "Likely waiting",
                    "working" => "Likely running",
                    "done" => "Likely done",
                    "idle" => "Likely idle",
                    "error" => "Likely failed",
                    _ => status_words(status).0,
                },
                "question" => "Needs a reply",
                "permission" => "Needs approval",
                "auth" => "Sign in required",
                _ => status_words(status).0,
            },
            icon,
            unread,
            resume: None,
        }
    }

    pub fn last_used(mut self, ws: &Workspace) -> Self {
        self.resume = Some([fold(&ws.project), fold(&ws.name), fold(&ws.branch)]);
        self
    }

    pub fn document(route: &Connection, terminal: u32, ws: &Workspace, doc: Document) -> Self {
        let name = doc.path.rsplit('/').next().unwrap_or(&doc.path);
        let mut folder = if ws.name != ws.branch { ws.title() } else { ws.project.clone() };
        if !ws.branch.is_empty() {
            folder.push_str("  ·  ");
            folder.push_str(&ws.branch);
        }
        if let Some((parent, _)) = doc.path.rsplit_once('/') {
            folder.push_str("  ·  ");
            folder.push_str(parent);
        }
        let context = format!("{} {} {} {} {}", route.name(), computer(route), ws.project, ws.name, ws.branch);
        Self {
            route: route.clone(),
            destination: Destination::Document { terminal, key: doc.key },
            index: Index::new(name, &ws.project, &doc.path, "", &context),
            title: name.to_owned(),
            folder,
            app: String::new(),
            status: String::new(),
            status_label: if doc.edited { "Unsaved" } else { "Resume" },
            icon: if doc.review { Icon::Branch } else { Icon::File },
            unread: false,
            resume: None,
        }
        .last_used(ws)
    }

    pub fn saved(route: &Connection, bar: &Bar, ws: &Workspace) -> Self {
        let title = ws.title();
        let context = format!(
            "{} {} {} {} saved project workspace proje",
            route.name(),
            computer(route),
            ws.branch,
            ws.issue
        );
        let folder = bar.abbreviate(&ws.folder);
        Self {
            route: route.clone(),
            destination: Destination::Workspace(ws.id.clone()),
            index: Index::new(&title, &ws.name, &ws.folder, "", &context),
            title,
            folder,
            app: String::new(),
            status: String::new(),
            status_label: "Open tab",
            icon: Icon::Folder,
            unread: false,
            resume: None,
        }
    }

    /// What can be done, beside where to go. A computer elsewhere has no
    /// browser here.
    pub fn commands(route: &Connection) -> Vec<Self> {
        let mut found: Vec<_> = actions()
            .filter(|a| a.command != Command::GoToTerminal)
            .filter(|a| !route.remote() || a.command.browser_action().is_none())
            .collect();
        found.sort_by_key(|a| priority(a.command));
        found
            .into_iter()
            .map(|a| {
                let key = a.shortcut();
                Self {
                    route: route.clone(),
                    destination: Destination::Command(a.command),
                    index: Index::new(a.title, a.menu, "", aliases(a.command), ""),
                    title: a.title.to_owned(),
                    folder: if key.is_empty() { a.menu.to_owned() } else { format!("{}  ·  {key}", a.menu) },
                    app: String::new(),
                    status: String::new(),
                    status_label: "",
                    icon: Icon::Palette,
                    unread: false,
                    resume: None,
                }
            })
            .collect()
    }

    pub fn available(&self, bar: &Bar) -> bool {
        match &self.destination {
            Destination::Command(_) => true,
            Destination::Terminal(id) | Destination::Document { terminal: id, .. } => bar.has_terminal(*id),
            Destination::Workspace(id) => bar.projects.ready && bar.projects.workspaces.iter().any(|ws| ws.id == *id),
        }
    }

    pub fn label(&self, active: &Connection) -> String {
        let key = match &self.destination {
            Destination::Terminal(id) => id.to_string(),
            Destination::Workspace(id) => format!("workspace-{id}"),
            Destination::Document { key, .. } => format!("document-{key}"),
            Destination::Command(command) => format!("command-{}", *command as u32),
        };
        if self.route.same(active) {
            key
        } else {
            format!("{}.{key}", self.route.name())
        }
    }

    pub fn context(&self) -> String {
        format!("{}  ·  {}", self.title, self.folder).replace(char::is_control, " ")
    }

    pub fn rank(items: &[Self], query: &str) -> Vec<u32> {
        let normalized = fold(query);
        let phrase = normalized.trim();
        // With no filter preserve the sidebar order and the selected row.
        // A recent document or a command is an additional result only while
        // searching.
        if phrase.is_empty() {
            return items
                .iter()
                .enumerate()
                .filter(|(_, entry)| {
                    !matches!(entry.destination, Destination::Document { .. } | Destination::Command(_))
                })
                .map(|(i, _)| i as u32)
                .collect();
        }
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
        let mut found: Vec<_> = items
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                if required.is_some_and(|id| !matches!(entry.destination, Destination::Terminal(key) if id == key)) {
                    return None;
                }
                // Places come first. A command is found by its own words,
                // not by letters somewhere in them.
                let (most, after) = match entry.destination {
                    Destination::Command(_) => (3, 3),
                    _ => (usize::MAX, 0),
                };
                let scores = words.iter().map(|word| entry.index.score(word).filter(|n| *n <= most));
                let total = after + scores.sum::<Option<usize>>()?;
                // A project can exist on more than one computer. Keep their
                // sidebar order even if one resumes a document and one a shell.
                let resume = required.is_none()
                    && entry.resume.as_ref().is_some_and(|names| {
                        let qualified = phrase
                            .split_once(' ')
                            .filter(|(route, _)| *route == fold(entry.route.name()));
                        names.iter().any(|name| {
                            !name.is_empty()
                                && (name == phrase || qualified.is_some_and(|(_, target)| name == target.trim_start()))
                        })
                    });
                Some((i as u32, if resume { 0 } else { 1 + total }))
            })
            .collect();
        found.sort_by_key(|&(_, value)| value);
        found.into_iter().map(|(i, _)| i).collect()
    }

    pub fn draw(&self, rect: Rect, chosen: bool, available: bool, theme: &Theme, p: &mut card::Paint<'_, '_>) {
        let c = &theme.chrome;
        if chosen {
            p.fill(rect, 9., card::tint(c.status[1], if available { 33 } else { 17 }));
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
            p.fill(icon, 8., card::tint(tint, if self.unread { 44 } else { 24 }));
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
        let status = if available { self.status_label } else { "Unavailable" };
        let show_status = !status.is_empty() && title.width >= p.px(200.);
        let flag = p.px(match status {
            "Needs a reply" | "Unavailable" | "Likely waiting" | "Likely running" => 92.,
            "Waiting for you" | "Likely done" | "Likely failed" => 90.,
            "Needs approval" | "Sign in required" => 101.,
            _ => 64.,
        });
        let room = if show_status {
            title.width - flag - p.px(6.)
        } else {
            title.width
        };
        p.text(
            Rect { width: room, ..title },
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
        let mut parts = match self.destination {
            Destination::Command(_) => vec![],
            _ => vec![computer(&self.route).to_owned()],
        };
        if let Destination::Terminal(id) = self.destination {
            parts.push(format!("#{id}"));
        }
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
