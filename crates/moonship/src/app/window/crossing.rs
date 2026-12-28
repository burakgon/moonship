//! All of a chat goes on on another computer, with its code (0.51, ADR-0084),
//! as the window has it: the computers in the chat's "…", each with the accounts
//! of its agent there and what those have left; the question before it goes,
//! which says what would go and where to once both computers told that; and the
//! way to it once it is open there, for a person who waited for it, and later
//! from the one it left.
//!
//! This computer's Moonship has it carried (`projects::across::way`), whichever
//! two they are, as it has the way to both. How far it is stands in the chat's
//! own state, and over its field (`talk/carried.rs`).
use super::carried::{left_of, whose};
use super::confirm::{Asked, Matter};
use super::menu::{Menu, Offer};
use super::navigation::Standing;
use super::upkeep::{Look, asked};
use super::*;
use crate::agents::Agent;
use crate::app::new_tab::Profile;
use crate::app::new_work::{begin, world::Link};
use crate::app::page;
use crate::app::question::{Question, Tone, Words};
use crate::app::talk::carried::{COMPUTER, Stands, There};
use crate::chat::js::J;

/// How long the question waits for what an account there has left, once both
/// computers said what would go: nothing in it moves after it says that.
const LEFT: Duration = Duration::from_secs(4);
/// How long the chat's own state may take to say that it is on its way, once
/// it is.
const SOON: Duration = Duration::from_secs(3);
/// The most of the name of what runs in the background that is said.
const NAMED: usize = 40;
/// From how many bytes on it is said how much goes over the line.
const MUCH: f64 = 20e6;

/// A chat that is asked about before it goes to another computer.
pub(super) struct Crossing {
    route: Connection,
    terminal: u32,
    place: Place,
    stands: Stands,
    /// Its turn runs: it goes once that is over.
    works: bool,
    look: Look<Told>,
    told: Option<Told>,
    since: Instant,
    /// The question says all of it.
    filled: bool,
    /// The person would rather have another computer.
    pub(super) another: bool,
}

impl Crossing {
    /// Whether it is about the chat of `terminal`.
    pub(super) fn of(&self, route: &Connection, terminal: impl Fn(u32) -> bool) -> bool {
        self.route.same(route) && terminal(self.terminal)
    }
}

/// Where one can go on: a computer, by its name in the fleet and as a person
/// reads that, and the account of its agent there.
#[derive(Clone)]
struct Place {
    computer: String,
    called: String,
    /// The way there: none while it is not connected.
    route: Option<Connection>,
    /// None where this window has no list of them: that computer chooses.
    profile: Option<Profile>,
}

impl Place {
    /// "studio", or "studio as Work" where `several` accounts are there.
    fn title(&self, several: bool) -> String {
        match self.profile.as_ref().filter(|_| several) {
            Some(profile) => format!("{} as {}", self.called, profile.called()),
            None => self.called.clone(),
        }
    }
}

/// What would go and where to, as both computers say it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Told {
    size: f64,
    behind: Vec<String>,
    code: Option<Code>,
    /// The folder it goes into there, and whether that is made for it.
    folder: String,
    made: bool,
    why: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Code {
    name: String,
    branch: String,
    commits: u32,
    changed: u32,
    private: Vec<String>,
}

impl Told {
    fn read(body: &str) -> Option<Self> {
        let told = J::parse(body)?;
        let word = |of: &J, key: &str| of.str(key).unwrap_or_default().to_owned();
        let count = |of: &J, key: &str| of.num(key).unwrap_or_default().max(0.) as u32;
        let code = told.get("code").map(|code| Code {
            name: word(code, "name"),
            branch: word(code, "branch"),
            commits: count(code, "commits"),
            changed: count(code, "changed"),
            private: code.arr("private").iter().filter_map(|file| file.str("path")).map(str::to_owned).collect(),
        });
        let place = told.get("place");
        Some(Self {
            size: told.num("size").unwrap_or_default(),
            behind: told.arr("behind").iter().filter_map(J::as_str).map(str::to_owned).collect(),
            code,
            folder: place.map(|place| word(place, "folder")).unwrap_or_default(),
            made: place.is_some_and(|place| place.str("how") == Some("made")),
            why: told.str("why").map(str::to_owned),
        })
    }

