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
}

#[derive(PartialEq, Eq)]
pub struct Preview {
    id: u32,
    title: String,
    depth: usize,
    status: Option<usize>,
    browser: bool,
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
            "This computer"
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
}
impl Default for List {
    fn default() -> Self {
        Self { groups: vec![Group::local()], active: "local".into(), folded: HashSet::new(), hits: vec![], add: Rect::default() }
    }
}
impl List {
    pub(super) fn is_local(&self) -> bool {
        self.active == "local"
    }
    pub(super) fn agent_counts(&self) -> (usize,usize) {
        let mut counts = (0, 0);
        for group in &self.groups {
            if group.name == self.active || group.status != "online" { continue; }
            for row in &group.rows {
                match row.status {
                    Some(2 | 4) => counts.0 += 1,
                    Some(1) => counts.1 += 1,
                    _ => {}
                }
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
        self.add = Rect { x: px(size::PAD), y: height - px(45.), width: width - px(size::PAD) * 2, height: px(35.) };
        self.add.width = (self.add.width - super::navigation::footer_tools(height, scale)).max(0);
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
        y
    }
    fn layout(group: &Group, hits: &mut Vec<(Rect, Action)>, y: &mut i32, side: i32, scale: f64, folded: bool) {
        let px = |n: f64| (n * scale).round() as i32;
        let local = group.name == "local";
        let pad = px(size::PAD);
        if !local {
            *y += px(8.)
        }
        let header = Rect { x: pad, y: *y, width: side - pad * 2, height: px(if local { 34. } else { 38. }) };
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
                hits.push((
                    Rect { x: pad + indent, y: *y, width: header.width - indent, height: px(size::ROW) },
                    Action::Terminal(name(), row.id),
                ));
                *y += px(size::ROW) + px(size::ROW_GAP);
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
                Action::Terminal(name, id) => {
                    let _ = writeln!(out, "machine-row {name}.{id} {r}");
                }
                Action::Add => unreachable!(),
            }
        }
    }
}

impl Bar {
    pub fn previews(&self) -> Vec<Preview> {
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
                    id,
                    title: self.name(id).into_owned(),
                    depth,
                    status: self.status(id),
                    browser: self.browsers.anchor(id).is_some(),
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
        self.scroll = old.scroll;
        self.machines = std::mem::take(&mut old.machines);
        self.update = old.update.take();
        self.drawn.clear();
        self.reveal = self.focus();
    }
    pub(super) fn list_bottom(&self) -> i32 {
        (self.size.1 as i32 - (52. * self.scale).round() as i32).max(0)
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
            Action::Manage(n) => format!("Manage {n}"),
            Action::Select(n) => {
                let group = self.machines.groups.iter().find(|g| g.name == n)?;
                if n == "local" { group.detail.clone() } else { format!("{n} · {}", group.detail) }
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
        for (r, a) in &self.machines.hits {
            let r = *r;
            let cx = r.x + r.width / 2;
            let cy = r.y + r.height / 2;
            let hot = hover.as_ref() == Some(a);
            let visible = r.y < self.list_bottom() && r.y + r.height > self.list_top();
            if visible && hot {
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
                Action::Terminal(_, _) => {
                    let Some(row) = rows.next() else { continue };
                    if !visible {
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
                Action::New(n) if on_header || n == "local" => marks.push(icon(Icon::Plus, cx, cy, fg)),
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
        marks.push(filled(Rect { x: r.x, y: r.y - px(6.), width: self.side() - r.x * 2, height: px(0.5).max(1) }, 0., scale, c.rule));
        if active {
            marks.push(filled(r, 8., scale, c.tile));
        }
        let cy = r.y + r.height / 2;
        marks.push(icon(Icon::Plus, r.x + px(14.), cy, fg));
        marks.push(label(Cow::Borrowed("Add computer"), Style::Entry, r.x + px(30.), cy + px(4.5), r.width - px(36.), fg));
    }
}
