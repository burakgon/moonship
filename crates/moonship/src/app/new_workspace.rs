//! The card for a new workspace: what is to be done, in which project, by
//! which agent and from where. One field takes the task and the rest is
//! filled in already. Starting it is the window's work, so that the next one
//! can be written while the last is still being made.
use super::{
    card::{self, Paint, tint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    multiline::Editor,
    picker::{self, Face, Item, Pick, Picker},
    projects::Workspace,
    renderer::{Align, Mark},
    sidebar::{Bar, Rect},
    text_field::visible,
    theme::Theme,
};
use crate::{
    agents::Agent,
    review::workspaces::{self, Answer, Base, Call, DEFAULT, Issue, Project},
};
use desktop::window::{self, Dropped, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};
use std::{fmt::Write as _, sync::mpsc};

/// The saved workspace a new one is made from: the project's own folder, or
/// the row it was asked for on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: String,
    pub root: String,
    pub project: String,
    pub folder: String,
    pub branch: String,
    pub git: bool,
}

impl Source {
    pub fn of(ws: &Workspace) -> Self {
        Self {
            id: ws.id.clone(),
            root: ws.root.clone(),
            project: ws.project.clone(),
            folder: ws.folder.clone(),
            branch: ws.branch.clone(),
            git: ws.git,
        }
    }
}

/// Where its work goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A branch of its own, from the newest of the project's default branch.
    Fresh,
    /// One that goes on from what its source has committed.
    Here,
    /// One from another branch, by its name and what is said of it.
    From(String, String),
    /// No branch: the project's own files.
    Folder,
}

impl Place {
    /// The branch it stands for among those the computer lists. What is said
    /// of a branch changes when it moves: its name is enough if no other has
    /// it.
    pub fn find<'a>(&self, project: &'a Project) -> Option<&'a Base> {
        let bases = &project.bases;
        match self {
            Place::Fresh => bases.iter().find(|base| base.detail == DEFAULT).or_else(|| bases.first()),
            Place::Here => bases.first(),
            Place::From(name, detail) => {
                let mut same = bases.iter().filter(|base| &base.name == name);
                let exact = same.clone().find(|base| &base.detail == detail);
                exact.or_else(|| same.next().filter(|_| same.next().is_none()))
            }
            Place::Folder => None,
        }
    }
}

/// What is to be started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub source: Source,
    pub words: String,
    /// The program's name: none for the shell.
    pub agent: String,
    pub place: Place,
    /// Whether the agent gets the words as its first message. Otherwise
    /// they name the workspace.
    pub task: bool,
    /// Whether it opens as a chat, where the agent can be one.
    pub chat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Words,
    Project,
    Agent,
    Place,
    Start,
    /// A chat or a Terminal, for an agent that can be both: a press
    /// switches it.
    Form,
}

/// What an item of its menus does.
#[derive(Clone, Debug)]
pub enum Change {
    Project(Source),
    /// Another folder of this computer.
    Folder,
    Agent(String),
    Place(Place),
    /// The list of all branches.
    Branches,
}

/// A line of one of its menus: what it says, whether it holds now, and what
/// it does.
pub enum Line {
    Choice(String, bool, Change),
    Rule,
}

pub enum Outcome {
    Stay,
    Close,
    Start,
    Menu(Part, Rect),
    /// The form was switched: the settings follow it.
    Form(bool),
}

enum Known {
    /// A folder without Git has no branches.
    Nothing,
    Reading(mpsc::Receiver<Result<Project, Issue>>),
    Read(Project),
    Failed(Issue),
}

pub struct NewWorkspace {
    pub connection: Connection,
    pub source: Source,
    pub words: Editor,
    agent: String,
    place: Place,
    /// The programs of this computer that take a first message, and whether
    /// its Moonship can pass one on.
    agents: Vec<String>,
    tasks: bool,
    /// The agents that can be a chat on this computer, and whether the one
    /// chosen opens as one.
    chat_agents: Vec<String>,
    chat: bool,
    /// Whether the computer tells work in one folder apart, and which
    /// branch the project starts from.
    names: bool,
    known: Known,
    /// Whether the computer did not answer when last looked at.
    lost: bool,
    branches: Option<Picker>,
    /// What became of the last try.
    says: Option<String>,
    hover: Option<Part>,
    held: Option<Part>,
    focus: Part,
}

