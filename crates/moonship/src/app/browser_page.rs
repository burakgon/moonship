//! The Browser page, a section of Settings: New Profile in the head, the
//! profiles of the browser in a list on the left, the chosen one on the
//! right under a head of its own with Clear Data… and Delete Profile…, and
//! the import of cookies from the person's own browsers in its place while
//! that is under way. Which agents may use it is among what the detail says.
//! Under the profiles are those of the other computers, as each said them, for
//! what is kept of them here and for what the person changes there. Drawn, said
//! and pressed here; the window keeps the profiles, asks the other computers,
//! runs what reads other browsers and tells the browser.
use super::{
    browser_profiles::{Agents, COLOURS, DEFAULT, LONGEST, MOST, PRIVATE, Profiles, computer_of, said, there},
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    page,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{TextField, visible},
    theme::{Theme, scale},
};
use crate::cookies::{Engine, Failure, Site, Source};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::time::Instant;

/// Sizes, in points.
const WIDE: f64 = 840.;
const HIGH: f64 = 660.;
const HEAD: f64 = 56.;
const LIST: f64 = 292.;
const ROW: f64 = 46.;
/// The caption over the browsers of other computers.
const OTHERS: f64 = 34.;
const SITE: f64 = 34.;
const LABEL: f64 = 152.;
/// A profile's tile in the list, and in the head of its detail.
const TILE: f64 = 34.;
const ITEM_TILE: f64 = 44.;
const CONTROL: f64 = 28.;
const FOOT: f64 = 56.;

/// What can be pressed, or hold the keys, on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Row(String),
    Add,
    /// The head's "…", where New Profile has no room.
    HeadMore,
    Name,
    Colour(usize),
    NewPages,
    Projects,
    Import,
    /// Whether an agent's account may use the profile, whether those that come
    /// later may, and whose pages always open in it.
    Agent(String),
    Later,
    Opens,
    Clear,
    Delete,
    /// Of the import: back a step, a browser, the search, a site's tick,
    /// all shown ticked or none, Import, and what follows its end.
    Back,
    Source(usize),
    Search,
    Site(String),
    TickAll,
    Start,
    Privacy,
    Retry,
    Again,
    Done,
    /// A page of the Private profile, opened from its detail.
    NewPrivate,
}

impl Spot {
    fn word(&self) -> String {
        match self {
            Spot::Row(id) => format!("row-{id}"),
            Spot::Add => "add".into(),
            Spot::HeadMore => "page-more".into(),
            Spot::Name => "name".into(),
            Spot::Colour(at) => format!("colour-{}", COLOURS[*at % COLOURS.len()].0.to_lowercase()),
            Spot::NewPages => "new-pages".into(),
            Spot::Projects => "projects".into(),
            Spot::Import => "import".into(),
            Spot::Agent(key) => format!("agent-{key}"),
            Spot::Later => "agents-later".into(),
            Spot::Opens => "opens".into(),
            Spot::Clear => "clear".into(),
            Spot::Delete => "delete".into(),
            Spot::Back => "back".into(),
            Spot::Source(at) => format!("source-{at}"),
            Spot::Search => "search".into(),
            Spot::Site(name) => format!("site-{name}"),
            Spot::TickAll => "tick-all".into(),
            Spot::Start => "start".into(),
            Spot::Privacy => "privacy".into(),
            Spot::Retry => "retry".into(),
            Spot::Again => "again".into(),
            Spot::Done => "done".into(),
            Spot::NewPrivate => "new-private".into(),
        }
    }

    fn field(&self) -> bool {
        matches!(self, Spot::Name | Spot::Search)
    }

    /// Whether it scrolls with a profile's detail: its head, with Clear Data…
    /// and Delete Profile…, stays.
    fn of_detail(&self) -> bool {
        matches!(self, Spot::Name | Spot::Colour(_) | Spot::NewPages | Spot::Projects | Spot::Import | Spot::NewPrivate | Spot::Agent(_) | Spot::Later | Spot::Opens)
    }
}

/// An agent's account on a computer: its id, how a person calls it, and the
/// mark of the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub key: String,
    pub title: String,
    pub mark: Icon,
}

/// What another computer says of its browser's profiles, and the accounts of
/// its agents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct There {
    pub computer: String,
    pub profiles: Profiles,
    pub accounts: Vec<Account>,
}

/// Where an import of cookies is.
#[derive(Debug)]
pub enum Step {
    /// The browsers of this computer are looked for.
    Finding,
    Sources,
    /// The sites of a browser's profile are read.
    Reading(usize),
    Sites { source: usize, sites: Vec<Site>, running: bool },
    /// Its cookies are read, and the browser is given them.
    Importing { source: usize, sites: usize },
    /// What came of it: the cookies the profile has now, those left out,
    /// and the sites of those that could not be read.
    Done { source: usize, imported: usize, sites: usize, skipped: usize, failed: usize, left: Vec<String> },
    Failed { source: Option<usize>, failure: Failure },
}

#[derive(Debug)]
pub struct Import {
    /// The profile cookies go into.
    pub profile: String,
    pub sources: Vec<Source>,
    pub step: Step,
    search: TextField,
    ticked: BTreeSet<String>,
    top: i32,
}

impl Import {
    pub fn source(&self, at: usize) -> Option<&Source> {
        self.sources.get(at)
    }

    /// What a person reads of a browser's profile: its browser alone where
    /// it has one profile here.
    pub fn title(&self, at: usize) -> String {
        let Some(source) = self.sources.get(at) else { return String::new() };
        let alone = self.sources.iter().filter(|other| other.browser.name == source.browser.name).count() == 1;
        source.title(alone)
    }

    fn shown_sites<'a>(&self, sites: &'a [Site]) -> Vec<&'a Site> {
        let typed = self.search.value.trim();
        sites.iter().filter(|site| crate::letters::has(&site.name, typed)).collect()
    }
}

/// What the window is to do after an event.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
    /// The profiles changed: to keep and to tell the browser.
    Changed,
    /// Why a name could not be kept stays on the page; this is the menu of
    /// a profile's projects, under its button, and of the agents whose pages
    /// always open in it.
    ProjectsMenu(Rect),
    AgentsMenu(Rect),
    /// The questions before data goes, by the profile's id.
    Clear(String),
    Delete(String),
    /// The browsers of this computer to look for, a browser's sites to
    /// read, and the cookies of the sites ticked to import.
    Find,
    Read(usize),
    Start(usize, Vec<String>),
    /// System Settings at Full Disk Access.
    Privacy,
    /// A private page, the sheet closed.
    NewPrivate,
    /// The menu of what the head had no room for, under its "…".
    HeadMore(Rect),
    /// The menu of the row chosen, where the pointer is; and whether the
    /// profiles changed as a name was left.
    Row(bool),
}

/// What the page shows beside the profiles: the projects of this computer
/// by their roots and names, and how many pages each profile has open.
pub struct Facts<'a> {
    pub profiles: &'a Profiles,
    pub computer: &'a str,
    pub projects: &'a [(String, String)],
    pub pages: &'a [(String, usize)],
    /// The browser takes cookies of others.
    pub imports: bool,
}

impl Facts<'_> {
    fn pages(&self, id: &str) -> usize {
        self.pages.iter().find(|(of, _)| of == id).map_or(0, |(_, n)| *n)
    }

    fn project_names(&self, id: &str) -> Vec<String> {
        self.profiles.projects_of(self.computer, id).into_iter().map(|root| self.projects.iter().find(|(r, _)| r == root).map_or_else(|| root.rsplit('/').next().unwrap_or(root).to_owned(), |(_, name)| name.clone())).collect()
    }
}

pub struct BrowserPage {
    /// Where Settings shows it (0.30): its crumb's row is the head.
    pub inside: Option<super::settings_screen::Place>,
    /// The accounts of this computer's agents, and the other computers that
    /// said their profiles.
    accounts: Vec<Account>,
    there: Vec<There>,
    /// What those are to change, by the words of a request.
    pub asks: Vec<(String, Vec<String>)>,
    pub chosen: String,
    name: TextField,
    focus: Option<Spot>,
    hover: Option<Spot>,
    held: Option<Spot>,
    pub import: Option<Import>,
    /// Why the name typed was not kept, and when it was kept last.
    refused: Option<String>,
    saved: Option<Instant>,
    list_top: i32,
    /// How far a profile's detail is scrolled, where the sheet is too low
    /// for all of it.
    detail_top: i32,
    /// What the pointer's tip says now.
    tip: Option<String>,
}

/// Where everything is.
struct Layout {
    sheet: Rect,
    /// The caption over the browsers of other computers.
    others: Option<Rect>,
    /// The page's part of Settings' head, and an import's title in it.
    page_head: page::HeadLaid,
    title: Rect,
    /// The chosen profile's tile, in the head of its detail.
    item_tile: Option<Rect>,
    list: Rect,
    body: Rect,
    spots: Vec<(Spot, Rect)>,
    /// Lines of words, in their tone: 0 plain, 1 quiet, 2 failed, 3 a
    /// caption.
    words: Vec<(Rect, String, u8)>,
    /// The marks of the agents before their names.
    marks: Vec<(Rect, Icon)>,
    field: Option<(Spot, Rect)>,
    rows: Rect,
    /// How far the list scrolls, and an import's sites.
    rows_most: i32,
    sites: Rect,
    most: i32,
    scale: f64,
    /// What is seen of a profile's detail, and how far it scrolls.
    detail: Rect,
    detail_most: i32,
    /// The words of a profile's head, which stays where it is as what is
    /// under it scrolls.
    head_words: std::ops::Range<usize>,
}

impl Layout {
    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        self.spots.iter().rev().find(|(spot, r)| {
            let clipped = match spot {
                Spot::Row(_) => self.rows.contains(x, y),
                Spot::Site(_) => self.sites.contains(x, y),
                _ => !spot.of_detail() || self.detail.contains(x, y),
            };
            clipped && r.contains(x, y)
        }).map(|(spot, _)| spot.clone())
    }

    fn rect(&self, spot: &Spot) -> Option<Rect> {
        self.spots.iter().find(|(s, _)| s == spot).map(|(_, r)| *r)
    }
}

fn wide(style: Style, text: &str, scale: f64) -> i32 {
    (style.wide(text) * scale).ceil() as i32
}

/// The detail of a profile as it is laid out, from under its head down: the
/// labels of its rows on the left, what they are of in the column beside.
struct Column<'a> {
    layout: &'a mut Layout,
    x: i32,
    control_x: i32,
    /// How wide the column of the controls is, and all of the detail.
    room: i32,
    width: i32,
    y: i32,
}

impl Column<'_> {
    fn px(&self, n: f64) -> i32 {
        (n * self.layout.scale).round() as i32
    }

    /// A part's title, as Settings writes its groups' ("Theme", "Text"):
    /// nothing is in capitals but a key cap.
    fn caption(&mut self, text: &str) {
        let r = Rect { x: self.x, y: self.y, width: self.width, height: self.px(20.) };
        self.layout.words.push((r, text.to_owned(), 3));
        self.y += self.px(28.);
    }

    fn label(&mut self, text: &str) {
        let r = Rect { x: self.x, y: self.y, width: self.control_x - self.x - self.px(8.), height: self.px(CONTROL) };
        self.layout.words.push((r, text.to_owned(), 0));
    }

    /// The row is done, and the next this many points under it.
    fn next(&mut self, after: f64) {
        self.y += self.px(CONTROL + after);
    }

    /// Words of the row, from `x` on.
    fn words(&mut self, x: i32, text: String) {
        let r = Rect { x, y: self.y, width: (self.control_x + self.room - x).max(0), height: self.px(CONTROL) };
        self.layout.words.push((r, text, 0));
    }

    /// A row that says something, in as many lines as it takes.
    fn says(&mut self, title: &str, text: &str) {
        self.label(title);
        for (n, line) in wrap_in(Style::Entry, text, self.room, self.layout.scale).into_iter().enumerate() {
            self.y += if n == 0 { 0 } else { self.px(20.) };
            self.words(self.control_x, line);
        }
        self.next(8.);
    }

    /// A note under a control, wrapped to its room, never cut short.
    fn note(&mut self, text: &str, tone: u8, after: f64) {
        for line in wrap_in(Style::Message, text, self.room, self.layout.scale) {
            let r = Rect { x: self.control_x, y: self.y, width: self.room, height: self.px(18.) };
            self.layout.words.push((r, line, tone));
            self.y += self.px(19.);
        }
        self.y += self.px(after);
    }

    /// A switch of the row, and where what stands beside it begins.
    fn switch(&mut self, spot: Spot) -> i32 {
        let r = Rect { x: self.control_x, y: self.y + self.px(4.), width: self.px(34.), height: self.px(20.) };
        self.layout.spots.push((spot, r));
        r.x + self.px(44.)
    }

    /// A button of the row, and where what stands beside it begins.
    fn button(&mut self, spot: Spot, text: &str) -> i32 {
        let width = wide(Style::Tab, text, self.layout.scale) + self.px(24.);
        self.layout.spots.push((spot, Rect { x: self.control_x, y: self.y, width, height: self.px(CONTROL) }));
        self.control_x + width + self.px(12.)
    }
}

