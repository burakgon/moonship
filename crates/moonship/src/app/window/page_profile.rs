//! The menu of the profile a page is in (ADR-0088), under its button over the
//! page, in the browser's tools and by a key: the page opens anew in the one
//! chosen, in its place. It has the profiles of the browser the page is in, and those
//! of the person's Chrome and other Chromium browsers. The first time one of
//! these is chosen its sign-ins are brought into a profile of its own here,
//! once the person said so; from then on it is one press like the others. What
//! else a profile is about is in the same menu: whether it is the project's,
//! and which agents may use it.
use super::browser_more::{Asked, Do, accounts_of};
use super::confirm::Matter;
use super::menu::{Menu, Offer};
use super::profiles_there;
use super::*;
use crate::app::browser_agents::{Asker, read_out};
use crate::app::browser_profiles::{Agents, DEFAULT, PRIVATE, Profiles, said, there};
use crate::app::icons::Icon;
use crate::app::question::{Question, Tone, Words};
use crate::app::sidebar::{Button, Opening, page_profile::Sign};
use crate::cookies::{self, Cookie, Failure, Source};
use std::cell::RefCell;
use std::path::PathBuf;

/// The commands of what a toast here offers, one a toast.
const PRESS: isize = 1 << 25;
/// How long the other browsers' profiles are known for, once they were looked
/// for.
const LOOKED: Duration = Duration::from_secs(60);
/// More of them than this have a menu of their own.
const IN_PLACE: usize = 6;
/// An agent that keeps asking for the same profile is told of once in so long.
const ONCE: Duration = Duration::from_secs(600);

/// What a press on a toast's action does.
enum Act {
    /// This account may use profile `id` of `computer`, `""` for this one.
    Allow { computer: String, id: String, key: String },
    /// A profile that was made gets its name in Settings.
    Name(String),
}

#[derive(Default)]
pub(super) struct Switching {
    /// The profiles of the person's Chromium browsers, and when they were
    /// looked for.
    sources: Option<(Instant, Vec<Source>)>,
    acts: Vec<(isize, Act)>,
    acted: isize,
    /// Which profile was offered for which agent, and when.
    offered: Vec<(Instant, String, String)>,
}

/// A profile of another browser on its way into one of these.
#[derive(Clone)]
pub(super) struct Bring {
    source: Source,
    /// How it is called: `Chrome · Work`.
    title: String,
    /// The page that goes there once its sign-ins are, and the computer whose
    /// browser has the profile, `""` for this one.
    page: Option<u32>,
    computer: String,
    /// The profile that has them already, as a page says it: they come anew.
    again: Option<String>,
    agents: bool,
}

enum Step {
    /// Its cookies are read, with what the person says to the keychain.
    Reading(mpsc::Receiver<Result<cookies::Read, Failure>>),
    /// Another computer makes the profile.
    Making,
    /// What its sites keep beside cookies is copied.
    Copying(mpsc::Receiver<()>),
    /// The browser takes the cookies.
    Giving,
}

struct Bringing {
    /// The window it was asked in, and what that says meanwhile.
    view: View,
    says: u32,
    what: Bring,
    step: Step,
    cookies: Vec<Cookie>,
    skipped: usize,
    profile: String,
}

thread_local! {
    /// One at a time for all windows, as the browser takes one.
    static BRINGING: RefCell<Option<Bringing>> = const { RefCell::new(None) };
}

/// Whether sign-ins are on their way. What was asked in a window that has closed
/// since went with that.
fn on_its_way() -> bool {
    BRINGING.with_borrow_mut(|bringing| {
        bringing.take_if(|bringing| !windows::open(bringing.view));
        bringing.is_some()
    })
}

/// The window that waits for the browser to have taken cookies, where that is
/// not Settings.
pub(super) fn gives() -> Option<View> {
    if !on_its_way() {
        return None;
    }
    BRINGING.with_borrow(|bringing| bringing.as_ref().filter(|bringing| matches!(bringing.step, Step::Giving)).map(|bringing| bringing.view))
}

/// The profiles of a computer as a menu has them: the person's between Default
/// and Private.
fn in_order(profiles: &Profiles) -> Vec<String> {
    std::iter::once(DEFAULT.to_owned()).chain(profiles.list.iter().map(|profile| profile.id.clone())).chain([PRIVATE.to_owned()]).collect()
}

