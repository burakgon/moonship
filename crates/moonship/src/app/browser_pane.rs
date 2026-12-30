//! The pages of the browser live in the App alone. Each is a tab of the
//! strip like a Terminal, or stands beside a Terminal as a Pane of its
//! Split. A page stays until it is closed: the Terminal that opened it can
//! go first. It belongs to the workspace it was opened in.
//!
//! Each list has the pages of its computer's browser (ADR-0073), also those
//! that another window shows: they are quiet tabs here, and come over with a
//! press.
use super::browser_profiles::{DEFAULT, PRIVATE, computer_of, there};
use super::look::Floats;
use super::shown::{Row, There};
use super::sidebar::Rect;
use crate::layout::Side;
use desktop::window::View;
use std::fmt::Write;

/// Where a page is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dock {
    /// Beside this Terminal, at most one page each.
    Beside(u32),
    /// A tab of its own.
    Tab(Place),
}

/// Where a page's tab is among the tabs: right after the tab that holds a
/// Terminal or a page, first, or last. One that went comes last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    After(u32),
    First,
    Last,
}

#[derive(Debug)]
struct Page {
    /// The number agents know it by, given by the browser.
    number: u32,
    /// Its row key: never a Terminal's number.
    key: u32,
    /// The Terminal it was opened from, and its workspace once known.
    opener: u32,
    workspace: Option<String>,
    dock: Dock,
    /// The side of the Terminal it stands on, as it was put there: none
    /// is the right in a wide part and below in a narrow one.
    side: Option<Side>,
    share: f64,
    title: String,
    /// The port of the development server it is of, which its title ends
    /// with.
    port: Option<u16>,
    /// The Terminals of agents working with it now.
    agents: Vec<u32>,
    recording: bool,
    /// When it was last in front.
    used: u64,
    state: PageState,
    address: String,
    /// Another window shows it: where, and what that told of it. Its number is
    /// none of this App's browser then.
    there: Option<There>,
}

/// The number of a page that another window shows, by the one its Core has for
/// it: none that the browser here gives.
pub const fn elsewhere(number: u32) -> u32 {
    number | 1 << 31
}

/// The number that the Core has for a page, by that of one that another window
/// shows: none for a page that is here.
pub const fn number_there(number: u32) -> Option<u32> {
    if number >> 31 == 1 { Some(number & !(1 << 31)) } else { None }
}

/// What the browser tells of a page beside its title: its profile, its
/// sound, its errors since it last loaded and the elements pointed at in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageState {
    pub profile: String,
    pub muted: bool,
    pub sound: bool,
    pub errors: usize,
    pub elements: usize,
    /// Elements pressed but left out: too large, or not read.
    pub dropped: usize,
    /// Elements are being pointed at in it now.
    pub pointing: bool,
    /// Something was typed in it since it loaded.
    pub typed: bool,
}

impl PageState {
    /// As `state N` answers: `{"profile","muted","sound","errors",
    /// "elements","dropped","pointing","typed"}`; what it leaves out stays as
    /// it was.
    pub fn read(&mut self, words: &str) -> bool {
        let Some(value) = crate::json::parse(words) else { return false };
        let before = self.clone();
        let flag = |name: &str| value.get(name).map(|v| &words[v.start..v.end] == "true");
        let count = |name: &str| value.get(name).and_then(|v| words[v.start..v.end].parse::<usize>().ok());
        if let Some(profile) = value.get("profile").and_then(crate::json::Value::as_str) {
            self.profile = match profile.strip_prefix('@') {
                Some(computer) => format!("@{}", clean(computer)),
                None => profile.chars().filter(|c| c.is_ascii_alphanumeric()).take(32).collect(),
            };
        }
        self.muted = flag("muted").unwrap_or(self.muted);
        self.sound = flag("sound").unwrap_or(self.sound);
        self.errors = count("errors").unwrap_or(self.errors);
        self.elements = count("elements").unwrap_or(self.elements);
        self.dropped = count("dropped").unwrap_or(self.dropped);
        self.pointing = flag("pointing").unwrap_or(self.pointing);
        self.typed = flag("typed").unwrap_or(self.typed);
        *self != before
    }
}

impl PageState {
    /// The other computer whose browser the page is in.
    pub fn computer(&self) -> Option<&str> {
        computer_of(&self.profile)
    }
}

impl Page {
    /// Where the tab right after its own goes as it leaves.
    fn leaves(&self) -> Dock {
        match self.dock {
            Dock::Tab(place) => Dock::Tab(place),
            Dock::Beside(terminal) => Dock::Tab(Place::After(terminal)),
        }
    }

    fn was(&self) -> Was {
        Was { number: self.number, dock: self.dock, side: self.side, share: self.share, opener: self.opener, workspace: self.workspace.clone() }
    }
}

/// Where a page was as it closed: it comes back there when it opens again.
#[derive(Debug, Clone, PartialEq)]
pub struct Was {
    pub number: u32,
    pub dock: Dock,
    side: Option<Side>,
    share: f64,
    pub opener: u32,
    pub workspace: Option<String>,
}

/// A page closed here that can still come back: it goes on, and no tab
/// shows it.
struct Hidden {
    page: Page,
    /// Its place among the pages, and the tabs that came right after its own.
    at: usize,
    after: Vec<u32>,
    /// Where it opens again once it is gone.
    was: Was,
}

/// As many closed pages as the browser itself remembers.
const CLOSED: usize = 10;

#[derive(Default)]
pub struct Browsers {
    pages: Vec<Page>,
    hidden: Vec<Hidden>,
    /// The page the person closed, until the browser tells that it is gone.
    pub closing: Option<u32>,
    /// Where the pages closed lately were, the last one last.
    closed: Vec<Was>,
    /// The page in front, which keys go to.
    pub active: Option<u32>,
    clock: u64,
    pub slots: Vec<Slot>,
    /// Something lies over them: none is drawn.
    pub covered: bool,
    sent: Vec<Slot>,
    /// What the browser was told last that the window draws over them.
    over: String,
    scale: f64,
    dragging: bool,
    /// Something of them is other than the Core of their computer was told.
    news: bool,
    /// What it told last of those that other windows show.
    theirs: Vec<There>,
    /// The profiles pages are in, by their ids: a name each, and the
    /// colour of their marks.
    pub profiles: Vec<(String, String, Option<[u8; 3]>)>,
}

/// Pages as they go to another window with their workspace: those in sight,
/// those closed that can still come back, and where the last ones closed
/// were.
#[derive(Default)]
pub struct Part {
    pages: Vec<Page>,
    hidden: Vec<Hidden>,
    closed: Vec<Was>,
    closing: Option<u32>,
}

