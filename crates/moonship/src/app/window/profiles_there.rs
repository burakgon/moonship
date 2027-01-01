//! The browser profiles of the other computers, as each of them says them
//! (ADR-0088): asked for as it connects, before their menu opens and now and
//! then while it is in front, and changed there by the same request. What a
//! person signs in to in one of them here is kept in a folder of its own
//! beside this computer's profiles.
use super::*;
use crate::app::browser_profiles::{DEFAULT, GONE, Profiles, said};
use std::cell::RefCell;
use std::collections::HashMap;

/// How long a computer has to answer, and how old an answer of the one in
/// front gets before it is asked again.
const WAITS: Duration = Duration::from_secs(15);
const FRESH: Duration = Duration::from_secs(60);

#[derive(Default)]
struct There {
    /// None where it did not say yet, or its Moonship knows nothing of them:
    /// all its pages are in one profile then.
    profiles: Option<Profiles>,
    asked: Option<Instant>,
}

thread_local! {
    /// By the names of the computers: one list for all windows.
    static THERE: RefCell<HashMap<String, There>> = RefCell::default();
}

/// What follows once a computer has done what it was asked.
#[derive(Clone, Copy)]
pub(super) enum Then {
    Nothing,
    /// This page goes into the profile that was made.
    Page(u32),
    /// What is brought from a browser here goes into it.
    Bring,
}

/// What was asked of a computer about its profiles.
pub(super) struct Asking {
    computer: String,
    answer: mpsc::Receiver<Result<String, String>>,
    /// Nothing was to change there: that it does not answer is no news.
    list: bool,
    /// The profile it was asked to remove.
    removes: Option<String>,
    then: Then,
}

/// The profiles of a computer, where it said them.
pub(super) fn of(computer: &str) -> Option<Profiles> {
    THERE.with_borrow(|there| there.get(computer)?.profiles.clone())
}

/// Those of every computer that said them, by its name.
pub(super) fn all() -> Vec<(String, Profiles)> {
    THERE.with_borrow(|there| there.iter().filter_map(|(computer, there)| Some((computer.clone(), there.profiles.clone()?))).collect())
}

impl Viewer {
    /// Asks a computer for its browser's profiles, or has it change them, by
    /// the words of the request after `browser`.
    pub(super) fn ask_profiles(&mut self, view: View, computer: &str, words: &[&str], then: Then) {
        let list = matches!(words, ["list"]);
        let removes = if let ["remove", id] = words { Some((*id).to_owned()) } else { None };
        let Some(route) = self.route_of(computer) else {
            if !list {
                self.not_asked(view, then, format!("{computer} is not connected."));
            }
            return;
        };
        let words: Vec<String> = std::iter::once("browser").chain(words.iter().copied()).map(str::to_owned).collect();
        THERE.with_borrow_mut(|there| there.entry(computer.to_owned()).or_default().asked = Some(Instant::now()));
        let (tells, answer) = mpsc::channel();
        let waker = view.waker();
        let asks = move || {
            if tells.send(route.profiles_within(&words, WAITS)).is_ok() {
                waker.wake();
            }
        };
        if std::thread::Builder::new().name("browser-profiles".into()).spawn(asks).is_ok() {
            self.browser_more.asking.push(Asking { computer: computer.to_owned(), answer, list, removes, then });
        }
    }

    /// What was asked came to nothing, for this reason.
    fn not_asked(&mut self, view: View, then: Then, why: String) {
        match then {
            Then::Bring => self.made_there(view, Err(why)),
            Then::Nothing | Then::Page(_) => self.toast_failed(view, why),
        }
    }

    /// Those of the computer in front are asked for anew where what it said is
    /// older than that.
    pub(super) fn renew_profiles_there(&mut self, view: View, older: Duration) {
        if self.browses_there() {
            self.renew_profiles_of(view, &self.connection.clone(), older);
        }
    }

