//! The pages of other computers' browsers in the windows here (ADR-0073). A
//! workspace of another computer has that one's browser, as it has its
//! Terminals: Chromium here draws the pages, and all that they load goes out
//! from there, by a door for each computer (`door`). What the agents there
//! want of a page comes from their Core (`shown`), which has the list of the
//! pages of every window; those that others show are quiet tabs here, and
//! come over with a press.
use super::pages::{stand_in, told};
use super::*;
use crate::app::browser_agents::{Asker, Verdict, judge};
use crate::app::browser_pane::elsewhere;
use crate::app::browser_profiles::{DEFAULT, PRIVATE, said, there};
use crate::app::shown::{self, Answers, There, Word};
use crate::app::sidebar::Opening;
use crate::app::windows::Role;
use crate::chat::js::J;
use std::cell::RefCell;
use std::os::unix::net::UnixStream;

/// How long a page has to answer an agent, as the command itself waits.
const ANSWERS: Duration = Duration::from_secs(40);

thread_local! {
    /// What the browser was told of the computers last: there is one for all
    /// windows.
    static TOLD: RefCell<String> = RefCell::default();
}

impl Viewer {
    /// Whether pages of a computer's browser can be opened here: of another
    /// one where the Moonship there knows of that.
    pub(super) fn has_browser_of(&self, route: &Connection) -> bool {
        self.browser_there() && (!route.remote() || shown::knows(route.name()))
    }

    /// Whether the computer in front is another one whose browser is used
    /// here.
    pub(super) fn browses_there(&self) -> bool {
        self.connection.remote() && self.has_browser()
    }

    /// The words that open a page from Terminal `from`, or a new one where
    /// `url` is none, in `profile`, as a page says one: where that is none, a
    /// page of this computer opens where the browser was told that those of
    /// the Terminal do. Once the browser has what it takes for that.
    pub(super) fn opens_page_in(&mut self, view: View, profile: &str, from: u32, url: Option<&str>) -> Result<String, String> {
        self.browser_of(view, profile)?;
        let (kind, url) = match url {
            None => ("new", String::new()),
            // A file, which a page is only where this App wrote it.
            Some(url) if super::drawn::is_ours(url) => ("show", format!(" {url}")),
            Some(url) => ("open", format!(" {url}")),
        };
        Ok(if profile.is_empty() { format!("{kind} {from}{url}") } else { format!("{kind}-in {profile} {from}{url}") })
    }

    /// Has the browser know the profile `profile` that a page is in or goes
    /// to, with the way out for the pages of its computer: why not, where that
    /// cannot be.
    pub(super) fn browser_of(&mut self, view: View, profile: &str) -> Result<(), String> {
        let (Some(computer), id) = there(profile) else {
            self.sync_browser_profiles(view);
            return Ok(());
        };
        let route = self.route_of(computer).ok_or_else(|| format!("{computer} is not connected."))?;
        shown::port(&route).map_err(|error| format!("The way to {computer} could not be made: {error}."))?;
        if !matches!(id, DEFAULT | PRIVATE) {
            self.keeps_there(view, computer, id);
        }
        self.sync_computers(view);
        Ok(())
    }

    /// Tells the browser of the computers whose pages are open here, each
    /// with the folder it keeps its sign-ins in and its door, when that
    /// changed.
    pub(super) fn sync_computers(&mut self, view: View) {
        if !self.browser_knows(view, "computers") {
            return;
        }
        let doors = shown::doors();
        let profiles = self.browser_profiles();
        let before = profiles.computers.len();
        let computers: Vec<J> = doors.into_iter().map(|(name, door)| {
            let folder = profiles.computer(&name).folder;
            let own = profiles.jars.iter().filter(|jar| jar.computer == name).map(|jar| J::obj().with("id", jar.id.as_str()).with("folder", jar.folder.as_str()));
            J::obj().with("profiles", J::Arr(own.collect())).with("name", name).with("folder", folder).with("door", u64::from(door))
        }).collect();
        let gone: Vec<J> = profiles.gone.iter().map(J::from).collect();
        let words = J::obj().with("computers", computers).with("gone", gone).text();
        let kept = if profiles.computers.len() == before { Ok(()) } else { profiles.save() };
        if let Err(why) = kept
            && let Some(bar) = &mut self.bar
        {
            bar.word = Some(why);
        }
        if TOLD.with_borrow(|told| *told == words) {
            return;
        }
        let Ok(left) = self.browser(view, &format!("computers {words}")) else { return };
        TOLD.set(words);
        self.forget_removed(&left);
    }

