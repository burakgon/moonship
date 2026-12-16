use super::*;
use crate::app::{card, multiline, theme::Rgb};
use std::fmt::Write as _;

pub(in super::super) struct Scene {
    pub area: Rect,
    pub scale: f64,
    pub marks: Vec<Mark<'static>>,
    pub description: String,
    pub(super) hits: Vec<(Action, Rect)>,
    pub lanes: Vec<(usize, Rect)>,
    pub cursor: Option<Rect>,
    pub query: Option<Rect>,
    pub editor: Option<Rect>,
    pub history: Option<(Rect, f64)>,
    pub name: Option<Rect>,
    pub max_scroll: f64,
    pub scroll_regions: Vec<(Rect, usize, f64)>,
}

pub(super) fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width: width.max(0),
        height: height.max(0),
    }
}

impl Scene {
    pub fn new(area: Rect, scale: f64) -> Self {
        Self {
            area,
            scale,
            marks: vec![],
            description: String::new(),
            hits: vec![],
            lanes: vec![],
            history: None,
            editor: None,
            name: None,
            query: None,
            cursor: None,
            max_scroll: 0.,
            scroll_regions: vec![],
        }
    }
    pub fn draw(self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(r) = self.cursor {
            view.set_text_cursor(
                r.x.max(0) as usize,
                r.y.max(0) as usize,
                r.width as usize,
                r.height as usize,
            );
        }
        over.extend(self.marks);
    }
    pub(super) fn hit(&self, x: f64, y: f64) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find_map(|(a, r)| r.contains(x, y).then(|| a.clone()))
    }
    pub fn paint(&mut self) -> Paint<'_, 'static> {
        Paint {
            marks: &mut self.marks,
            scale: self.scale,
        }
    }

    pub fn tag(&mut self, key: &str, r: Rect) {
        let _ = writeln!(self.description, "{key} {r}");
    }

    pub(super) fn control(&mut self, key: &str, r: Rect, a: Action) {
        self.tag(key, r);
        self.hits.push((a, r));
    }

    pub(super) fn scrollbar(&mut self, theme: &Theme, clip: Rect, content: i32, offset: i32) {
        let mut p = self.paint();
        let max = content - clip.height;
        if max <= 0 || clip.height <= p.px(24.) {
            return;
        }
        let thumb = (f64::from(clip.height).powi(2) / f64::from(content)).round() as i32;
        let thumb = thumb.clamp(p.px(20.), clip.height);
        let fraction = f64::from(offset.clamp(0, max)) / f64::from(max);
        let y = clip.y + (fraction * f64::from(clip.height - thumb)).round() as i32;
        let side = p.px(2.);
        p.fill(rect(clip.x + clip.width - side, y, side, thumb), 1., tint(theme.chrome.secondary, 96));
    }

    pub(super) fn empty_state(
        &mut self,
        pages: &Pages,
        theme: &Theme,
        area: Rect,
        (icon, heading, detail): (Icon, &str, &str),
        button: Option<(&str, &str, Action)>,
    ) {
        let scale = self.scale;
        let px = |n: f64| (scale * n).round() as i32;
        let c = &theme.chrome;
        let middle = area.x + area.width / 2;
        let button = button.filter(|_| area.height >= px(76.));
        let footer = if button.is_some() { px(46.) } else { 0 };
        let width = area.width.min(px(388.));
        let line = px(19.).max(1);
        let room = ((area.height - footer - px(30.)) / line).clamp(0, 3);
        let lines = multiline::wrap(detail, f64::from(width) / scale, multiline::width);
        let lines = &lines[..lines.len().min(room as usize)];
        let content = px(30.) + lines.len() as i32 * line + footer;
        let icon_area = if area.height >= content + px(60.) { px(54.) } else { 0 };
        let mut y = area.y + (area.height - content - icon_area).max(0) / 2;
        let mut p = self.paint();
        if icon_area > 0 {
            let r = rect(middle - px(20.), y, px(40.), px(40.));
            let ink = if icon == Icon::Problem { theme.status_label("error") } else { theme.accent() };
            p.fill(r, 11., tint(ink, 32));
            p.icon(r, icon, ink);
            y += icon_area;
        }
        p.text(rect(area.x, y, area.width, px(26.)), heading, Style::Dialog, Align::Center, c.label);
        y += px(30.);
        for range in lines {
            p.text(
                rect(middle - width / 2, y, width, line), detail[range.clone()].trim(),
                Style::Message, Align::Center, c.secondary,
            );
            y += line;
        }
        if let Some((tag, label, action)) = button {
            let w = px(144.).min(area.width);
            let r = rect(middle - w / 2, y + px(14.), w, px(32.));
            let hover = pages.hover.as_ref() == Some(&action);
            p.fill(r, 7., tint(theme.accent(), if hover { 60 } else { 36 }));
            p.text(r, label, Style::Heading, Align::Center, theme.accent());
            self.control(tag, r, action);
        }
    }

    pub(super) fn no_matches(&mut self, pages: &Pages, theme: &Theme, area: Rect, heading: &str) {
        self.empty_state(
            pages, theme, area,
            (Icon::Search, heading, "Try a shorter search or clear your filters."),
            Some(("page reset", "Clear filters", Action::ResetFilters)),
        );
    }

    pub fn build(&mut self, pages: &Pages, tool: Tool, bar: &Bar, computer: &Connection, theme: &Theme) {
        let area = self.area;
        let scale = self.scale;
        let px = |n: f64| (scale * n).round() as i32;
        let c = &theme.chrome;
        self.marks.push(card::filled(area, 0., scale, tint(c.window, 255)));
        self.marks.push(card::filled(area, 6., scale, tint(c.card, 255)));
        self.marks.push(Mark::Clip(Some(area)));
        let compact = area.width < px(570.);
        let short = area.height < px(if tool == Tool::Bots { 268. } else { 348. });
        let gap = px(if short {
            5.
        } else if compact {
            10.
        } else {
            16.
        });
        let title = match tool {
            Tool::Bots if short && pages.bots.form.is_some() => "Bot details",
            Tool::Board if area.width < px(355.) => "Board",
            Tool::Board => "Workspace board",
            Tool::Tasks => "GitHub tasks",
            _ => tool.label(),
        };
        let host = if computer.remote() {
            computer.name()
        } else if cfg!(target_os = "macos") {
            "This Mac"
        } else {
            "This computer"
        };
        let line = px(0.5).max(1);
        let header = rect(
            area.x + gap,
            area.y,
            area.width - 2 * gap,
            px(if short { 34. } else { 50. }),
        );
        let end = header.x + header.width;
        let close = rect(
            end - px(26.),
            header.y + (header.height - px(26.)) / 2,
            px(26.),
            px(26.),
        );
        let refresh = Rect {
            x: close.x - px(34.),
            ..close
        };
        let can_add = bar.projects.ready
            && !bar.projects.workspaces.is_empty()
            && (tool == Tool::Board
                || tool == Tool::Bots && pages.bots.form.is_none() && bots::Bots::can_create(bar));
        for (button, key, r, icon) in [
            (Action::Close, "page close", close, Icon::Close),
            (Action::Refresh, "page refresh", refresh, Icon::Refresh),
        ] {
            self.control(key, r, button.clone());
            let mut p = self.paint();
            if pages.hover.as_ref() == Some(&button) {
                p.fill(r, 5., c.tile);
            }
            p.icon(r, icon, c.secondary);
        }
        // A board creates a workspace. Opening a folder is a different
        // action, including for a selected card with no Git checkout.
        let mut add = refresh;
        if can_add {
            if tool == Tool::Board {
                let wide = header.width >= px(512.);
                let width = px(if wide { 108. } else { 28. });
                add = Rect { x: add.x - px(7.) - width, width, ..close };
                self.control("page open-folder", add, Action::OpenFolder);
                if pages.hover == Some(Action::OpenFolder) {
                    self.paint().fill(add, 5., c.tile);
                }
                self.paint().icon(Rect { width: px(28.), ..add }, Icon::Folder, c.secondary);
                if wide {
                    self.paint().text(
                        Rect { x: add.x + px(27.), width: width - px(27.), ..add },
                        "Open folder", Style::Message, Align::Start, c.label,
                    );
                }
            }
            let small = header.width < px(if tool == Tool::Board { 411. } else { 264. });
            let (label, width) = match (small, tool) {
                (true, _) => ("New", 62.),
                (false, Tool::Board) => ("New workspace", 138.),
                _ => ("New bot", 90.),
            };
            let width = px(width);
            add = Rect { x: add.x - px(8.) - width, width, ..close };
            let (key, button) = match (tool, &pages.selected) {
                (Tool::Board, Some(id)) => ("board new", Action::NewWorkspace(id.clone())),
                _ => ("page add", Action::Add),
            };
            let over = pages.hover.as_ref() == Some(&button);
            self.control(key, add, button);
            let mut p = self.paint();
            let ink = theme.accent();
            p.fill(add, 6., tint(ink, if over { 60 } else { 32 }));
            p.icon(Rect { width: px(28.), ..add }, Icon::Plus, ink);
            p.text(
                Rect { x: add.x + px(26.), width: width - px(26.), ..add },
                label, Style::Title, Align::Start, ink,
            );
        }
        let width = (add.x - header.x - px(8.)).min(px(match tool {
            Tool::Bots if short => 96.,
            Tool::Bots => 62.,
            Tool::Tasks => 124.,
            Tool::Board if area.width < px(355.) => 62.,
            Tool::Board if compact => 136.,
            _ => 174.,
        }));
        self.paint().text(
            Rect { width, ..header },
            title,
            if compact { Style::Title } else { Style::Dialog },
            Align::Start,
            c.label,
        );
        if !compact || tool != Tool::Board || computer.remote() {
            let mut host = host.to_owned();
            if tool == Tool::Tasks {
                let scope = pages.tasks.subtitle(bar);
                if !scope.is_empty() {
                    host = if computer.remote() {
                        format!("{host} · {scope}")
                    } else if compact {
                        scope
                    } else {
                        format!("{scope} · {host}")
                    };
                }
            }
            let x = header.x + width + px(6.);
            let width = (add.x - x - px(6.)).max(0);
            let selectable = tool == Tool::Tasks
                && bar.projects.ready
                && !bar.projects.workspaces.is_empty()
                && !pages.pending.as_ref().is_some_and(|r| !matches!(r.job, Job::Tasks));
            if selectable && width > px(32.) {
                let picker = rect(
                    x,
                    header.y + (header.height - px(27.)) / 2,
                    width.min(px(396.)),
                    px(27.),
                );
                self.control("task workspace", picker, Action::ChooseWorkspace);
                if pages.hover == Some(Action::ChooseWorkspace) {
                    self.paint().fill(picker, 5., c.group);
                }
                self.paint().text(
                    Rect {
                        width: px(20.),
                        ..picker
                    },
                    if pages.tasks.picking() { "‹" } else { "⌄" },
                    Style::Title,
                    Align::Center,
                    c.secondary,
                );
                self.paint().text(
                    Rect {
                        x: x + px(21.),
                        width: picker.width - px(21.),
                        ..picker
                    },
                    &host,
                    Style::Message,
                    Align::Start,
                    c.secondary,
                );
            } else {
                self.paint().text(
                    Rect { x, width, ..header },
                    &host,
                    Style::Message,
                    Align::Start,
                    c.secondary,
                );
            }
        }
        let top = area.y + header.height;
        self.paint().fill(rect(area.x, top, area.width, line), 0., c.rule);
        if !bar.projects.ready {
            let r = rect(header.x, top, header.width, (area.height - header.height).max(1));
            if let Some(reason) = &bar.projects.error && !bar.projects.busy() {
                self.empty_state(
                    pages, theme, r, (Icon::Problem, "Couldn’t load projects", reason),
                    Some(("page retry", "Try again", Action::Retry)),
                );
            } else {
                self.empty_state(pages, theme, r, (Icon::Projects, "Loading projects…", host), None);
            }
            self.marks.push(Mark::Clip(None));
            return;
        }
        let notice = pages.notice.as_deref().or(bar.projects.error.as_deref());
        let busy = pages
            .pending
            .as_ref()
            .is_some_and(|r| !matches!(r.job, Job::Bot(bots::Change::History(_))));
        let tasks_message = tool == Tool::Tasks && pages.tasks.empty() && bar.projects.error.is_none();
        let footer = if !tasks_message && (notice.is_some() || busy) {
            px(if short { 23. } else { 34. })
        } else {
            gap
        };
        let full = rect(header.x, top + gap, header.width, area.y + area.height - top - gap - footer);
        if bar.projects.workspaces.is_empty() && !(tool == Tool::Bots && pages.bots.form.is_some()) {
            let copy = match tool {
                Tool::Tasks => (
                    Icon::Tasks,
                    "Open a GitHub project",
                    "Choose a folder with a github.com origin to see issues and pull requests.",
                ),
                Tool::Bots => (
                    Icon::Bot,
                    "Choose a folder for your bots",
                    "Bots use the files in a saved workspace on this computer.",
                ),
                _ => (
                    Icon::Board,
                    "Add your first workspace",
                    "Open any folder to add it to this board. Your workspace stays here when you close its last tab.",
                ),
            };
            self.empty_state(pages, theme, full, copy, Some(("page open-folder", "Open folder", Action::OpenFolder)));
        } else if tool == Tool::Bots {
            self.bots(pages, bar, theme, full);
        } else {
            let field = rect(header.x, top + px(if short { 4. } else { 10. }), header.width, px(28.));
            let tab = px(if compact { 45. } else { 61. });
            let mut limit = end;
            if header.width >= px(610.) && !pages.tasks.picking() {
                for (show_list, title, key) in [(true, "List", "board list"), (false, "Board", "board grid")] {
                    limit -= tab;
                    let r = Rect {
                        x: limit,
                        width: tab,
                        ..field
                    };
                    let a = Action::List(show_list);
                    self.control(key, r, a.clone());
                    let mut p = self.paint();
                    if pages.presentation().list == show_list {
                        p.fill(r, 5., tint(theme.accent(), 36));
                    } else if pages.hover.as_ref() == Some(&a) {
                        p.fill(r, 5., c.group);
                    }
                    p.text(
                        r,
                        title,
                        Style::Message,
                        Align::Center,
                        if pages.presentation().list == show_list {
                            theme.accent()
                        } else {
                            c.secondary
                        },
                    );
                }
            }
            if tool == Tool::Board && bar.focus().and_then(|id| bar.projects.workspace(id)).is_some() {
                let width = px(if compact { 31. } else { 126. });
                limit -= width + if !compact && limit != end { px(16.) } else { 0 };
                let r = Rect {
                    x: limit,
                    width,
                    ..field
                };
                self.control("board scope", r, Action::Scope);
                let mut p = self.paint();
                if pages.scoped || pages.hover == Some(Action::Scope) {
                    p.fill(r, 5., if pages.scoped { tint(theme.accent(), 32) } else { c.group });
                }
                let ink = if pages.scoped { theme.accent() } else { c.secondary };
                if compact {
                    p.icon(r, if pages.scoped { Icon::Folder } else { Icon::Projects }, ink);
                } else {
                    let title = if pages.scoped { "Current project" } else { "All projects" };
                    p.text(r, title, Style::Message, Align::Center, ink);
                }
            }
            let mut search_x = field.x;
            if pages.from_board.is_some() {
                let r = Rect { width: px(if compact { 63. } else { 116. }), ..field };
                self.control("task back", r, Action::BackToBoard);
                let mut p = self.paint();
                let hover = pages.hover == Some(Action::BackToBoard);
                p.fill(r, 6., if hover { c.focus } else { c.group });
                p.text(
                    r, if compact { "‹ Board" } else { "‹ Back to board" },
                    Style::Message, Align::Center, theme.accent(),
                );
                search_x += r.width + px(8.);
            }
            let search = Rect {
                x: search_x,
                width: (limit - search_x - if limit == end { 0 } else { px(10.) }).min(px(if compact { 470. } else { 334. })),
                ..field
            };
            if search.width >= px(76.) {
                self.control("board query", search, Action::Query);
                let mut p = self.paint();
                p.fill(search, 6., if pages.editing { c.tile } else { c.group });
                p.icon(
                    Rect {
                        width: px(28.),
                        ..search
                    },
                    Icon::Search,
                    c.secondary,
                );
                let text = Rect {
                    x: search.x + px(28.),
                    width: search.width - px(34.),
                    ..search
                };
                self.cursor = pages.search.paint(
                    &mut p,
                    theme,
                    text,
                    pages.editing,
                    if tool == Tool::Tasks && !pages.tasks.picking() {
                        "Filter issues and pull requests"
                    } else {
                        "Filter workspaces"
                    },
                );
                self.query = Some(text);
            }
            let y = field.y + field.height + px(if short { 5. } else { 12. });

            let body = rect(field.x, y, header.width, area.y + area.height - y - footer);
            if tool == Tool::Tasks {
                self.tasks(pages, bar, theme, body, host);
            } else {
                self.board(pages, bar, theme, body);
            }
        }
        if footer > gap {
            let r = rect(header.x, area.y + area.height - footer, header.width, footer);
            self.paint().text(
                r,
                notice.unwrap_or(if pages.pending.as_ref().is_some_and(|r| matches!(r.job, Job::Tasks)) {
                    "Loading GitHub tasks…"
                } else {
                    "Saving…"
                }),
                Style::Message,
                Align::Start,
                if notice.is_some() {
                    theme.status_label("error")
                } else {
                    c.secondary
                },
            );
        }
        if let Some(action) = &pages.keyboard
            && let Some(&(_, r)) = self.hits.iter().find(|(a, _)| a == action)
        {
            self.tag("page-focus action", r);
            self.paint().fill(
                rect(r.x + px(2.), r.y + r.height - px(2.), r.width - px(4.), px(2.)),
                1.,
                tint(theme.accent(), 255),
            );
        }
        self.marks.push(Mark::Clip(None));
    }
}

