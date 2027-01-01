//! The browser's profiles, cookies brought from the person's own browsers,
//! elements of a page sent to an agent and what a page's tab tells of it,
//! in the window. The profiles are this App's, kept in a file beside its
//! restore file and told to the browser whenever they or the projects'
//! Terminals change; reading another browser's cookies runs off the
//! window's thread and comes back with a wake.
use super::*;
use super::confirm::Matter;
use super::menu::{COMMAND, Menu, Offer, SHIFTED};
use std::cell::RefCell;
use std::fmt::Write as _;
use crate::app::browser_elements::{self, Destination, ElementsCard};
use crate::app::browser_page::{self, BrowserPage, Facts, Step};
use crate::app::browser_pane::number_there;
use crate::app::browser_profiles::{DEFAULT, PRIVATE, Profiles, computer_of, said, there};
use crate::app::shown;
use crate::app::question::{Question, Tone, Words};
use crate::app::icons::Icon;
use crate::app::sidebar::{Button, Opening};
use crate::app::talk::{Fill, Quote};
use crate::cookies::{self, Failure, Site, Source};

/// What the browser tells of a page beyond `pages::told`, as `browser/Page.h`
/// numbers it.
pub(super) mod news {
    /// Its profile, its sound, its errors or its elements changed.
    pub const STATE: u32 = 9;
    /// Its elements changed, or pointing at them began or ended.
    pub const ELEMENTS: u32 = 10;
    /// Cookies were given to a profile: told with page 0.
    pub const IMPORTED: u32 = 11;
}

/// What reading another browser came to.
enum Job {
    Found(Vec<Source>),
    Sites(usize, Result<(Vec<Site>, bool), Failure>),
    /// The words the browser is given, and the cookies left out with
    /// their sites.
    Read(Result<(String, usize, Vec<String>), Failure>),
}

/// Elements on their way to an agent: its Terminal, what is written, the
/// pictures, whether its chat takes them, and since when.
/// A project's root and its name.
type Named = (String, String);

struct Delivery {
    terminal: u32,
    text: String,
    since: Instant,
}

thread_local! {
    /// What the browser was told of the profiles last, by whichever window:
    /// one that hears of a Terminal later than another tells it nothing old.
    static TOLD: RefCell<String> = RefCell::default();
}

#[derive(Default)]
pub(super) struct BrowserMore {
    profiles: Option<Profiles>,
    /// How often they had been kept as it took them from another window.
    kept: usize,
    /// What the browser says it can do, asked once.
    features: Option<String>,
    /// What this window had it told of the profiles last.
    sent: String,
    page: Option<BrowserPage>,
    jobs: Option<mpsc::Receiver<Job>>,
    /// Set when what the job reads is no longer wanted: the sheet closed,
    /// or another job took its place.
    stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    elements: Option<ElementsCard>,
    /// Those of pages from another window that one does not look at here
    /// yet: each is open again once its page is in front.
    waiting: Vec<ElementsCard>,
    delivery: Option<Delivery>,
    /// The cookies of an import left out as they were read, and their
    /// sites.
    skipped: (usize, Vec<String>),
    /// The pictures handed to agents more than a day ago were let go of,
    /// once at the start.
    swept: bool,
    /// What other computers were asked of their profiles.
    pub(super) asking: Vec<super::profiles_there::Asking>,
    pub(super) switching: super::page_profile::Switching,
}

/// What goes to another window with a page or an agent: the elements picked on
/// the page with their notes, and those on their way to the agent.
#[derive(Default)]
pub(super) struct Picked {
    elements: Vec<ElementsCard>,
    delivery: Option<Delivery>,
}

/// The accounts of the agents that a computer's list tells: those that are
/// hidden from pickers are not offered here either.
pub(super) fn accounts_of(bar: &Bar) -> Vec<browser_page::Account> {
    let listed = bar.projects.profiles.iter().flatten().filter(|account| !account.hidden);
    listed.map(|account| browser_page::Account { key: account.id.clone(), title: account.title.clone(), mark: Icon::agent(account.agent.name()) }).collect()
}

impl BrowserMore {
    /// Takes it out; `pages` are the browser's numbers of those that go.
    pub(super) fn part(&mut self, goes: &sidebar::Goes, pages: &[u32]) -> Picked {
        let its = |card: &mut ElementsCard| pages.contains(&card.page);
        let open = self.elements.take_if(its);
        Picked { elements: open.into_iter().chain(self.waiting.extract_if(.., its)).collect(), delivery: self.delivery.take_if(|delivery| goes.has(delivery.terminal)) }
    }

    pub(super) fn join(&mut self, part: Picked) {
        let Picked { elements, delivery } = part;
        self.waiting.extend(elements);
        self.delivery = delivery.or(self.delivery.take());
    }
}

/// What a menu of the browser's chose.
#[derive(Clone, Debug)]
pub(super) enum Do {
    /// A page opens again in a profile, by its number and the profile's id.
    Move(u32, String),
    /// The same in a new one of a computer, `""` for this one.
    New(u32, String),
    /// The profiles of a computer change by the words of a request
    /// (`browser_profiles::asked`).
    Change(String, Vec<String>),
    /// A profile of another browser of the person's, by its place in the list
    /// read last, for a page, as one of a computer.
    Bring(usize, u32, String),
    /// Its sign-ins once more, for the profile a page is in.
    Again(u32, String),
    /// Settings, at a profile.
    Settings(String),
    /// A project's profile, by its root: on or off.
    Project(String, String, bool),
    /// Whether the pages of an agent's account always open in the profile that
    /// Settings shows.
    Opens(String, bool),
    /// Where elements go: a Terminal, and whether as a chat.
    Destination(u32, bool),
    /// The card of a page's elements, by its number.
    Elements(u32),
    /// The menu of a project's browser profile, by its root.
    ProjectProfiles(String),
    /// New Profile, from the Browser page's "…" where its head had no
    /// room for it.
    NewProfile,
    /// What the menu of a profile's row there does, by its id: as the
    /// button of its page.
    Row(String, browser_page::Spot),
    /// The browser of the project in front stands beside the session, or in
    /// its own tab again.
    Stand(bool),
    /// It fills the window, or goes back to its place.
    Fill,
    /// It closes with its pages.
    Close,
}

/// The questions before a profile's data goes, and before what a browser of
/// the person's keeps is copied into one.
pub(super) enum Asked {
    Clear(String),
    Delete(String),
    Bring(Box<super::page_profile::Bring>),
}

impl Viewer {
    /// Whether the browser here can do `word`: that of each system says what it
    /// can.
    pub(super) fn browser_can(&mut self, view: View, word: &str) -> bool {
        self.has_browser() && self.browser_knows(view, word)
    }

    /// The same, whichever computer is in front.
    pub(super) fn browser_knows(&mut self, view: View, word: &str) -> bool {
        if !self.browser_there() {
            return false;
        }
        if self.browser_more.features.is_none() {
            let said = self.browser(view, "features").unwrap_or_default();
            self.browser_more.features = Some(said);
        }
        self.browser_more.features.as_deref().is_some_and(|said| said.split(' ').any(|w| w == word))
    }

    /// Has the browser take cookies, as `import_words` writes them: it tells
    /// once it has them. Else why it does not.
    pub(super) fn give_cookies(&mut self, view: View, words: &str) -> Result<(), String> {
        match self.browser(view, &format!("cookies {words}")) {
            Ok(said) if said == "ok" => Ok(()),
            Ok(why) | Err(why) => Err(if why.is_empty() { "The browser did not start.".into() } else { why }),
        }
    }

    pub(super) fn browser_profiles(&mut self) -> &mut Profiles {
        if let Some(kept) = Profiles::kept_since(&mut self.browser_more.kept) {
            self.browser_more.profiles = Some(kept);
        }
        self.browser_more.profiles.get_or_insert_with(|| {
            // A test keeps its own, as it keeps its own restore file.
            if self.control && std::env::var_os("MOONSHIP_RESTORE").is_none() {
                Profiles::read("")
            } else {
                Profiles::load()
            }
        })
    }

