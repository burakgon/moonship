//! How the list is drawn: a project by its tile, its name and its computer;
//! under its name what is in it, each with what it is at its head, an agent's
//! mark or a branch's; and at the right end how it goes or how long ago the
//! person last wrote there.
use super::layout::{MIDDLE, OPEN, SIGNED, UNREAD_LINE, WORDS};
use super::*;

/// The branches most projects are on: those are not told.
const USUAL_BRANCHES: [&str; 2] = ["main", "master"];

/// How strong what does not answer is drawn, and the tile of a shut project.
const LOST: f64 = 0.5;
const SHUT_TILE: f64 = 0.78;

/// How wide a branch's sign is before its name, and the least of a long name
/// that is worth reading: cut to a letter or two it says nothing.
const BRANCH: f64 = 14.;
const READABLE: f64 = 64.;

/// The room of a small sign after a name.
const AFTER: f64 = 17.;

/// The room a computer's name keeps beside a long one of a project.
const COMPUTER: f64 = 62.;

/// The least a name keeps before the age of what is at work goes.
const NAME: f64 = 90.;

/// What a project's heading says beside its name.
pub(super) struct Head<'a> {
    /// How it goes there, where that has a sign: while its drawer is open each
    /// row says so itself.
    pub sign: Option<(State, bool)>,
    /// How long ago the person last wrote there: of a shut one without a sign,
    /// and of one that no row of its own says it for.
    pub age: &'a str,
    /// How many are in it, where it is shut and that is more than one.
    pub count: Option<usize>,
    pub computer: Option<&'a str>,
    pub branch: Option<&'a str>,
    /// The pull request of its own folder.
    pub pull: Option<&'a crate::app::pull_marks::Mark>,
}

/// What stands at the head of a row, and says what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lead<'a> {
    /// A conversation: its agent's own word and mark, and the colour of its
    /// account where that is not the one new work starts with there.
    Agent(&'a str, Icon, Option<usize>),
    /// A branch of its own, whose conversations stand under it if there are
    /// several, or where none is open.
    Branch,
    /// Shells alone.
    Shell,
    /// A page of the browser alone.
    Page,
}

/// What a row under a project says.
pub(super) struct Said<'a> {
    pub name: &'a str,
    shared: usize,
    /// A question, an answer nobody read, or a failure: its second line.
    pub line: Option<&'a str>,
    pub state: State,
    inferred: bool,
    /// Since when it goes so, or when the person last wrote there.
    pub age: &'a str,
    pub lead: Lead<'a>,
    /// The branch it works on in a folder of its own, in a line under its name.
    pub on: Option<&'a str>,
    pub pull: Option<&'a crate::app::pull_marks::Mark>,
    /// Where the person put it: drawn back, with its mark at its end.
    put: Option<Put>,
    /// It stands over the others of its project because the person pinned it,
    /// and its alerts are muted: a sign after its name for each.
    pinned: bool,
    muted: bool,
    /// Words wait in its field; and how many of its sub-agents are at work,
    /// with whether the pointer is over that.
    draft: bool,
    team: (u32, bool),
    /// The pointer is over it: its buttons stand at its end.
    quick: bool,
    /// What Git waits on in its folder, as "2 conflicts", and in which color
    /// of a status, or nothing.
    held: Option<(&'a str, usize)>,
    /// The other window it is in.
    elsewhere: Option<&'static str>,
    front: bool,
}

/// Draws marks again with less of their own strength, on `ground`.
fn faint(marks: &mut [Mark<'_>], left: f64, ground: Rgb) {
    let over = |ink: u8, ground: u8| (f64::from(ink) * left + f64::from(ground) * (1. - left)).round() as u8;
    for mark in marks {
        match mark {
            Mark::Rect { color, .. } | Mark::Shadow { color, .. } | Mark::Icon { color, .. } | Mark::Edge { color, .. } | Mark::Curve { color, .. } => color[3] = (f64::from(color[3]) * left).round() as u8,
            Mark::Label { color, .. } => *color = [0, 1, 2].map(|at| over(color[at], ground[at])),
            _ => {}
        }
    }
}

/// How wide a text is that is not among those the list has measured.
pub(super) fn wide(style: Style, text: &str, scale: f64) -> i32 {
    (style.wide(text) * scale).ceil() as i32
}

/// The name of a computer or a branch in the room there is, cut in its middle:
/// two of them can begin alike, and two can end so.
pub(in crate::app) fn cut_middle(style: Style, name: &str, room: i32, scale: f64) -> Cow<'_, str> {
    if wide(style, name, scale) <= room {
        return Cow::Borrowed(name);
    }
    let letters: Vec<&str> = vt::graphemes(name).collect();
    let cut = |kept: usize| {
        let first = (kept as f64 * 0.4).round() as usize;
        format!("{}…{}", letters[..first].concat(), letters[letters.len() - (kept - first)..].concat())
    };
    // Of more letters than can stand in the room, none is measured.
    let fits = |kept: usize| wide(style, &cut(kept), scale) <= room;
    let (mut kept, mut over) = (1, 16.min(letters.len()));
    while over < letters.len() && fits(over) {
        (kept, over) = (over, (over * 2).min(letters.len()));
    }
    while over - kept > 1 {
        let half = kept.midpoint(over);
        if fits(half) { kept = half } else { over = half }
    }
    Cow::Owned(if kept > 1 { cut(kept) } else { "…".to_owned() })
}

