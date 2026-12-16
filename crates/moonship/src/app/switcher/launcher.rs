//! The + button shares the switcher's keyboard, pointer and drawing code.
//! Keep the source stable while programs and file names arrive asynchronously.
use super::*;
use crate::{
    app::{
        files::{Recent, Search, parse},
        icons::Icon,
        menus::Command,
        search::fold,
        text_field,
    },
    directory::Provider,
    review::files::Catalog,
};
use desktop::window::View;
use std::sync::mpsc;

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Open {
    Run(Command),
    File(String, usize),
    Tab(u32),
    Agent(String),
    Url(String),
}

pub(super) struct Choice {
    pub key: String,
    pub action: Open,
    title: String,
    detail: String,
    icon: Icon,
}

impl Choice {
    fn new(key: &str, action: Open, title: &str, detail: &str, icon: Icon) -> Self {
        Self {
            key: key.to_owned(),
            action,
            title: text_field::visible(title),
            detail: text_field::visible(detail),
            icon,
        }
    }
    pub fn draw(&self, r: Rect, active: bool, t: &Theme, p: &mut card::Paint<'_, '_>) {
        let c = &t.chrome;
        if active {
            p.fill(r, 8., card::tint(c.status[1], 35));
        }
        let pad = p.px(12.);
        let x = r.x + pad;
        let icon = Rect {
            x,
            width: p.px(23.),
            ..r
        };
        p.icon(icon, self.icon, if active { c.label } else { c.secondary });
        let start = x + icon.width + p.px(8.);
        let width = r.x + r.width - start - pad;
        let left = Rect { x: start, width, ..r };
        if r.height >= p.px(38.) && !self.detail.is_empty() {
            let height = r.height / 2;
            p.text(
                Rect {
                    y: r.y + p.px(2.),
                    height,
                    ..left
                },
                &self.title,
                Style::Title,
                Align::Start,
                c.label,
            );
            p.text(
                Rect {
                    y: r.y + height - p.px(2.),
                    height,
                    ..left
                },
                &self.detail,
                Style::Note,
                Align::Start,
                c.secondary,
            );
        } else {
            if width >= p.px(250.) {
                let w = (width / 2).min(p.px(190.));
                p.text(
                    Rect {
                        width: width - w - p.px(4.),
                        ..left
                    },
                    &self.title,
                    Style::Entry,
                    Align::Start,
                    c.label,
                );
                p.text(
                    Rect {
                        x: start + width - w,
                        width: w,
                        ..left
                    },
                    &self.detail,
                    Style::Note,
                    Align::End,
                    c.secondary,
                );
            } else {
                p.text(left, &self.title, Style::Title, Align::Start, c.label);
            }
        }
    }
}

pub(crate) struct Launcher {
    pub route: Connection,
    pub terminal: u32,
    pub stale: bool,
    pub enter: bool,
    /// A deliberate arrow or hover selection is stable while other
    /// computers, programs and files finish answering.
    pub(super) picked: Option<Open>,
    epoch: u64,
    folder: String,
    branch: Option<String>,
    tabs: Vec<(u32, String)>,
    programs: Option<mpsc::Receiver<Vec<Provider>>>,
    providers: Vec<Provider>,
    catalog: Option<Arc<Catalog>>,
    lookup: Option<Search>,
    recents: Vec<usize>,
    files: Vec<usize>,
    pub(super) choices: Vec<Choice>,
    loading: bool,
}

