//! The place of the Agents page that tells how the updates of its agents
//! go, on every computer at once: over the list a row for each, with what
//! can be done about it; and what one printed, in the list's place. The
//! Core of each computer keeps them (`crate::updates`, ADR 0069) and tells
//! them with its list: the page only shows them and says what is pressed.
use super::*;
use super::super::Showing;
use crate::app::foot::{Goes, Going as Told, Offered};
use crate::app::multiline::Editor;
use crate::updates::{self, Entry, Kind, State};
use std::sync::mpsc;

/// Sizes, in points: the box from the page's edges and from what is over
/// and under it, its first line, an agent's row and its tile, a computer's
/// name, a quiet line, and a button.
const SIDE: f64 = 14.;
const AROUND: f64 = 12.;
const LINE: f64 = 40.;
const ENTRY: f64 = 48.;
/// Where they would not all be in sight, one that needs nothing of the
/// person takes this, its state after its name in the same line, and so
/// does a computer where all went well.
const DENSE: f64 = 32.;
const SIGN: f64 = 26.;
const SMALL: f64 = 20.;
const PLACE: f64 = 26.;
const NOTE: f64 = 26.;
const BUTTON: f64 = 26.;
/// Where its words have no room beside its buttons, and on every narrow
/// page, they stand under its name and its buttons, as wide as the box: how
/// far down they begin, a line of them, and what is left under the last.
const UNDER: f64 = 31.;
const WORDS: f64 = 17.;
const FOOT: f64 = 8.;
/// The most lines a reason takes.
const MOST: usize = 3;
/// Its words begin so far after its mark.
const SAYS: f64 = 13. + 6.;
/// The page keeps so much of its height for the list, in hundredths.
const KEEPS: i32 = 34;
/// How long the one line stands that says that all went well.
const GOES: Duration = Duration::from_secs(8);
/// How long a button that was pressed looks so before its computer told
/// what came of it.
const PRESSED: Duration = Duration::from_secs(3);

/// What can be done about an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    /// Not waiting for the agents at work.
    Now,
    /// It does not run after all.
    Out,
    /// Its Terminal comes to the front: it asks something, or is silent.
    Answer,
    Again,
    /// What it printed, shown and put away again.
    Output,
    /// Its command, for the person to run with rights Moonship has not.
    Command,
}

impl Deed {
    pub(super) fn word(self) -> &'static str {
        match self {
            Deed::Now => "update-now",
            Deed::Out => "update-out",
            Deed::Answer => "update-answer",
            Deed::Again => "update-again",
            Deed::Output => "update-output",
            Deed::Command => "update-command",
        }
    }
}

/// How a row of the list, or of this place, is marked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum Marked {
    /// A newer one is out.
    Behind,
    Waits,
    Turns,
    Asks,
    Done,
    Failed,
}

impl Marked {
    pub(in crate::app) fn of(state: &State) -> Marked {
        match state {
            State::Waits(_) | State::Queued => Marked::Waits,
            State::Runs => Marked::Turns,
            State::Asks(_) | State::Quiet(_) => Marked::Asks,
            State::Done => Marked::Done,
            State::Failed(_) | State::Cut(_) => Marked::Failed,
        }
    }

    pub(super) fn word(self) -> &'static str {
        match self {
            Marked::Behind => "update",
            Marked::Waits => "waits",
            Marked::Turns => "turns",
            Marked::Asks => "asks",
            Marked::Done => "updated",
            Marked::Failed => "failed",
        }
    }

    pub(in crate::app) fn icon(self, step: u8) -> Icon {
        match self {
            Marked::Behind => Icon::Dot,
            Marked::Waits => Icon::Clock,
            Marked::Turns => Icon::Spinner(step),
            Marked::Asks => Icon::Question,
            Marked::Done => Icon::Complete,
            Marked::Failed => Icon::Warn,
        }
    }

    pub(in crate::app) fn ink(self, theme: &Theme) -> Rgb {
        match self {
            Marked::Behind | Marked::Turns => theme.accent(),
            Marked::Waits => theme.chrome.secondary,
            Marked::Asks => theme.status_label("blocked"),
            Marked::Done => theme.status_label("done"),
            Marked::Failed => theme.status_label("error"),
        }
    }
}

/// What all of them come to, as the first line has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Whole {
    marked: Marked,
    pub(super) words: String,
    /// Where, after them: left out where that keeps from its room how far
    /// they are.
    on: String,
    pub(super) tail: String,
    /// What matters most of the tail, where all of it has no room.
    less: String,
    /// The tail stands under them, for there is no room after them.
    below: bool,
    /// How many of how many are done, for the ring.
    share: (usize, usize),
}

#[derive(Clone, Debug)]
pub(super) enum Line {
    /// A computer's name, over its agents.
    Place(usize),
    /// The same with what is said of all of them, and from where on: that
    /// they went well, in their place, or that nothing is heard of it now.
    Said(usize, i32, Marked, String),
    Entry(Row),
    /// What is left out, and why, line by line.
    Note(Vec<String>),
}

/// An agent's, by its tab and number.
#[derive(Clone, Debug)]
pub(super) struct Row {
    pub(super) at: usize,
    pub(super) id: u32,
    /// Where what stands beside its buttons ends.
    pub(super) end: i32,
    /// Its words, line by line, where they stand under all of that.
    pub(super) under: Vec<String>,
    /// Where they begin in a row of one line, and whether its versions have
    /// room before them.
    line: Option<(i32, bool)>,
}

/// Where its parts lie: nothing of it while there is nothing to tell.
#[derive(Default)]
pub(super) struct Going {
    /// All of it with the room around it; its box; and the part of that its
    /// rows scroll in, with how tall they all are.
    pub(super) rect: Rect,
    r#box: Rect,
    pub(super) view: Rect,
    full: i32,
    /// How far they are scrolled, in points.
    pub(super) top: f64,
    pub(super) whole: Option<(Whole, Rect)>,
    pub(super) away: Option<Rect>,
    pub(super) lines: Vec<(Line, Rect)>,
    pub(super) buttons: Vec<(Spot, &'static str, Look, Rect)>,
}

impl Going {
    /// How far its rows can be scrolled, in points.
    pub(super) fn room(&self, scale: f64) -> f64 {
        f64::from((self.full - self.view.height).max(0)) / scale
    }
}

/// What an update printed, in the place of the list.
pub(super) struct Printed {
    pub(super) line: Rect,
    pub(super) copy: Rect,
    pub(super) close: Rect,
    pub(super) words: Rect,
}

/// A computer the updates of all leave out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub name: String,
    pub why: Why,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// It is not connected.
    Away,
    /// It is connected, but its Moonship is of before 0.42.2.
    Earlier,
    /// That is brought up to date, and has come so far.
    Updates(String),
    /// It was not, and why.
    Refused(String),
}

