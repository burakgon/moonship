//! The one list: a heading for each computer, its workspaces under it, and
//! under a workspace the Helpers its agents have at work. What a press
//! does carries names: two computers may use the same numbers.
use super::*;
use crate::app::projects::{self, Workspace};
use std::fmt::Write as _;

/// What goes on in a workspace or a Terminal, by how much it asks of the
/// user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum State {
    #[default]
    Quiet,
    /// An answer the user has not looked at yet.
    Done,
    Working,
    Waiting,
    Failed,
}

impl State {
    /// What it is looked for by, in the languages of those who do.
    pub fn words(self) -> &'static str {
        match self {
            State::Quiet => "idle boşta",
            State::Done => "done finished completed bitti tamamlandı",
            State::Working => "working running çalışıyor",
            State::Waiting => "waiting blocked attention question approval bekliyor soru onay",
            State::Failed => "failed error hata başarısız",
        }
    }

    fn word(self) -> &'static str {
        match self {
            State::Quiet => "quiet",
            State::Done => "done",
            State::Working => "working",
            State::Waiting => "waiting",
            State::Failed => "failed",
        }
    }

    /// Its icon and ink: none for one that asks nothing. A state that was
    /// only guessed is drawn as quietly as the text beside it.
    pub fn icon(self, inferred: bool, step: u8, theme: &Theme) -> Option<(Icon, Rgb)> {
        let status = &theme.chrome.status;
        let (icon, ink) = match self {
            State::Quiet => return None,
            State::Working => (Icon::Spinner(step), theme.accent()),
            State::Waiting => (Icon::Question, status[2]),
            State::Done => (Icon::Complete, status[3]),
            State::Failed => (Icon::Problem, status[4]),
        };
        Some((icon, if inferred { theme.chrome.secondary } else { ink }))
    }
}

/// A Helper at work, under the workspace of the agent that opened it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Helper {
    pub terminal: u32,
    name: String,
    line: String,
    state: State,
    inferred: bool,
}

/// A workspace as the list shows it, on whichever computer it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub workspace: String,
    /// The Terminal to show for it: none while it is closed.
    pub terminal: Option<u32>,
    letters: String,
    hue: usize,
    pub name: String,
    /// How much of the name it shares with another project's.
    shared: usize,
    /// Its branch, or the project it belongs to.
    aside: String,
    folder: String,
    line: String,
    pub state: State,
    inferred: bool,
    pub helpers: Vec<Helper>,
    /// How many of its agents wait for the user.
    pub waiting: usize,
    /// It was asked for here and is not made yet.
    pub start: Option<u64>,
}

impl Entry {
    pub fn aside(&self) -> &str {
        &self.aside
    }

    pub fn line(&self) -> &str {
        &self.line
    }

    pub fn guessed(&self) -> bool {
        self.inferred
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub status: String,
    pub detail: String,
    pub rows: Vec<Entry>,
    /// It has no project to start a branch in yet.
    pub bare: bool,
}

impl Group {
    pub fn local() -> Self {
        Self { name: "local".into(), status: "local".into(), detail: "This computer".into(), rows: vec![], bare: false }
    }

    pub fn title(&self) -> &str {
        match self.name.as_str() {
            "local" if cfg!(target_os = "macos") => "This Mac",
            "local" => "This computer",
            name => name,
        }
    }

    fn connected(&self) -> bool {
        matches!(self.status.as_str(), "local" | "online")
    }

    /// What stands beside the name of a computer that is not connected. The
    /// full reason belongs in the tip and in Computers.
    fn state(&self) -> &str {
        match self.status.as_str() {
            "local" | "online" => "",
            "offline" => "Connect",
            "retrying" => "Retrying…",
            _ => self.detail.split(" · ").next().unwrap_or_default(),
        }
    }
}

/// What a press in the list, or on what stays in place around it, does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Hide,
    New,
    Search,
    Computer(String),
    /// A new workspace on one computer.
    Start(String),
    Open { computer: String, workspace: String, terminal: Option<u32> },
    Helper { computer: String, terminal: u32 },
    /// One that is being made, or could not be.
    Starting(u64),
    Folder(String),
    Notice,
    Computers,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Computer(usize),
    Start(usize),
    Entry(usize, usize),
    Helper(usize, usize, usize),
    Folder(usize),
}

#[derive(Debug, Clone, Copy)]
struct Place {
    rect: Rect,
    kind: Kind,
}

pub struct List {
    groups: Vec<Group>,
    /// The computer this window looks at: its rows are its own Bar's.
    active: String,
    folded: HashSet<String>,
    places: Vec<Place>,
    scroll: f64,
    most: f64,
    /// Bring the row in front into view once.
    pub(super) reveal: bool,
    /// What's New was not read since the last update.
    pub unread: bool,
}

impl Default for List {
    fn default() -> Self {
        Self {
            groups: vec![Group::local()],
            active: "local".into(),
            folded: HashSet::new(),
            places: Vec::new(),
            scroll: 0.,
            most: 0.,
            reveal: true,
            unread: crate::app::releases::unread(),
        }
    }
}

impl List {
    fn entry(&self, kind: Kind) -> Option<(&Group, &Entry)> {
        let (Kind::Entry(group, row) | Kind::Helper(group, row, _)) = kind else { return None };
        let group = self.groups.get(group)?;
        Some((group, group.rows.get(row)?))
    }

    fn action(&self, kind: Kind) -> Option<Action> {
        let name = |group: usize| Some(self.groups.get(group)?.name.clone());
        Some(match kind {
            Kind::Computer(group) => Action::Computer(name(group)?),
            Kind::Start(group) => Action::Start(name(group)?),
            Kind::Folder(group) => Action::Folder(name(group)?),
            Kind::Entry(..) => {
                let (group, row) = self.entry(kind)?;
                if let Some(id) = row.start {
                    return Some(Action::Starting(id));
                }
                Action::Open { computer: group.name.clone(), workspace: row.workspace.clone(), terminal: row.terminal }
            }
            Kind::Helper(_, _, at) => {
                let (group, row) = self.entry(kind)?;
                Action::Helper { computer: group.name.clone(), terminal: row.helpers.get(at)?.terminal }
            }
        })
    }
}

/// The first letters of a project's name: of its first two words, or the
/// first two of its only one.
fn letters(name: &str) -> String {
    let name = name.rsplit('/').next().unwrap_or(name);
    let mut words = name.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
    let (Some(first), second) = (words.next(), words.next()) else { return "·".into() };
    let mut own = vt::graphemes(first);
    let one = own.next().unwrap_or_default();
    let upper = |s: &str| s.to_uppercase();
    match second.and_then(|word| vt::graphemes(word).next()) {
        Some(two) => upper(one) + &upper(two),
        // A wide character fills the tile alone.
        None if vt::cluster_width(one) > 1 => one.to_owned(),
        None => upper(one) + own.next().unwrap_or_default(),
    }
}