impl Part {
    /// The browser's numbers of them all.
    pub fn numbers(&self) -> Vec<u32> {
        let hidden = self.hidden.iter().map(|hidden| hidden.page.number);
        self.pages.iter().map(|page| page.number).chain(hidden).chain(self.closed.iter().map(|was| was.number)).collect()
    }

    /// One of them closed.
    pub fn gone(&mut self, number: u32) {
        self.pages.retain(|page| page.number != number);
        self.hidden.retain(|hidden| hidden.page.number != number);
    }

    /// The Terminals they stood beside are gone.
    pub fn stand_alone(&mut self) {
        for page in &mut self.pages {
            if matches!(page.dock, Dock::Beside(_)) {
                page.dock = Dock::Tab(Place::Last);
            }
        }
    }
}

/// Where a page is shown: all of its part, the line over it if it stands
/// beside a Terminal, and the divider between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub page: u32,
    pub key: u32,
    pub side: Side,
    pub frame: Rect,
    pub line: i32,
    pub divider: Rect,
    /// There is no room for both: it covers the Terminal it stands beside.
    pub zoom: bool,
    /// The card's corners it is in, which it rounds as the card does: one
    /// for the bottom left, two for the bottom right.
    pub corners: u8,
    parent: Rect,
    /// The line under its own that says elements are pointed at in it,
    /// while they are: how high it is.
    pub notice: i32,
}

impl Slot {
    /// What the browser draws in: the page under its line, and under the
    /// line that says elements are pointed at.
    pub fn page_rect(self) -> Rect {
        let top = self.line + self.notice;
        Rect { y: self.frame.y + top, height: (self.frame.height - top).max(0), ..self.frame }
    }

    /// Whether something at `r` would lie over the page.
    fn met_by(self, r: Rect) -> bool {
        let page = self.page_rect();
        r.x < page.x + page.width && page.x < r.x + r.width && r.y < page.y + page.height && page.y < r.y + r.height
    }

    /// The same page from under a card on.
    fn under(self, card: Rect, scale: f64) -> Self {
        let from = card.y + card.height + (12. * scale).round() as i32;
        Self { notice: from - self.frame.y - self.line, ..self }
    }

    /// The line that says elements are pointed at in the page, while they
    /// are: under the strip, or under the page's own line.
    pub fn notice_line(self) -> Option<Rect> {
        (self.notice > 0).then_some(Rect { y: self.frame.y + self.line, height: self.notice, ..self.frame })
    }

    /// The line over it, where it stands beside a Terminal.
    pub fn header(self) -> Option<Rect> {
        (self.line > 0).then_some(Rect { height: self.line, ..self.frame })
    }

    pub fn across(self) -> bool {
        matches!(self.side, Side::Right | Side::Left)
    }

    fn share(self, x: f64, y: f64) -> f64 {
        let (offset, total, gap) = if self.across() {
            (x - f64::from(self.parent.x), self.parent.width, self.divider.width)
        } else {
            (y - f64::from(self.parent.y), self.parent.height, self.divider.height)
        };
        let first = (offset - f64::from(gap) / 2.0) / f64::from((total - gap).max(1));
        if matches!(self.side, Side::Right | Side::Down) { 1.0 - first } else { first }
    }

    /// Whether a pixel is where its divider is taken hold of. The page is a
    /// view over the window that keeps its own pointer, so this reaches into
    /// the Terminal beside it, not into the page.
    pub fn grabbed(self, x: f64, y: f64, scale: f64) -> bool {
        if self.zoom || self.line == 0 {
            return false;
        }
        let (d, reach) = (self.divider, (5. * scale).round() as i32);
        match self.side {
            Side::Right => Rect { x: d.x - reach, width: d.width + reach, ..d },
            Side::Left => Rect { width: d.width + reach, ..d },
            Side::Down => Rect { y: d.y - reach, height: d.height + reach, ..d },
            Side::Up => Rect { height: d.height + reach, ..d },
        }
        .contains(x, y)
    }
}

fn clean(title: &str) -> String {
    let title: String = title
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .take(100)
        .collect();
    if title.is_empty() { "New Page".into() } else { title }
}

impl Browsers {
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    fn get(&self, number: u32) -> Option<&Page> {
        self.pages.iter().find(|p| p.number == number)
    }

    fn get_mut(&mut self, number: u32) -> Option<&mut Page> {
        self.pages.iter_mut().find(|p| p.number == number)
    }

    fn by_key(&self, key: u32) -> Option<&Page> {
        self.pages.iter().find(|p| p.key == key)
    }

    /// The Core counts Terminals up from one. Row keys count down from the
    /// top, skipping any number in use, and never reach the Core.
    fn free_key(&self, used: impl Fn(u32) -> bool) -> u32 {
        let hidden = |key| self.hidden.iter().any(|hidden| hidden.page.key == key);
        (1..=u32::MAX).rev().find(|&k| !used(k) && self.by_key(k).is_none() && !hidden(k)).unwrap()
    }

    /// A page the browser opened, from Terminal `opener`, and where it goes:
    /// its row key. A page that is known already stays where it is.
    pub fn open(&mut self, number: u32, opener: u32, workspace: Option<String>, dock: Dock, used: impl Fn(u32) -> bool) -> u32 {
        if let Some(key) = self.key(number) {
            return key;
        }
        let key = self.free_key(used);
        self.pages.push(Page {
            number,
            key,
            opener,
            workspace,
            dock: Dock::Tab(Place::Last),
            side: None,
            share: 0.5,
            title: "New Page".into(),
            port: None,
            agents: Vec::new(),
            recording: false,
            used: 0,
            state: PageState::default(),
            address: String::new(),
            there: None,
        });
        self.news = true;
        self.dock(number, dock);
        key
    }

    /// What there is of the pages this window shows, for the Cores of their
    /// computers, where something of it is new since this was asked last. The
    /// list is `computer`'s: to any other, as after a person took a page into
    /// a profile of their own, its Terminals and workspaces are none.
    pub fn news(&mut self, computer: &str) -> Option<Vec<Row>> {
        std::mem::take(&mut self.news).then(|| {
            // Of one just opened it is not known yet whose browser it is in.
            let own = self.pages.iter().chain(self.hidden.iter().map(|hidden| &hidden.page)).filter(|page| page.there.is_none() && !page.state.profile.is_empty());
            let port = |page: &Page| page.port.map(|port| format!(" · {port}")).unwrap_or_default();
            own.map(|page| {
                let (of, profile) = there(&page.state.profile);
                let of = of.unwrap_or("local");
                let known = of == computer;
                Row {
                    number: page.number,
                    title: page.title.strip_suffix(&port(page)).unwrap_or(&page.title).to_owned(),
                    url: page.address.clone(),
                    terminal: if known { page.opener } else { 0 },
                    workspace: page.workspace.clone().filter(|_| known).unwrap_or_default(),
                    private: profile == PRIVATE,
                    typed: page.state.typed,
                    computer: of.to_owned(),
                    profile: profile.to_owned(),
                }
            }).collect()
        })
    }

