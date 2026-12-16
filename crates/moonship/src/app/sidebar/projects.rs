//! Project rows are a view of the computer's terminals. Rearranging
//! panes never rewrites a checkout or changes its board column.
use super::*;
use crate::app::{card::Paint, connection::Connection, projects::Workspace};
use desktop::window::View;
use std::fmt::Write as _;

pub(super) struct Place {
    pub rect: Rect,
    index: usize,
    kind: Kind,
    selected: Option<u32>,
    pinned: Option<u32>,
    expandable: bool,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Kind {
    Single,
    Project,
    Workspace,
    Terminal(u32),
}

impl Bar {
    /// The project a new workspace is offered for first: the one in front,
    /// or else the one used last. A separate task starts where the project
    /// does, not from the work that happens to be open.
    pub fn creation_source(&self) -> Option<&Workspace> {
        let projects = &self.projects;
        if !projects.ready {
            return None;
        }
        let here = self.focus().and_then(|id| projects.workspace(self.sidebar.helpers.root(id)));
        let ws = here.or_else(|| projects.latest()).or_else(|| projects.workspaces.first())?;
        projects.main(&ws.root)
    }

    /// Layout notifications can precede the workspace listing. Use the
    /// same live tab for the project tree, remote preview and board.
    pub fn workspace_terminal(&self, ws: &Workspace) -> Option<u32> {
        self.projects
            .last_used(ws)
            .filter(|id| self.sidebar.contains(*id))
            .or_else(|| ws.terminals.iter().copied().find(|&id| self.sidebar.contains(id)))
    }

    pub fn sync_projects(&mut self, route: &Connection, view: View) -> bool {
        let preview = if self.projects.needs_preview() {
            let ids = self.ids();
            let rows = ids
                .into_iter()
                .filter(|&id| self.browsers.anchor(id).is_none())
                .map(|id| {
                    let root = self.sidebar.helpers.root(id);
                    let folder = self.facts.get(&root).map(|f| f.folder.clone()).unwrap_or_default();
                    (id, root, folder)
                });
            self.projects.preview(rows)
        } else {
            false
        };
        let changed = self.projects.sync(route, view) || preview;
        if changed {
            self.number_matching_panes();
            self.measured = false;
            self.drawn.clear();
            if self.project_mode() && self.lines.is_empty() {
                self.reveal = self.focus();
            }
            self.lay_out(self.size, self.scale);
            view.request_frame();
        }
        changed
    }

    /// What a window without a Terminal offers. The saved workspaces are
    /// beside it, or a step away where there is no room for them.
    pub fn empty_projects(&self) -> Option<[(Tool, Rect); 2]> {
        if !self.sidebar.rows.is_empty() || !self.projects.ready || self.projects.workspaces.is_empty() {
            return None;
        }
        let area = self.main_area();
        let px = |n: f64| (self.scale * n).round() as i32;
        if area.width < px(222.) || area.height < px(95.) {
            return None;
        }
        let gap = px(8.);
        let width = ((area.width - gap) / 2).min(px(146.));
        let open = Rect {
            x: area.x + (area.width - width * 2 - gap) / 2,
            y: area.y + area.height / 2 - px(18.),
            width,
            height: px(32.),
        };
        let [first, second] =
            if self.shelved() { [Tool::Board, Tool::NewWorkspace] } else { [Tool::NewWorkspace, Tool::AddFolder] };
        Some([(first, open), (second, Rect { x: open.x + width + gap, ..open })])
    }

    pub fn empty_project_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some(buttons) = self.empty_projects() else { return };
        let mut p = Paint {
            marks,
            scale: self.scale,
        };
        let c = &theme.chrome;
        let area = self.main_area();
        let top = buttons[0].1.y;
        let title = if self.projects.workspaces.len() == 1 {
            "Resume a workspace"
        } else {
            "Choose a workspace"
        };
        p.text(
            Rect {
                y: top - p.px(40.),
                height: p.px(28.),
                ..area
            },
            title,
            Style::Dialog,
            Align::Center,
            c.label,
        );
        for (i, (action, r)) in buttons.into_iter().enumerate() {
            let hover = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            p.fill(r, 6., if hover { c.focus } else if i == 0 { c.tile } else { c.group });
            let label = if action == Tool::Board { "Workspaces" } else { action.label() };
            p.text(r, label, Style::Title, Align::Center, c.label);
        }
    }

    pub fn project_mode(&self) -> bool {
        self.projects.grouped() && !self.projects.list_terminals
    }

