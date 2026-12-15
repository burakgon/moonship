use super::{Action, Bar, Checkout, Issue, Page, Project, Running, TextField, Workspaces, slug};
use crate::{
    agents::Agent,
    app::{
        card::{self, Paint, tint},
        glyphs::Style,
        icons::Icon,
        renderer::{Align, Mark},
        sidebar::Rect,
        text_field::{measure, visible},
        theme::{Rgb, Theme},
    },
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
fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect {
        x,
        y,
        width: w.max(0),
        height: h.max(0),
    }
}
fn branch(c: &Checkout) -> String {
    if !c.branch.is_empty() {
        visible(&c.branch)
    } else if c.head.is_empty() {
        "First commit".into()
    } else {
        format!("Detached · {}", &c.head[..9])
    }
}
fn program(p: &Project, i: usize) -> &'static str {
    if i == 0 {
        return "Terminal";
    }
    p.agents
        .get(i - 1)
        .and_then(|s| Agent::named(s))
        .map_or("Agent", Agent::title)
}
fn shorten(path: &str, p: &Project) -> String {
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

struct Canvas<'a> {
    p: Paint<'a, 'static>,
    hits: &'a mut Vec<(Action, Rect)>,
    theme: &'a Theme,
    hover: Option<Action>,
    focus: Action,
    brand: Rgb,
}
impl Canvas<'_> {
    fn hit(&mut self, a: Action, r: Rect) {
        if r.width > 0 && r.height > 0 {
            self.hits.push((a, r))
        }
    }
    fn button(&mut self, a: Action, r: Rect, title: &str, primary: bool, enabled: bool) {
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
    fn icon(&mut self, a: Action, r: Rect, i: Icon) {
        let c = self.theme.chrome;
        if self.hover == Some(a) {
            self.p.fill(r, 8., c.tile)
        }
        self.p.icon(r, i, c.secondary);
        self.hit(a, r)
    }
    fn entry(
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
    fn choice(&mut self, r: Rect, a: Action, name: &str, value: &str, icon: Icon) {
        let c = self.theme.chrome;
        let scale = self.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let start = px(44.);
        let end = px(32.);
        self.p.fill(
            r,
            9.,
            if self.focus == a {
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
            c.label,
        );
        self.p.icon(
            rect(r.x + r.width - end, r.y, end, r.height),
            Icon::Down,
            c.secondary,
        );
        self.hit(a, r)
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
        let actions = self.actions(&live);
        let (w, h) = (size.0 as i32, size.1 as i32);
        let compact = h < px(430.);
        let narrow = w < px(480.);
        let gap = px(if compact || narrow { 10. } else { 20. });
        let browsing = self.page == Page::Browse;
        let creating = self.page == Page::Create;
        let sharing = creating && self.sharing() && self.pending.is_none();
        let unborn = sharing && self.source.as_ref().is_some_and(|s| s.git);
        let search = matches!(self.page, Page::List | Page::Bases);
        let head = px(if compact { 54. } else { 74. });
        let input = if browsing {
            px(if compact { 86. } else { 96. })
        } else if search {
            px(if compact { 42. } else { 54. })
        } else {
            0
        };
        let foot = px(if compact { 54. } else { 70. });
        let height = px(if compact { 48. } else { 60. }).max(1);
        // Keep both the search field and the first result still while typing.
        let rows = match (&self.project, self.page) {
            (Some(p), Page::List) => p.checkouts.len(),
            (Some(p), Page::Bases) => p.bases.len(),
            _ => actions.len(),
        }
        .clamp(2, 6) as i32;
        let desired = if browsing && !self.starting() {
            head + input + foot + 5 * height + px(8.)
        } else if sharing {
            head + foot + px(if unborn { 186. } else { 144. })
        } else if self.pending.is_some() || self.project.is_none() {
            px(240.)
        } else if creating {
            px(416.)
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
        let context = if browsing {
            host
        } else if let (Page::Sessions(i), Some(p)) = (self.page, project)
            && let Some(item) = p.checkouts.get(i)
        {
            format!("{}   ·   {host}", branch(item))
        } else if let Some(source) = &self.source {
            if let Some(task) = &source.task {
                format!("{}   ·   {host}", task.link)
            } else {
                format!("{}   ·   {host}", visible(&source.label))
            }
        } else if let Some(p) = project {
            format!("{}   ·   {host}", visible(&p.name))
        } else {
            host
        };
        let icon = rect(x, y + (head - px(34.)) / 2, px(34.), px(34.));
        t.p.fill(icon, 11., tint(c.status[1], 32));
        t.p.icon(
            icon,
            if browsing { Icon::Folder } else if sharing { Icon::Workspace } else { Icon::Branch },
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

        if browsing && !self.starting() {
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
            let label_x = here.x + nx + px(9.);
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
                    list,
                    offset,
                    height,
                };
                area.folders(&actions, places)
            }
            let open = right(if narrow { 130. } else { 152. });
            let label = if narrow {
                "Open here"
            } else {
                "Open in terminal"
            };
            t.button(
                Back,
                left(74.),
                if project.is_none() { "Cancel" } else { "Back" },
                false,
                !locked,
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
        } else if sharing {
            let start = y + head;
            let room = bottom - start;
            let label = if room >= px(126.) { px(23.) } else { 0 };
            if label > 0 {
                t.p.text(row(start, label), "Workspace name", Style::Heading, Align::Start, c.label);
            }
            let title = row(start + label, (room / 3).clamp(px(24.), px(39.)));
            let (caret, r) = t.entry(title, Title, &self.title, "Workspace name");
            cursor = caret;
            field = Some(r);
            let first = title.y + title.height + px(5.);
            let issue = self.problem.or_else(|| self.shared_title().err());
            let hint = match issue {
                Some(Issue::Conflict) => "This workspace name is already in use.",
                Some(Issue::Invalid) => "Enter a short workspace name.",
                Some(Issue::Check) => "Check Projects before trying again.",
                Some(e) => e.message(),
                None => "Separate terminals, shared files.",
            };
            let line = ((bottom - first) / if unborn { 3 } else { 2 }).clamp(px(16.), px(30.));
            let ink = if issue.is_some() { c.status[4] } else { c.label };
            t.p.text(row(first, line), hint, Style::Entry, Align::Start, ink);
            let after = if unborn && room >= px(84.) {
                let refresh = rect(end - px(34.), first + line, px(34.), line);
                let tip = if narrow { "Commit first for a separate branch." } else { "Make the first commit to start a separate branch." };
                t.p.text(rect(x, first + line, full - px(38.), line), tip, Style::Message, Align::Start, c.secondary);
                t.icon(Refresh, refresh, Icon::Refresh);
                first + line * 2
            } else {
                first + line
            };
            if bottom - after >= px(17.) {
                let path = compact_path(&visible(&self.folder), full, scale);
                t.p.text(row(after, bottom - after), &path, Style::Code, Align::Start, c.secondary);
            }
            t.button(Back, left(84.), "Cancel", false, true);
            t.button(Create, right(172.), if full < px(252.) { "Create" } else { "Create workspace" }, true, issue.is_none());
        } else if self.pending.is_some() || project.is_none() {
            let area = rect(x, y + head, full, bottom - y - head);
            let msg = if self.starting() {
                "You can keep working while this opens."
            } else if self.pending.is_some() {
                "Looking for workspaces…"
            } else {
                self.problem.unwrap_or(Issue::NotRepo).message()
            };
            t.p.text(area, msg, Style::Entry, Align::Center, c.secondary);
            if self.pending.is_none() {
                if self.source.is_none() && self.problem == Some(Issue::NotRepo) {
                    t.button(Browse, right(150.), "Choose folder…", true, true)
                } else {
                    t.button(Refresh, right(106.), "Refresh", true, true)
                }
            }
            t.button(
                Close,
                left(100.),
                if self.starting() { "Hide" } else { "Close" },
                false,
                true,
            );
        } else if let Some(project) = project {
            if creating {
                let start = y + head;
                let room = bottom - start;
                let short = room < px(220.);
                let labelh = if short { 0 } else { px(22.) };
                let rh = ((room - labelh - px(if short { 50. } else { 60. })) / 3)
                    .clamp(px(22.), px(48.));
                let th = rh.min(px(39.));
                if !short {
                    t.p.text(
                        row(start, labelh),
                        "Workspace name",
                        Style::Heading,
                        Align::Start,
                        c.label,
                    )
                }
                let title = row(start + labelh, th);
                let (caret, r) = t.entry(title, Title, &self.title, "e.g. Improve checkout");
                cursor = caret;
                field = Some(r);
                let name = slug(&self.title.value);
                let desc = if name.is_empty() {
                    "Use a few words to name this task.".into()
                } else {
                    format!("New branch  ·  ms/{name}")
                };
                let top = title.y + th + px(if short { 22. } else { 35. });
                let pd = self.starting_point(project);
                t.p.text(
                    row(title.y + th, top - title.y - th),
                    &desc,
                    Style::Message,
                    Align::Start,
                    c.secondary,
                );
                t.choice(
                    row(top, rh),
                    Base,
                    "Start from",
                    &pd.map(|b| {
                        if b.name == "HEAD" || !narrow {
                            format!("{}   ·   {}", visible(&b.name), b.short)
                        } else {
                            visible(&b.name)
                        }
                    }).unwrap_or_else(|| "Choose a branch".into()),
                    Icon::Branch,
                );
                t.choice(
                    row(top + rh + px(5.), rh),
                    Program,
                    "Open with",
                    self.program_index(project).map_or("Choose a program", |i| program(project, i)),
                    if self.program.is_none() {
                        Icon::Prompt
                    } else {
                        Icon::Agent
                    },
                );
                let after = top + 2 * rh + px(6.);
                let issue = self.problem.or_else(|| {
                    if self.title.value.is_empty() {
                        None
                    } else {
                        self.valid_name().err()
                    }
                });
                let task = self.source.as_ref().and_then(|s| s.task.as_ref());
                let help = match (issue, task) {
                    (Some(Issue::Changed), _) if pd.is_none() => "This branch is no longer available. Choose another.",
                    (Some(issue), _) => issue.message(),
                    (_, Some(t)) if t.pr && narrow => "Local link only. The PR head won’t be fetched.",
                    (_, Some(t)) if t.pr => "Links locally and starts from the selected base without fetching the PR.",
                    (_, Some(_)) => "Links to this issue locally. GitHub stays unchanged.",
                    _ if narrow => "Local edits stay here.",
                    _ => "Starts from committed files. Your local edits stay here.",
                };
                if bottom - after >= px(20.) {
                    let place = bottom - after >= px(57.) && !name.is_empty() && issue.is_none();
                    t.p.text(
                        row(
                            after,
                            if place {
                                (bottom - after) / 2
                            } else {
                                bottom - after
                            },
                        ),
                        help,
                        Style::Message,
                        Align::Start,
                        if issue.is_some() {
                            c.status[4]
                        } else {
                            c.secondary
                        },
                    );
                    if place {
                        let dest = compact_path(
                            &shorten(&format!("{}/{}", project.destination, name), project),
                            full,
                            scale,
                        );
                        let top = after + (bottom - after) / 2;
                        t.p.text(
                            row(top - px(3.), bottom - top - px(4.)),
                            &dest,
                            Style::Code,
                            Align::Start,
                            c.secondary,
                        );
                    }
                }
                t.button(Back, left(84.), if self.source.is_some() { "Cancel" } else { "Back" }, false, true);
                t.button(
                    Create,
                    right(172.),
                    if full < px(252.) { "Create" } else { "Create workspace" },
                    true,
                    self.valid_name().is_ok(),
                );
            } else {
                if search {
                    let (value, prompt) = if self.page == Page::List {
                        (&self.query, "Find a branch, folder or terminal")
                    } else {
                        (&self.branch_query, "Find a local or remote branch")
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
                    p: Some(project),
                    live: &live,
                    ui: self,
                    list,
                    offset,
                    height,
                };
                area.draw(&actions);
                if self.page == Page::List {
                    let can_create = !project.bases.is_empty();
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
                    if self.problem.is_none() {
                        t.p.text(
                            rect(x + px(94.), by, full - px(94.), bh),
                            help,
                            Style::Note,
                            Align::End,
                            c.secondary,
                        )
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

struct Rows<'a, 'b> {
    t: &'a mut Canvas<'b>,
    p: Option<&'a Project>,
    live: &'a Running,
    ui: &'a Workspaces,
    list: Rect,
    offset: i32,
    height: i32,
}
impl Rows<'_, '_> {
    fn draw(&mut self, actions: &[Action]) {
        use Action::*;
        let t = &mut self.t;
        let c = t.theme.chrome;
        let scale = t.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let list = self.list;
        let full = list.width;
        let height = self.height;
        let narrow = full < px(440.);
        let total = actions.len() as i32 * height;
        let right = list.x + list.width - px(6.);
        let active = self.ui.at.min(actions.len().saturating_sub(1));
        let Some(p) = self.p else { return };
        if list.height == 0 {
            return;
        }
        t.p.marks.push(Mark::Clip(Some(list)));
        for (i, &a) in actions
            .iter()
            .enumerate()
            .skip((self.offset / height) as usize)
        {
            let top = list.y + i as i32 * height - self.offset;
            if top >= list.y + list.height {
                break;
            }
            let item = rect(list.x, top, right - list.x, height);
            let crop = |r: Rect| {
                let y = r.y.max(list.y);
                rect(
                    r.x,
                    y,
                    r.width,
                    (r.y + r.height).min(list.y + list.height) - y,
                )
            };
            let mut color = c.status[1];
            let mut extra = None;
            let (name, detail, icon, side): (String, String, Icon, String) = match a {
                Row(j) => {
                    let entry = &p.checkouts[j];
                    let rows = self.live.at(j);
                    let jump = self.live.first(j, self.ui.id);
                    let blocked = rows.iter().any(|s| s.waiting());
                    let working = rows.iter().any(|s| s.status == "working");
                    if entry.missing {
                        color = c.status[4]
                    } else if blocked {
                        color = c.status[2]
                    } else if working {
                        color = c.status[1]
                    } else if !rows.is_empty() {
                        color = if t.theme.is_dark() {
                            [98, 205, 153]
                        } else {
                            [21, 125, 80]
                        }
                    } else {
                        color = c.secondary
                    }
                    let info = if entry.missing {
                        "Missing".to_string()
                    } else if blocked {
                        "Needs you".into()
                    } else if entry.current && jump == Some(self.ui.id) {
                        "Current".into()
                    } else if rows.is_empty() {
                        "Open".into()
                    } else if rows.len() == 1 {
                        "Switch".into()
                    } else {
                        format!("{} sessions", rows.len())
                    };
                    if !entry.missing {
                        extra = Some(More(j))
                    }
                    let mut detail = compact_path(
                        &shorten(&entry.path, p),
                        full - px(if narrow {
                            184.
                        } else if entry.main || entry.locked {
                            285.
                        } else {
                            206.
                        }),
                        scale,
                    );
                    if narrow && entry.locked {
                        detail = "Locked".into()
                    } else if entry.locked {
                        detail = format!("Locked  ·  {detail}")
                    } else if entry.main && !narrow {
                        detail = format!("Main folder  ·  {detail}")
                    }
                    (branch(entry), detail, Icon::Branch, info)
                }
                Choose(j) => {
                    let b = &p.bases[j];
                    (
                        visible(&b.name),
                        format!("{}  ·  {}", b.detail, b.short),
                        Icon::Branch,
                        if self.ui.base.as_ref().map_or(j == 0, |(name, detail)| name == &b.name && detail == &b.detail) {
                            "Selected".into()
                        } else {
                            String::new()
                        },
                    )
                }
                Use(j) | Start(j) => {
                    let title = program(p, j);
                    let start = matches!(a, Start(_));
                    let detail = if start {
                        "Start a new session here"
                    } else if j == 0 {
                        "Open a shell in the new folder"
                    } else {
                        "Launch this agent in the new folder"
                    };
                    let status = if start {
                        "New"
                    } else if self.ui.program_index(p) == Some(j) {
                        "Selected"
                    } else {
                        ""
                    };
                    (
                        title.into(),
                        detail.into(),
                        if j == 0 { Icon::Prompt } else { Icon::Agent },
                        status.into(),
                    )
                }
                Select(id) => {
                    let Page::Sessions(j) = self.ui.page else {
                        continue;
                    };
                    let Some(s) = self.live.at(j).iter().find(|s| s.terminal == id) else {
                        continue;
                    };
                    let detail = match s.status.as_str() {
                        "blocked" => {
                            color = c.status[2];
                            "Waiting for you"
                        }
                        "working" => "Working",
                        "done" => "Finished",
                        "error" => "Needs attention",
                        _ => "Running session",
                    };
                    (
                        visible(&s.title),
                        detail.into(),
                        if s.status.is_empty() {
                            Icon::Prompt
                        } else {
                            Icon::Agent
                        },
                        if id == self.ui.id {
                            "Current"
                        } else {
                            "Switch"
                        }
                        .into(),
                    )
                }
                _ => continue,
            };
            let selected = self.ui.hover == Some(a) || extra.is_some() && self.ui.hover == extra;
            let focus = i == active;
            let band = t.p.inset(item, 0., 2.);
            if selected || focus {
                t.p.fill(
                    band,
                    10.,
                    if selected {
                        c.tile
                    } else {
                        tint(c.status[1], 23)
                    },
                )
            }
            let more = extra.map(|a| {
                (
                    a,
                    rect(
                        right - px(39.),
                        top + (height - px(32.)) / 2,
                        px(32.),
                        px(32.),
                    ),
                )
            });
            let back = more.map_or(right - px(13.), |(_, r)| r.x - px(6.));
            let status = if side.is_empty() || full < px(280.) {
                0
            } else if narrow {
                px(74.)
            } else {
                px(93.)
            };
            let tile = rect(
                item.x + px(10.),
                top + (height - px(31.)) / 2,
                px(31.),
                px(31.),
            );
            t.p.fill(tile, 9., tint(color, 30));
            t.p.icon(tile, icon, color);
            let lead = tile.x + tile.width + px(11.);
            let title = rect(
                lead,
                top + (height - px(37.)) / 2,
                back - lead - status,
                px(19.),
            );
            t.p.text(title, &name, Style::Heading, Align::Start, c.label);
            t.p.text(
                Rect {
                    y: title.y + px(19.),
                    height: px(17.),
                    ..title
                },
                &detail,
                Style::Note,
                Align::Start,
                c.secondary,
            );
            if status > 0 {
                t.p.text(
                    rect(back - status, top, status, height),
                    &side,
                    Style::Caption,
                    Align::End,
                    color,
                )
            }
            let end = more.map_or(right, |(_, r)| r.x);
            t.hit(
                a,
                crop(Rect {
                    width: end - item.x,
                    ..item
                }),
            );
            if let Some((button, r)) = more {
                if t.hover == Some(button) {
                    t.p.fill(r, 8., tint(c.label, 26))
                }
                t.p.icon(r, Icon::More, c.label);
                t.hit(button, crop(r))
            }
        }
        t.p.marks.push(Mark::Clip(None));
        if total > list.height {
            let high = (list.height as f64 * list.height as f64 / total as f64).round() as i32;
            let high = high.max(px(18.)).min(list.height);
            let y = list.y
                + (self.offset as f64 * (list.height - high) as f64 / (total - list.height) as f64)
                    .round() as i32;
            t.p.fill(
                rect(right + px(3.), y, px(3.), high),
                2.,
                tint(c.secondary, 102),
            )
        }
    }
}

impl Rows<'_, '_> {
    fn folders(&mut self, actions: &[Action], places: &super::Folders) {
        let list = self.list;
        let t = &mut self.t;
        let c = t.theme.chrome;
        let scale = t.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let height = self.height;
        t.p.marks.push(Mark::Clip(Some(list)));
        for (i, &a) in actions
            .iter()
            .enumerate()
            .skip((self.offset / height) as usize)
        {
            let y = list.y + i as i32 * height - self.offset;
            if y >= list.y + list.height {
                break;
            }
            let Action::Folder(index) = a else { continue };
            let (name, project) = &places.items[index];
            let r = rect(list.x, y, list.width - px(5.), height);
            let row = t.p.inset(r, 0., 2.);
            let hit = rect(
                r.x,
                y.max(list.y),
                r.width,
                (y + height).min(list.y + list.height) - y.max(list.y),
            );
            if t.hover == Some(a) || self.ui.at == i {
                t.p.fill(
                    row,
                    9.,
                    if t.hover == Some(a) {
                        c.tile
                    } else {
                        tint(c.status[1], 24)
                    },
                )
            }
            let icon = rect(r.x + px(8.), y + (height - px(32.)) / 2, px(32.), px(32.));
            let color = if *project && t.theme.is_dark() {
                [128, 206, 173]
            } else if *project {
                [31, 112, 91]
            } else {
                c.status[1]
            };
            t.p.fill(icon, 9., tint(color, 26));
            t.p.icon(
                icon,
                if *project { Icon::Branch } else { Icon::Folder },
                color,
            );
            let w = if *project { px(80.) } else { 0 };
            t.p.text(
                rect(r.x + px(51.), y, r.width - px(86.) - w, height),
                &visible(name),
                Style::Heading,
                Align::Start,
                c.label,
            );
            if *project {
                t.p.text(
                    rect(r.x + r.width - w - px(38.), y, w, height),
                    "Git project",
                    Style::Note,
                    Align::End,
                    color,
                )
            }
            t.p.icon(
                rect(r.x + r.width - px(30.), y, px(24.), height),
                Icon::Right,
                c.secondary,
            );
            t.hit(a, hit);
        }
        t.p.marks.push(Mark::Clip(None));
        let total = actions.len() as f64 * height as f64;
        if total > list.height as f64 {
            let high = ((list.height as f64).powi(2) / total).round() as i32;
            let high = high.max(px(18.)).min(list.height);
            let y = list.y
                + (self.offset as f64 * (list.height - high) as f64 / (total - list.height as f64))
                    .round() as i32;
            t.p.fill(
                rect(list.x + list.width - px(3.), y, px(3.), high),
                2.,
                tint(c.secondary, 102),
            )
        }
    }
}