/// What a program is called.
pub fn title(program: &str) -> &str {
    match Agent::named(program) {
        Some(agent) => agent.title(),
        None if program == crate::directory::ANTIGRAVITY => "Antigravity",
        None if program.is_empty() => "Terminal",
        None => program,
    }
}

struct Form {
    card: Rect,
    words: Rect,
    chips: Vec<(Part, Rect)>,
    start: Rect,
    note: Option<Rect>,
    /// Whether the branch's chip says less, to keep one row.
    short: bool,
}

const PAD: f64 = 18.;
const GAP: f64 = 6.;
const CHIP: f64 = 30.;

impl NewWorkspace {
    pub fn open(view: View, bar: &Bar, connection: Connection, source: Source, here: bool, words: String) -> Self {
        let agents = bar.projects.task_agents.clone();
        let agent = connection
            .last_program()
            .filter(|name| name.is_empty() || agents.contains(name))
            .or_else(|| agents.first().cloned())
            .unwrap_or_default();
        let mut card = Self {
            lost: connection.disconnected(),
            connection,
            place: if here { Place::Here } else { Place::Fresh },
            source,
            words: Editor::task(words),
            agent,
            agents,
            tasks: bar.projects.tasks,
            chat_agents: bar.projects.chat_agents.clone(),
            chat: false,
            names: bar.projects.named_workspaces,
            known: Known::Nothing,
            branches: None,
            says: None,
            hover: None,
            held: None,
            focus: Part::Words,
        };
        card.read(view);
        card
    }

    /// With what was asked for before, and why it came to nothing.
    pub fn again(view: View, bar: &Bar, connection: Connection, order: Order, says: String) -> Self {
        let mut card = Self::open(view, bar, connection, order.source, false, order.words);
        (card.agent, card.place, card.says, card.chat) = (order.agent, order.place, Some(says), order.chat);
        card
    }

    /// Opening agents as chats, as the settings say.
    pub fn with_form(mut self, chat: bool) -> Self {
        self.chat = chat;
        self
    }

    /// Whether the agent chosen can be a chat here: only then is its form
    /// a chip.
    fn can_chat(&self) -> bool {
        !self.agent.is_empty() && self.chat_agents.contains(&self.agent)
    }

    /// The chips, in their order.
    fn parts(&self) -> Vec<Part> {
        let mut parts = vec![Part::Project, Part::Agent];
        if self.can_chat() {
            parts.push(Part::Form);
        }
        parts.push(Part::Place);
        parts
    }

    pub fn order(&self) -> Order {
        Order {
            source: self.source.clone(),
            words: self.words.field.value.trim().to_owned(),
            agent: self.agent.clone(),
            place: if self.branching() { self.place.clone() } else { Place::Folder },
            task: self.takes_task() && !self.words.field.value.trim().is_empty(),
            chat: self.chat && self.can_chat(),
        }
    }

    fn takes_task(&self) -> bool {
        self.tasks && !self.agent.is_empty()
    }

    /// Whether there is a commit to start a branch from. While that is not
    /// known, a repository is taken to have one.
    fn branching(&self) -> bool {
        self.source.git && !matches!(&self.known, Known::Read(project) if project.bases.is_empty())
    }