    /// The pages of this list's computer that other windows show, all of them:
    /// each is a tab right after the ones of the Terminal it was opened from.
    /// Whether anything here is other than before.
    pub fn set_there(&mut self, theirs: &[There], used: impl Fn(u32) -> bool) -> bool {
        if self.theirs == theirs {
            return false;
        }
        self.theirs = theirs.to_vec();
        let gone: Vec<u32> = self.pages.iter().filter(|page| page.there.is_some() && theirs.iter().all(|one| elsewhere(one.number) != page.number)).map(|page| page.number).collect();
        for number in gone {
            self.take(number, None);
        }
        for one in theirs {
            let number = elsewhere(one.number);
            // One closed here a moment ago is still there until that goes.
            if self.hides(number) {
                continue;
            }
            if self.key(number).is_none() {
                let place = if used(one.terminal) { Place::After(one.terminal) } else { Place::Last };
                self.open(number, one.terminal, Some(one.workspace.clone()).filter(|id| !id.is_empty()), Dock::Tab(place), &used);
            }
            if let Some(page) = self.get_mut(number) {
                page.title = clean(if one.title.is_empty() { &one.url } else { &one.title });
                page.address.clone_from(&one.url);
                page.there = Some(one.clone());
            }
        }
        true
    }

    /// The other window that shows a page of this list, and what it told of
    /// it: none where this App shows it.
    pub fn there(&self, key: u32) -> Option<&There> {
        self.by_key(key)?.there.as_ref()
    }

    pub fn set_address(&mut self, number: u32, address: &str) {
        if let Some(page) = self.get_mut(number)
            && page.address != address
        {
            page.address = address.to_owned();
            self.news = true;
        }
    }

    /// The page of this App at `address`: its row key, and its number.
    pub fn at(&self, address: &str) -> Option<(u32, u32)> {
        self.pages.iter().find(|page| page.there.is_none() && page.address == address).map(|page| (page.key, page.number))
    }

    /// Takes a page that closed away: where it was. As a tab it opens again
    /// right after the one before it, `between`, where that is known.
    pub fn close(&mut self, number: u32, between: Option<Place>) -> Option<Was> {
        self.take(number, between).map(|taken| taken.was)
    }

    fn take(&mut self, number: u32, between: Option<Place>) -> Option<Hidden> {
        let at = self.pages.iter().position(|p| p.number == number)?;
        let page = self.pages.remove(at);
        if self.active == Some(number) {
            self.active = None;
        }
        // A tab that came right after it comes where it was.
        let mut after = Vec::new();
        for other in &mut self.pages {
            if other.dock == Dock::Tab(Place::After(page.key)) {
                other.dock = page.leaves();
                after.push(other.number);
            }
        }
        let mut was = page.was();
        if let (Dock::Tab(_), Some(between)) = (was.dock, between) {
            was.dock = Dock::Tab(between);
        }
        Some(Hidden { page, at, after, was })
    }

    /// Takes a page out of sight that can still come back.
    pub fn hide(&mut self, number: u32, between: Option<Place>) {
        let hidden = self.take(number, between);
        self.hidden.extend(hidden);
    }

    /// Whether a page is closed here and can still come back, or the browser
    /// has not told yet that it is gone.
    pub fn hides(&self, number: u32) -> bool {
        self.hidden.iter().any(|hidden| hidden.page.number == number)
    }

    /// A page out of sight is gone, if it was one: it opens again where it
    /// was.
    pub fn gone(&mut self, number: u32) -> bool {
        let Some(at) = self.hidden.iter().position(|hidden| hidden.page.number == number) else { return false };
        let was = self.hidden.remove(at).was;
        self.remember(was);
        true
    }

    /// Puts a page back where it was, and the tabs right after its own that
    /// were not moved since: its row key. Beside a Terminal that went, or
    /// has another page by now, it is a tab.
    pub fn show_again(&mut self, number: u32, there: impl Fn(u32) -> bool) -> Option<u32> {
        let hidden = self.hidden.iter().position(|hidden| hidden.page.number == number)?;
        let Hidden { mut page, at, after, .. } = self.hidden.remove(hidden);
        let left = page.leaves();
        if there(page.key) {
            page.key = self.free_key(&there);
        }
        if let Dock::Beside(terminal) = page.dock {
            if !there(terminal) {
                page.dock = Dock::Tab(Place::Last);
            } else if self.beside(terminal).is_some() {
                page.dock = left;
            }
        }
        let key = page.key;
        self.pages.insert(at.min(self.pages.len()), page);
        for number in after {
            if let Some(page) = self.get_mut(number).filter(|page| page.dock == left) {
                page.dock = Dock::Tab(Place::After(key));
            }
        }
        Some(key)
    }

    /// Where a page stands now.
    pub fn stands(&self, key: u32) -> Option<Was> {
        self.by_key(key).map(Page::was)
    }

    /// Keeps where a page was that closed.
    pub fn remember(&mut self, was: Was) {
        if self.closed.len() >= CLOSED {
            self.closed.remove(0);
        }
        self.closed.push(was);
    }

    /// Where the page was that had this number and opens again.
    pub fn recall(&mut self, number: u32) -> Option<Was> {
        let at = self.closed.iter().position(|was| was.number == number)?;
        Some(self.closed.remove(at))
    }

    /// Gives a page that opened again the part of its Terminal's room it
    /// had, on the same side.
    pub fn share_as(&mut self, number: u32, was: &Was) {
        if let Some(page) = self.get_mut(number) {
            (page.side, page.share) = (was.side, was.share);
        }
    }