impl BrowserPage {
    pub fn new(profiles: &Profiles, chosen: Option<&str>) -> Self {
        let mut page = BrowserPage { inside: None, accounts: Vec::new(), there: Vec::new(), asks: Vec::new(), chosen: String::new(), name: TextField::default(), focus: None, hover: None, held: None, import: None, refused: None, saved: None, list_top: 0, detail_top: 0, tip: None };
        if let Some(id) = chosen {
            page.choose(profiles, id);
        }
        page.settle(profiles);
        page
    }

    /// Takes in what stands beside the profiles here: this computer's
    /// accounts, and what the others said since.
    pub fn know(&mut self, accounts: Vec<Account>, there: Vec<There>) {
        (self.accounts, self.there) = (accounts, there);
    }

    /// The profiles that `id` is one of, this computer's or those another
    /// said, and its id among them. One that a computer did not say is what
    /// is known of it here.
    fn among<'a>(&'a self, own: &'a Profiles, id: &'a str) -> (&'a Profiles, &'a str) {
        let (computer, its) = there(id);
        let of = computer.and_then(|computer| self.there.iter().find(|there| there.computer == computer));
        of.filter(|there| there.profiles.known(its)).map_or((own, id), |there| (&there.profiles, its))
    }

    /// Whether a computer said its profiles, and `id` is none of them: what it
    /// kept is here as long as nobody removes it.
    fn left_here(&self, id: &str) -> bool {
        let (computer, its) = there(id);
        computer.is_some_and(|computer| self.there.iter().any(|there| there.computer == computer && !there.profiles.known(its)))
    }

    /// What was done here could not be kept, for this reason. What was typed
    /// stays in its field.
    pub fn refuse(&mut self, profiles: &Profiles, why: String) {
        self.settle(profiles);
        (self.refused, self.saved, self.detail_top) = (Some(why), None, 0);
    }

    /// How a row of the list is called: another computer's Default as that
    /// computer.
    pub fn title(&self, own: &Profiles, id: &str) -> String {
        match there(id) {
            (Some(computer), DEFAULT) => computer.to_owned(),
            _ => {
                let (of, its) = self.among(own, id);
                of.name(its)
            }
        }
    }

    /// The rows of the list: the profiles, then the other computers by their
    /// names, each with the profiles it has beside its Default.
    fn rows(&self, own: &Profiles) -> Vec<String> {
        let kept = own.computers.iter().map(|computer| computer.name.as_str()).chain(own.jars.iter().map(|jar| jar.computer.as_str()));
        let mut computers: Vec<&str> = kept.chain(self.there.iter().map(|there| there.computer.as_str())).collect();
        computers.sort_by_key(|name| (name.to_lowercase(), *name));
        computers.dedup();
        let of = |computer: &str| -> Vec<String> {
            let told: Vec<&str> = self.there.iter().filter(|there| there.computer == computer).flat_map(|there| &there.profiles.list).map(|profile| profile.id.as_str()).collect();
            let kept = own.jars.iter().filter(|jar| jar.computer == computer && !told.contains(&jar.id.as_str())).map(|jar| jar.id.as_str());
            std::iter::once(DEFAULT).chain(told.iter().copied()).chain(kept).map(|id| said(computer, id)).collect()
        };
        own.ids().into_iter().chain(computers.into_iter().flat_map(of)).collect()
    }

    /// Changes the profiles that the one chosen is of by the words of a
    /// request: this computer's at once, and another is asked to.
    fn change(&mut self, own: &mut Profiles, words: &[&str]) -> Outcome {
        if let Some(computer) = computer_of(&self.chosen) {
            self.asks.push((computer.to_owned(), words.iter().map(|word| (*word).to_owned()).collect()));
            return Outcome::Stay;
        }
        match own.does(words) {
            Ok(_) => Outcome::Changed,
            Err(why) => {
                self.refused = Some(why);
                Outcome::Stay
            }
        }
    }

    /// Which agents may use the profile chosen, once `with` changed that.
    fn change_agents(&mut self, own: &mut Profiles, with: impl FnOnce(&Agents, &[&str]) -> Agents) -> Outcome {
        let chosen = self.chosen.clone();
        let (of, its) = self.among(own, &chosen);
        let known: Vec<&str> = self.accounts_of(&chosen).iter().map(|account| account.key.as_str()).collect();
        let words = with(&of.agents_of(its), &known).request(its);
        self.change(own, &words.iter().map(String::as_str).collect::<Vec<_>>())
    }

    /// The accounts of the agents on the computer that has profile `id`.
    pub fn accounts_of(&self, id: &str) -> &[Account] {
        match computer_of(id) {
            Some(computer) => self.there.iter().find(|there| there.computer == computer).map_or(&[], |there| &there.accounts),
            None => &self.accounts,
        }
    }

    /// Whose pages always open in the profile chosen, for the menu that
    /// changes it: each account with its name, whether they do, and which
    /// other profile has them.
    pub fn openers(&self, own: &Profiles) -> Vec<(String, String, bool, Option<String>)> {
        let (of, its) = self.among(own, &self.chosen);
        let row = |account: &Account| {
            let opens = of.opens_of(&account.key);
            (account.key.clone(), account.title.clone(), opens == Some(its), opens.filter(|id| *id != its).map(|id| of.name(id)))
        };
        self.accounts_of(&self.chosen).iter().map(row).collect()
    }

    /// A choice of that menu.
    pub fn opens(&mut self, own: &mut Profiles, key: &str, on: bool) -> Outcome {
        let chosen = self.chosen.clone();
        self.change(own, &["opens", key, if on { there(&chosen).1 } else { "" }])
    }

    /// What is chosen went, as a computer that was removed: the first of the
    /// list comes in its place.
    pub fn settle(&mut self, profiles: &Profiles) {
        let rows = self.rows(profiles);
        if !rows.contains(&self.chosen)
            && let Some(first) = rows.first()
        {
            self.choose(profiles, first);
        }
    }

    /// Chooses a row of the list: a profile, its name in the field, or the
    /// browser of another computer.
    pub fn choose(&mut self, profiles: &Profiles, id: &str) {
        // The private pages of another computer have no row beside its own.
        let id = &match there(id) {
            (Some(computer), PRIVATE) => said(computer, DEFAULT),
            _ => id.to_owned(),
        };
        if !self.rows(profiles).contains(id) {
            return;
        }
        self.chosen.clone_from(id);
        self.name = TextField::new(self.title(profiles, id), false);
        (self.refused, self.saved) = (None, None);
        self.detail_top = 0;
        if self.focus == Some(Spot::Name) {
            self.focus = None;
        }
    }

    /// The name of the profile chosen is ready to be typed over.
    pub fn name_it(&mut self) {
        self.name.select_all();
        self.focus = Some(Spot::Name);
    }

    /// The import, into the profile chosen, from its first step.
    pub fn start_import(&mut self) -> Outcome {
        if self.chosen == PRIVATE || computer_of(&self.chosen).is_some() {
            return Outcome::Stay;
        }
        self.import = Some(Import { profile: self.chosen.clone(), sources: Vec::new(), step: Step::Finding, search: TextField::default(), ticked: BTreeSet::new(), top: 0 });
        self.focus = None;
        Outcome::Find
    }

    /// Whether the window must wake soon: Saved goes after a moment.
    pub fn wake_at(&self) -> Option<Instant> {
        self.saved.map(|at| at + card::SAVED_FOR)
    }

    /// The page goes, as Settings shows another section or closes: the name
    /// typed is kept, as leaving its field keeps it. Whether it changed, or
    /// why it cannot be the profile's.
    pub fn leave(&mut self, profiles: &mut Profiles) -> Result<bool, String> {
        self.refused = None;
        let changed = self.focus == Some(Spot::Name) && self.keep_name(profiles);
        self.refused.take().map_or(Ok(changed), Err)
    }

    /// Keeps the name typed, if it changed: whether it did.
    fn keep_name(&mut self, profiles: &mut Profiles) -> bool {
        let chosen = self.chosen.clone();
        let (of, its) = self.among(profiles, &chosen);
        if of.find(its).is_none() {
            return false;
        }
        let typed = self.name.value.trim();
        if typed == of.name(its) {
            self.refused = None;
            return false;
        }
        match of.check_name(typed, Some(its)) {
            Ok(name) => {
                self.name = TextField::new(name.clone(), false);
                self.refused = None;
                // One of another computer is not kept yet: that says so.
                let kept = self.change(profiles, &["rename", there(&chosen).1, &name]) == Outcome::Changed;
                self.saved = kept.then(Instant::now);
                kept
            }
            Err(why) => {
                self.refused = Some(why);
                false
            }
        }
    }

    fn lay_out(&self, facts: &Facts, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let (w, h) = (size.0 as i32, size.1 as i32);
        let width = (w - 2 * px(24.)).min(px(WIDE)).max((w - 2 * px(8.)).min(px(420.))).max(0);
        let height = (h - 2 * px(24.)).min(px(HIGH)).max((h - 2 * px(8.)).min(px(320.))).max(0);
        let x = (w - width) / 2;
        let mut y = ((h - height) / 2 - px(20.)).max(px(8.));
        if cfg!(target_os = "macos") && x < px(84.) {
            y = y.max(px(44.)).min((h - height).max(0));
        }
        // In Settings, its place there: Settings' head names the section,
        // and the page's own head stands in its row up to the ×: New
        // Profile, and of an import its title after the section's name.
        let sheet = self.inside.map_or(Rect { x, y, width, height }, |place| place.area);
        let mut spots = Vec::new();
        let words = Vec::new();
        let head = Rect { height: self.inside.map_or(px(HEAD), |place| place.head), ..sheet };
        let at_most = facts.profiles.list.len() >= MOST;
        let tip = at_most_words();
        let buttons = head_buttons(at_most, &tip);
        let page_head = page::head_at(self.inside.map_or(head, |place| place.head_rect(scale)), &page_head(&buttons), scale);
        for (part, r) in &page_head.spots.parts {
            match part {
                page::Part::Plain(0) if !at_most => spots.push((Spot::Add, *r)),
                page::Part::More => spots.push((Spot::HeadMore, *r)),
                _ => {}
            }
        }
        let from = self.inside.map_or(sheet.x + px(6.), |place| place.from) + px(18.);
        let end = page_head.spots.parts.iter().map(|(_, r)| r.x).min().unwrap_or(head.x + head.width) - px(12.);
        let title = Rect { x: from, y: head.y, width: (end - from).max(0), height: head.height };
        let body = Rect { x: sheet.x, y: head.y + head.height, width: sheet.width, height: sheet.height - head.height };
        // A narrow sheet gives the list less room, never none.
        let list_w = if sheet.width < px(640.) { px(190.) } else { px(LIST) };
        let list = Rect { width: list_w, ..body };
        let rows = Rect { x: list.x + px(8.), y: list.y + px(8.), width: list.width - px(16.), height: (list.height - px(16.)).max(0) };
        let ids = self.rows(facts.profiles);
        let captioned = ids.iter().any(|id| computer_of(id).is_some());
        let rows_most = (ids.len() as i32 * px(ROW) + if captioned { px(OTHERS) } else { 0 } - rows.height).max(0);
        let mut others = None;
        let mut y = rows.y - self.list_top.min(rows_most);
        for id in &ids {
            if others.is_none() && computer_of(id).is_some() {
                others = Some(Rect { x: rows.x + px(9.), y: y + px(12.), width: rows.width - px(18.), height: px(16.) });
                y += px(OTHERS);
            }
            spots.push((Spot::Row(id.clone()), Rect { y, height: px(ROW), ..rows }));
            y += px(ROW);
        }
        let detail = Rect { x: list.x + list.width + px(24.), y: body.y + px(18.), width: (body.x + body.width - list.x - list.width - px(48.)).max(0), height: body.height - px(18.) };
        let mut layout = Layout { sheet, others, page_head, title, item_tile: None, list, body, spots, words, marks: Vec::new(), field: None, rows, rows_most, sites: Rect::default(), most: 0, scale, detail: Rect { x: detail.x - px(6.), y: body.y + 1, width: sheet.x + sheet.width - detail.x, height: body.height - 2 }, detail_most: 0, head_words: 0..0 };
        match &self.import {
            Some(import) => self.lay_out_import(import, facts, detail, scale, &mut layout),
            None => self.lay_out_profile(facts, detail, scale, &mut layout),
        }
        layout
    }

    fn lay_out_profile(&self, facts: &Facts, detail: Rect, scale: f64, layout: &mut Layout) {
        let px = |n: f64| (n * scale).round() as i32;
        let id = self.chosen.as_str();
        let (of, its) = self.among(facts.profiles, id);
        let computer = computer_of(id);
        // Of the person's own making, here or on the computer it is of.
        let own = of.find(its).is_some();
        let x = detail.x;
        let button = |text: &str| wide(Style::Tab, text, scale) + px(24.);
        // Its head: the tile, the name and under it what it is; at the
        // right Clear Data… and, of a profile of the person's own, Delete
        // Profile…. On a line of their own under it where the name would
        // keep less than 90 points. It stays where it is, its jobs in
        // reach, as what is under it scrolls.
        let top = detail.y;
        let tile = Rect { x, y: top, width: px(ITEM_TILE), height: px(ITEM_TILE) };
        layout.item_tile = Some(tile);
        let mut jobs = Vec::new();
        if id != PRIVATE {
            jobs.push((Spot::Clear, button("Clear Data…")));
            if own || self.left_here(id) {
                jobs.push((Spot::Delete, button("Delete Profile…")));
            }
        }
        let after = tile.x + tile.width + px(14.);
        let jobs_w: i32 = jobs.iter().map(|(_, w)| w + px(10.)).sum();
        let wrap = !jobs.is_empty() && after + px(90.) + jobs_w > detail.x + detail.width;
        let jobs_y = if wrap { top + px(ITEM_TILE + 10.) } else { top };
        let mut right = detail.x + detail.width;
        for (spot, w) in jobs.into_iter().rev() {
            let w = w.min((right - detail.x).max(0));
            layout.spots.push((spot, Rect { x: right - w, y: jobs_y, width: w, height: px(CONTROL) }));
            right -= w + px(10.);
        }
        let name_end = if wrap { detail.x + detail.width } else { right + px(10.) - px(12.) };
        let name = if self.focus == Some(Spot::Name) { visible(self.name.value.trim()) } else { self.title(facts.profiles, id) };
        let first = layout.words.len();
        layout.words.push((Rect { x: after, y: top + px(1.), width: (name_end - after).max(0), height: px(24.) }, name, 4));
        layout.words.push((Rect { x: after, y: top + px(26.), width: (name_end - after).max(0), height: px(18.) }, item_line(facts, id), 1));
        layout.head_words = first..layout.words.len();
        let high = px(ITEM_TILE + 18.) + if wrap { px(CONTROL + 10.) } else { 0 };
        let under = top + high - px(10.);
        layout.detail = Rect { y: under, height: (layout.detail.y + layout.detail.height - under).max(0), ..layout.detail };
        let control_x = x + px(LABEL).min(detail.width / 3);
        let mut col = Column { layout, x, control_x, room: (detail.x + detail.width - control_x).max(0), width: detail.width, y: top + high - self.detail_top };
        // A row's sentence is its control's tip; what is said under a row
        // is what the person needs to see: why a name was not kept, and of
        // the built-in profiles what they are.
        let cannot = facts.profiles.cannot();
        if let Some(why) = cannot.as_ref().or(self.refused.as_ref().filter(|_| !own)) {
            col.note(why, 2, 12.);
        }
        if own {
            col.caption("Profile");
            self.lay_out_name(&mut col);
        } else if computer.is_none() {
            col.caption("Profile");
            col.label("Name");
            col.words(col.control_x, of.name(id));
            col.next(4.);
            col.note(if id == PRIVATE { "Built in. Its pages keep nothing: their cookies, storage and cache go as the last of them closes." } else { "Built in. Pages opened before there were profiles are in it." }, 1, 8.);
        }
        if own || computer.is_none() {
            col.y += px(12.);
        }
        col.caption("Pages");
        // The browser of another computer: whose network its pages use, and
        // who uses them where that one does not say it itself.
        let left = self.left_here(id);
        let said_it = computer.is_none() || !left && self.there.iter().any(|there| Some(there.computer.as_str()) == computer);
        if let Some(name) = computer {
            let open = match facts.pages(id) {
                0 => "None now".to_owned(),
                1 => "1 page".to_owned(),
                n => format!("{n} pages"),
            };
            col.says("Open", &open);
            col.says("Network", &format!("{name}’s own, with its localhost and its VPN."));
            if left {
                col.says("Used by", &format!("You. {name} does not name it any more, and its sign-ins stay until you delete it."));
            } else if !said_it {
                col.says("Used by", &format!("You and {name}’s agents, which reach no other page of yours."));
            }
        }
        if id == PRIVATE {
            col.label("Open");
            col.button(Spot::NewPrivate, "New Private Page");
            col.next(4.);
            // Its key as it is now: ⌃⌘N since ⇧⌘N opens a terminal in the
            // home folder.
            let key = crate::app::shortcuts::label(crate::app::menus::Command::PrivateBrowser);
            let lead = if key.is_empty() { String::new() } else { format!("Or {key}, wherever you are. ") };
            let said = match facts.pages(id) {
                0 => format!("{lead}No private page is open now."),
                1 => format!("{lead}1 private page is open now."),
                n => format!("{lead}{n} private pages are open now; they share their sign-ins until the last closes."),
            };
            col.note(&said, 1, 8.);
        } else if computer.is_none() || said_it && !of.list.is_empty() {
            col.label("New pages");
            let x = col.switch(Spot::NewPages);
            col.words(x, "Open new pages in this profile".into());
            col.next(8.);
        }
        if computer.is_none() && id != PRIVATE {
            col.label("Projects");
            let x = col.button(Spot::Projects, "Choose…");
            col.words(x, listed(&facts.project_names(id)));
            col.next(8.);
        }
        if said_it {
            self.lay_out_agents(&mut col, of, its);
        }
        if facts.imports && computer.is_none() && id != PRIVATE {
            col.y += px(12.);
            col.caption("Cookies");
            col.label("Sign-ins");
            col.button(Spot::Import, "Import Cookies…");
            col.next(8.);
        }
        // What every profile is, under the last of its rows; what is below
        // the sheet scrolls into it.
        col.y += px(8.);
        let place = super::agents::this_place();
        match computer {
            Some(name) => col.note(&format!("Its sign-ins are kept on {place} and shared with no profile. They go as you remove {name}."), 1, 0.),
            None => col.note(&format!("Kept on {place}. Pages of two profiles share no cookie, storage or cache."), 1, 0.),
        }
        let y = col.y;
        let bottom = layout.body.y + layout.body.height;
        layout.detail_most = (y + self.detail_top + px(20.) - bottom).max(0);
    }

    /// The name and the colour of one that the person made.
    fn lay_out_name(&self, col: &mut Column) {
        col.label("Name");
        let field = Rect { x: col.control_x, y: col.y, width: col.px(260.).min(col.room), height: col.px(CONTROL) };
        col.layout.spots.push((Spot::Name, field));
        col.layout.field = Some((Spot::Name, field));
        col.next(8.);
        if let Some(why) = &self.refused {
            col.y -= col.px(4.);
            col.note(why, 2, 8.);
        }
        col.label("Colour");
        // Eight of them in a row, closer and smaller where the room is
        // narrow.
        let edge = col.px(3.);
        let side = col.px(22.).min((col.room - edge - 7 * edge) / 8).max(col.px(12.));
        let gap = crate::between((col.room - 8 * side) / 7, edge, col.px(8.));
        for at in 0..COLOURS.len() {
            let r = Rect { x: col.control_x + edge + at as i32 * (side + gap), y: col.y + (col.px(CONTROL) - side) / 2, width: side, height: side };
            col.layout.spots.push((Spot::Colour(at), r));
        }
        col.next(8.);
    }

    /// Which agents may use it, an account a row and those that come later in
    /// one, and whose pages always open in it.
    fn lay_out_agents(&self, col: &mut Column, of: &Profiles, its: &str) {
        let accounts = self.accounts_of(&self.chosen);
        col.y += col.px(12.);
        col.caption("Agents");
        col.label("May use it");
        for account in accounts {
            let x = col.switch(Spot::Agent(account.key.clone()));
            col.layout.marks.push((Rect { x, y: col.y, width: col.px(16.), height: col.px(CONTROL) }, account.mark));
            col.words(x + col.px(23.), account.title.clone());
            col.next(2.);
        }
        let x = col.switch(Spot::Later);
        col.words(x, if accounts.is_empty() { "Every agent" } else { "Agents you add later" }.into());
        col.next(10.);
        if !accounts.is_empty() {
            col.label("Always here");
            let x = col.button(Spot::Opens, "Choose…");
            let always: Vec<String> = accounts.iter().filter(|account| of.opens_of(&account.key) == Some(its)).map(|account| account.title.clone()).collect();
            col.words(x, listed(&always));
            col.next(8.);
        }
    }

    /// What a control says under the pointer: the sentence of its row.
    fn tip(&self, spot: &Spot) -> Option<String> {
        Some(match spot {
            Spot::Name => format!("At most {LONGEST} characters. Leaving the field keeps it."),
            Spot::Colour(_) => "Marks its pages' tabs, beside their globe.".into(),
            Spot::NewPages => "Unless their project names another profile.".into(),
            Spot::Projects => "Their pages open in it, an agent's too.".into(),
            Spot::Import => "From another browser of yours, for the sites you choose.".into(),
            Spot::Agent(_) | Spot::Later => "It opens pages in this profile, and sees and uses those that are open in it.".into(),
            Spot::Opens => "Their pages open in it, whatever the project says.".into(),
            _ => return None,
        })
    }

    /// The head's parts lit as the pointer, the press and the keys are.
    fn lit(&self) -> page::Lit {
        let of = |spot: &Option<Spot>| match spot {
            Some(Spot::Add) => Some(page::Part::Plain(0)),
            Some(Spot::HeadMore) => Some(page::Part::More),
            _ => None,
        };
        page::Lit { hover: of(&self.hover), pressed: of(&self.held), keys: of(&self.focus) }
    }

    /// What the row's menu offers: what its page has a button for, that
    /// deletes it last.
    pub fn row_jobs(&self, facts: &Facts, size: (usize, usize), scale: f64) -> Vec<(&'static str, Spot)> {
        let layout = self.lay_out(facts, size, scale);
        [("New Private Page", Spot::NewPrivate), ("Import Cookies…", Spot::Import), ("Clear Data…", Spot::Clear), ("Delete Profile…", Spot::Delete)].into_iter().filter(|(_, spot)| layout.rect(spot).is_some()).collect()
    }

    /// A choice of the row's menu: what its button on the page does, where
    /// the page still has it.
    pub fn row_chosen(&mut self, spot: Spot, profiles: &mut Profiles, facts: &Facts, size: (usize, usize), scale: f64) -> Outcome {
        let layout = self.lay_out(facts, size, scale);
        if layout.rect(&spot).is_none() {
            return Outcome::Stay;
        }
        self.press(spot, profiles, &layout)
    }

    /// New Profile, chosen in the head's "…".
    pub fn new_profile(&mut self, profiles: &mut Profiles, facts: &Facts, size: (usize, usize), scale: f64) -> Outcome {
        let layout = self.lay_out(facts, size, scale);
        self.press(Spot::Add, profiles, &layout)
    }

    /// A profile's tile: its colour and first letter, the globe of Default,
    /// the glasses of Private, and of another computer what stands for one.
    fn draw_tile(&self, p: &mut Paint<'_, '_>, tile: Rect, own: &Profiles, id: &str, theme: &Theme) {
        let c = &theme.chrome;
        let radius = f64::from(tile.width) / p.scale * 0.27;
        let (of, its) = self.among(own, id);
        match of.colour(its) {
            Some(colour) => {
                p.fill(tile, radius, tint(colour, 0xff));
                let letter: String = of.name(its).chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                let style = if tile.width > p.px(34.) { Style::Dialog } else { Style::Heading };
                p.text(tile, &letter, style, Align::Center, [0xff; 3]);
            }
            None => {
                p.fill(tile, radius, c.tile);
                let icon = match id {
                    PRIVATE => Icon::Private,
                    id if computer_of(id).is_some() => Icon::Computers,
                    _ => Icon::Browser,
                };
                p.sized(tile, icon, if tile.width > p.px(34.) { 20. } else { 16. }, c.secondary);
            }
        }
    }

    fn lay_out_import(&self, import: &Import, facts: &Facts, detail: Rect, scale: f64, layout: &mut Layout) {
        let px = |n: f64| (n * scale).round() as i32;
        let x = detail.x;
        let mut y = detail.y + px(56.);
        let width = detail.width;
        let into = facts.profiles.name(&import.profile);
        let bottom = layout.body.y + layout.body.height;
        let foot_y = bottom - px(FOOT) + px(12.);
        let button = |text: &str| wide(Style::Tab, text, scale) + px(24.);
        let para = |layout: &mut Layout, y: &mut i32, text: String, tone: u8| {
            let lines = wrap_in(if tone == 0 { Style::Entry } else { Style::Message }, &text, width, scale);
            for line in lines {
                layout.words.push((Rect { x, y: *y, width, height: px(18.) }, line, tone));
                *y += px(19.);
            }
            *y += px(8.);
        };
        let back = Rect { x, y: detail.y, width: button("Back"), height: px(CONTROL) };
        let busy = matches!(import.step, Step::Importing { .. });
        if !busy {
            layout.spots.push((Spot::Back, back));
        }
        // Which browser the cookies come from, beside Back.
        let from = match &import.step {
            Step::Reading(at) | Step::Sites { source: at, .. } | Step::Importing { source: at, .. } | Step::Done { source: at, .. } => Some(*at),
            Step::Failed { source, .. } => *source,
            Step::Finding | Step::Sources => None,
        };
        if let Some(at) = from.filter(|at| import.source(*at).is_some()) {
            let x = if busy { x } else { back.x + back.width + px(14.) };
            layout.words.push((Rect { x, y: back.y, width: (detail.x + detail.width - x).max(0), height: back.height }, format!("From {}", import.title(at)), 0));
        }
        match &import.step {
            Step::Finding => para(layout, &mut y, "Looking for your browsers…".into(), 1),
            Step::Sources => {
                para(layout, &mut y, format!("Moonship copies the cookies of the sites you tick, from a browser of yours into {into}, so that their pages open signed in. Nothing is read before you choose, and nothing leaves {}.", super::agents::this_place()), 0);
                if import.sources.is_empty() {
                    let own = if cfg!(target_os = "macos") { "Arc, Safari, " } else { "" };
                    para(layout, &mut y, format!("None of the browsers Moonship reads keeps cookies on {}. It looks for Chrome, {own}Brave, Microsoft Edge, Chromium, Vivaldi, Opera, Helium, Firefox, Zen and their like.", super::agents::this_place()), 1);
                }
                for at in 0..import.sources.len() {
                    let r = Rect { x, y, width, height: px(ROW) };
                    if r.y + r.height > foot_y {
                        break;
                    }
                    layout.spots.push((Spot::Source(at), r));
                    y += px(ROW + 2.);
                }
            }
            Step::Reading(at) => para(layout, &mut y, format!("Reading which sites {} keeps cookies of…", import.title(*at)), 1),
            Step::Sites { source, sites, running } => {
                let title = import.title(*source);
                let field = Rect { x, y, width: px(260.).min(width), height: px(CONTROL) };
                layout.spots.push((Spot::Search, field));
                layout.field = Some((Spot::Search, field));
                let shown = import.shown_sites(sites);
                let all = !shown.is_empty() && shown.iter().all(|site| import.ticked.contains(&site.name));
                let tick = if all { "Untick All Shown" } else { "Tick All Shown" };
                if !shown.is_empty() {
                    layout.spots.push((Spot::TickAll, Rect { x: x + width - button(tick), y, width: button(tick), height: px(CONTROL) }));
                }
                y += px(CONTROL + 10.);
                let mut notes = Vec::new();
                if *running {
                    notes.push(format!("{} runs now: what it signed in to in its last minute may not be read yet.", import.source(*source).map_or("", |s| s.browser.name)));
                }
                if import.source(*source).is_some_and(Source::asks) {
                    notes.push(format!("At Import, macOS asks whether Moonship may use the key {} keeps in your keychain: choose Allow.", import.source(*source).map_or("", |s| s.browser.name)));
                }
                let note_lines: Vec<String> = notes.iter().flat_map(|note| wrap(note, width, scale)).collect();
                let notes_high = note_lines.len() as i32 * px(19.);
                let list = Rect { x, y, width, height: (foot_y - px(10.) - notes_high - y).max(0) };
                layout.sites = list;
                if sites.is_empty() {
                    layout.words.push((Rect { height: px(18.), ..list }, format!("{title} keeps no cookies."), 1));
                } else if shown.is_empty() {
                    layout.words.push((Rect { height: px(18.), ..list }, "No site has that in its name.".into(), 1));
                }
                for (at, site) in shown.iter().enumerate() {
                    let r = Rect { y: list.y + at as i32 * px(SITE) - import.top, height: px(SITE), ..list };
                    if r.y + r.height < list.y - px(SITE) || r.y > list.y + list.height {
                        continue;
                    }
                    layout.spots.push((Spot::Site(site.name.clone()), r));
                }
                layout.most = (shown.len() as i32 * px(SITE) - list.height).max(0);
                let mut at = list.y + list.height + px(6.);
                for line in note_lines {
                    layout.words.push((Rect { x, y: at, width, height: px(18.) }, line, 1));
                    at += px(19.);
                }
                let count = import.ticked.len();
                let start = match count {
                    0 => "Import".to_owned(),
                    1 => "Import 1 Site".to_owned(),
                    n => format!("Import {n} Sites"),
                };
                layout.spots.push((Spot::Start, Rect { x: x + width - button(&start), y: foot_y, width: button(&start), height: px(32.) }));
                let said = if count == 0 { "Tick the sites to bring along.".to_owned() } else { format!("Cookies {into} has of the same hosts are replaced.") };
                layout.words.push((Rect { x, y: foot_y, width: width - button(&start) - px(12.), height: px(32.) }, said, 1));
            }
            Step::Importing { source, sites } => {
                let n = if *sites == 1 { "1 site".to_owned() } else { format!("{sites} sites") };
                para(layout, &mut y, format!("Bringing the cookies of {n} from {} into {into}…", import.title(*source)), 1);
            }
            Step::Done { source, imported, sites, skipped, failed, left } => {
                let n = if *sites == 1 { "1 site".to_owned() } else { format!("{sites} sites") };
                let cookies = if *imported == 1 { "1 cookie".to_owned() } else { format!("{imported} cookies") };
                para(layout, &mut y, format!("{into} has {cookies} of {n} from {} now. Their pages in it are signed in as they load again.", import.title(*source)), 0);
                if *skipped + *failed > 0 {
                    let of = if left.is_empty() { String::new() } else { format!(" of {}", left.iter().take(4).cloned().collect::<Vec<_>>().join(", ")) };
                    let n = skipped + failed;
                    let (count, was) = if n == 1 { ("1 cookie".to_owned(), "was") } else { (format!("{n} cookies"), "were") };
                    para(layout, &mut y, format!("{count}{of} {was} left out: Chromium would not take {} as {}.", if n == 1 { "it" } else { "them" }, if n == 1 { "it was" } else { "they were" }), 1);
                }
                let done = Rect { x: x + width - button("Done"), y: foot_y, width: button("Done"), height: px(32.) };
                layout.spots.push((Spot::Done, done));
                layout.spots.push((Spot::Again, Rect { x: done.x - px(10.) - button("Import More…"), y: foot_y, width: button("Import More…"), height: px(32.) }));
            }
            Step::Failed { source, failure } => {
                let name = source.and_then(|at| import.source(at)).map_or("the browser", |s| s.browser.name);
                para(layout, &mut y, failure.words(name), 2);
                let then = match failure {
                    Failure::NeedsFullDiskAccess => "Give Moonship Full Disk Access in System Settings, under Privacy & Security, then press Try Again. macOS may ask you to quit Moonship first.",
                    Failure::KeychainRefused => "Nothing was imported. Press Try Again to be asked again.",
                    Failure::Busy => "Nothing was imported. Press Try Again in a moment.",
                    _ => "Nothing was imported.",
                };
                para(layout, &mut y, then.into(), 1);
                let retry = Rect { x: x + width - button("Try Again"), y: foot_y, width: button("Try Again"), height: px(32.) };
                layout.spots.push((Spot::Retry, retry));
                if *failure == Failure::NeedsFullDiskAccess {
                    layout.spots.push((Spot::Privacy, Rect { x: retry.x - px(10.) - button("Open Privacy Settings"), y: foot_y, width: button("Open Privacy Settings"), height: px(32.) }));
                }
            }
        }
    }

    /// The spots keys go to with Tab, in order.
    fn order(layout: &Layout) -> Vec<Spot> {
        layout.spots.iter().map(|(spot, _)| spot.clone()).filter(|spot| !matches!(spot, Spot::Row(_) | Spot::Site(_))).collect()
    }

    pub fn input(&mut self, view: View, event: &Event, profiles: &mut Profiles, facts: &Facts, size: (usize, usize), scale: f64) -> Outcome {
        let layout = self.lay_out(facts, size, scale);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(view, key, profiles, &layout),
            Event::Text(text) | Event::Paste(text) => {
                if let Some(field) = self.field_mut() {
                    field.clear_composing();
                    let sites_before = field.value.clone();
                    if field.insert(text, matches!(event, Event::Paste(_))) {
                        self.refused = None;
                    }
                    if self.focus == Some(Spot::Search) && self.import.as_ref().is_some_and(|i| i.search.value != sites_before) {
                        self.scroll_sites_to_top();
                    }
                }
                Outcome::Stay
            }
            Event::Marked { text, selected } => {
                if let Some(field) = self.field_mut() {
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
                Outcome::Stay
            }
            Event::Scroll(scroll) => {
                let by = if scroll.precise { scroll.dy } else { scroll.dy * ROW * scale };
                if self.import.is_none() && layout.detail.contains(scroll.x, scroll.y) {
                    self.detail_top = crate::between(self.detail_top - by.round() as i32, 0, layout.detail_most);
                } else if layout.sites.contains(scroll.x, scroll.y)
                    && let Some(import) = &mut self.import
                {
                    import.top = crate::between(import.top - by.round() as i32, 0, layout.most);
                } else if layout.rows.contains(scroll.x, scroll.y) {
                    let most = layout.rows_most;
                    self.list_top = crate::between(self.list_top - by.round() as i32, 0, most);
                }
                Outcome::Stay
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                Outcome::Stay
            }
            Event::Mouse(mouse) => {
                let spot = layout.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match &spot {
                            Some(spot) if spot.field() => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        // A control's sentence, and the head's tips: why
                        // New Profile is off.
                        let tip = page::tip_at(&layout.page_head.spots, mouse.x as i32, mouse.y as i32).or_else(|| spot.as_ref().and_then(|spot| self.tip(spot)));
                        if tip != self.tip {
                            view.tool_tip(tip.as_deref());
                            self.tip = tip;
                        }
                        self.hover = spot;
                        Outcome::Stay
                    }
                    MouseKind::Down if layout.page_head.unseen(mouse.x, mouse.y) => Outcome::Stay,
                    // A row's menu, as everywhere: the row is chosen first,
                    // which an import under way does not let.
                    MouseKind::Down if mouse.second() => {
                        self.held = None;
                        let Some(Spot::Row(id)) = spot else { return Outcome::Stay };
                        let changed = self.press(Spot::Row(id.clone()), profiles, &layout) == Outcome::Changed;
                        if self.chosen == id && self.import.is_none() { Outcome::Row(changed) } else { Outcome::Stay }
                    }
                    MouseKind::Down if mouse.button == 0 => {
                        if !layout.sheet.contains(mouse.x, mouse.y) {
                            let changed = self.keep_name(profiles);
                            // In Settings the rest is Settings'.
                            if self.inside.is_some() {
                                return if changed { Outcome::Changed } else { Outcome::Stay };
                            }
                            return if changed { Outcome::Changed } else { Outcome::Close };
                        }
                        // Leaving the name keeps it.
                        let mut changed = false;
                        if self.focus == Some(Spot::Name) && spot != Some(Spot::Name) {
                            changed = self.keep_name(profiles);
                        }
                        if let Some((field_spot, r)) = layout.field.clone().filter(|(s, _)| Some(s) == spot.as_ref()) {
                            self.focus = Some(field_spot);
                            let shift = mouse.modifiers & modifiers::SHIFT != 0;
                            if let Some(field) = self.field_mut() {
                                field.locate_in(Style::Entry, mouse.x, text_rect(r, scale), scale, shift, mouse.clicks);
                                field.dragging = true;
                            }
                            return if changed { Outcome::Changed } else { Outcome::Stay };
                        }
                        self.focus = None;
                        self.held = spot.clone();
                        // A menu opens on the press, as everywhere.
                        if let Some(opens @ (Spot::Projects | Spot::Opens)) = spot {
                            self.held = None;
                            return self.press(opens, profiles, &layout);
                        }
                        if changed { Outcome::Changed } else { Outcome::Stay }
                    }
                    MouseKind::Dragged => {
                        if let Some((_, r)) = &layout.field
                            && let Some(field) = self.field_mut()
                            && field.dragging
                        {
                            field.locate_in(Style::Entry, mouse.x, text_rect(*r, scale), scale, true, 1);
                        }
                        Outcome::Stay
                    }
                    MouseKind::Up if mouse.button == 0 => {
                        if let Some(field) = self.field_mut() {
                            field.dragging = false;
                        }
                        match self.held.take().filter(|held| Some(held) == spot.as_ref()) {
                            Some(held) => self.press(held, profiles, &layout),
                            None => Outcome::Stay,
                        }
                    }
                    _ => Outcome::Stay,
                }
            }
            _ => Outcome::Stay,
        }
    }

    fn field_mut(&mut self) -> Option<&mut TextField> {
        match self.focus {
            Some(Spot::Name) => Some(&mut self.name),
            Some(Spot::Search) => self.import.as_mut().map(|import| &mut import.search),
            _ => None,
        }
    }

    /// Whether a field of it has the keyboard.
    pub fn typing(&self) -> bool {
        self.focus.as_ref().is_some_and(Spot::field)
    }

    pub fn select_all(&mut self) {
        if let Some(field) = self.field_mut() {
            field.select_all();
        }
    }

    /// What Copy copies: what is selected in the field with the keys.
    pub fn selected(&mut self) -> Option<String> {
        self.field_mut()?.selected_text().map(str::to_owned)
    }

    fn scroll_sites_to_top(&mut self) {
        if let Some(import) = &mut self.import {
            import.top = 0;
        }
    }

    fn key(&mut self, view: View, key: &window::Key, profiles: &mut Profiles, layout: &Layout) -> Outcome {
        self.held = None;
        let back = key.modifiers & modifiers::SHIFT != 0;
        if self.focus.as_ref().is_some_and(Spot::field) {
            if key.composing {
                if let Some(field) = self.field_mut() {
                    field.edit_key(view, key);
                }
                return Outcome::Stay;
            }
            match key.code {
                0x35 if self.focus == Some(Spot::Name) => {
                    // A way out of what was half typed: the name as it was.
                    self.name = TextField::new(self.title(profiles, &self.chosen), false);
                    (self.refused, self.focus) = (None, None);
                    return Outcome::Stay;
                }
                0x35 => {
                    self.focus = None;
                    return Outcome::Stay;
                }
                0x24 | 0x4c if self.focus == Some(Spot::Name) => {
                    return if self.keep_name(profiles) { Outcome::Changed } else { Outcome::Stay };
                }
                0x30 => {}
                _ => {
                    let before = self.import.as_ref().map(|i| i.search.value.clone());
                    if let Some(field) = self.field_mut()
                        && field.edit_key(view, key)
                    {
                        self.refused = None;
                    }
                    if self.focus == Some(Spot::Search) && self.import.as_ref().map(|i| i.search.value.clone()) != before {
                        self.scroll_sites_to_top();
                    }
                    return Outcome::Stay;
                }
            }
        }
        match key.code {
            0x35 if !key.repeat => {
                if self.import.is_some() {
                    return self.press(Spot::Back, profiles, layout);
                }
                Outcome::Close
            }
            // Tab and Shift-Tab, round the controls.
            0x30 => {
                let changed = self.focus == Some(Spot::Name) && self.keep_name(profiles);
                let order = Self::order(layout);
                if !order.is_empty() {
                    let at = self.focus.as_ref().and_then(|focus| order.iter().position(|spot| spot == focus));
                    let next = match at {
                        Some(at) if back => (at + order.len() - 1) % order.len(),
                        Some(at) => (at + 1) % order.len(),
                        None if back => order.len() - 1,
                        None => 0,
                    };
                    self.focus = order.get(next).cloned();
                    // A control of the detail the keys go to comes into sight.
                    let of_detail = self.focus.as_ref().is_some_and(Spot::of_detail);
                    if let Some(r) = self.focus.as_ref().and_then(|focus| layout.rect(focus))
                        && self.import.is_none()
                        && of_detail
                        && (r.y < layout.detail.y || r.y + r.height > layout.detail.y + layout.detail.height)
                    {
                        let pad = (12. * layout.scale).round() as i32;
                        self.detail_top = if r.y < layout.detail.y {
                            (self.detail_top - (layout.detail.y - r.y) - pad).max(0)
                        } else {
                            (self.detail_top + (r.y + r.height - (layout.detail.y + layout.detail.height)) + pad).min(layout.detail_most)
                        };
                    }
                }
                if changed { Outcome::Changed } else { Outcome::Stay }
            }
            // Up and down the profiles, where no field has the keys.
            0x7e | 0x7d if self.import.is_none() => {
                let ids = self.rows(profiles);
                let at = ids.iter().position(|id| *id == self.chosen).unwrap_or(0);
                let next = if key.code == 0x7e { at.saturating_sub(1) } else { (at + 1).min(ids.len().saturating_sub(1)) };
                if let Some(id) = ids.get(next) {
                    self.choose(profiles, &id.clone());
                }
                Outcome::Stay
            }
            0x24 | 0x4c | 0x31 if !key.repeat => match self.focus.clone() {
                Some(spot) => self.press(spot, profiles, layout),
                None if key.code != 0x31 => match &self.import {
                    Some(Import { step: Step::Sites { .. }, .. }) => self.press(Spot::Start, profiles, layout),
                    Some(Import { step: Step::Done { .. }, .. }) => self.press(Spot::Done, profiles, layout),
                    _ => Outcome::Stay,
                },
                None => Outcome::Stay,
            },
            _ => Outcome::Stay,
        }
    }

    fn press(&mut self, spot: Spot, profiles: &mut Profiles, layout: &Layout) -> Outcome {
        match spot {
            Spot::HeadMore => layout.rect(&Spot::HeadMore).map_or(Outcome::Stay, Outcome::HeadMore),
            Spot::Row(id) => {
                let changed = self.keep_name(profiles);
                if self.import.as_ref().is_some_and(|import| matches!(import.step, Step::Importing { .. })) {
                    return Outcome::Stay;
                }
                self.import = None;
                self.choose(profiles, &id);
                if changed { Outcome::Changed } else { Outcome::Stay }
            }
            Spot::Add => {
                self.keep_name(profiles);
                let name = profiles.free_name();
                match profiles.add(&name) {
                    Ok(id) => {
                        self.import = None;
                        self.choose(profiles, &id);
                        self.name_it();
                        let pitch = (ROW * layout.scale).round() as i32;
                        self.list_top = self.list_top.max(profiles.ids().len() as i32 * pitch - layout.rows.height).max(0);
                        Outcome::Changed
                    }
                    Err(why) => {
                        self.refused = Some(why);
                        Outcome::Stay
                    }
                }
            }
            Spot::Name => {
                self.focus = Some(Spot::Name);
                Outcome::Stay
            }
            Spot::Colour(at) => {
                let chosen = self.chosen.clone();
                self.change(profiles, &["colour", there(&chosen).1, &at.to_string()])
            }
            Spot::NewPages => {
                let chosen = self.chosen.clone();
                let (of, its) = self.among(profiles, &chosen);
                let on = of.new_pages == its;
                self.change(profiles, &["new-pages", if on { DEFAULT } else { there(&chosen).1 }])
            }
            Spot::Projects => layout.rect(&Spot::Projects).map_or(Outcome::Stay, Outcome::ProjectsMenu),
            Spot::Opens => layout.rect(&Spot::Opens).map_or(Outcome::Stay, Outcome::AgentsMenu),
            Spot::Agent(key) => self.change_agents(profiles, |agents, _| agents.with(&key, !agents.have(&key))),
            Spot::Later => self.change_agents(profiles, |agents, known| agents.with_later(!agents.later(), known)),
            Spot::Import => self.start_import(),
            Spot::Clear => Outcome::Clear(self.chosen.clone()),
            Spot::Delete => Outcome::Delete(self.chosen.clone()),
            Spot::Back => {
                let Some(import) = &mut self.import else { return Outcome::Stay };
                match import.step {
                    Step::Sites { .. } | Step::Failed { .. } | Step::Reading(_) if !import.sources.is_empty() => {
                        import.step = Step::Sources;
                        import.ticked.clear();
                        import.search = TextField::default();
                        import.top = 0;
                        if self.focus == Some(Spot::Search) {
                            self.focus = None;
                        }
                    }
                    Step::Importing { .. } => {}
                    _ => {
                        self.import = None;
                        self.focus = None;
                    }
                }
                Outcome::Stay
            }
            Spot::Source(at) => {
                let Some(import) = &mut self.import else { return Outcome::Stay };
                import.step = Step::Reading(at);
                import.ticked.clear();
                Outcome::Read(at)
            }
            Spot::Search => {
                self.focus = Some(Spot::Search);
                Outcome::Stay
            }
            Spot::Site(name) => {
                if let Some(import) = &mut self.import
                    && !import.ticked.remove(&name)
                {
                    import.ticked.insert(name);
                }
                Outcome::Stay
            }
            Spot::TickAll => {
                let Some(import) = &mut self.import else { return Outcome::Stay };
                let Step::Sites { sites, .. } = &import.step else { return Outcome::Stay };
                let shown: Vec<String> = import.shown_sites(sites).into_iter().map(|site| site.name.clone()).collect();
                if shown.iter().all(|name| import.ticked.contains(name)) {
                    for name in &shown {
                        import.ticked.remove(name);
                    }
                } else {
                    import.ticked.extend(shown);
                }
                Outcome::Stay
            }
            Spot::Start => {
                let Some(import) = &mut self.import else { return Outcome::Stay };
                let Step::Sites { source, .. } = import.step else { return Outcome::Stay };
                if import.ticked.is_empty() {
                    return Outcome::Stay;
                }
                let sites: Vec<String> = import.ticked.iter().cloned().collect();
                import.step = Step::Importing { source, sites: sites.len() };
                self.focus = None;
                Outcome::Start(source, sites)
            }
            Spot::Privacy => Outcome::Privacy,
            Spot::NewPrivate => Outcome::NewPrivate,
            Spot::Retry => {
                let Some(import) = &mut self.import else { return Outcome::Stay };
                match import.step {
                    Step::Failed { source: Some(at), .. } => {
                        import.step = Step::Reading(at);
                        Outcome::Read(at)
                    }
                    _ => {
                        import.step = Step::Finding;
                        Outcome::Find
                    }
                }
            }
            Spot::Again => {
                if let Some(import) = &mut self.import {
                    import.step = Step::Sources;
                    import.ticked.clear();
                    import.search = TextField::default();
                }
                self.focus = None;
                Outcome::Stay
            }
            Spot::Done => {
                self.import = None;
                self.focus = None;
                Outcome::Stay
            }
        }
    }

    pub fn draw(&self, facts: &Facts, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let layout = self.lay_out(facts, size, scale);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        // A page as Settings is; in Settings, on its ground.
        if self.inside.is_none() {
            super::look::page(&mut p, size, layout.sheet, theme);
        }
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let focused = |spot: &Spot| self.focus.as_ref() == Some(spot);
        let profiles = facts.profiles;
        // Its head: New Profile, off at the most there can be; while
        // cookies are imported, into which profile.
        let tip = at_most_words();
        let buttons = head_buttons(profiles.list.len() >= MOST, &tip);
        page::head(&mut p, &layout.page_head, &page_head(&buttons), self.lit(), theme, &mut |_, _, _| {});
        if let Some(import) = &self.import {
            p.text(layout.title, &format!("Import Cookies into {}", profiles.name(&import.profile)), Style::Quiet, Align::Start, c.secondary);
        }
        let hair = p.px(1.).max(1);
        p.fill(Rect { x: layout.sheet.x, y: layout.body.y, width: layout.sheet.width, height: hair }, 0., theme.edge());
        p.fill(Rect { x: layout.list.x + layout.list.width, y: layout.body.y, width: hair, height: layout.body.height }, 0., theme.edge());
        let mut caret = None;
        // The list.
        let edge = p.px(2.);
        p.marks.push(Mark::Clip(Some(Rect { y: layout.rows.y - edge, height: layout.rows.height + 2 * edge, ..layout.rows })));
        if let Some(r) = layout.others {
            p.text(r, OTHER_COMPUTERS, Style::Caption, Align::Start, c.tertiary);
        }
        for (spot, r) in &layout.spots {
            let Spot::Row(id) = spot else { continue };
            let chosen = *id == self.chosen;
            if chosen || lit(spot) {
                p.fill(*r, scale::HIGHLIGHT, theme.over());
            }
            let tile = Rect { x: r.x + p.px(9.), y: r.y + (r.height - p.px(TILE)) / 2, width: p.px(TILE), height: p.px(TILE) };
            self.draw_tile(&mut p, tile, profiles, id, theme);
            let x = tile.x + tile.width + p.px(11.);
            let text = Rect { x, width: (r.x + r.width - p.px(8.) - x).max(0), ..*r };
            let name = if chosen && self.focus == Some(Spot::Name) { visible(self.name.value.trim()) } else { self.title(profiles, id) };
            p.text(Rect { y: r.y + p.px(6.), height: p.px(18.), ..text }, &name, Style::Quiet, Align::Start, c.label);
            let under = if let (Some(computer), its) = there(id) {
                match (its, facts.pages(id)) {
                    (DEFAULT, 0) => "No page is open".to_owned(),
                    (DEFAULT, 1) => "1 page is open".to_owned(),
                    (DEFAULT, n) => format!("{n} pages are open"),
                    (_, 0) => format!("On {computer}"),
                    (_, 1) => format!("On {computer} · 1 page"),
                    (_, n) => format!("On {computer} · {n} pages"),
                }
            } else if *id == profiles.new_pages {
                "New pages open here".to_owned()
            } else if id == PRIVATE {
                "Keeps nothing".to_owned()
            } else {
                match facts.project_names(id).len() {
                    0 => if id == DEFAULT { "Built in".to_owned() } else { "Its own cookies".to_owned() },
                    1 => "1 project".to_owned(),
                    n => format!("{n} projects"),
                }
            };
            p.text(Rect { y: r.y + p.px(24.), height: p.px(16.), ..text }, &under, Style::Message, Align::Start, c.tertiary);
        }
        p.marks.push(Mark::Clip(None));
        // A profile's detail that scrolls is drawn inside what is seen of it.
        let clip_detail = self.import.is_none() && layout.detail_most > 0;
        let clip = |p: &mut Paint<'_, '_>, on: bool| {
            if clip_detail {
                p.marks.push(Mark::Clip(on.then_some(layout.detail)));
            }
        };
        // The tile of the detail's head, which stays as the rest scrolls;
        // its name and line are words.
        if self.import.is_none()
            && let Some(tile) = layout.item_tile
        {
            self.draw_tile(&mut p, tile, profiles, &self.chosen, theme);
        }
        for (at, (r, text, tone)) in layout.words.iter().enumerate() {
            let (style, ink) = match tone {
                1 => (Style::Message, c.tertiary),
                2 => (Style::Message, theme.status_label("error")),
                3 => (Style::Headline, c.label),
                4 => (Style::Dialog, c.label),
                _ => (Style::Entry, c.label),
            };
            let of_detail = r.x >= layout.detail.x && !layout.head_words.contains(&at);
            clip(&mut p, of_detail);
            p.text(*r, text, style, Align::Start, ink);
            clip(&mut p, false);
        }
        for (r, mark) in &layout.marks {
            clip(&mut p, true);
            p.sized(*r, *mark, 15., c.secondary);
            clip(&mut p, false);
        }
        let (of, its) = self.among(profiles, &self.chosen);
        let agents = of.agents_of(its);
        // The controls; the sites' rows inside their list alone.
        for (spot, r) in &layout.spots {
            let r = *r;
            let of_detail = spot.of_detail();
            clip(&mut p, of_detail);
            // A field scrolled out of sight shows no caret.
            let seen = !clip_detail || !of_detail || (r.y >= layout.detail.y && r.y + r.height <= layout.detail.y + layout.detail.height);
            match spot {
                Spot::Row(_) | Spot::Add | Spot::HeadMore => {}
                Spot::Name | Spot::Search => {
                    super::look::field(&mut p, r, super::look::State::REST.focused(focused(spot)), theme);
                    let (field, placeholder) = match spot {
                        Spot::Name => (&self.name, "A name"),
                        _ => match &self.import {
                            Some(import) => (&import.search, "Search sites"),
                            None => continue,
                        },
                    };
                    // A field clips its words to itself: one the detail has
                    // scrolled partly out of sight shows none, as they
                    // would stand over the profile's head.
                    if seen && let Some(at) = field.paint_in(Style::Entry, &mut p, theme, text_rect(r, scale), focused(spot), placeholder) {
                        caret = Some(at);
                    }
                    if *spot == Spot::Name
                        && self.saved.is_some_and(|at| at.elapsed() < card::SAVED_FOR)
                    {
                        // The window's one Saved.
                        let w = card::saved_wide(scale);
                        p.saved(Rect { x: r.x + r.width + p.px(10.), width: w, ..r }, theme);
                    }
                }
                Spot::Colour(at) => {
                    let colour = COLOURS[*at % COLOURS.len()].1;
                    let chosen = of.find(its).is_some_and(|profile| profile.colour == *at);
                    if chosen || focused(spot) {
                        let ring = p.px(3.);
                        p.fill(Rect { x: r.x - ring, y: r.y - ring, width: r.width + 2 * ring, height: r.height + 2 * ring }, 14., tint(if focused(spot) { theme.accent() } else { c.label }, 0xd0));
                        p.fill(Rect { x: r.x - ring / 2, y: r.y - ring / 2, width: r.width + ring, height: r.height + ring }, 13., tint(c.card, 0xff));
                    }
                    p.fill(r, 11., tint(colour, if lit(spot) { 0xe0 } else { 0xff }));
                }
                Spot::NewPages | Spot::Agent(_) | Spot::Later => {
                    let on = match spot {
                        Spot::Agent(key) => agents.have(key),
                        Spot::Later => agents.later(),
                        _ => of.new_pages == its,
                    };
                    super::look::switch(&mut p, r, on, super::look::State::hover(lit(spot)).focused(focused(spot)), theme);
                }
                Spot::Source(at) => {
                    let Some(import) = &self.import else { continue };
                    let Some(source) = import.source(*at) else { continue };
                    if lit(spot) || focused(spot) {
                        p.fill(r, scale::HIGHLIGHT, theme.over());
                    }
                    let tile = Rect { x: r.x + p.px(8.), y: r.y + (r.height - p.px(30.)) / 2, width: p.px(30.), height: p.px(30.) };
                    p.fill(tile, 8., c.tile);
                    p.sized(tile, Icon::Browser, 16., c.secondary);
                    let x = tile.x + tile.width + p.px(12.);
                    let text = Rect { x, width: (r.x + r.width - p.px(30.) - x).max(0), ..r };
                    p.text(Rect { y: r.y + p.px(6.), height: p.px(18.), ..text }, &import.title(*at), Style::Quiet, Align::Start, c.label);
                    let said = match source.browser.engine {
                        Engine::Chromium { .. } if source.asks() => format!("macOS asks for the key {} keeps in your keychain", source.browser.name),
                        Engine::Safari => "Needs Full Disk Access for Moonship".to_owned(),
                        _ => "Read as it is on disk".to_owned(),
                    };
                    p.text(Rect { y: r.y + p.px(24.), height: p.px(16.), ..text }, &said, Style::Message, Align::Start, c.tertiary);
                    p.sized(Rect { x: r.x + r.width - p.px(26.), width: p.px(16.), ..r }, Icon::Right, 13., c.tertiary);
                }
                Spot::Site(name) => {
                    let Some(import) = &self.import else { continue };
                    let Step::Sites { sites, .. } = &import.step else { continue };
                    p.marks.push(Mark::Clip(Some(layout.sites)));
                    if lit(spot) {
                        p.fill(r, scale::HIGHLIGHT, theme.over());
                    }
                    let ticked = import.ticked.contains(name);
                    let side = p.px(16.);
                    let square = Rect { x: r.x + p.px(8.), y: r.y + (r.height - side) / 2, width: side, height: side };
                    super::look::check(&mut p, square, ticked, super::look::State::REST, theme);
                    let count = sites.iter().find(|site| site.name == *name).map_or(0, |site| site.count);
                    let said = if count == 1 { "1 cookie".to_owned() } else { format!("{count} cookies") };
                    let w = wide(Style::Message, &said, scale);
                    p.text(Rect { x: r.x + r.width - p.px(8.) - w, width: w, ..r }, &said, Style::Message, Align::End, c.tertiary);
                    let x = square.x + side + p.px(12.);
                    p.text(Rect { x, width: (r.x + r.width - p.px(20.) - w - x).max(0), ..r }, name, Style::Entry, Align::Start, c.label);
                    p.marks.push(Mark::Clip(None));
                }
                _ => {
                    let (text, look) = match spot {
                        Spot::Projects | Spot::Opens => ("Choose…".to_owned(), Look::Plain),
                        Spot::Import => ("Import Cookies…".to_owned(), Look::Plain),
                        Spot::Clear => ("Clear Data…".to_owned(), Look::Plain),
                        Spot::Delete => ("Delete Profile…".to_owned(), Look::Danger),
                        Spot::Back => ("Back".to_owned(), Look::Plain),
                        Spot::TickAll => {
                            let all = self.import.as_ref().is_some_and(|import| match &import.step {
                                Step::Sites { sites, .. } => {
                                    let shown = import.shown_sites(sites);
                                    !shown.is_empty() && shown.iter().all(|site| import.ticked.contains(&site.name))
                                }
                                _ => false,
                            });
                            ((if all { "Untick All Shown" } else { "Tick All Shown" }).to_owned(), Look::Plain)
                        }
                        Spot::Start => {
                            let count = self.import.as_ref().map_or(0, |import| import.ticked.len());
                            let text = match count {
                                0 => "Import".to_owned(),
                                1 => "Import 1 Site".to_owned(),
                                n => format!("Import {n} Sites"),
                            };
                            (text, if count == 0 { Look::Off } else { Look::Accent })
                        }
                        Spot::Privacy => ("Open Privacy Settings".to_owned(), Look::Plain),
                        Spot::NewPrivate => ("New Private Page".to_owned(), Look::Plain),
                        Spot::Retry => ("Try Again".to_owned(), Look::Accent),
                        Spot::Again => ("Import More…".to_owned(), Look::Plain),
                        Spot::Done => ("Done".to_owned(), Look::Accent),
                        _ => continue,
                    };
                    draw_button(&mut p, r, &text, look, lit(spot), focused(spot), theme);
                }
            }
        }
        clip(&mut p, false);
        caret
    }

    /// Where everything is, as the window's tests read it.
    pub fn describe(&self, facts: &Facts, size: (usize, usize), scale: f64) -> String {
        let layout = self.lay_out(facts, size, scale);
        let mut out = format!("browser-sheet {} chosen={}{}\n", layout.sheet, self.chosen, match &self.import {
            Some(import) => format!(" import={}", match &import.step {
                Step::Finding => "finding".to_owned(),
                Step::Sources => format!("sources:{}", import.sources.len()),
                Step::Reading(at) => format!("reading:{at}"),
                Step::Sites { sites, running, .. } => format!("sites:{}:ticked:{}{}", sites.len(), import.ticked.len(), if *running { ":running" } else { "" }),
                Step::Importing { .. } => "importing".to_owned(),
                Step::Done { imported, skipped, failed, .. } => format!("done:{imported}:{}", skipped + failed),
                Step::Failed { failure, .. } => format!("failed:{failure:?}"),
            }),
            None => String::new(),
        });
        if let Some(r) = layout.others {
            let _ = writeln!(out, "browser-caption {r} {OTHER_COMPUTERS}");
        }
        let (of, its) = self.among(facts.profiles, &self.chosen);
        let agents = of.agents_of(its);
        for (spot, r) in &layout.spots {
            let focus = if self.focus.as_ref() == Some(spot) { " focus" } else { "" };
            let on = match spot {
                Spot::Agent(key) => agents.have(key),
                Spot::Later => agents.later(),
                _ => false,
            };
            let _ = writeln!(out, "browser-button {} {r}{}{focus}", spot.word(), if on { " on" } else { "" });
        }
        if facts.profiles.list.len() >= MOST
            && let Some((_, r)) = layout.page_head.spots.parts.iter().find(|(part, _)| *part == page::Part::Plain(0))
        {
            let _ = writeln!(out, "browser-button add {r} off | {}", at_most_words());
        }
        if let Some((spot, _)) = &layout.field {
            let field = match spot {
                Spot::Name => &self.name,
                _ => match &self.import {
                    Some(import) => &import.search,
                    None => &self.name,
                },
            };
            let _ = writeln!(out, "browser-field {} {}", spot.word(), field.describe());
        }
        for (r, text, tone) in &layout.words {
            let _ = writeln!(out, "browser-says {tone} {r} {text}");
        }
        if let Some(import) = &self.import {
            for at in 0..import.sources.len() {
                let _ = writeln!(out, "browser-source {at} {}", import.title(at));
            }
        }
        out
    }
}