/// Who is left out and why, in quiet lines: one for all that have an older
/// Moonship, one for each where that is updated or was not, and one for all
/// that are not there. With each the computers whose Moonship its button
/// updates, and what that says.
fn left_words(left: &[LeftOut]) -> Vec<(String, Option<(Spot, &'static str)>)> {
    let of = |why: Why| left.iter().filter(|left| left.why == why).map(|left| left.name.clone()).collect::<Vec<_>>();
    let (earlier, away) = (of(Why::Earlier), of(Why::Away));
    let are = |names: &[String]| if names.len() == 1 { ("is", "has") } else { ("are", "have") };
    let mut said = Vec::new();
    if !earlier.is_empty() {
        let (is, has) = are(&earlier);
        said.push((format!("{} {has} an older Moonship and {is} left out.", crate::versions::and(&earlier)), Some((Spot::Moonship(earlier), "Update Moonship"))));
    }
    for LeftOut { name, why } in left {
        match why {
            Why::Updates(step) => said.push((format!("Moonship on {name} · {step}"), None)),
            Why::Refused(why) => said.push((format!("Moonship on {name} was not updated. {why}"), Some((Spot::Moonship(vec![name.clone()]), "Try Again")))),
            Why::Away | Why::Earlier => {}
        }
    }
    if !away.is_empty() {
        let (is, _) = are(&away);
        said.push((format!("{} {is} not connected and {is} left out.", crate::versions::and(&away)), None));
    }
    said
}

/// What a computer where all went well says in its one line: who, or where
/// that has no room, how many.
fn well_words(entries: &[Entry], room: i32, scale: f64) -> String {
    let of = |kind: Kind| entries.iter().filter(|entry| entry.kind == kind).map(|entry| visible(&entry.title)).collect::<Vec<_>>();
    let say = |titles: &[String], what: &str| (!titles.is_empty()).then(|| format!("{} {} {what}", crate::versions::and(titles), if titles.len() == 1 { "is" } else { "are" }));
    let words = [say(&of(Kind::Update), "updated"), say(&of(Kind::Install), "installed")].into_iter().flatten().collect::<Vec<_>>().join(", ");
    if wide(Style::Message, &words, scale) <= room {
        return words;
    }
    format!("{} {} {}", agents(entries.len()), if entries.len() == 1 { "is" } else { "are" }, if entries.iter().all(|entry| entry.kind == Kind::Install) { "installed" } else { "updated" })
}

/// What Update Now does to the agents that are waited for, this many.
pub(in crate::app) fn now_words(at_work: usize) -> &'static str {
    if at_work == 1 { "Updating now replaces the files it runs from." } else { "Updating now replaces the files they run from." }
}

/// "2 agents", "1 agent".
fn agents(n: usize) -> String {
    if n == 1 { "1 agent".to_owned() } else { format!("{n} agents") }
}

impl Section {
    /// How the update of the agent of profile `id` stands, where its
    /// computer keeps one.
    pub(in crate::app::agents) fn entry(&self, id: &str) -> Option<&Entry> {
        self.updates.iter().chain(&self.quietly).find(|entry| entry.kind == Kind::Update && entry.of(id))
    }

    /// How the install of `agent` stands.
    pub(super) fn install(&self, agent: Agent) -> Option<&Entry> {
        self.updates.iter().find(|entry| entry.kind == Kind::Install && entry.profile == agent.name())
    }

    /// Its name on its tab, with how many agents are behind there.
    pub(super) fn titled(&self, behind: usize) -> String {
        if behind == 0 { self.title.clone() } else { format!("{} · {behind}", self.title) }
    }

    /// The most agents that were behind there while the page is open: its
    /// tab keeps the room of the number, so that none beside it moves as
    /// the updates go on.
    pub(super) fn most_behind(&self) -> usize {
        self.counted.set(self.counted.get().max(self.updatable().len()));
        self.counted.get()
    }

    /// Whether its Moonship is of before 0.42.2 and has something to update,
    /// which that does in its own way.
    pub fn earlier(&self) -> bool {
        self.versions && !self.keeps && !self.updatable().is_empty()
    }

    /// What is said of `they`, which go on there while nothing is heard of
    /// it: that neither ended them nor failed them.
    fn away(&self, they: &str) -> String {
        match self.computer.as_str() {
            "local" => "Moonship’s background program has ended.".to_owned(),
            name => format!("{name} {}. {they} there.", if self.wanted { "does not answer" } else { "is not connected" }),
        }
    }

    /// The same after its name, over its agents: in fewer words where they
    /// have no room.
    fn away_words(&self, room: i32, scale: f64) -> &'static str {
        let said = match (self.computer.as_str(), self.wanted) {
            ("local", _) => ["Moonship’s background program has ended.", "Ended"],
            (_, true) => ["Does not answer. Its updates go on there.", "Does not answer"],
            (_, false) => ["Not connected. Its updates go on there.", "Not connected"],
        };
        said[usize::from(wide(Style::Message, said[0], scale) > room)]
    }

    /// How one stands, or that nothing is heard of it now, where nothing
    /// else says so.
    fn says(&self, entry: &Entry) -> String {
        if self.lost && !entry.state.over() { self.away("It goes on") } else { entry.says() }
    }

    /// Whether an update goes on there, as it told last.
    pub fn goes_on(&self) -> bool {
        self.updates.iter().any(|entry| !entry.state.over())
    }

    fn numbered(&self, id: u32) -> Option<&Entry> {
        self.updates.iter().find(|entry| entry.id == id)
    }

    /// The mark of a profile's row: how its update stands, or that there is
    /// one.
    pub(super) fn marked(&self, profile: &Profile) -> Option<Marked> {
        match self.entry(&profile.id) {
            Some(entry) if self.lost && !entry.state.over() => Some(Marked::Waits),
            Some(entry) => Some(Marked::of(&entry.state)),
            None => matches!(self.end(profile), End::Behind { .. }).then_some(Marked::Behind),
        }
    }

    /// What asks its computer to update the agents of `ids`: each with the
    /// other profiles that run its program, and called by its agent where
    /// there are such.
    pub(super) fn asked(&self, ids: &[String]) -> Vec<String> {
        let mut words = Vec::new();
        for id in ids {
            let (Some(profile), Some(told)) = (self.profile(id), self.connection.version(id)) else { continue };
            let same = |other: &&Profile| other.id != *id && self.connection.version(&other.id).is_some_and(|other| !told.program.is_empty() && other.program == told.program);
            let profiles: Vec<String> = std::iter::once(id.clone()).chain(self.profiles.iter().flatten().filter(same).map(|other| other.id.clone())).collect();
            let title = if profiles.len() > 1 { profile.agent.title().to_owned() } else { profile.title.clone() };
            words.push(Entry { profile: id.clone(), profiles, title, from: told.installed, to: told.newest, beside: told.beside, ..Entry::default() }.asked());
        }
        words
    }
}

/// Whether an update of one of these tabs is still to come to an end that
/// can be heard of now.
fn under_way(sections: &[Section]) -> bool {
    sections.iter().any(|section| !section.lost && section.goes_on())
}

/// The agents that can be updated, by the tab of their computer: of those
/// that keep their updates themselves. As long as others go on, one that
/// failed among them has its Try Again alone.
fn behind(sections: &[Section]) -> Vec<(usize, Vec<String>)> {
    let goes_on = under_way(sections);
    let ids = |section: &Section| section.updatable().into_iter().filter(|id| !goes_on || section.entry(id).is_none()).collect::<Vec<_>>();
    sections.iter().enumerate().filter(|(_, section)| section.keeps && !section.lost).map(|(at, section)| (at, ids(section))).filter(|(_, ids)| !ids.is_empty()).collect()
}

/// What the bar at the window's bottom says can be updated, of the tabs the
/// page opens with: what the button at the head of the page counts then, but
/// for what a computer brings by itself, which needs nobody.
pub fn offered(sections: &[Section]) -> Vec<Offered> {
    // One of before 0.42.2 in front has a button of its own.
    let own = sections.first().filter(|front| front.versions && !front.keeps).map(Section::updatable);
    let mut behind = own.map_or_else(|| behind(sections), |ids| vec![(0, ids)]);
    behind.retain(|(at, _)| !sections[*at].brings_itself());
    let alone = matches!(behind[..], [(0, _)]);
    let on = |at: usize| if alone { String::new() } else { sections[at].title.clone() };
    behind.into_iter().map(|(at, ids)| Offered { on: on(at), agents: sections[at].brings(&ids) }).filter(|offered| !offered.agents.is_empty()).collect()
}

