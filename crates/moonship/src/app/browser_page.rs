//! The Browser page: a sheet over the dimmed window with the profiles of
//! the browser on the left, what the chosen one is on the right, and the
//! import of cookies from the person's own browsers in its place while
//! that is under way. Drawn, said and pressed here; the window keeps the
//! profiles, runs what reads other browsers and tells the browser.
use super::{
    browser_profiles::{COLOURS, DEFAULT, LONGEST, MOST, PRIVATE, Profiles},
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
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
const LIST: f64 = 250.;
const ROW: f64 = 46.;
const SITE: f64 = 34.;
const LABEL: f64 = 132.;
const CONTROL: f64 = 28.;
const FOOT: f64 = 56.;

/// What can be pressed, or hold the keys, on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Close,
    Row(String),
    Add,
    Name,
    Colour(usize),
    NewPages,
    Projects,
    Import,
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
            Spot::Close => "close".into(),
            Spot::Row(id) => format!("row-{id}"),
            Spot::Add => "add".into(),
            Spot::Name => "name".into(),
            Spot::Colour(at) => format!("colour-{}", COLOURS[*at % COLOURS.len()].0.to_lowercase()),
            Spot::NewPages => "new-pages".into(),
            Spot::Projects => "projects".into(),
            Spot::Import => "import".into(),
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
        let typed = self.search.value.trim().to_lowercase();
        sites.iter().filter(|site| typed.is_empty() || site.name.contains(&typed)).collect()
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
    /// a profile's projects, under its button.
    ProjectsMenu(Rect),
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
}

/// What the page shows beside the profiles: the projects of this computer
/// by their roots and names, and how many pages each profile has open.
pub struct Facts<'a> {
    pub profiles: &'a Profiles,
    pub computer: &'a str,
    pub projects: &'a [(String, String)],
    pub pages: &'a [(String, usize)],
    /// The browser can import: macOS's.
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
}

/// Where everything is.
struct Layout {
    sheet: Rect,
    title: Rect,
    list: Rect,
    body: Rect,
    spots: Vec<(Spot, Rect)>,
    /// Lines of words, in their tone: 0 plain, 1 quiet, 2 failed, 3 a
    /// caption.
    words: Vec<(Rect, String, u8)>,
    field: Option<(Spot, Rect)>,
    rows: Rect,
    sites: Rect,
    most: i32,
    scale: f64,
    /// What is seen of a profile's detail, and how far it scrolls.
    detail: Rect,
    detail_most: i32,
}