    fn private(&self) -> &[String] {
        self.code.as_ref().map_or(&[], |code| &code.private)
    }
}

fn many(n: u32, one: &str, more: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {more}") }
}

/// What the question says under its title once both computers told: what goes,
/// where it goes, through whom and what that costs, and what stays.
fn lines(told: &Told, stands: &Stands, works: bool, who: Option<String>) -> Vec<(Tone, String)> {
    if let Some(why) = &told.why {
        return vec![(Tone::Busy, why.clone())];
    }
    let with = if told.code.is_some() { " with its code" } else { "" };
    let once = if works { ", once this turn ends" } else { "" };
    let mut lines = vec![format!("The whole conversation goes there{with}{once}. This one stays to be read.")];
    match &told.code {
        Some(code) => {
            let on = if code.branch.is_empty() { String::new() } else { format!(" on {}", code.branch) };
            let mut along = Vec::new();
            if code.commits > 0 {
                along.push(many(code.commits, "commit that no server has", "commits that no server has"));
            }
            if code.changed > 0 {
                along.push(many(code.changed, "file changed since", "files changed since"));
            }
            let along = if along.is_empty() { String::new() } else { format!(", with {}", along.join(" and ")) };
            lines.push(format!("{}{on} goes along as it is{along}.", code.name));
            lines.push(if told.made { format!("It is not there yet, so it is made in {}.", told.folder) } else { format!("There it is in {}. Where that has other work, it gets a folder of its own.", told.folder) });
        }
        None => lines.push("Its folder is in no repository, so the files in it stay here.".into()),
    }
    lines.extend(who);
    lines.push(format!("It reads the whole conversation once more{}.", stands.tokens.map(|n| format!(": about {} tokens", crate::app::talk::tokens(n))).unwrap_or_default()));
    if told.size >= MUCH {
        lines.push(format!("About {} MB are sent.", (told.size / 1e6).round()));
    }
    if !told.behind.is_empty() {
        let names: Vec<String> = told.behind.iter().map(|name| super::takeback::short(name, NAMED)).collect();
        lines.push(format!("What runs in the background stays here: {}.", page::names(&names)));
    }
    match told.private() {
        [] => {}
        [one] => lines.push(format!("{one} may hold a key, so it stays here unless you send it along.")),
        several => lines.push(format!("{} may hold keys, so they stay here unless you send them along.", page::names(several))),
    }
    lines.into_iter().map(|line| (Tone::Plain, line)).collect()
}

/// The box of the question: the files with keys in them, or else that a turn
/// its plan stopped goes on at once. Neither is ticked.
fn ticked(told: &Told, stands: &Stands) -> Option<(String, bool)> {
    let says = match told.private() {
        _ if told.why.is_some() => return None,
        [] if stands.stopped => "Send “continue” there at once".to_owned(),
        [] => return None,
        [one] => format!("Send {one} along"),
        several => format!("Send these {} files along", several.len()),
    };
    Some((says, false))
}

/// As an order names a computer: this one has no name there.
fn on(name: &str) -> &str {
    if name == "local" { "" } else { name }
}

/// A row for each of these.
fn place_rows(view: View, menu: &mut Menu, id: u32, places: &[Vec<Place>]) {
    for there in places {
        there.iter().for_each(|to| place_row(view, menu, id, format!("{}…", to.title(there.len() > 1)), to));
    }
}

/// One that is not connected says so; the others say what their plan has left.
fn place_row(view: View, menu: &mut Menu, id: u32, title: String, to: &Place) {
    let profile = to.profile.as_ref().map(|profile| profile.id.clone()).unwrap_or_default();
    menu.add(title, Offer::CarryTo(id, to.computer.clone(), profile));
    let Some(there) = &to.route else {
        menu.line("Not connected");
        return menu.off();
    };
    if let Some(profile) = &to.profile {
        there.ask_usage(std::slice::from_ref(&profile.id), &view.waker(), false);
        if let Some(left) = left_of(there, profile) {
            menu.key(&left.row);
        }
    }
}