    /// The same of every computer that is connected, for a list of them all.
    pub(super) fn renew_every_profiles(&mut self, view: View, older: Duration) {
        let routes: Vec<Connection> = self.fleet.routes().into_iter().chain([self.connection.clone()]).filter(|route| route.name() != "local").collect();
        for route in routes {
            self.renew_profiles_of(view, &route, older);
        }
    }

    fn renew_profiles_of(&mut self, view: View, route: &Connection, older: Duration) {
        let fresh = THERE.with_borrow(|there| there.get(route.name()).and_then(|there| there.asked).is_some_and(|at| at.elapsed() < older));
        if !fresh && !route.stale() {
            self.ask_profiles(view, route.name(), &["list"], Then::Nothing);
        }
    }

    /// Takes in what was answered since.
    pub(super) fn tend_profiles_there(&mut self, view: View) {
        if self.browser_page_shown() {
            self.renew_every_profiles(view, FRESH);
        } else if self.bar.as_ref().and_then(Bar::page_in_front).is_some() {
            self.renew_profiles_there(view, FRESH);
        }
        let mut answers = Vec::new();
        self.browser_more.asking.retain(|asking| match asking.answer.try_recv() {
            Ok(answer) => {
                answers.push((asking.computer.clone(), asking.list, asking.removes.clone(), asking.then, answer));
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
        });
        for (computer, list, removes, then, answer) in answers {
            match answer {
                Ok(told) => {
                    self.told_there(view, &computer, &told, removes.as_deref());
                    let made = crate::chat::js::J::parse(&told).and_then(|told| told.str("made").map(str::to_owned));
                    match (then, made) {
                        (Then::Page(page), Some(made)) => self.made_for(view, page, &said(&computer, &made)),
                        (Then::Bring, Some(made)) => self.made_there(view, Ok(made)),
                        (Then::Bring, None) => self.made_there(view, Err(format!("{computer} made no profile."))),
                        _ => {}
                    }
                }
                // One of before says that it does not know the word.
                Err(_) if list => {}
                // It went before: what it kept here goes now.
                Err(why) if removes.is_some() && why.contains(GONE) => self.heard_there(view, &computer, &Profiles::read(""), removes.as_deref()),
                // What was shown as done meanwhile is not.
                Err(why) => {
                    self.ask_profiles(view, &computer, &["list"], Then::Nothing);
                    self.not_asked(view, then, why);
                }
            }
        }
    }

    /// A computer said its profiles, as it was asked to remove `removed` of
    /// them or for no such reason.
    fn told_there(&mut self, view: View, computer: &str, told: &str, removed: Option<&str>) {
        let Some(theirs) = Profiles::read_told(told) else { return };
        self.heard_there(view, computer, &theirs, removed);
        let changed = THERE.with_borrow_mut(|there| {
            let there = there.entry(computer.to_owned()).or_default();
            let changed = there.profiles.as_ref() != Some(&theirs);
            there.profiles = Some(theirs);
            changed
        });
        if changed {
            windows::wake_all();
        }
    }

    /// What each of its profiles keeps here goes by that, and the pages close
    /// of those that somebody removed.
    fn heard_there(&mut self, view: View, computer: &str, theirs: &Profiles, removed: Option<&str>) {
        let own = self.own_profiles(view);
        let kept: Vec<String> = own.jars.iter().filter(|jar| jar.computer == computer).map(|jar| jar.id.clone()).collect();
        // What cannot be written down now is heard again with the next answer.
        if !own.hears(computer, theirs, removed) || self.keep_profiles(view).is_err() {
            return;
        }
        let own = self.browser_profiles();
        let gone: Vec<String> = kept.into_iter().filter(|id| own.jar_of(computer, id).is_none()).collect();
        for id in gone {
            self.close_pages_in(view, &said(computer, &id));
        }
        self.sync_computers(view);
    }

    /// Has a place here for what profile `id` of `computer` keeps, called and
    /// marked so: why not, where there is none and it cannot be kept.
    pub(super) fn jar_there(&mut self, view: View, computer: &str, id: &str, name: &str, colour: usize) -> Result<(), String> {
        if !self.own_profiles(view).jar(computer, id, name, colour) {
            return Ok(());
        }
        let kept = self.keep_profiles(view);
        if self.browser_profiles().jar_of(computer, id).is_some() { Ok(()) } else { kept }
    }

    /// The same as that computer said it, or as it was called here before.
    pub(super) fn keeps_there(&mut self, view: View, computer: &str, id: &str) -> Result<(), String> {
        let known = of(computer).and_then(|theirs| theirs.find(id).map(|profile| (profile.name.clone(), profile.colour)));
        match known {
            Some((name, colour)) => self.jar_there(view, computer, id, &name, colour),
            None if self.browser_profiles().jar_of(computer, id).is_some() => Ok(()),
            None => self.jar_there(view, computer, id, "", 0),
        }
    }

    /// Changes the profiles of a computer, `""` for this one, by the words of
    /// a request. `page` goes into the profile that is made by it. What is
    /// asked of another computer shows here at once, and what comes of it as
    /// that one answers.
    pub(super) fn change_profiles(&mut self, view: View, computer: &str, words: &[&str], page: Option<u32>) {
        if !computer.is_empty() {
            if !matches!(words, ["add" | "remove", ..]) && self.route_of(computer).is_some() {
                THERE.with_borrow_mut(|there| there.get_mut(computer)?.profiles.as_mut()?.does(words).ok());
                windows::wake_all();
            }
            return self.ask_profiles(view, computer, words, page.map_or(Then::Nothing, Then::Page));
        }
        match self.own_profiles(view).does(words) {
            Ok(made) => {
                if self.keeps_profiles(view)
                    && let (Some(page), Some(made)) = (page, made)
                {
                    self.made_for(view, page, &made);
                }
            }
            Err(why) => self.toast_failed(view, why),
        }
    }

    /// The profile a new page of the workspace in front opens in, as a page
    /// says it: in a workspace of another computer the one that computer says
    /// for its project, and here none, as the browser knows that itself.
    pub(super) fn opens_here(&self, from: u32) -> String {
        if !self.browses_there() {
            return String::new();
        }
        let computer = self.connection.name();
        let root = self.bar.as_ref().and_then(|bar| bar.workspace_of(from)).map(|ws| ws.root.clone()).unwrap_or_default();
        let id = of(computer).and_then(|theirs| theirs.opens_in(None, &root));
        said(computer, id.as_deref().unwrap_or(DEFAULT))
    }

    /// The profiles that a page of the workspace in front can be in, each as a
    /// page says it, with its name and the colour of its mark: in one of
    /// another computer that one's first, then this one's, which say so.
    pub(super) fn named_profiles(&mut self) -> Vec<(String, String, Option<[u8; 3]>)> {
        let there = self.browses_there().then(|| self.connection.name().to_owned());
        let mut named = Vec::new();
        if let Some(computer) = &there {
            let theirs = of(computer).unwrap_or_else(|| Profiles::read(""));
            named.extend(theirs.ids().into_iter().map(|id| (said(computer, &id), theirs.name(&id), theirs.colour(&id))));
            // One it did not say yet goes by the name it had here.
            let own = self.browser_profiles();
            for jar in own.jars.iter().filter(|jar| jar.computer == *computer && theirs.find(&jar.id).is_none()) {
                let id = said(computer, &jar.id);
                named.push((id.clone(), own.name(&id), own.colour(&id)));
            }
        }
        let own = self.browser_profiles();
        let place = if there.is_some() { format!(" · {THIS}") } else { String::new() };
        named.extend(own.ids().into_iter().map(|id| {
            let (name, colour) = (format!("{}{place}", own.name(&id)), own.colour(&id));
            (id, name, colour)
        }));
        named
    }
}

/// What this computer is called beside another.
pub(super) const THIS: &str = if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" };