    pub(super) fn project_list(&mut self, mut at: Rect) -> i32 {
        let px = |n: f64| (self.scale * n).round() as i32;
        at.height = px(28.);
        let visible = self.workspace_tabs();
        let mut roots: Vec<Vec<usize>> = vec![];
        let mut group = HashMap::new();
        for (i, ws) in self.projects.workspaces.iter().enumerate() {
            let index = *group.entry(&ws.root).or_insert_with(|| {
                roots.push(Vec::new());
                roots.len() - 1
            });
            roots[index].push(i);
        }
        // A pin stays with its terminal. Raise the containing project
        // without adding another row for it or changing its selected tab.
        let mut pins = HashMap::<&str, Vec<(usize, u32)>>::new();
        for (order, &id) in self.sidebar.pinned.iter().enumerate() {
            if let Some(ws) = self.projects.workspace(self.sidebar.helpers.root(id)) {
                pins.entry(&ws.id).or_default().push((order, id));
            }
        }
        if !pins.is_empty() {
            let order = |&index: &usize| {
                pins.get(self.projects.workspaces[index].id.as_str())
                    .map_or(usize::MAX, |list| list[0].0)
            };
            roots.sort_by_key(|indices| indices.iter().map(order).min());
            for indices in &mut roots {
                indices.sort_by_key(order);
            }
        }
        let mut lines = vec![];
        for indices in roots {
            let first = indices[0];
            let multi = indices.len() > 1;
            if multi {
                self.places.push(Place {
                    rect: at,
                    index: first,
                    kind: Kind::Project,
                    selected: None,
                    pinned: None,
                    expandable: false,
                });
                at.y += at.height + px(1.);
                if self.projects.folded.contains(&self.projects.workspaces[first].root) {
                    continue;
                }
            }
            for index in indices {
                let ws = &self.projects.workspaces[index];
                let selected = self.workspace_terminal(ws);
                let members = &visible[index];
                let expandable = self.expandable(members);
                let expanded = expandable && !self.projects.collapsed_tabs.contains(&ws.id);
                let kind = if multi { Kind::Workspace } else { Kind::Single };
                let pinned = pins.get(ws.id.as_str()).map(|items| {
                    let next = items
                        .iter()
                        .position(|&(_, id)| Some(id) == selected)
                        .map_or(0, |i| (i + 1) % items.len());
                    items[next].1
                });
                self.places.push(Place {
                    rect: at,
                    index,
                    kind,
                    selected,
                    pinned,
                    expandable,
                });
                if !expanded && let Some(id) = selected {
                    lines.push(Line {
                        id,
                        rect: at,
                        split: None,
                        depth: 0,
                    });
                }
                at.y += at.height + px(1.);
                if expanded {
                    for &id in members {
                        let detail = self.status(id).is_some() || self.conversation(id);
                        let rect = Rect {
                            height: px(if detail { 41. } else { 25. }),
                            ..at
                        };
                        self.places.push(Place {
                            rect,
                            index,
                            kind: Kind::Terminal(id),
                            selected: Some(id),
                            pinned: None,
                            expandable: false,
                        });
                        lines.push(Line {
                            id,
                            rect,
                            split: None,
                            depth: 1,
                        });
                        at.y += rect.height + px(1.);
                    }
                    at.y += px(3.);
                }
            }
            at.y += px(3.);
        }
        self.lines = lines;
        at.y
    }

    fn project_icon(&self, row: &Place) -> Rect {
        let lead = if row.kind == Kind::Workspace {
            26.
        } else if row.expandable || row.kind == Kind::Project {
            18.
        } else {
            4.
        };
        Rect {
            x: row.rect.x + (lead * self.scale).round() as i32,
            width: (20. * self.scale).round() as i32,
            ..row.rect
        }
    }

    fn disclosure(&self, row: &Place) -> Rect {
        let px = |n: f64| (n * self.scale).round() as i32;
        Rect {
            x: row.rect.x + if row.kind == Kind::Workspace { px(8.) } else { 0 },
            width: px(18.),
            ..row.rect
        }
    }

    pub(super) fn project_terminal_at(&self, x: f64, y: f64) -> Option<u32> {
        self.place_at(x, y)?.selected
    }

    pub fn workspace_row_at(&self, x: f64, y: f64) -> bool {
        self.place_at(x, y).is_some_and(|row| matches!(row.kind, Kind::Workspace | Kind::Single))
    }