/// What was asked of this computer's Moonship: that the chat of `terminal` goes
/// to `to`, and where the person was as they asked. Only there it comes in
/// front.
pub(super) struct Sent {
    route: Connection,
    terminal: u32,
    to: String,
    from: Standing,
    /// When the chat had gone elsewhere before.
    before: Option<f64>,
    /// Whether it is on its way, once that is known; and since when.
    answer: Result<mpsc::Receiver<Result<(), String>>, Instant>,
}

impl Viewer {
    fn agent_of(&self, id: u32) -> Option<(Agent, String)> {
        let bar = self.bar.as_ref()?;
        let own = bar.profile_of(id);
        let agent = own.map(|own| own.agent).or_else(|| bar.agent_in(id))?;
        Some((agent, own.map_or_else(|| agent.name().to_owned(), |own| own.id.clone())))
    }

    /// Where the chat of `id` can go on, computer by computer, each once for
    /// every account of its agent there that is not left out of the choices.
    fn places(&self, id: u32) -> Vec<Vec<Place>> {
        let Some((agent, _)) = self.agent_of(id) else { return Vec::new() };
        let called = |name: &str| self.bar.as_ref().map_or_else(|| name.to_owned(), |bar| bar.computer_called(name));
        if !self.main() {
            // The main window has the lists of the others.
            let ways = windows::ways().into_iter().filter(|way| way.name() != self.connection.name());
            return ways.map(|way| vec![Place { computer: way.name().to_owned(), called: called(way.name()), route: Some(way), profile: None }]).collect();
        }
        let others = self.world().0.into_iter().filter(|there| there.name != self.connection.name());
        let of = |there: crate::app::new_work::world::Computer<'_>| {
            let route = (there.link == Link::There).then(|| there.route.clone());
            let place = |profile: Option<&Profile>| Place { computer: there.name.to_owned(), called: there.called.clone(), route: route.clone(), profile: profile.cloned() };
            let accounts = there.bar.projects.profiles.iter().flatten().filter(|to| to.agent == agent && !to.hidden);
            let all: Vec<_> = accounts.filter(|_| route.is_some()).map(|to| place(Some(to))).collect();
            if all.is_empty() { vec![place(None)] } else { all }
        };
        others.map(of).collect()
    }

    /// Puts them into the menu of the chat of `id`: the one by its name, of
    /// several each in a menu beside the row. One that is not connected says so.
    pub(super) fn computer_items(&self, view: View, menu: &mut Menu, id: u32) {
        let route = &self.connection;
        if !self.talks.can(route, id, COMPUTER) || self.talks.on_its_way(route, id) {
            return;
        }
        let places = self.places(id);
        match places.iter().flatten().collect::<Vec<_>>().as_slice() {
            [] => {}
            [to] => place_row(view, menu, id, format!("Continue on {}…", to.called), to),
            _ => {
                let mut sub = Menu::new();
                place_rows(view, &mut sub, id, &places);
                menu.sub("Continue on", sub);
            }
        }
    }

    /// Its agent asks for it to go on on the computer called so: the question
    /// about that, with the way to another one; where that is none of these, a
    /// menu of those that there are.
    pub(super) fn choose_computer(&mut self, view: View, id: u32, called: &str) {
        let places = self.places(id);
        let named = self.named(called).filter(|name| places.iter().flatten().any(|to| to.computer == *name && to.route.is_some()));
        match named {
            Some(name) => self.ask_crossing(view, id, &name, "", places.iter().flatten().nth(1).is_some()),
            None if places.is_empty() => self.no_computer(view, called),
            None => self.other_computers(view, id),
        }
    }

    fn other_computers(&mut self, view: View, id: u32) {
        let mut menu = Menu::new();
        menu.heading("Continue on");
        place_rows(view, &mut menu, id, &self.places(id));
        self.offer_at(view, menu, None);
    }

    /// The question before the chat of `id` goes on on the computer `to`, as
    /// `profile` there, or as the one like its own where that is empty; with the
    /// way to `others` where the person did not choose it. What would go is
    /// looked up meanwhile.
    pub(super) fn ask_crossing(&mut self, view: View, id: u32, to: &str, profile: &str, others: bool) {
        let route = self.connection.clone();
        let Some(stands) = self.talks.before_carry(&route, id, COMPUTER) else { return };
        let Some(to) = self.named(to) else { return self.no_computer(view, to) };
        let own = self.agent_of(id).map(|(_, own)| own).unwrap_or_default();
        let there = self.places(id).into_iter().find(|there| there.iter().any(|place| place.computer == to)).unwrap_or_default();
        let like = |id: &str| there.iter().find(|place| place.profile.as_ref().is_some_and(|profile| profile.id == id));
        let Some(place) = like(profile).or_else(|| like(&own)).or(there.first()).cloned() else { return self.no_computer(view, &to) };
        let Some(way) = place.route.clone() else { return self.no_answer(view, &to) };
        if let Some(profile) = &place.profile {
            way.ask_usage(std::slice::from_ref(&profile.id), &view.waker(), false);
        }
        let words = Words { card: "crossing question", cancel: "cancel", accept: "carry" };
        let mut question = Question::new(words, format!("Continue on {}?", place.title(there.len() > 1)), vec![(Tone::Plain, "Looking at what goes along…".into())], "Continue");
        if others {
            question = question.with_other("Another Computer…", "another");
        }
        question.waits = true;
        let works = self.talks.works(&route, id);
        self.set_aside();
        self.ask(view, Matter::Cross(Box::new(Crossing { route, terminal: id, place, stands, works, look: Look::Wanted, told: None, since: Instant::now(), filled: false, another: false })), question);
        self.place();
        self.look_before_crossing(view);
    }

    /// Fills the question once all of it is known.
    pub(super) fn look_before_crossing(&mut self, view: View) {
        let Some(Asked { matter: Matter::Cross(crossing), question }) = &mut self.confirmation else { return };
        let args = vec!["carry-look".to_owned(), order(crossing, false).text()];
        if let Some(told) = crossing.look.answer(true, || asked(view, &Connection::default(), args, Told::read)) {
            crossing.told = Some(told.unwrap_or_else(|why| Told { why: Some(why), ..Told::default() }));
            crossing.since = Instant::now();
        }
        let Some(told) = crossing.told.as_ref().filter(|_| !crossing.filled) else { return };
        let through = crossing.place.profile.as_ref().zip(crossing.place.route.as_ref());
        let left = through.and_then(|(profile, there)| left_of(there, profile));
        let waits = LEFT.saturating_sub(crossing.since.elapsed());
        if told.why.is_none() && through.is_some() && left.is_none() && !waits.is_zero() {
            return view.waker().wake_after(waits + Duration::from_millis(1));
        }
        let who = through.and_then(|(profile, there)| whose(&format!("{} on {}", profile.called(), crossing.place.called), there.account(&profile.id).as_deref(), left.as_ref()));
        question.lines = lines(told, &crossing.stands, crossing.works, who);
        question.check = ticked(told, &crossing.stands);
        question.waits = told.why.is_some();
        crossing.filled = true;
        self.place();
        view.request_frame();
    }

    /// The person said to: this computer's Moonship has it carried there. What
    /// they write in it from now on has it stay.
    pub(super) fn cross_now(&mut self, view: View, crossing: Crossing, ticked: bool) {
        if crossing.another {
            if crossing.route.same(&self.connection) {
                self.other_computers(view, crossing.terminal);
            }
            return;
        }
        let args = vec!["carry".to_owned(), begin::key(), order(&crossing, ticked).text()];
        let Crossing { route, terminal, place, .. } = crossing;
        self.talks.leaves(&route, terminal, place.called);
        let before = self.talks.went_at(&route, terminal);
        self.takeback.crossing.retain(|sent| !(sent.route.same(&route) && sent.terminal == terminal));
        self.takeback.crossing.push(Sent { route, terminal, to: place.computer, from: self.standing(), before, answer: Ok(asked(view, &Connection::default(), args, |_| Some(()))) });
        view.request_frame();
    }

    /// Looks how those are that were sent to another computer: one that is not
    /// on its way says why, and one that is open there comes in front for a
    /// person who still waits for it where they asked.
    pub(super) fn tend_crossings(&mut self, view: View) {
        self.look_before_crossing(view);
        for mut sent in std::mem::take(&mut self.takeback.crossing) {
            if let Ok(answer) = &sent.answer {
                let told = match answer.try_recv() {
                    Err(mpsc::TryRecvError::Empty) => {
                        self.takeback.crossing.push(sent);
                        continue;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => Err(crate::projects::CHECK.to_owned()),
                    Ok(told) => told,
                };
                let begun = told.is_ok();
                self.talks.left(&sent.route, sent.terminal, told.err());
                view.request_frame();
                if !begun {
                    continue;
                }
                sent.answer = Err(Instant::now());
            }
            let went = self.talks.went_at(&sent.route, sent.terminal).is_some_and(|at| Some(at) != sent.before);
            let soon = sent.answer.as_ref().is_err_and(|since| since.elapsed() < SOON);
            if self.talks.on_its_way(&sent.route, sent.terminal) || !went && soon {
                self.takeback.crossing.push(sent);
                continue;
            }
            // It is open there, or stays here.
            let waits = went && sent.route.same(&self.connection) && self.confirmation.is_none() && self.talks.field_empty(&sent.route, sent.terminal) && self.stands_still(view, sent.from);
            if let Some(there) = self.talks.carried_to(&sent.route, sent.terminal).filter(|_| waits) {
                self.go_across(view, sent.to, there);
            }
        }
    }

    /// To one that went to another computer, off the line over the field of the
    /// one it left.
    pub(super) fn open_across(&mut self, view: View, there: There) {
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.open_across(view, there));
        }
        let to = there.computer.clone().unwrap_or_default();
        match self.named(&to) {
            Some(name) => self.go_across(view, name, there),
            None => self.no_computer(view, &to),
        }
    }

    /// Its computer comes in front, with the tab that has it there, or a new one
    /// where that was closed. It shows as the one it left does.
    fn go_across(&mut self, view: View, name: String, there: There) {
        if let Some(bar) = &self.bar {
            self.talks.shows_as(&self.connection, bar, there.left, (&name, &there.session));
        }
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.go_across(view, name, there));
        }
        self.set_aside();
        if name != self.connection.name() && !self.activate(view, &name, None) {
            return self.no_answer(view, &name);
        }
        let mut args = vec!["resume".to_owned(), there.agent, there.session];
        if there.own {
            args.push("chat".into());
        }
        self.resume_by(view, self.connection.clone(), args, "conversation".into(), there.own);
    }

    /// The computer as the fleet names it that a chat's state calls so: this one
    /// goes there by the name its person gave it.
    fn named(&self, called: &str) -> Option<String> {
        let known = if self.main() { self.world().0.iter().any(|there| there.name == called) } else { windows::way(called).is_some() };
        if known { Some(called.to_owned()) } else { (called == crate::network::me::name()).then(|| "local".to_owned()) }
    }

    fn no_computer(&mut self, view: View, called: &str) {
        self.opening_failed(view, &format!("{called} is not connected here. Add it in Computers and Phones, and try again."));
    }
}

