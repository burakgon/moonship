//! The Agents card: the profiles of each computer that is connected, what
//! each plan has left, and the small forms that change them. Every change
//! goes to the profile's own computer as `Request::Profiles`, this one's
//! too, and the card draws from its answer.
use super::{
    card::{self, Paint, tint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    new_tab::{self, Profile, Told, Tone},
    picker,
    projects::{array, number, text},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{TextField, visible},
    theme::Theme,
};
use crate::agents::Agent;
use crate::usage::Problem;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::sync::mpsc;

/// A computer's part of the card.
pub struct Section {
    /// Its name in the list, `local` for this one, and as a person calls it.
    pub computer: String,
    pub title: String,
    pub connection: Connection,
    /// None for a computer of before profiles.
    pub profiles: Option<Vec<Profile>>,
    /// What is wrong in its file, a sentence each.
    pub problems: Vec<String>,
    /// This computer's file of profiles, as its Core named it.
    pub file: String,
    asking: Option<mpsc::Receiver<Answer>>,
}

impl Section {
    pub fn new(computer: String, title: String, connection: Connection, profiles: Option<Vec<Profile>>) -> Self {
        Section { computer, title, connection, profiles, problems: vec![], file: String::new(), asking: None }
    }

    /// Takes what the computer told of its profiles.
    fn told(&mut self, body: &str) -> Option<String> {
        let root = crate::json::parse(body)?;
        self.profiles = Some(new_tab::profiles(&root)?);
        self.problems = problems(body, &root);
        if !self.connection.remote() {
            self.file = text(&root, "file").unwrap_or_default();
        }
        text(&root, "added")
    }

    /// The agents installed there: those that have a profile of their own.
    fn installed(&self) -> Vec<Agent> {
        let mut agents: Vec<Agent> = self.profiles.iter().flatten().map(|profile| profile.agent).collect();
        agents.dedup();
        agents
    }
}

/// What is wrong in a file of profiles, as sentences: `Line 4: …`.
pub fn problems(body: &str, root: &crate::json::Value) -> Vec<String> {
    let said = |v: &crate::json::Value| {
        let problem = text(v, "problem")?;
        Some(match v.get("line").and_then(|line| number(body, line)) {
            Some(line) => format!("Line {line}: {problem}"),
            None => problem,
        })
    };
    array(root, "profileProblems").map(|all| all.iter().filter_map(said).collect()).unwrap_or_default()
}

/// What a row says after its title: the plan, then every window in its
/// own tone, or that it is signed out; nothing where nothing was read.
pub fn row_parts(told: Option<&Told>, now: u64, offset: i64) -> Vec<(String, Tone)> {
    let mut parts = match told {
        Some(Told::Left(usage, _)) if !usage.plan.is_empty() => vec![(usage.plan.clone(), Tone::Plain)],
        _ => Vec::new(),
    };
    parts.extend(told.map(|told| new_tab::head_parts(told, now, offset)).unwrap_or_default());
    parts
}

/// The same as words alone.
pub fn row_words(told: Option<&Told>, now: u64, offset: i64) -> String {
    row_parts(told, now, offset).into_iter().map(|(words, _)| words).collect::<Vec<_>>().join(" · ")
}

/// The face of what is typed in a form: fixed-width for arguments and a
/// path alone.
fn face(change: Option<Change>) -> Style {
    if matches!(change, Some(Change::Arguments | Change::Login)) { Style::Code } else { Style::Body }
}

const FILE: &str = "Open Profiles File";

/// Whether an agent can have a login of its own: a home Moonship gives it.
pub fn has_login(agent: Agent) -> bool {
    matches!(agent, Agent::Claude | Agent::Codex)
}

/// The folder Moonship proposes for a profile's own login: by its agent
/// and name, never one for two agents.
pub fn home_for(id: &str) -> String {
    format!("~/.config/moonship/homes/{}", id.replace('@', "-"))
}

/// Whether two homes are the same folder, as a file of profiles says them.
fn same_folder(one: &str, other: &str) -> bool {
    let bare = |home: &str| home.trim().trim_end_matches('/').to_owned();
    !bare(one).is_empty() && bare(one) == bare(other)
}

/// The profile other than `id` whose home `home` is already.
fn home_of<'a>(profiles: &'a [Profile], home: &str, id: &str) -> Option<&'a Profile> {
    profiles.iter().find(|profile| profile.id != id && same_folder(&profile.home, home))
}

/// What is said of a folder that is another profile's home.
fn taken(home: &str, profile: &Profile) -> String {
    format!("{home} is the home of {} already: give it another folder.", profile.title)
}

/// What a form's computer answered: its list as told last, the id an add
/// was told, and what it refused.
#[derive(Default)]
struct Answer {
    body: Option<String>,
    added: Option<String>,
    refused: Option<String>,
}

/// What a ⋯ of a row offers, by what it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Rename,
    Arguments,
    Login,
    SignIn,
    Remove,
}

impl Change {
    pub fn label(self) -> &'static str {
        match self {
            Change::Rename => "Rename…",
            Change::Arguments => "Arguments…",
            Change::Login => "Its Own Login…",
            Change::SignIn => "Open to Sign In",
            Change::Remove => "Remove…",
        }
    }

    /// Those a profile has: an agent's own has neither a name to change nor
    /// a Remove; a login of its own only Claude Code and Codex have.
    pub fn of(profile: &Profile) -> Vec<Change> {
        let own = !profile.id.contains('@');
        [Change::Rename, Change::Arguments, Change::Login, Change::SignIn, Change::Remove]
            .into_iter()
            .filter(|change| match change {
                Change::Rename | Change::Remove => !own,
                Change::Login => has_login(profile.agent),
                _ => true,
            })
            .collect()
    }
}