fn address(query: &str) -> Option<&str> {
    let rest = query
        .strip_prefix("https://")
        .or_else(|| query.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.is_empty()
        && !host.contains('@')
        && !query.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\'))
    .then_some(query)
}
impl Launcher {
    pub fn new(view: View, route: &Connection, bar: &Bar) -> Option<Self> {
        let terminal = bar.focus()?;
        let folder = bar.works_in(terminal)?.to_owned();
        let tabs = bar
            .tab_order()
            .into_iter()
            .map(|id| (id, bar.name(id).into_owned()))
            .collect();
        let wake = view.waker();
        let (tx, rx) = mpsc::channel();
        let source = route.clone();
        let programs = std::thread::Builder::new()
            .name("new-tab-agents".into())
            .spawn(move || {
                if tx.send(Provider::choices(source.programs())).is_ok() {
                    wake.wake();
                }
            })
            .ok()
            .map(|_| rx);
        let mut launch = Self {
            route: route.clone(),
            terminal,
            stale: false,
            enter: false,
            picked: None,
            epoch: route.interruptions(),
            folder,
            branch: bar.projects.branch(terminal).map(str::to_owned),
            tabs,
            programs,
            providers: vec![],
            catalog: None,
            lookup: None,
            recents: vec![],
            files: vec![],
            choices: vec![],
            loading: true,
        };
        launch.options("");
        Some(launch)
    }
    pub fn current(&self, route: &Connection, bar: &Bar) -> bool {
        let id = self.terminal;
        !route.retired()
            && !route.stale()
            && self.route.same(route)
            && self.epoch == route.interruptions()
            && bar.focus() == Some(id)
            && bar.works_in(id) == Some(self.folder.as_str())
            && self
                .branch
                .as_deref()
                .is_none_or(|branch| bar.projects.branch(id) == Some(branch))
    }
    pub fn take(&self, index: u32) -> Option<Open> {
        self.choices.get(index as usize).map(|c| c.action.clone())
    }
    pub fn waiting(&self) -> bool {
        !self.stale && (self.loading || self.lookup.as_ref().is_some_and(|s| s.waiting) || self.programs.is_some())
    }
    pub fn empty(&self) -> &'static str {
        if self.stale {
            "Workspace changed. Reopen this menu."
        } else if self.waiting() {
            "Searching…"
        } else {
            "No matching files, tabs or actions"
        }
    }
    pub(super) fn filter(&mut self, text: &str) {
        self.files.clear();
        self.enter = false;
        self.picked = None;
        if let Some(search) = &mut self.lookup {
            search.filter(text, &self.recents);
        }
        self.options(text);
    }
    fn options(&mut self, text: &str) {
        use Command::*;
        self.choices.clear();
        if self.stale {
            return;
        }
        let query = text.trim();
        let browser = !self.route.remote() && desktop::browser::available();
        if browser && let Some(url) = address(query) {
            self.choices.push(Choice::new(
                "url",
                Open::Url(url.into()),
                url,
                "Open in browser",
                Icon::Browser,
            ));
            return;
        }
        let needle = fold(query);
        let matches = |a: &str| needle.is_empty() || needle.split_whitespace().all(|w| fold(a).contains(w));
        let mut commands = Vec::new();
        let folder = self.folder.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        let context = format!(
            "{}   /   {folder}",
            if self.route.remote() {
                self.route.name()
            } else {
                "This computer"
            }
        );
        let actions = [
            ("terminal", NewTerminal, "New terminal", context.as_str(), Icon::Prompt),
            (
                "chat",
                NewTask,
                "New conversation",
                "Choose an agent, model and permissions",
                Icon::Agent,
            ),
            (
                "agent-tab",
                AgentTab,
                "Agent terminal",
                "Open an interactive CLI",
                Icon::Compose,
            ),
            (
                "find",
                OpenFile,
                "Open file",
                "Find a project file by name or path",
                Icon::File,
            ),
            (
                "browser",
                BrowserTab,
                "Browser",
                "Open a new browser tab",
                Icon::Browser,
            ),
            (
                "workspace",
                NewWorkspace,
                "New workspace",
                "A separate task with its own terminals",
                Icon::Workspace,
            ),
            (
                "folder",
                OpenFolder,
                "Open folder",
                "Open a project, or a terminal in a folder",
                Icon::Folder,
            ),
            (
                "right",
                NewPaneRight,
                "Split right",
                "Terminal beside the current pane",
                Icon::PaneRight,
            ),
            (
                "below",
                NewPaneBelow,
                "Split down",
                "Terminal below the current pane",
                Icon::PaneBelow,
            ),
            ("review", Review, "Changes", "Review the Git diff", Icon::Branch),
        ];
        for (key, cmd, title, detail, icon) in actions {
            if cmd == BrowserTab && !browser {
                continue;
            }
            if matches(title) || matches(key) {
                commands.push(Choice::new(key, Open::Run(cmd), title, detail, icon));
            }
        }
        if needle.is_empty() {
            let count = commands.iter().take_while(|c| c.quick_label().is_some()).count();
            self.choices.extend(commands.drain(..count));
        }
        for (id, title) in &self.tabs {
            if needle.is_empty() && *id == self.terminal {
                continue;
            }
            if matches(title) || query == format!("@{id}") {
                self.choices.push(Choice::new(
                    &format!("tab-{id}"),
                    Open::Tab(*id),
                    title,
                    "Open tab",
                    Icon::Workspace,
                ));
            }
        }
        if needle.is_empty() && self.choices.len() <= 6 {
            for p in self.providers.iter().take(2) {
                self.choices.push(Choice::new(
                    &format!("agent-{}", p.agent),
                    Open::Agent(p.agent.clone()),
                    &p.title(),
                    if p.custom() {
                        "Chat · Custom agent"
                    } else {
                        "New conversation"
                    },
                    Icon::Agent,
                ));
            }
        }
        if !needle.is_empty() {
            for p in &self.providers {
                let name = p.title();
                if matches(&name) || matches(&p.agent) {
                    let kind = if p.custom() {
                        "New conversation · Custom agent"
                    } else {
                        "New conversation"
                    };
                    self.choices.push(Choice::new(
                        &format!("agent-{}", p.agent),
                        Open::Agent(p.agent.clone()),
                        &name,
                        kind,
                        Icon::Agent,
                    ));
                }
            }
        }
        if let Some(c) = &self.catalog {
            let (_, line) = parse(query);
            let paths = if needle.is_empty() { &self.recents } else { &self.files };
            for &i in paths.iter().take(64) {
                let Some(path) = c.paths.get(i) else {
                    continue;
                };
                let (dir, name) = path.rsplit_once('/').unwrap_or((folder, path));
                let title = line.map_or_else(|| name.to_string(), |n| format!("{name}   ·   Line {n}"));
                self.choices.push(Choice::new(
                    "file",
                    Open::File(path.clone(), line.unwrap_or(1)),
                    &title,
                    dir,
                    Icon::File,
                ));
            }
        }
        self.choices.extend(commands);
    }
}