    /// They as their file says them now, to be changed: a phone or a window of
    /// another computer may have changed them meanwhile.
    pub(super) fn own_profiles(&mut self, view: View) -> &mut Profiles {
        if let Some(new) = self.browser_profiles().look_again() {
            self.take_up_profiles(view, &new);
        }
        self.browser_profiles()
    }

    /// What was changed from elsewhere holds in every window here from now on:
    /// the pages of a profile that somebody removed close, and so do those of a
    /// computer. One that is only not there any more, nobody removed.
    fn take_up_profiles(&mut self, view: View, new: &Profiles) {
        let was = self.browser_profiles();
        let gone: Vec<String> = was.ids().into_iter().filter(|id| new.was_removed(id)).collect();
        let left: Vec<String> = was.computers.iter().map(|computer| computer.name.clone()).filter(|name| new.computers.iter().all(|computer| computer.name != *name)).collect();
        new.share();
        for id in gone {
            self.close_pages_in(view, &id);
        }
        for computer in left {
            self.browser_goes(view, &computer);
        }
        windows::wake_all();
    }

    /// The pages of a profile that is gone close, whatever their sites say.
    pub(super) fn close_pages_in(&mut self, view: View, profile: &str) {
        self.with_pages_in(view, profile, |there, view, page, _| {
            let _ = there.browser(view, &format!("drop {page}"));
        });
    }

    /// This computer's name, as projects' profiles are kept by it: the
    /// browser is this computer's alone.
    fn here(&self) -> String {
        "local".to_owned()
    }

    /// Tells the browser the profiles and each Terminal's project's, when
    /// that changed: before a page opens, and as the projects change. There
    /// is one browser for all windows: one without this computer's list
    /// leaves that to those that have it.
    pub(super) fn sync_browser_profiles(&mut self, view: View) {
        self.name_page_profiles(view);
        // As long as nobody knows them it is told nothing.
        if !self.browser_knows(view, "profiles") || self.browser_profiles().stand().is_err() {
            return;
        }
        let here = self.here();
        let mut terminals = Vec::new();
        let _ = self.browser_profiles();
        let bar = self.local_bar().map(|(_, bar)| bar);
        let listed = bar.is_some();
        if let Some(bar) = bar {
            let profiles = self.browser_more.profiles.as_ref();
            for id in bar.ids() {
                if let Some(ws) = bar.workspace_of(id)
                    && let Some(profile) = profiles.and_then(|p| p.of_project(&here, &ws.root))
                {
                    terminals.push((id, profile.to_owned()));
                }
            }
        }
        let words = self.browser_profiles().words(&terminals);
        if !listed || words == self.browser_more.sent {
            return;
        }
        if TOLD.with_borrow(|told| *told != words) {
            let Ok(left) = self.browser(view, &format!("profiles {words}")) else { return };
            TOLD.set(words.clone());
            self.forget_removed(&left);
        }
        self.browser_more.sent = words;
    }

    /// Folders removed from disk are no longer to remove.
    pub(super) fn forget_removed(&mut self, left: &str) {
        let left: Vec<&str> = left.lines().collect();
        let profiles = self.browser_profiles();
        let before = profiles.gone.len();
        profiles.gone.retain(|folder| left.contains(&folder.as_str()));
        if profiles.gone.len() != before {
            // Else they are told once more, and are not there.
            let _ = profiles.save();
        }
    }

    /// Keeps the profiles and tells the browser. Where they cannot be kept they
    /// are as they were, and this says why.
    pub(super) fn keep_profiles(&mut self, view: View) -> Result<(), String> {
        let kept = self.browser_profiles().save();
        self.sync_browser_profiles(view);
        view.request_frame();
        kept
    }

    /// The same of what a person did, who reads why it was not kept. Whether it
    /// was.
    pub(super) fn keeps_profiles(&mut self, view: View) -> bool {
        let kept = self.keep_profiles(view);
        kept.map_err(|why| self.profiles_unkept(view, why)).is_ok()
    }

    /// Says why, on the Browser page where that shows.
    fn profiles_unkept(&mut self, view: View, why: String) {
        let Some(mut page) = self.browser_more.page.take() else { return self.toast_failed(view, why) };
        page.refuse(self.browser_profiles(), why);
        self.browser_more.page = Some(page);
        view.request_frame();
    }

    /// Asks what holds of a page beside its title.
    pub(super) fn ask_page_state(&mut self, view: View, number: u32) {
        if number_there(number).is_some() || !["profiles", "computers"].iter().any(|word| self.browser_knows(view, word)) {
            return;
        }
        let Ok(words) = self.browser(view, &format!("state {number}")) else { return };
        let (size, scale) = (self.size, self.glyphs.scale);
        if let Some(bar) = self.page_bar(number)
            && bar.browsers.set_state(number, &words)
        {
            bar.lay_out(size, scale);
            view.request_frame();
        }
    }

    /// What the browser told of a page that `pages` does not take: whether
    /// it was this.
    pub(super) fn browser_news(&mut self, view: View, number: u32, what: u32) -> bool {
        match what {
            news::STATE => {
                let pointing = self.bar.as_ref().and_then(|bar| bar.browsers.key(number)).and_then(|key| self.bar.as_ref()?.browsers.state(key)).is_some_and(|state| state.pointing);
                self.ask_page_state(view, number);
                let state = self.bar.as_ref().and_then(|bar| bar.browsers.key(number)).and_then(|key| self.bar.as_ref()?.browsers.state(key).cloned());
                // Pointing ended with elements kept, or left out: the card
                // to send them, or to say what was left out.
                if pointing && state.as_ref().is_some_and(|state| !state.pointing && (state.elements > 0 || state.dropped > 0)) {
                    self.open_elements(view, number);
                }
                true
            }
            news::ELEMENTS => {
                self.ask_page_state(view, number);
                let state = self.bar.as_ref().and_then(|bar| bar.browsers.key(number)).and_then(|key| self.bar.as_ref()?.browsers.state(key).cloned());
                match &mut self.browser_more.elements {
                    Some(card) if card.page == number => {
                        let words = self.browser(view, &format!("elements {number}")).unwrap_or_default();
                        if let Some(card) = &mut self.browser_more.elements {
                            card.update(browser_elements::read(&words));
                            card.dropped = state.as_ref().map_or(card.dropped, |state| state.dropped);
                        }
                        view.request_frame();
                    }
                    _ if state.as_ref().is_some_and(|state| !state.pointing && (state.elements > 0 || state.dropped > 0)) && self.browser_more.page.is_none() => {
                        self.open_elements(view, number);
                    }
                    _ => {}
                }
                true
            }
            news::IMPORTED => {
                self.imported(view);
                true
            }
            _ => false,
        }
    }

    /// The browser's commands of the menu bar that this part adds.
    pub(super) fn browser_more_command(&mut self, view: View, command: Command) {
        match command {
            Command::BrowserProfiles => self.open_browser_page(view, None, false),
            Command::ImportCookies => {
                let profile = self.profile_in_front();
                self.open_browser_page(view, profile, true);
            }
            Command::PrivateBrowser => {
                if !self.browser_can(view, "profiles") {
                    return self.does_not_fit(view, command);
                }
                let Some(bar) = &self.bar else { return };
                let here = bar.selection().unwrap_or(0);
                let from = bar.browsers.opener(here).unwrap_or(here);
                // It goes out from the computer whose workspace it is in.
                let computer = if self.browses_there() { self.connection.name().to_owned() } else { String::new() };
                let opened = self.opens_page_in(view, &said(&computer, PRIVATE), from, None).and_then(|words| self.browser(view, &words));
                match opened.map(|number| number.trim().parse()) {
                    Ok(Ok(number)) => self.place_page(view, number, here, Opening::Tab),
                    Ok(Err(_)) => {}
                    Err(why) => self.toast_failed(view, why),
                }
            }
            Command::SwitchBrowserProfile => {
                let page = self.bar.as_ref().and_then(|bar| bar.browsers.key(bar.page_in_front()?));
                if !page.is_some_and(|key| self.page_profile_menu(view, key)) {
                    self.does_not_fit(view, command);
                }
            }
            Command::SwitchPageLook => match self.bar.as_ref().and_then(|bar| bar.browsers.key(bar.page_in_front()?)) {
                Some(key) => self.switch_page_look(view, key),
                None => self.does_not_fit(view, command),
            },
            // With a session in front, as after a paste: the page of its
            // browser used last comes to the front to be pointed at.
            Command::PointAtElements => {
                let front = self.bar.as_ref().and_then(Bar::page_in_front);
                let behind = self.bar.as_ref().filter(|_| front.is_none()).and_then(Bar::last_page);
                if let Some(key) = behind.and_then(|page| self.bar.as_ref()?.browsers.key(page)) {
                    self.look_at(view, key);
                }
                if let Some(page) = front.or(behind)
                    && self.browser_can(view, "elements")
                {
                    let _ = self.browser(view, &format!("perform {page} pick-many"));
                }
            }
            _ => {}
        }
    }

