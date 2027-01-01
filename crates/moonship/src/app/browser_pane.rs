//! The pages of the browser live in the App alone. A project has one browser,
//! which is a tab of its strip or stands beside its sessions, and the pages
//! are the browser's own tabs, in the order they have here. A page stays until
//! it is closed: the Terminal that opened it can go first. It belongs to the
//! workspace it was opened in.
//!
//! Each list has the pages of its computer's browser (ADR-0073), also those
//! that another window shows: they are quiet tabs here, and come over with a
//! press.
use super::browser_profiles::{DEFAULT, PRIVATE, computer_of, there};
use super::look::Floats;
use super::renderer;
use super::shown::{Row, There};
use super::sidebar::Rect;
use crate::layout::Side;
use desktop::window::View;
use std::fmt::Write;
use std::sync::atomic::{AtomicU64, Ordering};

/// Where a page's tab goes among the browser's: right after or before that of
/// another page, by its row key, or last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    After(u32),
    Before(u32),
    Last,
}

/// How the browser of a project stands: as a tab of the strip, or beside its
/// sessions, where the person put it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub beside: bool,
    /// The side of the sessions it stands on: none is the right in a wide
    /// window and below in a narrow one.
    pub side: Option<Side>,
    /// How much of the room it has.
    pub share: f64,
}

impl Default for Stand {
    fn default() -> Self {
        Self { beside: false, side: None, share: 0.5 }
    }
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
    icon: Option<SiteIcon>,
    /// Another window shows it: where, and what that told of it. Its number is
    /// none of this App's browser then.
    there: Option<There>,
}

impl Page {
    /// Its title without the port that it ends with.
    fn bare(&self) -> &str {
        let port = self.port.map(|port| format!(" · {port}")).unwrap_or_default();
        self.title.strip_suffix(&port).unwrap_or(&self.title)
    }
}

/// The picture that a site has for the tabs of its pages: the renderer keeps it
/// as long as this is there.
#[derive(Debug)]
struct SiteIcon {
    key: u64,
    /// What the browser told of it.
    said: String,
}

impl SiteIcon {
    /// As `icon N` answers: its width, its height and its pixels in base64, red,
    /// green, blue and alpha, the first three multiplied by the last.
    fn read(said: &str) -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0x51ce_0000_0000_0000);
        let mut words = said.split(' ');
        let mut side = || words.next()?.parse::<usize>().ok().filter(|side| (1..=512).contains(side));
        let (width, height) = (side()?, side()?);
        let pixels = crate::resume::base64(words.next()?.as_bytes()).filter(|pixels| pixels.len() == width * height * 4)?;
        let key = NEXT.fetch_add(1, Ordering::Relaxed);
        renderer::give_picture(key, width, height, pixels);
        Some(Self { key, said: said.to_owned() })
    }
}

impl Drop for SiteIcon {
    fn drop(&mut self) {
        renderer::forget_pictures(&[self.key]);
    }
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
    /// Whether it is told that the system is dark or light, where somebody
    /// chose that for it.
    pub dark: Option<bool>,
}

impl PageState {
    /// As `state N` answers: `{"profile","muted","sound","errors",
    /// "elements","dropped","pointing","typed","look"}`; what it leaves out
    /// stays as it was.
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
        if let Some(look) = value.get("look").and_then(crate::json::Value::as_str) {
            self.dark = match look {
                "dark" => Some(true),
                "light" => Some(false),
                _ => None,
            };
        }
        *self != before
    }
}

impl PageState {
    /// The other computer whose browser the page is in.
    pub fn computer(&self) -> Option<&str> {
        computer_of(&self.profile)
    }
}

/// Where a page was as it closed: it comes back there when it opens again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Was {
    /// The browser's number of it, as of the two it stood between.
    pub number: u32,
    pub opener: u32,
    pub workspace: Option<String>,
    between: [Option<u32>; 2],
    /// Its place among all of them, for one whose neighbours went.
    at: usize,
}

/// A page closed here that can still come back: it goes on, and no tab
/// shows it.
struct Hidden {
    page: Page,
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
    /// How the browser of each project stands, by the key of its strip: one
    /// that is not here is a tab.
    stands: Vec<(String, Stand)>,
    /// Where the browser is in sight.
    pub slot: Option<Slot>,
    /// Something lies over it: no page is drawn.
    pub covered: bool,
    sent: Option<Slot>,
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
    stands: Vec<(String, Stand)>,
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
}