    /// Puts a page where it goes. Beside a Terminal another page stood at
    /// comes away to a tab right after it.
    pub fn dock(&mut self, number: u32, dock: Dock) {
        let Some(key) = self.key(number) else { return };
        // There is nothing here yet of one that another window shows.
        if matches!(dock, Dock::Beside(_)) && self.there(key).is_some() {
            return;
        }
        if let Dock::Beside(terminal) = dock {
            for other in self.pages.iter_mut().filter(|p| p.key != key && p.dock == dock) {
                other.dock = Dock::Tab(Place::After(terminal));
            }
        }
        // What came right after its tab stays where it is.
        if let Some(Dock::Tab(place)) = self.get(number).map(|p| p.dock) {
            for other in self.pages.iter_mut().filter(|p| p.dock == Dock::Tab(Place::After(key))) {
                other.dock = Dock::Tab(place);
            }
        }
        if let Some(page) = self.get_mut(number) {
            if page.dock != dock {
                page.share = 0.5;
            }
            page.dock = dock;
        }
    }

    pub fn set_side(&mut self, number: u32, side: Option<Side>) {
        if let Some(page) = self.get_mut(number) {
            page.side = side;
        }
    }

    pub fn key(&self, number: u32) -> Option<u32> {
        self.get(number).map(|p| p.key)
    }

    /// The page whose row key this is.
    pub fn page(&self, key: u32) -> Option<u32> {
        self.by_key(key).map(|p| p.number)
    }

    pub fn title(&self, key: u32) -> Option<&str> {
        self.by_key(key).map(|p| p.title.as_str())
    }

    /// The port a page's title ends with.
    pub fn port(&self, key: u32) -> Option<u16> {
        self.by_key(key)?.port
    }

    /// A page's title: of a development server it says the port too, unless
    /// it does so itself, as one that goes by its address.
    pub fn set_title(&mut self, number: u32, title: &str, port: Option<u16>) {
        self.news = true;
        if let Some(page) = self.get_mut(number) {
            page.title = clean(title);
            page.port = port.filter(|port| !page.title.split(|c: char| !c.is_ascii_digit()).any(|said| said.parse() == Ok(*port)));
            if let Some(port) = page.port {
                page.title.push_str(&format!(" · {port}"));
            }
        }
    }

    /// Who works with a page now, and whether it is recorded: whether that
    /// changed.
    pub fn set_activity(&mut self, number: u32, agents: Vec<u32>, recording: bool) -> bool {
        let Some(page) = self.get_mut(number) else { return false };
        let changed = page.agents != agents || page.recording != recording;
        (page.agents, page.recording) = (agents, recording);
        changed
    }

    /// What the browser told of a page beside its title, by its number:
    /// whether that changed.
    pub fn set_state(&mut self, number: u32, words: &str) -> bool {
        let changed = self.get_mut(number).is_some_and(|page| page.state.read(words));
        self.news |= changed;
        changed
    }

    /// By its row key.
    pub fn state(&self, key: u32) -> Option<&PageState> {
        self.by_key(key).map(|p| &p.state)
    }

