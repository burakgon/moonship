use super::form::Area;
use super::rows::Rows;
use super::{Action, Bar, Checkout, Issue, Page, Project, Running, TextField, Workspaces};
use crate::app::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{measure, visible},
    theme::{Rgb, Theme},
};
use std::fmt::Write;

pub(super) struct Scene {
    pub marks: Vec<Mark<'static>>,
    pub panel: Rect,
    pub list: Rect,
    pub height: i32,
    pub actions: Vec<Action>,
    pub field: Option<Rect>,
    pub cursor: Option<Rect>,
    hits: Vec<(Action, Rect)>,
}
impl Scene {
    pub fn hit(&self, x: f64, y: f64) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|(_, r)| r.contains(x, y))
            .map(|(a, _)| *a)
    }
    pub fn page(&self) -> usize {
        (self.list.height / self.height.max(1)).max(1) as usize
    }
    pub fn limit(&self) -> f64 {
        (self.actions.len() as f64 - self.list.height as f64 / self.height.max(1) as f64).max(0.)
    }
    pub fn describe(&self, id: u32, page: Page, problem: Option<Issue>) -> String {
        let mut out = format!("workspaces {id} {} {page:?}\n", self.panel);
        if let Some(e) = problem {
            let _ = writeln!(out, "workspace-error {e:?}");
        }
        for (a, rect) in &self.hits {
            let key = format!("{a:?}")
                .to_ascii_lowercase()
                .replace('(', " ")
                .replace(')', "");
            let _ = writeln!(out, "workspace {key} {rect}");
        }
        out
    }
}
pub(super) fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect {
        x,
        y,
        width: w.max(0),
        height: h.max(0),
    }
}
pub(super) fn branch(c: &Checkout) -> String {
    if !c.branch.is_empty() {
        visible(&c.branch)
    } else if c.head.is_empty() {
        "First commit".into()
    } else {
        format!("Detached · {}", &c.head[..9])
    }
}
pub(super) fn shorten(path: &str, p: &Project) -> String {
    let path = if let Some((home, _)) = p.destination.rsplit_once("/Moonship Workspaces/")
        && let Some(rel) = path.strip_prefix(home).filter(|s| s.starts_with('/'))
    {
        format!("~{rel}")
    } else {
        path.into()
    };
    visible(&path)
}
/// Favor the actual task name over repeated parent directories.
pub(in crate::app) fn compact_path(path: &str, width: i32, scale: f64) -> String {
    if width <= 0 {
        return String::new();
    }
    if measure(path, scale) <= width {
        return path.into();
    }
    let mut it = path.rsplit('/');
    let last = it.next().unwrap_or(path);
    let mut parts = vec![last];
    let mut text = format!("…/{last}");
    for p in it {
        parts.push(p);
        let next = format!(
            "…/{}",
            parts.iter().rev().copied().collect::<Vec<_>>().join("/")
        );
        if measure(&next, scale) > width {
            break;
        }
        text = next
    }
    if measure(&text, scale) > width {
        let mut s = String::new();
        for ch in last.chars().rev().take((width as usize).min(512)) {
            let next = format!("…{ch}{s}");
            if measure(&next, scale) > width {
                break;
            }
            s.insert(0, ch);
        }
        return format!("…{s}");
    }
    text
}