/// Where the browser is shown with one of its pages: all of its part, its head
/// over the page, and, where it stands beside the sessions, the divider
/// between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub page: u32,
    pub key: u32,
    /// The side of the sessions it stands on: none where it has the room
    /// alone.
    pub side: Option<Side>,
    pub frame: Rect,
    /// How high its head is: its pages' tabs and its buttons.
    pub head: i32,
    pub divider: Rect,
    /// The card's corners the page is in, which it rounds as the card does:
    /// one for the bottom left, two for the bottom right.
    pub corners: u8,
    parent: Rect,
    /// The line under its head that says elements are pointed at in the page,
    /// while they are: how high it is.
    pub notice: i32,
}

impl Slot {
    /// The browser with a page of it, over all of `frame`.
    fn alone(page: u32, key: u32, frame: Rect, head: i32) -> Self {
        Slot { page, key, side: None, frame, head, divider: Rect::default(), corners: 0, parent: frame, notice: 0 }
    }

    /// What the page is drawn in: under the head, and under the line that
    /// says elements are pointed at.
    pub fn page_rect(self) -> Rect {
        let top = self.head + self.notice;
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
        Self { notice: from - self.frame.y - self.head, ..self }
    }

    /// The line that says elements are pointed at in the page, while they
    /// are: right under the head.
    pub fn notice_line(self) -> Option<Rect> {
        (self.notice > 0).then_some(Rect { y: self.frame.y + self.head, height: self.notice, ..self.frame })
    }

    /// The browser's head: its pages' tabs and its buttons.
    pub fn head_rect(self) -> Rect {
        Rect { height: self.head, ..self.frame }
    }

    pub fn across(self) -> bool {
        matches!(self.side, Some(Side::Right | Side::Left))
    }

    fn share(self, x: f64, y: f64) -> f64 {
        let (offset, total, gap) = if self.across() {
            (x - f64::from(self.parent.x), self.parent.width, self.divider.width)
        } else {
            (y - f64::from(self.parent.y), self.parent.height, self.divider.height)
        };
        let first = (offset - f64::from(gap) / 2.0) / f64::from((total - gap).max(1));
        if matches!(self.side, Some(Side::Right | Side::Down)) { 1.0 - first } else { first }
    }