impl Layout {
    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        self.spots.iter().rev().find(|(spot, r)| {
            let clipped = match spot {
                Spot::Row(_) => self.rows.contains(x, y),
                Spot::Site(_) => self.sites.contains(x, y),
                Spot::Name | Spot::Colour(_) | Spot::NewPages | Spot::Projects | Spot::Import | Spot::Clear | Spot::Delete | Spot::NewPrivate => self.detail.contains(x, y),
                _ => true,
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

impl BrowserPage {
    pub fn new(profiles: &Profiles, chosen: Option<&str>) -> Self {
        let chosen = chosen.filter(|id| profiles.known(id)).unwrap_or(DEFAULT).to_owned();
        let mut page = BrowserPage { inside: None, chosen: String::new(), name: TextField::default(), focus: None, hover: None, held: None, import: None, refused: None, saved: None, list_top: 0, detail_top: 0 };
        page.choose(profiles, &chosen);
        page
    }

    /// Chooses a profile in the list: its name in the field.
    pub fn choose(&mut self, profiles: &Profiles, id: &str) {
        if !profiles.known(id) {
            return;
        }
        self.chosen = id.to_owned();
        self.name = TextField::new(profiles.name(id), false);
        (self.refused, self.saved) = (None, None);
        self.detail_top = 0;
        if self.focus == Some(Spot::Name) {
            self.focus = None;
        }
    }

    /// The import, into the profile chosen, from its first step.
    pub fn start_import(&mut self) -> Outcome {
        if self.chosen == PRIVATE {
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

    /// Keeps the name typed, if it changed: whether it did.
    fn keep_name(&mut self, profiles: &mut Profiles) -> bool {
        if matches!(self.chosen.as_str(), DEFAULT | PRIVATE) || profiles.find(&self.chosen).is_none() {
            return false;
        }
        let typed = self.name.value.clone();
        if typed.trim() == profiles.name(&self.chosen) {
            self.refused = None;
            return false;
        }
        match profiles.rename(&self.chosen, &typed) {
            Ok(()) => {
                self.name = TextField::new(profiles.name(&self.chosen), false);
                (self.refused, self.saved) = (None, Some(Instant::now()));
                true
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
        // In Settings, its place there: the crumb's row its head, with
        // Settings' Esc, and of an import its title after the crumb.
        let sheet = self.inside.map_or(Rect { x, y, width, height }, |place| place.area);
        let mut spots = Vec::new();
        let mut words = Vec::new();
        let head = Rect { height: self.inside.map_or(px(HEAD), |place| place.head), ..sheet };
        let title = match self.inside {
            Some(place) => Rect { x: place.from + px(18.), y: head.y, width: (place.to - place.from - px(30.)).max(0), height: head.height },
            None => {
                // Its close, as Settings has it: Esc in a cap.
                let esc = super::look::close_wide(scale);
                let close = Rect { x: sheet.x + sheet.width - px(14.) - esc, y: head.y + (head.height - px(24.)) / 2, width: esc, height: px(24.) };
                spots.push((Spot::Close, close));
                Rect { x: sheet.x + px(24.), y: head.y, width: close.x - sheet.x - px(36.), height: head.height }
            }
        };
        let body = Rect { x: sheet.x, y: head.y + head.height, width: sheet.width, height: sheet.height - head.height };
        // A narrow sheet gives the list less room, never none.
        let list_w = if sheet.width < px(640.) { px(190.) } else { px(LIST) };
        let list = Rect { width: list_w, ..body };
        let foot = px(48.);
        let rows = Rect { x: list.x + px(10.), y: list.y + px(10.), width: list.width - px(20.), height: (list.height - px(20.) - foot).max(0) };
        let ids = facts.profiles.ids();
        for (at, id) in ids.iter().enumerate() {
            let r = Rect { y: rows.y + at as i32 * px(ROW + 2.) - self.list_top, height: px(ROW), ..rows };
            spots.push((Spot::Row(id.clone()), r));
        }
        let add = Rect { x: list.x + px(12.), y: list.y + list.height - foot + px(8.), width: list.width - px(24.), height: px(32.) };
        if facts.profiles.list.len() < MOST {
            spots.push((Spot::Add, add));
        } else {
            words.push((add, format!("At most {MOST} profiles"), 1));
        }
        let most = ((ids.len() as i32) * px(ROW + 2.) - rows.height).max(0);
        let detail = Rect { x: list.x + list.width + px(28.), y: body.y + px(22.), width: (body.x + body.width - list.x - list.width - px(56.)).max(0), height: body.height - px(22.) };
        let mut layout = Layout { sheet, title, list, body, spots, words, field: None, rows, sites: Rect::default(), most, scale, detail: Rect { x: detail.x - px(6.), y: body.y + 1, width: sheet.x + sheet.width - detail.x, height: body.height - 2 }, detail_most: 0 };
        match &self.import {
            Some(import) => self.lay_out_import(import, facts, detail, scale, &mut layout),
            None => self.lay_out_profile(facts, detail, scale, &mut layout),
        }
        layout
    }

    fn lay_out_profile(&self, facts: &Facts, detail: Rect, scale: f64, layout: &mut Layout) {
        let px = |n: f64| (n * scale).round() as i32;
        let profiles = facts.profiles;
        let id = self.chosen.as_str();
        let own = profiles.find(id).is_some();
        let mut y = detail.y + px(56.) - self.detail_top;
        let x = detail.x;
        let control_x = x + px(LABEL).min(detail.width / 3);
        let room = (detail.x + detail.width - control_x).max(0);
        // A note under a control, wrapped to its room, never cut short.
        let note = |layout: &mut Layout, y: &mut i32, text: String, tone: u8, after: f64| {
            for line in wrap(&text, room, scale) {
                layout.words.push((Rect { x: control_x, y: *y, width: room, height: px(18.) }, line, tone));
                *y += px(19.);
            }
            *y += px(after);
        };
        // A part's title, as Settings writes its groups' ("Theme",
        // "Text"): nothing is in capitals but a key cap.
        let caption = |layout: &mut Layout, y: &mut i32, text: &str| {
            layout.words.push((Rect { x, y: *y, width: detail.width, height: px(20.) }, text.to_owned(), 3));
            *y += px(28.);
        };
        let label = |layout: &mut Layout, y: i32, text: &str| layout.words.push((Rect { x, y, width: control_x - x - px(8.), height: px(CONTROL) }, text.into(), 0));
        let button = |text: &str| wide(Style::Tab, text, scale) + px(24.);
        caption(layout, &mut y, "Profile");
        label(layout, y, "Name");
        if own {
            let field = Rect { x: control_x, y, width: px(260.).min(room), height: px(CONTROL) };
            layout.spots.push((Spot::Name, field));
            layout.field = Some((Spot::Name, field));
            y += px(CONTROL + 4.);
            match &self.refused {
                Some(why) => note(layout, &mut y, why.clone(), 2, 7.),
                None => note(layout, &mut y, format!("At most {LONGEST} characters. Leaving the field keeps it."), 1, 7.),
            }
            label(layout, y, "Colour");
            // Eight of them in a row, closer where the room is narrow.
            let side = px(22.);
            let gap = ((room - 8 * side) / 7).clamp(px(3.), px(8.));
            for at in 0..COLOURS.len() {
                layout.spots.push((Spot::Colour(at), Rect { x: control_x + px(3.) + at as i32 * (side + gap), y: y + (px(CONTROL) - side) / 2, width: side, height: side }));
            }
            y += px(CONTROL + 4.);
            note(layout, &mut y, "Marks its pages' tabs, beside their globe.".into(), 1, 11.);
        } else {
            layout.words.push((Rect { x: control_x, y, width: room, height: px(CONTROL) }, profiles.name(id), 0));
            y += px(CONTROL + 4.);
            let said = if id == PRIVATE { "Built in. Its pages keep nothing: their cookies, storage and cache go as the last of them closes." } else { "Built in. Pages opened before there were profiles are in it." };
            note(layout, &mut y, said.into(), 1, 11.);
            if id == PRIVATE {
                caption(layout, &mut y, "Pages");
                label(layout, y, "Open");
                layout.spots.push((Spot::NewPrivate, Rect { x: control_x, y, width: button("New Private Page"), height: px(CONTROL) }));
                y += px(CONTROL + 4.);
                let open = facts.pages(id);
                // Its key as it is now: ⌃⌘N since ⇧⌘N is New Temp Project's.
                let key = crate::app::shortcuts::label(crate::app::menus::Command::PrivateBrowser);
                let lead = if key.is_empty() { String::new() } else { format!("Or {key}, wherever you are. ") };
                let said = match open {
                    0 => format!("{lead}No private page is open now."),
                    1 => format!("{lead}1 private page is open now."),
                    n => format!("{lead}{n} private pages are open now; they share their sign-ins until the last closes."),
                };
                note(layout, &mut y, said, 1, 11.);
            }
        }
        if id != PRIVATE {
            caption(layout, &mut y, "Pages");
            label(layout, y, "New pages");
            layout.spots.push((Spot::NewPages, Rect { x: control_x, y: y + px(4.), width: px(34.), height: px(20.) }));
            layout.words.push((Rect { x: control_x + px(44.), y, width: room - px(44.), height: px(CONTROL) }, "Open new pages in this profile".into(), 0));
            y += px(CONTROL + 4.);
            note(layout, &mut y, "Unless their project names another profile.".into(), 1, 11.);
            label(layout, y, "Projects");
            let names = facts.project_names(id);
            let says = if names.is_empty() { "None".to_owned() } else { names.join(", ") };
            let choose = button("Choose…");
            let r = Rect { x: control_x, y, width: choose, height: px(CONTROL) };
            layout.spots.push((Spot::Projects, r));
            layout.words.push((Rect { x: r.x + r.width + px(12.), y, width: (room - choose - px(12.)).max(0), height: px(CONTROL) }, says, 0));
            y += px(CONTROL + 4.);
            note(layout, &mut y, "Their pages open in it, an agent's too.".into(), 1, 11.);
            if facts.imports {
                caption(layout, &mut y, "Cookies");
                label(layout, y, "Sign-ins");
                layout.spots.push((Spot::Import, Rect { x: control_x, y, width: button("Import Cookies…"), height: px(CONTROL) }));
                y += px(CONTROL + 4.);
                note(layout, &mut y, "From Chrome, Safari or Firefox, for the sites you choose.".into(), 1, 11.);
            }
            caption(layout, &mut y, "Data");
            let clear = Rect { x: control_x, y, width: button("Clear Data…"), height: px(CONTROL) };
            label(layout, y, "Cookies, cache");
            layout.spots.push((Spot::Clear, clear));
            if own {
                layout.spots.push((Spot::Delete, Rect { x: clear.x + clear.width + px(10.), y, width: button("Delete Profile…"), height: px(CONTROL) }));
            }
            y += px(CONTROL + 4.);
            let open = facts.pages(id);
            let said = match open {
                0 => "No page is open in it now.".to_owned(),
                1 => "1 page is open in it now.".to_owned(),
                n => format!("{n} pages are open in it now."),
            };
            note(layout, &mut y, said, 1, 0.);
        }
        // The foot line, where the profile leaves room for it; else what
        // is below scrolls into the room.
        let foot = layout.body.y + layout.body.height - px(FOOT) + px(18.);
        let bottom = layout.body.y + layout.body.height;
        if y + self.detail_top + px(12.) <= foot {
            layout.words.push((Rect { x: detail.x, y: foot, width: detail.width, height: px(18.) }, "Kept on this Mac. Pages of two profiles share no cookie, storage or cache.".into(), 1));
        } else {
            layout.detail_most = (y + self.detail_top + px(20.) - bottom).max(0);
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
                para(layout, &mut y, format!("Moonship copies the cookies of the sites you tick, from a browser of yours into {into}, so that their pages open signed in. Nothing is read before you choose, and nothing leaves this Mac."), 0);
                if import.sources.is_empty() {
                    para(layout, &mut y, "None of the browsers Moonship reads keeps cookies on this Mac. It looks for Chrome, Arc, Brave, Microsoft Edge, Chromium, Vivaldi, Opera, Helium, Safari, Firefox and Zen.".into(), 1);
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
        layout.spots.iter().map(|(spot, _)| spot.clone()).filter(|spot| !matches!(spot, Spot::Row(_) | Spot::Site(_) | Spot::Close)).collect()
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
                    self.detail_top = (self.detail_top - by.round() as i32).clamp(0, layout.detail_most);
                } else if layout.sites.contains(scroll.x, scroll.y)
                    && let Some(import) = &mut self.import
                {
                    import.top = (import.top - by.round() as i32).clamp(0, layout.most);
                } else if layout.rows.contains(scroll.x, scroll.y) {
                    let most = layout.most_rows(facts, scale);
                    self.list_top = (self.list_top - by.round() as i32).clamp(0, most);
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
                        self.hover = spot;
                        Outcome::Stay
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
                        if spot == Some(Spot::Projects) {
                            self.held = None;
                            return layout.rect(&Spot::Projects).map_or(Outcome::Stay, Outcome::ProjectsMenu);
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
                    self.name = TextField::new(profiles.name(&self.chosen), false);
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
                    let of_detail = matches!(self.focus, Some(Spot::Name | Spot::Colour(_) | Spot::NewPages | Spot::Projects | Spot::Import | Spot::Clear | Spot::Delete | Spot::NewPrivate));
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
                let ids = profiles.ids();
                let at = ids.iter().position(|id| *id == self.chosen).unwrap_or(0);
                let next = if key.code == 0x7e { at.saturating_sub(1) } else { (at + 1).min(ids.len().saturating_sub(1)) };
                if let Some(id) = ids.get(next) {
                    self.choose(profiles, &id.clone());
                }
                Outcome::Stay
            }
            0x24 | 0x4c | 0x31 if !key.repeat => match self.focus.clone() {
                Some(Spot::Projects) => layout.rect(&Spot::Projects).map_or(Outcome::Stay, Outcome::ProjectsMenu),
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
            Spot::Close => Outcome::Close,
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
                        self.name.select_all();
                        self.focus = Some(Spot::Name);
                        let pitch = ((ROW + 2.) * layout.scale).round() as i32;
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
                profiles.set_colour(&self.chosen, at);
                Outcome::Changed
            }
            Spot::NewPages => {
                profiles.new_pages = if profiles.new_pages == self.chosen { DEFAULT.into() } else { self.chosen.clone() };
                Outcome::Changed
            }
            Spot::Projects => layout.rect(&Spot::Projects).map_or(Outcome::Stay, Outcome::ProjectsMenu),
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
        let title = match &self.import {
            Some(import) => format!("Import Cookies into {}", profiles.name(&import.profile)),
            None if self.inside.is_some() => String::new(),
            None => "Browser Profiles".into(),
        };
        let style = if self.inside.is_some() { Style::Quiet } else { Style::Dialog };
        p.text(layout.title, &title, style, Align::Start, if self.inside.is_some() { c.secondary } else { c.label });
        let hair = p.px(1.).max(1);
        p.fill(Rect { x: layout.sheet.x, y: layout.body.y, width: layout.sheet.width, height: hair }, 0., theme.edge());
        p.fill(Rect { x: layout.list.x + layout.list.width, y: layout.body.y, width: hair, height: layout.body.height }, 0., theme.edge());
        let mut caret = None;
        // The list.
        let edge = p.px(2.);
        p.marks.push(Mark::Clip(Some(Rect { y: layout.rows.y - edge, height: layout.rows.height + 2 * edge, ..layout.rows })));
        for (spot, r) in &layout.spots {
            let Spot::Row(id) = spot else { continue };
            let chosen = *id == self.chosen;
            if chosen || lit(spot) {
                p.fill(*r, scale::HIGHLIGHT, theme.over());
            }
            let tile = Rect { x: r.x + p.px(9.), y: r.y + (r.height - p.px(30.)) / 2, width: p.px(30.), height: p.px(30.) };
            draw_tile(&mut p, tile, profiles, id, theme);
            let x = tile.x + tile.width + p.px(11.);
            let text = Rect { x, width: (r.x + r.width - p.px(8.) - x).max(0), ..*r };
            let name = if chosen && self.focus == Some(Spot::Name) { visible(self.name.value.trim()) } else { profiles.name(id) };
            p.text(Rect { y: r.y + p.px(6.), height: p.px(18.), ..text }, &name, Style::Quiet, Align::Start, c.label);
            let under = if *id == profiles.new_pages {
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
        if let Some(r) = layout.rect(&Spot::Add) {
            if lit(&Spot::Add) || focused(&Spot::Add) {
                p.fill(r, scale::HIGHLIGHT, theme.over());
            }
            p.sized(Rect { x: r.x + p.px(4.), width: p.px(16.), ..r }, Icon::Plus, 14., c.secondary);
            p.text(Rect { x: r.x + p.px(28.), width: r.width - p.px(28.), ..r }, "New Profile", Style::Entry, Align::Start, c.label);
        }
        // A profile's detail that scrolls is drawn inside what is seen of it.
        let clip_detail = self.import.is_none() && layout.detail_most > 0;
        let clip = |p: &mut Paint<'_, '_>, on: bool| {
            if clip_detail {
                p.marks.push(Mark::Clip(on.then_some(layout.detail)));
            }
        };
        // The head of the right side.
        if self.import.is_none() {
            clip(&mut p, true);
            let detail_x = layout.list.x + layout.list.width + p.px(28.);
            let head = Rect { x: detail_x, y: layout.body.y + p.px(22.) - self.detail_top, width: layout.sheet.x + layout.sheet.width - detail_x - p.px(28.), height: p.px(40.) };
            let tile = Rect { width: p.px(40.), ..head };
            draw_tile(&mut p, tile, profiles, &self.chosen, theme);
            let name = profiles.name(&self.chosen);
            let x = tile.x + tile.width + p.px(14.);
            p.text(Rect { x, width: head.width - p.px(54.), ..head }, &name, Style::Headline, Align::Start, c.label);
            clip(&mut p, false);
        }
        for (r, text, tone) in &layout.words {
            let (style, ink) = match tone {
                1 => (Style::Message, c.tertiary),
                2 => (Style::Message, theme.status_label("error")),
                3 => (Style::Headline, c.label),
                _ => (Style::Entry, c.label),
            };
            let of_detail = r.x >= layout.detail.x;
            clip(&mut p, of_detail);
            p.text(*r, text, style, Align::Start, ink);
            clip(&mut p, false);
        }
        // The controls; the sites' rows inside their list alone.
        for (spot, r) in &layout.spots {
            let r = *r;
            let of_detail = matches!(spot, Spot::Name | Spot::Colour(_) | Spot::NewPages | Spot::Projects | Spot::Import | Spot::Clear | Spot::Delete | Spot::NewPrivate);
            clip(&mut p, of_detail);
            // A field scrolled out of sight shows no caret.
            let seen = !clip_detail || !of_detail || (r.y >= layout.detail.y && r.y + r.height <= layout.detail.y + layout.detail.height);
            match spot {
                Spot::Row(_) | Spot::Add => {}
                Spot::Close => super::look::close(&mut p, r, lit(spot), theme),
                Spot::Name | Spot::Search => {
                    super::look::field(&mut p, r, super::look::State::REST.focused(focused(spot)), theme);
                    let (field, placeholder) = match spot {
                        Spot::Name => (&self.name, "A name"),
                        _ => match &self.import {
                            Some(import) => (&import.search, "Search sites"),
                            None => continue,
                        },
                    };
                    if let Some(at) = field.paint_in(Style::Entry, &mut p, theme, text_rect(r, scale), focused(spot), placeholder)
                        && seen
                    {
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
                    let chosen = profiles.find(&self.chosen).is_some_and(|profile| profile.colour == *at);
                    if chosen || focused(spot) {
                        let ring = p.px(3.);
                        p.fill(Rect { x: r.x - ring, y: r.y - ring, width: r.width + 2 * ring, height: r.height + 2 * ring }, 14., tint(if focused(spot) { theme.accent() } else { c.label }, 0xd0));
                        p.fill(Rect { x: r.x - ring / 2, y: r.y - ring / 2, width: r.width + ring, height: r.height + ring }, 13., tint(c.card, 0xff));
                    }
                    p.fill(r, 11., tint(colour, if lit(spot) { 0xe0 } else { 0xff }));
                }
                Spot::NewPages => {
                    let on = profiles.new_pages == self.chosen;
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
                        Spot::Projects => ("Choose…".to_owned(), Look::Plain),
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
        for (spot, r) in &layout.spots {
            let focus = if self.focus.as_ref() == Some(spot) { " focus" } else { "" };
            let _ = writeln!(out, "browser-button {} {r}{focus}", spot.word());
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

impl Layout {
    /// How far the list of profiles scrolls.
    fn most_rows(&self, facts: &Facts, scale: f64) -> i32 {
        ((facts.profiles.ids().len() as f64 * (ROW + 2.) * scale).round() as i32 - self.rows.height).max(0)
    }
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
    // The window's buttons: the one the page is for in the label's ink,
    // what destroys in red.
    let (kind, off) = match look {
        Look::Accent => (Kind::Primary, false),
        Look::Off => (Kind::Plain, true),
        Look::Danger => (Kind::Danger, false),
        Look::Plain => (Kind::Plain, false),
    };
    super::look::button(p, r, text, None, kind, State { hover: over, pressed: false, off, focus: focused }, theme);
}

/// A profile's tile: its colour and first letter, the globe of Default,
/// the glasses of Private.
fn draw_tile(p: &mut Paint<'_, '_>, tile: Rect, profiles: &Profiles, id: &str, theme: &Theme) {
    let c = &theme.chrome;
    let radius = f64::from(tile.width) / p.scale * 0.27;
    match profiles.colour(id) {
        Some(colour) => {
            p.fill(tile, radius, tint(colour, 0xff));
            let letter: String = profiles.name(id).chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            let style = if tile.width > p.px(34.) { Style::Dialog } else { Style::Heading };
            p.text(tile, &letter, style, Align::Center, [0xff; 3]);
        }
        None => {
            p.fill(tile, radius, c.tile);
            let icon = if id == PRIVATE { Icon::Private } else { Icon::Browser };
            p.sized(tile, icon, if tile.width > p.px(34.) { 20. } else { 16. }, c.secondary);
        }
    }
}
