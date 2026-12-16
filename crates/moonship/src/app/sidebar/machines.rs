//! Saved computers share one scrollable column. The active computer
//! contributes the real Terminal tree, others contribute live summaries.
//! A hit always carries a name, even if two Cores use the same row id.
use super::{Align, Bar, Icon, Mark, Rect, Rgb, Style, Theme, size};
use crate::app::card::filled;
use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Add,
    Fold(String),
    Select(String),
    New(String),
    Manage(String),
    Toggle(String, bool),
    Terminal(String, u32),
    Tab(String, u32),
    Saved(String, String),
}

#[derive(PartialEq, Eq)]
pub struct Preview {
    tabs: Vec<super::activity::TabSummary>,
    id: u32,
    title: String,
    shared_prefix: usize,
    branch: String,
    depth: usize,
    status: Option<usize>,
    inferred: bool,
    browser: bool,
    workspace: Option<String>,
    count: usize,
    waiting: usize,
    running: usize,
}

#[derive(PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub status: String,
    pub detail: String,
    pub rows: Vec<Preview>,
}
impl Group {
    pub fn local() -> Self {
        Self { name: "local".into(), status: "local".into(), detail: "Show local Terminals".into(), rows: vec![] }
    }
    fn title(&self) -> &str {
        if self.name != "local" {
            &self.name
        } else if cfg!(target_os = "macos") {
            "This Mac"
        } else {
            "Local"
        }
    }

    // The full latency or failure reason belongs in the tooltip and
    // Computers. A changing RTT should never truncate the state itself.
    fn state_label(&self) -> &str {
        match self.status.as_str() {
            "retrying" => "Retrying…",
            _ => self.detail.split(" · ").next().unwrap_or_default(),
        }
    }
}

pub struct List {
    groups: Vec<Group>,
    active: String,
    folded: HashSet<String>,
    hits: Vec<(Rect, Action)>,
    add: Rect,
    pub(super) version: Rect,
    pub(super) unread: bool,
    inset: i32,
}
impl List {
    /// Whether there is another computer to go to.
    pub(super) fn several(&self) -> bool {
        self.groups.len() > 1
    }
}
impl Default for List {
    fn default() -> Self {
        Self {
            groups: vec![Group::local()],
            active: "local".into(),
            folded: HashSet::new(),
            hits: vec![],
            add: Rect::default(),
            version: Rect::default(),
            unread: crate::app::releases::unread(),
            inset: 0,
        }
    }
}
impl List {
    pub(super) fn computer(&self) -> &str {
        &self.active
    }
    pub(super) fn is_local(&self) -> bool {
        self.active == "local"
    }
    pub(super) fn agent_counts(&self) -> (usize,usize) {
        let mut counts = (0, 0);
        for group in &self.groups {
            if group.name == self.active || !matches!(group.status.as_str(), "local" | "online") {
                continue;
            }
            for row in &group.rows {
                counts.0 += row.waiting;
                counts.1 += row.running;
            }
        }
        counts
    }
    pub(super) fn folded(&self) -> bool {
        self.folded.contains(&self.active)
    }
    pub(super) fn begin(&mut self, width: i32, height: i32, scale: f64) -> i32 {
        self.hits.clear();
        let px = |n: f64| (n * scale).round() as i32;
        self.inset = super::navigation::rail_width(height, scale);
        self.add = Rect { x: px(6.), y: height - px(24.), width: width - px(12.), height: px(24.) };
        let w = (width - px(132.)).clamp(0, px(114.));
        self.add.width -= w;
        self.version = Rect { x: self.add.x + self.add.width, width: w, ..self.add };
        let mut y = super::navigation::list_top(height, scale);
        for group in &self.groups {
            Self::layout(group, &mut self.hits, &mut y, width, scale, self.folded.contains(&group.name));
            if group.name == self.active {
                break;
            }
        }
        y
    }
    pub(super) fn end(&mut self, mut y: i32, width: i32, scale: f64) -> i32 {
        for group in self.groups.iter().skip_while(|g| g.name != self.active).skip(1) {
            Self::layout(group, &mut self.hits, &mut y, width, scale, self.folded.contains(&group.name));
        }
        for (rect, action) in &mut self.hits {
            if matches!(action, Action::Select(_) | Action::Terminal(..) | Action::Tab(..) | Action::Saved(..) | Action::Fold(_)) {
                rect.x += self.inset;
                if !matches!(action, Action::Fold(_)) {
                    rect.width -= self.inset;
                }
            }
        }
        y
    }
    fn layout(group: &Group, hits: &mut Vec<(Rect, Action)>, y: &mut i32, side: i32, scale: f64, folded: bool) {
        let px = |n: f64| (n * scale).round() as i32;
        let local = group.name == "local";
        let pad = px(size::PAD);
        if !local {
            *y += px(8.)
        }
        let header = Rect { x: pad, y: *y, width: side - pad * 2, height: px(if local { 30. } else { 32. }) };
        let name = || group.name.clone();
        let b = px(26.);
        let button = |i| Rect { x: side - pad - b - i * px(28.), y: *y + (header.height - b) / 2, width: b, height: b };
        hits.push((header, Action::Select(name())));
        hits.push((Rect { width: px(21.), ..header }, Action::Fold(name())));
        if group.status == "removed" {
            *y += header.height + px(2.);
            return;
        }
        hits.push((button(0), Action::New(name())));
        if !local {
            hits.push((button(1), Action::Manage(name())));
            hits.push((button(2), Action::Toggle(name(), group.status == "offline")));
        }
        *y += header.height + px(2.);
        if !folded {
            for row in &group.rows {
                let indent = px(15. * row.depth.min(5) as f64);
                let h = if row.workspace.is_some() {28.} else {size::ROW};
                hits.push((
                    Rect { x: pad + indent, y: *y, width: header.width - indent, height: px(h) },
                    if row.id == 0
                        && let Some(id) = &row.workspace
                    {
                        Action::Saved(name(), id.clone())
                    } else {
                        Action::Terminal(name(), row.id)
                    },
                ));
                *y += px(h) + px(size::ROW_GAP);
                for tab in &row.tabs {
                    let rect = Rect {x:pad,y:*y,width:header.width,height:px(tab.height())};
                    hits.push((rect,Action::Tab(name(),tab.id)));
                    *y+=rect.height+px(1.);
                }
            }
        }
    }
    pub(super) fn shift(&mut self, offset: i32) {
        for (r, _) in &mut self.hits {
            r.y -= offset
        }
    }
    #[cfg(test)]
    pub(super) fn plus(&self) -> Option<Rect> {
        self.hits.iter().find_map(|(r, a)| matches!(a,Action::New(name) if *name==self.active).then_some(*r))
    }
    /// Every Terminal's row under another computer.
    pub(super) fn tabs(&self) -> impl Iterator<Item = &super::activity::TabSummary> {
        self.groups.iter().flat_map(|group| &group.rows).flat_map(|row| &row.tabs)
    }