    /// The profile of the page in front, or of its project, or where new
    /// pages open.
    fn profile_in_front(&mut self) -> Option<String> {
        let bar = self.bar.as_ref()?;
        let key = bar.selection()?;
        if let Some(state) = bar.browsers.state(key).filter(|state| !state.profile.is_empty() && state.profile != PRIVATE && computer_of(&state.profile).is_none()) {
            return Some(state.profile.clone());
        }
        let root = bar.workspace_of(key).map(|ws| ws.root.clone());
        let here = self.here();
        let profiles = self.browser_profiles();
        root.and_then(|root| profiles.of_project(&here, &root).map(str::to_owned)).or_else(|| Some(profiles.new_pages.clone()))
    }

    /// The Browser Profiles page, on a profile; with its import begun.
    pub(super) fn open_browser_page(&mut self, view: View, profile: Option<String>, import: bool) {
        if !self.main() {
            return self.have_main(view, false, move |main, view| main.open_browser_page(view, profile, import));
        }
        if !self.browser_knows(view, "profiles") {
            return;
        }
        self.sync_browser_profiles(view);
        // Since 0.30 a section of Settings.
        if self.settings_page().is_none_or(|(section, _)| section != crate::app::settings_screen::Section::Browser) {
            self.settings_section(view, "browser");
        }
        self.agent_picker = None;
        self.finding = None;
        self.browser_more.elements = None;
        self.renew_every_profiles(view, Duration::from_secs(5));
        self.browser_more.page = Some(BrowserPage::new(self.browser_profiles(), None));
        self.tell_browser_page();
        let _ = self.browser_profiles();
        let mut outcome = browser_page::Outcome::Stay;
        if let (Some(page), Some(profiles)) = (&mut self.browser_more.page, &self.browser_more.profiles) {
            if let Some(profile) = &profile {
                page.choose(profiles, profile);
            }
            if import {
                outcome = page.start_import();
            }
        }
        self.pressed = None;
        self.forget_pointer(view);
        self.page_outcome(view, outcome);
        view.request_frame();
        self.tend_settings_pages(view);
    }

    /// Has the page know the accounts of this computer's agents, and what the
    /// others said of their profiles.
    fn tell_browser_page(&mut self) {
        if self.browser_more.page.is_none() {
            return;
        }
        let accounts = self.local_bar().map(|(_, bar)| accounts_of(bar)).unwrap_or_default();
        let there = super::profiles_there::all().into_iter().filter_map(|(computer, profiles)| Some(browser_page::There { accounts: accounts_of(self.list_named(&computer)?), computer, profiles }));
        let there = there.collect();
        if let Some(page) = &mut self.browser_more.page {
            page.know(accounts, there);
        }
    }

    /// Has the other computers change what the page says of theirs.
    fn browser_page_asks(&mut self, view: View) {
        let asks = self.browser_more.page.as_mut().map(|page| std::mem::take(&mut page.asks)).unwrap_or_default();
        for (computer, words) in asks {
            self.change_profiles(view, &computer, &words.iter().map(String::as_str).collect::<Vec<_>>(), None);
        }
    }

    /// The same with the name of that profile ready to be typed over.
    pub(super) fn name_profile(&mut self, view: View, profile: String) {
        if !self.main() {
            return self.have_main(view, false, move |main, view| main.name_profile(view, profile));
        }
        self.open_browser_page(view, Some(profile), false);
        if let Some(page) = &mut self.browser_more.page {
            page.name_it();
        }
    }

    /// The page in Settings' Browser section: made where it shows, kept in
    /// its place, put away where Settings shows another.
    pub(super) fn tend_browser_in_settings(&mut self, view: View, wanted: bool, place: Option<crate::app::settings_screen::Place>) {
        self.browser_in_settings();
        match (self.browser_more.page.as_ref().map(|page| page.inside.is_some()), wanted) {
            (None, true) => self.open_browser_page(view, None, false),
            (Some(_), true) => {
                self.tell_browser_page();
                if let Some(mut page) = self.browser_more.page.take() {
                    page.inside = place;
                    page.settle(self.browser_profiles());
                    self.browser_more.page = Some(page);
                }
            }
            (Some(true), false) => {
                let mut profiles = self.own_profiles(view).clone();
                let Some(page) = &mut self.browser_more.page else { return };
                let name = page.title(&profiles, &page.chosen);
                let kept = match page.leave(&mut profiles) {
                    Ok(false) => Ok(()),
                    Ok(true) => {
                        *self.browser_profiles() = profiles;
                        self.keep_profiles(view)
                    }
                    Err(why) => Err(why),
                };
                if let Err(why) = kept {
                    self.toast_failed(view, format!("{name} was not renamed. {why}"));
                }
                self.browser_page_asks(view);
                self.browser_more.page = None;
            }
            _ => {}
        }
    }

    /// Has Settings list the section Browser where there is a browser.
    pub(super) fn browser_in_settings(&mut self) {
        crate::app::settings_screen::BROWSER.store(self.browser_there(), std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether Settings shows the profiles.
    pub(super) fn browser_page_shown(&self) -> bool {
        self.browser_more.page.is_some()
    }

    /// Whether a card of this part is over the window: pages hide under it.
    pub(super) fn browser_card_open(&self) -> bool {
        self.browser_more.page.is_some() || self.browser_more.elements.is_some()
    }

    /// Whether a field of either of its two cards has the keyboard.
    pub(super) fn browser_card_typing(&self) -> bool {
        self.browser_more.page.as_ref().is_some_and(|page| page.typing()) || self.browser_more.elements.as_ref().is_some_and(|card| card.typing())
    }

    fn page_facts<'a>(&'a self, profiles: &'a Profiles, projects: &'a [(String, String)], pages: &'a [(String, usize)], here: &'a str) -> Facts<'a> {
        Facts { profiles, computer: here, projects, pages, imports: self.browser_more.features.as_deref().is_some_and(|f| f.split(' ').any(|w| w == "import")) }
    }

    /// The pages that this window has, whichever computer is in front, each
    /// with the id of its profile.
    pub(super) fn own_pages(&self) -> impl Iterator<Item = (u32, &str)> {
        self.bar.iter().chain(self.fleet.every_bar().map(|(_, _, bar, _)| bar)).flat_map(|bar| bar.browsers.in_profiles())
    }

    fn pages_in(&self, profile: &str) -> Vec<u32> {
        self.own_pages().filter(|(_, of)| *of == profile).map(|(page, _)| page).collect()
    }

    /// Does something with the pages of a profile in every window: there is
    /// one browser, and each window has pages of its own.
    pub(super) fn with_pages_in(&mut self, view: View, profile: &str, act: fn(&mut Viewer, View, u32, &str)) {
        let profile = profile.to_owned();
        let every = move |there: &mut Viewer, view: View| there.pages_in(&profile).into_iter().for_each(|page| act(there, view, page, &profile));
        every(self, view);
        for other in windows::others(view) {
            windows::have(other, every.clone());
        }
    }