    pub(super) fn project_hover(&self, x: f64, y: f64) -> Option<(Rect, bool, bool)> {
        let row = self.place_at(x, y)?;
        Some((
            row.rect,
            self.add_tab_slot(row).is_some_and(|r| r.contains(x, y)),
            self.create_slot(row).is_some_and(|r| r.contains(x, y)),
        ))
    }

    fn create_slot(&self, row: &Place) -> Option<Rect> {
        let ws = &self.projects.workspaces[row.index];
        if !self.projects.ready
            || self.drag.is_some()
            || matches!(row.kind, Kind::Terminal(_))
            || !self.projects.named_workspaces && !ws.git
        {
            return None;
        }
        let side = (24. * self.scale).round() as i32;
        let pad = (row.rect.height - side) / 2;
        let end = row.rect.x + row.rect.width - pad;
        Some(Rect {
            x: end - side,
            y: row.rect.y + pad,
            width: side,
            height: side,
        })
    }

    fn create_button(&self, row: &Place) -> Option<Rect> {
        let active = row.selected.is_some() && row.selected == self.focus();
        let hovered = self.pointer.is_some_and(|(x, y)| row.rect.contains(x, y));
        (row.kind == Kind::Project || active && row.kind == Kind::Single || hovered)
            .then(|| self.create_slot(row))?
    }

    fn add_tab_button(&self, row: &Place) -> Option<Rect> {
        let (x, y) = self.pointer?;
        if !row.rect.contains(x, y) {
            return None;
        }
        self.add_tab_slot(row)
    }

    fn add_tab_slot(&self, row: &Place) -> Option<Rect> {
        if !self.projects.ready
            || row.selected.is_none()
            || self.drag.is_some()
            || matches!(row.kind, Kind::Terminal(_))
        {
            return None;
        }
        let size = (24. * self.scale).round() as i32;
        let pad = (row.rect.height - size) / 2;
        Some(Rect {
            x: self.create_slot(row).map_or(row.rect.x + row.rect.width - pad, |r| r.x) - size,
            y: row.rect.y + pad,
            width: size,
            height: size,
        })
    }