/// What this computer's Moonship is asked, with what the question's box says
/// where that is `ticked`.
fn order(crossing: &Crossing, ticked: bool) -> J {
    let from = J::obj().with("on", on(crossing.route.name())).with("terminal", u64::from(crossing.terminal));
    let mut to = J::obj().with("on", on(&crossing.place.computer));
    if let Some(profile) = &crossing.place.profile {
        to.set("profile", profile.id.as_str());
    }
    let mut order = J::obj().with("from", from).with("to", to);
    if let Some(told) = crossing.told.as_ref().filter(|_| ticked) {
        match told.private() {
            [] => order.set("go", true),
            files => order.set("private", J::Arr(files.iter().map(|path| J::from(path.as_str())).collect())),
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: &str = r#"{"version":1,"agent":"claude","folder":"/w/orbit","size":81234567,"behind":["npm run dev"],"code":{"name":"orbit","branch":"feature/login","commits":2,"changed":1,"private":[{"path":".env","size":312}]},"place":{"how":"in","name":"orbit","folder":"~/Developer/orbit"}}"#;

    fn says(told: &Told, stands: &Stands, works: bool, who: Option<&str>) -> Vec<String> {
        lines(told, stands, works, who.map(str::to_owned)).into_iter().map(|(_, line)| line).collect()
    }

    #[test]
    fn the_question_says_what_goes_where_to_and_what_stays() {
        let told = Told::read(LOOK).unwrap();
        let stands = Stands { tokens: Some(241_300.), ..Stands::default() };
        assert_eq!(
            says(&told, &stands, true, Some("Work on studio is signed in as ada@example.com: 62% left.")),
            [
                "The whole conversation goes there with its code, once this turn ends. This one stays to be read.",
                "orbit on feature/login goes along as it is, with 2 commits that no server has and 1 file changed since.",
                "There it is in ~/Developer/orbit. Where that has other work, it gets a folder of its own.",
                "Work on studio is signed in as ada@example.com: 62% left.",
                "It reads the whole conversation once more: about 241K tokens.",
                "About 81 MB are sent.",
                "What runs in the background stays here: npm run dev.",
                ".env may hold a key, so it stays here unless you send it along.",
            ]
        );
        // All of it is on a server, and that computer has none of it yet.
        let made = Told::read(&LOOK.replace(r#""commits":2,"changed":1"#, r#""commits":0,"changed":0"#).replace(r#""how":"in""#, r#""how":"made""#)).unwrap();
        assert_eq!(says(&made, &stands, false, None)[..3], ["The whole conversation goes there with its code. This one stays to be read.", "orbit on feature/login goes along as it is.", "It is not there yet, so it is made in ~/Developer/orbit."]);
        // Without a repository only what was said goes.
        let alone = Told::read(r#"{"version":1,"agent":"claude","folder":"/w","size":12,"behind":[]}"#).unwrap();
        assert_eq!(says(&alone, &Stands::default(), false, None), ["The whole conversation goes there. This one stays to be read.", "Its folder is in no repository, so the files in it stay here.", "It reads the whole conversation once more."]);
    }

    #[test]
    fn why_it_cannot_go_is_all_that_is_said_then() {
        let told = Told::read(r#"{"version":1,"agent":"claude","behind":["npm run dev"],"why":"Claude Code is not installed there."}"#).unwrap();
        assert_eq!(lines(&told, &Stands::default(), false, None), [(Tone::Busy, "Claude Code is not installed there.".to_owned())]);
        assert_eq!(Told::read("not told"), None);
    }

    /// A key goes to another computer only where its person says so of it, and a
    /// turn that a plan stopped only where they do.
    #[test]
    fn keys_go_along_only_where_that_is_ticked() {
        let told = Told::read(LOOK).unwrap();
        let stopped = Stands { stopped: true, ..Stands::default() };
        assert_eq!(ticked(&told, &stopped), Some(("Send .env along".into(), false)));
        let several = Told::read(&LOOK.replace(r#"{"path":".env","size":312}"#, r#"{"path":".env","size":312},{"path":"keys/one.pem","size":9}"#)).unwrap();
        assert_eq!(ticked(&several, &Stands::default()), Some(("Send these 2 files along".into(), false)));
        let none = Told::read(&LOOK.replace(r#"{"path":".env","size":312}"#, "")).unwrap();
        assert_eq!((ticked(&none, &Stands::default()), ticked(&none, &stopped)), (None, Some(("Send “continue” there at once".into(), false))));
        let crossing = |told: &Told| Crossing { route: Connection::default(), terminal: 7, place: Place { computer: "studio".into(), called: "studio".into(), route: None, profile: None }, stands: stopped.clone(), works: false, look: Look::Over, told: Some(told.clone()), since: Instant::now(), filled: true, another: false };
        let asks = |told: &Told, ticked: bool| order(&crossing(told), ticked).text();
        const PLAIN: &str = r#"{"from":{"on":"","terminal":7},"to":{"on":"studio"}}"#;
        assert_eq!(asks(&told, false), PLAIN);
        assert_eq!(asks(&told, true), PLAIN.replace(r#""studio"}}"#, r#""studio"},"private":[".env"]}"#));
        assert_eq!(asks(&none, true), PLAIN.replace(r#""studio"}}"#, r#""studio"},"go":true}"#));
    }
}