    fn tab(&self, computer:&str, id:u32)->Option<&super::activity::TabSummary> {
        self.groups.iter().find(|g| g.name==computer)?.rows.iter().flat_map(|p|&p.tabs).find(|tab|tab.id==id)
    }
    pub(super) fn describe(&self, out: &mut String) {
        let _ = writeln!(out, "active-computer {} 0 0 0 0", self.active);
        let _ = writeln!(out, "add-computer sidebar {} Add computer", self.add);
        for (r, action) in &self.hits {
            match action {
                Action::Select(name) => {
                    let group = self.groups.iter().find(|g| g.name == *name).unwrap();
                    let _ = writeln!(out, "machine {name} {r} {} {}", group.status, group.title());
                }
                Action::New(name) => {
                    let _ = writeln!(out, "machine-new {name} {r}");
                    if name == &self.active {
                        let _ = writeln!(out, "button new {r}");
                    }
                }
                Action::Manage(name) => {
                    let _ = writeln!(out, "machine-manage {name} {r}");
                }
                Action::Toggle(name, _) => {
                    let _ = writeln!(out, "machine-toggle {name} {r}");
                }
                Action::Fold(name) => {
                    let _ = writeln!(out, "machine-fold {name} {r}");
                }
                Action::Tab(name,id) => {
                    if let Some(tab)=self.tab(name,*id) {
                        let _=writeln!(out,"machine-tab {name}.{id} {r} {}",tab.tip());
                    }
                }
                Action::Terminal(name, id) => {
                    let _ = writeln!(out, "machine-row {name}.{id} {r}");
                    if let Some(row) = self
                        .groups
                        .iter()
                        .find(|g| &g.name == name)
                        .and_then(|g| g.rows.iter().find(|p| p.id == *id && p.workspace.is_some()))
                    {
                        let _ = writeln!(
                            out,
                            "machine-workspace {name}.{} {r} {}",
                            row.title.replace(char::is_whitespace, "_"),
                            row.count
                        );
                    }
                }
                Action::Saved(name, id) => {
                    if let Some(row) = self
                        .groups
                        .iter()
                        .find(|g| &g.name == name)
                        .and_then(|g| g.rows.iter().find(|p| p.workspace.as_ref() == Some(id)))
                    {
                        let _ = writeln!(
                            out,
                            "machine-workspace {name}.{} {r} 0",
                            row.title.replace(char::is_whitespace, "_")
                        );
                    }
                }
                Action::Add => unreachable!(),
            }
        }
    }
}