/// How what goes on under these tabs stands, for the bar at the window's
/// bottom: all of it, as the head of the card above the rows counts it.
pub fn goes(sections: &[Section]) -> Option<Goes> {
    let alone = sections.iter().skip(1).all(|section| section.updates.is_empty());
    // Of one that is away the words name its computer.
    let title = |section: &Section, entry: &Entry| if alone || section.lost { entry.title.clone() } else { format!("{} on {}", entry.title, section.place()) };
    let all: Vec<Told> = sections.iter().flat_map(|section| section.updates.iter().map(move |entry| Told { entry, title: title(section, entry), says: section.says(entry), away: section.lost })).collect();
    Goes::of(&all)
}

impl Agents {
    /// The updates of every computer, each with the tab it is under.
    fn goings(&self) -> impl Iterator<Item = (usize, &Entry)> {
        self.sections.iter().enumerate().flat_map(|(at, section)| section.updates.iter().map(move |entry| (at, entry)))
    }

    /// Whether one of them is still to come to an end that this page can
    /// hear of.
    pub(super) fn under_way(&self) -> bool {
        under_way(&self.sections)
    }

    /// Whether something of them turns while it is looked at.
    pub fn turns(&self) -> bool {
        self.goings().any(|(at, entry)| entry.state == State::Runs && !self.sections[at].lost) || self.elsewhere_turns()
    }

    /// Whether one asks something: then its Answer… is the page's one
    /// filled button.
    pub(super) fn one_asks(&self) -> bool {
        self.goings().any(|(at, entry)| matches!(entry.state, State::Asks(_)) && !self.sections[at].lost)
    }

    /// All went well, and nothing is left to be done.
    fn all_well(&self) -> bool {
        let mut some = false;
        for (_, entry) in self.goings() {
            if entry.state != State::Done {
                return false;
            }
            some = true;
        }
        some
    }

    /// Whether Moonship on that computer is updated just now.
    pub(super) fn moonship_goes(&self, computer: &str) -> bool {
        self.left_out.iter().any(|left| left.name == computer && matches!(left.why, Why::Updates(_)))
    }

    /// Whether Moonship on a computer that was left out is updated, or was
    /// not: that stays in sight once the agents of the others are through,
    /// and where none are updated.
    fn follows_moonship(&self) -> bool {
        self.names_left && self.left_out.iter().any(|left| matches!(left.why, Why::Updates(_) | Why::Refused(_)))
    }

    /// The agents that can be updated, by the tab of their computer.
    pub(super) fn behind(&self) -> Vec<(usize, Vec<String>)> {
        behind(&self.sections)
    }

    /// Whether the tab in front is of a computer that opens a Terminal for
    /// its updates, as every one did before 0.42.2.
    pub(super) fn earlier_updates(&self) -> bool {
        self.section().is_some_and(|section| section.versions && !section.keeps)
    }

    /// What "Update N Agents" says, in fewer and fewer words; and whether
    /// it offers one computer alone.
    pub(super) fn update_words(&self) -> (Vec<String>, bool) {
        if self.earlier_updates() {
            let n = self.section().map(|section| section.updatable().len()).unwrap_or_default();
            return (if n == 0 { Vec::new() } else { vec![super::super::update_all_words(n)] }, false);
        }
        let behind = self.behind();
        let n: usize = behind.iter().map(|(_, ids)| ids.len()).sum();
        let short = super::super::update_all_words(n);
        match &behind[..] {
            [] => (Vec::new(), false),
            // Another computer's, said while that is not the tab in front.
            [(at, _)] if *at != self.tab => (vec![format!("{short} on {}", self.sections[*at].title), short], !self.left_out.is_empty()),
            [_] => (vec![short], !self.left_out.is_empty()),
            many => (vec![format!("{short} on {} Computers", many.len()), short, "Update All".to_owned()], true),
        }
    }

    /// What Search offers of it: what the button says while nothing goes
    /// on, and which agents it is about, three at most.
    pub fn update_offer(&self) -> Option<(String, String)> {
        if self.under_way() || self.earlier_updates() {
            return None;
        }
        let name = self.update_words().0.into_iter().next()?;
        let mut which: Vec<&str> = Vec::new();
        for (at, ids) in self.behind() {
            for profile in self.sections[at].profiles.iter().flatten().filter(|profile| ids.contains(&profile.id)) {
                if !which.contains(&profile.agent.title()) {
                    which.push(profile.agent.title());
                }
            }
        }
        let more = which.len() > 3;
        which.truncate(3);
        Some((name, which.join(", ") + if more { ", …" } else { "" }))
    }

    /// The choices of the chevron beside it: each computer, and as a menu
    /// says it.
    pub fn update_places(&self) -> Vec<(String, String)> {
        let on = |section: &Section| match section.computer.as_str() {
            "local" => if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" },
            _ => &section.title,
        }.to_owned();
        self.behind().into_iter().map(|(at, ids)| (self.sections[at].computer.clone(), format!("On {} · {}", on(&self.sections[at]), ids.len()))).collect()
    }

    /// Updates all that is behind on `computer`, as the chevron's menu
    /// chose it.
    pub fn update_on(&mut self, computer: &str, waker: &Waker) {
        let which: Vec<_> = self.behind().into_iter().filter(|(at, _)| self.sections[*at].computer == computer).collect();
        self.begin(Spot::UpdateAll, which, waker);
    }

    /// Has the computers update the agents of each, together a new run
    /// where none goes on: what came of the one before goes.
    pub(super) fn begin(&mut self, spot: Spot, which: Vec<(usize, Vec<String>)>, waker: &Waker) {
        if self.starts.as_ref().is_some_and(|(pressed, _)| *pressed == spot) || which.is_empty() {
            return;
        }
        if !self.under_way() {
            let rest: Vec<usize> = (0..self.sections.len()).filter(|at| !self.sections[*at].updates.is_empty() && !self.sections[*at].lost && !which.iter().any(|(other, _)| other == at)).collect();
            for at in rest {
                self.tell(at, vec!["away".into()], waker);
            }
        }
        for (at, ids) in which {
            let asked = self.sections[at].asked(&ids);
            if !asked.is_empty() {
                self.tell(at, std::iter::once("start".to_owned()).chain(asked).collect(), waker);
            }
        }
        (self.starts, self.output, self.going_top, self.going_to) = (Some((spot, Instant::now())), None, 0., None);
        waker.wake_after(PRESSED + Duration::from_millis(5));
    }

    /// Whether the computer in front installs `agent`, or was just asked to.
    pub(super) fn installs(&self, agent: Agent) -> bool {
        self.starts.as_ref().is_some_and(|(spot, _)| *spot == Spot::Install(agent)) || self.section().and_then(|section| section.install(agent)).is_some_and(|entry| !entry.state.over())
    }

    /// Has the computer of tab `at` install `agent`.
    pub(super) fn begin_install(&mut self, at: usize, agent: Agent, waker: &Waker) {
        let asked = Entry { kind: Kind::Install, profile: agent.name().to_owned(), title: agent.title().to_owned(), ..Entry::default() }.asked();
        self.starts = Some((Spot::Install(agent), Instant::now()));
        self.tell(at, vec!["start".into(), asked], waker);
        waker.wake_after(PRESSED + Duration::from_millis(5));
    }