    /// Has each connected computer know the pages this App shows of its
    /// browser, and does what it has to say. The main window does, for all.
    pub(super) fn tend_shown(&mut self, view: View) {
        if self.role != Role::Main || !self.browser_there() {
            return;
        }
        // A computer can be removed from anywhere, also while no window is
        // open.
        let kept: Vec<String> = self.browser_profiles().computers.iter().map(|computer| computer.name.clone()).collect();
        for computer in kept.into_iter().filter(|name| self.fleet.removed(name)).collect::<Vec<_>>() {
            self.browser_goes(view, &computer);
        }
        let ways = std::iter::once(&self.connection).chain(self.fleet.answering());
        let ways: Vec<_> = ways.map(|way| (way.clone(), self.fleet.ends_at(way.name()))).collect();
        shown::tend(&ways, view.waker());
        self.sync_computers(view);
        for (computer, word) in shown::hear() {
            match word {
                Word::Asks { call, terminal, args, who } => self.page_asked(view, &computer, call, terminal, &args, &who),
                // Its site is not asked: a person has it in another window, or
                // closed it there.
                Word::Taken(page) => {
                    let _ = self.browser(view, &format!("drop {page}"));
                }
                Word::Open(there) => {
                    let Some(to) = shown::asked_by(&computer, there.number) else { continue };
                    if to == view {
                        self.page_comes(view, &computer, &there);
                    } else {
                        windows::have(to, move |window, view| window.page_comes(view, &computer, &there));
                    }
                }
                // What broke off as the computer went is loaded once more.
                Word::Stands(true) => {
                    if computer != "local" {
                        let _ = self.browser(view, &format!("retry {computer}"));
                        self.ask_profiles(view, &computer, &["list"], super::profiles_there::Then::Nothing);
                    }
                    windows::wake_all();
                }
                Word::Stands(false) | Word::Theirs => windows::wake_all(),
                Word::Number(..) | Word::Others(_) => {}
            }
        }
    }

    /// An agent in Terminal `terminal` of `computer` wants something of a
    /// page: of that one's browser it has the pages of the profiles that are
    /// open to it, and of no other any. `who` says which agent it is, and what
    /// is open to it (`browser_agents`).
    fn page_asked(&mut self, view: View, computer: &str, call: u32, terminal: u32, args: &[String], who: &[u8]) {
        let Some(answers) = shown::answers(computer) else { return };
        let of = if computer == "local" { "" } else { computer };
        let asker = Asker::read(who).unwrap_or_else(|| self.asker_of_before(of, terminal));
        let by = if of.is_empty() { "-" } else { of };
        let args = match judge(&asker, of, args, |page| self.browser(view, &format!("page-profile {by} {terminal} {page}")).unwrap_or_default()) {
            Verdict::Ask(args) => args,
            Verdict::Told(told) => return answers.give(call, Ok(format!("{told}\n").into_bytes())),
            Verdict::Refused(why, closed) => {
                if let Some(id) = closed {
                    self.offer_profile(view, computer, &asker, &id);
                }
                return answers.give(call, Err(why));
            }
        };
        // Where a page opens in a profile of that computer, that has its place
        // here from now on, by the name and the mark it has there.
        let profile = args.iter().position(|arg| arg == "--profile").and_then(|at| args.get(at + 1)).cloned().unwrap_or_else(|| said(of, DEFAULT));
        if let (Some(computer), id) = there(&profile)
            && let Some(of) = asker.find(id)
        {
            self.jar_there(view, computer, id, &of.name, of.colour);
        }
        let lists = args.first().is_some_and(|word| word == "list").then_some(asker);
        let asked = self.browser_of(view, &profile).and_then(|()| {
            if let Some(told) = stand_in(|browser| browser.agent(of, terminal, &args)) {
                answers.give(call, told.map(|told| shows(lists.as_ref(), told)));
                return Ok(None);
            }
            let (mine, theirs) = UnixStream::pair().map_err(|error| error.to_string())?;
            desktop::browser::submit(of, terminal, args.join("\0").as_bytes(), theirs)?;
            Ok(Some(mine))
        });
        match asked {
            Ok(None) => {}
            Ok(Some(told)) => gives(answers, call, told, lists),
            Err(why) => answers.give(call, Err(why)),
        }
    }