impl Bar {
    pub fn previews(&self, grouped: bool) -> Vec<Preview> {
        if grouped && self.projects.grouped() {
            let tabs = self.workspace_tabs();
            let mut counts = std::collections::HashMap::new();
            for ws in &self.projects.workspaces {
                *counts.entry(&ws.root).or_insert(0) += 1;
            }
            return self
                .projects
                .workspaces
                .iter()
                .zip(tabs)
                .map(|(ws,members)| {
                    let title = if counts[&ws.root] > 1 {
                        ws.title()
                    } else {
                        ws.project.clone()
                    };
                    let id = self.workspace_terminal(ws).unwrap_or(0);
                    let mut count = 0;
                    let mut waiting = 0;
                    let mut running = 0;
                    let top = ws
                        .terminals
                        .iter()
                        .filter(|&&t| !self.projects.busy() || self.sidebar.contains(t))
                        .inspect(|_| count += 1)
                        .filter_map(|&id| self.status(id).map(|s| (id, s)))
                        .inspect(|&(id, s)| {
                            if !self.guessed(id) && self.terminal_facts(id).is_some_and(|f| f.exited.is_none()) {
                                match s {
                                    2 | 4 => waiting += 1,
                                    1 => running += 1,
                                    _ => {}
                                }
                            }
                        })
                        .min_by_key(|&(id, s)| {
                            (
                                match s {
                                    4 => 0,
                                    2 => 1,
                                    1 => 2,
                                    _ => 3,
                                },
                                self.guessed(id),
                            )
                        });
                    let status = top.map(|(_, s)| s);
                    let inferred = top.is_some_and(|(id, _)| self.guessed(id));
                    Preview {
                        tabs: if self.expandable(&members) && !self.projects.collapsed_tabs.contains(&ws.id) {
                            members.into_iter().map(|t|self.tab_summary(t)).collect()
                        } else {Vec::new()},
                        id,
                        title,
                        shared_prefix: ws.shared_prefix,
                        branch: if counts[&ws.root]==1 {ws.branch.clone()}else{String::new()},
                        depth: 0,
                        status,
                        inferred,
                        browser: false,
                        workspace: Some(ws.id.clone()),
                        count,
                        waiting,
                        running,
                    }
                })
                .collect();
        }
        self.ids()
            .into_iter()
            .map(|id| {
                let mut parent = id;
                let mut depth = 0;
                while let Some(next) = self.parent(parent) {
                    depth += 1;
                    parent = next;
                    if depth == 5 {
                        break;
                    }
                }
                Preview {
                    tabs:Vec::new(),
                    id,
                    title: self.name(id).into_owned(),
                    shared_prefix: 0,
                    branch:String::new(),
                    depth,
                    status: self.status(id),
                    inferred: self.guessed(id),
                    browser: self.browsers.anchor(id).is_some(),
                    workspace: None,
                    count: 1,
                    waiting: usize::from(!self.guessed(id) && matches!(self.status(id), Some(2 | 4))),
                    running: usize::from(!self.guessed(id) && self.status(id) == Some(1)),
                }
            })
            .collect()
    }
    pub fn groups_changed(&mut self, active: &str, groups: Vec<Group>) -> bool {
        if self.machines.active == active && self.machines.groups == groups {
            return false;
        }
        self.machines.active = active.to_owned();
        self.machines.groups = groups;
        self.measured = false;
        self.machines.folded.retain(|n| self.machines.groups.iter().any(|g| &g.name == n));
        self.lay_out(self.size, self.scale);
        true
    }
    pub fn fold_machine(&mut self, name: String) {
        if !self.machines.folded.remove(&name) {
            self.machines.folded.insert(name);
        }
        self.drawn.clear();
        self.lay_out(self.size, self.scale);
    }
    pub fn expand_active(&mut self) {
        if self.machines.folded.remove(&self.machines.active) {
            self.lay_out(self.size, self.scale);
        }
    }
    /// Global Sidebar preferences and the scroll position follow the
    /// window. Terminal selection and browser state stay on each computer.
    pub fn inherit(&mut self, old: &mut Bar) {
        self.width = old.width;
        self.full_screen = old.full_screen;
        self.hidden = old.hidden;
        self.projects.list_terminals = old.projects.list_terminals;
        self.inspector_hidden = old.inspector_hidden;
        self.inspector_width = old.inspector_width;
        self.scroll = old.scroll;
        self.machines = std::mem::take(&mut old.machines);
        self.update = old.update.take();
        self.drawn.clear();
        self.reveal = self.focus();
    }
    pub(super) fn list_bottom(&self) -> i32 {
        (self.size.1 as i32 - (24. * self.scale).round() as i32).max(0)
    }
    pub fn machine_at(&self, x: f64, y: f64) -> Option<Action> {
        if !self.owns(x) || self.in_head(y) {
            return None;
        }
        if y >= f64::from(self.list_bottom()) {
            return self.machines.add.contains(x, y).then_some(Action::Add);
        }
        self.machines.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, a)| a.clone())
    }
    pub(super) fn machine_tip(&self, x: f64, y: f64) -> Option<Cow<'_, str>> {
        Some(Cow::Owned(match self.machine_at(x, y)? {
            Action::Add => "Add a computer over SSH".to_owned(),
            Action::Fold(n) => {
                if self.machines.folded.contains(&n) {
                    "Show Terminals".into()
                } else {
                    "Collapse Terminals".into()
                }
            }
            Action::New(n) => {
                if n == "local" {
                    "New Terminal on this computer".into()
                } else {
                    format!("New Terminal on {n}")
                }
            }
            Action::Toggle(n, true) => format!("Connect to {n}"),
            Action::Toggle(n, false) => format!("Disconnect from {n}"),
            Action::Tab(n, id) => format!("{n} · {}",self.machines.tab(&n,id)?.tip()),
            Action::Manage(n) => format!("Manage {n}"),
            Action::Select(n) => {
                let group = self.machines.groups.iter().find(|g| g.name == n)?;
                if n == "local" { group.detail.clone() } else { format!("{n} · {}", group.detail) }
            }
            Action::Saved(n, id) => {
                let row=self.machines.groups.iter().find(|g|g.name==n)?.rows.iter().find(|p|p.workspace.as_ref()==Some(&id))?;
                format!("Open {} on {n}",row.title)
            }
            Action::Terminal(n, id) => self.machines.groups.iter().find(|g| g.name == n)?.rows.iter().find(|p| p.id == id)?.title.clone(),
        }))
    }
    pub(super) fn machine_marks<'a>(&'a self, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let c = &theme.chrome;
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        // Tinted icons and small labels need more contrast than a status dot.
        let accent = if theme.is_dark() { [123, 188, 255] } else { [19, 92, 184] };
        let alpha = |[r, g, b]: Rgb, a| [r, g, b, a];
        let icon = |icon: Icon, cx: i32, cy: i32, color| Mark::Icon { icon, x: cx - px(7.), y: cy - px(7.), color: alpha(color, 255) };
        let label = |text: Cow<'a, str>, style: Style, x, y, width: i32, color| Mark::Label {
            text,
            style,
            x,
            y,
            width: width.max(0) as u16,
            align: Align::Start,
            color,
        };
        let hover = self.pointer.and_then(|(x, y)| self.machine_at(x, y));
        let mut on_header = false;
        let mut groups = self.machines.groups.iter();
        let mut rows = [].iter();
        let mut tabs = [].iter();
        for (r, a) in &self.machines.hits {
            let r = *r;
            let cx = r.x + r.width / 2;
            let cy = r.y + r.height / 2;
            let hot = hover.as_ref() == Some(a);
            let visible = r.y < self.list_bottom() && r.y + r.height > self.list_top();
            if visible && hot && !matches!(a,Action::Tab(..)) {
                marks.push(filled(r, 7., scale, c.tile));
            }
            let fg = if hot { c.label } else { c.secondary };
            match a {
                Action::Select(n) => {
                    let Some(group) = groups.next() else { break };
                    rows = group.rows.iter();
                    if !visible {
                        continue;
                    }
                    let active = n == &self.machines.active;
                    if !hot {
                        marks.push(filled(r,6.,scale,if active {c.tile} else {c.group}));
                    }
                    let local = n == "local";
                    on_header = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
                    let color = match group.status.as_str() {
                        _ if group.state_label() == "Failed" => c.status[4],
                        "online" => c.status[3],
                        "offline" | "removed" => c.secondary,
                        "error" => c.status[4],
                        _ => c.status[2],
                    };
                    // Keep the list quiet at rest. Moving onto the header
                    // reveals its actions without moving the terminal rows.
                    let x = r.x + px(29.);
                    let end = r.x + r.width
                        - px(if local {
                            32.
                        } else if on_header {
                            86.
                        } else {
                            91.
                        });
                    let title = if active || on_header { c.label } else { c.secondary };
                    marks.push(label(Cow::Borrowed(group.title()), Style::Heading, x, cy + px(4.5), end - x, title));
                    if !local && !on_header {
                        let dot = px(6.);
                        let dx = end + px(7.);
                        marks.push(filled(Rect { x: dx, y: cy - dot / 2, width: dot, height: dot }, 3., scale, alpha(color, 200)));
                        marks.push(label(Cow::Borrowed(group.state_label()), Style::Note, dx + px(12.), cy + px(4.), px(70.), c.secondary));
                    }
                }
                Action::Tab(..) => {
                    let Some(tab): Option<&super::activity::TabSummary> = tabs.next() else {continue};
                    if visible {
                        let mut p=crate::app::card::Paint{marks,scale};
                        let look = super::activity::Look { lead: 24.5, said: &self.said, selected: false, hover: hot, spin: self.spin };
                        tab.draw(r, &look, theme, &mut p);
                    }
                }
                Action::Terminal(_, _) | Action::Saved(..) => {
                    let Some(row) = rows.next() else { continue };
                    tabs=row.tabs.iter();
                    if !visible {
                        continue;
                    }
                    if row.workspace.is_some() {
                        let mut end = r.x + r.width - px(8.);
                        if let Some(s @ (1..=4)) = row.status {
                            end -= px(7.);
                            super::status_dot(
                                Rect { x: end, y: cy - px(3.5), width: px(7.), height: px(7.) },
                                c.status[s],
                                row.inferred,
                                scale,
                                marks,
                            );
                            end -= px(5.);
                        }
                        if row.count > 1 {
                            end -= px(20.);
                            marks.push(label(
                                Cow::Owned(row.count.to_string()),
                                Style::Note,
                                end,
                                cy + px(4.),
                                px(20.),
                                c.secondary,
                            ));
                        }
                        marks.push(icon(Icon::Folder, r.x + px(14.), cy, c.secondary));
                        super::activity::project_caption(
                            &mut crate::app::card::Paint{marks,scale},
                            Rect{x:r.x+px(29.),width:end-r.x-px(31.),..r},
                            (&row.title, row.shared_prefix), &row.branch, Style::Entry,
                            if row.id == 0 { c.secondary } else { c.label }, c.secondary,
                        );
                        continue;
                    }
                    let glyph = if row.browser {
                        Icon::Browser
                    } else if row.status.is_some() {
                        Icon::Agent
                    } else {
                        Icon::Prompt
                    };
                    marks.push(icon(glyph, r.x + px(19.), cy, row.status.map_or(c.secondary, |s| c.status[s])));
                    marks.push(label(Cow::Borrowed(&row.title), Style::Title, r.x + px(41.), cy + px(4.5), r.width - px(50.), c.label));
                }
                _ if !visible => continue,
                Action::Fold(n) => {
                    let folded = self.machines.folded.contains(n);
                    let glyph = if folded {
                        Icon::Right
                    } else if on_header {
                        Icon::Down
                    } else if n == "local" {
                        Icon::Monitor
                    } else {
                        Icon::Server
                    };
                    let color = if &self.machines.active == n { accent } else { fg };
                    marks.push(icon(glyph, cx + px(2.), cy, color));
                }
                Action::New(n) if on_header || n == "local" => marks.push(icon(Icon::Prompt, cx, cy, fg)),
                Action::Manage(_) if on_header => marks.push(icon(Icon::More, cx, cy, fg)),
                Action::Toggle(_, connect) if on_header => {
                    marks.push(icon(
                        Icon::Power,
                        cx,
                        cy,
                        if *connect {
                            accent
                        } else if hot {
                            c.status[4]
                        } else {
                            fg
                        },
                    ));
                }
                Action::New(_) | Action::Manage(_) | Action::Toggle(..) => {}
                Action::Add => unreachable!(),
            }
        }
        // The add action remains visible when there are hundreds of rows.
        let top = self.list_bottom();
        marks.push(filled(Rect { x: 0, y: top, width: self.side(), height: self.size.1 as i32 - top }, 0., scale, alpha(c.window, 255)));
        let r = self.machines.add;
        let active = hover == Some(Action::Add);
        let fg = if active { c.label } else { c.secondary };
        marks.push(filled(
            Rect { x: r.x, y: r.y, width: self.side() - r.x * 2, height: px(0.5).max(1) },
            0.,
            scale,
            c.rule,
        ));
        if active {
            marks.push(filled(r, 8., scale, c.tile));
        }
        let cy = r.y + r.height / 2;
        marks.push(icon(Icon::Plus, r.x + px(14.), cy, fg));
        marks.push(label(Cow::Borrowed("Add computer"), Style::Note, r.x + px(30.), cy + px(4.5), r.width - px(36.), fg));
        let r = self.machines.version;
        let mut p = crate::app::card::Paint { scale, marks };
        let over = self.pointer.is_some_and(|(x,y)| r.contains(x,y));
        if let Some((stage, text, active)) = &self.update {
            let ink = if *stage == "failed" { theme.status_label("error") } else { accent };
            let title = match *stage {
                "ready" | "available" if r.width < px(104.) => "Update…",
                "fetching" => "Downloading…",
                "installed" => "Restart",
                "replaced" if r.width < px(104.) => "Restart",
                _ => text,
            };
            if *active || over {
                let inset = p.inset(r, 1., 2.);
                p.fill(inset, 6., alpha(ink, if over { 54 } else { 28 }));
            }
            let inset = p.inset(r, 3., 0.);
            p.text(inset, title, Style::Note, Align::Center, if *active { ink } else { c.secondary });
        } else {
            if over { p.fill(r, 6., c.tile); }
            let unread = self.machines.unread;
            let title = if unread && r.width >= px(104.) {
                concat!("New in ", env!("CARGO_PKG_VERSION"))
            } else {
                concat!("v", env!("CARGO_PKG_VERSION"))
            };
            let ink = if over { c.label } else if unread { accent } else { c.secondary };
            if unread {
                p.fill(Rect { x: r.x + px(8.), y: cy - px(2.5), width: px(5.), height: px(5.) }, 3., alpha(ink, 255));
            }
            p.text(Rect { x: r.x + px(11.), width: r.width - px(12.), ..r }, title, Style::Note, Align::Center, ink);
        }
    }
}