    fn read(&mut self, view: View) {
        self.known = Known::Nothing;
        if !self.source.git {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), view.waker());
        let (id, folder, names) = (self.source.id.clone(), self.source.folder.clone(), self.names);
        let reading = std::thread::Builder::new().name("branches".into()).spawn(move || {
            if tx.send(branches(&connection, &id, &folder, names)).is_ok() {
                waker.wake();
            }
        });
        self.known = if reading.is_ok() { Known::Reading(rx) } else { Known::Failed(Issue::Busy) };
    }

    /// Takes what the computer told of its branches. One that was lost is
    /// asked again once it is back.
    pub fn wake(&mut self, view: View) -> bool {
        let lost = self.connection.disconnected();
        if std::mem::replace(&mut self.lost, lost) && !lost && !matches!(self.known, Known::Read(_)) {
            self.read(view);
            return true;
        }
        let Known::Reading(answer) = &self.known else { return false };
        self.known = match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Known::Failed(Issue::Offline),
            Ok(Ok(project)) => Known::Read(project),
            Ok(Err(issue)) => Known::Failed(issue),
        };
        true
    }

    fn base(&self) -> Option<&Base> {
        match &self.known {
            Known::Read(project) => self.place.find(project),
            _ => None,
        }
    }

    fn where_to(&self) -> String {
        if !self.branching() || self.place == Place::Folder {
            return "In the project folder".into();
        }
        match (&self.place, self.base()) {
            (Place::From(name, _), _) => format!("New branch from {name}"),
            (Place::Here, _) if !self.source.branch.is_empty() => format!("New branch from {}", self.source.branch),
            (_, Some(base)) if base.name != "HEAD" => format!("New branch from {}", plain(&base.name)),
            (_, Some(base)) => format!("New branch from {}", base.short),
            _ => "New branch".into(),
        }
    }

    fn note(&self) -> Option<(String, bool)> {
        if let Some(says) = &self.says {
            return Some((says.clone(), true));
        }
        if self.connection.disconnected() {
            return Some((format!("{} is not connected.", self.computer()), true));
        }
        if !self.names && (!self.branching() || self.place == Place::Folder) {
            return Some((format!("It opens as a tab of {}. Update Moonship on {} to keep it apart.", visible(&self.source.project), self.computer()), false));
        }
        match &self.known {
            Known::Failed(Issue::Old) if self.place != Place::Folder => {
                return Some((format!("Update Moonship on {} to start a branch there.", self.computer()), true));
            }
            Known::Failed(issue) if self.place != Place::Folder => return Some((issue.message().into(), true)),
            _ => {}
        }
        if !self.tasks && !self.agent.is_empty() {
            return Some((format!("Update Moonship on {} to start its agents with a task.", self.computer()), false));
        }
        None
    }

    fn computer(&self) -> &str {
        match self.connection.name() {
            "local" => "this computer",
            name => name,
        }
    }

    /// Whether the words are all said of it: an agent can also be opened
    /// with nothing to do yet.
    fn ready(&self) -> bool {
        !self.connection.disconnected() && self.words.field.value.len() <= crate::projects::TASK_LIMIT
    }

    /// What a press on a chip offers.
    pub fn menu(&self, part: Part, bar: &Bar) -> Vec<Line> {
        match part {
            Part::Project => {
                let mut lines: Vec<_> = bar
                    .projects
                    .mains()
                    .map(|ws| Line::Choice(ws.project.clone(), ws.root == self.source.root, Change::Project(Source::of(ws))))
                    .collect();
                lines.extend([Line::Rule, Line::Choice("Open Folder…".into(), false, Change::Folder)]);
                lines
            }
            Part::Agent => {
                let offer = |name: &str| Line::Choice(title(name).into(), self.agent == name, Change::Agent(name.into()));
                let mut lines: Vec<_> = self.agents.iter().map(|name| offer(name)).collect();
                lines.extend([Line::Rule, offer("")]);
                lines
            }
            Part::Place if self.branching() => {
                let mut lines = Vec::new();
                let mut offer = |name: &str, place: Place| {
                    let holds = self.place == place;
                    lines.push(Line::Choice(format!("New Branch from {name}"), holds, Change::Place(place)));
                };
                let mut named = Vec::new();
                if let Known::Read(project) = &self.known
                    && let Some(base) = Place::Fresh.find(project)
                {
                    offer(plain(&base.name), Place::Fresh);
                    named.push(plain(&base.name).to_owned());
                }
                if !self.source.branch.is_empty() && !named.contains(&self.source.branch) {
                    offer(&self.source.branch, Place::Here);
                    named.push(self.source.branch.clone());
                }
                if let Place::From(name, _) = &self.place {
                    offer(name, self.place.clone());
                }
                if matches!(&self.known, Known::Read(project) if project.bases.len() > named.len()) {
                    lines.push(Line::Choice("Other Branch…".into(), false, Change::Branches));
                }
                lines.extend([Line::Rule, Line::Choice("Work in the Project Folder".into(), self.place == Place::Folder, Change::Place(Place::Folder))]);
                lines
            }
            _ => vec![],
        }
    }

    pub fn change(&mut self, view: View, change: Change) {
        self.says = None;
        self.focus = Part::Words;
        match change {
            Change::Project(source) => {
                if source.root != self.source.root {
                    self.source = source;
                    // A choice of files or a branch was about the last one.
                    self.place = Place::Fresh;
                    self.read(view);
                }
            }
            Change::Agent(name) => {
                self.connection.remember_program(&name);
                self.agent = name;
            }
            Change::Place(place) => self.place = place,
            Change::Branches => {
                let at = self.base().and_then(|base| self.found("").iter().position(|found| found.key == base.key));
                self.branches = Some(Picker::on(at.unwrap_or(0)));
            }
            Change::Folder => {}
        }
    }

    /// The branches that have every word of a query.
    fn found(&self, query: &str) -> Vec<&Base> {
        let Known::Read(project) = &self.known else { return vec![] };
        let query = super::search::fold(query.trim());
        let has = |base: &&Base| {
            let text = super::search::fold(&format!("{} {} {}", base.name, base.detail, base.short));
            query.split_whitespace().all(|word| text.contains(word))
        };
        project.bases.iter().filter(has).collect()
    }

    fn form(&self, size: (usize, usize), scale: f64) -> Form {
        let px = |n: f64| (n * scale).round() as i32;
        let wide = picker::place(size, scale, px(100.)).width - 2 * px(PAD);
        let width = px(86.);
        let parts = self.parts();
        let widths_of = |short: bool| -> Vec<i32> {
            parts
                .iter()
                .map(|&part| {
                    let caret = if self.opens(part) { 18. } else { 0. };
                    px(10. + if part == Part::Project { 18. } else { 16. } + 7. + Style::Tab.wide(&self.label_as(part, short)) + caret + 11.)
                })
                .collect()
        };
        let gap = px(GAP);
        let over = |widths: &[i32]| widths.iter().sum::<i32>() + gap * widths.len() as i32 + width > wide;
        // One row beside Start, as long as it can be: the branch says less
        // first, then the project's and the agent's names end short; only
        // a narrow card takes a second row.
        let mut short = false;
        let mut widths = widths_of(false);
        if over(&widths) {
            short = true;
            widths = widths_of(true);
        }
        let named: Vec<usize> = parts.iter().enumerate().filter(|(_, p)| matches!(p, Part::Project | Part::Agent)).map(|(i, _)| i).collect();
        while over(&widths) {
            let Some(&longest) = named.iter().filter(|&&i| widths[i] > px(90.)).max_by_key(|&&i| widths[i]) else { break };
            widths[longest] -= 1;
        }
        let two = over(&widths);
        if two {
            short = false;
            widths = widths_of(false);
        }
        let fit = |widths: &mut [i32], room: i32| {
            // The longest gives way first.
            while widths.iter().sum::<i32>() + gap * widths.len() as i32 > room + gap {
                let Some(longest) = widths.iter_mut().max().filter(|width| **width > px(36.)) else { break };
                *longest -= 1;
            }
        };
        if two {
            let (first, second) = widths.split_at_mut(parts.len() - 1);
            fit(first, wide);
            fit(second, wide - width - gap);
        }
        let row = px(CHIP) + gap;
        let note = if self.note().is_some() { px(26.) } else { 0 };
        let fixed = 2 * px(PAD) + px(10.) + px(CHIP + 2.) + if two { row } else { 0 } + note;
        let room = size.1 as i32 - 2 * px(8.) - fixed;
        // It grows with what is written, up to half of the window.
        let high = self.words.height(wide, scale).max(px(104.)).min((size.1 as i32 / 2).max(px(104.))).min(room).max(px(26.));
        let card = picker::place(size, scale, fixed + high);
        let words = Rect { x: card.x + px(PAD), y: card.y + px(PAD), width: wide, height: high };
        let y = words.y + high + px(10.);
        let last = if two { y + row } else { y };
        let start = Rect { x: words.x + wide - width, y: last, width, height: px(CHIP + 2.) };
        let mut x = words.x;
        let chips = parts
            .iter()
            .enumerate()
            .map(|(at, &part)| {
                if two && part == Part::Place {
                    x = words.x;
                }
                let top = if part == Part::Place { last } else { y };
                let rect = Rect { x, y: top + px(1.), width: widths[at], height: px(CHIP) };
                x += widths[at] + gap;
                (part, rect)
            })
            .collect();
        let note = (note > 0).then(|| Rect { x: words.x + px(4.), y: start.y + start.height + px(8.), width: wide - px(8.), height: px(18.) });
        Form { card, words, chips, start, note, short }
    }

    /// Whether a chip opens a menu. The form's switches, with two to
    /// choose from.
    fn opens(&self, part: Part) -> bool {
        part != Part::Form && (part != Part::Place || self.branching())
    }

    /// What a chip says; the branch's in fewer words where `short`.
    fn label_as(&self, part: Part, short: bool) -> String {
        match part {
            Part::Place if short => {
                let whole = self.where_to();
                match whole.strip_prefix("New branch from ") {
                    Some(base) => visible(&format!("From {base}")),
                    None if whole == "In the project folder" => "Project folder".into(),
                    None => visible(&whole),
                }
            }
            part => self.label(part),
        }
    }

    fn label(&self, part: Part) -> String {
        match part {
            Part::Project => visible(&self.source.project),
            Part::Agent => title(&self.agent).into(),
            Part::Place => visible(&self.where_to()),
            Part::Form if self.chat => "Chat".into(),
            Part::Form => "Terminal".into(),
            Part::Words | Part::Start => String::new(),
        }
    }

    fn hint(&self) -> String {
        if self.takes_task() { format!("What should {} do?", title(&self.agent)) } else { "Name this workspace".into() }
    }

    /// The part at a pixel. A chip with nothing to choose only says something.
    fn at(&self, form: &Form, x: f64, y: f64) -> Option<Part> {
        let chip = form.chips.iter().find(|(part, rect)| rect.contains(x, y) && (self.opens(*part) || *part == Part::Form)).map(|(part, _)| *part);
        chip.or_else(|| form.start.contains(x, y).then_some(Part::Start)).or_else(|| form.words.contains(x, y).then_some(Part::Words))
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        if self.branches.is_some() {
            return self.branch_input(view, event, size, scale);
        }
        let form = self.form(size, scale);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => return self.key(view, key, &form, scale),
            Event::Text(words) | Event::Paste(words) => {
                self.focus = Part::Words;
                self.write(words);
            }
            Event::Marked { text, selected } => {
                self.focus = Part::Words;
                self.words.field.composing.clone_from(text);
                self.words.field.composing_cursor = *selected;
            }
            Event::Copy => {
                if let Some(words) = self.words.field.selected_text() {
                    let _ = view.set_pasteboard_text(words);
                }
            }
            Event::Drop { items, .. } => {
                let words = items.iter().map(|item| match item {
                    Dropped::File(path) if path.contains(char::is_whitespace) => format!("\"{path}\" "),
                    Dropped::File(path) => format!("{path} "),
                    Dropped::Text(text) => text.clone(),
                });
                let words: String = words.collect();
                self.write(&words);
            }
            Event::Scroll(scroll) if form.words.contains(scroll.x, scroll.y) => {
                self.words.scroll(scroll.dy, scroll.precise, form.words, scale);
            }
            Event::Left => (self.hover, self.held) = (None, None),
            Event::Mouse(mouse) => {
                if self.words.mouse(mouse, form.words, scale) {
                    self.focus = Part::Words;
                    return Outcome::Stay;
                }
                let part = self.at(&form, mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match part {
                            Some(Part::Words) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        self.hover = part;
                    }
                    MouseKind::Down if mouse.button == 0 => {
                        if !form.card.contains(mouse.x, mouse.y) {
                            return Outcome::Close;
                        }
                        self.held = part;
                        // A menu opens on the press, as everywhere.
                        if let Some(chip) = part.filter(|part| !matches!(part, Part::Start | Part::Words)) {
                            return self.press(chip, &form);
                        }
                    }
                    MouseKind::Up if self.held.take() == Some(Part::Start) && part == Some(Part::Start) => return self.press(Part::Start, &form),
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn write(&mut self, words: &str) {
        self.says = None;
        if !self.words.insert(words) {
            self.says = Some("That is too long for a first message. Put it in a file and name the file here.".into());
        }
    }

    fn press(&mut self, part: Part, form: &Form) -> Outcome {
        match part {
            Part::Words => Outcome::Stay,
            Part::Start if self.ready() => Outcome::Start,
            Part::Start => Outcome::Stay,
            Part::Form => {
                self.held = None;
                self.chat = !self.chat;
                Outcome::Form(self.chat)
            }
            part => {
                self.held = None;
                let rect = form.chips.iter().find(|(chip, _)| *chip == part).map_or(form.start, |(_, rect)| *rect);
                if self.opens(part) { Outcome::Menu(part, rect) } else { Outcome::Stay }
            }
        }
    }

    fn key(&mut self, view: View, key: &Key, form: &Form, scale: f64) -> Outcome {
        let held = key.modifiers & (modifiers::SHIFT | modifiers::OPTION);
        if !key.composing {
            match key.code {
                0x35 => return if key.repeat { Outcome::Stay } else { Outcome::Close },
                0x24 | 0x4c if self.focus != Part::Words => return if key.repeat { Outcome::Stay } else { self.press(self.focus, form) },
                // Shift or Option writes another line.
                0x24 | 0x4c if held == 0 => return if key.repeat { Outcome::Stay } else { self.press(Part::Start, form) },
                0x24 | 0x4c => {
                    self.write("\n");
                    return Outcome::Stay;
                }
                0x30 => {
                    let order: Vec<_> = [Part::Words, Part::Project, Part::Agent, Part::Form, Part::Place, Part::Start]
                        .into_iter()
                        .filter(|part| self.opens(*part) || *part == Part::Form && self.can_chat())
                        .collect();
                    let at = order.iter().position(|part| *part == self.focus).unwrap_or(0);
                    let by = if key.modifiers & modifiers::SHIFT != 0 { order.len() - 1 } else { 1 };
                    self.focus = order[(at + by) % order.len()];
                    return Outcome::Stay;
                }
                0x31 | 0x7d if self.focus != Part::Words => return if key.repeat { Outcome::Stay } else { self.press(self.focus, form) },
                _ => {}
            }
        }
        self.focus = Part::Words;
        let before = self.words.field.value.len();
        self.words.key(view, key, form.words, scale);
        if self.words.field.value.len() != before {
            self.says = None;
        }
        Outcome::Stay
    }

    fn branch_input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        let Some(mut list) = self.branches.take() else { return Outcome::Stay };
        let found = self.found(&list.text.value);
        let layout = list.lay_out(size, scale, (found.len(), self.found("").len()), None);
        match list.input(view, event, &layout) {
            Pick::Take(at) => {
                if let Some(base) = found.get(at) {
                    self.place = if base.detail == DEFAULT { Place::Fresh } else { Place::From(base.name.clone(), base.detail.clone()) };
                }
            }
            // The words are still there.
            Pick::Back | Pick::Close => {}
            Pick::Stay | Pick::Typed | Pick::Done => self.branches = Some(list),
        }
        Outcome::Stay
    }

    pub fn failed(&mut self, reason: String) {
        self.says = Some(reason);
    }

    pub fn select_all(&mut self) {
        match &mut self.branches {
            Some(list) => list.text.select_all(),
            None => self.words.select_all(),
        }
    }

    /// Draws it over the window, and tells where the caret is.
    pub fn draw(&self, bar: &Bar, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        picker::behind(size, theme, marks);
        if let Some(list) = &self.branches {
            let found = self.found(&list.text.value);
            let layout = list.lay_out(size, scale, (found.len(), self.found("").len()), None);
            return Some(list.draw(&layout, theme, "Start from which branch?", "No branch found", None, |at| branch(found[at]), marks));
        }
        let c = &theme.chrome;
        let form = self.form(size, scale);
        card::frame(form.card, scale, theme, marks);
        let mut p = Paint { marks, scale };
        let writing = self.focus == Part::Words;
        let caret = self.words.draw_focused(&mut p, form.words, theme, &self.hint(), writing);
        for (part, r) in form.chips {
            let lit = (self.opens(part) || part == Part::Form) && (self.hover == Some(part) || self.held == Some(part));
            if self.focus == part {
                card::ring(&mut p, r, 9., theme);
            }
            p.fill(r, 9., tint(c.label, if lit { 0x20 } else { 0x12 }));
            let mut x = r.x + p.px(10.);
            if part == Part::Project {
                let (letters, hue) = bar.tile(&self.source.root, &self.source.project);
                let (ink, under) = theme.hue(hue);
                let side = p.px(18.);
                let tile = Rect { x: r.x + p.px(7.), y: r.y + (r.height - side) / 2, width: side, height: side };
                p.fill(tile, 5.5, under);
                p.text(tile, &letters, Style::Chip, Align::Center, ink);
                x = tile.x + side + p.px(7.);
            } else {
                let icon = match part {
                    Part::Agent if self.agent.is_empty() => Icon::Prompt,
                    Part::Agent => Icon::Agent,
                    Part::Form if self.chat => Icon::Chat,
                    Part::Form => Icon::Prompt,
                    _ if self.branching() && self.place != Place::Folder => Icon::Branch,
                    _ => Icon::Folder,
                };
                p.sized(Rect { x, width: p.px(14.), ..r }, icon, 14., c.secondary);
                x += p.px(21.);
            }
            let mut end = r.x + r.width - p.px(10.);
            if self.opens(part) {
                p.sized(Rect { x: end - p.px(10.), width: p.px(12.), ..r }, Icon::Down, 12., c.tertiary);
                end -= p.px(14.);
            }
            p.text(Rect { x, width: end - x + 1, ..r }, &self.label_as(part, form.short), Style::Tab, Align::Start, c.label);
        }
        let ready = self.ready();
        let faint = if !ready { 0x50 } else if self.hover == Some(Part::Start) { 0xdd } else { 0xff };
        if self.focus == Part::Start {
            card::ring(&mut p, form.start, 9., theme);
        }
        p.fill(form.start, 9., tint(c.label, faint));
        let name = Rect { x: form.start.x + p.px(14.), ..form.start };
        p.text(name, "Start", Style::Heading, Align::Start, c.card);
        let [from, to] = [c.card, c.label];
        let dim = std::array::from_fn(|i| ((u16::from(from[i]) * 6 + u16::from(to[i]) * 4) / 10) as u8);
        p.text(Rect { width: form.start.width - p.px(13.), ..form.start }, "⏎", Style::Heading, Align::End, dim);
        if let (Some(r), Some((says, wrong))) = (form.note, self.note()) {
            p.text(r, &says, Style::Note, Align::Start, if wrong { theme.status_label("error") } else { c.secondary });
        }
        writing.then_some(caret)
    }

    /// Why a chip says what it says, at a pixel.
    pub fn tip(&self, x: f64, y: f64, size: (usize, usize), scale: f64) -> Option<String> {
        if self.branches.is_some() {
            return None;
        }
        let form = self.form(size, scale);
        let (part, _) = form.chips.iter().find(|(_, rect)| rect.contains(x, y))?;
        Some(match part {
            Part::Project => self.source.folder.clone(),
            Part::Agent => return None,
            Part::Form if self.chat => format!("{} opens as a chat. Press to open it in a Terminal", title(&self.agent)),
            Part::Form => format!("{} opens in a Terminal. Press to open it as a chat", title(&self.agent)),
            _ if !self.source.git => "Without Git there are no branches: it works in the project folder".into(),
            _ if !self.branching() => "Make the first commit to start branches".into(),
            _ if self.place == Place::Folder => "In the project folder: it works on the same files as the project".into(),
            // Its whole words, where the chip says less.
            _ if form.short => format!("{}. A folder and a branch of its own. What is not committed stays where it is", visible(&self.where_to())),
            _ => "A folder and a branch of its own. What is not committed stays where it is".into(),
        })
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let mut out = String::new();
        if let Some(list) = &self.branches {
            let found = self.found(&list.text.value);
            let layout = list.lay_out(size, scale, (found.len(), self.found("").len()), None);
            return list.describe(&layout, |at| branch(found[at]));
        }
        let form = self.form(size, scale);
        let reading = if matches!(self.known, Known::Reading(_)) { " reading" } else { "" };
        let _ = writeln!(out, "new-workspace card {}{reading}", form.card);
        let _ = writeln!(out, "new-words field {}{} text {}", form.words, self.words.field.describe(), visible(&self.words.field.value.replace('\n', "⏎")));
        let _ = writeln!(out, "new-hint field {} {}", form.words, self.hint());
        for (part, rect) in form.chips {
            let name = match part {
                Part::Project => "project",
                Part::Agent => "agent",
                Part::Form => "form",
                _ => "place",
            };
            let focus = if self.focus == part { " focus" } else { "" };
            let _ = writeln!(out, "chip {name} {rect}{focus} {}", self.label_as(part, form.short));
        }
        let _ = writeln!(out, "button start {}{}", form.start, if self.ready() { "" } else { " off" });
        if let (Some(rect), Some((says, wrong))) = (form.note, self.note()) {
            let _ = writeln!(out, "new-note {} {rect} {says}", if wrong { "wrong" } else { "plain" });
        }
        out
    }
}

/// What is said of most of them says nothing.
fn branch(base: &Base) -> Item<'_> {
    let detached = base.name == "HEAD";
    Item {
        face: Face::Icon(Icon::Branch),
        name: if detached { "Current commit".into() } else { base.name.as_str().into() },
        aside: if detached { base.short.as_str().into() } else { "".into() },
        end: if base.detail == "Local branch" { "".into() } else { base.detail.as_str().into() },
        state: None,
    }
}