    /// Every page, and the profile it is in, by its id.
    pub fn in_profiles(&self) -> impl Iterator<Item = (u32, &str)> + '_ {
        self.pages.iter().filter(|page| page.there.is_none()).map(|page| (page.number, if page.state.profile.is_empty() { DEFAULT } else { page.state.profile.as_str() }))
    }

    pub fn profile_name(&self, id: &str) -> Option<&str> {
        self.profiles.iter().find(|(of, ..)| of == id).map(|(_, name, _)| name.as_str())
    }

    pub fn profile_colour(&self, id: &str) -> Option<[u8; 3]> {
        self.profiles.iter().find(|(of, ..)| of == id).and_then(|(.., colour)| *colour)
    }

    /// The page of `old` is now that of `new`, in the same place and with
    /// the same key: as it opens again in another profile.
    pub fn renumber(&mut self, old: u32, new: u32) {
        if self.get(new).is_some() {
            return;
        }
        if let Some(page) = self.get_mut(old) {
            page.number = new;
            page.state = PageState::default();
            page.there = None;
        }
        self.news = true;
        if self.active == Some(old) {
            self.active = Some(new);
        }
        for slot in self.slots.iter_mut().filter(|slot| slot.page == old) {
            slot.page = new;
        }
    }

    /// The Terminals of the agents that work with a page now.
    pub fn agents(&self, key: u32) -> &[u32] {
        self.by_key(key).map_or(&[], |p| p.agents.as_slice())
    }

    pub fn recording(&self, key: u32) -> bool {
        self.by_key(key).is_some_and(|p| p.recording)
    }

    pub fn opener(&self, key: u32) -> Option<u32> {
        self.by_key(key).map(|p| p.opener)
    }

    pub fn workspace(&self, key: u32) -> Option<&str> {
        self.by_key(key).and_then(|p| p.workspace.as_deref())
    }

    /// Learns the workspaces of pages opened before they were known, or
    /// under an id no longer listed, from the Terminal that opened each and
    /// that id: until the projects are read, rows with ids of their own
    /// stand in for them. The ids that turned out to be others, and which.
    pub fn settle(&mut self, listed: impl Fn(&str) -> bool, workspace: impl Fn(u32, Option<&str>) -> Option<String>) -> Vec<(String, String)> {
        let mut turned = Vec::new();
        for page in self.pages.iter_mut().filter(|p| !p.workspace.as_deref().is_some_and(&listed)) {
            if let Some(now) = workspace(page.opener, page.workspace.as_deref()) {
                self.news |= page.workspace.as_ref() != Some(&now);
                if let Some(was) = page.workspace.replace(now.clone()) {
                    turned.push((was, now));
                }
            }
        }
        turned
    }

    pub fn dock_of(&self, key: u32) -> Option<Dock> {
        self.by_key(key).map(|p| p.dock)
    }

    /// The Terminal a page stands beside.
    pub fn host(&self, key: u32) -> Option<u32> {
        match self.dock_of(key)? {
            Dock::Beside(terminal) => Some(terminal),
            Dock::Tab(_) => None,
        }
    }

    /// The page standing beside a Terminal, by its row key.
    pub fn beside(&self, terminal: u32) -> Option<u32> {
        self.pages.iter().find(|p| p.dock == Dock::Beside(terminal)).map(|p| p.key)
    }

    /// The selected page's row key.
    pub fn selection(&self) -> Option<u32> {
        self.active.and_then(|number| self.key(number))
    }

    /// Brings a page in front.
    pub fn show(&mut self, number: u32) {
        self.clock += 1;
        let clock = self.clock;
        if let Some(page) = self.get_mut(number) {
            page.used = clock;
            self.active = Some(number);
        }
    }

    /// The page used last of those `keep` keeps, by its row key.
    pub fn last_used(&self, keep: impl Fn(u32) -> bool) -> Option<u32> {
        self.pages.iter().filter(|p| p.there.is_none() && keep(p.key)).max_by_key(|p| (p.used, p.number)).map(|p| p.key)
    }

    /// Every page's row key.
    pub fn keys(&self) -> impl Iterator<Item = u32> + '_ {
        self.pages.iter().map(|p| p.key)
    }

    /// The pages that stand beside Terminals of a Split, each next to its own.
    pub fn in_order(&self, ids: &mut Vec<u32>) {
        for p in &self.pages {
            if let Dock::Beside(terminal) = p.dock
                && !ids.contains(&p.key)
                && let Some(i) = ids.iter().position(|&id| id == terminal)
            {
                ids.insert(if matches!(p.side, Some(Side::Left | Side::Up)) { i } else { i + 1 }, p.key);
            }
        }
    }

    /// The pages that are tabs of their own, and where.
    pub fn tabs(&self) -> impl Iterator<Item = (Place, u32)> + '_ {
        self.pages.iter().filter_map(|p| match p.dock {
            Dock::Tab(place) => Some((place, p.key)),
            Dock::Beside(_) => None,
        })
    }

    /// The Terminals still there: a page that stood beside one that went
    /// becomes a tab, and a row key a Terminal took moves on.
    pub fn retain(&mut self, there: impl Fn(u32) -> bool) {
        for i in 0..self.pages.len() {
            let key = self.pages[i].key;
            if there(key) {
                let new = self.free_key(&there);
                self.pages[i].key = new;
                for p in &mut self.pages {
                    if p.dock == Dock::Tab(Place::After(key)) {
                        p.dock = Dock::Tab(Place::After(new));
                    }
                }
            }
            if let Dock::Beside(terminal) = self.pages[i].dock
                && !there(terminal)
            {
                self.pages[i].dock = Dock::Tab(Place::Last);
            }
        }
    }

    pub fn nudge(&mut self, number: u32, side: Side) -> bool {
        let across = matches!(side, Side::Left | Side::Right);
        let Some(slot) = self.slots.iter().find(|s| s.page == number && !s.zoom && s.line > 0 && s.across() == across) else {
            return false;
        };
        let d = slot.divider;
        let share = slot.share(f64::from(d.x) + f64::from(d.width) / 2.0, f64::from(d.y) + f64::from(d.height) / 2.0);
        let side_now = slot.side;
        if let Some(page) = self.get_mut(number) {
            page.share = (share + if side == side_now { -0.05 } else { 0.05 }).clamp(0.1, 0.9);
        }
        true
    }

    pub fn resize(&mut self, slot: Slot, point: Option<(f64, f64)>) {
        if let Some(page) = self.get_mut(slot.page) {
            page.share = point.map_or(0.5, |(x, y)| slot.share(x, y).clamp(0.1, 0.9));
        }
    }

    /// A page that is a tab, in front: it takes all of the area.
    pub fn alone(&mut self, number: u32, area: Rect) {
        if let Some(key) = self.key(number) {
            self.slots.push(Slot { page: number, key, side: Side::Right, frame: area, line: 0, divider: Rect::default(), zoom: false, corners: 0, parent: area, notice: 0 });
        }
    }

    /// Each page that elements are pointed at in has a line `high` over it
    /// that says so, where it is more than three such lines high; and so has
    /// each of another computer that is `lost`.
    pub fn notice_lines(&mut self, high: i32, lost: bool) {
        for slot in &mut self.slots {
            let says = self.pages.iter().any(|page| page.key == slot.key && (page.state.pointing || lost && page.state.computer().is_some()));
            slot.notice = if says && slot.frame.height - slot.line > 3 * high { high } else { 0 };
        }
    }

    /// Rounds the pages that reach the bottom corners of `area`.
    pub fn round(&mut self, area: Rect) {
        let bottom = area.y + area.height;
        for slot in &mut self.slots {
            let r = slot.page_rect();
            let low = r.y + r.height == bottom;
            slot.corners = u8::from(low && r.x == area.x) | (u8::from(low && r.x + r.width == area.x + area.width) << 1);
        }
    }

    /// Takes the room of the page beside Terminal `id` out of its part.
    pub fn split(&mut self, id: u32, part: &mut Rect, scale: f64, gap: i32, line: i32) {
        let slot = self.beside_in(id, part, scale, gap, line);
        self.slots.extend(slot);
    }

    /// Where the page beside Terminal `id` stands in its part, of which that
    /// room is taken.
    pub fn beside_in(&self, id: u32, part: &mut Rect, scale: f64, gap: i32, line: i32) -> Option<Slot> {
        self.pages.iter().find(|page| page.dock == Dock::Beside(id)).map(|page| cut(page, part, scale, gap, line))
    }

    /// Every page with its row key, its workspace and the Terminal it was
    /// opened from, also those closed that can still come back.
    pub fn all(&self) -> impl Iterator<Item = (u32, Option<&str>, u32)> {
        let hidden = self.hidden.iter().map(|hidden| &hidden.page);
        self.pages.iter().chain(hidden).map(|page| (page.key, page.workspace.as_deref(), page.opener))
    }

    /// Takes out the pages that go to another window.
    pub fn part(&mut self, goes: &super::sidebar::Goes) -> Part {
        // Each list has those that other windows show by itself.
        self.pages.retain(|page| page.there.is_none() || !goes.has(page.key));
        self.theirs.clear();
        let part = Part {
            pages: self.pages.extract_if(.., |page| goes.has(page.key)).collect(),
            hidden: self.hidden.extract_if(.., |hidden| goes.has(hidden.page.key)).collect(),
            closed: self.closed.extract_if(.., |was| was.workspace.as_deref().is_some_and(|workspace| goes.workspace(workspace))).collect(),
            closing: None,
        };
        let gone = |number: u32| part.pages.iter().any(|page| page.number == number);
        self.active = self.active.filter(|&number| !gone(number));
        let closing = self.closing.take_if(|number| gone(*number));
        Part { closing, ..part }
    }

    /// Puts them in as they are. One whose row key is that of another page
    /// here gets a new one, which none that comes with it has either: which,
    /// and what it is now.
    pub fn join(&mut self, part: Part, used: impl Fn(u32) -> bool) -> Vec<(u32, u32)> {
        let Part { mut pages, mut hidden, mut closed, closing } = part;
        let coming: Vec<u32> = pages.iter().chain(hidden.iter().map(|hidden| &hidden.page)).map(|page| page.key).collect();
        let mut turned: Vec<(u32, u32)> = Vec::new();
        for page in pages.iter_mut().chain(hidden.iter_mut().map(|hidden| &mut hidden.page)) {
            if used(page.key) || self.all().any(|(key, ..)| key == page.key) {
                let now = self.free_key(|key| used(key) || coming.contains(&key) || turned.iter().any(|(_, now)| *now == key));
                turned.push((page.key, now));
                page.key = now;
            }
        }
        let now = |key: &mut u32| *key = turned.iter().find(|(was, _)| was == key).map_or(*key, |(_, now)| *now);
        let place = |dock: &mut Dock| {
            if let Dock::Tab(Place::After(key)) = dock {
                now(key);
            }
        };
        pages.iter_mut().for_each(|page| place(&mut page.dock));
        for hidden in &mut hidden {
            place(&mut hidden.page.dock);
            place(&mut hidden.was.dock);
        }
        closed.iter_mut().for_each(|was| place(&mut was.dock));
        self.clock = pages.iter().map(|page| page.used).fold(self.clock, u64::max);
        self.pages.extend(pages);
        self.hidden.extend(hidden);
        self.news = true;
        closed.into_iter().for_each(|was| self.remember(was));
        self.closing = closing.or(self.closing);
        turned
    }

    /// Whether the window shows any page now.
    pub fn in_sight(&self) -> bool {
        !self.sent.is_empty()
    }

    /// Tells the browser what the window drew over the pages it shows, as a
    /// menu that reaches into one: that is cut out of it, else the page would
    /// hide it, and a press there is the window's. While a menu is open every
    /// press on a page is, which closes it.
    pub fn cut_out(&mut self, view: View, floats: &[Floats], menu: bool, scale: f64) {
        let over = self.over_them(floats, menu, scale);
        // Nor is a browser asked that shows nothing yet.
        if self.over != over && !(self.over.is_empty() && over == "over 0") && view.browser(&over).is_ok() {
            self.over = over;
        }
    }

    fn over_them(&self, floats: &[Floats], menu: bool, scale: f64) -> String {
        let shown = self.in_sight();
        let mut over = format!("over {}", u8::from(menu && shown));
        let pt = |n: i32| (f64::from(n) / scale * 100.).round() / 100.;
        for Floats { at, round } in floats.iter().filter(|float| shown && self.sent.iter().any(|slot| slot.met_by(float.at))) {
            let _ = write!(over, " {},{},{},{},{}", pt(at.x), pt(at.y), pt(at.width), pt(at.height), pt(*round));
        }
        over
    }

    /// Whether a page stands where `r` is.
    pub fn meets(&self, r: Rect) -> bool {
        self.slots.iter().any(|slot| slot.met_by(r))
    }

    // No messages, string formatting or allocations on ordinary keystrokes.
    // Nothing is drawn over a page: one that `card` stands on begins under it.
    pub fn sync(&mut self, view: View, covered: bool, card: Option<Rect>, scale: f64, dragging: bool) {
        let dragging = dragging && !self.slots.is_empty();
        if self.dragging != dragging {
            let _ = view.browser(if dragging { "drag-on" } else { "drag-off" });
            self.dragging = dragging;
        }
        self.covered = covered;
        let under: Vec<Slot>;
        let slots: &[Slot] = match card.filter(|card| self.meets(*card)) {
            _ if covered => &[],
            Some(card) => {
                under = self.slots.iter().map(|slot| if slot.met_by(card) { slot.under(card, scale) } else { *slot }).collect();
                &under
            }
            None => &self.slots,
        };
        if self.sent == slots && (slots.is_empty() || self.scale == scale) {
            return;
        }
        let mut layout = String::from("layout");
        for slot in slots {
            let Rect { x, y, width, height } = slot.page_rect();
            let pt = |n| (f64::from(n) / scale).round() as i32;
            let _ = write!(layout, " {},{},{},{},{},{}", slot.page, pt(x), pt(y), pt(x + width) - pt(x), pt(y + height) - pt(y), slot.corners);
        }
        if view.browser(&layout).is_ok() {
            // An overlay or another workspace can take the keys away.
            // Give them back to the page in front.
            if self.sent.is_empty()
                && let Some(number) = self.active
                && slots.iter().any(|s| s.page == number)
            {
                let _ = view.browser(&format!("focus {number}"));
            }
            self.sent.clear();
            self.sent.extend_from_slice(slots);
            self.scale = scale;
        }
    }
}