    pub(super) fn project_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let scale = self.scale;
        let px = |n: f64| (scale * n).round() as i32;
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        let accent = theme.accent();
        // Each level stands a little further in than the one it is in.
        let mut lead = 0.;
        for (i, row) in self.places.iter().enumerate() {
            let r = row.rect;
            match row.kind {
                Kind::Workspace => lead = 44.,
                Kind::Single => lead = 36.,
                Kind::Project | Kind::Terminal(_) => {}
            }
            let ws = &self.projects.workspaces[row.index];
            let current = row.selected.is_some() && row.selected == self.focus();
            let expanded = row.expandable && !self.projects.collapsed_tabs.contains(&ws.id);
            if current && expanded && r.y < self.list_bottom() {
                let bottom = self.places[i + 1..]
                    .iter()
                    .take_while(|next| next.index == row.index && matches!(next.kind, Kind::Terminal(_)))
                    .last()
                    .map_or(r.y + r.height, |last| last.rect.y + last.rect.height);
                if bottom > self.list_top() {
                    p.fill(
                        Rect {
                            height: bottom - r.y + px(2.),
                            ..r
                        },
                        7.,
                        c.group,
                    );
                }
            }
            if r.y + r.height <= self.list_top() || r.y >= self.list_bottom() {
                continue;
            }
            if let Kind::Terminal(id) = row.kind {
                let look = super::activity::Look {
                    lead,
                    letter: self.letter,
                    selected: self.selection() == Some(id),
                    hover: self.pointer.is_some_and(|(x, y)| r.contains(x, y)),
                    spin: self.spin,
                };
                self.tab_summary(id).draw(r, &look, theme, &mut p);
                continue;
            }
            let hover = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            let group = row.kind == Kind::Project;
            if current && !expanded {
                p.fill(r, 5., c.focus);
            } else if hover {
                p.fill(r, 5., c.group);
            }
            if group || row.expandable {
                let folded = if group {
                    self.projects.folded.contains(&ws.root)
                } else {
                    !expanded
                };
                let icon = if folded { Icon::Right } else { Icon::Down };
                p.icon(self.disclosure(row), icon, c.secondary);
            }
            let icon = if row.pinned.is_some() {
                Icon::Pin
            } else if row.kind == Kind::Workspace {
                if ws.git && ws.branch == ws.name { Icon::Branch } else { Icon::Workspace }
            } else {
                Icon::Folder
            };
            let slot = self.project_icon(row);
            p.icon(
                slot,
                icon,
                if current || row.pinned.is_some() {
                    accent
                } else {
                    c.secondary
                },
            );
            let x = slot.x + px(25.);
            let mut end = r.x + r.width - px(8.);
            if let Some(button) = self.create_button(row) {
                let lit = self.pointer.is_some_and(|(x, y)| button.contains(x, y));
                if lit {
                    p.fill(button, 4., c.tile);
                }
                p.icon(
                    button,
                    Icon::Plus,
                    if lit { c.label } else { c.secondary },
                );
                end = button.x - px(3.);
            }
            if !group {
                let add = self.add_tab_button(row);
                if let Some(button) = add {
                    let lit = self.pointer.is_some_and(|(x, y)| button.contains(x, y));
                    if lit {
                        p.fill(button, 4., c.tile);
                    }
                    p.icon(button, Icon::Prompt, if lit { c.label } else { c.secondary });
                    end = end.min(button.x - px(3.));
                }
                let attention = ws
                    .terminals
                    .iter()
                    .filter_map(|&id| self.status(id).map(|s| (id, s)))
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
                if !expanded && let Some((id, status @ (1..=4))) = attention {
                    end -= px(7.);
                    status_dot(
                        Rect {
                            x: end,
                            y: r.y + (r.height - px(7.)) / 2,
                            width: px(7.),
                            height: px(7.),
                        },
                        c.status[status],
                        self.guessed(id),
                        scale,
                        p.marks,
                    );
                    end -= px(5.);
                }
                if ws.terminals.len() > 1 && add.is_none() {
                    end -= px(20.);
                    p.text(
                        Rect {
                            x: end,
                            width: px(20.),
                            ..r
                        },
                        &ws.terminals.len().to_string(),
                        Style::Note,
                        Align::Center,
                        c.secondary,
                    );
                }
            }
            let title = if row.kind == Kind::Workspace {
                (ws.name.as_str(), 0)
            } else {
                (ws.project.as_str(), ws.shared_prefix)
            };
            let ink = if group || current || row.selected.is_some() {
                c.label
            } else {
                c.secondary
            };
            let style = if group || current { Style::Title } else { Style::Entry };
            let branch = if row.kind==Kind::Single {ws.branch.as_str()} else {""};
            super::activity::project_caption(&mut p, Rect {x, width:end-x, ..r},title,branch,style,ink,c.secondary);
        }
    }

    pub(super) fn describe_projects(&self, out: &mut String) {
        for row in &self.places {
            let ws = &self.projects.workspaces[row.index];
            let (key, title) = match row.kind {
                Kind::Terminal(id) => {
                    let status = self.status(id).map_or("terminal", |n| STATUSES[n]);
                    let detail = if self.status(id).is_some() || self.conversation(id) {
                        self.tab_summary(id).detail
                    } else {
                        String::new()
                    };
                    let _ = writeln!(
                        out,
                        "project-terminal {id} {} {status} {} {detail}",
                        row.rect,
                        self.pane_title(id)
                    );
                    continue;
                }
                Kind::Single => ("project-row", &ws.project),
                Kind::Workspace => ("workspace-row", &ws.name),
                Kind::Project => ("project-group", &ws.project),
            };
            if row.expandable {
                let _ = writeln!(out, "project-disclosure {title} {} {}", self.disclosure(row), ws.id);
            }
            if let Some(button) = self.add_tab_button(row) {
                let _ = writeln!(out, "project-add {title} {button} {}", ws.id);
            }
            if let Some(button) = self.create_button(row) {
                let key = if row.kind == Kind::Workspace {
                    "workspace-create"
                } else {
                    "project-create"
                };
                let _ = writeln!(out, "{key} {title} {button} {}", ws.id);
            }
            if let Some(id) = row.pinned {
                let _ = writeln!(out, "project-pin {id} {}", self.project_icon(row));
            }
            let _ = writeln!(
                out,
                "{key} {title} {} {} {}",
                row.rect,
                ws.id,
                row.selected.unwrap_or(0)
            );
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Target {
    Fold(String),
    ToggleTabs(String),
    NewWorkspace(String),
    NewInProject(String),
    Resume(String),
    AddTab(String),
    Pinned(u32),
}

impl Bar {
    pub fn project_target(&self, x: f64, y: f64) -> Option<Target> {
        let row = self.place_at(x, y)?;
        let ws = &self.projects.workspaces[row.index];
        if self.create_button(row).is_some_and(|r| r.contains(x, y)) {
            Some(if row.kind == Kind::Project {
                Target::NewInProject(ws.root.clone())
            } else {
                Target::NewWorkspace(ws.id.clone())
            })
        } else if row.expandable && self.disclosure(row).contains(x, y) {
            Some(Target::ToggleTabs(ws.id.clone()))
        } else if let Some(id) = row.pinned
            && self.project_icon(row).contains(x, y)
        {
            Some(Target::Pinned(id))
        } else if row.kind == Kind::Project {
            Some(Target::Fold(ws.root.clone()))
        } else if self.projects.ready && self.add_tab_button(row).is_some_and(|r| r.contains(x, y)) {
            Some(Target::AddTab(ws.id.clone()))
        } else {
            (self.projects.ready && row.selected.is_none()).then(|| Target::Resume(ws.id.clone()))
        }
    }

    pub(super) fn place_at(&self, x: f64, y: f64) -> Option<&Place> {
        if self.in_head(y) || y >= self.list_bottom() as f64 {
            return None;
        }
        self.places.iter().find(|place| place.rect.contains(x, y))
    }

    pub(super) fn project_tip(&self, x: f64, y: f64) -> Option<Cow<'_, str>> {
        if let Some(id) = self.tab_at(x, y) {
            return Some(self.pane_title(id));
        }
        let row = self.place_at(x, y)?;
        let ws = &self.projects.workspaces[row.index];
        Some(if let Kind::Terminal(id) = row.kind {
            Cow::Owned(self.tab_summary(id).tip())
        } else if self.create_button(row).is_some_and(|r| r.contains(x, y)) {
            Cow::Owned(if row.kind != Kind::Project && ws.linked() {
                format!("New workspace from {}", ws.name)
            } else {
                format!("New workspace in {}", ws.project)
            })
        } else if row.expandable && self.disclosure(row).contains(x, y) {
            Cow::Borrowed(if self.projects.collapsed_tabs.contains(&ws.id) {
                "Show tabs"
            } else {
                "Hide tabs"
            })
        } else if let Some(id) = row.pinned
            && self.project_icon(row).contains(x, y)
        {
            Cow::Owned(format!("Go to pinned terminal · {}", self.name(id)))
        } else if row.kind == Kind::Project {
            Cow::Borrowed(&ws.root)
        } else if self.add_tab_button(row).is_some_and(|r| r.contains(x, y)) {
            Cow::Owned(format!("New terminal in {} · {}", ws.name, ws.folder))
        } else if row.selected.is_none() {
            Cow::Owned(format!("Open a terminal in {}", ws.folder))
        } else if ws.branch.is_empty() {
            Cow::Borrowed(&ws.folder)
        } else {
            Cow::Owned(format!("{} · {}", ws.folder, ws.branch))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{app::sidebar::lock, layout::Node, wire::Facts};

    #[test]
    fn a_terminal_stands_further_in_than_the_row_it_belongs_to() {
        let told = Shared::default();
        let mut bar = Bar::new(told.clone());
        {
            let mut t = lock(&told);
            t.sidebar.rows = (1..=5).map(Node::Terminal).collect();
            t.facts.extend((1..=5).map(|id| (id, Facts { id, program: "zsh".into(), ..Facts::default() })));
            t.changed = true;
        }
        bar.take();
        // Two Terminals in a workspace of Orbit, and two in Atlas.
        let folders = [(1, "/Orbit"), (2, "/Orbit"), (3, "/Search"), (4, "/Atlas"), (5, "/Atlas")];
        bar.projects.preview(folders.into_iter().map(|(id, folder)| (id, id, folder.to_owned())));
        bar.projects.workspaces[1].root = "/Orbit".into();
        bar.lay_out((1000, 620), 1.);
        let marks = bar.marks(&Theme::named("dark").unwrap());
        let mut above = 0;
        let mut seen = Vec::new();
        for row in &bar.places {
            let inside = |mark: &Mark<'_>| match mark {
                Mark::Icon { icon, x, y, .. } if row.rect.contains(*x as f64, *y as f64) => {
                    (!matches!(icon, Icon::Right | Icon::Down | Icon::Plus)).then_some(*x)
                }
                _ => None,
            };
            let x = marks.iter().find_map(inside).expect("a row has an icon");
            match row.kind {
                Kind::Project => seen.push("project"),
                Kind::Terminal(_) => {
                    assert!(x >= above + 8, "{x} after {above}");
                    seen.push("terminal");
                    continue;
                }
                Kind::Workspace => seen.push("workspace"),
                Kind::Single => seen.push("single"),
            }
            above = x;
        }
        assert_eq!(seen, ["project", "workspace", "terminal", "terminal", "workspace", "single", "terminal", "terminal"]);
    }
}