impl Switcher {
    pub fn launch(launcher: Launcher) -> Self {
        Self {
            launcher: Some(Box::new(launcher)),
            ..Self::default()
        }
    }
    pub fn update_launch(
        &mut self,
        view: View,
        source: Option<Arc<Catalog>>,
        reading: bool,
        recent: &Recent,
        current: bool,
    ) -> bool {
        let Some(launch) = &mut self.launcher else {
            return false;
        };
        if launch.stale {
            return false;
        }
        let mut changed = false;
        if !current {
            launch.stale = true;
            launch.choices.clear();
            launch.enter = false;
            changed = true;
        } else {
            if let Some(rx) = &launch.programs {
                match rx.try_recv() {
                    Err(mpsc::TryRecvError::Empty) => {}
                    ready => {
                        launch.programs = None;
                        launch.providers = ready.unwrap_or_default();
                        changed = true;
                    }
                }
            }
            if launch.catalog.is_none()
                && let Some(c) = source
            {
                launch.recents = recent.in_project(&c);
                launch.lookup = Search::new(view, c.clone());
                launch.catalog = Some(c);
                let enter = launch.enter;
                let picked = launch.picked.take();
                launch.filter(&self.text.value);
                launch.enter = enter;
                launch.picked = picked;
                changed = true;
            }
            if launch.loading != reading {
                launch.loading = reading;
                changed = true;
            }
            if let Some(hits) = launch.lookup.as_mut().and_then(Search::ready) {
                launch.files = hits;
                changed = true;
            }
            if changed {
                launch.options(&self.text.value);
                if let Some(picked) = &launch.picked
                    && let Some(i) = launch.choices.iter().position(|choice| choice.action == *picked)
                {
                    self.chosen = i;
                }
            }
        }
        if changed {
            self.filtered.take();
            view.request_frame();
        }
        if !launch.enter || launch.waiting() {
            return false;
        }
        launch.enter = false;
        // A fast Return before any result was visible can only open a
        // matching file. An agent or command needs an explicit selection.
        matches!(launch.choices.first().map(|c| &c.action), Some(Open::File(..)))
    }
}