/// A small form in the card's place: a line of text, Save, Esc back.
pub struct Form {
    /// None to add a profile.
    pub change: Option<Change>,
    pub section: usize,
    pub id: String,
    pub agent: Agent,
    pub field: TextField,
    /// A login of its own.
    pub own: bool,
    focus: Spot,
    pub problem: Option<String>,
    sending: Option<mpsc::Receiver<Answer>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Spot {
    Refresh,
    Row(usize, String),
    SignIn(usize, String),
    More(usize, String),
    Add(usize),
    File,
    Field,
    Check,
    Agent,
    Save,
    Back,
}

pub enum Outcome {
    Stay,
    Close,
    /// The ⋯ of a row, under it.
    More(usize, String, Rect),
    /// The agents that can be added there, under their chip.
    Agents(Rect),
    SignIn(usize, Profile),
    Open(String),
    Refresh,
}

pub struct Agents {
    pub sections: Vec<Section>,
    pub form: Option<Form>,
    focus: Option<Spot>,
    hover: Option<Spot>,
    top: f64,
}

/// Sizes, in points.
const WIDE: f64 = 760.;
const PAD: f64 = 22.;
const HEAD: f64 = 56.;
const SECTION: f64 = 30.;
const ROW: f64 = 36.;
const LINE: f64 = 20.;
const FOOT: f64 = 40.;
const TITLE: f64 = 200.;
const EARLIER: &str = "An earlier Moonship: update it to set up agents there";

struct Layout {
    card: Rect,
    title: Rect,
    list: Rect,
    spots: Vec<(Spot, Rect)>,
    /// Each section's heading, its rows, and the lines under them.
    headings: Vec<(usize, Rect)>,
    rows: Vec<(usize, usize, Rect)>,
    lines: Vec<(usize, String, Rect)>,
    full: i32,
}

impl Layout {
    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        let inside = |spot: &Spot| matches!(spot, Spot::Refresh | Spot::Field | Spot::Check | Spot::Agent | Spot::Save | Spot::Back) || self.list.contains(x, y);
        self.spots.iter().rev().find(|(spot, r)| r.contains(x, y) && inside(spot)).map(|(spot, _)| spot.clone())
    }

    fn rect(&self, spot: &Spot) -> Option<Rect> {
        self.spots.iter().find(|(s, _)| s == spot).map(|(_, r)| *r)
    }
}

fn wide(style: Style, text: &str, scale: f64) -> i32 {
    (style.wide(text) * scale).ceil() as i32
}

impl Agents {
    pub fn open(sections: Vec<Section>, waker: &Waker) -> Self {
        let mut card = Agents { sections, form: None, focus: None, hover: None, top: 0. };
        card.ask(waker, false);
        card
    }

    /// Asks each computer for its profiles as they are now, and each plan
    /// what it has left: anew, with `fresh`.
    pub fn ask(&mut self, waker: &Waker, fresh: bool) {
        for section in &mut self.sections {
            if section.profiles.is_none() {
                continue;
            }
            let ids: Vec<String> = section.profiles.iter().flatten().map(|profile| profile.id.clone()).collect();
            section.connection.ask_usage(&ids, waker, fresh);
            if section.asking.is_none() {
                section.asking = Some(send(section.connection.clone(), vec![vec![]], false, waker.clone()));
            }
        }
    }

    /// Takes what came; whether anything did.
    pub fn poll(&mut self, waker: &Waker) -> bool {
        let mut came = false;
        for section in &mut self.sections {
            let Some(answer) = section.asking.as_ref().and_then(|rx| rx.try_recv().ok()) else { continue };
            section.asking = None;
            came = true;
            if let Some(body) = answer.body {
                section.told(&body);
            }
        }
        let Some(form) = &mut self.form else { return came };
        let Some(answer) = form.sending.as_ref().and_then(|rx| rx.try_recv().ok()) else { return came };
        form.sending = None;
        let section = &mut self.sections[form.section];
        if let Some(body) = &answer.body {
            section.told(body);
            let ids: Vec<String> = section.profiles.iter().flatten().map(|profile| profile.id.clone()).collect();
            section.connection.ask_usage(&ids, waker, false);
        }
        match (answer.refused, answer.added) {
            (None, _) => self.form = None,
            // Added, but not given its own login: the form is that of its
            // login now, and Save asks that again.
            (Some(why), Some(added)) if form.change.is_none() => {
                let field = TextField::new(home_for(&added), false);
                *form = Form { change: Some(Change::Login), section: form.section, id: added, agent: form.agent, field, own: true, focus: Spot::Field, problem: Some(why), sending: None };
            }
            // What it refuses stands under the field, in its words.
            (Some(why), _) => form.problem = Some(why),
        }
        true
    }

    pub fn profile(&self, section: usize, id: &str) -> Option<&Profile> {
        self.sections.get(section)?.profiles.as_ref()?.iter().find(|profile| profile.id == id)
    }

    /// The form of a change a ⋯ offered; Open to Sign In is the window's.
    pub fn begin(&mut self, section: usize, id: &str, change: Change) {
        let Some(profile) = self.profile(section, id).cloned() else { return };
        let value = match change {
            Change::Rename => profile.name.clone(),
            Change::Arguments => profile.arguments.clone(),
            Change::Login if profile.home.is_empty() => home_for(&profile.id),
            Change::Login => profile.home.clone(),
            Change::SignIn | Change::Remove => String::new(),
        };
        let focus = if change == Change::Login { Spot::Check } else { Spot::Field };
        self.form = Some(Form { change: Some(change), section, id: profile.id.clone(), agent: profile.agent, field: TextField::new(value, true), own: !profile.home.is_empty(), focus, problem: None, sending: None });
    }

    /// The form that adds a profile on a computer.
    pub fn add(&mut self, section: usize) {
        let Some(agent) = self.sections.get(section).and_then(|s| s.installed().first().copied()) else { return };
        self.form = Some(Form { change: None, section, id: String::new(), agent, field: TextField::default(), own: has_login(agent), focus: Spot::Field, problem: None, sending: None });
    }