    /// Says `words` to the updates of the computer of tab `at`: what comes
    /// of it is told with its list, a refusal by the window.
    fn tell(&mut self, at: usize, words: Vec<String>, waker: &Waker) {
        let connection = self.sections[at].connection.clone();
        let (tx, rx) = mpsc::channel();
        let waker = waker.clone();
        let sent = std::thread::Builder::new().name("updates".into()).spawn(move || {
            let _ = tx.send(connection.updates(&words).map(|_| ()));
            waker.wake();
        });
        if sent.is_ok() {
            self.telling.push((at, rx));
        }
    }

    /// What the computer of tab `at` tells of its updates now, and whether
    /// it is there to tell: whether that is news. The versions of what
    /// ended are read anew, and its profiles after an install.
    pub fn hear(&mut self, at: usize, told: Option<&str>, waker: &Waker) -> bool {
        let Some(section) = self.sections.get_mut(at) else { return false };
        let lost = std::mem::replace(&mut section.lost, told.is_none());
        let Some(told) = told else { return !lost };
        if section.heard == told {
            return lost;
        }
        let before = section.take_updates(told);
        // What begins to need the person comes into sight.
        let needs = |state: &State| matches!(state, State::Asks(_) | State::Quiet(_) | State::Failed(_) | State::Cut(_));
        let new = section.updates.iter().rev().find(|now| needs(&now.state) && before.iter().any(|was| was.id == now.id && !needs(&was.state))).map(|now| (at, now.id));
        // Over since it was heard last, also where that is the first word of it; or gone.
        let was_over = |id: u32| before.iter().any(|was| was.id == id && was.state.over());
        let all = || section.updates.iter().chain(&section.quietly);
        let over = all().filter(|now| now.state.over() && !was_over(now.id));
        let gone = before.iter().filter(|was| !was.state.over() && !all().any(|now| now.id == was.id));
        let over: Vec<Kind> = over.chain(gone).map(|entry| entry.kind).collect();
        let ended = |kind: Kind| over.contains(&kind);
        let (updated, installed) = (ended(Kind::Update), ended(Kind::Install));
        if updated {
            section.connection.ask_versions(&section.ids(), waker, false);
        }
        if installed && section.asking.is_none() {
            section.asking = Some(super::super::send(section.connection.clone(), vec![vec![]], false, waker.clone()));
        }
        self.starts = None;
        self.going_to = new.or(self.going_to);
        if self.output.as_ref().is_some_and(|output| output.at == at && self.sections[at].numbered(output.id).is_none_or(|entry| !entry.tells())) {
            self.close_output();
        }
        true
    }