    /// The projects of this computer, by their roots and names, and how
    /// many pages each profile has in all windows.
    fn page_lists(&self) -> (Vec<Named>, Vec<(String, usize)>) {
        let mut projects: Vec<(String, String)> = Vec::new();
        let mut pages: Vec<(String, usize)> = Vec::new();
        if let (false, Some(bar)) = (self.connection.remote(), &self.bar) {
            for ws in bar.projects.saved() {
                if !projects.iter().any(|(root, _)| *root == ws.root) {
                    projects.push((ws.root.clone(), ws.project.clone()));
                }
            }
        }
        for profile in self.own_pages().map(|(_, profile)| profile.to_owned()).chain(windows::pages()) {
            match pages.iter_mut().find(|(of, _)| *of == profile) {
                Some((_, n)) => *n += 1,
                None => pages.push((profile, 1)),
            }
        }
        projects.sort_by_key(|(_, name)| name.to_lowercase());
        (projects, pages)
    }

    pub(super) fn browser_more_input(&mut self, view: View, event: &Event) -> bool {
        if matches!(event, Event::Frame | Event::Wake) {
            self.tend_browser_more(view);
            return false;
        }
        // In Settings, Settings gives the page what is pressed in its place.
        if self.browser_more.page.as_ref().is_some_and(|page| page.inside.is_none()) {
            return self.browser_page_input(view, event);
        }
        if self.browser_more.elements.is_some() {
            return self.elements_input(view, event);
        }
        false
    }

    /// What runs on: the profiles told, other browsers read, elements on
    /// their way.
    fn tend_browser_more(&mut self, view: View) {
        if !self.browser_more.swept {
            self.browser_more.swept = true;
            let _ = std::thread::Builder::new().name("handed pictures".into()).spawn(|| browser_elements::forget_old_handed(&std::env::temp_dir()));
        }
        if let Some(new) = self.browser_profiles().renewed() {
            self.take_up_profiles(view, &new);
        }
        self.tend_profiles_there(view);
        self.tend_bringing(view);
        self.sync_browser_profiles(view);
        self.open_waiting_elements(view);
        let scale = self.glyphs.scale;
        if let Some(card) = &mut self.browser_more.elements
            && card.tend(&view.waker(), scale)
        {
            view.request_frame();
        }
        let mut done = Vec::new();
        if let Some(jobs) = &self.browser_more.jobs {
            while let Ok(job) = jobs.try_recv() {
                done.push(job);
            }
        }
        for job in done {
            self.job_done(view, job);
        }
        if let Some(page) = &self.browser_more.page
            && let Some(at) = page.wake_at()
            && at > Instant::now()
        {
            view.waker().wake_after(at - Instant::now() + Duration::from_millis(5));
        }
        self.deliver(view);
    }