/// A color for each project that stays with its name, the next free one
/// where two would look the same.
fn hues<'a>(roots: impl Iterator<Item = &'a Workspace>) -> HashMap<&'a str, usize> {
    let mut taken = Vec::<usize>::new();
    let mut found = HashMap::new();
    for ws in roots {
        let name = ws.project.bytes().fold(2166136261u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(16777619));
        let first = (name >> 8) as usize % HUES;
        let uses = |hue: usize| taken.iter().filter(|&&used| used == hue).count();
        let hue = (0..HUES).map(|step| (first + step) % HUES).min_by_key(|&hue| uses(hue)).unwrap_or(first);
        taken.push(hue);
        found.insert(ws.root.as_str(), hue);
    }
    found
}

/// One line of what a program or an agent says.
fn first_line(text: &str) -> &str {
    text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default()
}

impl Bar {
    pub fn state(&self, id: u32) -> State {
        let Some(facts) = self.agent(id).filter(|facts| facts.exited.is_none()) else { return State::Quiet };
        match facts.attention_status() {
            "working" => State::Working,
            "blocked" => State::Waiting,
            "error" => State::Failed,
            "done" if self.needs(id) => State::Done,
            _ => State::Quiet,
        }
    }

    /// The second line of a row: what the agent asks or says, or what runs
    /// there.
    fn says(&self, id: u32) -> String {
        let Some(facts) = self.facts.get(&id) else { return String::new() };
        let folder = || self.abbreviate(&facts.folder);
        if self.agent(id).is_none() && !facts.conversation {
            let shell = facts.name.is_empty() && (facts.title.is_empty() || facts.title == facts.program);
            return if shell && crate::core::SHELLS.contains(&facts.program.as_str()) { folder() } else { self.name(id).into_owned() };
        }
        if facts.exited.is_some() {
            return "Ended".into();
        }
        let message = first_line(self.chat_question(id).unwrap_or_else(|| self.message(id)));
        if !message.is_empty() {
            // What an agent asks is a sentence, however it writes it.
            let mut rest = message.chars();
            return match rest.next() {
                Some(first) if self.state(id) == State::Waiting => first.to_uppercase().chain(rest).collect(),
                _ => message.to_owned(),
            };
        }
        match (facts.attention_status(), facts.attention_kind()) {
            // A bell says no more than that.
            ("blocked", _) if facts.inferred => "Wants your attention".into(),
            ("blocked", "auth") => "Sign in to continue".into(),
            ("blocked", "permission") => "Needs your approval".into(),
            ("blocked", _) => "Needs your answer".into(),
            ("error", _) => "Stopped with an error".into(),
            _ => {
                let name = self.name(id);
                if name.is_empty() { folder() } else { name.into_owned() }
            }
        }
    }

    /// A Helper is listed while it works, asks something or has an answer
    /// nobody read, and while it is the one in front.
    pub(super) fn helper_shows(&self, id: u32) -> bool {
        let running = self.facts.get(&id).is_some_and(|f| f.exited.is_none());
        let plain = self.agent(id).is_none() && !self.conversation(id);
        self.focus() == Some(id) || self.state(id) != State::Quiet || self.needs(id) || running && plain
    }

    /// This computer's rows, in the order of its projects, with those that
    /// hold a pinned Terminal first.
    pub fn entries(&self) -> Vec<Entry> {
        let listed = &self.projects.workspaces;
        let mut roots = Vec::<(&str, Vec<&Workspace>)>::new();
        let mut at = HashMap::<&str, usize>::new();
        for ws in listed {
            let index = *at.entry(&ws.root).or_insert_with(|| {
                roots.push((&ws.root, Vec::new()));
                roots.len() - 1
            });
            roots[index].1.push(ws);
        }
        let hues = hues(roots.iter().map(|(_, all)| all[0]));
        let mut rows: Vec<_> = roots.into_iter().flat_map(|(_, all)| all).collect();
        let pins: Vec<_> = self.sidebar.pinned.iter().map(|&id| self.sidebar.helpers.root(id)).collect();
        if !pins.is_empty() {
            rows.sort_by_key(|ws| pins.iter().position(|id| ws.terminals.contains(id)).unwrap_or(usize::MAX));
        }
        let mut entries: Vec<_> = rows.iter().map(|ws| self.entry(ws, hues[ws.root.as_str()])).collect();
        // One on its way stands where it will be: last of its project.
        for start in &self.starting {
            let entry = self.starting(start, hues.get(start.root.as_str()).copied().unwrap_or(0));
            let after = rows.iter().rposition(|ws| ws.root == start.root);
            let at = after.map_or(entries.len(), |at| {
                let last = &rows[at].id;
                let at = entries.iter().position(|entry| &entry.workspace == last).unwrap_or(at);
                at + 1 + entries[at + 1..].iter().take_while(|entry| entry.start.is_some()).count()
            });
            entries.insert(at, entry);
        }
        entries
    }

    fn starting(&self, start: &starts::Row, hue: usize) -> Entry {
        Entry {
            workspace: String::new(),
            terminal: None,
            letters: letters(&start.project),
            hue,
            name: start.name.clone(),
            shared: 0,
            aside: start.project.clone(),
            folder: String::new(),
            line: start.failed.clone().unwrap_or_else(|| "Starting…".into()),
            state: if start.failed.is_some() { State::Failed } else { State::Working },
            inferred: false,
            helpers: vec![],
            waiting: 0,
            start: Some(start.id),
        }
    }

    /// The letters and the color a project goes by here.
    pub fn tile(&self, root: &str, project: &str) -> (String, usize) {
        let mut seen = HashSet::new();
        let roots = self.projects.workspaces.iter().filter(|ws| seen.insert(ws.root.as_str()));
        (letters(project), hues(roots).get(root).copied().unwrap_or(0))
    }