/// What stands over the browsers of other computers in the list.
const OTHER_COMPUTERS: &str = "Other Computers";

/// Why New Profile is off.
fn at_most_words() -> String {
    format!("At most {MOST} profiles")
}

/// The head's one button: New Profile, off at the most there can be.
fn head_buttons(off: bool, tip: &str) -> [page::Button<'_>; 1] {
    [page::Button { icon: Some(Icon::Plus), off, tip: if off { tip } else { "" }, ..page::Button::words("New Profile") }]
}

/// The page's part of Settings' head: no name of its own, Settings has it.
fn page_head<'a>(buttons: &'a [page::Button<'a>]) -> page::Head<'a> {
    page::Head { plain: buttons, ..page::Head::default() }
}

/// Names in a row, for the line beside the button that chooses them.
fn listed(names: &[String]) -> String {
    if names.is_empty() { "None".to_owned() } else { names.join(", ") }
}

/// What a profile is, under its name in the head of its detail: as the
/// list says it, with where new pages open and its projects.
fn item_line(facts: &Facts, id: &str) -> String {
    let profiles = facts.profiles;
    match there(id) {
        (Some(_), DEFAULT) => return "Another computer".to_owned(),
        (Some(computer), _) => return format!("On {computer}"),
        _ => {}
    }
    let mut line = if profiles.find(id).is_some() {
        "Its own cookies".to_owned()
    } else if id == PRIVATE {
        "Keeps nothing".to_owned()
    } else {
        "Built in".to_owned()
    };
    if id != PRIVATE && profiles.new_pages == id {
        line.push_str(" · New pages open here");
    }
    match facts.project_names(id).len() {
        0 => {}
        1 => line.push_str(" · 1 project"),
        n => {
            let _ = write!(line, " · {n} projects");
        }
    }
    line
}

/// Where a field's text goes in it.
fn text_rect(r: Rect, scale: f64) -> Rect {
    let pad = (10. * scale).round() as i32;
    Rect { x: r.x + pad, width: (r.width - 2 * pad).max(0), ..r }
}

/// A paragraph in lines no wider than `width` pixels.
fn wrap(text: &str, width: i32, scale: f64) -> Vec<String> {
    wrap_in(Style::Message, text, width, scale)
}

/// Lines of `text` as wide as `width` holds in `style`.
fn wrap_in(style: Style, text: &str, width: i32, scale: f64) -> Vec<String> {
    let room = f64::from(width) / scale;
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let tried = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if !line.is_empty() && style.wide(&tried) > room {
            lines.push(std::mem::take(&mut line));
            line = word.to_owned();
        } else {
            line = tried;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Plain,
    Accent,
    Danger,
    Off,
}

fn draw_button(p: &mut Paint<'_, '_>, r: Rect, text: &str, look: Look, over: bool, focused: bool, theme: &Theme) {
    use super::look::{Kind, State};
    // The window's buttons: the one a step of the page is for in blue,
    // what destroys in red.
    let (kind, off) = match look {
        Look::Accent => (Kind::Main, false),
        Look::Off => (Kind::Plain, true),
        Look::Danger => (Kind::Danger, false),
        Look::Plain => (Kind::Plain, false),
    };
    super::look::button(p, r, text, None, kind, State { hover: over, pressed: false, off, focus: focused }, theme);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::settings_screen::{Place, Section};

    fn accounts() -> Vec<Account> {
        let account = |(key, title): (&str, &str)| Account { key: key.into(), title: title.into(), mark: Icon::agent(key.split('@').next().unwrap()) };
        [("claude", "Claude Code"), ("claude@work", "Claude Code · Work"), ("codex", "Codex")].map(account).to_vec()
    }

    fn apart(one: &Rect, other: &Rect) -> bool {
        one.x + one.width <= other.x || other.x + other.width <= one.x || one.y + one.height <= other.y || other.y + other.height <= one.y
    }

    #[test]
    fn in_settings_new_profile_is_in_the_head_a_profiles_jobs_in_its_own_and_nothing_overlaps() {
        let mut profiles = Profiles::read("");
        let work = profiles.add("Work").unwrap();
        let projects = [("/p/orbit".to_owned(), "orbit".to_owned())];
        let facts = Facts { profiles: &profiles, computer: "local", projects: &projects, pages: &[], imports: true };
        for chosen in [work.as_str(), DEFAULT, PRIVATE] {
            let mut page = BrowserPage::new(&profiles, Some(chosen));
            page.know(accounts(), Vec::new());
            for scale in [1., 2.] {
                for (width, height) in [(1360., 850.), (1100., 760.), (700., 600.), (480., 600.)] {
                    let size = ((width * scale) as usize, (height * scale) as usize);
                    let place = Place::of(Section::Browser, size, scale);
                    page.inside = Some(place);
                    let layout = page.lay_out(&facts, size, scale);
                    let said = format!("{chosen} {width}×{height}@{scale}");
                    if width >= 1000. {
                        assert_eq!((f64::from(layout.list.width) / scale).round(), LIST, "{said}");
                    }
                    // New Profile in the head's row; no button at the
                    // list's foot.
                    let add = layout.rect(&Spot::Add).or_else(|| layout.rect(&Spot::HeadMore)).unwrap_or_else(|| panic!("{said}: no New Profile"));
                    assert!(add.y >= place.area.y && add.y + add.height <= place.area.y + place.head, "{said}: {add:?}");
                    // Clear Data… and Delete Profile… in the head of the
                    // detail, by its tile.
                    let tile = layout.item_tile.unwrap();
                    let jobs: Vec<Spot> = layout.spots.iter().map(|(spot, _)| spot.clone()).filter(|spot| matches!(spot, Spot::Clear | Spot::Delete)).collect();
                    let expected = match chosen {
                        PRIVATE => vec![],
                        DEFAULT => vec![Spot::Clear],
                        _ => vec![Spot::Delete, Spot::Clear],
                    };
                    assert_eq!(jobs, expected, "{said}");
                    for spot in &jobs {
                        let r = layout.rect(spot).unwrap();
                        assert!(r.y < tile.y + tile.height + (40. * scale) as i32, "{said}: {spot:?} {r:?}");
                    }
                    // Nothing to press lies over another, and all of it is
                    // within the sheet.
                    let spots: Vec<(Spot, Rect)> = layout.spots.iter().filter(|(spot, _)| !matches!(spot, Spot::Row(_))).cloned().collect();
                    for (n, (spot, r)) in spots.iter().enumerate() {
                        assert!(r.x >= layout.sheet.x && r.x + r.width <= layout.sheet.x + layout.sheet.width, "{said}: {spot:?} {r:?}");
                        for (other, o) in &spots[n + 1..] {
                            assert!(apart(r, o), "{said}: {spot:?} {r:?} over {other:?} {o:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_profiles_row_offers_what_its_page_has_a_button_for() {
        let mut profiles = Profiles::read("");
        let work = profiles.add("Work").unwrap();
        let kept = Profiles::read(profiles.text());
        let facts = Facts { profiles: &kept, computer: "local", projects: &[], pages: &[], imports: true };
        let size = (1360, 850);
        let jobs = |chosen: &str| BrowserPage::new(&kept, Some(chosen)).row_jobs(&facts, size, 1.).into_iter().map(|(words, _)| words).collect::<Vec<_>>();
        assert_eq!(jobs(&work), ["Import Cookies…", "Clear Data…", "Delete Profile…"]);
        assert_eq!(jobs(DEFAULT), ["Import Cookies…", "Clear Data…"]);
        assert_eq!(jobs(PRIVATE), ["New Private Page"]);
        let mut page = BrowserPage::new(&kept, Some(DEFAULT));
        assert_eq!(page.row_chosen(Spot::Clear, &mut profiles, &facts, size, 1.), Outcome::Clear(DEFAULT.into()));
        // The one that is built in is not deleted.
        assert_eq!(page.row_chosen(Spot::Delete, &mut profiles, &facts, size, 1.), Outcome::Stay);
    }

    #[test]
    fn the_browsers_of_other_computers_stand_under_the_profiles_and_only_their_data_is_cleared() {
        let mut profiles = Profiles::read("");
        let work = profiles.add("Work").unwrap();
        for name in ["studio", "Attic PC"] {
            profiles.computer(name);
        }
        let mut kept = Profiles::read(profiles.text());
        let pages = [("@studio".to_owned(), 2)];
        let facts = Facts { profiles: &profiles, computer: "local", projects: &[], pages: &pages, imports: true };
        let listed = [DEFAULT, PRIVATE, &work, "@Attic PC", "@studio"];
        for chosen in ["@studio", "@Attic PC"] {
            // One of no such computer: the first of the list.
            let mut page = BrowserPage::new(&profiles, Some("@nobody"));
            assert_eq!(page.chosen, listed[0]);
            page.choose(&profiles, chosen);
            for (width, height, scale) in [(1360., 850., 1.), (1100., 760., 2.), (700., 600., 1.), (480., 600., 2.)] {
                let size = ((width * scale) as usize, (height * scale) as usize);
                let place = Place::of(Section::Browser, size, scale);
                page.inside = Some(place);
                let layout = page.lay_out(&facts, size, scale);
                let said = format!("{chosen} {width}×{height}@{scale}");
                let rows: Vec<(String, Rect)> = layout.spots.iter().filter_map(|(spot, r)| if let Spot::Row(id) = spot { Some((id.clone(), *r)) } else { None }).collect();
                assert!(rows.iter().map(|(id, _)| id.as_str()).eq(listed.iter().copied()), "{said}: {rows:?}");
                // What they are stands over the first of them.
                let caption = layout.others.unwrap();
                assert!(rows.iter().all(|(id, r)| apart(r, &caption) && (r.y > caption.y) == id.starts_with('@')), "{said}: {caption:?} {rows:?}");
                // Nothing of a profile's: no name to change and no import.
                let others: Vec<Spot> = layout.spots.iter().map(|(spot, _)| spot.clone()).filter(|spot| !matches!(spot, Spot::Row(_) | Spot::Add | Spot::HeadMore)).collect();
                assert_eq!(others, [Spot::Clear], "{said}");
                assert!(layout.rect(&Spot::Add).or_else(|| layout.rect(&Spot::HeadMore)).is_some(), "{said}");
                // Its words stay within their column.
                for (r, text, _) in &layout.words {
                    assert!(r.x + r.width <= layout.sheet.x + layout.sheet.width, "{said}: {text} {r:?}");
                }
            }
            let size = (1360, 850);
            assert_eq!(page.row_jobs(&facts, size, 1.).into_iter().map(|(words, _)| words).collect::<Vec<_>>(), ["Clear Data…"]);
            assert_eq!(page.row_chosen(Spot::Clear, &mut kept, &facts, size, 1.), Outcome::Clear(chosen.into()));
            assert_eq!(page.start_import(), Outcome::Stay);
        }
        // One that said its profiles has each in a row under its own, and its
        // agents are chosen there; one it did not is as it is known here.
        let mut theirs = Profiles::read("");
        let shop = theirs.add("Shop").unwrap();
        profiles.jar("Attic PC", "p1", "Bank", 2);
        profiles.jar("studio", "p1", "Bank", 2);
        let facts = Facts { profiles: &profiles, computer: "local", projects: &[], pages: &pages, imports: true };
        let mut page = BrowserPage::new(&profiles, None);
        page.know(accounts(), vec![There { computer: "studio".into(), profiles: theirs, accounts: accounts() }]);
        let shop = said("studio", &shop);
        // What one kept that its computer does not name any more is still here.
        assert_eq!(page.rows(&profiles)[3..], ["@Attic PC", "@Attic PC/p1", "@studio", &shop, "@studio/p1"]);
        assert_eq!([page.title(&profiles, "@Attic PC/p1"), page.title(&profiles, &shop), page.title(&profiles, "@studio")], ["Bank", "Shop", "studio"]);
        let mut spots = |chosen: &str| {
            page.choose(&profiles, chosen);
            let spots = page.lay_out(&facts, (1360, 850), 1.).spots.into_iter().map(|(spot, _)| spot.word());
            spots.filter(|spot| !spot.starts_with("row-") && !spot.starts_with("colour-") && spot != "add").collect::<Vec<_>>().join(" ")
        };
        assert_eq!(spots("@Attic PC/p1"), "clear");
        assert_eq!(spots("@studio/p1"), "delete clear");
        assert_eq!(spots(&shop), "delete clear name new-pages agent-claude agent-claude@work agent-codex agents-later opens");
        assert_eq!(spots("@studio"), "clear new-pages agent-claude agent-claude@work agent-codex agents-later opens");
        // Its private pages are its own.
        page.choose(&profiles, "@studio/private");
        assert_eq!(page.chosen, "@studio");

        let page = BrowserPage::new(&profiles, Some("@studio"));
        // One line after another, wherever these letters end each.
        let said = page.describe(&facts, (2720, 1700), 2.);
        let told = said.lines().filter_map(|line| line.strip_prefix("browser-says ")?.splitn(6, ' ').nth(5)).collect::<Vec<_>>().join(" ");
        assert!(told.contains(" 2 pages ") && told.contains("studio’s own, with its localhost and its VPN."), "{said}");
        // It is removed while the page shows it.
        let mut page = page;
        profiles.forget_computer("studio");
        page.settle(&profiles);
        assert_eq!(page.chosen, DEFAULT);
    }

    /// Which agents may use a profile is a switch each: one of this computer
    /// changes at once, and another is asked to change its own.
    #[test]
    fn who_may_use_a_profile_is_switched_in_its_detail_there_too() {
        let mut mine = Profiles::read("");
        let bank = mine.add("Bank").unwrap();
        let mut theirs = Profiles::read("");
        let shop = theirs.add("Shop").unwrap();
        let mut page = BrowserPage::new(&mine, Some(&bank));
        page.know(accounts(), vec![There { computer: "studio".into(), profiles: theirs, accounts: accounts() }]);
        let press = |page: &mut BrowserPage, mine: &mut Profiles, spot: Spot| {
            let kept = Profiles::read(mine.text());
            let facts = Facts { profiles: &kept, computer: "local", projects: &[], pages: &[], imports: true };
            page.row_chosen(spot, mine, &facts, (1360, 850), 1.)
        };
        let keys = |keys: &[&str]| keys.iter().map(|key| (*key).to_owned()).collect::<Vec<_>>();
        for (spot, then) in [
            (Spot::Agent("codex".into()), Agents::But(keys(&["codex"]))),
            (Spot::Later, Agents::Only(keys(&["claude", "claude@work"]))),
            (Spot::Agent("claude".into()), Agents::Only(keys(&["claude@work"]))),
            (Spot::Later, Agents::But(keys(&["claude", "codex"]))),
        ] {
            assert_eq!(press(&mut page, &mut mine, spot), Outcome::Changed);
            assert_eq!(mine.agents_of(&bank), then);
        }
        assert!(matches!(press(&mut page, &mut mine, Spot::Opens), Outcome::AgentsMenu(_)));
        // One whose pages open in it may use it.
        assert_eq!(page.opens(&mut mine, "codex", true), Outcome::Changed);
        assert_eq!(page.openers(&mine).into_iter().map(|(key, _, on, other)| (key, on, other)).collect::<Vec<_>>(), [("claude".into(), false, None), ("claude@work".into(), false, None), ("codex".into(), true, None)]);
        assert_eq!(mine.agents_of(&bank), Agents::But(keys(&["claude"])));
        page.choose(&mine, DEFAULT);
        assert_eq!(page.openers(&mine)[2].3.as_deref(), Some("Bank"));

        let before = mine.clone();
        page.choose(&mine, &said("studio", &shop));
        page.name = TextField::new("Office".into(), false);
        assert!(!page.keep_name(&mut mine) && page.saved.is_none());
        for spot in [Spot::Agent("codex".into()), Spot::Colour(5), Spot::NewPages] {
            assert_eq!(press(&mut page, &mut mine, spot), Outcome::Stay);
        }
        let asked: Vec<String> = page.asks.drain(..).map(|(computer, words)| format!("{computer}: {}", words.join(" "))).collect();
        assert_eq!(asked, [format!("studio: rename {shop} Office"), format!("studio: agents {shop} but codex"), format!("studio: colour {shop} 5"), format!("studio: new-pages {shop}")]);
        assert_eq!(mine, before);
    }

    #[test]
    fn a_name_typed_is_kept_as_the_page_goes_and_why_it_cannot_be_is_told() {
        let mut profiles = Profiles::read("");
        let (work, _) = (profiles.add("Work").unwrap(), profiles.add("Home").unwrap());
        let mut left = |typed: &str, focus: Option<Spot>| {
            let mut page = BrowserPage::new(&profiles, Some(&work));
            (page.name, page.focus) = (TextField::new(typed.into(), false), focus);
            (page.leave(&mut profiles), profiles.name(&work))
        };
        assert_eq!(left("Office", Some(Spot::Name)), (Ok(true), "Office".into()));
        assert_eq!(left("Office", Some(Spot::Name)), (Ok(false), "Office".into()));
        assert!(matches!(left("Home", Some(Spot::Name)), (Err(why), name) if !why.is_empty() && name == "Office"));
        assert_eq!(left("Other", None), (Ok(false), "Office".into()));
    }

    /// What could not be kept is said where it was done, of a profile that is
    /// built in too, and what was typed stays.
    #[test]
    fn why_something_was_not_kept_is_read_on_the_page_and_the_name_stays_as_it_was_typed() {
        let mut profiles = Profiles::read("");
        let work = profiles.add("Work").unwrap();
        for chosen in [work.as_str(), DEFAULT, "@studio"] {
            profiles.computer("studio");
            let facts = Facts { profiles: &profiles, computer: "local", projects: &[], pages: &[], imports: true };
            let mut page = BrowserPage::new(&profiles, Some(chosen));
            (page.name, page.focus, page.saved) = (TextField::new("Office".into(), false), Some(Spot::Name), Some(Instant::now()));
            page.refuse(&profiles, "The disk is full.".into());
            page.settle(&profiles);
            assert_eq!((page.chosen.as_str(), page.name.value.as_str(), page.saved), (chosen, "Office", None));
            let said = page.describe(&facts, (2720, 1700), 2.);
            assert!(said.contains("The disk is full."), "{chosen}: {said}");
        }
    }

    #[test]
    fn a_profile_says_what_it_is_under_its_name_and_its_rows_sentences_are_tips() {
        let mut profiles = Profiles::read("");
        let work = profiles.add("Work").unwrap();
        let projects = [("/p/orbit".to_owned(), "orbit".to_owned())];
        let facts = Facts { profiles: &profiles, computer: "local", projects: &projects, pages: &[], imports: true };
        assert_eq!(item_line(&facts, &work), "Its own cookies");
        assert_eq!(item_line(&facts, DEFAULT), "Built in · New pages open here");
        assert_eq!(item_line(&facts, PRIVATE), "Keeps nothing");
        let page = BrowserPage::new(&profiles, Some(&work));
        assert_eq!(page.tip(&Spot::NewPages).as_deref(), Some("Unless their project names another profile."));
        let said = page.describe(&facts, (2720, 1700), 2.);
        assert!(!said.contains("Unless their project names another profile."), "{said}");
        assert!(said.contains(&format!(" Kept on {}. Pages of two profiles share no", crate::app::agents::this_place())), "{said}");
    }
}