    /// Sees to what was asked of the computers and to the line that goes by
    /// itself: whether something is to be drawn anew.
    pub(in crate::app::agents) fn tend_going(&mut self, waker: &Waker) -> bool {
        let mut came = false;
        let mut refused = Vec::new();
        self.telling.retain(|(_, answer)| match answer.try_recv() {
            Ok(answer) => {
                refused.extend(answer.err());
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
        });
        for why in refused {
            // Another window was faster: its computer told how it stands.
            self.starts = None;
            came = true;
            if why != updates::GONE {
                self.unsaid.push(why);
            }
        }
        if self.starts.as_ref().is_some_and(|(_, at)| at.elapsed() >= PRESSED) {
            self.starts = None;
            came = true;
        }
        if let Some(output) = &mut self.output
            && let Some(told) = output.reading.as_ref().and_then(|reading| reading.try_recv().ok())
        {
            output.reading = None;
            came = true;
            match told {
                Ok(text) => output.said = Editor::code(text.trim_end().to_owned()),
                Err(why) => output.why = Some(why),
            }
        }
        if !self.all_well() || self.follows_moonship() {
            self.well = None;
            return came;
        }
        match self.well {
            None => {
                self.well = Some(Instant::now());
                waker.wake_after(GOES + Duration::from_millis(5));
            }
            Some(at) if at.elapsed() >= GOES => {
                self.put_away(waker);
                self.well = Some(Instant::now());
            }
            Some(_) => {}
        }
        came
    }

    /// What came of them goes, on every computer.
    fn put_away(&mut self, waker: &Waker) {
        let which: Vec<usize> = (0..self.sections.len()).filter(|at| !self.sections[*at].updates.is_empty() && !self.sections[*at].lost).collect();
        for at in which {
            self.tell(at, vec!["away".into()], waker);
        }
        // Of one that is not there it goes from this page alone, until that
        // is back and tells it again.
        for section in self.sections.iter_mut().filter(|section| section.lost) {
            section.take_updates("");
        }
        self.names_left = false;
        self.close_output();
    }

    pub(super) fn close_output(&mut self) {
        self.output = None;
        if matches!(self.focus, Some(Spot::Printed | Spot::PrintedCopy | Spot::PrintedClose)) {
            self.focus = None;
        }
    }

    /// A press on a button of the place over the list.
    pub(super) fn press_going(&mut self, deed: Deed, at: usize, id: u32, waker: &Waker) -> Outcome {
        let number = id.to_string();
        match deed {
            Deed::Now => self.tell(at, vec!["now".into(), number], waker),
            Deed::Out => self.tell(at, vec!["out".into(), number], waker),
            Deed::Again => {
                self.close_output();
                self.tell(at, vec!["again".into(), number], waker);
            }
            Deed::Answer => return Outcome::Answer(at, id),
            // The page's own to do, which has the pasteboard.
            Deed::Command => {}
            Deed::Output if self.output.as_ref().is_some_and(|output| (output.at, output.id) == (at, id)) => self.close_output(),
            Deed::Output => self.read_output(at, id, waker),
        }
        Outcome::Stay
    }

    /// Shows what the one with number `id` on `computer` printed.
    pub fn show_output(&mut self, computer: &str, id: u32, waker: &Waker) {
        if let Some(at) = self.sections.iter().position(|section| section.computer == computer) {
            self.read_output(at, id, waker);
        }
    }

    fn read_output(&mut self, at: usize, id: u32, waker: &Waker) {
        let Some((section, terminal)) = self.sections.get(at).and_then(|section| Some((section, section.numbered(id)?.terminal?))) else { return };
        let connection = section.connection.clone();
        let (tx, rx) = mpsc::channel();
        let waker = waker.clone();
        let sent = std::thread::Builder::new().name("printed".into()).spawn(move || {
            let _ = tx.send(connection.printed(terminal));
            waker.wake();
        });
        self.output = Some(Showing { at, id, said: Editor::code(String::new()), reading: sent.is_ok().then_some(rx), why: None });
        self.focus = Some(Spot::Printed);
    }

    pub(super) fn press_away(&mut self, waker: &Waker) {
        self.put_away(waker);
    }

    /// Whether only a line is told: all went well.
    fn whole(&self) -> Option<Whole> {
        let all: Vec<(usize, &Entry)> = self.goings().collect();
        let total = all.len();
        let done = all.iter().filter(|(_, entry)| entry.state == State::Done).count();
        // What came of some may not be known: they count as neither.
        let unheard = all.iter().filter(|(_, entry)| entry.unheard()).count();
        let bad = all.iter().filter(|(_, entry)| matches!(entry.state, State::Failed(_) | State::Cut(_))).count() - unheard;
        let mut places: Vec<usize> = all.iter().map(|(at, _)| *at).collect();
        places.dedup();
        let on = match &places[..] {
            [at] if self.sections.len() > 1 => format!(" on {}", self.sections[*at].place()),
            [_] | [] => String::new(),
            many => format!(" on {} computers", many.len()),
        };
        let installs = all.iter().all(|(_, entry)| entry.kind == Kind::Install);
        let what = if installs { "installed" } else { "updated" };
        let share = (done, total);
        if self.all_well() {
            let kept = updates::kept_words(all.iter().map(|(_, entry)| entry.kept).sum()).unwrap_or_default();
            let words = match &all[..] {
                [(_, one)] if installs => format!("{} is installed", one.title),
                [(_, one)] if one.from == one.to => format!("{} {} is up to date", one.title, one.to),
                [(_, one)] if one.to.is_empty() => format!("{} is updated", one.title),
                [(_, one)] => format!("{} is updated to {}", one.title, one.to),
                _ => format!("{} are {what}", agents(total)),
            };
            return Some(Whole { marked: Marked::Done, words, on, tail: kept, less: String::new(), below: false, share });
        }
        if total < 2 {
            return None;
        }
        if done + bad + unheard < total {
            let failed = if bad > 0 { format!(", {bad} failed") } else { String::new() };
            let doing = if installs { "Installing" } else { "Updating" };
            // Nothing turns where all that is left waits, or is away.
            let waits = all.iter().filter(|(_, entry)| !entry.state.over()).all(|(at, entry)| self.sections[*at].lost || matches!(entry.state, State::Waits(_)));
            let marked = if waits { Marked::Waits } else { Marked::Turns };
            // Of several computers each has a line that says so.
            let away = match &places[..] {
                [at] if self.sections[*at].lost => self.sections[*at].away("The rest goes on"),
                _ => String::new(),
            };
            let less = away.split_once(". ").map_or(away.trim_end_matches('.'), |(less, _)| less).to_owned();
            let away = if away.is_empty() { away } else { format!(". {away}") };
            return Some(Whole { marked, words: format!("{doing} {}", agents(total)), on, tail: format!("{done} of {total} done{failed}{away}"), less, below: false, share });
        }
        let words = match done {
            _ if unheard > 0 => format!("The {} of {} have ended", if installs { "installs" } else { "updates" }, agents(total)),
            0 => format!("None of {} was {what}", agents(total)),
            _ => format!("{done} of {} {} {what}", agents(total), if done == 1 { "was" } else { "were" }),
        };
        Some(Whole { marked: Marked::Failed, words, on, tail: String::new(), less: String::new(), below: false, share })
    }

    /// The command that updates the agent of `id`, as its computer tells it.
    pub(super) fn command_of(&self, at: usize, id: u32) -> String {
        let told = self.sections.get(at).and_then(|section| section.connection.version(&section.numbered(id)?.profile));
        told.map(|told| told.command).unwrap_or_default()
    }

    /// The buttons of one, from the first to the last.
    fn deeds(&self, at: usize, entry: &Entry) -> Vec<(Deed, &'static str, Look)> {
        if self.sections[at].lost {
            return Vec::new();
        }
        let shown = self.output.as_ref().is_some_and(|output| (output.at, output.id) == (at, entry.id));
        let output = entry.tells().then_some((Deed::Output, if shown { "Hide Output" } else { "Show Output" }, Look::Plain));
        match entry.state {
            State::Waits(_) => vec![(Deed::Now, if entry.kind == Kind::Install { "Install Now" } else { "Update Now" }, Look::Plain), (Deed::Out, "Don’t Update", Look::Plain)],
            State::Queued => vec![(Deed::Out, if entry.kind == Kind::Install { "Don’t Install" } else { "Don’t Update" }, Look::Plain)],
            State::Runs | State::Done => Vec::new(),
            State::Asks(_) => vec![(Deed::Answer, "Answer…", Look::Primary)],
            State::Quiet(_) => vec![(Deed::Answer, "Open Terminal", Look::Plain)],
            State::Failed(ref why) if why.ends_with(updates::BY_HAND) && !self.command_of(at, entry.id).is_empty() => {
                let copied = self.was_copied(&Spot::Going(Deed::Command, at, entry.id));
                output.into_iter().chain([(Deed::Command, if copied { COPIED } else { COPY }, Look::Plain)]).collect()
            }
            State::Failed(_) => output.into_iter().chain([(Deed::Again, "Try Again", Look::Plain)]).collect(),
            State::Cut(_) => vec![(Deed::Again, "Try Again", Look::Plain)],
        }
    }

    /// Lays it out at the top of `r`, the page under its head.
    pub(super) fn lay_going(&self, r: Rect, scale: f64) -> Going {
        let px = |n: f64| (n * scale).round() as i32;
        let (none, follows) = (self.goings().next().is_none(), self.follows_moonship());
        if none && !follows {
            return Going { rect: Rect { height: 0, ..r }, ..Going::default() };
        }
        let narrow = r.width < px(LEAST);
        let side = if narrow { px(8.) } else { px(SIDE) };
        let (well, whole) = (self.all_well(), self.whole().filter(|_| !none));
        // As high as a row whose words take one line.
        let one = if narrow { px(UNDER) + px(WORDS) + px(FOOT) } else { px(ENTRY) };
        let over = !self.under_way() && (!well || follows);
        let mut going = Going { r#box: Rect { x: r.x + side, y: r.y + px(AROUND), width: r.width - 2 * side, height: 0 }, ..Going::default() };
        let inner = going.r#box;
        let mut y = inner.y;
        let cross = |y: i32, high: i32| Rect { x: inner.x + inner.width - px(8. + 28.), y: y + (high - px(28.)) / 2, width: px(28.), height: px(28.) };
        if let Some(mut whole) = whole {
            let long = format!("{}{}", whole.words, whole.on);
            let room = inner.width - px(14. + 18. + 10. + 14.) - if over { px(28.) } else { 0 };
            whole.below = !whole.tail.is_empty() && wide(Style::Headline, &long, scale) + px(10.) + wide(Style::Quiet, &whole.tail, scale) > room;
            if well || !whole.below {
                whole.words = long;
            }
            if whole.below && !whole.less.is_empty() {
                whole.tail = std::mem::take(&mut whole.less);
            }
            whole.below &= well;
            // One that went well says so in as much room as it went on in.
            let height = if well && (whole.share.1 == 1 || whole.below) { one } else { px(LINE) };
            if over {
                going.away = Some(cross(y, height));
            }
            going.whole = Some((whole, Rect { height, ..inner }));
            y += height;
        }
        going.view = Rect { y, ..inner };
        if !well || follows {
            // The list under it keeps its part: more of them scroll.
            let most = (r.height * (100 - KEEPS) / 100 - (y - inner.y) - 2 * px(AROUND)).max(one * 3 / 2);
            // Its button at the end of each, its words beside that, on as
            // many lines as they take; and where they are all there is, the
            // × beside the first.
            let end = inner.x + inner.width - px(12.) - if none { px(28.) } else { 0 };
            let notes: Vec<_> = left_words(if self.names_left { &self.left_out } else { &[] })
                .into_iter()
                .map(|(words, does)| {
                    let does = does.map(|(spot, words)| (spot, words, wide(Style::Entry, words, scale) + px(22.)));
                    let words = lines_of(&words, Style::Message, end - inner.x - px(14.) - does.as_ref().map_or(0, |(.., w)| w + px(12.)), MOST, scale);
                    let height = px(if none || does.is_some() { DENSE } else { NOTE }) + px(WORDS) * (words.len() as i32 - 1);
                    (words, does, height)
                })
                .collect();
            let noted: i32 = notes.iter().map(|(.., height)| height).sum();
            // Where all went well the first line says it for each of them.
            let lists: Vec<(usize, &Section)> = self.sections.iter().enumerate().filter(|(_, section)| !well && !section.updates.is_empty()).collect();
            let several = lists.len() > 1;
            let entries = || lists.iter().flat_map(|(_, section)| &section.updates);
            // By how many there are and not by how they go, so that it
            // stays as it is from the first to the last.
            let places = if several { px(PLACE) * lists.len() as i32 } else { 0 };
            let line = if entries().count() as i32 * one + places + noted > most { self.line_of(entries(), inner, scale) } else { None };
            let titled = lists.iter().map(|(_, section)| wide(Style::Message, &visible(&section.title), scale)).max().unwrap_or(0);
            let says = (inner.x + px(14. + 18.) + titled).max(line.map_or(0, |(x, _)| x));
            // The one that began to need the person, for the scrolling.
            let mut seen = None;
            let top = y;
            let mut ly = y;
            for (at, section) in lists {
                if several && section.updates.iter().all(|entry| entry.state == State::Done) {
                    let words = well_words(&section.updates, inner.x + inner.width - px(14.) - says - px(SAYS), scale);
                    going.lines.push((Line::Said(at, says, Marked::Done, words), Rect { y: ly, height: px(DENSE), ..inner }));
                    ly += px(DENSE);
                    continue;
                }
                if several {
                    let said = section.lost.then(|| section.away_words(inner.x + inner.width - px(14.) - says - px(SAYS), scale).to_owned());
                    let line = said.map_or(Line::Place(at), |words| Line::Said(at, says, Marked::Waits, words));
                    going.lines.push((line, Rect { y: ly, height: px(PLACE), ..inner }));
                    ly += px(PLACE);
                }
                for entry in &section.updates {
                    let line = line.filter(|_| matches!(entry.state, State::Queued | State::Runs | State::Done));
                    let mut row = Rect { y: ly, height: if line.is_some() { px(DENSE) } else { px(ENTRY) }, ..inner };
                    let x = row.x + px(12. + SIGN + 11.);
                    let mut end = row.x + row.width - px(12.);
                    // Alone, it has the cross that puts all away.
                    let alone = going.whole.is_none() && over;
                    if alone {
                        end -= px(28. + 2.);
                    }
                    let deeds: Vec<_> = self.deeds(at, entry).into_iter().map(|(deed, words, look)| (Spot::Going(deed, at, entry.id), words, look, wide(Style::Entry, words, scale) + px(22.))).collect();
                    let whole: i32 = deeds.iter().map(|(.., w)| w + px(6.)).sum();
                    let beside = if deeds.is_empty() { end } else { end - whole - px(6.) };
                    let says = self.said_of(at, entry).0;
                    let words = x + px(SAYS);
                    let mut under = Vec::new();
                    // Its buttons beside its name, or where that has no room
                    // left, under all its words.
                    let mut last = false;
                    if line.is_none() && (narrow || words + wide(Style::Message, &says, scale) > beside) {
                        under = lines_of(&says, Style::Message, row.x + row.width - px(12.) - words, MOST, scale);
                        row.height = px(UNDER) + px(WORDS) * under.len() as i32 + px(FOOT);
                        last = !deeds.is_empty() && x + wide(Style::Quiet, &visible(&entry.title), scale) > beside;
                    }
                    let mut button = Rect { y: if under.is_empty() { ly + (row.height - px(BUTTON)) / 2 } else { ly + px(5.) }, height: px(BUTTON), ..row };
                    let mut to = end;
                    if last {
                        (button.y, to) = (ly + row.height - px(2.), x + whole - px(6.));
                        row.height += px(BUTTON) + px(FOOT);
                    }
                    if alone {
                        going.away = Some(cross(ly, if under.is_empty() { row.height } else { px(36.) }));
                    }
                    for (spot, words, look, w) in deeds.into_iter().rev() {
                        to -= w;
                        going.buttons.push((spot, words, look, Rect { x: to, width: w, ..button }));
                        to -= px(6.);
                    }
                    if self.going_to == Some((at, entry.id)) {
                        seen = Some((row.y - top, row.y + row.height - top));
                    }
                    going.lines.push((Line::Entry(Row { at, id: entry.id, end: if last { end } else { beside }, under, line }), row));
                    ly += row.height;
                }
            }
            for (words, does, height) in notes {
                if none && going.away.is_none() {
                    going.away = Some(cross(ly, height));
                }
                if let Some((spot, words, w)) = does {
                    going.buttons.push((spot, words, Look::Plain, Rect { x: end - w, y: ly + (height - px(BUTTON)) / 2, width: w, height: px(BUTTON) }));
                }
                going.lines.push((Line::Note(words), Rect { y: ly, height, ..inner }));
                ly += height;
            }
            going.full = ly - top;
            going.view.height = going.full.min(most);
            y += going.view.height;
            let mut by = (self.going_top * scale).round() as i32;
            if let Some((from, to)) = seen {
                by = by.max(to - going.view.height).min(from);
            }
            by = crate::between(by, 0, going.full - going.view.height);
            going.top = f64::from(by) / scale;
            going.lines.iter_mut().for_each(|(_, r)| r.y -= by);
            going.buttons.iter_mut().for_each(|(.., r)| r.y -= by);
            if going.whole.is_none() && let Some(away) = &mut going.away {
                away.y -= by;
            }
        }
        going.r#box.height = y - inner.y;
        going.rect = Rect { height: going.r#box.height + 2 * px(AROUND) + px(1.), ..r };
        going.buttons.reverse();
        going
    }

    /// Where the states of rows of one line begin, one under the other, and
    /// whether the versions have room before them: none where the page has
    /// no room for a name, a state and a button side by side.
    fn line_of<'e>(&self, entries: impl Iterator<Item = &'e Entry>, inner: Rect, scale: f64) -> Option<(i32, bool)> {
        let px = |n: f64| (n * scale).round() as i32;
        let (mut name, mut both) = (0, 0);
        for entry in entries {
            let w = wide(Style::Quiet, &visible(&entry.title), scale);
            name = name.max(w);
            both = both.max(w + px(8.) + wide(Style::Message, &entry.versions(), scale));
        }
        let state = px(SAYS) + wide(Style::Message, "Waits for its turn", scale) + px(12.) + wide(Style::Entry, "Don’t Update", scale) + px(22. + 12.);
        let begin = inner.x + px(12. + SIGN + 11.);
        let fits = |w: i32| begin + w + px(18.) + state <= inner.x + inner.width;
        [(both, true), (name, false)].into_iter().find(|(w, _)| fits(*w)).map(|(w, versions)| (begin + w + px(18.), versions))
    }

    /// What one printed, in `r`: the list's place and the profile's.
    pub(super) fn lay_printed(&self, r: Rect, scale: f64) -> Option<Printed> {
        self.output.as_ref()?;
        let px = |n: f64| (n * scale).round() as i32;
        let side = px(SIDE);
        let line = Rect { x: r.x + side, y: r.y + px(8.), width: r.width - 2 * side, height: px(32.) };
        let close = Rect { x: line.x + line.width - px(28.), y: line.y + px(2.), width: px(28.), height: px(28.) };
        let w = wide(Style::Entry, "Copied", scale).max(wide(Style::Entry, COPY_WORD, scale)) + px(22.);
        let copy = Rect { x: close.x - px(6.) - w, width: w, height: px(BUTTON), y: line.y + px(3.) };
        let words = Rect { y: line.y + line.height + px(6.), height: (r.y + r.height - line.y - line.height - px(6.) - side).max(0), ..line };
        Some(Printed { line, copy, close, words })
    }

    pub(super) fn draw_going(&self, p: &mut Paint<'_, '_>, layout: &Layout, theme: &Theme) {
        let going = &layout.going;
        if going.rect.height == 0 {
            return;
        }
        let c = &theme.chrome;
        let step = self.step.get();
        let hair = p.px(1.).max(1);
        p.fill(Rect { y: going.rect.y + going.rect.height - hair, height: hair, ..going.rect }, 0., theme.edge());
        the::group(p, going.r#box, theme);
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        if let Some((whole, r)) = &going.whole {
            let sign = Rect { x: r.x + p.px(14.), width: p.px(18.), ..*r };
            match whole.marked {
                // So much of the ring as is done.
                Marked::Turns => {
                    let side = p.px(16.);
                    let at = Rect { x: sign.x + (sign.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
                    p.marks.push(Mark::Icon { icon: Icon::Share(100), side: side.max(1) as u16, x: at.x, y: at.y, color: theme.chrome.rule });
                    let share = (whole.share.0 * 100 / whole.share.1.max(1)) as u8;
                    if share > 0 {
                        p.sized(at, Icon::Share(share), 16., theme.accent());
                    }
                }
                marked => p.sized(sign, marked.icon(step), 16., marked.ink(theme)),
            }
            let x = sign.x + sign.width + p.px(10.);
            let end = going.away.map_or(r.x + r.width - p.px(14.), |away| away.x - p.px(8.));
            let words = Rect { x, width: (end - x).max(0), ..*r };
            if whole.below {
                let high = p.px(20.);
                let words = Rect { y: r.y + r.height / 2 - high, height: high, ..words };
                p.text(words, &page::cut(Style::Headline, &whole.words, words.width, p.scale), Style::Headline, Align::Start, c.label);
                let tail = Rect { y: words.y + high, ..words };
                p.text(tail, &page::cut(Style::Message, &whole.tail, tail.width, p.scale), Style::Message, Align::Start, c.secondary);
            } else {
                p.text(words, &whole.words, Style::Headline, Align::Start, c.label);
                let tail = x + wide(Style::Headline, &whole.words, p.scale) + p.px(10.);
                let room = (end - tail).max(0);
                p.text(Rect { x: tail, width: room, ..*r }, &page::cut(Style::Quiet, &whole.tail, room, p.scale), Style::Quiet, Align::Start, c.secondary);
            }
        }
        if !going.lines.is_empty() {
            p.marks.push(Mark::Clip(Some(going.view)));
            for (n, (line, r)) in going.lines.iter().enumerate() {
                // A line over each but the first of a box without a title.
                if n > 0 || going.whole.is_some() {
                    the::row_rule(p, r.x, r.y, r.width, theme);
                }
                match line {
                    Line::Place(at) => p.text(Rect { x: r.x + p.px(14.), width: r.width - p.px(28.), ..*r }, &visible(&self.sections[*at].title), Style::Message, Align::Start, c.tertiary),
                    Line::Said(at, says, marked, words) => {
                        p.text(Rect { x: r.x + p.px(14.), width: says - r.x - p.px(14.), ..*r }, &visible(&self.sections[*at].title), Style::Message, Align::Start, c.tertiary);
                        p.sized(Rect { x: *says, width: p.px(13.), ..*r }, marked.icon(step), 13., marked.ink(theme));
                        let x = says + p.px(SAYS);
                        p.text(Rect { x, width: r.x + r.width - p.px(14.) - x, ..*r }, words, Style::Message, Align::Start, c.secondary);
                    }
                    Line::Note(words) => {
                        let high = p.px(WORDS);
                        let top = r.y + (r.height - high * words.len() as i32) / 2;
                        for (n, words) in words.iter().enumerate() {
                            p.text(Rect { x: r.x + p.px(14.), y: top + high * n as i32, width: r.width - p.px(28.), height: high }, words, Style::Message, Align::Start, c.tertiary);
                        }
                    }
                    Line::Entry(row) => self.draw_entry(p, row, *r, theme),
                }
            }
            for (spot, words, look, r) in &going.buttons {
                draw_button(p, *r, words, *look, lit(spot), self.focus.as_ref() == Some(spot), theme);
            }
            p.marks.push(Mark::Clip(None));
        }
        if let Some(r) = going.away {
            the::cross(p, r, lit(&Spot::Away), theme);
            if self.focus == Some(Spot::Away) {
                the::ring(p, r, the_scale::CONTROL, theme);
            }
        }
    }

    /// What a row says of one: its words, how it is marked, and what comes
    /// after them where there is room.
    fn said_of(&self, at: usize, entry: &Entry) -> (String, Marked, &'static str) {
        let section = &self.sections[at];
        let away = section.lost && !entry.state.over();
        let after = match entry.state {
            State::Waits(at_work) if entry.kind == Kind::Update && !away => now_words(at_work),
            _ => "",
        };
        // Of several it is said once, over them.
        let says = if self.goings().nth(1).is_none() { section.says(entry) } else { entry.says() };
        (says, if away { Marked::Waits } else { Marked::of(&entry.state) }, after)
    }

    /// What a press on Update Now does, said over the button where the row
    /// has no room for it.
    pub(in crate::app::agents) fn deed_tip(&self, spot: &Spot) -> Option<String> {
        let Spot::Going(Deed::Now, at, id) = *spot else { return None };
        let State::Waits(at_work) = self.sections.get(at)?.numbered(id)?.state else { return None };
        Some(now_words(at_work).trim_end_matches('.').to_owned())
    }

    fn draw_entry(&self, p: &mut Paint<'_, '_>, row: &Row, r: Rect, theme: &Theme) {
        let &Row { at, id, end, .. } = row;
        let Some(entry) = self.sections[at].numbered(id) else { return };
        let c = &theme.chrome;
        let (high, down, words) = match () {
            () if row.line.is_some() => (p.px(DENSE), 7., 0),
            () if row.under.is_empty() => (p.px(ENTRY), 6., p.px(24.)),
            () => (p.px(UNDER) + p.px(WORDS) + p.px(FOOT), 9., p.px(UNDER)),
        };
        let (side, room) = (p.px(if row.line.is_some() { SMALL } else { SIGN }), p.px(SIGN));
        let tile = Rect { x: r.x + p.px(12.) + (room - side) / 2, y: r.y + (high - side) / 2, width: side, height: side };
        draw_tile(p, tile, self.agent_of(at, entry), false, theme);
        let x = r.x + p.px(12.) + room + p.px(11.);
        if let Some((says, versions)) = row.line {
            let title = visible(&entry.title);
            let name = Rect { x, width: says - x, height: high, ..r };
            p.text(name, &title, Style::Quiet, Align::Start, c.label);
            if versions {
                let after = x + wide(Style::Quiet, &title, p.scale) + p.px(8.);
                p.text(Rect { x: after, width: (says - after).max(0), ..name }, &entry.versions(), Style::Message, Align::Start, c.tertiary);
            }
            let (words, marked, _) = self.said_of(at, entry);
            p.sized(Rect { x: says, width: p.px(13.), ..name }, marked.icon(self.step.get()), 13., marked.ink(theme));
            let at = says + p.px(SAYS);
            p.text(Rect { x: at, width: (end - at).max(0), ..name }, &words, Style::Message, Align::Start, c.secondary);
            return;
        }
        let first = Rect { x, y: r.y + p.px(down), width: (end - x).max(0), height: p.px(18.) };
        let second = Rect { y: r.y + words, height: p.px(WORDS), ..first };
        let title = visible(&entry.title);
        p.text(first, &title, Style::Quiet, Align::Start, c.label);
        let mut after = first.x + wide(Style::Quiet, &title, p.scale) + p.px(8.);
        for (words, ink) in [(self.whose(at), c.secondary), (entry.versions(), c.tertiary)] {
            let w = wide(Style::Message, &words, p.scale);
            if !words.is_empty() && after + w <= end {
                p.text(Rect { x: after, width: w, ..first }, &words, Style::Message, Align::Start, ink);
                after += w + p.px(8.);
            }
        }
        let (says, marked, more) = self.said_of(at, entry);
        let sign = Rect { width: p.px(13.), ..second };
        p.sized(sign, marked.icon(self.step.get()), 13., marked.ink(theme));
        let words = Rect { x: second.x + p.px(SAYS), width: (second.width - p.px(SAYS)).max(0), ..second };
        let ink = if matches!(marked, Marked::Asks | Marked::Failed) { c.label } else { c.secondary };
        if !row.under.is_empty() {
            let room = Rect { width: r.x + r.width - p.px(12.) - words.x, ..words };
            for (n, line) in row.under.iter().enumerate() {
                p.text(Rect { y: room.y + p.px(WORDS) * n as i32, ..room }, &page::cut(Style::Message, line, room.width, p.scale), Style::Message, Align::Start, ink);
            }
            return;
        }
        p.text(words, &says, Style::Message, Align::Start, ink);
        let next = words.x + wide(Style::Message, &says, p.scale) + p.px(8.);
        if !more.is_empty() && next + wide(Style::Message, more, p.scale) <= end {
            p.text(Rect { x: next, width: end - next, ..second }, more, Style::Message, Align::Start, c.tertiary);
        }
    }

    /// "on studio" after the name of one that stands alone on a page of
    /// several computers.
    fn whose(&self, at: usize) -> String {
        if self.goings().nth(1).is_none() && self.sections.len() > 1 { format!("on {}", self.sections[at].place()) } else { String::new() }
    }

    fn agent_of(&self, at: usize, entry: &Entry) -> Option<Agent> {
        self.sections[at].profile(&entry.profile).map(|profile| profile.agent).or_else(|| Agent::offered(entry.profile.split('@').next().unwrap_or_default()))
    }

    pub(super) fn draw_printed(&self, p: &mut Paint<'_, '_>, printed: &Printed, theme: &Theme) {
        let Some(output) = &self.output else { return };
        let c = &theme.chrome;
        let entry = self.sections.get(output.at).and_then(|section| section.numbered(output.id));
        let title = entry.map(|entry| format!("What the {} of {} printed", if entry.kind == Kind::Install { "install" } else { "update" }, visible(&entry.title))).unwrap_or_default();
        let room = Rect { width: (printed.copy.x - p.px(12.) - printed.line.x).max(0), ..printed.line };
        p.text(room, &title, Style::Headline, Align::Start, c.label);
        let lit = |spot: Spot| self.hover.as_ref() == Some(&spot);
        if !output.said.field.value.is_empty() {
            draw_button(p, printed.copy, self.copy_words(), Look::Plain, lit(Spot::PrintedCopy), self.focus == Some(Spot::PrintedCopy), theme);
        }
        the::cross(p, printed.close, lit(Spot::PrintedClose), theme);
        let focused = self.focus == Some(Spot::Printed);
        p.fill(printed.words, 8., tint(c.label, 0x0c));
        if focused {
            the::ring(p, printed.words, 8., theme);
        }
        let quiet = match (&output.why, &output.reading) {
            (Some(why), _) => Some(why.as_str()),
            (None, Some(_)) => Some("Reading what it printed…"),
            (None, None) if output.said.field.value.is_empty() => Some("It printed nothing."),
            _ => None,
        };
        match quiet {
            Some(words) => p.text(Rect { x: printed.words.x + p.px(12.), y: printed.words.y + p.px(8.), width: (printed.words.width - p.px(24.)).max(0), height: p.px(18.) }, words, Style::Quiet, Align::Start, c.secondary),
            // Read, not written: no caret of it is told.
            None => _ = output.said.draw_focused(p, printed.words, theme, "", focused),
        }
    }

    pub(super) fn copy_words(&self) -> &'static str {
        if self.was_copied(&Spot::PrintedCopy) { COPIED } else { COPY_WORD }
    }

    /// What the seam has of it: each part where it lies.
    pub(super) fn describe_going(&self, layout: &Layout) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let going = &layout.going;
        if going.rect.height == 0 {
            return out;
        }
        let name = |at: usize, id: u32| format!("{}.{}", self.sections[at].computer, self.sections[at].numbered(id).map(|entry| entry.profile.as_str()).unwrap_or_default());
        let focused = |spot: &Spot| if self.focus.as_ref() == Some(spot) { " focused" } else { "" };
        if let Some((whole, r)) = &going.whole {
            let _ = writeln!(out, "agents-going {r} {} | {} | {}", whole.marked.word(), whole.words, whole.tail);
        }
        for (line, r) in &going.lines {
            let hidden = if r.y + r.height <= going.view.y || r.y >= going.view.y + going.view.height { " hidden" } else { "" };
            match line {
                Line::Place(at) => _ = writeln!(out, "agents-going-place {} {r}{hidden} | {}", self.sections[*at].computer, self.sections[*at].title),
                Line::Said(at, _, _, words) => _ = writeln!(out, "agents-going-place {} {r}{hidden} | {} | {words}", self.sections[*at].computer, self.sections[*at].title),
                Line::Note(words) => _ = writeln!(out, "agents-going-note {r}{hidden} | {}", words.join(" ")),
                Line::Entry(Row { at, id, .. }) => {
                    let Some(entry) = self.sections[*at].numbered(*id) else { continue };
                    let (says, marked, _) = self.said_of(*at, entry);
                    let _ = writeln!(out, "agents-going-row {} {r} {}{hidden} | {} | {} | {says}", name(*at, *id), marked.word(), entry.title, entry.versions());
                }
            }
        }
        for (spot, words, _, r) in &going.buttons {
            let of = match spot {
                Spot::Going(_, at, id) => name(*at, *id),
                Spot::Moonship(names) => names.join(","),
                _ => continue,
            };
            let _ = writeln!(out, "button agents-{} {of} {r}{} | {words}", spot.word(), focused(spot));
        }
        if let Some(r) = going.away {
            let _ = writeln!(out, "button agents-updates-away {r}{} | ×", focused(&Spot::Away));
        }
        if let (Some(printed), Some(output)) = (&layout.printed, &self.output) {
            let of = name(output.at, output.id);
            let _ = writeln!(out, "agents-printed {of} {}{} | {}", printed.words, focused(&Spot::Printed), output.said.field.value.replace('\n', "⏎"));
            let _ = writeln!(out, "button agents-printed-copy {of} {} | {}", printed.copy, self.copy_words());
            let _ = writeln!(out, "button agents-printed-close {of} {} | ×", printed.close);
        }
        out
    }
}

const COPY_WORD: &str = "Copy";

/// Whether a key only reads what is shown: goes through it, takes all of it
/// or copies.
pub(super) fn reads(key: &window::Key) -> bool {
    let primary = key.modifiers & if cfg!(target_os = "linux") { modifiers::CONTROL } else { modifiers::COMMAND } != 0;
    matches!(key.code, 0x7b | 0x7c | 0x7d | 0x7e | 0x73 | 0x74 | 0x77 | 0x79) || primary && matches!(key.base.to_ascii_lowercase().as_str(), "a" | "c")
}

#[cfg(test)]
mod tests;