pub(super) struct Canvas<'a> {
    pub p: Paint<'a, 'static>,
    hits: &'a mut Vec<(Action, Rect)>,
    pub theme: &'a Theme,
    pub hover: Option<Action>,
    focus: Action,
    brand: Rgb,
}
impl Canvas<'_> {
    pub fn hit(&mut self, a: Action, r: Rect) {
        if r.width > 0 && r.height > 0 {
            self.hits.push((a, r))
        }
    }
    pub fn button(&mut self, a: Action, r: Rect, title: &str, primary: bool, enabled: bool) {
        let c = self.theme.chrome;
        let over = self.hover == Some(a) && enabled;
        let bg = if primary && enabled {
            tint(self.brand, if over { 216 } else { 255 })
        } else if over {
            c.tile
        } else {
            c.group
        };
        let text = if !enabled {
            c.secondary
        } else if primary {
            [255; 3]
        } else {
            c.label
        };
        self.p.fill(r, 9., bg);
        if self.focus == a {
            let outline = self.p.inset(r, -2., -2.);
            self.p.fill(outline, 10., tint(c.status[1], 74));
        }
        self.p.text(
            self.p.inset(r, 3., 0.),
            title,
            Style::Heading,
            Align::Center,
            text,
        );
        if enabled {
            self.hit(a, r)
        }
    }
    pub fn icon(&mut self, a: Action, r: Rect, i: Icon) {
        let c = self.theme.chrome;
        if self.hover == Some(a) {
            self.p.fill(r, 8., c.tile)
        }
        self.p.icon(r, i, c.secondary);
        self.hit(a, r)
    }
    pub fn entry(
        &mut self,
        r: Rect,
        a: Action,
        value: &TextField,
        prompt: &str,
    ) -> (Option<Rect>, Rect) {
        let c = self.theme.chrome;
        let scale = self.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let search = a == Action::Search;
        let focus = self.focus == a;
        self.p.fill(
            r,
            10.,
            if focus {
                tint(c.status[1], 184)
            } else {
                c.rule
            },
        );
        let inner = self.p.inset(r, 1., 1.);
        self.p.fill(inner, 9., tint(c.card, 255));
        self.p.fill(inner, 9., c.group);
        self.hit(a, r);
        let left = if search { px(34.) } else { px(12.) };
        if search {
            self.p.icon(
                Rect {
                    width: px(36.),
                    ..r
                },
                Icon::Search,
                c.secondary,
            )
        }
        let clear = search && !value.value.is_empty();
        let text = rect(
            r.x + left,
            r.y,
            r.width - left - px(if clear { 36. } else { 10. }),
            r.height,
        );
        let cursor = value.paint(&mut self.p, self.theme, text, focus, prompt);
        if clear {
            self.icon(
                Action::Clear,
                rect(
                    r.x + r.width - px(32.),
                    r.y + (r.height - px(26.)) / 2,
                    px(26.),
                    px(26.),
                ),
                Icon::Close,
            )
        }
        (cursor, text)
    }
    /// A value and, when there is a choice, the way to it.
    pub fn choice(&mut self, r: Rect, a: Action, name: &str, value: &str, icon: Icon, open: bool) {
        let c = self.theme.chrome;
        let scale = self.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let start = px(44.);
        let end = px(32.);
        self.p.fill(
            r,
            9.,
            if !open {
                tint(c.label, 8)
            } else if self.focus == a {
                tint(c.status[1], 48)
            } else if self.hover == Some(a) {
                c.tile
            } else {
                c.group
            },
        );
        self.p.icon(Rect { width: start, ..r }, icon, c.secondary);
        let w = (r.width / 3).min(px(104.));
        let title = rect(r.x + start, r.y, w, r.height);
        self.p
            .text(title, name, Style::Message, Align::Start, c.secondary);
        self.p.text(
            rect(title.x + w, r.y, r.width - start - w - end, r.height),
            value,
            Style::Heading,
            Align::End,
            if open { c.label } else { c.secondary },
        );
        if open {
            self.p.icon(rect(r.x + r.width - end, r.y, end, r.height), Icon::Down, c.secondary);
            self.hit(a, r)
        }
    }
}