/// When sign-ins were brought, as a row says it at its end.
fn when(at: u64) -> String {
    let ago = crate::core::seconds().saturating_sub(at);
    match ago {
        _ if at == 0 => String::new(),
        0..3600 => "just now".into(),
        3600..86_400 => format!("{} h ago", ago / 3600),
        _ => format!("{} d ago", ago / 86_400),
    }
}

impl Viewer {
    /// Under the button of a page's profile: whether there is a menu of it.
    pub(super) fn page_profile_menu(&mut self, view: View, key: u32) -> bool {
        let Some((mut menu, _)) = self.profile_choices(view, key) else { return false };
        menu.end();
        let bar = self.bar.as_ref();
        let under = bar.and_then(|bar| bar.button_rect(Button::PageProfile(key)).or_else(|| bar.button_rect(Button::PageMenu(key))));
        self.offer_at(view, menu, under);
        true
    }

    /// The same as a row of the browser's tools, with the name of the one it is
    /// in at its end.
    pub(super) fn profile_sub(&mut self, view: View, menu: &mut Menu, key: u32) {
        if let Some((sub, name)) = self.profile_choices(view, key) {
            menu.sub("Profile", sub);
            menu.key(&name);
        }
    }

    /// The menu of the profiles that page `key` can be in, and the name of the
    /// one it is in.
    fn profile_choices(&mut self, view: View, key: u32) -> Option<(Menu, String)> {
        let own = self.browser_can(view, "profiles");
        let computer = if self.browses_there() { self.connection.name().to_owned() } else { String::new() };
        if !own && computer.is_empty() {
            return None;
        }
        let bar = self.bar.as_ref()?;
        let (page, state) = (bar.browsers.page(key)?, bar.browsers.state(key)?.clone());
        let root = bar.workspace_of(key).or_else(|| bar.workspace_of(bar.browsers.opener(key)?)).map(|ws| ws.root.clone());
        let now = if state.profile.is_empty() { DEFAULT.to_owned() } else { state.profile };
        let mine = self.own_profiles(view).clone();
        let theirs = if computer.is_empty() {
            mine.clone()
        } else {
            self.renew_profiles_there(view, Duration::from_secs(5));
            profiles_there::of(&computer).unwrap_or_else(|| Profiles::read(""))
        };
        let (whose, id) = (there(&now).0.unwrap_or_default().to_owned(), there(&now).1.to_owned());
        let name = if whose == computer { theirs.name(&id) } else { mine.name(&now) };

        let mut menu = Menu::new();
        let row = |menu: &mut Menu, of: &str, profiles: &Profiles, id: &str| {
            let (name, goes) = (profiles.name(id), said(of, id));
            let sign = Sign::of(id, &name, profiles.colour(id));
            menu.choose(name, goes == now, Offer::Browser(Do::Move(page, goes)));
            menu.sign(sign);
        };
        // Each side under the name of the computer it goes out from.
        if !computer.is_empty() {
            menu.heading(format!("On {computer}"));
        }
        for id in in_order(&theirs) {
            row(&mut menu, &computer, &theirs, &id);
        }
        if own {
            self.browser_items(&mut menu, page, &computer, &mine);
        }
        if !computer.is_empty() && own {
            menu.rule();
            menu.heading(format!("On {}", profiles_there::THIS));
            for id in in_order(&mine) {
                row(&mut menu, "", &mine, &id);
            }
        }
        menu.rule();
        if let Some(from) = mine.brought(&now) {
            menu.add(format!("Bring Sign-ins from {} Again", from.browser), Offer::Browser(Do::Again(page, now.clone())));
            menu.key(&when(from.at));
        }
        // What its computer keeps of it: one of before has no more than Default
        // to say.
        if whose == computer && (computer.is_empty() || profiles_there::of(&computer).is_some()) {
            // Said where it would change something, and where it was said.
            if let Some(root) = root.filter(|_| id != PRIVATE) {
                let on = theirs.of_project("local", &root) == Some(id.as_str());
                if on || theirs.opens_in(None, &root).as_deref() != Some(id.as_str()) {
                    let words = ["project", &root, if on { "" } else { &id }].map(str::to_owned).to_vec();
                    menu.choose(format!("Use {name} for This Project"), on, Offer::Browser(Do::Change(computer.clone(), words)));
                }
            }
            self.agents_sub(&mut menu, &theirs, &id, &computer);
        }
        menu.rule();
        if own {
            menu.add("New Profile", Offer::Browser(Do::New(page, computer)));
        }
        menu.add("Browser Profiles…", Offer::Browser(Do::Settings(now)));
        Some((menu, name))
    }