    fn entry(&self, ws: &Workspace, hue: usize) -> Entry {
        let open: Vec<_> = ws.terminals.iter().copied().filter(|&id| self.sidebar.contains(id)).collect();
        let last = self.projects.last_used(ws).filter(|id| open.contains(id)).or_else(|| open.first().copied());
        // The one that asks most of the user speaks for the workspace. Of
        // two that ask the same, the last used does.
        let speaks = open.iter().copied().max_by_key(|&id| (self.state(id), Some(id) == last));
        let state = speaks.map_or(State::Quiet, |id| self.state(id));
        // Those a Helper opened are among its opener's already.
        let helpers = open
            .iter()
            .filter(|&&id| self.parent(id).is_none_or(|parent| !open.contains(&parent)))
            .flat_map(|&id| self.helpers_of(id))
            .filter(|&id| self.helper_shows(id))
            .map(|id| {
                let name = self.name(id).into_owned();
                let line = Some(self.says(id)).filter(|line| *line != name).unwrap_or_default();
                Helper { terminal: id, name, line, state: self.state(id), inferred: self.guessed(id) }
            })
            .collect::<Vec<_>>();
        let asks = |state: State| usize::from(state >= State::Waiting);
        let waiting = open.iter().map(|&id| asks(self.state(id))).sum::<usize>()
            + helpers.iter().map(|helper| asks(helper.state)).sum::<usize>();
        let main = ws.main() || ws.name == ws.project;
        let leaving = self.leaving.contains(&ws.id);
        // The folder a shell starts in is no project of that name.
        let home = main && self.abbreviate(&ws.folder) == "~";
        Entry {
            workspace: ws.id.clone(),
            // A press goes back to where the user was, unless one wants them.
            terminal: if matches!(state, State::Quiet | State::Working) { last } else { speaks },
            letters: if home { "~".into() } else { letters(&ws.project) },
            hue,
            name: if home { "Home".into() } else if main { ws.project.clone() } else { ws.name.clone() },
            shared: if main { ws.shared_prefix } else { 0 },
            aside: if main { ws.branch.clone() } else { ws.project.clone() },
            folder: self.abbreviate(&ws.folder),
            line: if leaving {
                "Deleting…".into()
            } else {
                speaks.map(|id| self.says(id)).filter(|line| !line.is_empty()).unwrap_or_else(|| self.abbreviate(&ws.folder))
            },
            state: if leaving { State::Working } else { state },
            inferred: speaks.is_some_and(|id| self.guessed(id)),
            helpers,
            waiting,
            start: None,
        }
    }

    /// What the window tells of this computer to the others' lists.
    pub fn group(&self, name: &str, status: &str, detail: &str) -> Group {
        Group {
            name: name.to_owned(),
            status: status.to_owned(),
            detail: detail.to_owned(),
            rows: self.entries(),
            bare: self.projects.ready && !self.projects.workspaces.iter().any(|ws| ws.git),
        }
    }

    /// Takes in what every computer's heading and rows are now. Whether any
    /// of it is new: this is asked once a second, and a window that draws
    /// for nothing keeps the memory of its frames.
    pub fn groups_changed(&mut self, active: &str, mut groups: Vec<Group>) -> bool {
        // The one in front fills in its own rows.
        if let Some(group) = groups.iter_mut().find(|group| group.name == active) {
            *group = self.group(&group.name, &group.status, &group.detail);
        }
        if self.list.active == active && self.list.groups == groups {
            return false;
        }
        self.list.active = active.to_owned();
        self.list.groups = groups;
        self.list.folded.retain(|name| self.list.groups.iter().any(|group| &group.name == name));
        self.lay_out(self.size, self.scale);
        true
    }

    pub fn fold_computer(&mut self, name: &str) {
        if !self.list.folded.remove(name) {
            self.list.folded.insert(name.to_owned());
        }
        self.lay_out(self.size, self.scale);
    }

    /// Shows the rows of the computer in front.
    pub fn expand_active(&mut self) {
        if self.list.folded.remove(&self.list.active) {
            self.lay_out(self.size, self.scale);
        }
    }

    /// Where the list starts and ends: the lines above and below it stay.
    /// A very low window gives the first ones up for it.
    fn list_top(&self) -> i32 {
        self.px(if self.size.1 as f64 >= 330. * self.scale { 120. } else { 46. })
    }

    fn list_bottom(&self) -> i32 {
        let notice = if self.notice().is_some() { 38. } else { 0. };
        (self.size.1 as i32 - self.px(44. + notice)).max(self.list_top())
    }

    /// What a line above the foot says: an update, or that there is
    /// something to read about the last one.
    pub fn notice(&self) -> Option<(Icon, Cow<'_, str>, Notice)> {
        if let Some(word) = &self.word {
            return Some((Icon::Problem, word.as_str().into(), Notice::Word));
        }
        if let Some((stage, text, _)) = &self.update {
            let icon = match *stage {
                "failed" => Icon::Problem,
                "fetching" => Icon::Spinner(self.spin),
                _ => Icon::Refresh,
            };
            return Some((icon, text.as_str().into(), Notice::Update));
        }
        self.list.unread.then(|| (Icon::Agent, concat!("What’s new in ", env!("CARGO_PKG_VERSION")).into(), Notice::News))
    }

    /// What stays in place around the list, where each is pressed.
    fn fixed(&self) -> Vec<(Rect, Action)> {
        let (side, bottom) = (self.side(), self.size.1 as i32);
        let line = |y, height| Rect { x: self.px(10.), y, width: side - self.px(20.), height: self.px(height) };
        let mut fixed = vec![(self.toggle(), Action::Hide)];
        if self.list_top() >= self.px(120.) {
            fixed.push((line(self.px(52.), 34.), Action::New));
            fixed.push((line(self.px(86.), 34.), Action::Search));
        }
        if self.notice().is_some() {
            fixed.push((line(bottom - self.px(82.), 34.), Action::Notice));
        }
        let square = self.px(30.);
        let settings = Rect { x: side - self.px(10.) - square, y: bottom - self.px(39.), width: square, height: square };
        fixed.push((Rect { width: settings.x - self.px(14.), ..line(settings.y, 30.) }, Action::Computers));
        fixed.push((settings, Action::Settings));
        fixed
    }

    /// The rows the keys ⌘1 to ⌘9 go to, in the list's order. Folding a
    /// computer gives no other row its number.
    pub fn row_action(&self, number: usize) -> Option<Action> {
        let mut rows = self.list.groups.iter().enumerate().flat_map(|(at, group)| (0..group.rows.len()).map(move |row| Kind::Entry(at, row)));
        self.list.action(rows.nth(number)?)
    }