    /// Who asks, where the Core of the computer says nothing of that yet: of
    /// another computer one that has all its pages in one profile; here an
    /// agent that nobody knows.
    fn asker_of_before(&mut self, of: &str, terminal: u32) -> Asker {
        if !of.is_empty() {
            return Asker::of_before();
        }
        let root = self.local_bar().and_then(|(_, bar)| bar.workspace_of(terminal)).map(|ws| ws.root.clone()).unwrap_or_default();
        Asker::of(self.browser_profiles(), Some(""), "", &root)
    }

    /// A page of `computer` that another window shows opens in this one, at
    /// its address: once this window has it, that one lets go of it.
    fn page_comes(&mut self, view: View, computer: &str, there: &There) {
        let url = Some(there.url.as_str()).filter(|url| url.contains("://"));
        // In the profile it is in there: a computer of before says none.
        let of = if computer == "local" { "" } else { computer };
        let id = if there.profile.is_empty() { DEFAULT } else { &there.profile };
        let opened = self.opens_page_in(view, &said(of, id), there.terminal, url).and_then(|words| self.browser(view, &words));
        let number = match opened.map(|told| told.trim().parse::<u32>()) {
            Ok(Ok(number)) => number,
            Ok(Err(_)) => return self.toast_failed(view, "Cannot open the page here: the browser did not open it."),
            Err(why) => return self.toast_failed(view, format!("Cannot open the page here: {why}")),
        };
        shown::is(number, computer, there.number);
        self.paint_pages(view);
        let front = self.connection.name() == computer;
        let Some(bar) = self.route_of(computer).and_then(|route| self.bar_of(&route)) else { return };
        let key = match bar.browsers.key(elsewhere(there.number)) {
            Some(key) => {
                bar.browsers.renumber(elsewhere(there.number), number);
                key
            }
            None => bar.open_page(number, there.terminal, Opening::Tab).0,
        };
        if front {
            self.page_gives_way(view);
            self.page_placed(view, number, key, true);
        } else {
            self.read_title(view, number);
            self.ask_page_state(view, number);
        }
    }

    /// Has the page of a tab come here where another window shows it: whether
    /// it is one.
    pub(super) fn page_wanted(&mut self, view: View, key: u32) -> bool {
        let Some(number) = self.bar.as_ref().and_then(|bar| bar.browsers.there(key)).map(|there| there.number) else { return false };
        if !shown::take(self.connection.name(), number, view) {
            let name = if self.connection.remote() { self.connection.name() } else { "Moonship" };
            self.toast_failed(view, format!("Cannot open the page here: {name} does not answer."));
        }
        true
    }

    /// The person is at this window: an agent's next page opens in the one
    /// they used its Terminal in last.
    pub(super) fn tell_used(&self) {
        if self.role != Role::One && self.browser_there() {
            shown::used(self.connection.name(), self.panes.iter().map(|pane| pane.id));
        }
    }

    /// Each list here has the pages of its computer that other windows show,
    /// and tells what is new of its own. Those in front say it over themselves
    /// where their computer does not answer.
    pub(super) fn tend_page_lists(&mut self, view: View) {
        if self.role == Role::One || !self.browser_there() {
            return;
        }
        let lost = self.lost_word().filter(|_| self.connection.remote());
        let mut changed = self.bar.as_mut().is_some_and(|bar| bar.tell_away(lost));
        let front = self.bar.as_mut().map(|bar| (self.connection.name(), bar));
        for (computer, bar) in front.into_iter().chain(self.fleet.bars_mut()) {
            changed |= shown::theirs(computer, |theirs| bar.pages_there(theirs));
            if let Some(rows) = bar.page_news(computer) {
                shown::tell(rows);
            }
        }
        if changed {
            view.request_frame();
        }
    }