pub(super) struct Card<'a> {
    pub icon: Icon,
    pub captions: Captions<'a>,
    pub detail: String,
    pub color: Rgb,
    pub active: bool,
    pub lane: &'a str,
    pub action: Action,
    pub shortcut: Option<Shortcut>,
    pub tag: String,
    pub extra: String,
}

pub(super) enum Captions<'a> {
    Plain(&'a str, String),
    /// And where its project is, or the branch it has.
    Workspace(&'a Workspace, String),
    Picker(&'a Workspace, String),
}

impl Captions<'_> {
    // Branch names often repeat across repositories. Reserve room for
    // the issue number without losing the distinguishing project text.
    fn fit(&self, width: f64) -> (Cow<'_, str>, Cow<'_, str>, &str) {
        let (ws, place) = match self {
            Self::Plain(title, info) => return (Cow::Borrowed(title), Cow::Borrowed(info), ""),
            Self::Picker(ws, path) => {
                let room = ((width - 5.) / 7.8) as usize;
                return (projects::project_name(&ws.project, ws.shared_prefix, room), Cow::Borrowed(path), "");
            }
            Self::Workspace(ws, place) => (*ws, place),
        };
        let room = ((width - 5.) / 6.8) as usize;
        let link = if projects::cells(&ws.project) + projects::cells(&ws.issue) + 3 <= room {
            &ws.issue
        } else {
            ws.issue.rfind('#').map_or(ws.issue.as_str(), |at| &ws.issue[at..])
        };
        let space = if link.is_empty() { room } else { room.saturating_sub(link.len() + 2) };
        // Every project has a "main". Its own folder goes by its name.
        if ws.main() {
            let title = projects::project_name(&ws.project, ws.shared_prefix, ((width - 5.) / 7.8) as usize);
            return (title, Cow::Borrowed(place), link);
        }
        let project = projects::project_name(&ws.project, ws.shared_prefix, space);
        (Cow::Borrowed(&ws.name), project, link)
    }
}

pub(super) struct Shortcut {
    pub tag: String,
    pub title: &'static str,
    pub action: Action,
}

impl Scene {
    pub(super) fn cards(
        &mut self,
        pages: &Pages,
        theme: &Theme,
        area: Rect,
        labels: &[(&str, &str); 4],
        work: Vec<Card<'_>>,
    ) {
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let c = &theme.chrome;
        let bottom = area.y + area.height;
        let kind = if pages.active == Some(Tool::Tasks) {
            "task"
        } else {
            "board"
        };
        let presentation = pages.presentation();
        let grid = !presentation.list && !pages.tasks.picking() && area.width >= px(610.) && area.height >= px(104.);
        presentation.columns.set(grid);
        let columns = if grid { 4 } else { 1 };
        let gap = px(9.);
        let width = (area.width - gap * (columns - 1)) / columns;
        let colors = [c.secondary, theme.accent(), c.status[2], c.status[3]];
        let step = px(if grid { 92. } else { 56. });
        let row_height = step - px(7.);
        for lane in 0..columns {
            let column = lane as usize;
            let x = area.x + lane * (width + gap);
            let col = rect(x, area.y, width, bottom - area.y - px(6.));
            let mut y = area.y;
            let stage = labels[column];
            if grid {
                self.tag(&format!("{kind}-column {}", stage.0), col);
                self.lanes.push((column, col));
                let count = work.iter().filter(|ws| ws.lane == stage.0).count();
                let mut p = self.paint();
                p.fill(
                    col,
                    6.,
                    if pages.drag == Some(column) {
                        tint(colors[column], 32)
                    } else {
                        c.group
                    },
                );
                p.fill(
                    rect(x + px(10.), y + px(14.), px(7.), px(7.)),
                    3.5,
                    tint(colors[column], 255),
                );
                p.text(
                    rect(x + px(24.), y, width - px(58.), px(35.)),
                    stage.1,
                    Style::Title,
                    Align::Start,
                    c.label,
                );
                p.text(
                    rect(x + width - px(36.), y, px(26.), px(35.)),
                    &count.to_string(),
                    Style::Note,
                    Align::End,
                    c.secondary,
                );
                y += px(36.);
            }
            let clip = rect(x, y, width, (col.y + col.height - y).max(0));
            self.marks.push(Mark::Clip(Some(clip)));
            let items = || work.iter().filter(|w| !grid || w.lane == stage.0);
            let content_height = step * items().count() as i32;
            let index = if grid { column } else { labels.len() };
            let max = (content_height - clip.height).max(0);
            let position = &presentation.positions[index];
            let mut offset = px(position.get()).clamp(0, max);
            if presentation.follow
                && let Some(i) = items().position(|w| w.active)
            {
                let top = i as i32 * step;
                offset = offset.max(top + row_height - clip.height).min(top).min(max);
            }
            // Store any correction due to selection or a resize. The first
            // scroll gesture starts exactly where the user sees the card.
            position.set(f64::from(offset) / scale);
            self.scroll_regions.push((col, index, f64::from(max) / scale));
            let mut at = y - offset;
            for ws in &work {
                if grid && ws.lane != stage.0 {
                    continue;
                }
                let indent = if grid { px(6.) } else { 0 };
                let card = rect(x + indent, at, width - 2 * indent, row_height);
                at += step;
                if card.y + card.height <= y || card.y >= clip.y + clip.height {
                    continue;
                }
                let hit = rect(
                    card.x,
                    card.y.max(y),
                    card.width,
                    (card.y + card.height).min(clip.y + clip.height) - card.y.max(y),
                );
                let _ = writeln!(self.description, "{} {hit} {}{}", ws.tag, ws.extra, ws.lane);
                if let Some(name) = ws.tag.strip_prefix("board-card ") {
                    let _ = writeln!(self.description, "board-detail {name} {}", ws.detail);
                }
                self.hits.push((ws.action.clone(), hit));
                let active = ws.active;
                let mut p = self.paint();
                // Tint a solid card so the column behind it never changes
                // the small text's contrast or adds another layer of tint.
                let hover = pages.hover.as_ref() == Some(&ws.action);
                if grid || active || hover {
                    p.fill(card, 6., tint(c.card, 255));
                }
                if active || hover {
                    p.fill(card, 6., tint(c.status[1], if active { 33 } else { 16 }));
                } else if !grid {
                    p.fill(card, 6., c.group);
                }
                let status = match ws.lane {
                    "open" | "done" => theme.status_label("done"),
                    "review" => theme.status_label("blocked"),
                    "doing" | "merged" => theme.accent(),
                    _ => c.secondary,
                };
                let gutter = if !grid && card.width >= px(400.) {
                    let r = rect(card.x + px(11.), card.y + (card.height - px(28.)) / 2, px(28.), px(28.));
                    p.fill(r, 7., tint(status, 25));
                    p.icon(r, ws.icon, status);
                    px(39.)
                } else {
                    0
                };
                let left = card.x + px(11.) + gutter;
                let room = card.width - px(22.) - gutter;
                let shortcut = ws.shortcut.as_ref().filter(|_| grid || room >= px(256.));
                let rest = room - if shortcut.is_some() { px(72.) } else { 0 };
                let label_width = if grid { room } else { rest - px(90.) };
                let (title, info, link) = ws.captions.fit(label_width as f64 / scale);
                p.text(
                    rect(left, card.y + px(4.), label_width, px(21.)),
                    &title,
                    Style::Title,
                    Align::Start,
                    c.label,
                );
                let mut line = rect(left, card.y + px(25.), label_width, px(19.));
                if !link.is_empty() {
                    let reserve = px(6.8 * projects::cells(link) as f64 + 12.).min(line.width / 2 + px(6.));
                    p.text(Rect { x: left + line.width - reserve, width: reserve, ..line }, link,
                        Style::Note, Align::End, theme.accent());
                    line.width -= reserve + px(3.);
                }
                p.text(line, &info, Style::Note, Align::Start, c.secondary);
                if grid {
                    p.text(
                        rect(left, card.y + px(56.), rest, px(20.)),
                        &ws.detail,
                        Style::Note,
                        Align::Start,
                        ws.color,
                    );
                } else {
                    let r = rect(left + rest - px(90.), card.y + px(4.), px(90.), px(21.));
                    p.text(
                        r,
                        if ws.lane == "draft" { "Draft" } else {
                            labels.iter().find(|s| s.0 == ws.lane).map_or("", |s| s.1)
                        },
                        Style::Message,
                        Align::End,
                        status,
                    );
                    p.text(
                        Rect { y: r.y + px(21.), ..r },
                        &ws.detail,
                        Style::Note,
                        Align::End,
                        ws.color,
                    );
                }
                if let Some(shortcut) = shortcut {
                    let button = rect(
                        left + room - px(62.),
                        card.y + if grid { px(53.) } else { (card.height - px(26.)) / 2 },
                        px(64.),
                        px(26.),
                    );
                    let over = pages.hover.as_ref() == Some(&shortcut.action);
                    p.fill(button, 5., tint(theme.accent(), if over { 72 } else { 30 }));
                    p.text(button, shortcut.title, Style::Message, Align::Center, theme.accent());
                    let y = button.y.max(hit.y);
                    let h = (button.y + button.height).min(hit.y + hit.height) - y;
                    if h > 0 {
                        self.control(&shortcut.tag, Rect { y, height: h, ..button }, shortcut.action.clone());
                    }
                }
            }
            self.scrollbar(theme, clip, content_height, offset);
            self.marks.push(Mark::Clip(Some(self.area)));
        }
    }
}