    /// The agents a profile can be added for, on the form's computer.
    pub fn installed(&self) -> Vec<Agent> {
        self.form.as_ref().and_then(|form| self.sections.get(form.section)).map(Section::installed).unwrap_or_default()
    }

    pub fn choose_agent(&mut self, agent: Agent) {
        if let Some(form) = &mut self.form {
            form.agent = agent;
            form.own = has_login(agent);
            form.problem = None;
        }
    }

    pub fn select_all(&mut self) {
        if let Some(form) = &mut self.form {
            form.field.select_all();
        }
    }

    /// What the form sends its computer, in the words of `moonship
    /// profiles`, as typed; an add's own login is asked after, of the id it
    /// was told.
    pub fn words(form: &Form) -> Result<Vec<Vec<String>>, String> {
        let set = |key: &str, value: &str| vec!["set".to_owned(), form.id.clone(), key.to_owned(), value.to_owned()];
        let value = form.field.value.trim();
        Ok(match form.change {
            Some(Change::Rename) if value.is_empty() => return Err("A profile needs a name, as Work.".into()),
            Some(Change::Rename) => vec![set("name", value)],
            Some(Change::Arguments) if crate::settings::words(value).is_none() => return Err("A quote is left open.".into()),
            Some(Change::Arguments) => vec![set("arguments", value)],
            Some(Change::Login) if form.own && value.is_empty() => return Err("Say where its own login is kept.".into()),
            Some(Change::Login) => vec![set("home", if form.own { value } else { "" })],
            Some(Change::Remove) => vec![vec!["remove".to_owned(), form.id.clone()]],
            Some(Change::SignIn) => vec![],
            None if value.is_empty() => return Err("A profile needs a name, as Work.".into()),
            None => vec![vec!["add".to_owned(), form.agent.name().to_owned(), value.to_owned()]],
        })
    }

    fn save(&mut self, waker: &Waker) {
        let Some(form) = &mut self.form else { return };
        if form.sending.is_some() {
            return;
        }
        // A folder is the home of one profile alone.
        let profiles = self.sections[form.section].profiles.as_deref().unwrap_or_default();
        let value = form.field.value.trim();
        let guess = format!("{}@{}", form.agent.name(), slug_of(value));
        let (home, id) = match form.change {
            Some(Change::Login) if form.own => (value.to_owned(), form.id.clone()),
            // The id it is likely given; another, where that is someone's.
            None if form.own && has_login(form.agent) && !profiles.iter().any(|profile| profile.id == guess) => (home_for(&guess), guess),
            _ => (String::new(), String::new()),
        };
        if let Some(owner) = home_of(profiles, &home, &id) {
            form.problem = Some(taken(&home, owner));
            return;
        }
        match Self::words(form) {
            Err(why) => form.problem = Some(why),
            Ok(words) => {
                form.problem = None;
                let connection = self.sections[form.section].connection.clone();
                let home = form.change.is_none() && form.own && has_login(form.agent);
                form.sending = Some(send(connection, words, home, waker.clone()));
            }
        }
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let margin = px(12.);
        let width = px(WIDE).min(size.0 as i32 - 2 * margin).max(0);
        let most = size.1 as i32 - 2 * px(8.);
        let mut spots = vec![];
        let (mut headings, mut rows, mut lines) = (vec![], vec![], vec![]);
        // Every section's height, at its place under the head.
        let mut full = 0;
        let content: i32 = match &self.form {
            Some(form) => px(form_height(form)),
            None => {
                for section in &self.sections {
                    full += px(SECTION);
                    full += match &section.profiles {
                        None => px(LINE),
                        Some(profiles) => px(ROW) * profiles.len() as i32 + px(LINE) * section.problems.len() as i32 + px(FOOT),
                    };
                }
                full
            }
        };
        let height = (px(HEAD) + content + px(14.)).min(most);
        let card = Rect { x: (size.0 as i32 - width) / 2, y: px(84.).min((size.1 as i32 - height) / 3).max(px(8.)), width, height };
        let (x, inner) = (card.x + px(PAD), card.width - 2 * px(PAD));
        let title = Rect { x, y: card.y + px(18.), width: inner, height: px(24.) };
        let list = Rect { x: card.x + px(12.), y: card.y + px(HEAD), width: card.width - 2 * px(12.), height: (height - px(HEAD) - px(14.)).max(0) };
        if let Some(form) = &self.form {
            self.form_spots(form, &mut spots, &mut lines, list, x, inner, scale);
            return Layout { card, title, list, spots, headings, rows, lines, full: 0 };
        }
        let esc = wide(Style::Message, "Esc", scale);
        let refresh = wide(Style::Tab, "Refresh", scale) + px(24.);
        spots.push((Spot::Refresh, Rect { x: x + inner - esc - px(14.) - refresh, y: title.y - px(2.), width: refresh, height: px(28.) }));
        let mut y = list.y - (self.top * scale).round() as i32;
        let end = x + inner;
        for (at, section) in self.sections.iter().enumerate() {
            headings.push((at, Rect { x, y, width: inner, height: px(SECTION) }));
            y += px(SECTION);
            let Some(profiles) = &section.profiles else {
                lines.push((at, EARLIER.to_owned(), Rect { x, y, width: inner, height: px(LINE) }));
                y += px(LINE);
                continue;
            };
            for (n, profile) in profiles.iter().enumerate() {
                let r = Rect { x: list.x, y, width: list.width, height: px(ROW) };
                rows.push((at, n, r));
                spots.push((Spot::Row(at, profile.id.clone()), r));
                let more = Rect { x: end - px(28.), y: y + (px(ROW) - px(28.)) / 2, width: px(28.), height: px(28.) };
                spots.push((Spot::More(at, profile.id.clone()), more));
                if matches!(section.connection.reading(&profile.id), Some(Told::Problem(Problem::SignedOut))) {
                    let w = wide(Style::Tab, Change::SignIn.label(), scale) + px(20.);
                    spots.push((Spot::SignIn(at, profile.id.clone()), Rect { x: more.x - px(8.) - w, y: y + (px(ROW) - px(26.)) / 2, width: w, height: px(26.) }));
                }
                y += px(ROW);
            }
            for problem in &section.problems {
                lines.push((at, problem.clone(), Rect { x, y, width: inner, height: px(LINE) }));
                y += px(LINE);
            }
            let add = wide(Style::Tab, "Add a Profile…", scale) + px(24.);
            spots.push((Spot::Add(at), Rect { x, y: y + px(6.), width: add, height: px(28.) }));
            if !section.file.is_empty() {
                let open = wide(Style::Tab, FILE, scale) + px(24.);
                spots.push((Spot::File, Rect { x: end - open, y: y + px(6.), width: open, height: px(28.) }));
            }
            y += px(FOOT);
        }
        Layout { card, title, list, spots, headings, rows, lines, full }
    }