impl Workspaces {
    pub(super) fn scene(
        &self,
        bar: &Bar,
        size: (usize, usize),
        scale: f64,
        theme: &Theme,
    ) -> Scene {
        use Action::*;
        let px = |n: f64| (n * scale).round() as i32;
        let c = theme.chrome;
        let live = self
            .project
            .as_ref()
            .map(|p| Running::read(p, bar))
            .unwrap_or_default();
        let actions = self.actions(bar, &live);
        let (w, h) = (size.0 as i32, size.1 as i32);
        let compact = h < px(430.);
        let narrow = w < px(480.);
        let gap = px(if compact || narrow { 10. } else { 20. });
        let browsing = self.page == Page::Browse;
        let form = self.page == Page::Create && !self.starting();
        let sharing = self.page == Page::Create && self.sharing();
        // Nothing but a word on what goes on: no rows yet, or no more.
        let ready = self.project.is_some() || self.saved() && matches!(self.page, Page::Projects | Page::Programs);
        let blank = self.starting() || !form && !browsing && (!ready || self.waits());
        let search = matches!(self.page, Page::List | Page::Bases | Page::Projects);
        let head = px(if compact { 54. } else { 74. });
        let input = if browsing {
            px(if compact { 86. } else { 96. })
        } else if search {
            px(if compact { 42. } else { 54. })
        } else {
            0
        };
        let foot = px(if compact { 54. } else { 70. });
        // The form and what is chosen for it keep one size, so the card does
        // not jump. Five programs fit without scrolling.
        let steady = self.saved() && !blank && !browsing && !matches!(self.page, Page::Sessions(_));
        let height = px(if compact { 48. } else if steady { 56. } else { 60. }).max(1);
        // Keep both the search field and the first result still while typing.
        let rows = match (&self.project, self.page) {
            (Some(p), Page::List) => p.checkouts.len(),
            (Some(p), Page::Bases) => p.bases.len(),
            _ => actions.len(),
        }
        .clamp(2, 6) as i32;
        let desired = if steady {
            px(434.)
        } else if blank {
            px(240.)
        } else if browsing {
            head + input + foot + 5 * height + px(8.)
        } else if form {
            px(390.)
        } else {
            head + input + foot + rows * height + px(8.)
        };
        let width = (w - gap * 2).clamp(0, px(608.));
        let high = (h - gap * 2).clamp(0, desired);
        let panel = rect((w - width) / 2, (h - high) / 2, width, high);
        let mut marks = vec![card::filled(rect(0, 0, w, h), 0., scale, [0, 0, 0, 90])];
        let mut hits = vec![];
        card::frame(panel, scale, theme, &mut marks);
        let mut t = Canvas {
            p: Paint {
                marks: &mut marks,
                scale,
            },
            hits: &mut hits,
            theme,
            hover: self.hover,
            focus: self.focus,
            brand: if theme.is_dark() {
                [52, 102, 210]
            } else {
                [34, 89, 190]
            },
        };
        let mut field = None;
        let mut cursor = None;
        let x = panel.x + gap;
        let end = panel.x + width - gap;
        let full = (end - x).max(0);
        let y = panel.y;
        let bottom = y + high - foot;
        let banner = if browsing && self.problem.is_some() {
            px(38.)
        } else {
            0
        };
        let list = rect(
            x,
            y + head + input + banner,
            full,
            bottom - y - head - input - banner,
        );
        let row = |y, h| rect(x, y, full, h);
        let project = self.project.as_ref();
        let close = rect(end - px(30.), y + (head - px(30.)) / 2, px(30.), px(30.));
        let heading = if self.starting() {
            "Opening workspace"
        } else {
            match self.page {
                Page::List => "Workspaces",
                Page::Browse => "Open folder",
                Page::Create => "New workspace",
                Page::Projects => "Project",
                Page::Bases => "Start from",
                Page::Programs => "Open with",
                Page::Sessions(_) => "Workspace sessions",
            }
        };
        let host = if self.connection.remote() {
            visible(self.connection.name())
        } else if cfg!(target_os = "macos") {
            "This Mac".into()
        } else {
            "This computer".into()
        };
        let place = if let (Page::Sessions(i), Some(p)) = (self.page, project) {
            p.checkouts.get(i).map(branch)
        } else if browsing || form && self.saved() {
            // The form has a row for the project.
            self.source.as_ref().and_then(|source| source.task.as_ref()).map(|task| task.link.clone())
        } else if let Some(source) = &self.source {
            Some(visible(&source.label)).filter(|_| self.page != Page::Projects)
        } else {
            project.map(|p| visible(&p.name))
        };
        let context = place.map_or_else(|| host.clone(), |place| format!("{place}   ·   {host}"));
        let icon = rect(x, y + (head - px(34.)) / 2, px(34.), px(34.));
        t.p.fill(icon, 11., tint(c.status[1], 32));
        t.p.icon(
            icon,
            if browsing || self.page == Page::Projects {
                Icon::Folder
            } else if sharing {
                Icon::Workspace
            } else {
                Icon::Branch
            },
            c.status[1],
        );
        let label = rect(x + px(46.), y + head / 2 - px(21.), full - px(82.), px(23.));
        t.p.text(label, heading, Style::Dialog, Align::Start, c.label);
        t.p.text(
            Rect {
                y: label.y + px(22.),
                height: px(18.),
                ..label
            },
            &context,
            Style::Note,
            Align::Start,
            c.secondary,
        );
        t.icon(Close, close, Icon::Close);
        let bh = px(if compact { 32. } else { 36. });
        let by = bottom + (foot - bh) / 2;
        let left = |w: f64| rect(x, by, px(w).min(full / 2 - px(4.)), bh);
        let right = |w: f64| {
            let width = px(w).min((full - px(106.)).max(full / 2 - px(4.)));
            rect(end - width, by, width, bh)
        };
        let rule = rect(x, bottom, full, px(0.5).max(1));
        t.p.fill(rule, 0., c.rule);

        if form {
            let area = Area {
                body: rect(x, y + head, full, bottom - y - head),
                foot: rect(x, by, full, bh),
                narrow,
            };
            let (caret, text) = self.form(&mut t, bar, &area);
            cursor = caret;
            field = Some(text);
        } else if browsing && !self.starting() {
            let h = px(if compact { 34. } else { 38. });
            let nav_y = y + head;
            let locked = self.pending.is_some();
            let up = !self.location.steps.is_empty();
            let nx = if narrow { px(62.) } else { px(96.) };
            let home = rect(x, nav_y, nx, h);
            let here = rect(x + nx + px(6.), nav_y, nx, h);
            t.button(Home, home, "Home", false, !locked);
            if self.id != 0 {
                t.button(Here, here, if narrow { "Current" } else { "This terminal" }, false, !locked);
            }
            if up {
                t.button(
                    Up,
                    rect(end - px(60.), nav_y, px(60.), h),
                    "↑  Up",
                    false,
                    !locked,
                )
            }
            let location = if self.location.here {
                self.folder.clone()
            } else {
                "~".into()
            };
            let short = if up {
                format!("{location}/{}", self.location.steps.join("/"))
            } else {
                location
            };
            let path = self.places.as_ref().map_or(short.clone(), |p| {
                if self.location.here {
                    p.path.clone()
                } else {
                    short.clone()
                }
            });
            let label_x = if self.id != 0 { here.x } else { home.x } + nx + px(9.);
            let space = end - label_x - px(if up { 68. } else { 2. });
            if !narrow {
                t.p.text(
                    rect(label_x, nav_y, space, h),
                    &compact_path(&visible(&path), space, scale),
                    Style::Code,
                    Align::Start,
                    c.secondary,
                );
            }
            let (caret, r) = t.entry(
                row(nav_y + h + px(8.), h),
                Search,
                &self.filter,
                "Filter folders",
            );
            if !locked {
                cursor = caret;
                field = Some(r)
            }
            let offset = (self.scroll.clamp(
                0.,
                (actions.len() as f64 - list.height as f64 / height as f64).max(0.),
            ) * height as f64)
                .round() as i32;
            if locked || actions.is_empty() {
                let msg = if locked {
                    "Reading folders…"
                } else if !self.filter.value.is_empty() {
                    "No matching folders"
                } else if self.places.is_none() {
                    "Choose a different location."
                } else {
                    "No subfolders"
                };
                t.p.text(list, msg, Style::Entry, Align::Center, c.secondary)
            } else if let Some(places) = &self.places
                && list.height > 0
            {
                let mut area = Rows {
                    t: &mut t,
                    p: None,
                    live: &live,
                    ui: self,
                    bar,
                    list,
                    offset,
                    height,
                };
                area.folders(&actions, places)
            }
            let open = right(if narrow { 130. } else { 152. });
            let label = if narrow {
                if self.saved() { "Choose" } else { "Open here" }
            } else if self.saved() {
                "Choose folder"
            } else {
                "Open in terminal"
            };
            t.button(
                Back,
                left(74.),
                if project.is_none() && !self.saved() { "Cancel" } else { "Back" },
                false,
                !locked || self.saved(),
            );
            t.button(
                OpenFolder,
                open,
                label,
                true,
                !locked && self.places.is_some(),
            );
            let info = rect(x + px(86.), by, open.x - x - px(94.), bh);
            let name = if narrow {
                compact_path(&visible(&path), info.width, scale)
            } else if self.places.as_ref().is_some_and(|p| p.limited) {
                "Showing the first folders".into()
            } else if self.places.as_ref().is_some_and(|p| p.git) {
                "Git project".into()
            } else if self.saved() {
                "Not a Git repository: its files are shared".into()
            } else {
                "Starts a terminal in this folder".into()
            };
            t.p.text(info, &name, Style::Message, Align::Start, c.secondary);
            if let Some(e) = self.problem {
                let y = y + head + input - px(4.);
                let toast = row(y, px(36.));
                t.p.fill(toast, 8., tint(c.card, 255));
                t.p.fill(toast, 8., tint(c.status[4], 32));
                t.p.text(
                    t.p.inset(toast, 8., 0.),
                    e.message(),
                    Style::Message,
                    Align::Start,
                    c.status[4],
                );
            }
        } else if blank {
            let area = rect(x, y + head, full, bottom - y - head);
            let msg = if self.starting() {
                "You can keep working while this opens."
            } else if self.pending.is_some() {
                "Looking for workspaces…"
            } else {
                self.problem.unwrap_or(Issue::Changed).message()
            };
            t.p.text(area, msg, Style::Entry, Align::Center, c.secondary);
            if self.pending.is_none() {
                t.button(Refresh, right(106.), "Refresh", true, true)
            }
            t.button(Close, left(100.), if self.starting() { "Hide" } else { "Close" }, false, true);
        } else {
            if search {
                let (value, prompt) = match self.page {
                    Page::List => (&self.query, "Find a branch, folder or terminal"),
                    Page::Projects => (&self.search, "Find a project"),
                    _ => (&self.search, "Find a local or remote branch"),
                };
                let (caret, r) = t.entry(
                    row(y + head, input - px(if compact { 8. } else { 14. })),
                    Search,
                    value,
                    prompt,
                );
                cursor = caret;
                field = Some(r);
            }
            let limit = (actions.len() as f64 - list.height as f64 / height as f64).max(0.);
            let offset = (self.scroll.clamp(0., limit) * height as f64).round() as i32;
            if actions.is_empty() {
                t.p.text(
                    list,
                    "No matches. Try a shorter name.",
                    Style::Entry,
                    Align::Center,
                    c.secondary,
                )
            }
            let mut area = Rows {
                t: &mut t,
                p: project,
                live: &live,
                ui: self,
                bar,
                list,
                offset,
                height,
            };
            area.draw(&actions);
            if let (Page::List, Some(project)) = (self.page, project) {
                let can_create = self.can_create(bar);
                t.button(Refresh, left(86.), "Refresh", false, true);
                if full >= px(308.) {
                    t.icon(Browse, rect(x + px(93.), by, bh, bh), Icon::Folder)
                }
                t.button(
                    New,
                    right(164.),
                    if !can_create && narrow {
                        "No commits yet"
                    } else if narrow {
                        "+ New"
                    } else {
                        "+  New workspace"
                    },
                    true,
                    can_create,
                );
                if full >= px(403.) {
                    t.button(
                        Files,
                        rect(x + px(140.), by, px(85.), bh),
                        "Open file",
                        false,
                        true,
                    );
                }
                if full >= px(578.) && self.problem.is_none() {
                    let msg = if !can_create {
                        "Make the first commit to begin".to_owned()
                    } else if project.checkouts.len() == 1 {
                        "Isolate a task in a new folder".into()
                    } else {
                        format!("{} workspaces", project.checkouts.len())
                    };
                    t.p.text(
                        rect(x + px(235.), by, full - px(410.), bh),
                        &msg,
                        Style::Note,
                        Align::Start,
                        c.secondary,
                    );
                }
            } else {
                t.button(Back, left(84.), "Back", false, true);
                let help = if matches!(self.page, Page::Sessions(_)) {
                    "Choose a session or start a new one"
                } else {
                    "↑ ↓   Navigate       ↵   Choose"
                };
                let mut room = rect(x + px(94.), by, full - px(94.), bh);
                if self.page == Page::Projects {
                    let add = right(132.);
                    t.button(Browse, add, "Open folder…", false, true);
                    room.width = add.x - room.x - px(12.);
                }
                if self.problem.is_none() && room.width >= px(200.) {
                    t.p.text(room, help, Style::Note, Align::End, c.secondary)
                }
            }
            if let Some(issue) = self.problem {
                let w = if self.page == Page::List {
                    full - px(310.)
                } else {
                    full - px(94.)
                };
                t.p.text(
                    rect(
                        x + px(if self.page == Page::List { 134. } else { 94. }),
                        by,
                        w,
                        bh,
                    ),
                    issue.message(),
                    Style::Note,
                    Align::Start,
                    c.status[4],
                )
            }
        }
        Scene {
            marks,
            panel,
            list,
            height,
            actions,
            field,
            cursor,
            hits,
        }
    }
}