    /// Which agents may use a profile of the computer in front: every one, or
    /// none but the person, or each by its account.
    fn agents_sub(&self, menu: &mut Menu, profiles: &Profiles, id: &str, computer: &str) {
        let accounts = self.bar.as_ref().map(accounts_of).unwrap_or_default();
        let agents = profiles.agents_of(id);
        let offer = |to: &Agents| Offer::Browser(Do::Change(computer.to_owned(), to.request(id)));
        let mut sub = Menu::new();
        for (title, all) in [("Every Agent", Agents::But(Vec::new())), ("Only You", Agents::Only(Vec::new()))] {
            sub.choose(title, agents == all, offer(&all));
        }
        sub.rule();
        for account in &accounts {
            let on = agents.have(&account.key);
            sub.choose(&account.title, on, offer(&agents.with(&account.key, !on)));
            sub.icon(account.mark);
        }
        menu.sub("Agents", sub);
        menu.key(&read_out(&agents, |key| accounts.iter().find(|account| account.key == key).map_or_else(|| key.to_owned(), |account| account.title.clone())));
    }

    // Other browsers' profiles.

    /// The profiles of the person's Chromium browsers that none here has the
    /// sign-ins of yet. They are looked for as the menu opens, by name alone.
    fn browser_items(&mut self, menu: &mut Menu, page: u32, computer: &str, mine: &Profiles) {
        let switching = &self.browser_more.switching;
        if switching.sources.as_ref().is_none_or(|(at, _)| at.elapsed() > LOOKED) {
            let found = self.browsers_place().0.map(|home| cookies::chromium_sources(&home)).unwrap_or_default();
            self.browser_more.switching.sources = Some((Instant::now(), found));
        }
        let found = self.browser_more.switching.sources.as_ref().map(|(_, found)| found.as_slice()).unwrap_or_default();
        let left: Vec<usize> = (0..found.len()).filter(|&at| mine.copy_of(computer, found[at].browser.name, &found[at].folder()).is_none()).collect();
        if left.is_empty() {
            return;
        }
        let offer = |menu: &mut Menu, at: usize| {
            menu.add(found[at].title(alone(found, at)), Offer::Browser(Do::Bring(at, page, computer.to_owned())));
            menu.icon(Icon::Browser);
        };
        menu.rule();
        if left.len() <= IN_PLACE {
            menu.heading("From Your Browsers");
            left.into_iter().for_each(|at| offer(menu, at));
        } else {
            let mut sub = Menu::new();
            left.into_iter().for_each(|at| offer(&mut sub, at));
            menu.sub("From Your Browsers", sub);
        }
    }

    /// One of them was chosen, for a page: what comes of that is said first.
    pub(super) fn bring_profile(&mut self, view: View, at: usize, page: u32, computer: String) {
        let Some(found) = self.browser_more.switching.sources.as_ref().map(|(_, found)| found) else { return };
        let Some(source) = found.get(at).cloned() else { return };
        let title = source.title(alone(found, at));
        let browser = source.browser.name;
        let mut lines = vec![(Tone::Plain, format!("Its sign-ins are copied into a browser profile of its own here. {browser} stays as it is."))];
        if source.asks() {
            lines.push((Tone::Plain, format!("macOS asks for the key to {browser}’s cookies. With Always Allow it asks once.")));
        }
        let words = Words { card: "browser-bring", cancel: "cancel", accept: "bring" };
        let mut question = Question::new(words, format!("Use {title} in Moonship?"), lines, "Use It");
        question.check = Some(("Agents may use it, too".into(), false));
        let bring = Bring { source, title, page: Some(page), computer, again: None, agents: false };
        self.ask(view, Matter::Browser(Asked::Bring(Box::new(bring))), question);
    }

    /// The sign-ins of the profile that `profile` has them of, once more.
    pub(super) fn bring_again(&mut self, view: View, page: Option<u32>, profile: &str) {
        let Some(from) = self.own_profiles(view).brought(profile).cloned() else { return };
        let found = self.browsers_place().0.map(|home| cookies::chromium_sources(&home)).unwrap_or_default();
        let at = found.iter().position(|source| source.browser.name == from.browser && source.folder() == from.folder);
        let Some(at) = at else { return self.toast_failed(view, format!("That profile of {} is gone.", from.browser)) };
        let title = found[at].title(alone(&found, at));
        self.bring_now(view, Bring { source: found[at].clone(), title, page, computer: there(profile).0.unwrap_or_default().to_owned(), again: Some(profile.to_owned()), agents: false }, false);
    }