    #[allow(clippy::too_many_arguments)]
    fn form_spots(&self, form: &Form, spots: &mut Vec<(Spot, Rect)>, lines: &mut Vec<(usize, String, Rect)>, list: Rect, x: i32, inner: i32, scale: f64) {
        let px = |n: f64| (n * scale).round() as i32;
        let mut y = list.y + px(4.);
        if form.change.is_none() {
            let chip = wide(Style::Tab, form.agent.title(), scale) + px(44.);
            spots.push((Spot::Agent, Rect { x, y, width: chip, height: px(30.) }));
            y += px(40.);
        }
        if form.change == Some(Change::Remove) {
            lines.push((form.section, "Its lines go from the profiles file. A folder of its own login stays.".into(), Rect { x, y, width: inner, height: px(LINE) }));
            y += px(30.);
        }
        if form.change.is_none() {
            // Its name, what its computer refused of it, then its own login
            // with what that does right under it.
            spots.push((Spot::Field, Rect { x, y, width: inner, height: px(34.) }));
            y += px(40.);
            if let Some(problem) = &form.problem {
                lines.push((form.section, problem.clone(), Rect { x, y: y - px(2.), width: inner, height: px(36.) }));
                y += px(40.);
            }
            if has_login(form.agent) {
                spots.push((Spot::Check, Rect { x, y, width: wide(Style::Note, "Its own login", scale) + px(30.), height: px(26.) }));
                y += px(28.);
            }
            let (says, _) = self.form_note(form);
            let indent = if has_login(form.agent) { px(28.) } else { 0 };
            lines.push((form.section, says, Rect { x: x + indent, y, width: inner - indent, height: px(36.) }));
            y += px(44.);
        } else {
            if form.change == Some(Change::Login) {
                spots.push((Spot::Check, Rect { x, y, width: wide(Style::Note, "A login of its own", scale) + px(30.), height: px(26.) }));
                y += px(34.);
            }
            if matches!(form.change, Some(Change::Rename | Change::Arguments | Change::Login)) {
                spots.push((Spot::Field, Rect { x, y, width: inner, height: px(34.) }));
                y += px(40.);
            }
            // What is said under the field: two lines.
            lines.push((form.section, self.form_says(form).0, Rect { x, y, width: inner, height: px(36.) }));
            y += px(40.);
        }
        let save = wide(Style::Heading, form_save(form), scale) + px(36.);
        let back = wide(Style::Tab, "Cancel", scale) + px(28.);
        spots.push((Spot::Save, Rect { x: x + inner - save, y, width: save, height: px(30.) }));
        spots.push((Spot::Back, Rect { x: x + inner - save - px(8.) - back, y, width: back, height: px(30.) }));
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let waker = view.waker();
        let layout = self.lay_out(size, scale);
        if self.form.is_some() {
            return self.form_input(view, event, &layout, &waker, scale);
        }
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let rows: Vec<Spot> = layout.spots.iter().filter(|(spot, _)| matches!(spot, Spot::Row(..))).map(|(spot, _)| spot.clone()).collect();
                let at = self.focus.as_ref().and_then(|focus| rows.iter().position(|row| row == focus));
                match key.code {
                    0x35 => return Outcome::Close,
                    0x7e if !rows.is_empty() => self.focus = Some(rows[at.map_or(rows.len() - 1, |at| at.saturating_sub(1))].clone()),
                    0x7d if !rows.is_empty() => self.focus = Some(rows[at.map_or(0, |at| (at + 1).min(rows.len() - 1))].clone()),
                    // Return or → show what can be done to the row.
                    0x24 | 0x4c | 0x7c => {
                        if let Some(Spot::Row(section, id)) = &self.focus
                            && let Some(r) = layout.rect(&Spot::More(*section, id.clone()))
                        {
                            return Outcome::More(*section, id.clone(), r);
                        }
                    }
                    _ => {}
                }
            }
            Event::Scroll(scroll) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                let room = f64::from((layout.full - layout.list.height).max(0)) / scale;
                self.top = (self.top - by).clamp(0., room);
                self.hover = None;
            }
            Event::Left => self.hover = None,
            Event::Mouse(mouse) => {
                let spot = layout.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        let pressable = matches!(spot, Some(Spot::Refresh | Spot::SignIn(..) | Spot::More(..) | Spot::Add(_) | Spot::File));
                        window::set_pointer(if pressable { Pointer::Link } else { Pointer::Arrow });
                        self.hover = spot;
                    }
                    MouseKind::Down if !layout.card.contains(mouse.x, mouse.y) => return Outcome::Close,
                    MouseKind::Down => match spot {
                        Some(Spot::Refresh) => return Outcome::Refresh,
                        Some(Spot::SignIn(section, id)) => {
                            if let Some(profile) = self.profile(section, &id) {
                                return Outcome::SignIn(section, profile.clone());
                            }
                        }
                        Some(Spot::More(section, id)) => {
                            let r = layout.rect(&Spot::More(section, id.clone())).unwrap_or_default();
                            self.focus = Some(Spot::Row(section, id.clone()));
                            return Outcome::More(section, id, r);
                        }
                        Some(Spot::Add(section)) => self.add(section),
                        Some(Spot::File) => {
                            if let Some(section) = self.sections.iter().find(|section| !section.file.is_empty()) {
                                return Outcome::Open(section.file.clone());
                            }
                        }
                        Some(row @ Spot::Row(..)) => self.focus = Some(row),
                        _ => {}
                    },
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn form_input(&mut self, view: View, event: &Event, layout: &Layout, waker: &Waker, scale: f64) -> Outcome {
        let Some(form) = &mut self.form else { return Outcome::Stay };
        let typing = layout.rect(&Spot::Field).is_some() && (form.change != Some(Change::Login) || form.own);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                match (key.code, held) {
                    (0x35, _) => self.form = None,
                    (0x24 | 0x4c, 0) => self.save(waker),
                    // Tab goes between the check and the field.
                    (0x30, _) if layout.rect(&Spot::Check).is_some() && typing => form.focus = if form.focus == Spot::Field { Spot::Check } else { Spot::Field },
                    _ if form.focus == Spot::Field && typing && form.field.edit_key(view, key) => form.problem = None,
                    _ => {}
                }
            }
            Event::Text(words) | Event::Paste(words) if form.focus == Spot::Check && words == " " => form.own = !form.own,
            Event::Text(words) | Event::Paste(words) if typing => {
                form.focus = Spot::Field;
                form.field.clear_composing();
                if form.field.insert(words, matches!(event, Event::Paste(_))) {
                    form.problem = None;
                }
            }
            Event::Marked { text, selected } if typing => {
                form.focus = Spot::Field;
                form.field.composing.clone_from(text);
                form.field.composing_cursor = *selected;
            }
            Event::Copy => {
                if let Some(words) = form.field.selected_text() {
                    let _ = view.set_pasteboard_text(words);
                }
            }
            Event::Left => self.hover = None,
            Event::Mouse(mouse) => {
                let spot = layout.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match spot {
                            Some(Spot::Field) if typing => Pointer::Text,
                            Some(Spot::Check | Spot::Agent | Spot::Save | Spot::Back) => Pointer::Link,
                            _ => Pointer::Arrow,
                        });
                        self.hover = spot;
                    }
                    MouseKind::Down if !layout.card.contains(mouse.x, mouse.y) => self.form = None,
                    MouseKind::Down => match spot {
                        Some(Spot::Save) => self.save(waker),
                        Some(Spot::Back) => self.form = None,
                        Some(Spot::Check) => {
                            form.own = !form.own;
                            form.focus = Spot::Check;
                        }
                        Some(Spot::Agent) => return Outcome::Agents(layout.rect(&Spot::Agent).unwrap_or_default()),
                        Some(Spot::Field) if typing => {
                            form.focus = Spot::Field;
                            let r = layout.rect(&Spot::Field).unwrap_or_default();
                            let pad = (10. * scale).round() as i32;
                            let field = Rect { x: r.x + pad, width: r.width - 2 * pad, ..r };
                            form.field.locate_in(face(form.change), mouse.x, field, scale, mouse.modifiers & modifiers::SHIFT != 0, mouse.clicks);
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Rect {
        let layout = self.lay_out(size, scale);
        picker::behind(size, theme, marks);
        card::frame(layout.card, scale, theme, marks);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        let mut caret = Rect::default();
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let button = |p: &mut Paint<'_, '_>, r: Rect, label: &str, spot: &Spot, main: bool, off: bool| {
            if main {
                p.fill(r, 9., tint(c.label, if off { 0x50 } else if lit(spot) { 0xdd } else { 0xff }));
                p.text(r, label, Style::Heading, Align::Center, c.card);
            } else {
                p.fill(r, 9., tint(c.label, if lit(spot) { 0x20 } else { 0x12 }));
                p.text(r, label, Style::Tab, Align::Center, c.label);
            }
        };
        if let Some(form) = &self.form {
            p.text(layout.title, &visible(&self.form_title(form)), Style::Dialog, Align::Start, c.label);
            if let Some(r) = layout.rect(&Spot::Agent) {
                button(&mut p, r, "", &Spot::Agent, false, false);
                p.sized(Rect { x: r.x + p.px(10.), width: p.px(16.), ..r }, Icon::agent(form.agent.name()), 14., c.secondary);
                p.text(Rect { x: r.x + p.px(32.), width: r.width - p.px(40.), ..r }, form.agent.title(), Style::Tab, Align::Start, c.label);
            }
            if let Some(r) = layout.rect(&Spot::Check) {
                if form.focus == Spot::Check {
                    card::ring(&mut p, r, 7., theme);
                }
                let mark = Rect { x: r.x + p.px(4.), y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
                p.fill(mark, 4., if form.own { tint(theme.accent(), 0xff) } else { tint(c.label, 0x20) });
                if form.own {
                    p.text(mark, "✓", Style::Note, Align::Center, c.card);
                }
                let label = if form.change.is_none() { "Its own login" } else { "A login of its own" };
                p.text(Rect { x: mark.x + p.px(24.), width: r.width - p.px(28.), ..r }, label, Style::Note, Align::Start, c.label);
            }
            if let Some(r) = layout.rect(&Spot::Field) {
                let on = form.change != Some(Change::Login) || form.own;
                if form.focus == Spot::Field && on {
                    card::ring(&mut p, r, 8., theme);
                }
                p.fill(r, 8., tint(c.label, if on { 0x12 } else { 0x08 }));
                let field = Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..r };
                let hint = match form.change {
                    Some(Change::Arguments) => "Added to its command, as in a shell",
                    Some(Change::Login) if !on => "Its usual home",
                    None => "Name, as Work",
                    _ => "",
                };
                if let Some(at) = form.field.paint_in(face(form.change), &mut p, theme, field, form.focus == Spot::Field && on, hint) {
                    caret = at;
                }
            }
            for (_, said, r) in &layout.lines {
                let warn = form.problem.as_ref() == Some(said);
                let (text, ink) = (said.as_str(), if warn { theme.status_label("error") } else { c.secondary });
                let rows = super::multiline::wrap(text, f64::from(r.width) / scale, |t| Style::Note.wide(t));
                for (n, range) in rows.into_iter().take(2).enumerate() {
                    p.text(Rect { y: r.y + n as i32 * p.px(17.), height: p.px(17.), ..*r }, &text[range], Style::Note, Align::Start, ink);
                }
            }
            if let Some(r) = layout.rect(&Spot::Back) {
                button(&mut p, r, "Cancel", &Spot::Back, false, false);
            }
            if let Some(r) = layout.rect(&Spot::Save) {
                button(&mut p, r, form_save(form), &Spot::Save, true, form.sending.is_some());
            }
            return caret;
        }
        p.text(layout.title, "Agents", Style::Dialog, Align::Start, c.label);
        p.text(layout.title, "Esc", Style::Message, Align::End, c.tertiary);
        if let Some(r) = layout.rect(&Spot::Refresh) {
            button(&mut p, r, "Refresh", &Spot::Refresh, false, false);
        }
        let edge = p.px(2.);
        let list = layout.list;
        p.marks.push(Mark::Clip(Some(Rect { x: list.x - edge, y: list.y - edge, width: list.width + 2 * edge, height: list.height + 2 * edge })));
        let (now, offset) = (new_tab::now(), new_tab::offset());
        for &(at, r) in &layout.headings {
            p.text(r, &visible(&self.sections[at].title), Style::Section, Align::Start, c.secondary);
        }
        for &(at, n, r) in &layout.rows {
            let section = &self.sections[at];
            let Some(profile) = section.profiles.as_ref().and_then(|profiles| profiles.get(n)) else { continue };
            let row = Spot::Row(at, profile.id.clone());
            if self.focus.as_ref() == Some(&row) {
                card::ring(&mut p, r, 9., theme);
            }
            if lit(&row) || self.focus.as_ref() == Some(&row) {
                p.fill(r, 9., if theme.is_dark() { c.hover } else { c.focus_on_card() });
            }
            let x = r.x + p.px(10.);
            p.sized(Rect { x, width: p.px(16.), ..r }, Icon::agent(profile.agent.name()), 14., c.secondary);
            p.text(Rect { x: x + p.px(26.), width: p.px(TITLE - 30.), ..r }, &visible(&profile.title), Style::Tab, Align::Start, c.label);
            let start = x + p.px(TITLE);
            let more = layout.rect(&Spot::More(at, profile.id.clone())).unwrap_or(r);
            let end = layout.rect(&Spot::SignIn(at, profile.id.clone())).unwrap_or(more).x - p.px(10.);
            let parts = row_parts(section.connection.reading(&profile.id).as_ref(), now, offset);
            new_tab::paint_parts(&mut p, Rect { x: start, width: (end - start).max(0), ..r }, &parts, false, theme);
            if let Some(b) = layout.rect(&Spot::SignIn(at, profile.id.clone())) {
                button(&mut p, b, Change::SignIn.label(), &Spot::SignIn(at, profile.id.clone()), false, false);
            }
            let spot = Spot::More(at, profile.id.clone());
            if lit(&spot) {
                p.fill(more, 8., tint(c.label, 0x14));
            }
            p.text(more, "⋯", Style::Tab, Align::Center, c.secondary);
        }
        for (at, said, r) in &layout.lines {
            let earlier = self.sections[*at].profiles.is_none();
            p.text(*r, said, Style::Note, Align::Start, if earlier { c.tertiary } else { theme.status_label("blocked") });
        }
        for (spot, r) in &layout.spots {
            match spot {
                Spot::Add(_) => button(&mut p, *r, "Add a Profile…", spot, false, false),
                Spot::File => {
                    if lit(spot) {
                        p.fill(*r, 9., tint(c.label, 0x14));
                    }
                    p.text(*r, FILE, Style::Tab, Align::Center, c.secondary);
                }
                _ => {}
            }
        }
        p.marks.push(Mark::Clip(None));
        caret
    }

    fn form_title(&self, form: &Form) -> String {
        let named = self.profile(form.section, &form.id).map(|profile| profile.title.clone()).unwrap_or_default();
        let on = &self.sections[form.section].title;
        match form.change {
            Some(Change::Rename) => format!("Rename {named}"),
            Some(Change::Arguments) => format!("Arguments of {named}"),
            Some(Change::Login) => format!("Login of {named}"),
            Some(Change::Remove) => format!("Remove {named}?"),
            Some(Change::SignIn) => named,
            None => format!("Add a Profile on {on}"),
        }
    }

    /// What is said under the field: what its computer refused, else what
    /// the form does.
    fn form_says(&self, form: &Form) -> (String, bool) {
        match &form.problem {
            Some(problem) => (problem.clone(), true),
            None => self.form_note(form),
        }
    }

    /// What the form does.
    fn form_note(&self, form: &Form) -> (String, bool) {
        let says = match form.change {
            Some(Change::Arguments) => "Added to the agent's command at each start of it.".to_owned(),
            Some(Change::Login) if form.own => "It signs in on its own there, apart from the agent's usual home.".to_owned(),
            Some(Change::Login) => "It uses the agent's usual home, and its sign-in.".to_owned(),
            None if form.own && has_login(form.agent) => format!("It signs in on its own, in {}. Open it to sign in.", home_for(&format!("{}@{}", form.agent.name(), slug_of(&form.field.value)))),
            None => "It shares the agent's usual home and sign-in.".to_owned(),
            _ => String::new(),
        };
        (says, false)
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let layout = self.lay_out(size, scale);
        let mut out = String::new();
        if let Some(form) = &self.form {
            let kind = form.change.map_or("add", |change| match change {
                Change::Rename => "rename",
                Change::Arguments => "arguments",
                Change::Login => "login",
                Change::SignIn => "sign-in",
                Change::Remove => "remove",
            });
            out += &format!("agents form {kind} {} | {}\n", layout.card, self.form_title(form));
            if let Some(r) = layout.rect(&Spot::Agent) {
                out += &format!("agents-agent {r} | {}\n", form.agent.title());
            }
            if let Some(r) = layout.rect(&Spot::Check) {
                out += &format!("agents-check {r} {}\n", if form.own { "on" } else { "off" });
            }
            if let Some(r) = layout.rect(&Spot::Field) {
                let off = form.change == Some(Change::Login) && !form.own;
                out += &format!("agents-field {r}{}{} | {}\n", if form.focus == Spot::Field && !off { " focused" } else { "" }, if off { " off" } else { "" }, form.field.value);
            }
            let (says, warn) = self.form_says(form);
            out += &format!("agents-says {} {says}\n", if warn { "problem" } else { "note" });
            for spot in [Spot::Back, Spot::Save] {
                if let Some(r) = layout.rect(&spot) {
                    let name = if spot == Spot::Save { "save" } else { "back" };
                    out += &format!("button agents-{name} {r}{}\n", if spot == Spot::Save && form.sending.is_some() { " off" } else { "" });
                }
            }
            return out;
        }
        out += &format!("agents card {}\n", layout.card);
        let (now, offset) = (new_tab::now(), new_tab::offset());
        for &(at, r) in &layout.headings {
            let section = &self.sections[at];
            out += &format!("agents-section {} {r} | {}\n", section.computer, section.title);
        }
        for &(at, n, r) in &layout.rows {
            let section = &self.sections[at];
            let Some(profile) = section.profiles.as_ref().and_then(|profiles| profiles.get(n)) else { continue };
            let focused = if self.focus.as_ref() == Some(&Spot::Row(at, profile.id.clone())) { " focused" } else { "" };
            out += &format!("agents-row {}.{} {r}{focused} | {} | {}\n", section.computer, profile.id, profile.title, row_words(section.connection.reading(&profile.id).as_ref(), now, offset));
        }
        for (at, said, _) in &layout.lines {
            let section = &self.sections[*at];
            let kind = if section.profiles.is_none() { "earlier" } else { "problem" };
            out += &format!("agents-{kind} {} | {said}\n", section.computer);
        }
        for (spot, r) in &layout.spots {
            let name = |at: &usize| &self.sections[*at].computer;
            match spot {
                Spot::Refresh => out += &format!("button agents-refresh {r}\n"),
                Spot::SignIn(at, id) => out += &format!("button agents-sign-in {}.{id} {r}\n", name(at)),
                Spot::More(at, id) => out += &format!("button agents-more {}.{id} {r}\n", name(at)),
                Spot::Add(at) => out += &format!("button agents-add {} {r}\n", name(at)),
                Spot::File => out += &format!("button agents-file {r}\n"),
                _ => {}
            }
        }
        out
    }
}

fn form_height(form: &Form) -> f64 {
    let mut height = 4. + 40. + 40.;
    if form.change.is_none() {
        height += 40. + 40. + 4. + if form.problem.is_some() { 40. } else { 0. } + if has_login(form.agent) { 28. } else { 0. };
        return height;
    }
    if form.change == Some(Change::Remove) {
        height += 30.;
    }
    if form.change == Some(Change::Login) {
        height += 34.;
    }
    if matches!(form.change, Some(Change::Rename | Change::Arguments | Change::Login)) {
        height += 40.;
    }
    height
}

fn form_save(form: &Form) -> &'static str {
    match form.change {
        Some(Change::Remove) => "Remove",
        None => "Add",
        _ => "Save",
    }
}