impl Card {
    /// One short strip for creation, with recent destinations underneath.
    /// The linear selection order also works in the compact list fallback.
    pub fn launch(main: Rect, scale: f64, matches: &[u32], chosen: usize, launcher: &Launcher, home: bool) -> Self {
        let mut card = Self::new(main, scale, matches, chosen, !home);
        if !home || launcher.stale || card.field.width < card.px(320.) || main.height < card.px(277.) {
            return card;
        }
        let n = launcher
            .choices
            .iter()
            .take_while(|c| c.quick_label().is_some())
            .count();
        if n == 0 || n >= matches.len() {
            return card;
        }
        let gap = card.px(4.);
        let pad = card.px(8.);
        let h = card.px(52.);
        let width = card.field.width - 2 * pad;
        let step = (width + gap) / n as i32;
        let y = card.field.y + card.field.height + pad;
        let list = y + h + pad;
        let room = main.y + main.height - list - card.footer - 2 * pad;
        let line = card.px(33.);
        let shown = (room / line.max(1)).clamp(1, 6) as usize;
        let start = chosen
            .saturating_sub(shown - 1)
            .min(matches.len().saturating_sub(shown))
            .max(n);
        let end = (start + shown).min(matches.len());
        let x = card.field.x + pad;
        card.rows.clear();
        for (i, &id) in matches.iter().take(n).enumerate() {
            card.rows.push((
                id,
                Rect {
                    x: x + i as i32 * step,
                    y,
                    width: step - gap,
                    height: h,
                },
            ));
        }
        for (i, &id) in matches[start..end].iter().enumerate() {
            card.rows.push((
                id,
                Rect {
                    x,
                    y: list + i as i32 * line,
                    width,
                    height: line - card.px(1.),
                },
            ));
        }
        card.quick = n;
        card.first = 0;
        card.card.height = list + (end - start) as i32 * line + pad + card.footer - card.card.y;
        card
    }
}
impl Choice {
    fn quick_label(&self) -> Option<&'static str> {
        Some(match self.key.as_str() {
            "terminal" => "Terminal",
            "chat" => "Chat",
            "agent-tab" => "CLI",
            "find" => "File",
            "browser" => "Browser",
            _ => return None,
        })
    }
    pub(super) fn button(&self, r: Rect, active: bool, t: &Theme, p: &mut card::Paint<'_, '_>) {
        let c = &t.chrome;
        p.fill(
            r,
            8.,
            if active {
                card::tint(c.status[1], 45)
            } else {
                card::tint(c.label, 9)
            },
        );
        let h = p.px(24.);
        p.icon(
            Rect {
                y: r.y + p.px(4.),
                height: h,
                ..r
            },
            self.icon,
            if active { c.label } else { c.secondary },
        );
        p.text(
            Rect {
                y: r.y + h,
                height: h,
                ..r
            },
            self.quick_label().unwrap_or(""),
            Style::Message,
            Align::Center,
            c.label,
        );
    }
}