    /// Reads them, off the window's thread, as the system may ask the person.
    pub(super) fn bring_now(&mut self, view: View, what: Bring, agents: bool) {
        if on_its_way() {
            return self.toast_failed(view, "Sign-ins of another profile are on their way. Try again in a moment.");
        }
        let (source, keys) = (what.source.clone(), self.browsers_place().1);
        let read = job(view, "browser-profile", move || cookies::keychain::password(&keys, source.browser.engine).and_then(|password| cookies::read_all(&source, password.as_deref())));
        let says = self.toast_meanwhile(view, Some(Icon::Browser), format!("Bringing the sign-ins of {}…", what.title));
        let what = Bring { agents, ..what };
        BRINGING.set(Some(Bringing { view, says, what, step: Step::Reading(read), cookies: Vec::new(), skipped: 0, profile: String::new() }));
    }

    /// Goes on with what this window has on its way.
    pub(super) fn tend_bringing(&mut self, view: View) {
        enum Next {
            Read(cookies::Read),
            Failed(String),
            Copied,
        }
        let next = BRINGING.with_borrow(|bringing| {
            let bringing = bringing.as_ref().filter(|bringing| bringing.view == view)?;
            let lost = || Next::Failed("The sign-ins could not be read.".into());
            match &bringing.step {
                Step::Reading(read) => match read.try_recv() {
                    Ok(Ok(read)) => Some(Next::Read(read)),
                    Ok(Err(failure)) => Some(Next::Failed(failure.words(bringing.what.source.browser.name))),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => Some(lost()),
                },
                Step::Copying(copied) => (!matches!(copied.try_recv(), Err(mpsc::TryRecvError::Empty))).then_some(Next::Copied),
                Step::Making | Step::Giving => None,
            }
        });
        match next {
            None => {}
            Some(Next::Failed(why)) => self.not_brought(view, why),
            Some(Next::Read(read)) => self.brought_are_read(view, read),
            Some(Next::Copied) => self.give_brought(view),
        }
    }

    /// Their profile is made, where it is not there yet.
    fn brought_are_read(&mut self, view: View, read: cookies::Read) {
        let Some(what) = with(|bringing| {
            (bringing.cookies, bringing.skipped, bringing.step) = (read.cookies, read.skipped, Step::Making);
            bringing.what.clone()
        }) else {
            return;
        };
        if let Some(profile) = &what.again {
            return self.brought_goes(view, &profile.clone(), false);
        }
        if !what.computer.is_empty() {
            let taken = profiles_there::of(&what.computer).unwrap_or_else(|| Profiles::read(""));
            let name = taken.named_for(&what.title);
            let words = ["add", &name, if what.agents { "" } else { "alone" }];
            return self.ask_profiles(view, &what.computer, &words, profiles_there::Then::Bring);
        }
        let made = self.own_profiles(view).bring(what.source.browser.name, &what.source.folder(), &what.title, what.agents);
        match made.and_then(|id| self.keep_profiles(view).map(|()| id)) {
            Ok(id) => self.brought_goes(view, &id, true),
            Err(why) => self.not_brought(view, why),
        }
    }

    /// Another computer has the profile now, or has not.
    pub(super) fn made_there(&mut self, view: View, made: Result<String, String>) {
        let Some(what) = with(|bringing| bringing.what.clone()) else { return };
        let kept = made.and_then(|id| {
            let profile = said(&what.computer, &id);
            self.keeps_there(view, &what.computer, &id)?;
            self.own_profiles(view).comes_from(&profile, what.source.browser.name, &what.source.folder());
            self.keep_profiles(view)?;
            Ok(profile)
        });
        match kept {
            Ok(profile) => self.brought_goes(view, &profile, true),
            Err(why) => self.not_brought(view, why),
        }
    }

    /// What the sites of the profile keep beside cookies goes into the folder
    /// of a new one, before Chromium opens it.
    fn brought_goes(&mut self, view: View, profile: &str, new: bool) {
        if let Err(why) = self.browser_of(view, profile) {
            return self.not_brought(view, why);
        }
        let to = self.browser(view, &format!("folder {profile}")).ok().map(PathBuf::from).filter(|to| new && to.is_absolute());
        let copied = with(|bringing| {
            profile.clone_into(&mut bringing.profile);
            let source = bringing.what.source.clone();
            to.map(|to| bringing.step = Step::Copying(job(view, "browser-storage", move || cookies::copy_storage(&source, &to))))
        });
        if copied == Some(None) {
            self.give_brought(view);
        }
    }