    pub(super) fn lay_out_list(&mut self) {
        if let Some(at) = self.list.groups.iter().position(|group| group.name == self.list.active) {
            let (status, detail) = (&self.list.groups[at].status, &self.list.groups[at].detail);
            self.list.groups[at] = self.group(&self.list.active, status, detail);
        }
        self.list.places.clear();
        if !self.listed() {
            return;
        }
        let (px, side) = (|n: f64| (n * self.scale).round() as i32, self.side());
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let mut places = Vec::new();
        let mut y = top;
        let mut put = |y: &mut i32, left: f64, height: f64, kind| {
            places.push(Place { rect: Rect { x: px(left), y: *y, width: side - px(left + 10.), height: px(height) }, kind });
            *y += px(height) + px(1.);
        };
        for (at, group) in self.list.groups.iter().enumerate() {
            y += px(if at == 0 && top < px(120.) { 0. } else { 12. });
            put(&mut y, 10., 30., Kind::Computer(at));
            if self.list.folded.contains(&group.name) {
                continue;
            }
            for (row, entry) in group.rows.iter().enumerate() {
                put(&mut y, 10., 50., Kind::Entry(at, row));
                for helper in 0..entry.helpers.len() {
                    put(&mut y, 34., 26., Kind::Helper(at, row, helper));
                }
            }
            if group.bare && group.connected() {
                put(&mut y, 10., 34., Kind::Folder(at));
            }
        }
        // The place to start something, at the end of each heading.
        let starts: Vec<_> = places
            .iter()
            .filter_map(|place| {
                let Kind::Computer(at) = place.kind else { return None };
                let square = px(26.);
                let rect = Rect { x: side - px(27.) - square / 2, y: place.rect.y + px(2.), width: square, height: square };
                self.list.groups[at].connected().then_some(Place { rect, kind: Kind::Start(at) })
            })
            .collect();
        places.extend(starts);
        self.list.most = f64::from((y + px(8.) - bottom).max(0));
        if std::mem::take(&mut self.list.reveal)
            && let Some(row) = places.iter().find(|place| self.in_front(place.kind))
        {
            let (start, end) = (row.rect.y - top, row.rect.y + row.rect.height + px(8.) - bottom);
            self.list.scroll = self.list.scroll.max(f64::from(end)).min(f64::from(start));
        }
        self.list.scroll = self.list.scroll.clamp(0., self.list.most);
        let offset = self.list.scroll.round() as i32;
        for place in &mut places {
            place.rect.y -= offset;
        }
        self.list.places = places;
    }

    pub fn scroll_list(&mut self, dy: f64, precise: bool) -> bool {
        let before = self.list.scroll;
        let points = if precise { dy } else { dy * 51. };
        self.list.scroll = (before - points * self.scale).clamp(0., self.list.most);
        if before.round() == self.list.scroll.round() {
            return false;
        }
        self.lay_out_list();
        true
    }

    /// Whether a row is of what the Main area shows.
    fn in_front(&self, kind: Kind) -> bool {
        let Some((group, entry)) = self.list.entry(kind) else { return false };
        if group.name != self.list.active {
            return false;
        }
        // A page of the workspace stands for it too.
        let Some(focus) = self.selection() else { return false };
        match kind {
            Kind::Helper(_, _, at) => entry.helpers.get(at).is_some_and(|helper| helper.terminal == focus),
            _ => {
                // A Helper that has a row of its own stands for itself.
                !entry.helpers.iter().any(|helper| helper.terminal == focus) && self.workspace_id(focus) == Some(entry.workspace.as_str())
            }
        }
    }

    fn place_at(&self, x: f64, y: f64) -> Option<&Place> {
        if !self.owns(x) || y < f64::from(self.list_top()) || y >= f64::from(self.list_bottom()) {
            return None;
        }
        self.list.places.iter().rev().find(|place| place.rect.contains(x, y))
    }

    pub fn list_action_at(&self, x: f64, y: f64) -> Option<Action> {
        if !self.owns(x) {
            return None;
        }
        let fixed = self.fixed().into_iter().find(|(rect, _)| rect.contains(x, y)).map(|(_, action)| action);
        fixed.or_else(|| self.list.action(self.place_at(x, y)?.kind))
    }