/// A project's tile, or the arrow in its place under the pointer.
pub(in crate::app::sidebar) fn tile_marks(entry: &Entry, tile: Rect, icon: Option<Icon>, lost: bool, theme: &Theme, p: &mut Paint<'_, '_>) {
    let c = &theme.chrome;
    // What is in no project is of its computer.
    let (ink, under) = if entry.temp { (c.secondary, c.hover) } else { theme.hue(entry.hue) };
    p.fill(tile, 6., under);
    match icon {
        Some(icon) => p.sized(tile, icon, 15., ink),
        None if entry.temp => p.sized(tile, if lost { Icon::Unreached } else { Icon::Monitor }, 13., ink),
        None => p.text(tile, &entry.letters, Style::Chip, Align::Center, ink),
    }
}

impl Bar {
    /// The list, on the window's own color.
    pub(in crate::app::sidebar) fn list_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let (top, bottom) = (self.list_top(), self.list_bottom());
        // A button whose menu is open stays as it is under the pointer, and
        // its row with it.
        let opener = self.list.places.iter().find(|place| crate::app::look::opened(place.rect));
        let hovered = opener.or_else(|| self.pointer.and_then(|(x, y)| self.place_at(x, y))).map(|place| place.kind);
        // So does the row that has the keyboard, beside the one the pointer
        // rests on.
        let keyed = self.keyed_kind();
        for place in &self.list.places {
            if place.rect.y < bottom && place.rect.y + place.rect.height > top {
                let from = marks.len();
                let near = keyed.filter(|keyed| keyed.in_one_row(place.kind)).or(hovered);
                self.place_marks(place, near, theme, marks);
                if self.list.entry(place.kind).is_some_and(|(group, _)| group.lost()) {
                    faint(&mut marks[from..], LOST, theme.chrome.window);
                }
            }
        }
        // Rows pass under the lines that stay, and end in the list's box:
        // what stands under it covers all of a row that reaches past it,
        // as no row is higher than it.
        let [r, g, b] = theme.chrome.window;
        let width = self.side() - self.px(1.);
        marks.push(filled(Rect { x: 0, y: 0, width, height: top }, 0., self.scale, [r, g, b, 255]));
        marks.push(filled(Rect { x: 0, y: bottom, width, height: self.above() - bottom }, 0., self.scale, [r, g, b, 255]));
        self.box_marks(theme, marks);
        self.fixed_marks(theme, marks);
        self.keyed_marks(theme, marks);
    }

    fn place_marks(&self, place: &Place, hovered: Option<Kind>, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let r = place.rect;
        let over = hovered == Some(place.kind) || hovered.and_then(Bar::quick_row) == Some(place.kind);
        let mut p = Paint { marks, scale: self.scale };
        match place.kind {
            Kind::Project(..) => self.heading_marks(place, hovered, theme, &mut p),
            // Drawn with its heading.
            Kind::Arrow(..) => {}
            Kind::Add(..) => {
                if hovered.and_then(Kind::heading) != place.kind.heading() {
                    return;
                }
                if over {
                    p.fill(r, 8., c.hover);
                }
                p.sized(r, Icon::Plus, 14., if over { c.label } else { c.secondary });
            }
            Kind::Sign(_, first) => {
                let Some((group, _)) = self.list.entry(place.kind) else { return };
                let sum = group.sum(first);
                if over {
                    p.fill(r, 8., c.hover);
                }
                if let Some((icon, ink)) = sum.state.icon(sum.inferred, self.spin, theme) {
                    p.sized(r, icon, 15., ink);
                }
            }
            // Drawn with its row.
            Kind::Team(..) => {}
            Kind::Entry(..) | Kind::Agent(..) | Kind::Helper(..) | Kind::Member(..) => {
                let Some(mut said) = self.row_says(place.kind, over) else { return };
                said.team.1 = matches!(hovered, Some(Kind::Team(..))) && over;
                self.face(place, over, theme, &mut p);
                self.row_marks(&said, r, theme, &mut p);
            }
            Kind::Task(_, task) => self.task_marks(task, r, over, theme, &mut p),
            Kind::Older(..) => self.quiet_line(r, &self.older_words(place.kind), Some(Icon::Right), (over, false), theme, &mut p),
            Kind::Shelf(group, first) => {
                let Some((g, entry)) = self.list.entry(place.kind) else { return };
                let open = self.shelf_open(&g.name, &entry.root);
                let lit = self.in_front(place.kind);
                if lit {
                    self.face(place, over, theme, &mut p);
                }
                self.quiet_line(r, &self.shelf_words(group, first), Some(if open { Icon::Down } else { Icon::Right }), (over, lit), theme, &mut p);
            }
            Kind::Archived(count) => self.quiet_line(r, &self.archived_words(count), None, (over, false), theme, &mut p),
            Kind::Folder => {
                if over {
                    p.fill(r, 10., c.hover);
                }
                p.icon(Rect { x: r.x + p.px(MIDDLE - 8.), width: p.px(16.), ..r }, Icon::Folder, c.secondary);
                let x = r.x + p.px(WORDS);
                p.text(Rect { x, width: r.x + r.width - p.px(10.) - x, ..r }, "Open a project folder…", Style::Title, Align::Start, if over { c.label } else { c.secondary });
            }
            Kind::Nothing => {
                let x = r.x + p.px(10.);
                p.text(Rect { x, width: r.x + r.width - p.px(10.) - x, ..r }, self.list.seeing.filter.nothing(), Style::Message, Align::Start, c.secondary);
            }
            Kind::Unread(at) => {
                let (x, high) = (r.x + p.px(10.), p.px(UNREAD_LINE));
                for (n, line) in self.unread_lines(at).iter().enumerate() {
                    p.text(Rect { x, y: r.y + high * n as i32, width: r.x + r.width - p.px(10.) - x, height: high }, line, Style::Message, Align::Start, c.secondary);
                }
            }
            Kind::ShowAll | Kind::AskAgain(_) | Kind::Recover(..) => {
                if over {
                    p.fill(r, 6., c.hover);
                }
                let words = match place.kind {
                    Kind::AskAgain(at) => self.ask_again_words(at),
                    Kind::Recover(_, new) => Recover::words(new),
                    _ => tidy::SHOW_ALL,
                };
                p.text(Rect { x: r.x + p.px(6.), width: r.width - p.px(6.), ..r }, words, Style::Tab, Align::Start, if over { c.label } else { crate::app::look::link_ink(theme) });
            }
            Kind::Quick(_, _, _, quick) => {
                let row = Bar::quick_row(place.kind);
                if hovered != Some(place.kind) && hovered.and_then(|kind| Bar::quick_row(kind).or(Some(kind))) != row {
                    return;
                }
                let put = row.and_then(|row| self.list.row_of(row)).and_then(|(computer, row)| self.mark_of(&computer, &row)).map(|mark| mark.put);
                let lit = matches!((quick, put), (Quick::Done, Some(Put::Done)) | (Quick::Snooze, Some(Put::Snoozed(_))));
                if hovered == Some(place.kind) {
                    p.fill(r, 6., c.hover);
                }
                let icon = if quick == Quick::Done { Icon::Check } else { Icon::Clock };
                let ink = if lit { theme.accent() } else if hovered == Some(place.kind) { c.label } else { c.secondary };
                p.sized(r, icon, 14., ink);
            }
        }
    }

    /// A line that holds others: what was not written in for long, what was
    /// put away, what is archived.
    fn quiet_line(&self, r: Rect, words: &str, arrow: Option<Icon>, (over, lit): (bool, bool), theme: &Theme, p: &mut Paint<'_, '_>) {
        let c = &theme.chrome;
        if over && !lit {
            p.fill(r, 9., c.hover);
        }
        let ink = if lit { c.label } else if over { c.secondary } else { c.tertiary };
        let (x, end) = (r.x + p.px(WORDS), r.x + r.width - p.px(10.));
        let width = wide(Style::Note, words, self.scale).min(end - x - p.px(15.));
        p.text(Rect { x, width: width + 1, ..r }, words, Style::Note, Align::Start, ink);
        if let Some(arrow) = arrow {
            p.sized(Rect { x: x + width + p.px(5.), width: p.px(10.), ..r }, arrow, 10., ink);
        }
    }

    /// What lies under a row: lit where it is in front, and under the
    /// pointer.
    fn face(&self, place: &Place, over: bool, theme: &Theme, p: &mut Paint<'_, '_>) {
        let (c, r) = (&theme.chrome, place.rect);
        let radius = if matches!(place.kind, Kind::Project(..)) { 10. } else { 9. };
        if self.picked(place.kind) {
            p.fill(r, radius, tint(theme.accent(), if over { 0x40 } else { 0x2c }));
        } else if self.in_front(place.kind) {
            if c.focus_shadow[3] > 0 {
                let (radius, soft) = (p.px(radius) as u16, p.px(3.) as u16);
                p.marks.push(Mark::Shadow { x: r.x, y: r.y + p.px(1.), width: r.width as u16, height: r.height as u16, radius, soft, color: c.focus_shadow });
            }
            p.fill(r, radius, c.focus);
        } else if over {
            p.fill(r, radius, c.hover);
        }
    }

    /// A name, short enough for its room, and how far it goes.
    pub(in crate::app::sidebar) fn name_marks(&self, name: &str, shared: usize, at: Rect, style: Style, ink: Rgb, p: &mut Paint<'_, '_>) -> i32 {
        let room = at.width.max(0);
        let wide = self.wide(style, name);
        // As many of its letters as fit, by what one of them takes.
        let cells = || (0.96 * f64::from(room) * name.chars().count() as f64 / f64::from(wide)) as usize;
        let shown = if wide > room { projects::project_name(name, shared, cells()) } else { Cow::Borrowed(name) };
        p.text(Rect { width: room.min(wide + 1), ..at }, &shown, style, Align::Start, ink);
        at.x + room.min(wide)
    }

    /// The computer a project is on, as its heading says it wherever the list
    /// holds more than one: of the one here too.
    pub(super) fn computer_of(&self, at: usize) -> Option<&str> {
        let group = self.list.groups.get(at)?;
        if group.name != "local" {
            return Some(&group.name);
        }
        self.list.groups.iter().enumerate().any(|(other, group)| other != at && group.listed()).then_some(HERE)
    }

    /// The branch of a project's own folder, where it is not a usual one.
    pub(super) fn branch_told<'a>(&self, entry: &'a Entry) -> Option<&'a str> {
        Some(entry.aside.as_str()).filter(|branch| entry.own && !entry.temp && entry.coming.is_none() && !branch.is_empty() && !USUAL_BRANCHES.contains(branch))
    }

    /// How many rows of work a project's drawer has, those included that were
    /// not written in for long. Its Helpers go with who opened them, and a
    /// branch with its conversations.
    pub(super) fn count_in(&self, at: usize, first: usize) -> usize {
        let rows = self.list.drawer(at, first).map(|drawer| drawer.rows.as_slice()).unwrap_or_default();
        let branches = |kind: Kind| matches!(kind, Kind::Entry(..)) && self.list.entry(kind).is_some_and(|(_, entry)| entry.branches());
        rows.iter().flat_map(|&row| self.list.rows_of(row)).filter(|&(_, kind)| !matches!(kind, Kind::Helper(..) | Kind::Member(..)) && !branches(kind)).count()
    }

    /// "3 more", on the line of a project's older rows.
    pub(super) fn older_words(&self, kind: Kind) -> String {
        let older = kind.of().and_then(|(at, first)| self.list.drawer(at, first)).map_or(0, |drawer| drawer.older);
        format!("{older} more")
    }

    pub(super) fn head_says(&self, at: usize, first: usize) -> Head<'_> {
        let group = &self.list.groups[at];
        let entry = &group.rows[first];
        let open = self.list.opened.contains(&(at, first));
        let sum = group.sum(first);
        let sign = match entry.coming {
            Some(_) => (entry.state, false),
            None if open => (State::Quiet, false),
            None => (sum.state, sum.inferred),
        };
        let sign = Some(sign).filter(|(state, _)| state.signed());
        // What is in an open one says itself how long ago it was, but for a
        // shell.
        let drawer = self.list.drawer(at, first).filter(|drawer| !open || drawer.untold);
        Head {
            age: drawer.filter(|_| sign.is_none() && entry.coming.is_none()).map_or("", |drawer| &drawer.ago),
            sign,
            count: Some(self.count_in(at, first)).filter(|&count| count > 1 && !open),
            computer: self.computer_of(at),
            branch: self.branch_told(entry),
            pull: self.pull_shown(&entry.workspace).filter(|_| open && entry.own && !entry.temp && entry.coming.is_none()),
        }
    }

    /// A project: its tile, or the arrow that opens and shuts its drawer, its
    /// name, its computer and its branch, as far as there is room.
    /// Shut it tells how many are in it and what asks most there, or how long
    /// ago the person last wrote there; one that is on its way how far it is.
    fn heading_marks(&self, place: &Place, hovered: Option<Kind>, theme: &Theme, p: &mut Paint<'_, '_>) {
        let Kind::Project(at, first) = place.kind else { return };
        let c = &theme.chrome;
        let r = place.rect;
        let group = &self.list.groups[at];
        let entry = &group.rows[first];
        let over = hovered.and_then(Kind::heading) == Some((at, first));
        self.face(place, over, theme, p);
        let (open, coming) = (self.list.opened.contains(&(at, first)), entry.coming.as_ref());
        let line = Rect { height: r.height.min(p.px(OPEN)), ..r };
        let side = p.px(20.);
        let tile = Rect { x: r.x + p.px(MIDDLE) - side / 2, y: line.y + (line.height - side) / 2, width: side, height: side };
        // Under the pointer its tile is the way to open it and to shut it.
        let turns = over && self.list.places.iter().any(|place| place.kind == Kind::Arrow(at, first));
        let drawn = p.marks.len();
        tile_marks(entry, tile, turns.then_some(if open { Icon::Down } else { Icon::Right }), group.lost(), theme, p);
        if !open && !over && coming.is_none() {
            faint(&mut p.marks[drawn..], SHUT_TILE, c.window);
        }
        let right = r.x + r.width - p.px(10.);
        let mut end = right;
        // How it goes, or how long ago; and the "+" under the pointer.
        let aged = |end: i32, age: &str, p: &mut Paint<'_, '_>| {
            let width = wide(Style::Age, age, self.scale) + 1;
            p.text(Rect { x: end - width, width, ..line }, age, Style::Age, Align::End, c.tertiary);
            end - width - p.px(8.)
        };
        let says = self.head_says(at, first);
        let adds = over && coming.is_none();
        if let Some((state, inferred)) = says.sign {
            // One that leads to who wants the person is drawn by itself.
            let leads = coming.is_none() && group.sum(first).wants.is_some();
            if let Some((icon, ink)) = state.icon(inferred, self.spin, theme).filter(|_| !leads) {
                p.sized(Rect { x: end - p.px(15.), width: p.px(15.), ..line }, icon, 15., ink);
            }
            end -= p.px(if adds { SIGNED + 24. } else { 23. });
        } else if adds {
            end -= p.px(24.);
        } else if !says.age.is_empty() {
            end = aged(end, says.age, p);
        }
        if let Some(percent) = coming.and_then(|coming| coming.percent.filter(|_| coming.stage == Stage::Cloning && entry.agents.is_empty())) {
            end = aged(end, &format!("{percent}%"), p);
        }
        end = crate::app::pull_marks::draw(says.pull, line, end, theme, p);
        if let Some(count) = says.count {
            let count = count.to_string();
            let (width, height) = (p.px(8. * count.len() as f64 + 9.), p.px(16.));
            let pill = Rect { x: end - width, y: line.y + (line.height - height) / 2, width, height };
            p.fill(pill, 8., c.hover);
            p.text(pill, &count, Style::Count, Align::Center, c.secondary);
            end -= width + p.px(8.);
        }
        if let Some((held, ink)) = self.held_in(&entry.workspace).filter(|_| entry.own && !entry.temp) {
            let width = self.wide(Style::Note, held) + 1;
            p.text(Rect { x: end - width, width, ..line }, held, Style::Note, Align::Start, c.status[ink]);
            end -= width + p.px(8.);
        }
        // The name, and of its computer's at least so much as tells it from
        // another: a long name of a project gives way first.
        let x = r.x + p.px(WORDS);
        let computer = says.computer;
        let screen = p.px(if entry.temp { 0. } else { 16. });
        let least = computer.map_or(0, |name| p.px(8.) + screen + (wide(Style::Note, name, self.scale) + p.px(3.)).min(p.px(COMPUTER)));
        // Pinned it stands where its time does not put it: the pin says why.
        // And the pencil that new work for it was written and never started.
        let signs = [(entry.pinned, Icon::Pin), (self.unstarted(at, first), Icon::Pencil)];
        let signs = signs.into_iter().filter_map(|(told, icon)| told.then_some(icon));
        let mut room = end - x - least - p.px(AFTER * signs.clone().count() as f64);
        if entry.project_windowed {
            room = self.beside_words(windowed::OWN, (Style::Name, entry.heading(), entry.shared), room, right - end);
        }
        let ink = if open || over || coming.is_some() { c.label } else { c.secondary };
        let mut after = self.name_marks(entry.heading(), entry.shared, Rect { x, width: room, ..line }, Style::Name, ink, p);
        for icon in signs {
            p.sized(Rect { x: after + p.px(4.), width: p.px(13.), ..line }, icon, 11., c.tertiary);
            after += p.px(AFTER);
        }
        let mut x = after + p.px(8.);
        if let Some(computer) = computer.filter(|_| end - x > p.px(30.)) {
            let said = cut_middle(Style::Note, computer, end - x - screen, self.scale);
            let width = wide(Style::Note, &said, self.scale) + 1;
            if !entry.temp {
                p.sized(Rect { x, width: p.px(12.), ..line }, if group.lost() { Icon::Unreached } else { Icon::Monitor }, 12., c.tertiary);
            }
            p.text(Rect { x: x + screen, width: width.min(end - x - screen), ..line }, &said, Style::Note, Align::Start, c.tertiary);
            x += screen + width + p.px(7.);
        }
        if entry.project_windowed {
            if end - x >= p.px(26.) {
                p.text(Rect { x, width: end - x, ..line }, windowed::OWN, Style::Note, Align::Start, c.tertiary);
            }
        } else if let Some(branch) = says.branch.filter(|branch| end - x - p.px(BRANCH) >= (wide(Style::Note, branch, self.scale) + 1).min(p.px(READABLE))) {
            let (at, room) = (x + p.px(BRANCH), end - x - p.px(BRANCH));
            p.sized(Rect { x, width: p.px(12.), ..line }, Icon::Branch, 11., c.tertiary);
            p.text(Rect { x: at, width: room, ..line }, &cut_middle(Style::Note, branch, room, self.scale), Style::Note, Align::Start, c.tertiary);
        }
        if let Some(why) = self.list.second(place.kind) {
            let x = r.x + p.px(WORDS);
            let ink = if entry.state == State::Failed { theme.status_label("error") } else { c.secondary };
            p.text(Rect { x, y: r.y + p.px(25.), width: right - x, height: p.px(15.) }, why, Style::Note, Align::Start, ink);
        }
    }

    pub(super) fn row_says(&self, kind: Kind, over: bool) -> Option<Said<'_>> {
        let (group, entry) = self.list.entry(kind)?;
        if let Kind::Member(..) = kind {
            return Some(self.member_says(kind));
        }
        let line = self.list.second(kind);
        let quick = over && !group.lost() && self.list.row_of(kind).is_some();
        let front = self.in_front(kind);
        fn lead(agent: &Agent) -> Lead<'_> {
            // A program that wants the person is no agent.
            if agent.rings { Lead::Shell } else { Lead::Agent(&agent.who, agent.icon, agent.hue) }
        }
        let agent = match kind {
            Kind::Agent(_, _, at) => entry.agents.get(at)?,
            Kind::Helper(_, _, at) => entry.helpers.get(at)?,
            _ => {
                // A piece of work goes as its first agent does. With one alone
                // the person was there when they were last in any tab of it. The
                // agents of a branch that has several each say it themselves.
                let first = entry.one();
                let (state, inferred, age) = match first {
                    Some(first) => (first.state, first.inferred, &first.age),
                    None if entry.branches() => (State::Quiet, false, &entry.age),
                    None => (entry.state, entry.inferred, &entry.age),
                };
                let ago = first.filter(|_| !entry.alone()).map_or(&entry.ago, |first| &first.ago);
                let lead = match first {
                    Some(first) => lead(first),
                    // Not there yet, it has the mark it will have.
                    None if entry.begins.is_some() => entry.begins.as_ref().map_or(Lead::Shell, |(who, icon, hue)| Lead::Agent(who, *icon, *hue)),
                    None if entry.apart => Lead::Branch,
                    None if entry.last.is_none() && entry.paged => Lead::Page,
                    None => Lead::Shell,
                };
                return Some(Said {
                    name: &entry.name,
                    shared: entry.shared,
                    line,
                    state,
                    inferred,
                    age: if entry.branches() { "" } else if state.signed() { age } else { ago },
                    lead,
                    on: self.list.on(kind),
                    pull: self.pull_shown(&entry.workspace).filter(|_| entry.apart),
                    put: entry.put.map(|mark| mark.put),
                    pinned: entry.lifted,
                    muted: entry.muted,
                    draft: first.is_some_and(|first| self.tells_draft(kind, first)),
                    team: (first.map_or(0, |first| first.stands.agents), false),
                    quick,
                    held: self.held_in(&entry.workspace),
                    elsewhere: entry.elsewhere,
                    front,
                });
            }
        };
        // An agent of a branch is put away and muted with it.
        let own = entry.each() && matches!(kind, Kind::Agent(..));
        let muted = agent.muted || entry.muted && !entry.own;
        Some(Said {
            name: &agent.name,
            shared: agent.shared,
            line,
            state: agent.state,
            inferred: agent.inferred,
            age: if agent.state.signed() { &agent.age } else { &agent.ago },
            lead: lead(agent),
            on: None,
            pull: None,
            put: entry.put_of(agent).filter(|_| own).map(|mark| mark.put),
            pinned: own && agent.pinned,
            muted: own && muted,
            draft: self.tells_draft(kind, agent),
            team: (agent.stands.agents, false),
            quick: quick && own,
            held: None,
            elsewhere: entry.elsewhere.filter(|_| entry.temp),
            front,
        })
    }

    /// What the row of a sub-agent says: what it was given, and under that what
    /// it does now. Those of one agent stand quiet under it, which says how all
    /// of it goes.
    fn member_says(&self, kind: Kind) -> Said<'_> {
        let member = self.list.member(kind);
        Said {
            name: member.map_or("Sub-agent", |member| &member.name),
            shared: 0,
            line: self.list.second(kind),
            state: State::Quiet,
            inferred: false,
            age: "",
            lead: Lead::Agent("", Icon::Agent, None),
            on: None,
            pull: None,
            put: None,
            pinned: false,
            muted: false,
            draft: false,
            team: (0, false),
            quick: false,
            held: None,
            elsewhere: None,
            front: false,
        }
    }

    /// A row under a project: what it is at its head, under the project's tile,
    /// then its name, and at its right end how it goes or how long ago it was.
    /// One at rest steps back behind those with news.
    fn row_marks(&self, said: &Said, r: Rect, theme: &Theme, p: &mut Paint<'_, '_>) {
        let c = &theme.chrome;
        // One put away steps back as one at rest does, unless it asks: a
        // question stays in sight with its mark.
        let asks = said.state == State::Waiting;
        let rests = !said.state.signed() || said.put.is_some() && !asks;
        let (x, right) = (r.x + p.px(WORDS), r.x + r.width - p.px(10.));
        let upper = self.upper(r, usize::from(said.on.is_some()) + usize::from(said.line.is_some()));
        // A snoozed one tells when it comes back, in place of how long ago it
        // was.
        let until = match said.put {
            Some(Put::Snoozed(until)) if !asks => format!("until {}", tidy::until_words(until, crate::core::seconds())),
            _ => String::new(),
        };
        let age = if until.is_empty() { said.age } else { until.as_str() };
        let put = tidy::put_icon(said.put).filter(|_| !asks).map(|icon| (icon, 13., c.tertiary));
        let sign = put.or_else(|| said.state.icon(said.inferred, self.spin, theme).filter(|_| said.state.signed()).map(|(icon, ink)| (icon, 15., ink)));
        let quiet = if rests && !said.front { c.tertiary } else { c.secondary };
        let head = match said.lead {
            Lead::Agent(_, icon, hue) => (icon, 15., hue.map_or(quiet, |hue| theme.hue(hue).0)),
            Lead::Branch => (Icon::Branch, 14., quiet),
            Lead::Shell => (Icon::Prompt, 14., quiet),
            Lead::Page => (Icon::Browser, 14., quiet),
        };
        p.sized(Rect { x: r.x + p.px(MIDDLE - 7.5), width: p.px(15.), ..upper }, head.0, head.1, head.2);
        let drawn = p.marks.len();
        let mut end = right;
        if let Some((icon, side, ink)) = sign {
            p.sized(Rect { x: end - p.px(15.), width: p.px(15.), ..upper }, icon, side, ink);
            end -= p.px(23.);
        }
        let team = self.team_rect(said.team.0, r, upper);
        let width = wide(Style::Age, age, self.scale) + 1;
        // In a narrow list the time of what is at work goes before its name is
        // cut to a few letters; and anywhere for the number of its sub-agents.
        let left = end - width - p.px(8.) - x;
        if said.line.is_none() && team.is_none() && !age.is_empty() && (rests || left >= self.wide(Style::Tab, said.name).min(p.px(NAME))) {
            p.text(Rect { x: end - width, width, ..upper }, age, Style::Age, Align::End, c.tertiary);
            end -= width + p.px(8.);
        }
        end = team.map_or(end, |team| team.x);
        end = crate::app::pull_marks::draw(said.pull, upper, end, theme, p);
        if let Some((held, ink)) = said.held {
            let width = self.wide(Style::Note, held) + 1;
            p.text(Rect { x: end - width, width, ..upper }, held, Style::Note, Align::Start, c.status[ink]);
            end -= width + p.px(8.);
        }
        // Under the pointer its buttons, Snooze and Done, take the place of
        // all that but the number, which stands beside them.
        let mut taken = 0;
        if said.quick {
            let buttons = team.map_or(right - p.px(46.), |team| team.x);
            p.marks.truncate(drawn);
            taken = (end - buttons).max(0);
            end = buttons;
        }
        if let Some(team) = team {
            self.team_marks(said.team.0, team, said.team.1, theme, p);
        }
        // After its name stand a pin where it is pinned, muted a bell struck
        // through, and a pencil where words wait in its field.
        let signs = [(said.pinned, Icon::Pin), (said.muted, Icon::Muted), (said.draft, Icon::Pencil)];
        let room = end - x - p.px(AFTER * signs.iter().filter(|(told, _)| *told).count() as f64);
        let room = said.elsewhere.map_or(room, |words| self.beside_words(words, (Style::Tab, said.name, said.shared), room, taken));
        let ink = if rests && !said.front { c.secondary } else { c.label };
        let mut after = self.name_marks(said.name, said.shared, Rect { x, width: room, ..upper }, Style::Tab, ink, p);
        for (_, icon) in signs.into_iter().filter(|(told, _)| *told) {
            p.sized(Rect { x: after + p.px(4.), width: p.px(13.), ..upper }, icon, 11., c.tertiary);
            after += p.px(AFTER);
        }
        let from = after + p.px(8.);
        if let Some(words) = said.elsewhere.filter(|_| end - from >= p.px(26.)) {
            p.text(Rect { x: from, width: end - from, ..upper }, words, Style::Note, Align::Start, c.tertiary);
        }
        // Which branch it works on, with its sign unless that is the row's own.
        // Those that Moonship names begin alike, so a long one is cut in its
        // middle.
        let mut lower = Rect { x, y: r.y + p.px(22.), width: right - x, height: p.px(15.) };
        if let Some(on) = said.on {
            let sign = if said.lead == Lead::Branch { 0 } else { p.px(BRANCH) };
            let named = Rect { x: x + sign, width: lower.width - sign, ..lower };
            if sign > 0 {
                p.sized(Rect { width: p.px(11.), ..lower }, Icon::Branch, 11., c.tertiary);
            }
            p.text(named, &cut_middle(Style::Note, on, named.width, self.scale), Style::Note, Align::Start, c.tertiary);
            lower.y += p.px(layout::UNDER);
        }
        let Some(line) = said.line else { return };
        let width = if age.is_empty() { 0 } else { wide(Style::Age, age, self.scale) + 1 };
        p.text(Rect { x: right - width, width, ..lower }, age, Style::Age, Align::End, c.tertiary);
        let ink = match said.state {
            State::Waiting | State::PlanNeedsYou if !said.inferred => theme.status_label("blocked"),
            State::Failed if !said.inferred => theme.status_label("error"),
            _ => c.secondary,
        };
        p.text(Rect { width: lower.width - width - if width > 0 { p.px(6.) } else { 0 }, ..lower }, line, Style::Note, Align::Start, ink);
    }

    /// The texts the list has to know the width of.
    pub(in crate::app::sidebar) fn list_texts(&self) -> impl Iterator<Item = (Style, &str)> {
        let names = self.list.groups.iter().flat_map(|group| {
            group.rows.iter().flat_map(|row| {
                let helpers = row.helpers.iter().map(|helper| (Style::Tab, helper.name.as_str()));
                let agents = row.agents.iter().map(|agent| (Style::Tab, agent.name.as_str()));
                [(Style::Name, row.heading()), (Style::Tab, row.name.as_str())].into_iter().chain(agents).chain(helpers)
            })
        });
        let names = names.chain(self.member_names().map(|name| (Style::Tab, name)));
        names.chain(self.held.iter().map(|(_, word, _)| (Style::Note, word.as_str()))).chain(tidy::TEXTS).chain(windowed::TEXTS)
    }

    /// Whether an arc turns in the list. One that nobody sees, scrolled away
    /// or in a drawer that is shut, is not worth a frame.
    pub(in crate::app::sidebar) fn list_turns(&self) -> bool {
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let mut seen = self.list.places.iter().filter(|place| place.rect.y < bottom && place.rect.y + place.rect.height > top);
        let turns = |state: State| matches!(state, State::Working | State::Waking);
        self.listed()
            && (seen.any(|place| match place.kind {
                Kind::Project(at, first) => {
                    let group = &self.list.groups[at];
                    let entry = &group.rows[first];
                    if entry.coming.is_some() { turns(entry.state) } else { !self.list.opened.contains(&(at, first)) && turns(group.sum(first).state) }
                }
                kind => self.row_says(kind, false).is_some_and(|said| turns(said.state)),
            }) || self.notice().is_some_and(|(icon, ..)| matches!(icon, Icon::Spinner(_)))
                || matches!(self.others(), Some(crate::app::computers::Others::Going(..) | crate::app::computers::Others::Carrying(..))))
    }
}