    pub(super) fn browser_page_input(&mut self, view: View, event: &Event) -> bool {
        let inside = self.browser_more.page.as_ref().is_some_and(|page| page.inside.is_some());
        match event {
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::CloseTerminal) => {
                    self.close_browser_page(view);
                    return true;
                }
                Some(Command::SelectAll) => {
                    if let Some(page) = &mut self.browser_more.page {
                        page.select_all();
                    }
                    view.request_frame();
                    return true;
                }
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                Some(_) if inside => return false,
                Some(_) => {
                    self.close_browser_page(view);
                    return false;
                }
            },
            Event::Copy if self.browser_more.page.as_ref().is_some_and(|page| page.typing()) => {
                if let Some(words) = self.browser_more.page.as_mut().and_then(BrowserPage::selected) {
                    let _ = view.set_pasteboard_text(&words);
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.private_pasteboard_text().unwrap_or_default());
                }
                return true;
            }
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Left => {}
            _ => return false,
        }
        // What it changes it changes as the file says it now.
        if matches!(event, Event::Key(_)) || matches!(event, Event::Mouse(mouse) if matches!(mouse.kind, MouseKind::Down | MouseKind::Up)) {
            let _ = self.own_profiles(view);
        }
        let (size, scale) = (self.size, self.glyphs.scale);
        self.with_browser_page(view, |page, profiles, facts| page.input(view, event, profiles, facts, size, scale));
        true
    }

    /// Has the page do something with the profiles, and does what comes of it.
    fn with_browser_page(&mut self, view: View, act: impl FnOnce(&mut BrowserPage, &mut Profiles, &Facts) -> browser_page::Outcome) {
        let (projects, pages) = self.page_lists();
        let here = self.here();
        let imports = self.browser_more.features.as_deref().is_some_and(|f| f.split(' ').any(|w| w == "import"));
        let mut profiles = std::mem::take(self.browser_profiles());
        let outcome = {
            let snapshot = profiles.clone();
            let facts = Facts { profiles: &snapshot, computer: &here, projects: &projects, pages: &pages, imports };
            self.browser_more.page.as_mut().map_or(browser_page::Outcome::Stay, |page| act(page, &mut profiles, &facts))
        };
        *self.browser_profiles() = profiles;
        self.browser_page_asks(view);
        self.page_outcome(view, outcome);
        view.request_frame();
    }

    fn page_outcome(&mut self, view: View, outcome: browser_page::Outcome) {
        use browser_page::Outcome;
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_browser_page(view),
            Outcome::Changed => {
                self.keeps_profiles(view);
            }
            Outcome::ProjectsMenu(under) => self.projects_menu(view, under),
            Outcome::AgentsMenu(under) => self.openers_menu(view, under),
            Outcome::Clear(id) => self.ask_clear(view, id),
            Outcome::Delete(id) => self.ask_delete(view, id),
            Outcome::Find => self.find_browsers(view),
            Outcome::Read(at) => self.read_sites(view, at),
            Outcome::Start(at, sites) => self.read_cookies(view, at, sites),
            Outcome::NewPrivate => {
                self.close_browser_page(view);
                self.browser_more_command(view, Command::PrivateBrowser);
            }
            Outcome::Privacy => {
                if !self.control {
                    let _ = native::open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles");
                }
            }
            Outcome::Row(changed) => {
                if !changed || self.keeps_profiles(view) {
                    self.browser_row_menu(view);
                }
            }
            Outcome::HeadMore(under) => {
                let mut menu = Menu::new();
                menu.add("New Profile", Offer::Browser(Do::NewProfile));
                self.offer_at(view, menu, Some(under));
                self.menu_to_end(under);
            }
        }
    }

    fn close_browser_page(&mut self, view: View) {
        // In Settings it goes with Settings.
        if self.browser_more.page.as_ref().is_some_and(|page| page.inside.is_some()) {
            self.close_settings(view, false);
        }
        // A step that waits on the browser goes on: what it brings is kept.
        // Another browser's store read for the sheet is no longer wanted.
        self.browser_more.page = None;
        self.stop_job();
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    /// The menu of a profile's projects: each ticked where it uses it.
    fn projects_menu(&mut self, view: View, under: Rect) {
        let Some(chosen) = self.browser_more.page.as_ref().map(|page| page.chosen.clone()) else { return };
        let (projects, _) = self.page_lists();
        let here = self.here();
        let profiles = self.browser_profiles();
        let mut menu = Menu::new();
        if projects.is_empty() {
            menu.heading("No project is open here");
            menu.keyed("Open Folder…", Offer::Command(Command::OpenFolder), Command::OpenFolder);
        }
        for (root, name) in &projects {
            let on = profiles.of_project(&here, root) == Some(chosen.as_str());
            let other = profiles.of_project(&here, root).filter(|id| *id != chosen).map(|id| profiles.name(id));
            let title = match other {
                Some(other) => format!("{name} (now {other})"),
                None => name.clone(),
            };
            menu.choose(title, on, Offer::Browser(Do::Project(root.clone(), chosen.clone(), !on)));
        }
        self.offer_at(view, menu, Some(under));
    }

    /// The menu of the accounts whose pages always open in the profile: each
    /// ticked where they do.
    fn openers_menu(&mut self, view: View, under: Rect) {
        let _ = self.browser_profiles();
        let (Some(page), Some(profiles)) = (&self.browser_more.page, &self.browser_more.profiles) else { return };
        let mut menu = Menu::new();
        for (key, title, on, other) in page.openers(profiles) {
            let title = other.map_or(title.clone(), |other| format!("{title} (now {other})"));
            menu.choose(title, on, Offer::Browser(Do::Opens(key, !on)));
        }
        self.offer_at(view, menu, Some(under));
    }

    /// How the page calls a profile, wherever that is.
    fn profile_title(&mut self, id: &str) -> String {
        let _ = self.browser_profiles();
        match (&self.browser_more.page, &self.browser_more.profiles) {
            (Some(page), Some(profiles)) => page.title(profiles, id),
            _ => self.browser_profiles().name(id),
        }
    }

    fn ask_clear(&mut self, view: View, id: String) {
        let name = self.profile_title(&id);
        let open = self.page_lists().1.iter().find(|(of, _)| *of == id).map_or(0, |(_, n)| *n);
        let there = computer_of(&id).map(str::to_owned);
        let lost = "Its cookies, storage and cache go: every site signs";
        let (title, lost) = match &there {
            Some(computer) if *computer == name => (format!("Clear the data of {name}’s browser?"), format!("{lost} you out there.")),
            Some(computer) => (format!("Clear the data of {name} on {computer}?"), format!("{lost} you out there.")),
            None => (format!("Clear the data of {name}?"), format!("{lost} {name} out.")),
        };
        let mut lines = vec![(Tone::Lost, lost)];
        if open > 0 {
            lines.push((Tone::Plain, if open == 1 { "Its page stays open, signed out.".to_owned() } else { format!("Its {open} pages stay open, signed out.") }));
        }
        if let Some(computer) = there {
            lines.push((Tone::Plain, format!("Sign-ins of a browser on {computer} itself stay.")));
        }
        let question = Question::new(Words { card: "browser-clear", cancel: "cancel", accept: "clear" }, title, lines, "Clear Data");
        self.ask(view, Matter::Browser(Asked::Clear(id)), question);
    }

    fn ask_delete(&mut self, view: View, id: String) {
        let place = computer_of(&id).map(|computer| format!(" on {computer}")).unwrap_or_default();
        let name = self.profile_title(&id);
        let open = self.page_lists().1.iter().find(|(of, _)| *of == id).map_or(0, |(_, n)| *n);
        let mut lines = vec![(Tone::Lost, "Its cookies, storage and cache go with it.".to_owned())];
        if open > 0 {
            lines.push((Tone::Lost, if open == 1 { "Its page closes.".to_owned() } else { format!("Its {open} pages close.") }));
        }
        lines.push((Tone::Plain, "Projects that used it open pages where new pages open.".into()));
        let question = Question::new(Words { card: "browser-delete", cancel: "cancel", accept: "delete" }, format!("Delete {name}{place}?"), lines, "Delete Profile");
        self.ask(view, Matter::Browser(Asked::Delete(id)), question);
    }

    /// What was answered yes to, with the box under it ticked or not.
    pub(super) fn browser_go_on(&mut self, view: View, asked: Asked, ticked: bool) {
        match asked {
            Asked::Bring(what) => self.bring_now(view, *what, ticked),
            Asked::Clear(id) => {
                self.own_profiles(view).clear(&id);
                if !self.keeps_profiles(view) {
                    return;
                }
                self.sync_computers(view);
                // Its pages open again in its new folder, as they were.
                self.with_pages_in(view, &id, Viewer::move_page);
            }
            Asked::Delete(id) => {
                // What it kept here goes as that computer says it is gone.
                if let (Some(computer), its) = there(&id) {
                    return self.change_profiles(view, computer, &["remove", its], None);
                }
                self.own_profiles(view).remove(&id);
                if let Err(why) = self.browser_profiles().save() {
                    return self.profiles_unkept(view, why);
                }
                self.with_pages_in(view, &id, |there, view, page, _| {
                    let _ = there.browser(view, &format!("close {page}"));
                });
                if let Some(page) = &mut self.browser_more.page {
                    let profiles = self.browser_more.profiles.as_ref();
                    if let Some(profiles) = profiles {
                        page.choose(profiles, DEFAULT);
                    }
                }
                self.sync_browser_profiles(view);
                view.request_frame();
            }
        }
    }

    /// A page opens again in a profile, in its place and under its key.
    pub(super) fn move_page(&mut self, view: View, page: u32, profile: &str) {
        let (from, to) = (self.page_computer(page).to_owned(), computer_of(profile).unwrap_or_default().to_owned());
        let stays = from == to;
        let moved = self.browser(view, &format!("move {page} {profile}")).ok().and_then(|number| number.trim().parse::<u32>().ok());
        let Some(number) = moved else { return self.toast_failed(view, "The page could not be opened in that profile.") };
        if stays {
            shown::turned(page, number);
        }
        if let Some(bar) = self.page_bar(page) {
            bar.browsers.renumber(page, number);
        }
        self.ask_page_state(view, number);
        self.read_title(view, number);
        self.place();
        // What is more about it than its sign-ins.
        if !stays {
            let words = match to.as_str() {
                "" => format!("The page goes out from {} now, and {from}’s agents do not see it.", if cfg!(target_os = "macos") { "this Mac" } else { "this computer" }),
                to => format!("The page goes out from {to} now."),
            };
            self.toast(view, Some(Icon::Browser), words, None);
        }
        view.request_frame();
    }

    /// A choice of a menu of the Browser page: New Profile, of its "…", or
    /// what the menu of a row does.
    fn browser_page_chose(&mut self, view: View, spot: Option<browser_page::Spot>) {
        let _ = self.own_profiles(view);
        let (size, scale) = (self.size, self.glyphs.scale);
        self.with_browser_page(view, |page, profiles, facts| match spot {
            None => page.new_profile(profiles, facts, size, scale),
            Some(spot) => page.row_chosen(spot, profiles, facts, size, scale),
        });
    }

    /// What the menu of the row chosen on the Browser page offers.
    fn browser_row_menu(&mut self, view: View) {
        let (projects, pages) = self.page_lists();
        let here = self.here();
        let imports = self.browser_more.features.as_deref().is_some_and(|f| f.split(' ').any(|w| w == "import"));
        let profiles = self.browser_profiles().clone();
        let facts = Facts { profiles: &profiles, computer: &here, projects: &projects, pages: &pages, imports };
        let Some(page) = &self.browser_more.page else { return };
        let mut menu = Menu::new();
        menu.caption(&page.title(&profiles, &page.chosen));
        for (words, spot) in page.row_jobs(&facts, self.size, self.glyphs.scale) {
            let deletes = spot == browser_page::Spot::Delete;
            if deletes {
                menu.rule();
            }
            menu.add(words, Offer::Browser(Do::Row(page.chosen.clone(), spot)));
            if deletes {
                menu.danger();
            }
        }
        self.offer_at(view, menu, None);
    }

    /// Does what a menu of this part chose.
    pub(super) fn browser_offer(&mut self, view: View, what: Do) {
        match what {
            Do::NewProfile => self.browser_page_chose(view, None),
            Do::Row(profile, spot) => {
                if self.browser_more.page.as_ref().is_some_and(|page| page.chosen == profile) {
                    self.browser_page_chose(view, Some(spot));
                }
            }
            Do::Move(page, profile) => self.switch_page(view, page, &profile),
            Do::New(page, computer) => self.new_profile_for(view, page, &computer),
            Do::Change(computer, words) => {
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                self.change_profiles(view, &computer, &words, None);
            }
            Do::Bring(at, page, computer) => self.bring_profile(view, at, page, computer),
            Do::Again(page, profile) => self.bring_again(view, Some(page), &profile),
            Do::Settings(profile) => self.open_browser_page(view, Some(profile), false),
            Do::Project(root, profile, on) => {
                let here = self.here();
                let profiles = self.own_profiles(view);
                if on {
                    profiles.set_project(&here, &root, Some(&profile));
                } else if profiles.of_project(&here, &root) == Some(profile.as_str()) {
                    profiles.set_project(&here, &root, None);
                }
                self.keeps_profiles(view);
            }
            Do::Opens(key, on) => {
                let _ = self.own_profiles(view);
                self.with_browser_page(view, |page, profiles, _| page.opens(profiles, &key, on));
            }
            Do::Destination(terminal, chat) => {
                let name = self.destination_name(terminal);
                if let Some(card) = &mut self.browser_more.elements {
                    card.to = Some(Destination { terminal, name, chat });
                }
                view.request_frame();
            }
            Do::Elements(page) => self.open_elements(view, page),
            Do::ProjectProfiles(root) => self.project_profiles_menu(view, &root),
            Do::Stand(beside) => self.stand_browser(view, beside, None),
            Do::Fill => {
                if let Some(key) = self.bar.as_ref().and_then(Bar::page_of_tab) {
                    self.fill_window(view, key);
                }
            }
            Do::Close => self.close_browser(view),
        }
    }

    /// The first rows of a page's menu this part adds: pointing at
    /// elements one after another, and sending those kept.
    pub(super) fn pointing_items(&mut self, menu: &mut Menu, page: u32, key: u32) {
        let state = self.bar.as_ref().and_then(|bar| bar.browsers.state(key).cloned()).unwrap_or_default();
        menu.add(if state.pointing { "Done Pointing" } else { "Point at Elements" }, Offer::Page(page, "pick-many"));
        if state.elements > 0 && !state.pointing {
            let words = if state.elements == 1 { "Send 1 Element…".to_owned() } else { format!("Send {} Elements…", state.elements) };
            menu.add(words, Offer::Browser(Do::Elements(page)));
        }
    }

    /// What finds in a page, loads it and plays it: rows of its menu.
    pub(super) fn browser_page_items(&mut self, view: View, menu: &mut Menu, page: u32, key: u32) {
        if self.browser_can(view, "find") {
            menu.command("Find in Page…", Offer::Page(page, "find"), "f", COMMAND);
        }
        if self.sounds() {
            menu.command("Reload Without Cache", Offer::Page(page, "reload-fresh"), "r", SHIFTED);
        }
        self.mute_item(menu, page, key);
    }

    /// Whether the browser tells of a page's sound.
    fn sounds(&self) -> bool {
        self.browser_more.features.as_deref().is_some_and(|f| f.split(' ').any(|w| w == "sound"))
    }

    /// The row of a page's tab's menu that loads it again, its cache aside.
    pub(super) fn reload_fresh_item(&self, menu: &mut Menu, page: u32) {
        if self.sounds() {
            menu.add("Reload Without Cache", Offer::Page(page, "reload-fresh"));
        }
    }

    /// The row of a page's tab's menu that mutes it, or lets it play.
    pub(super) fn mute_item(&self, menu: &mut Menu, page: u32, key: u32) {
        if !self.sounds() {
            return;
        }
        let state = self.bar.as_ref().and_then(|bar| bar.browsers.state(key));
        if state.is_some_and(|state| state.muted) {
            menu.add("Unmute Page", Offer::Page(page, "unmute"));
        } else {
            menu.add("Mute Page", Offer::Page(page, "mute"));
        }
    }

    /// A press on a page's sound: it is muted, or plays again. On the line
    /// that says elements are pointed at, Send and Done Pointing both end
    /// the pointing, as the menu's Done Pointing does; what was kept then
    /// comes up in its card to be sent.
    pub(super) fn press_page_mark(&mut self, view: View, button: Button) {
        let Some(bar) = &self.bar else { return };
        match button {
            Button::PageSound(key) if let Some(page) = bar.browsers.page(key) => {
                let muted = bar.browsers.state(key).is_some_and(|state| state.muted);
                let _ = self.browser(view, &format!("perform {page} {}", if muted { "unmute" } else { "mute" }));
            }
            Button::PageSend(key) | Button::PageDone(key)
                if let Some(page) = bar.browsers.page(key)
                    && bar.browsers.state(key).is_some_and(|state| state.pointing) =>
            {
                let _ = self.browser(view, &format!("perform {page} pick-many"));
            }
            _ => {}
        }
    }

    /// The site of a page is told that the system is light where it was told
    /// that it is dark, or the other way round, for whoever tests how it looks
    /// in both. The page itself says which it is in.
    pub(super) fn switch_page_look(&mut self, view: View, key: u32) {
        if let Some(page) = self.bar.as_ref().and_then(|bar| bar.browsers.page(key)) {
            let _ = self.browser(view, &format!("perform {page} switch-look"));
        }
    }

    /// A press on a page's errors: they are listed, to copy, with its
    /// Developer Tools.
    pub(super) fn page_errors_menu(&mut self, view: View, key: u32) -> bool {
        let Some(page) = self.bar.as_ref().and_then(|bar| bar.browsers.page(key)) else { return false };
        let words = self.browser(view, &format!("errors {page}")).unwrap_or_default();
        let errors: Vec<(String, String, String)> = match crate::json::parse(&words).map(|v| v.kind) {
            Some(crate::json::Kind::Array(items)) => items
                .iter()
                .map(|item| {
                    let text = |name: &str| item.get(name).and_then(crate::json::Value::as_str).unwrap_or_default().to_owned();
                    (text("kind"), text("text"), text("where"))
                })
                .collect(),
            _ => Vec::new(),
        };
        let mut menu = Menu::new();
        let count = self.bar.as_ref().and_then(|bar| bar.browsers.state(key)).map_or(errors.len(), |state| state.errors);
        menu.caption(&if count == 1 { "1 error since the page loaded".to_owned() } else { format!("{count} errors since the page loaded") });
        let all: Vec<String> = errors.iter().map(|(kind, text, place)| if place.is_empty() { format!("{kind}: {text}") } else { format!("{kind}: {text} ({place})") }).collect();
        for (line, (_, text, _)) in all.iter().zip(&errors).rev().take(12) {
            let short: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
            menu.add(format!("Copy “{short}”"), Offer::Copy(line.clone()));
        }
        menu.rule();
        if !all.is_empty() {
            menu.add("Copy All Errors", Offer::Copy(all.join("\n")));
        }
        menu.command("Developer Tools", Offer::Page(page, "tools"), "i", COMMAND | modifiers::OPTION);
        let under = self.bar.as_ref().and_then(|bar| bar.button_rect(Button::PageErrors(key)));
        self.offer_at(view, menu, under);
        true
    }

    // The import.

    /// Where other browsers are looked for, and their keys: the home
    /// folder and the keychain; under `--control` only a test's own, never
    /// the person's.
    pub(super) fn browsers_place(&self) -> (Option<PathBuf>, cookies::keychain::Keys) {
        cookies::place(self.control, std::env::var_os("HOME"), std::env::var_os("MOONSHIP_BROWSER_HOME"))
    }

    fn browsers_home(&self) -> Option<PathBuf> {
        self.browsers_place().0
    }

    fn keys(&self) -> cookies::keychain::Keys {
        self.browsers_place().1
    }

    /// Tells the job that runs that what it reads is no longer wanted.
    fn stop_job(&mut self) {
        if let Some(stop) = self.browser_more.stop.take() {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Runs `work` off the window's thread, in place of the one before;
    /// its answer comes with a wake.
    fn run_job(&mut self, view: View, name: &str, work: impl FnOnce() -> Job + Send + 'static) {
        self.stop_job();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.browser_more.stop = Some(stop.clone());
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let started = std::thread::Builder::new().name(name.into()).spawn(move || {
            cookies::stop_with(stop);
            if tx.send(work()).is_ok() {
                waker.wake();
            }
        });
        if started.is_ok() {
            self.browser_more.jobs = Some(rx);
        }
    }

    fn find_browsers(&mut self, view: View) {
        let home = self.browsers_home();
        self.run_job(view, "browsers", move || Job::Found(home.map(|home| cookies::sources(&home)).unwrap_or_default()));
    }

    fn read_sites(&mut self, view: View, at: usize) {
        let Some(source) = self.browser_more.page.as_ref().and_then(|page| page.import.as_ref()).and_then(|import| import.source(at)).cloned() else { return };
        self.run_job(view, "browser-sites", move || {
            let running = source.running();
            Job::Sites(at, cookies::sites(&source).map(|sites| (sites, running)))
        });
    }

    fn read_cookies(&mut self, view: View, at: usize, sites: Vec<String>) {
        let Some(import) = self.browser_more.page.as_ref().and_then(|page| page.import.as_ref()) else { return };
        let Some(source) = import.source(at).cloned() else { return };
        let profile = import.profile.clone();
        let keys = self.keys();
        self.run_job(view, "browser-cookies", move || {
            let read = cookies::keychain::password(&keys, source.browser.engine)
                .and_then(|password| cookies::read(&source, &sites, password.as_deref()))
                .map(|read| (crate::app::browser_profiles::import_words(&profile, &sites, &read.cookies), read.skipped, read.skipped_sites));
            Job::Read(read)
        });
    }

    fn job_done(&mut self, view: View, job: Job) {
        view.request_frame();
        let Some(import) = self.browser_more.page.as_mut().and_then(|page| page.import.as_mut()) else { return };
        match job {
            Job::Found(sources) => {
                import.sources = sources;
                import.step = Step::Sources;
            }
            Job::Sites(at, Ok((sites, running))) if matches!(import.step, Step::Reading(reading) if reading == at) => {
                import.step = Step::Sites { source: at, sites, running };
            }
            Job::Sites(at, Err(failure)) if matches!(import.step, Step::Reading(reading) if reading == at) => {
                import.step = Step::Failed { source: Some(at), failure };
            }
            Job::Sites(..) => {}
            Job::Read(Err(failure)) => {
                if let Step::Importing { source, .. } = import.step {
                    import.step = Step::Failed { source: Some(source), failure };
                }
            }
            Job::Read(Ok((words, skipped, left))) => {
                // Until the browser tells it is done, the page says it
                // imports still.
                let Step::Importing { source, .. } = import.step else { return };
                self.browser_more.skipped = (skipped, left);
                if let Err(why) = self.give_cookies(view, &words)
                    && let Some(import) = self.browser_more.page.as_mut().and_then(|page| page.import.as_mut())
                {
                    import.step = Step::Failed { source: Some(source), failure: Failure::Unreadable(why) };
                }
            }
        }
    }

    /// The browser gave the cookies to the profile: it tells the first window,
    /// whichever had it do that.
    fn imported(&mut self, view: View) {
        if let Some(there) = super::page_profile::gives() {
            if there == view {
                self.sign_ins_came(view);
            } else {
                windows::have(there, |there, view| there.sign_ins_came(view));
            }
            return;
        }
        let words = self.browser(view, "cookies-result").unwrap_or_default();
        let value = crate::json::parse(&words);
        let number = |name: &str| value.as_ref().and_then(|v| v.get(name)).and_then(|v| words.get(v.start..v.end)).and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
        let error = value.as_ref().and_then(|v| v.get("error")).and_then(crate::json::Value::as_str).map(str::to_owned);
        let (skipped, left) = std::mem::take(&mut self.browser_more.skipped);
        let Some(import) = self.browser_more.page.as_mut().and_then(|page| page.import.as_mut()) else { return };
        let Step::Importing { source, sites } = import.step else { return };
        import.step = match error {
            Some(error) => Step::Failed { source: Some(source), failure: Failure::Unreadable(error) },
            None => Step::Done { source, imported: number("imported"), sites, skipped, failed: number("failed"), left },
        };
        // Pages of the profile load again, signed in.
        let profile = import.profile.clone();
        self.with_pages_in(view, &profile, |there, view, page, _| {
            let _ = there.browser(view, &format!("perform {page} reload"));
        });
        view.request_frame();
    }

    // The elements.

    /// A Terminal as its tab names it: `#2 sh` where two share a name.
    fn destination_name(&self, terminal: u32) -> String {
        self.bar.as_ref().map_or_else(String::new, |bar| bar.terminal_title(terminal).into_owned())
    }

    /// The card of a page's elements, sending them to the agent whose session
    /// is in front with it, or else to one of its project.
    fn open_elements(&mut self, view: View, page: u32) {
        let words = self.browser(view, &format!("elements {page}")).unwrap_or_default();
        let elements = browser_elements::read(&words);
        let Some(bar) = &self.bar else { return };
        let to = bar.browsers.key(page).and_then(|key| {
            let agents = self.agents_of(key);
            let near = bar.terminal_for(key);
            near.filter(|id| agents.contains(id)).or(agents.first().copied()).or(near)
        });
        let to = to.map(|terminal| Destination { terminal, name: self.destination_name(terminal), chat: self.talks.shows(&self.connection, bar, terminal) == Some(true) });
        let mut card = match self.browser_more.waiting.iter().position(|card| card.page == page) {
            Some(at) => {
                let mut card = self.browser_more.waiting.remove(at);
                card.update(elements);
                card
            }
            None => ElementsCard::new(page, elements, to),
        };
        card.dropped = bar.browsers.key(page).and_then(|key| bar.browsers.state(key)).map_or(0, |state| state.dropped);
        self.browser_more.elements = Some(card);
        self.pressed = None;
        self.forget_pointer(view);
        view.request_frame();
    }

    /// Opens the card that came with a page from another window as that page
    /// is in front here.
    pub(super) fn open_waiting_elements(&mut self, view: View) {
        if self.browser_more.waiting.is_empty() {
            return;
        }
        let mut waiting = std::mem::take(&mut self.browser_more.waiting);
        waiting.retain(|card| self.page_bar(card.page).is_some());
        self.browser_more.waiting = waiting;
        let covered = self.starting.writing() || self.tool_in_front() || self.page_in_front() || self.files.is_some() || self.changes.is_some();
        if covered || self.browser_card_open() {
            return;
        }
        let Some(front) = self.bar.as_ref().and_then(Bar::page_in_front) else { return };
        if let Some(at) = self.browser_more.waiting.iter().position(|card| card.page == front) {
            self.browser_more.elements = Some(self.browser_more.waiting.remove(at));
            view.request_frame();
        }
    }

    /// The Terminals of the project a page's browser is of: first those of the
    /// folder that the page was opened from.
    fn sessions_of(&self, key: u32) -> Vec<u32> {
        let Some(bar) = &self.bar else { return Vec::new() };
        let mut ids: Vec<u32> = bar.ids().into_iter().filter(|&id| bar.browsers.page(id).is_none() && bar.in_one_strip(id, key)).collect();
        ids.sort_by_key(|&id| bar.workspace_id(id) != bar.workspace_id(key));
        ids
    }

    /// Those of them that run an agent.
    fn agents_of(&self, key: u32) -> Vec<u32> {
        let Some(bar) = &self.bar else { return Vec::new() };
        self.sessions_of(key).into_iter().filter(|&id| bar.agent_in(id).is_some() || bar.chat_of(id).is_some()).collect()
    }

    fn elements_input(&mut self, view: View, event: &Event) -> bool {
        match event {
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::CloseTerminal) => {
                    self.browser_more.elements = None;
                    view.request_frame();
                    return true;
                }
                Some(Command::SelectAll) => {
                    if let Some(card) = &mut self.browser_more.elements {
                        card.select_all();
                    }
                    view.request_frame();
                    return true;
                }
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                Some(_) => {
                    self.browser_more.elements = None;
                    return false;
                }
            },
            Event::Copy if self.browser_more.elements.as_ref().is_some_and(|card| card.typing()) => {
                if let Some(words) = self.browser_more.elements.as_mut().and_then(ElementsCard::selected) {
                    let _ = view.set_pasteboard_text(&words);
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.private_pasteboard_text().unwrap_or_default());
                }
                return true;
            }
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Left => {}
            _ => return false,
        }
        let Some(card) = &mut self.browser_more.elements else { return false };
        let outcome = card.input(view, event, self.size, self.glyphs.scale);
        let page = card.page;
        view.request_frame();
        use browser_elements::Outcome;
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => {
                self.browser_more.elements = None;
                native::set_pointer(Pointer::Arrow);
            }
            Outcome::Forget(number) => {
                let _ = self.browser(view, &format!("forget-element {page} {number}"));
            }
            Outcome::To(under) => self.destinations_menu(view, under),
            Outcome::More => {
                self.browser_more.elements = None;
                let _ = self.browser(view, &format!("perform {page} pick-many"));
            }
            Outcome::Clear => {
                self.browser_more.elements = None;
                let _ = self.browser(view, &format!("perform {page} elements-clear"));
            }
            Outcome::Send => self.send_elements(view),
        }
        true
    }

    fn destinations_menu(&mut self, view: View, under: Rect) {
        let Some(card) = &self.browser_more.elements else { return };
        let Some(bar) = &self.bar else { return };
        let Some(key) = bar.browsers.key(card.page) else { return };
        let mut menu = Menu::new();
        // The agents of the page's project first, then the session it is
        // beside, then every other Terminal there.
        let mut ids = self.agents_of(key);
        for id in bar.terminal_for(key).into_iter().chain(self.sessions_of(key)) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        for id in ids {
            let chat = self.talks.shows(&self.connection, bar, id) == Some(true);
            let chosen = card.to.as_ref().is_some_and(|to| to.terminal == id);
            let how = if chat { "chat" } else { "Terminal" };
            menu.choose(format!("{} ({how})", bar.terminal_title(id)), chosen, Offer::Browser(Do::Destination(id, chat)));
        }
        self.offer_at(view, menu, Some(under));
    }

    fn send_elements(&mut self, view: View) {
        let Some(card) = self.browser_more.elements.take() else { return };
        let Some(to) = card.to.clone() else {
            self.browser_more.elements = Some(card);
            return;
        };
        if card.elements.is_empty() {
            return;
        }
        let notes = card.notes();
        for (element, note) in card.elements.iter().zip(&notes) {
            if !note.trim().is_empty() {
                let _ = self.browser(view, &format!("note {} {} {}", card.page, element.number, note.replace('\n', " ")));
            }
        }
        // A picture handed off is no longer its page's: an agent may read it
        // minutes later, or after Moonship started again, so it stays for a
        // day. The list empties.
        let elements: Vec<_> = card.elements.iter().map(|element| browser_elements::Element { picture: browser_elements::hand_off(&element.picture), ..element.clone() }).collect();
        let _ = self.browser(view, &format!("perform {} elements-sent", card.page));
        if to.chat {
            // A chat: a quote for each element, a chip that says which,
            // and its picture along as a file of this computer.
            let quotes = elements.iter().zip(&notes).map(|(element, note)| Quote { from: element.from(), text: element.quoted(note), ..Quote::default() }).collect();
            let local = elements.iter().map(|e| e.picture.clone()).filter(|p| !p.is_empty()).collect();
            self.talks.fill(&self.connection, to.terminal, Fill { quotes, local, ..Fill::default() });
            self.look_at(view, to.terminal);
            view.request_frame();
            return;
        }
        // A Terminal of this computer reads the pictures' paths in the words;
        // on another one there are no such files.
        let text = browser_elements::message(&elements, &notes, !self.connection.remote());
        // One that sleeps wakes for them.
        if self.bar.as_ref().is_some_and(|bar| bar.sleeps(to.terminal)) {
            return self.hand(view, to.terminal, super::handing::Words { text, notes: None, files: Vec::new() });
        }
        self.browser_more.delivery = Some(Delivery { terminal: to.terminal, text, since: Instant::now() });
        self.look_at(view, to.terminal);
        self.deliver(view);
    }

    /// Writes elements in their agent's chat or Terminal once it is in
    /// front; a few seconds on, it says why it could not.
    fn deliver(&mut self, view: View) {
        let Some(delivery) = &self.browser_more.delivery else { return };
        let terminal = delivery.terminal;
        if delivery.since.elapsed() > Duration::from_secs(5) {
            self.browser_more.delivery = None;
            if let Some(bar) = &mut self.bar {
                bar.word = Some("The elements did not reach their agent: its Terminal did not come in front.".into());
            }
            view.request_frame();
            return;
        }
        let Some(index) = self.panes.iter().position(|pane| pane.id == terminal) else {
            view.waker().wake_after(Duration::from_millis(100));
            return;
        };
        let Some(delivery) = self.browser_more.delivery.take() else { return };
        self.terminal_paste(view, index, delivery.text);
        view.request_frame();
    }

    // The window's parts.

    pub(super) fn draw_browser_more(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(page) = &self.browser_more.page
            && let Some(profiles) = &self.browser_more.profiles
        {
            let (projects, pages) = self.page_lists();
            let here = self.here();
            let facts = self.page_facts(profiles, &projects, &pages, &here);
            if let Some(at) = page.draw(&facts, self.size, self.glyphs.scale, &self.theme, over) {
                view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
            }
        }
        if let Some(card) = &self.browser_more.elements
            && let Some(at) = card.draw(self.size, self.glyphs.scale, &self.theme, over)
        {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_browser_more(&self) -> String {
        let mut out = String::new();
        if let Some(page) = &self.browser_more.page
            && let Some(profiles) = &self.browser_more.profiles
        {
            let (projects, pages) = self.page_lists();
            let here = self.here();
            let facts = self.page_facts(profiles, &projects, &pages, &here);
            out.push_str(&page.describe(&facts, self.size, self.glyphs.scale));
        }
        if let Some(card) = &self.browser_more.elements {
            out.push_str(&card.describe(self.size, self.glyphs.scale));
        }
        // Facts with no place of their own: a word that ends in `-says`, as
        // every reader of the places passes such a line by.
        if let Some(profiles) = &self.browser_more.profiles {
            for id in profiles.ids() {
                let _ = writeln!(out, "browser-profile-says {id} {}{}", profiles.name(&id), if profiles.new_pages == id { " new-pages" } else { "" });
            }
        }
        out
    }

    // For the other parts.

    /// The item of a project's menu that leads to its browser profile: of
    /// this computer's projects, where the browser has profiles.
    pub(super) fn project_browser_item(&self, menu: &mut Menu, computer: &str, root: &str) {
        let has = self.browser_more.features.as_deref().is_some_and(|f| f.split(' ').any(|w| w == "profiles"));
        let Some(profiles) = self.browser_more.profiles.as_ref().filter(|_| has && computer == "local") else { return };
        let name = profiles.name(profiles.of_project(computer, root).unwrap_or(&profiles.new_pages));
        menu.add(format!("Browser Profile: {name}…"), Offer::Browser(Do::ProjectProfiles(root.to_owned())));
    }

    /// The profiles a project's pages can open in, its own ticked.
    fn project_profiles_menu(&mut self, view: View, root: &str) {
        let here = self.here();
        let profiles = self.browser_profiles();
        let now = profiles.of_project(&here, root).map(str::to_owned);
        let mut menu = Menu::new();
        let new_pages = profiles.name(&profiles.new_pages);
        menu.choose(format!("As New Pages ({new_pages})"), now.is_none(), Offer::Browser(Do::Project(root.to_owned(), now.clone().unwrap_or_default(), false)));
        menu.rule();
        for id in profiles.ids().into_iter().filter(|id| id != PRIVATE) {
            let on = now.as_deref() == Some(id.as_str());
            menu.choose(profiles.name(&id), on, Offer::Browser(Do::Project(root.to_owned(), id, true)));
        }
        menu.rule();
        menu.add("Browser Profiles…", Offer::Command(Command::BrowserProfiles));
        self.offer_at(view, menu, None);
    }
}