    pub(super) fn list_tip(&self, x: f64, y: f64) -> Option<Cow<'_, str>> {
        let keys = |mac: &'static str, linux: &'static str| if cfg!(target_os = "linux") { linux } else { mac };
        if let Some(place) = self.place_at(x, y) {
            return Some(Cow::Owned(match place.kind {
                Kind::Start(at) => format!("New workspace on {}", self.list.groups[at].title()),
                Kind::Folder(_) => "Open a project folder to start a branch in it".into(),
                Kind::Computer(at) => {
                    let group = &self.list.groups[at];
                    match group.status.as_str() {
                        "local" => return None,
                        "offline" => format!("Connect to {}", group.name),
                        _ => format!("{} · {}", group.name, group.detail),
                    }
                }
                Kind::Entry(..) => {
                    let (_, entry) = self.list.entry(place.kind)?;
                    if entry.start.is_some() {
                        return Some(Cow::Owned(format!("{} · {}", entry.name, entry.line)));
                    }
                    [&entry.name, &entry.aside, &entry.folder].into_iter().filter(|text| !text.is_empty()).map(String::as_str).collect::<Vec<_>>().join(" · ")
                }
                Kind::Helper(_, _, at) => {
                    let helper = self.list.entry(place.kind)?.1.helpers.get(at)?;
                    if helper.line.is_empty() { helper.name.clone() } else { format!("{} · {}", helper.name, helper.line) }
                }
            }));
        }
        Some(Cow::Borrowed(match self.list_action_at(x, y)? {
            Action::Hide => keys("Hide the sidebar (⌘B)", "Hide the sidebar (Ctrl+Alt+Shift+B)"),
            Action::New => keys("New workspace (⌘N)", "New workspace (Ctrl+Shift+N)"),
            Action::Search => keys("Find a workspace, a terminal or a command (⌘P)", "Find a workspace, a terminal or a command (Ctrl+Shift+O)"),
            Action::Computers => "Connect computers and phones",
            Action::Settings => keys("Settings (⌘,)", "Settings (Ctrl+,)"),
            Action::Notice => match self.notice()?.2 {
                Notice::Word => return self.word.as_deref().map(|word| format!("{word} Click to put this away.").into()),
                Notice::Update => "See what changed, and update",
                Notice::News => "See what changed in this version",
            },
            _ => return None,
        }))
    }

    /// The list, on the window's own color.
    pub(super) fn list_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let hovered = self.pointer.and_then(|(x, y)| self.place_at(x, y)).map(|place| place.kind);
        for place in &self.list.places {
            if place.rect.y < bottom && place.rect.y + place.rect.height > top {
                self.place_marks(place, hovered, theme, marks);
            }
        }
        // Rows pass under the lines that stay.
        let [r, g, b] = theme.chrome.window;
        let width = self.side() - self.px(1.);
        marks.push(filled(Rect { x: 0, y: 0, width, height: top }, 0., self.scale, [r, g, b, 255]));
        marks.push(filled(Rect { x: 0, y: bottom, width, height: self.size.1 as i32 - bottom }, 0., self.scale, [r, g, b, 255]));
        self.fixed_marks(theme, marks);
    }

    fn place_marks(&self, place: &Place, hovered: Option<Kind>, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let r = place.rect;
        let over = hovered == Some(place.kind);
        let mut p = Paint { marks, scale: self.scale };
        let end = r.x + r.width - p.px(10.);
        match place.kind {
            Kind::Computer(at) => {
                let group = &self.list.groups[at];
                let x = r.x + p.px(10.);
                let width = self.wide(Style::Section, group.title()).min(end - x - p.px(70.));
                p.text(Rect { x, width: width + 1, ..r }, group.title(), Style::Section, Align::Start, if over { c.label } else { c.secondary });
                let beside = x + width + p.px(7.);
                let ink = match group.status.as_str() {
                    "local" => None,
                    "online" => Some(c.status[3]),
                    "error" => Some(c.status[4]),
                    "offline" | "removed" => None,
                    _ => Some(c.status[2]),
                };
                if let Some(ink) = ink {
                    let side = p.px(6.);
                    p.fill(Rect { x: beside, y: r.y + (r.height - side) / 2, width: side, height: side }, 3., tint(ink, 255));
                }
                let state = group.state();
                if !state.is_empty() {
                    let from = beside + p.px(13.);
                    let ink = if group.status == "error" { theme.status_label("error") } else if over { c.label } else { c.secondary };
                    p.text(Rect { x: from, width: end - from, ..r }, state, Style::Note, Align::End, ink);
                }
                // Put away, it still tells who waits.
                let waiting = if self.list.folded.contains(&group.name) { group.rows.iter().map(|row| row.waiting).sum() } else { 0 };
                if waiting > 0 {
                    let at = Rect { x: end - p.px(48.), width: p.px(16.), ..r };
                    p.icon(at, Icon::Question, c.status[2]);
                }
            }
            Kind::Start(_) => {
                if over {
                    p.fill(r, 8., c.hover);
                }
                p.sized(r, Icon::Plus, 14., if over { c.label } else { c.secondary });
            }
            Kind::Folder(_) => {
                if over {
                    p.fill(r, 9., c.hover);
                }
                p.icon(Rect { x: r.x + p.px(10.), width: p.px(30.), ..r }, Icon::Folder, c.secondary);
                let x = r.x + p.px(51.);
                p.text(Rect { x, width: end - x, ..r }, "Open a project folder…", Style::Title, Align::Start, if over { c.label } else { c.secondary });
            }
            Kind::Entry(..) => {
                let Some((_, entry)) = self.list.entry(place.kind) else { return };
                if self.in_front(place.kind) {
                    if c.focus_shadow[3] > 0 {
                        let (radius, soft) = (p.px(11.) as u16, p.px(3.) as u16);
                        p.marks.push(Mark::Shadow { x: r.x, y: r.y + p.px(1.), width: r.width as u16, height: r.height as u16, radius, soft, color: c.focus_shadow });
                    }
                    p.fill(r, 11., c.focus);
                } else if over {
                    p.fill(r, 11., c.hover);
                }
                self.entry_marks(entry, r, theme, &mut p);
            }
            Kind::Helper(_, _, at) => {
                let Some(helper) = self.list.entry(place.kind).and_then(|(_, entry)| entry.helpers.get(at)) else { return };
                p.fill(Rect { width: p.px(1.5).max(1), height: r.height + p.px(1.), ..r }, 0., c.edge);
                let face = Rect { x: r.x + p.px(6.), width: r.width - p.px(6.), ..r };
                if self.in_front(place.kind) {
                    p.fill(face, 8., c.focus);
                } else if over {
                    p.fill(face, 8., c.hover);
                }
                let mut end = end;
                if let Some((icon, ink)) = helper.state.icon(helper.inferred, self.spin, theme) {
                    p.sized(Rect { x: end - p.px(15.), width: p.px(14.), ..r }, icon, 14., ink);
                    end -= p.px(21.);
                }
                p.sized(Rect { x: r.x + p.px(16.), width: p.px(12.), ..r }, Icon::Agent, 12., c.tertiary);
                let x = r.x + p.px(36.);
                let room = end - x;
                // A conversation's name can fill the row: what its agent says
                // keeps the room it takes, as far as a bit less than half.
                let says = if helper.line.is_empty() { 0 } else { self.wide(Style::Note, &helper.line) + p.px(8.) };
                let name = self.wide(Style::Helper, &helper.name).min((room - says).max(room * 11 / 20));
                p.text(Rect { x, width: name + 1, ..r }, &helper.name, Style::Helper, Align::Start, c.label);
                let x = x + name + p.px(8.);
                if end - x >= p.px(26.) {
                    let ink = if helper.state == State::Waiting { theme.status_label("blocked") } else { c.secondary };
                    p.text(Rect { x, width: end - x, ..r }, &helper.line, Style::Note, Align::Start, ink);
                }
            }
        }
    }

    /// A workspace's tile, name and line, and what goes on there.
    pub(super) fn entry_marks(&self, entry: &Entry, r: Rect, theme: &Theme, p: &mut Paint<'_, '_>) {
        let c = &theme.chrome;
        let (ink, under) = theme.hue(entry.hue);
        let side = p.px(30.);
        let tile = Rect { x: r.x + p.px(10.), y: r.y + (r.height - side) / 2, width: side, height: side };
        let closed = entry.terminal.is_none() && entry.start.is_none();
        p.fill(tile, 8.5, if closed { c.hover } else { under });
        p.text(tile, &entry.letters, Style::Tile, Align::Center, if closed { c.secondary } else { ink });
        let x = tile.x + side + p.px(11.);
        let mut end = r.x + r.width - p.px(10.);
        if let Some((icon, ink)) = entry.state.icon(entry.inferred, self.spin, theme) {
            p.icon(Rect { x: end - p.px(16.), width: p.px(16.), ..r }, icon, ink);
            end -= p.px(25.);
        }
        let room = (end - x).max(0);
        let upper = Rect { x, y: r.y + p.px(8.), width: room, height: p.px(18.) };
        let wide = self.wide(Style::Name, &entry.name);
        let cells = (f64::from(room) / (7.4 * self.scale)) as usize;
        let name = if wide > room { projects::project_name(&entry.name, entry.shared, cells) } else { Cow::Borrowed(entry.name.as_str()) };
        p.text(Rect { width: room.min(wide + 1), ..upper }, &name, Style::Name, Align::Start, if closed { c.secondary } else { c.label });
        let from = x + wide + p.px(6.);
        if !entry.aside.is_empty() && end - from >= p.px(26.) {
            p.text(Rect { x: from, width: end - from, ..upper }, &entry.aside, Style::Note, Align::Start, c.tertiary);
        }
        let ink = match entry.state {
            State::Waiting if !entry.inferred => theme.status_label("blocked"),
            State::Failed if !entry.inferred => theme.status_label("error"),
            _ => c.secondary,
        };
        p.text(Rect { y: r.y + p.px(27.), height: p.px(15.), ..upper }, &entry.line, Style::Note, Align::Start, ink);
    }

    /// The agents at work in a workspace, by name.
    pub fn working_in(&self, workspace: &str) -> Vec<String> {
        let Some(ws) = self.projects.workspaces.iter().find(|ws| ws.id == workspace) else { return vec![] };
        let all = ws.terminals.iter().flat_map(|&id| std::iter::once(id).chain(self.helpers_of(id)));
        all.filter(|&id| matches!(self.state(id), State::Working | State::Waiting)).map(|id| self.worker(id)).collect()
    }

    /// The agent in a Terminal by its own name, not by its tab's.
    fn worker(&self, id: u32) -> String {
        let agent = self.facts.get(&id).and_then(|facts| crate::app::new_workspace::agent_title(facts.agent()));
        agent.map_or_else(|| self.name(id).into_owned(), str::to_owned)
    }

    /// Where the name of a workspace of the computer in front stands.
    pub(super) fn row_name(&self, id: &str) -> Option<Rect> {
        let place = self.list.places.iter().find(|place| {
            matches!(place.kind, Kind::Entry(..)) && self.list.entry(place.kind).is_some_and(|(group, entry)| group.name == self.list.active && entry.workspace == id)
        })?;
        let x = place.rect.x + self.px(46.);
        Some(Rect { x, y: place.rect.y + self.px(7.), width: place.rect.x + place.rect.width - self.px(8.) - x, height: self.px(20.) })
    }

    fn fixed_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let mut p = Paint { marks, scale: self.scale };
        for (r, action) in self.fixed() {
            let over = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            let quiet = if over { c.label } else { c.secondary };
            let lead = Rect { x: r.x + p.px(10.), width: p.px(16.), ..r };
            let text = Rect { x: r.x + p.px(36.), width: r.width - p.px(46.), ..r };
            if over {
                p.fill(r, if r.width == r.height { 8. } else { 9. }, c.hover);
            }
            match action {
                Action::Hide => p.icon(r, Icon::Sidebar, quiet),
                Action::Settings => p.icon(r, Icon::Settings, quiet),
                Action::New | Action::Search => {
                    let (icon, label, mac, linux) = if action == Action::New {
                        (Icon::Plus, "New workspace", "⌘N", "Ctrl+Shift+N")
                    } else {
                        (Icon::Search, "Search", "⌘P", "Ctrl+Shift+O")
                    };
                    p.icon(lead, icon, c.secondary);
                    p.text(text, label, Style::Title, Align::Start, c.label);
                    p.text(text, if cfg!(target_os = "linux") { linux } else { mac }, Style::Message, Align::End, c.tertiary);
                }
                Action::Computers => {
                    p.icon(lead, Icon::Computers, quiet);
                    p.text(Rect { x: r.x + p.px(34.), ..text }, "Computers", Style::Message, Align::Start, quiet);
                }
                Action::Notice => {
                    let Some((icon, says, _)) = self.notice() else { continue };
                    let failed = icon == Icon::Problem;
                    let ink = if failed { c.status[4] } else { theme.accent() };
                    p.fill(r, 9., tint(ink, if over { 0x38 } else { 0x22 }));
                    p.icon(lead, icon, ink);
                    p.text(text, &says, Style::Title, Align::Start, c.label);
                }
                _ => {}
            }
        }
    }

    /// The texts the list has to know the width of.
    pub(super) fn list_texts(&self) -> impl Iterator<Item = (Style, &str)> {
        self.list.groups.iter().flat_map(|group| {
            let names = group.rows.iter().flat_map(|row| {
                let helpers = row.helpers.iter().flat_map(|helper| [(Style::Helper, helper.name.as_str()), (Style::Note, helper.line.as_str())]);
                std::iter::once((Style::Name, row.name.as_str())).chain(helpers)
            });
            std::iter::once((Style::Section, group.title())).chain(names)
        })
    }

    /// Whether an arc turns in the list. One that nobody sees, scrolled away
    /// or on a computer that is folded, is not worth a frame.
    pub(super) fn list_turns(&self) -> bool {
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let seen = self.list.places.iter().filter(|place| place.rect.y < bottom && place.rect.y + place.rect.height > top);
        let mut works = seen.filter_map(|place| {
            let (_, entry) = self.list.entry(place.kind)?;
            match place.kind {
                Kind::Helper(_, _, at) => entry.helpers.get(at).map(|helper| helper.state),
                _ => Some(entry.state),
            }
        });
        self.listed()
            && (works.any(|state| state == State::Working) || self.notice().is_some_and(|(icon, ..)| matches!(icon, Icon::Spinner(_))))
    }

    pub(super) fn describe_list(&self, out: &mut String) {
        let _ = writeln!(out, "active-computer {} 0 0 0 0", self.list.active);
        if !self.listed() {
            return;
        }
        let word = |text: &str| text.replace(char::is_whitespace, "_");
        for (rect, action) in self.fixed() {
            let (name, text) = match action {
                Action::Hide => ("sidebar", Cow::Borrowed("")),
                Action::New => ("new-workspace", "New workspace".into()),
                Action::Search => ("search", "Search".into()),
                Action::Computers => ("computers", "Computers".into()),
                Action::Settings => ("settings", "Settings".into()),
                Action::Notice => ("notice", self.notice().map(|(_, text, _)| text).unwrap_or_default()),
                _ => continue,
            };
            let _ = writeln!(out, "button {name} {rect} {text}");
        }
        for place in &self.list.places {
            let rect = place.rect;
            match place.kind {
                Kind::Computer(at) => {
                    let group = &self.list.groups[at];
                    let _ = writeln!(out, "computer {} {rect} {} {}", group.name, group.status, group.title());
                }
                Kind::Start(at) => {
                    let _ = writeln!(out, "computer-new {} {rect}", self.list.groups[at].name);
                }
                Kind::Folder(at) => {
                    let _ = writeln!(out, "open-folder {} {rect}", self.list.groups[at].name);
                }
                Kind::Entry(..) => {
                    let Some((group, entry)) = self.list.entry(place.kind) else { continue };
                    if let Some(id) = entry.start {
                        let _ = writeln!(out, "starting {}.{id} {rect} {} {} | {}", group.name, entry.state.word(), entry.name, entry.line);
                        continue;
                    }
                    let front = if self.in_front(place.kind) { "front" } else { "back" };
                    let (name, state, terminal) = (word(&entry.name), entry.state.word(), entry.terminal.unwrap_or(0));
                    let _ = writeln!(out, "workspace {}.{name} {rect} {state} {front} {terminal} {} | {}", group.name, word(&entry.aside), entry.line);
                }
                Kind::Helper(_, _, at) => {
                    let Some((group, entry)) = self.list.entry(place.kind) else { continue };
                    let Some(helper) = entry.helpers.get(at) else { continue };
                    let _ = writeln!(out, "helper {}.{} {rect} {} {} | {}", group.name, helper.terminal, helper.state.word(), helper.name, helper.line);
                }
            }
        }
    }
}