    /// The browser gets the cookies: it tells once it has them.
    fn give_brought(&mut self, view: View) {
        let words = with(|bringing| {
            bringing.step = Step::Giving;
            crate::app::browser_profiles::import_words(&bringing.profile, &[], &bringing.cookies)
        });
        if let Some(words) = words
            && let Err(why) = self.give_cookies(view, &words)
        {
            self.not_brought(view, why);
        }
    }

    /// The browser has them: the page goes there, and those that are there load
    /// again.
    pub(super) fn sign_ins_came(&mut self, view: View) {
        let told = self.browser(view, "cookies-result").ok().and_then(|told| crate::chat::js::J::parse(&told)).unwrap_or_default();
        let Some(Bringing { says, what, skipped, profile, .. }) = BRINGING.take() else { return };
        self.meanwhile_over(says);
        if let Some(why) = told.str("error") {
            return self.toast_failed(view, why);
        }
        self.own_profiles(view).brought_now(&profile);
        // They are there, and only when they came is not kept: as they are
        // brought again that is said anew.
        let _ = self.keep_profiles(view);
        self.with_pages_in(view, &profile, |there, view, page, _| {
            let _ = there.browser(view, &format!("perform {page} reload"));
        });
        if let Some(page) = what.page {
            self.switch_page(view, page, &profile);
        }
        let left = skipped + told.num("failed").unwrap_or_default() as usize;
        let more = match left {
            0 => String::new(),
            1 => " One cookie could not be taken along.".to_owned(),
            left => format!(" {left} cookies could not be taken along."),
        };
        let name = &what.title;
        let words = if what.page.is_some() { format!("The page is in {name} now, with its sign-ins.{more}") } else { format!("{name} is here now, with its sign-ins.{more}") };
        self.toast(view, Some(Icon::Browser), words, None);
    }

    /// Nothing came of it, for this reason.
    fn not_brought(&mut self, view: View, why: String) {
        if let Some(Bringing { says, .. }) = BRINGING.take() {
            self.meanwhile_over(says);
        }
        self.toast_failed(view, why);
    }

    // The page.

    /// A page opens again in the profile chosen, in its place. One in which
    /// something was typed stays, and the other opens beside it.
    pub(super) fn switch_page(&mut self, view: View, page: u32, profile: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(key) = bar.browsers.key(page) else { return };
        let mut state = bar.browsers.state(key).cloned().unwrap_or_default();
        if state.profile == profile || state.profile.is_empty() && profile == DEFAULT {
            return;
        }
        if let Err(why) = self.browser_of(view, profile) {
            return self.toast_failed(view, why);
        }
        // What was said of a new one that a page went into is no longer so.
        let said: Vec<isize> = self.browser_more.switching.acts.extract_if(.., |(_, act)| matches!(act, Act::Name(_))).map(|(command, _)| command).collect();
        said.into_iter().for_each(|command| self.withdraw(command));
        // What a page says of itself comes a moment later: it is asked now.
        if !state.typed && !self.browser(view, &format!("typed {page}")).is_ok_and(|typed| typed == "1") {
            return self.move_page(view, page, profile);
        }
        state.read(&self.browser(view, &format!("state {page}")).unwrap_or_default());
        let from = self.bar.as_ref().and_then(|bar| bar.browsers.opener(key)).unwrap_or(0);
        let address = self.browser(view, &format!("address {page}")).unwrap_or_default();
        let url = Some(address.as_str()).filter(|url| url.contains("://"));
        let opened = self.opens_page_in(view, profile, from, url).and_then(|words| self.browser(view, &words));
        match opened.map(|number| number.trim().parse::<u32>()) {
            Ok(Ok(number)) => {
                // Light or dark, as somebody chose it for the page.
                if let Some(dark) = state.dark {
                    let _ = self.browser(view, &format!("perform {number} {}", if dark { "dark" } else { "light" }));
                }
                self.place_page(view, number, key, Opening::After(key));
                self.toast(view, Some(Icon::Browser), "What you typed stays in the tab before.", None);
            }
            Ok(Err(_)) => self.toast_failed(view, "The page could not be opened in that profile."),
            Err(why) => self.toast_failed(view, why),
        }
    }