    /// The name of the computer whose list a page is in, in front here or not:
    /// of one that no list took in yet that of what opened it.
    fn page_list(&mut self, view: View, number: u32) -> String {
        if let Some(computer) = self.list_with(number) {
            return computer;
        }
        let origin = self.browser(view, &format!("origin {number}")).unwrap_or_default();
        let opener = origin.strip_prefix("page ").and_then(|page| page.trim().parse().ok());
        opener.and_then(|page| self.list_with(page)).unwrap_or_else(|| self.browser_with(view, number))
    }

    /// The name of the computer whose list has a page, shown there or closed a
    /// moment ago.
    fn list_with(&self, number: u32) -> Option<String> {
        let has = |bar: &Bar| bar.browsers.key(number).is_some() || bar.browsers.hides(number);
        if self.bar.as_ref().is_some_and(has) {
            return Some(self.connection.name().to_owned());
        }
        self.fleet.every_bar().find(|(_, _, bar, _)| has(bar)).map(|(name, ..)| name.to_owned())
    }

    /// The list that has a page, in front or not.
    pub(super) fn page_bar(&mut self, number: u32) -> Option<&mut Bar> {
        let route = self.route_of(&self.list_with(number)?)?;
        self.bar_of(&route)
    }

    /// The name of the computer whose browser a page is in, as the browser has
    /// it.
    pub(super) fn browser_with(&mut self, view: View, number: u32) -> String {
        let computer = self.browser(view, &format!("computer-of {number}")).unwrap_or_default();
        if computer.is_empty() { "local".to_owned() } else { computer }
    }

    /// The same as its list knows it: empty for this one's.
    pub(super) fn page_computer(&self, number: u32) -> &str {
        let lists = self.bar.iter().chain(self.fleet.every_bar().map(|(_, _, bar, _)| bar));
        lists.filter_map(|bar| bar.browsers.state(bar.browsers.key(number)?)?.computer()).next().unwrap_or_default()
    }

    /// What the browser told of a page: the list that has it takes it in,
    /// whichever computer is in front.
    pub(super) fn page_event(&mut self, view: View, number: u32, what: u32) {
        if what == told::CLOSED {
            shown::gone(number);
        }
        let computer = if number == 0 { self.connection.name().to_owned() } else { self.page_list(view, number) };
        if computer == self.connection.name() {
            self.page_told(view, number, what);
        } else {
            self.page_told_meanwhile(view, &computer, number, what);
        }
    }

    /// Whether the browser of a computer keeps anything here.
    pub(super) fn browser_keeps(&mut self, computer: &str) -> bool {
        self.browser_there() && self.browser_profiles().computers.iter().any(|kept| kept.name == computer)
    }

    /// A computer was removed, and its browser with it: the pages of its
    /// workspaces close, and what it kept here goes.
    fn browser_goes(&mut self, view: View, computer: &str) {
        let name = computer.to_owned();
        let close = move |there: &mut Viewer, view: View| {
            let listed = there.list_named(&name).map(|bar| bar.browsers.in_profiles().map(|(page, _)| page).collect::<Vec<_>>());
            for page in there.fleet.leave_behind(&name).into_iter().chain(listed.into_iter().flatten()) {
                let _ = there.browser(view, &format!("drop {page}"));
            }
        };
        close(self, view);
        for other in windows::others(view) {
            windows::have(other, close.clone());
        }
        shown::forget(computer);
        let profiles = self.browser_profiles();
        profiles.forget_computer(computer);
        if let Err(why) = profiles.save() {
            self.toast_failed(view, why);
        }
        self.sync_computers(view);
        // Settings may show just that one.
        view.request_frame();
    }
}

/// What the browser told, as whoever asks may read it: of a list of pages the
/// rows by the profiles that are open to it.
fn shows(lists: Option<&Asker>, told: Vec<u8>) -> Vec<u8> {
    match lists {
        Some(asker) => asker.lists(told),
        None => told,
    }
}

/// Hands on what the browser says to an agent, once it does.
fn gives(answers: Answers, call: u32, mut told: UnixStream, lists: Option<Asker>) {
    let waits = move || answers.give(call, crate::browser::told(&mut told, ANSWERS).map(|told| shows(lists.as_ref(), told)));
    let _ = std::thread::Builder::new().name("page-answer".into()).spawn(waits);
}