#[test]
fn a_remote_project_follows_the_live_tabs_while_its_listing_is_still_in_flight() {
    use crate::layout::Node;

    let mut bar = Bar::new(Default::default());
    bar.sidebar.rows = vec![Node::Terminal(1), Node::Terminal(2)];
    bar.projects.preview([1, 2].into_iter().map(|id| (id, id, "/Orbit".into())));
    bar.projects.ready = true;
    bar.projects.remember(2);
    assert_eq!(bar.previews(true)[0].id, 2);

    // The layout and the workspace listing travel over different connections.
    // Closing the active tab can arrive before the updated listing.
    bar.sidebar.rows.pop();
    let rows = bar.previews(true);
    assert_eq!((rows[0].id, rows[0].count), (1, 1));
    bar.sidebar.rows.clear();
    let rows = bar.previews(true);
    assert_eq!((rows[0].id, rows[0].count), (0, 0));
    assert!(rows[0].workspace.is_some());
}

#[test]
fn choosing_another_project_before_the_first_listing_keeps_the_previous_tab() {
    use crate::layout::Node;

    let mut bar = Bar::new(Default::default());
    bar.sidebar.rows = vec![Node::Terminal(1), Node::Terminal(2), Node::Terminal(3)];
    bar.projects.preview(
        [(1, "/Atlas"), (2, "/Orbit"), (3, "/Orbit")]
            .into_iter()
            .map(|(id, folder)| (id, id, folder.into())),
    );
    bar.projects.remember(3);
    bar.projects.remember(1);
    assert_eq!(bar.previews(true)[1].id, 3);

    // The host uses persistent workspace IDs in place of the provisional
    // folder groups. It can also combine two subfolders of one checkout.
    bar.projects.workspaces[1].id = "host-orbit".into();
    bar.projects.ready = true;
    assert_eq!(bar.previews(true)[1].id, 3);
}