    /// A new profile of a computer, which the page goes into at once.
    pub(super) fn new_profile_for(&mut self, view: View, page: u32, computer: &str) {
        let name = if computer.is_empty() { self.own_profiles(view).free_name() } else { profiles_there::of(computer).unwrap_or_else(|| Profiles::read("")).free_name() };
        self.change_profiles(view, computer, &["add", &name], Some(page));
    }

    /// It was made: its name can wait, and is a press away.
    pub(super) fn made_for(&mut self, view: View, page: u32, profile: &str) {
        self.switch_page(view, page, profile);
        let name = self.browser_profiles().name(profile);
        let command = self.offers_act(Act::Name(profile.to_owned()));
        self.toast(view, Some(Icon::Browser), format!("The page is in {name} now."), Some(("Name It", command)));
    }

    // The agents.

    /// An agent asked for a page of a profile that is not open to it: the
    /// person can open that with a press.
    pub(super) fn offer_profile(&mut self, view: View, computer: &str, asker: &Asker, id: &str) {
        let Some(key) = asker.key.clone().filter(|key| !key.is_empty()) else { return };
        let computer = if computer == "local" { "" } else { computer };
        let profile = said(computer, id);
        let offered = &mut self.browser_more.switching.offered;
        offered.retain(|(at, ..)| at.elapsed() < ONCE);
        if offered.iter().any(|(_, of, by)| *of == profile && *by == key) {
            return;
        }
        offered.push((Instant::now(), profile, key.clone()));
        let Some(name) = asker.find(id).map(|of| of.name.clone()) else { return };
        let place = if computer.is_empty() { String::new() } else { format!(" on {computer}") };
        let words = format!("{}{place} wants to use a page in the browser profile {name}.", asker.title);
        let command = self.offers_act(Act::Allow { computer: computer.to_owned(), id: id.to_owned(), key });
        self.toast(view, Some(Icon::Browser), words, Some(("Allow", command)));
        self.toast_says_next();
    }

    /// The command that does `act` once.
    fn offers_act(&mut self, act: Act) -> isize {
        let switching = &mut self.browser_more.switching;
        switching.acted = (switching.acted + 1) % 1000;
        let command = PRESS + switching.acted;
        switching.acts.push((command, act));
        if switching.acts.len() > 6 {
            switching.acts.remove(0);
        }
        command
    }

    /// Whether a command was what a toast here offered.
    pub(super) fn profile_command(&mut self, view: View, command: isize) -> bool {
        let Some(at) = self.browser_more.switching.acts.iter().position(|(of, _)| *of == command) else { return false };
        match self.browser_more.switching.acts.remove(at).1 {
            Act::Name(profile) => self.name_profile(view, profile),
            Act::Allow { computer, id, key } => {
                let agents = if computer.is_empty() { Some(self.own_profiles(view).agents_of(&id)) } else { profiles_there::of(&computer).map(|theirs| theirs.agents_of(&id)) };
                let Some(agents) = agents else { return true };
                let words = agents.with(&key, true).request(&id);
                self.change_profiles(view, &computer, &words.iter().map(String::as_str).collect::<Vec<_>>(), None);
            }
        }
        true
    }

    /// Has the list in front know what the profiles are called that its pages
    /// are in.
    pub(super) fn name_page_profiles(&mut self, view: View) {
        if self.bar.as_ref().is_none_or(|bar| bar.browsers.keys().next().is_none()) {
            return;
        }
        let named = self.named_profiles();
        if self.bar.as_mut().is_some_and(|bar| bar.name_profiles(named)) {
            view.request_frame();
        }
    }
}

/// Does something with the profile on its way.
fn with<R>(act: impl FnOnce(&mut Bringing) -> R) -> Option<R> {
    BRINGING.with_borrow_mut(|bringing| bringing.as_mut().map(act))
}

/// Whether a browser has no other profile than this.
fn alone(found: &[Source], at: usize) -> bool {
    found.iter().filter(|source| source.browser == found[at].browser).count() == 1
}

/// Runs `work` off the window's thread, which wakes for its answer.
fn job<T: Send + 'static>(view: View, name: &str, work: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let (tells, answer) = mpsc::channel();
    let waker = view.waker();
    let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
        if tells.send(work()).is_ok() {
            waker.wake();
        }
    });
    answer
}