/// The slug a name is likely given, for what is said before it is added.
fn slug_of(name: &str) -> String {
    let slug: String = name.trim().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let slug = slug.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    if slug.is_empty() { "name".into() } else { slug }
}

/// Sends each of `words` to the computer as `Request::Profiles`, in turn,
/// each once the one before was answered yes, on a thread of its own. With
/// `home`, the profile an add made is then given the folder proposed for
/// its own login, where that is no other profile's.
fn send(connection: Connection, words: Vec<Vec<String>>, home: bool, waker: Waker) -> mpsc::Receiver<Answer> {
    let (tx, rx) = mpsc::channel();
    let sent = std::thread::Builder::new().name("profiles".into()).spawn(move || {
        let mut answer = Answer::default();
        let ask = |words: &[String], answer: &mut Answer| match connection.profiles(words) {
            Ok(body) => {
                if let Some(added) = crate::json::parse(&body).and_then(|root| text(&root, "added")) {
                    answer.added = Some(added);
                }
                answer.body = Some(body);
                true
            }
            Err(why) => {
                answer.refused = Some(why);
                false
            }
        };
        let mut done = true;
        for words in &words {
            done = ask(words, &mut answer);
            if !done {
                break;
            }
        }
        if let Some(added) = answer.added.clone().filter(|_| done && home) {
            let folder = home_for(&added);
            let listed = answer.body.as_deref().and_then(crate::json::parse).and_then(|root| new_tab::profiles(&root)).unwrap_or_default();
            match home_of(&listed, &folder, &added) {
                Some(owner) => answer.refused = Some(taken(&folder, owner)),
                None => drop(ask(&["set".to_owned(), added, "home".to_owned(), folder], &mut answer)),
            }
        }
        let _ = tx.send(answer);
        waker.wake();
    });
    if sent.is_err() {
        let (tx, failed) = mpsc::channel();
        let _ = tx.send(Answer { refused: Some("Could not ask the computer.".to_owned()), ..Answer::default() });
        return failed;
    }
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::{Kind, Usage, Window};

    fn profile(id: &str, agent: Agent, home: &str) -> Profile {
        Profile { id: id.into(), agent, title: agent.title().into(), name: String::new(), arguments: "--chrome".into(), home: home.into(), model: String::new(), effort: String::new() }
    }

    #[test]
    fn a_row_says_the_plan_and_every_window_or_that_it_is_signed_out() {
        let (now, east) = (1_765_800_000, 3 * 3600);
        let window = |kind, scope: &str, used, resets| Window { kind, scope: scope.into(), used, resets, binds: false };
        let usage = Usage { plan: "Max".into(), windows: vec![window(Kind::Week, "", 76., Some(now + 3600)), window(Kind::Week, "Fable", 86., Some(now + 3600))] };
        let words = row_words(Some(&Told::Left(usage.clone(), Some(1))), now, east);
        assert_eq!(words, format!("Max · Fable week 14% left · Week 24% left · resets {}", crate::usage::when(now + 3600, now, east)));
        assert_eq!(row_words(Some(&Told::Left(Usage { plan: String::new(), ..usage }, None)), now, east).split(" · ").next(), Some("Week 24% left"));
        let mut three = Usage { plan: "Max".into(), windows: vec![window(Kind::Week, "", 76., Some(now + 3600)), window(Kind::Week, "Fable", 86., Some(now + 3600))] };
        three.windows.push(window(Kind::FiveHours, "", 3., Some(now + 1800)));
        assert!(row_words(Some(&Told::Left(three, Some(1))), now, east).ends_with(" · 5 hours 97% left"));
        assert_eq!(row_words(Some(&Told::Problem(Problem::SignedOut)), now, east), "signed out");
        assert_eq!(row_words(None, now, east), "");
    }

    #[test]
    fn a_profile_offers_what_it_can_have_and_each_form_says_its_change_in_the_words_of_the_command() {
        let own = profile("claude", Agent::Claude, "");
        let work = profile("claude@work", Agent::Claude, "");
        let pi = profile("pi@x", Agent::Pi, "");
        assert_eq!(Change::of(&own), [Change::Arguments, Change::Login, Change::SignIn]);
        assert_eq!(Change::of(&work), [Change::Rename, Change::Arguments, Change::Login, Change::SignIn, Change::Remove]);
        assert_eq!(Change::of(&pi), [Change::Rename, Change::Arguments, Change::SignIn, Change::Remove]);
        assert_eq!(home_for("claude@work"), "~/.config/moonship/homes/claude-work");
        assert_eq!(home_for("codex@work"), "~/.config/moonship/homes/codex-work");
        let homed = |id: &str, home: &str| Profile { home: home.into(), ..profile(id, Agent::Claude, home) };
        let listed = [homed("claude@work", "~/.config/moonship/homes/claude-work/"), homed("claude@x", "")];
        assert_eq!(home_of(&listed, "~/.config/moonship/homes/claude-work", "claude@y").map(|p| p.id.as_str()), Some("claude@work"));
        assert!(home_of(&listed, "~/.config/moonship/homes/claude-work", "claude@work").is_none());
        assert!(home_of(&listed, "", "claude@y").is_none());
        let form = |change, value: &str, own| Form { change, section: 0, id: "claude@work".into(), agent: Agent::Claude, field: TextField::new(value.into(), false), own, focus: Spot::Field, problem: None, sending: None };
        let words = |change, value: &str, own| Agents::words(&form(change, value, own));
        let line = |words: &[&str]| vec![words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>()];
        assert_eq!(words(Some(Change::Rename), " Office ", false), Ok(line(&["set", "claude@work", "name", "Office"])));
        assert!(words(Some(Change::Rename), " ", false).is_err());
        assert_eq!(words(Some(Change::Arguments), "--add-dir '~/x y'", false), Ok(line(&["set", "claude@work", "arguments", "--add-dir '~/x y'"])));
        assert_eq!(words(Some(Change::Arguments), "--add-dir 'x", false), Err("A quote is left open.".into()));
        assert_eq!(words(Some(Change::Login), "~/.config/moonship/homes/work", true), Ok(line(&["set", "claude@work", "home", "~/.config/moonship/homes/work"])));
        assert_eq!(words(Some(Change::Login), "~/kept", false), Ok(line(&["set", "claude@work", "home", ""])));
        assert_eq!(words(Some(Change::Remove), "", false), Ok(line(&["remove", "claude@work"])));
        assert_eq!(words(None, "İş", true), Ok(line(&["add", "claude", "İş"])));
        // What a person typed is sent as typed.
        assert_eq!(words(Some(Change::Arguments), "--append-system-prompt 'see {home}'", false), Ok(line(&["set", "claude@work", "arguments", "--append-system-prompt 'see {home}'"])));
        assert_eq!(words(None, "İş", false), Ok(line(&["add", "claude", "İş"])));
        assert!(words(None, "", true).is_err());
    }

    #[test]
    fn a_computers_answer_gives_its_profiles_its_problems_and_its_file() {
        let body = r#"{"added":"claude@work","file":"/h/.config/moonship/profiles","profiles":[{"id":"claude","agent":"claude","title":"Claude Code","name":"","program":"","home":"","arguments":"","environment":[],"model":"","effort":""},{"id":"claude@work","agent":"claude","title":"Claude Code · Work","name":"Work","program":"","home":"~/w","arguments":"","environment":[],"model":"","effort":""}],"profileProblems":[{"line":4,"problem":"arguments has a quote left open"}]}"#;
        let mut section = Section::new("local".into(), "This Mac".into(), Connection::default(), None);
        assert_eq!(section.told(body).as_deref(), Some("claude@work"));
        assert_eq!(section.profiles.as_ref().map(|all| all.iter().map(|p| (p.id.as_str(), p.home.as_str())).collect::<Vec<_>>()), Some(vec![("claude", ""), ("claude@work", "~/w")]));
        assert_eq!(section.problems, ["Line 4: arguments has a quote left open"]);
        assert_eq!(section.file, "/h/.config/moonship/profiles");
        assert_eq!(section.installed(), [Agent::Claude]);
        assert_eq!(slug_of(" My Work "), "my-work");
    }
}