/// Cuts a page's room out of the part of the Terminal it stands beside: on
/// its side if both fit, across the other way if not, or over all of it.
fn cut(page: &Page, part: &mut Rect, scale: f64, gap: i32, line: i32) -> Slot {
    let px = |n: f64| (n * scale).round() as i32;
    let parent = *part;
    let compact = matches!(page.side, Some(Side::Left | Side::Right)) && parent.width < px(560.0) + gap;
    let (web_width, terminal_width) = if compact { (px(180.0), px(120.0)) } else { (px(340.0), px(220.0)) };
    let can_row = parent.width >= web_width + terminal_width + gap;
    let short = matches!(page.side, Some(Side::Up | Side::Down)) && parent.height < px(328.0) + gap;
    let (web_height, terminal_height) = if short { (px(126.0), px(80.0)) } else { (px(208.0), px(120.0)) };
    let can_stack = parent.height >= web_height + terminal_height + gap;
    let side = match page.side {
        Some(side @ (Side::Left | Side::Right)) if can_row => side,
        Some(side @ (Side::Up | Side::Down)) if can_stack => side,
        _ if can_row && (parent.width >= px(760.0) || !can_stack) => Side::Right,
        _ => Side::Down,
    };
    let mut slot = Slot { page: page.number, key: page.key, side, frame: parent, line, divider: Rect::default(), parent, zoom: !(can_row || can_stack), corners: 0, notice: 0 };
    // On a very small split keep the Terminal its size behind the page:
    // a PTY is never made one cell wide.
    if !slot.zoom {
        let (start, size, min_web, min_term) = if slot.across() {
            (parent.x, parent.width, web_width, terminal_width)
        } else {
            (parent.y, parent.height, web_height, terminal_height)
        };
        let room = size - gap;
        let web = ((f64::from(room) * page.share).round() as i32).clamp(min_web, (room - min_term).max(min_web));
        let term = room - web;
        let (a, b, d) = if matches!(side, Side::Left | Side::Up) {
            (start, start + web + gap, start + web)
        } else {
            (start + term + gap, start, start + term)
        };
        let across = slot.across();
        let slice = |pos, length| {
            if across { Rect { x: pos, width: length, ..parent } } else { Rect { y: pos, height: length, ..parent } }
        };
        *part = slice(b, term);
        slot.frame = slice(a, web);
        slot.divider = slice(d, gap);
    }
    slot
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(numbers: &[u32]) -> Browsers {
        let mut browsers = Browsers::default();
        for &n in numbers {
            browsers.open(n, 1, Some("orbit".into()), Dock::Tab(Place::Last), |_| false);
        }
        browsers
    }

    #[test]
    fn a_page_is_a_tab_of_its_own_with_a_row_key_no_terminal_has() {
        let mut browsers = Browsers::default();
        let key = browsers.open(700, 3, None, Dock::Tab(Place::Last), |id| id == u32::MAX);
        assert_ne!(key, u32::MAX);
        assert_eq!((browsers.page(key), browsers.key(700)), (Some(700), Some(key)));
        assert_eq!(browsers.tabs().collect::<Vec<_>>(), [(Place::Last, key)]);
        // Told again, it stays where it is.
        assert_eq!(browsers.open(700, 9, None, Dock::Beside(9), |_| false), key);
        assert_eq!(browsers.host(key), None);
        browsers.set_title(700, "\u{202e}\nDocs\t", None);
        assert_eq!(browsers.title(key), Some("Docs"));
        browsers.set_title(700, "  ", None);
        assert_eq!(browsers.title(key), Some("New Page"));
    }

    /// A page that comes from another window with a row key in use here gets
    /// one that no page has, nor one that comes with it and keeps its own.
    #[test]
    fn every_page_has_a_row_key_of_its_own_as_those_of_another_window_come() {
        let mut there = pages(&[701, 702]);
        there.close(701, None);
        there.open(703, 1, Some("orbit".into()), Dock::Tab(Place::Last), |_| false);
        let mut here = pages(&[700]);
        assert_eq!(here.key(700), there.key(703));
        let turned = here.join(Part { pages: std::mem::take(&mut there.pages), ..Part::default() }, |_| false);
        let keys = [700, 702, 703].map(|number| here.key(number).unwrap());
        assert_eq!(keys.map(|key| here.page(key)), [Some(700), Some(702), Some(703)]);
        assert_eq!(turned, [(keys[0], keys[2])]);
    }

    /// Nothing is drawn over a page: one that a card stands on begins under
    /// it, and one beside it stays as it is.
    #[test]
    fn a_page_makes_room_for_a_card_that_stands_on_it() {
        let rect = |x, y, width, height| Rect { x, y, width, height };
        let slot = |frame: Rect| Slot { page: 700, key: 1, side: Side::Right, frame, line: 40, divider: Rect::default(), zoom: false, corners: 0, parent: frame, notice: 0 };
        let (card, whole, beside) = (rect(740, 48, 448, 300), slot(rect(200, 40, 1000, 800)), slot(rect(200, 40, 500, 800)));
        assert!(whole.met_by(card) && !beside.met_by(card));
        assert_eq!(whole.under(card, 2.).page_rect(), rect(200, 372, 1000, 468));
        // One that begins under the card has room, and a low one goes whole.
        let low = slot(rect(200, 330, 1000, 200));
        assert!(!low.met_by(card));
        assert_eq!(slot(rect(200, 40, 1000, 200)).under(card, 2.).page_rect().height, 0);
    }

    /// What the window drew over a page is cut out of it: told in points, only
    /// what is over one, and that every press is the window's while a menu is
    /// open.
    #[test]
    fn what_stands_over_a_page_is_told_to_the_browser_in_points() {
        let rect = |x, y, width, height| Rect { x, y, width, height };
        let slot = |frame: Rect| Slot { page: 700, key: 1, side: Side::Right, frame, line: 0, divider: Rect::default(), zoom: false, corners: 0, parent: frame, notice: 0 };
        let mut browsers = pages(&[700]);
        let (menu, beside) = (Floats { at: rect(900, 60, 401, 300), round: 20 }, Floats { at: rect(10, 60, 100, 300), round: 0 });
        assert_eq!(browsers.over_them(&[menu], true, 2.), "over 0", "no page is in sight");
        browsers.sent = vec![slot(rect(200, 40, 1000, 800))];
        assert_eq!(browsers.over_them(&[beside, menu], true, 2.), "over 1 450,30,200.5,150,10");
        assert_eq!(browsers.over_them(&[beside], false, 2.), "over 0");
    }

    /// The pages of two workspaces of one project have the same title: the
    /// port each is served at tells them apart.
    #[test]
    fn a_page_of_a_development_server_says_its_port_once() {
        let mut browsers = pages(&[700]);
        let key = browsers.key(700).unwrap();
        for (title, port, says, ends) in [
            ("orbit", Some(21340), "orbit · 21340", Some(21340)),
            ("  ", Some(21340), "New Page · 21340", Some(21340)),
            ("localhost:21340", Some(21340), "localhost:21340", None),
            ("Port 21340 is up", Some(21340), "Port 21340 is up", None),
            ("Room 121340", Some(21340), "Room 121340 · 21340", Some(21340)),
            ("Docs", None, "Docs", None),
        ] {
            browsers.set_title(700, title, port);
            assert_eq!((browsers.title(key), browsers.port(key)), (Some(says), ends), "{title}");
        }
    }

    #[test]
    fn one_page_stands_beside_a_terminal_and_the_one_before_becomes_the_tab_after_it() {
        let mut browsers = pages(&[10, 11]);
        let (first, second) = (browsers.key(10).unwrap(), browsers.key(11).unwrap());
        browsers.dock(10, Dock::Beside(4));
        assert_eq!((browsers.beside(4), browsers.host(first)), (Some(first), Some(4)));
        browsers.dock(11, Dock::Beside(4));
        assert_eq!(browsers.beside(4), Some(second));
        assert_eq!(browsers.dock_of(first), Some(Dock::Tab(Place::After(4))));
        let mut split = vec![3, 4];
        browsers.in_order(&mut split);
        assert_eq!(split, [3, 4, second]);
        browsers.set_side(11, Some(Side::Left));
        let mut split = vec![3, 4];
        browsers.in_order(&mut split);
        assert_eq!(split, [3, second, 4]);
    }

    #[test]
    fn a_page_outlives_the_terminal_it_stood_beside_and_a_tab_after_a_closed_one_keeps_its_place() {
        let mut browsers = pages(&[10, 11, 12]);
        let (first, second, third) = (browsers.key(10).unwrap(), browsers.key(11).unwrap(), browsers.key(12).unwrap());
        browsers.dock(10, Dock::Beside(4));
        browsers.dock(11, Dock::Tab(Place::After(first)));
        browsers.dock(12, Dock::Tab(Place::After(second)));
        browsers.retain(|id| [1, 2, 3].contains(&id));
        assert_eq!(browsers.dock_of(first), Some(Dock::Tab(Place::Last)));
        browsers.show(11);
        let was = browsers.close(11, None).unwrap();
        assert_eq!((was.dock, was.workspace.as_deref(), was.opener), (Dock::Tab(Place::After(first)), Some("orbit"), 1));
        assert_eq!(browsers.active, None);
        assert_eq!(browsers.dock_of(third), Some(Dock::Tab(Place::After(first))));
        // A Core number that reaches a row key moves the key on.
        browsers.retain(|id| id == first || id == 4);
        let moved = browsers.key(10).unwrap();
        assert_ne!(moved, first);
        assert_eq!(browsers.dock_of(third), Some(Dock::Tab(Place::After(moved))));
    }

    #[test]
    fn a_page_closed_a_moment_ago_comes_back_to_its_own_place() {
        let mut browsers = pages(&[10, 11, 12]);
        let keys = |browsers: &Browsers| browsers.tabs().collect::<Vec<_>>();
        let (first, second) = (browsers.key(10).unwrap(), browsers.key(11).unwrap());
        browsers.dock(12, Dock::Tab(Place::After(first)));
        let before = keys(&browsers);
        browsers.show(10);
        browsers.hide(10, None);
        assert_eq!((browsers.key(10), browsers.active, browsers.hides(10)), (None, None, true));
        assert_eq!(keys(&browsers).len(), 2);
        // No other page takes its key in the meantime.
        let new = browsers.open(13, 1, None, Dock::Tab(Place::Last), |_| false);
        assert_ne!(new, first);
        browsers.close(13, None);
        assert_eq!(browsers.show_again(10, |_| false), Some(first));
        assert_eq!((keys(&browsers), browsers.hides(10)), (before, false));
        // One that stood beside a Terminal stands there again, unless that
        // went or has another page by now.
        browsers.dock(10, Dock::Beside(4));
        browsers.hide(10, None);
        browsers.show_again(10, |id| id == 4);
        assert_eq!(browsers.beside(4), Some(first));
        browsers.hide(10, None);
        browsers.dock(11, Dock::Beside(4));
        browsers.show_again(10, |id| id == 4);
        assert_eq!((browsers.beside(4), browsers.dock_of(first)), (Some(second), Some(Dock::Tab(Place::After(4)))));
        browsers.dock(10, Dock::Beside(4));
        browsers.hide(10, None);
        browsers.show_again(10, |_| false);
        assert_eq!(browsers.dock_of(first), Some(Dock::Tab(Place::Last)));
        // Gone while it was out of sight, it opens again between the same two.
        browsers.hide(10, Some(Place::First));
        assert!(browsers.gone(10) && !browsers.gone(10));
        assert_eq!(browsers.recall(10).map(|was| was.dock), Some(Dock::Tab(Place::First)));
        assert_eq!((browsers.hides(10), browsers.show_again(10, |_| false)), (false, None));
    }

    #[test]
    fn the_page_used_last_is_found_among_those_asked_for() {
        let mut browsers = pages(&[10, 11, 12]);
        browsers.show(12);
        browsers.show(10);
        let twelve = browsers.key(12).unwrap();
        assert_eq!(browsers.last_used(|_| true), browsers.key(10));
        assert_eq!(browsers.last_used(|key| key == twelve || browsers.key(11) == Some(key)), Some(twelve));
        assert_eq!(browsers.last_used(|_| false), None);
    }

    #[test]
    fn beside_a_terminal_both_keep_their_least_on_every_side() {
        let mut browsers = pages(&[10]);
        browsers.dock(10, Dock::Beside(1));
        for side in [Side::Left, Side::Right, Side::Up, Side::Down] {
            browsers.set_side(10, Some(side));
            for share in [-1.0, 0.5, 2.0] {
                let mut term = Rect { x: 400, y: 655, width: 1801, height: 1207 };
                let full = term;
                browsers.slots.clear();
                browsers.pages[0].share = share;
                browsers.split(1, &mut term, 2.0, 16, 52);
                let slot = browsers.slots[0];
                assert_eq!(slot.side, side);
                let (web, d) = (slot.frame, slot.divider);
                let area = |r: Rect| r.width * r.height;
                assert_eq!(area(term) + area(web) + area(d), area(full));
                assert!(term.width >= 440 && term.height >= 240 && web.width >= 680 && web.height >= 416);
                let overlap = |a: Rect, b: Rect| a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
                assert!(!overlap(term, web) && !overlap(d, term) && !overlap(d, web));
                let ratio = slot.share(f64::from(d.x + d.width / 2), f64::from(d.y + d.height / 2));
                assert!((ratio - f64::from(area(web)) / f64::from(area(web) + area(term))).abs() < 0.001);
                assert_eq!(slot.page_rect(), Rect { y: web.y + 52, height: web.height - 52, ..web });
            }
        }
    }

    #[test]
    fn a_narrow_part_stacks_the_page_and_a_tiny_one_lets_it_cover_the_terminal() {
        let mut browsers = pages(&[10]);
        browsers.dock(10, Dock::Beside(4));
        let mut r = Rect { width: 300, height: 670, ..Rect::default() };
        browsers.split(2, &mut r, 1.0, 8, 26);
        assert!(browsers.slots.is_empty());
        browsers.split(4, &mut r, 1.0, 8, 26);
        assert_eq!(browsers.slots[0].side, Side::Down);
        assert_eq!(r.height, 331);
        // Not wide, it goes below; put on a side, it stays where both fit.
        browsers.slots.clear();
        let mut part = Rect { width: 650, height: 670, ..Rect::default() };
        browsers.split(4, &mut part, 1.0, 8, 26);
        assert_eq!(browsers.slots[0].side, Side::Down);
        browsers.set_side(10, Some(Side::Right));
        browsers.slots.clear();
        let mut part = Rect { width: 650, height: 670, ..Rect::default() };
        browsers.split(4, &mut part, 1.0, 8, 26);
        assert_eq!((browsers.slots[0].side, part.width), (Side::Right, 302));
        browsers.slots.clear();
        let mut tiny = Rect { width: 200, height: 150, ..Rect::default() };
        browsers.split(4, &mut tiny, 1.0, 8, 26);
        assert!(browsers.slots[0].zoom && !browsers.slots[0].grabbed(1., 1., 1.));
        assert_eq!(tiny, Rect { width: 200, height: 150, ..Rect::default() });
    }
}