    /// Whether a pixel is where its divider is taken hold of. The page is a
    /// view over the window that keeps its own pointer, so this reaches into
    /// the session beside it, not into the page.
    pub fn grabbed(self, x: f64, y: f64, scale: f64) -> bool {
        let (d, reach) = (self.divider, (5. * scale).round() as i32);
        match self.side {
            None => return false,
            Some(Side::Right) => Rect { x: d.x - reach, width: d.width + reach, ..d },
            Some(Side::Left) => Rect { width: d.width + reach, ..d },
            Some(Side::Down) => Rect { y: d.y - reach, height: d.height + reach, ..d },
            Some(Side::Up) => Rect { height: d.height + reach, ..d },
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

    /// A page the browser opened, from Terminal `opener`, and where its tab
    /// goes: its row key. A page that is known already stays where it is.
    pub fn open(&mut self, number: u32, opener: u32, workspace: Option<String>, place: Place, used: impl Fn(u32) -> bool) -> u32 {
        if let Some(key) = self.key(number) {
            return key;
        }
        let key = self.free_key(used);
        self.pages.push(Page {
            number,
            key,
            opener,
            workspace,
            title: "New Page".into(),
            port: None,
            agents: Vec::new(),
            recording: false,
            used: 0,
            state: PageState::default(),
            address: String::new(),
            icon: None,
            there: None,
        });
        self.news = true;
        self.put(number, place);
        key
    }

    /// Puts a page's tab elsewhere among the browser's.
    pub fn put(&mut self, number: u32, place: Place) {
        let own = self.key(number);
        if matches!(place, Place::After(key) | Place::Before(key) if Some(key) == own) {
            return;
        }
        let Some(at) = self.pages.iter().position(|page| page.number == number) else { return };
        let page = self.pages.remove(at);
        let of = |key: u32| self.pages.iter().position(|page| page.key == key);
        let to = match place {
            Place::After(key) => of(key).map(|at| at + 1),
            Place::Before(key) => of(key),
            Place::Last => None,
        };
        self.pages.insert(to.unwrap_or(self.pages.len()), page);
        self.news = true;
    }

    /// Puts a page that opened again where the one was that closed.
    pub fn put_back(&mut self, number: u32, was: &Was) {
        let Some(at) = self.pages.iter().position(|page| page.number == number) else { return };
        let page = self.pages.remove(at);
        let to = self.place_of(was);
        self.pages.insert(to, page);
        self.news = true;
    }

    /// The place of a page that closed: right after the one that was before
    /// it, else right before the one after it, else where it was among all.
    fn place_of(&self, was: &Was) -> usize {
        let of = |number: Option<u32>| number.and_then(|number| self.pages.iter().position(|page| page.number == number));
        of(was.between[0]).map(|at| at + 1).or_else(|| of(was.between[1])).unwrap_or(was.at.min(self.pages.len()))
    }

    /// Where a page is now, as it comes back once it closed.
    fn was(&self, at: usize) -> Was {
        let (page, number) = (&self.pages[at], |at: usize| self.pages.get(at).map(|page| page.number));
        Was { number: page.number, opener: page.opener, workspace: page.workspace.clone(), between: [at.checked_sub(1).and_then(number), number(at + 1)], at }
    }

    /// What there is of the pages this window shows, for the Cores of their
    /// computers, where something of it is new since this was asked last. The
    /// list is `computer`'s: to any other, as after a person took a page into
    /// a profile of their own, its Terminals and workspaces are none.
    pub fn news(&mut self, computer: &str) -> Option<Vec<Row>> {
        std::mem::take(&mut self.news).then(|| {
            // Of one just opened it is not known yet whose browser it is in.
            let own = self.pages.iter().chain(self.hidden.iter().map(|hidden| &hidden.page)).filter(|page| page.there.is_none() && !page.state.profile.is_empty());
            own.map(|page| {
                let (of, profile) = there(&page.state.profile);
                let of = of.unwrap_or("local");
                let known = of == computer;
                Row {
                    number: page.number,
                    title: page.bare().to_owned(),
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
    /// each is a tab of the browser here, too. Whether anything is other than
    /// before.
    pub fn set_there(&mut self, theirs: &[There], used: impl Fn(u32) -> bool) -> bool {
        if self.theirs == theirs {
            return false;
        }
        self.theirs = theirs.to_vec();
        let gone: Vec<u32> = self.pages.iter().filter(|page| page.there.is_some() && theirs.iter().all(|one| elsewhere(one.number) != page.number)).map(|page| page.number).collect();
        for number in gone {
            self.take(number);
        }
        for one in theirs {
            let number = elsewhere(one.number);
            // One closed here a moment ago is still there until that goes.
            if self.hides(number) {
                continue;
            }
            if self.key(number).is_none() {
                self.open(number, one.terminal, Some(one.workspace.clone()).filter(|id| !id.is_empty()), Place::Last, &used);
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

    /// Takes a page that closed away: where it was.
    pub fn close(&mut self, number: u32) -> Option<Was> {
        self.take(number).map(|taken| taken.was)
    }

    fn take(&mut self, number: u32) -> Option<Hidden> {
        let at = self.pages.iter().position(|p| p.number == number)?;
        let was = self.was(at);
        let page = self.pages.remove(at);
        if self.active == Some(number) {
            self.active = None;
        }
        Some(Hidden { page, was })
    }

    /// Takes a page out of sight that can still come back.
    pub fn hide(&mut self, number: u32) {
        let hidden = self.take(number);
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

    /// Puts a page back where it was: its row key. Several that closed
    /// together come back the last one first, each before the one after it.
    pub fn show_again(&mut self, number: u32, used: impl Fn(u32) -> bool) -> Option<u32> {
        let hidden = self.hidden.iter().position(|hidden| hidden.page.number == number)?;
        let Hidden { mut page, was } = self.hidden.remove(hidden);
        if used(page.key) {
            page.key = self.free_key(&used);
        }
        let (key, at) = (page.key, self.place_of(&was));
        self.pages.insert(at, page);
        Some(key)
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

    /// A page's title without the port that it ends with.
    pub fn bare_title(&self, key: u32) -> Option<&str> {
        self.by_key(key).map(Page::bare)
    }

    /// The port a page's title ends with.
    pub fn port(&self, key: u32) -> Option<u16> {
        self.by_key(key)?.port
    }

    /// The picture its site has for a page's tab, as the browser tells it:
    /// nothing for none.
    pub fn set_icon(&mut self, number: u32, said: &str) {
        if let Some(page) = self.get_mut(number)
            && page.icon.as_ref().map_or("", |icon| icon.said.as_str()) != said
        {
            page.icon = SiteIcon::read(said);
        }
    }

    /// The picture to draw on a page's tab, by the key it was given by. That of
    /// a page in Private is not taken: its tab says so instead.
    pub fn icon(&self, key: u32) -> Option<u64> {
        let page = self.by_key(key).filter(|page| there(&page.state.profile).1 != PRIVATE)?;
        page.icon.as_ref().map(|icon| icon.key)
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
        if let Some(slot) = self.slot.as_mut().filter(|slot| slot.page == old) {
            slot.page = new;
        }
        // The ones that closed beside it come back beside it.
        for was in self.hidden.iter_mut().map(|hidden| &mut hidden.was).chain(&mut self.closed) {
            for number in was.between.iter_mut().filter(|number| **number == Some(old)) {
                *number = Some(new);
            }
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

    /// The Terminals that are there: a row key that one of them took moves on.
    pub fn retain(&mut self, there: impl Fn(u32) -> bool) {
        for i in 0..self.pages.len() {
            if there(self.pages[i].key) {
                self.pages[i].key = self.free_key(&there);
            }
        }
    }

    /// How the browser of the strip `strip` stands.
    pub fn stand(&self, strip: &str) -> Stand {
        self.stands.iter().find(|(of, _)| of == strip).map(|(_, stand)| *stand).unwrap_or_default()
    }

    pub fn set_stand(&mut self, strip: &str, stand: Stand) {
        self.stands.retain(|(of, _)| of != strip);
        if stand != Stand::default() {
            self.stands.push((strip.to_owned(), stand));
        }
    }

    /// Moves the divider between the browser and the sessions beside it a
    /// little to `side`: whether there is one that goes that way.
    pub fn nudge(&mut self, strip: &str, side: Side) -> bool {
        let across = matches!(side, Side::Left | Side::Right);
        let Some(slot) = self.slot.filter(|slot| slot.side.is_some() && slot.across() == across) else { return false };
        let d = slot.divider;
        let share = slot.share(f64::from(d.x) + f64::from(d.width) / 2.0, f64::from(d.y) + f64::from(d.height) / 2.0);
        let share = (share + if Some(side) == slot.side { -0.05 } else { 0.05 }).clamp(0.1, 0.9);
        self.set_stand(strip, Stand { share, ..self.stand(strip) });
        true
    }

    /// Puts the divider where the pointer is, or in the middle.
    pub fn resize(&mut self, strip: &str, slot: Slot, point: Option<(f64, f64)>) {
        let share = point.map_or(0.5, |(x, y)| slot.share(x, y).clamp(0.1, 0.9));
        self.set_stand(strip, Stand { share, ..self.stand(strip) });
    }

    /// The browser with the page of row key `key`, over all of `area`.
    pub fn alone(&mut self, key: u32, area: Rect, head: i32) {
        self.slot = self.page(key).map(|page| Slot::alone(page, key, area, head));
    }

    /// The same beside the sessions, whose room `area` is cut to: whether both
    /// have room.
    pub fn beside(&mut self, key: u32, stand: Stand, area: &mut Rect, scale: f64, gap: i32, head: i32) -> bool {
        self.slot = self.cut_for(key, stand, area, scale, gap, head);
        self.slot.is_some()
    }

    /// Where it would be then.
    pub fn cut_for(&self, key: u32, stand: Stand, area: &mut Rect, scale: f64, gap: i32, head: i32) -> Option<Slot> {
        self.page(key).and_then(|page| cut(Slot::alone(page, key, *area, head), stand, area, scale, gap))
    }

    /// A page that elements are pointed at in has a line `high` under the head
    /// that says so, where it is more than three such lines high; and so has
    /// one of another computer that is `lost`.
    pub fn notice_lines(&mut self, high: i32, lost: bool) {
        let Some(slot) = &mut self.slot else { return };
        let says = self.pages.iter().any(|page| page.key == slot.key && (page.state.pointing || lost && page.state.computer().is_some()));
        slot.notice = if says && slot.frame.height - slot.head > 3 * high { high } else { 0 };
    }

    /// Rounds the page where it reaches the bottom corners of `area`.
    pub fn round(&mut self, area: Rect) {
        let bottom = area.y + area.height;
        if let Some(slot) = &mut self.slot {
            let r = slot.page_rect();
            let low = r.y + r.height == bottom;
            slot.corners = u8::from(low && r.x == area.x) | (u8::from(low && r.x + r.width == area.x + area.width) << 1);
        }
    }

    /// Every page with its row key, its workspace and the Terminal it was
    /// opened from, also those closed that can still come back.
    pub fn all(&self) -> impl Iterator<Item = (u32, Option<&str>, u32)> {
        let hidden = self.hidden.iter().map(|hidden| &hidden.page);
        self.pages.iter().chain(hidden).map(|page| (page.key, page.workspace.as_deref(), page.opener))
    }

    /// Takes out the pages that go to another window, and copies how the
    /// browsers of `strips` stand, which they are of.
    pub fn part(&mut self, goes: &super::sidebar::Goes, strips: &[String]) -> Part {
        // Each list has those that other windows show by itself.
        self.pages.retain(|page| page.there.is_none() || !goes.has(page.key));
        self.theirs.clear();
        let part = Part {
            pages: self.pages.extract_if(.., |page| goes.has(page.key)).collect(),
            hidden: self.hidden.extract_if(.., |hidden| goes.has(hidden.page.key)).collect(),
            closed: self.closed.extract_if(.., |was| was.workspace.as_deref().is_some_and(|workspace| goes.workspace(workspace))).collect(),
            closing: None,
            stands: self.stands.iter().filter(|(strip, _)| strips.contains(strip)).cloned().collect(),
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
        let Part { mut pages, mut hidden, closed, closing, stands } = part;
        let coming: Vec<u32> = pages.iter().chain(hidden.iter().map(|hidden| &hidden.page)).map(|page| page.key).collect();
        let mut turned: Vec<(u32, u32)> = Vec::new();
        for page in pages.iter_mut().chain(hidden.iter_mut().map(|hidden| &mut hidden.page)) {
            if used(page.key) || self.all().any(|(key, ..)| key == page.key) {
                let now = self.free_key(|key| used(key) || coming.contains(&key) || turned.iter().any(|(_, now)| *now == key));
                turned.push((page.key, now));
                page.key = now;
            }
        }
        self.clock = pages.iter().map(|page| page.used).fold(self.clock, u64::max);
        self.pages.extend(pages);
        self.hidden.extend(hidden);
        self.news = true;
        closed.into_iter().for_each(|was| self.remember(was));
        self.closing = closing.or(self.closing);
        for (strip, stand) in stands {
            self.set_stand(&strip, stand);
        }
        turned
    }

    /// Whether the window shows any page now.
    pub fn in_sight(&self) -> bool {
        self.sent.is_some()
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
        for Floats { at, round } in floats.iter().filter(|float| self.sent.is_some_and(|slot| slot.met_by(float.at))) {
            let _ = write!(over, " {},{},{},{},{}", pt(at.x), pt(at.y), pt(at.width), pt(at.height), pt(*round));
        }
        over
    }

    /// Whether a page stands where `r` is.
    pub fn meets(&self, r: Rect) -> bool {
        self.slot.is_some_and(|slot| slot.met_by(r))
    }

    // No messages, string formatting or allocations on ordinary keystrokes.
    // Nothing is drawn over a page: one that `card` stands on begins under it.
    pub fn sync(&mut self, view: View, covered: bool, card: Option<Rect>, scale: f64, dragging: bool) {
        let dragging = dragging && self.slot.is_some();
        if self.dragging != dragging {
            let _ = view.browser(if dragging { "drag-on" } else { "drag-off" });
            self.dragging = dragging;
        }
        self.covered = covered;
        let slot = self.slot.filter(|_| !covered).map(|slot| match card.filter(|card| slot.met_by(*card)) {
            Some(card) => slot.under(card, scale),
            None => slot,
        });
        if self.sent == slot && (slot.is_none() || self.scale == scale) {
            return;
        }
        let mut layout = String::from("layout");
        if let Some(slot) = slot {
            let Rect { x, y, width, height } = slot.page_rect();
            let pt = |n| (f64::from(n) / scale).round() as i32;
            let _ = write!(layout, " {},{},{},{},{},{}", slot.page, pt(x), pt(y), pt(x + width) - pt(x), pt(y + height) - pt(y), slot.corners);
        }
        if view.browser(&layout).is_ok() {
            // An overlay or another workspace can take the keys away.
            // Give them back to the page in front.
            if self.sent.is_none()
                && let Some(number) = self.active
                && slot.is_some_and(|slot| slot.page == number)
            {
                let _ = view.browser(&format!("focus {number}"));
            }
            (self.sent, self.scale) = (slot, scale);
        }
    }
}

/// The least the browser and the sessions beside it have, in points: across,
/// and one over the other.
const LEAST: [(f64, f64); 2] = [(340., 220.), (218., 120.)];

/// Whether `area` has room for both beside each other, and one over the other.
pub fn fits(area: Rect, scale: f64, gap: i32) -> (bool, bool) {
    let [across, down] = LEAST.map(|(web, rest)| ((web * scale).round() + (rest * scale).round()) as i32 + gap);
    (area.width >= across, area.height >= down)
}

/// Cuts the browser's room out of `area`, where the sessions stand beside it:
/// on its side if both fit, across the other way if not. None where neither
/// way has room for both.
fn cut(slot: Slot, stand: Stand, area: &mut Rect, scale: f64, gap: i32) -> Option<Slot> {
    let px = |n: f64| (n * scale).round() as i32;
    let parent = *area;
    let (can_row, can_stack) = fits(parent, scale, gap);
    let side = match stand.side {
        Some(side @ (Side::Left | Side::Right)) if can_row => side,
        Some(side @ (Side::Up | Side::Down)) if can_stack => side,
        _ if can_row && (parent.width >= px(760.) || !can_stack) => Side::Right,
        _ if can_stack => Side::Down,
        _ => return None,
    };
    let across = matches!(side, Side::Left | Side::Right);
    let (min_web, least) = LEAST[usize::from(!across)];
    let (min_web, least) = (px(min_web), px(least));
    let (start, size) = if across { (parent.x, parent.width) } else { (parent.y, parent.height) };
    let room = size - gap;
    let web = crate::between((f64::from(room) * stand.share).round() as i32, min_web, (room - least).max(min_web));
    let rest = room - web;
    let (a, b, d) = if matches!(side, Side::Left | Side::Up) { (start, start + web + gap, start + web) } else { (start + rest + gap, start, start + rest) };
    let slice = |pos, length| if across { Rect { x: pos, width: length, ..parent } } else { Rect { y: pos, height: length, ..parent } };
    *area = slice(b, rest);
    Some(Slot { side: Some(side), frame: slice(a, web), divider: slice(d, gap), ..slot })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(numbers: &[u32]) -> Browsers {
        let mut browsers = Browsers::default();
        for &n in numbers {
            browsers.open(n, 1, Some("orbit".into()), Place::Last, |_| false);
        }
        browsers
    }

    /// The browser's numbers of its pages, in the order of their tabs.
    fn order(browsers: &Browsers) -> Vec<u32> {
        browsers.keys().filter_map(|key| browsers.page(key)).collect()
    }

    #[test]
    fn a_page_has_a_row_key_no_terminal_has_and_keeps_its_place() {
        let mut browsers = Browsers::default();
        let key = browsers.open(700, 3, None, Place::Last, |id| id == u32::MAX);
        assert_ne!(key, u32::MAX);
        assert_eq!((browsers.page(key), browsers.key(700)), (Some(700), Some(key)));
        browsers.open(701, 3, None, Place::Last, |_| false);
        // Told again, it stays where it is.
        assert_eq!(browsers.open(700, 9, None, Place::Last, |_| false), key);
        assert_eq!(order(&browsers), [700, 701]);
        browsers.set_title(700, "\u{202e}\nDocs\t", None);
        assert_eq!(browsers.title(key), Some("Docs"));
        browsers.set_title(700, "  ", None);
        assert_eq!(browsers.title(key), Some("New Page"));
    }

    #[test]
    fn a_page_goes_before_or_after_another_or_last() {
        let mut browsers = pages(&[10, 11, 12]);
        let key = |browsers: &Browsers, number| browsers.key(number).unwrap();
        browsers.open(13, 1, None, Place::After(key(&browsers, 10)), |_| false);
        assert_eq!(order(&browsers), [10, 13, 11, 12]);
        browsers.put(12, Place::Before(key(&browsers, 10)));
        assert_eq!(order(&browsers), [12, 10, 13, 11]);
        browsers.put(10, Place::Last);
        assert_eq!(order(&browsers), [12, 13, 11, 10]);
        browsers.put(12, Place::After(key(&browsers, 11)));
        assert_eq!(order(&browsers), [13, 11, 12, 10]);
        // Beside itself it stays, and beside one that is gone it goes last.
        browsers.put(11, Place::After(key(&browsers, 11)));
        browsers.put(11, Place::Before(key(&browsers, 11)));
        assert_eq!(order(&browsers), [13, 11, 12, 10]);
        browsers.put(13, Place::After(4));
        assert_eq!(order(&browsers), [11, 12, 10, 13]);
    }

    /// A page that comes from another window with a row key in use here gets
    /// one that no page has, nor one that comes with it and keeps its own.
    #[test]
    fn every_page_has_a_row_key_of_its_own_as_those_of_another_window_come() {
        let mut there = pages(&[701, 702]);
        there.close(701);
        there.open(703, 1, Some("orbit".into()), Place::Last, |_| false);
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
        let slot = |frame: Rect| Slot::alone(700, 1, frame, 40);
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
        let slot = |frame: Rect| Slot::alone(700, 1, frame, 0);
        let mut browsers = pages(&[700]);
        let (menu, beside) = (Floats { at: rect(900, 60, 401, 300), round: 20 }, Floats { at: rect(10, 60, 100, 300), round: 0 });
        assert_eq!(browsers.over_them(&[menu], true, 2.), "over 0", "no page is in sight");
        browsers.sent = Some(slot(rect(200, 40, 1000, 800)));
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
    fn a_page_outlives_its_terminal_and_a_row_key_that_a_terminal_takes_moves_on() {
        let mut browsers = pages(&[10, 11]);
        let first = browsers.key(10).unwrap();
        browsers.retain(|_| false);
        assert_eq!((browsers.key(10), order(&browsers)), (Some(first), vec![10, 11]));
        // A Core number that reaches a row key moves the key on.
        browsers.retain(|id| id == first || id == 4);
        assert_ne!(browsers.key(10), Some(first));
        assert_eq!(order(&browsers), [10, 11]);
    }

    #[test]
    fn a_page_closed_a_moment_ago_comes_back_to_its_own_place() {
        let mut browsers = pages(&[10, 11, 12]);
        let second = browsers.key(11).unwrap();
        browsers.show(11);
        browsers.hide(11);
        assert_eq!((browsers.key(11), browsers.active, browsers.hides(11)), (None, None, true));
        assert_eq!(order(&browsers), [10, 12]);
        // No other page takes its key in the meantime.
        let new = browsers.open(13, 1, None, Place::Last, |_| false);
        assert_ne!(new, second);
        assert_eq!(browsers.show_again(11, |_| false), Some(second));
        assert_eq!((order(&browsers), browsers.hides(11)), (vec![10, 11, 12, 13], false));
        // The one before it moved: it stays with that one. Without that, it
        // comes right before the one that was after it, and without either
        // where it was among all.
        browsers.hide(11);
        browsers.put(10, Place::Last);
        browsers.show_again(11, |_| false);
        assert_eq!(order(&browsers), [12, 13, 10, 11]);
        browsers.hide(13);
        browsers.close(12);
        browsers.show_again(13, |_| false);
        assert_eq!(order(&browsers), [13, 10, 11]);
        browsers.hide(10);
        browsers.close(11);
        browsers.close(13);
        browsers.show_again(10, |_| false);
        assert_eq!(order(&browsers), [10]);
        // Gone while it was out of sight, it opens again between the same two.
        let mut browsers = pages(&[10, 11, 12]);
        browsers.hide(11);
        assert!(browsers.gone(11) && !browsers.gone(11));
        let was = browsers.recall(11).unwrap();
        assert_eq!((was.workspace.as_deref(), was.opener, browsers.recall(11)), (Some("orbit"), 1, None));
        browsers.open(21, 1, None, Place::Last, |_| false);
        browsers.put_back(21, &was);
        assert_eq!(order(&browsers), [10, 21, 12]);
        assert_eq!((browsers.hides(11), browsers.show_again(11, |_| false)), (false, None));
    }

    /// The browser closes with all its pages, and with Undo they are there as
    /// they were: the last one that went comes back first.
    #[test]
    fn pages_that_close_together_come_back_in_their_order() {
        let mut browsers = pages(&[9, 10, 11, 12]);
        for number in [10, 11, 12] {
            browsers.hide(number);
        }
        // One beside them opens again in another profile meanwhile.
        browsers.renumber(9, 90);
        for number in [12, 11, 10] {
            browsers.show_again(number, |_| false);
        }
        assert_eq!(order(&browsers), [90, 10, 11, 12]);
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
    fn beside_the_sessions_both_keep_their_least_on_every_side() {
        let mut browsers = pages(&[10]);
        let key = browsers.key(10).unwrap();
        for side in [Side::Left, Side::Right, Side::Up, Side::Down] {
            for share in [-1.0, 0.5, 2.0] {
                let mut rest = Rect { x: 400, y: 655, width: 1801, height: 1207 };
                let full = rest;
                assert!(browsers.beside(key, Stand { beside: true, side: Some(side), share }, &mut rest, 2.0, 16, 72));
                let slot = browsers.slot.unwrap();
                assert_eq!(slot.side, Some(side));
                let (web, d) = (slot.frame, slot.divider);
                let area = |r: Rect| r.width * r.height;
                assert_eq!(area(rest) + area(web) + area(d), area(full));
                assert!(rest.width >= 440 && rest.height >= 240 && web.width >= 680 && web.height >= 436);
                let overlap = |a: Rect, b: Rect| a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
                assert!(!overlap(rest, web) && !overlap(d, rest) && !overlap(d, web));
                let ratio = slot.share(f64::from(d.x + d.width / 2), f64::from(d.y + d.height / 2));
                assert!((ratio - f64::from(area(web)) / f64::from(area(web) + area(rest))).abs() < 0.001);
                assert_eq!(slot.page_rect(), Rect { y: web.y + 72, height: web.height - 72, ..web });
            }
        }
    }

    #[test]
    fn a_narrow_window_stacks_the_browser_and_a_tiny_one_has_no_room_beside() {
        let mut browsers = pages(&[10]);
        let key = browsers.key(10).unwrap();
        let mut stands = |width, height, side| {
            let mut rest = Rect { width, height, ..Rect::default() };
            let fits = browsers.beside(key, Stand { beside: true, side, share: 0.5 }, &mut rest, 1.0, 8, 36);
            (browsers.slot.filter(|_| fits).and_then(|slot| slot.side), rest.width, rest.height)
        };
        assert_eq!(stands(300, 670, None), (Some(Side::Down), 300, 331));
        // Not wide, it goes below; put on a side, it stays where both fit.
        assert_eq!(stands(650, 670, None), (Some(Side::Down), 650, 331));
        assert_eq!(stands(650, 670, Some(Side::Right)), (Some(Side::Right), 302, 670));
        assert_eq!(stands(1000, 670, None), (Some(Side::Right), 496, 670));
        assert_eq!(stands(400, 670, Some(Side::Left)), (Some(Side::Down), 400, 331));
        // Where neither way has room for both, nothing is cut.
        assert_eq!(stands(200, 150, Some(Side::Right)), (None, 200, 150));
        assert!(browsers.slot.is_none());
        browsers.alone(key, Rect { width: 200, height: 150, ..Rect::default() }, 36);
        assert!(browsers.slot.is_some_and(|slot| !slot.grabbed(1., 1., 1.) && slot.page_rect().height == 114));
    }

    /// How the browser of each project stands is kept for that project, and
    /// its divider with it.
    #[test]
    fn each_project_keeps_how_its_browser_stands() {
        let mut browsers = pages(&[10]);
        let key = browsers.key(10).unwrap();
        assert_eq!(browsers.stand("orbit"), Stand::default());
        assert!(!browsers.nudge("orbit", Side::Left), "it is a tab");
        let beside = Stand { beside: true, side: Some(Side::Right), share: 0.5 };
        browsers.set_stand("orbit", beside);
        browsers.beside(key, beside, &mut Rect { width: 1200, height: 800, ..Rect::default() }, 1.0, 8, 36);
        assert!(browsers.nudge("orbit", Side::Left) && !browsers.nudge("orbit", Side::Up));
        assert!((browsers.stand("orbit").share - 0.55).abs() < 0.001);
        browsers.resize("orbit", browsers.slot.unwrap(), Some((300., 10.)));
        assert!((browsers.stand("orbit").share - 0.748).abs() < 0.01);
        browsers.resize("orbit", browsers.slot.unwrap(), None);
        assert_eq!((browsers.stand("orbit"), browsers.stand("notes")), (beside, Stand::default()));
    }
}