/// What the line above the foot is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Word,
    Update,
    News,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listing(rows: &[(&str, &str, &str, &str, &[u32])]) -> Bar {
        let mut bar = Bar::new(Default::default());
        for &(project, folder, name, branch, terminals) in rows {
            let own = format!("/code/{project}");
            bar.projects.workspaces.push(Workspace {
                id: format!("id-{name}"),
                root: own.clone(),
                project: project.into(),
                shared_prefix: 0,
                folder: if folder.is_empty() { own } else { folder.into() },
                name: name.into(),
                branch: branch.into(),
                git: !branch.is_empty(),
                own: true,
                deletable: false,
                terminals: terminals.to_vec(),
                setup: None,
            });
            bar.sidebar.rows.extend(terminals.iter().map(|&id| Node::Terminal(id)));
        }
        bar.projects.index();
        bar.projects.ready = true;
        bar
    }

    fn agent(bar: &mut Bar, id: u32, status: &str, message: &str) {
        let facts = Facts { id, status: status.into(), message: message.into(), app: "claude".into(), program: "claude".into(), ..Facts::default() };
        bar.facts.insert(id, facts);
    }

    #[test]
    fn a_project_goes_by_its_first_letters() {
        for (name, tile) in [
            ("orbit", "Or"),
            ("api-server", "AS"),
            ("karargah-hq2", "KH"),
            ("moonship.dev", "MD"),
            ("work/orbit", "Or"),
            ("x", "X"),
            ("日本語", "日"),
            ("--", "·"),
        ] {
            assert_eq!(letters(name), tile, "{name}");
        }
    }

    #[test]
    fn projects_keep_their_color_and_two_next_to_each_other_differ() {
        let bar = listing(&[("orbit", "", "orbit", "main", &[]), ("atlas", "", "atlas", "main", &[]), ("notes", "", "notes", "", &[])]);
        let rows = bar.entries();
        let colors: HashSet<_> = rows.iter().map(|row| row.hue).collect();
        assert_eq!(colors.len(), 3);
        // Another project before it changes nothing unless they clash.
        let alone = listing(&[("atlas", "", "atlas", "main", &[])]).entries()[0].hue;
        assert!(rows[1].hue == alone || rows[0].hue == alone);
    }

    #[test]
    fn a_row_names_the_branch_of_the_project_itself_and_the_project_of_the_others() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[2]), ("notes", "", "notes", "", &[])]);
        agent(&mut bar, 1, "working", "Measuring frame times");
        agent(&mut bar, 2, "blocked", "Allow edit to retry.rs?");
        let rows = bar.entries();
        let said = |row: &Entry| (row.name.clone(), row.aside.clone(), row.line.clone(), row.state);
        assert_eq!(said(&rows[0]), ("orbit".into(), "main".into(), "Measuring frame times".into(), State::Working));
        assert_eq!(said(&rows[1]), ("Flaky test".into(), "orbit".into(), "Allow edit to retry.rs?".into(), State::Waiting));
        assert_eq!(said(&rows[2]), ("notes".into(), String::new(), "/code/notes".into(), State::Quiet));
        assert_eq!((rows[1].terminal, rows[2].terminal, rows[1].waiting), (Some(2), None, 1));
        assert_eq!(rows[0].hue, rows[1].hue);
    }

    #[test]
    fn the_terminal_that_asks_most_speaks_for_its_workspace_and_a_press_goes_to_it_if_it_wants_one() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 3, 4])]);
        bar.projects.remember(1);
        for (id, status, message) in [(1, "idle", "Ready"), (2, "working", "Building"), (3, "blocked", "Which port?"), (4, "done", "Pushed")] {
            agent(&mut bar, id, status, message);
        }
        let row = |bar: &Bar| {
            let row = bar.entries().remove(0);
            (row.terminal, row.line, row.state)
        };
        assert_eq!(row(&bar), (Some(3), "Which port?".into(), State::Waiting));
        agent(&mut bar, 3, "error", "Out of credit");
        assert_eq!(row(&bar), (Some(3), "Out of credit".into(), State::Failed));
        // One at work is told of, and a press goes back to the last used.
        agent(&mut bar, 3, "idle", "");
        assert_eq!(row(&bar), (Some(1), "Building".into(), State::Working));
        // An answer counts until it was looked at, then the one used last does.
        agent(&mut bar, 2, "idle", "Built");
        bar.sidebar.unseen.push(4);
        assert_eq!(row(&bar), (Some(4), "Pushed".into(), State::Done));
        bar.sidebar.unseen.clear();
        assert_eq!(row(&bar), (Some(1), "Ready".into(), State::Quiet));
    }

    #[test]
    fn a_shell_shows_its_folder_and_another_program_its_title() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        let facts = |title: &str, program: &str| Facts { id: 1, title: title.into(), program: program.into(), folder: "/code/orbit/src".into(), ..Facts::default() };
        bar.facts.insert(1, facts("", "zsh"));
        assert_eq!(bar.entries()[0].line, "/code/orbit/src");
        bar.facts.insert(1, facts("cargo test", "cargo"));
        assert_eq!(bar.entries()[0].line, "cargo test");
        bar.facts.insert(1, facts("", "htop"));
        assert_eq!(bar.entries()[0].line, "htop");
    }

    #[test]
    fn every_computer_has_a_heading_and_the_rows_follow_it_wherever_the_list_is_scrolled() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("atlas", "", "atlas", "main", &[2])]);
        let studio = listing(&[("ingest", "", "ingest", "main", &[1])]).group("studio", "online", "12 ms");
        let offline = Group { name: "attic".into(), status: "offline".into(), detail: "Offline".into(), rows: vec![], bare: false };
        bar.lay_out((1280, 800), 1.);
        bar.groups_changed("local", vec![Group::local(), studio, offline]);
        let scene = bar.describe();
        let order: Vec<_> = scene
            .lines()
            .filter(|line| line.starts_with("computer ") || line.starts_with("workspace "))
            .map(|line| line.split(' ').nth(1).unwrap())
            .collect();
        assert_eq!(order, ["local", "local.orbit", "local.atlas", "studio", "studio.ingest", "attic"]);
        assert!(scene.contains("computer-new studio ") && !scene.contains("computer-new attic "));
        // The same number on two computers is two places.
        let rows: Vec<_> = (0..3).map(|n| bar.row_action(n).unwrap()).collect();
        assert_eq!(rows[0], Action::Open { computer: "local".into(), workspace: "id-orbit".into(), terminal: Some(1) });
        assert_eq!(rows[2], Action::Open { computer: "studio".into(), workspace: "id-ingest".into(), terminal: Some(1) });
        assert!(bar.row_action(3).is_none());
        // A press finds what is drawn there, and nothing under the foot.
        let at = |bar: &Bar, name: &str| {
            let scene = bar.describe();
            let line = scene.lines().find(|line| line.starts_with(&format!("workspace {name} "))).unwrap().to_owned();
            let n: Vec<f64> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
            (n[0] + n[2] / 2., n[1] + n[3] / 2.)
        };
        let (x, y) = at(&bar, "local.atlas");
        assert_eq!(bar.list_action_at(x, y), Some(Action::Open { computer: "local".into(), workspace: "id-atlas".into(), terminal: Some(2) }));
        bar.lay_out((1280, 340), 1.);
        assert!(bar.scroll_list(-60., true));
        let (_, below) = at(&bar, "studio.ingest");
        assert!(below >= 296. || bar.list_action_at(x, below).is_some());
        assert_eq!(bar.list_action_at(x, 320.), Some(Action::Computers));
    }

    #[test]
    fn a_folded_computer_keeps_its_heading_and_tells_who_waits() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        agent(&mut bar, 1, "blocked", "Which port?");
        bar.lay_out((1280, 800), 1.);
        bar.fold_computer("local");
        assert!(!bar.describe().contains("workspace local.orbit"));
        let marks = bar.marks(&Theme::named("dark").unwrap());
        assert!(marks.iter().any(|mark| matches!(mark, Mark::Icon { icon: Icon::Question, .. })));
        bar.fold_computer("local");
        assert!(bar.describe().contains("workspace local.orbit"));
    }

    #[test]
    fn a_helper_is_listed_while_it_works_or_is_in_front() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        agent(&mut bar, 1, "working", "Asking codex");
        let mut layout = crate::layout::Layout::default();
        layout.add(1);
        layout.add_helper(2, 1);
        bar.sidebar.helpers = layout.sidebar().helpers;
        agent(&mut bar, 2, "working", "Reading render.rs");
        let helpers = |bar: &Bar| bar.entries()[0].helpers.iter().map(|h| (h.terminal, h.line.clone())).collect::<Vec<_>>();
        assert_eq!(helpers(&bar), [(2, "Reading render.rs".into())]);
        agent(&mut bar, 2, "idle", "Looks right");
        assert!(helpers(&bar).is_empty());
        bar.look_at(2);
        assert_eq!(helpers(&bar), [(2, "Looks right".into())]);
        // One that a Helper asks is listed once, though both are in the
        // workspace.
        layout.add_helper(3, 2);
        bar.sidebar.helpers = layout.sidebar().helpers;
        bar.projects.workspaces[0].terminals = vec![1, 2, 3];
        bar.sidebar.rows.extend([Node::Terminal(2), Node::Terminal(3)]);
        agent(&mut bar, 3, "working", "Running the tests");
        assert_eq!(helpers(&bar), [(2, "Looks right".into()), (3, "Running the tests".into())]);
    }

    #[test]
    fn what_a_helper_says_stays_in_sight_beside_a_long_name() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        let mut layout = crate::layout::Layout::default();
        layout.add(1);
        layout.add_helper(2, 1);
        bar.sidebar.helpers = layout.sidebar().helpers;
        bar.lay_out((1280, 800), 1.);
        // Where the name and the line are drawn, and how wide: the line, if
        // there is room for one.
        let drawn = |bar: &mut Bar, name: &str, line: &str| {
            agent(bar, 2, "working", line);
            bar.facts.get_mut(&2).unwrap().title = name.into();
            bar.lay_out((1280, 800), 1.);
            let marks = bar.marks(&Theme::named("dark").unwrap());
            let place = |of: &str| marks.iter().find_map(|mark| match mark {
                Mark::Label { text, x, width, style: Style::Helper | Style::Note, .. } if text == of => Some((*x, i32::from(*width))),
                _ => None,
            });
            (place(name).unwrap(), place(line))
        };
        let long = "Look whether the retry in socket.rs waits long enough between two attempts";
        let (short, beside) = drawn(&mut bar, "Codex", "Allow edit to retry.rs in this folder and below?");
        let (_, width) = beside.unwrap();
        assert!(short.1 < width, "{short:?} {width}");
        // Both long: each keeps about half.
        let (name, line) = drawn(&mut bar, long, "Allow edit to retry.rs in this folder and below?");
        let ((x, name), (at, line)) = (name, line.unwrap());
        assert!(at >= x + name && line * 3 > name * 2, "{name} {line}");
        // A short line takes no more than it needs, and none nothing.
        let (more, short) = drawn(&mut bar, long, "Reading");
        assert!(more.1 > name && short.unwrap().1 < line, "{more:?} {short:?}");
        let (all, _) = drawn(&mut bar, long, "");
        assert!(all.1 > more.1, "{all:?} {more:?}");
    }

    #[test]
    fn a_workspace_whose_terminals_close_before_the_next_listing_stays_without_one() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2])]);
        bar.projects.remember(2);
        assert_eq!(bar.entries()[0].terminal, Some(2));
        // The layout and the listing travel apart: a closed tab can be told
        // before the workspaces are.
        bar.sidebar.rows.pop();
        assert_eq!(bar.entries()[0].terminal, Some(1));
        bar.sidebar.rows.clear();
        let rows = bar.entries();
        assert_eq!((rows.len(), rows[0].terminal, rows[0].workspace.as_str()), (1, None, "id-orbit"));
    }

    #[test]
    fn a_row_keeps_the_tab_used_last_when_the_listing_replaces_the_folders() {
        let mut bar = Bar::new(Default::default());
        bar.sidebar.rows = vec![Node::Terminal(1), Node::Terminal(2), Node::Terminal(3)];
        bar.projects.preview([(1, "/Atlas"), (2, "/Orbit"), (3, "/Orbit")].into_iter().map(|(id, folder)| (id, id, folder.into())));
        bar.projects.remember(3);
        bar.projects.remember(1);
        assert_eq!(bar.entries()[1].terminal, Some(3));
        // A computer uses lasting ids in place of the provisional ones.
        bar.projects.workspaces[1].id = "host-orbit".into();
        bar.projects.ready = true;
        assert_eq!(bar.entries()[1].terminal, Some(3));
    }

    #[test]
    fn a_list_that_is_as_it_was_asks_for_no_frame() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        agent(&mut bar, 1, "working", "Reading render.rs");
        bar.lay_out((1280, 800), 1.);
        bar.groups_changed("local", vec![Group::local()]);
        assert!(!bar.groups_changed("local", vec![Group::local()]));
        agent(&mut bar, 1, "blocked", "Allow edit?");
        assert!(bar.groups_changed("local", vec![Group::local()]));
        assert!(!bar.groups_changed("local", vec![Group::local()]));
        assert_eq!(bar.list.groups[0].rows[0].line, "Allow edit?");
    }

    #[test]
    fn a_computer_without_a_project_offers_to_open_a_folder() {
        let mut bar = listing(&[("notes", "", "notes", "", &[1])]);
        bar.lay_out((1280, 800), 1.);
        assert!(bar.describe().contains("open-folder local "));
        bar.projects.workspaces[0].git = true;
        bar.lay_out((1280, 800), 1.);
        assert!(!bar.describe().contains("open-folder"));
    }
}