/// The default branch goes by its own name, wherever its newest commit is.
fn plain(name: &str) -> &str {
    name.strip_prefix("origin/").unwrap_or(name)
}

/// What a computer knows of the branches of a saved workspace's project.
/// One that keeps no names is not asked for the default branch: it would
/// refuse the question.
pub fn branches(connection: &Connection, id: &str, folder: &str, names: bool) -> Result<Project, Issue> {
    if connection.retired() || connection.stale() {
        return Err(Issue::Offline);
    }
    let stream = connection.stream(false).map_err(|_| Issue::Offline)?;
    let call = Call::saved(id, folder);
    match workspaces::run(stream, connection.remote(), if names { call.with_default() } else { call })? {
        Answer::Project(project) => Ok(project),
        _ => Err(Issue::Check),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The card for a project on a computer that keeps names, or does not.
    fn card(names: bool, git: bool) -> NewWorkspace {
        let folder = "/work/orbit".to_owned();
        NewWorkspace {
            connection: Connection::default(),
            source: Source { id: "7f".into(), root: folder.clone(), project: "orbit".into(), folder, branch: String::new(), git },
            words: Editor::task(String::new()),
            agent: String::new(),
            place: Place::Fresh,
            agents: vec![],
            tasks: names,
            chat_agents: vec![],
            chat: false,
            names,
            known: Known::Nothing,
            lost: false,
            branches: None,
            says: None,
            hover: None,
            held: None,
            focus: Part::Words,
        }
    }

    #[test]
    fn an_agent_that_can_be_a_chat_has_its_form_as_a_chip_that_switches() {
        let mut card = card(true, true);
        card.agents = vec!["claude".into(), "codex".into()];
        card.chat_agents = vec!["claude".into()];
        card.agent = "codex".into();
        assert_eq!(card.parts(), [Part::Project, Part::Agent, Part::Place]);
        card.agent = "claude".into();
        assert_eq!(card.parts(), [Part::Project, Part::Agent, Part::Form, Part::Place]);
        assert_eq!((card.label(Part::Form), card.order().chat), ("Terminal".to_owned(), false));
        let form = card.form((1280, 800), 2.);
        assert!(matches!(card.press(Part::Form, &form), Outcome::Form(true)));
        assert_eq!((card.label(Part::Form), card.order().chat), ("Chat".to_owned(), true));
        // A shell is no chat, whatever was chosen for agents.
        card.agent = String::new();
        assert!(!card.order().chat);
    }

    #[test]
    fn a_computer_before_0_16_says_what_becomes_of_work_in_a_folder_it_has() {
        let tab = Some(("It opens as a tab of orbit. Update Moonship on this computer to keep it apart.".to_owned(), false));
        assert_eq!(card(true, false).note(), None);
        assert_eq!(card(false, false).note(), tab);
        let mut shared = card(false, true);
        assert_eq!(shared.note(), None, "a branch is kept apart by every version");
        shared.place = Place::Folder;
        assert_eq!(shared.note(), tab);
    }

    #[test]
    fn one_that_is_too_old_for_branches_is_called_by_its_name() {
        let mut card = card(false, true);
        card.known = Known::Failed(Issue::Old);
        assert_eq!(card.note(), Some(("Update Moonship on this computer to start a branch there.".into(), true)));
    }
}
