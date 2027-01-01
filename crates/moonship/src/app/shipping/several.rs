//! What the panel keeps of a row with several repositories. The chosen one
//! is what the rest of the panel is about: its message, its button, its
//! commits. The others stand under their names beside it. One light read
//! tells what waits in each; the chosen one is read whole by its own clock,
//! and another only while it is open and once the light read says that
//! something changed there.
use super::clock::{Clock, Sight};
use super::scene::{Rows, Scene};
use super::state::{Checks, Operation, Standing, State, count, files_titled, flag};
use super::*;
use crate::app::page;
use crate::app::projects::{GONE, Repository, array, read, text};
use crate::app::pull_marks::Mark as PullMark;
use crate::app::writer::Writer;
use crate::json::Value;

/// How often all are looked at while an agent works in sight.
const EACH: Duration = Duration::from_secs(30);
/// With more than so many that changed, only the chosen one begins open.
const OPEN: usize = 4;
/// More than so many that have nothing to say stand in one row.
const QUIET: usize = 3;
/// How long the panel waits for the chosen one before it shows the others
/// without it.
const WAITS: Duration = Duration::from_secs(1);
/// How long the button takes no press after another repository's name came
/// on it.
const NAMED: Duration = Duration::from_millis(500);

/// What a repository's heading says, from the light read of all or from a
/// whole read of that one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brief {
    pub branch: String,
    pub files: usize,
    pub staged: usize,
    pub lines: (usize, usize),
    /// Whether the lines of every file are counted.
    pub complete: bool,
    /// Commits that wait to be pushed, and those that wait to be pulled.
    pub ahead: usize,
    pub behind: usize,
    pub conflicts: usize,
    pub paused: Option<Operation>,
    pub pull: Option<PullMark>,
    /// Why it cannot be read, or what stands in its way.
    pub problem: String,
    /// Its own programs wait for a person's yes.
    pub waits: bool,
}

impl Brief {
    fn read(body: &str, value: &Value) -> Option<Self> {
        let given = |key: &str| text(value, key);
        let many = |key: &str| count(body, value, key);
        let pull = value.get("pull").and_then(|pull| {
            Some(PullMark {
                number: count(body, pull, "number").filter(|number| *number > 0)? as u64,
                state: text(pull, "state")?,
                checks: text(pull, "checks")?,
                url: text(pull, "url").filter(|url| url.starts_with("https://")).unwrap_or_default(),
                ..PullMark::default()
            })
        });
        let waits = flag(body, value, "allow") == Some(true);
        Some(Self {
            branch: given("branch")?,
            files: many("files")?,
            staged: many("staged")?,
            lines: (many("added")?, many("removed")?),
            complete: flag(body, value, "complete")?,
            ahead: many("ahead")?,
            behind: many("behind")?,
            conflicts: many("conflicts")?,
            paused: Operation::named(&given("paused")?),
            pull,
            // That its programs wait for a yes is no problem of what is
            // read, and has words of its own.
            problem: given("problem").filter(|_| !waits).unwrap_or_default(),
            waits,
        })
    }

    /// The same of one that was read whole. `before` knows its pull request
    /// where GitHub was not asked for that.
    pub fn of(state: &State, before: Option<&Brief>) -> Self {
        let seen = |pull: &Pull| PullMark {
            number: u64::from(pull.number),
            title: pull.title.clone(),
            url: pull.url.clone(),
            state: match pull.state {
                Standing::Open => "open",
                Standing::Draft => "draft",
                Standing::Merged => "merged",
                Standing::Closed => "closed",
            }
            .into(),
            checks: match pull.checks {
                Checks::Passing => "passing",
                Checks::Failing => "failing",
                Checks::Running => "running",
                Checks::None => "",
            }
            .into(),
            ..PullMark::default()
        };
        Self {
            branch: state.branch.clone(),
            files: state.files.iter().filter(|row| row.status != '=').count(),
            staged: state.staged(),
            lines: state.lines,
            complete: state.complete,
            ahead: if state.remoteless { 0 } else { state.ahead },
            behind: state.behind,
            conflicts: match &state.paused {
                Some(paused) => paused.unresolved.len(),
                None => state.files.iter().filter(|row| row.status == 'U').count(),
            },
            paused: state.paused.as_ref().map(|paused| paused.operation),
            pull: match &state.pull {
                Some(pull) => Some(seen(pull)),
                None if state.checked => None,
                None => before.filter(|before| before.branch == state.branch).and_then(|before| before.pull.clone()),
            },
            // The one reason that is as true of it once it is read whole.
            problem: if state.remoteless && state.reason == review::ship::NO_ORIGIN { projects::ONLY_HERE.to_owned() } else { String::new() },
            waits: state.programs.is_some(),
        }
    }

    /// Whether two looks saw the same, as far as counts tell.
    fn counts_as(&self, other: &Self) -> bool {
        let of = |brief: &Self| (brief.files, brief.staged, brief.ahead, brief.behind, brief.conflicts, brief.paused);
        of(self) == of(other) && self.branch == other.branch && (self.lines == other.lines || !self.complete || !other.complete)
    }

    /// Whether it has something that is not committed, or waits in the
    /// middle of an operation.
    pub fn changed(&self) -> bool {
        self.files > 0 || self.paused.is_some()
    }

    /// Whether its folder is gone, as the light read has it.
    fn gone(&self) -> bool {
        self.problem == GONE
    }

    /// All there is to say of one whose folder is gone: nothing that was
    /// counted in it before.
    fn without_folder() -> Self {
        Self { problem: GONE.to_owned(), ..Self::default() }
    }

    /// Whether there is nothing to say of it but its name.
    fn plain(&self) -> bool {
        !self.changed() && self.ahead == 0 && self.pull.is_none() && self.problem.is_empty()
    }

    /// What it waits for, at the right of its name, and how far that holds
    /// it up: a conflict before the rest, then what is to be pushed.
    pub fn waiting(&self) -> Option<(String, Holds)> {
        match (self.conflicts, self.paused, self.ahead) {
            (1, ..) => Some(("1 conflict".into(), Holds::Torn)),
            (conflicts @ 2.., ..) => Some((format!("{conflicts} conflicts"), Holds::Torn)),
            (_, Some(paused), _) => Some((paused.doing().to_owned(), Holds::Up)),
            _ if self.waits && self.files > 0 => Some(("Waits for your Allow".into(), Holds::Up)),
            (_, _, 1) => Some(("1 commit to push".into(), Holds::Nothing)),
            (_, _, ahead @ 2..) => Some((format!("{ahead} commits to push"), Holds::Nothing)),
            _ => None,
        }
    }
}

/// How far what a repository waits for holds it up, which is the color it is
/// said in: that of the same in the list of workspaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    /// Files in conflict.
    Torn,
    /// Git waits in the middle of something, or its programs for a yes.
    Up,
    Nothing,
}

/// What a light read of a row told.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Light {
    briefs: Vec<(String, Brief)>,
    /// How many repositories stand in its folder that the project has not.
    found: usize,
}

impl Light {
    pub(super) fn parse(body: &str, row: &str) -> Option<Self> {
        let root = read(body)?;
        if text(&root, "workspace")? != row {
            return None;
        }
        let one = |value: &Value| Some((text(value, "id")?, Brief::read(body, value)?));
        Some(Self { briefs: array(&root, "repositories")?.iter().filter_map(one).collect(), found: array(&root, "found").map_or(0, <[Value]>::len) })
    }
}

/// One of the repositories of the row.
#[derive(Debug, Default)]
pub(super) struct One {
    pub of: Repository,
    pub brief: Option<Brief>,
    /// What was known of it when it was last asked for whole.
    asked: Option<Brief>,
    /// Which whole read its heading last learned from, and which answer of
    /// GitHub.
    looks: u64,
    answers: u64,
    /// Whether its folder was found gone, or there, that the list of projects
    /// has otherwise: that is read anew once for it.
    doubted: Option<bool>,
    /// Whether its last whole read failed.
    failed: bool,
    /// The pull request that the light read told last.
    noted: Option<PullMark>,
    /// Whether it stands open by itself, and as the person left it; and
    /// whether it had changes when that was told last.
    opens: bool,
    by_hand: Option<bool>,
    had: bool,
}

impl One {
    /// Whether anything of it can be read at all.
    pub fn there(&self) -> bool {
        !self.of.missing && self.brief.as_ref().is_none_or(|brief| brief.problem.is_empty() || brief.changed() || !brief.branch.is_empty())
    }

    fn changed(&self) -> bool {
        self.brief.as_ref().is_some_and(Brief::changed)
    }

    /// Whether it is in the project's own folder there, which Settings has:
    /// that of a workspace is no one's to choose there.
    pub fn own(&self) -> bool {
        self.of.source.is_empty() || self.of.source == self.of.folder
    }

    /// Whether the light read told something that is not in what was read of
    /// it whole. That is asked for once.
    fn moved(&self, state: Option<&State>) -> bool {
        let now = self.brief.clone().unwrap_or_default();
        self.asked.as_ref() != Some(&now) && state.is_none_or(|state| !now.counts_as(&Brief::of(state, None)))
    }
}

/// What stands in the list, whatever its place there is by now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Key {
    /// A repository's name, with what changed in it or without.
    Head(String),
    /// A file, by its repository and its path, or by its place there while
    /// that was not read.
    File(String, Option<String>, usize),
    /// Those that stand in one row.
    Quiet,
    Commits,
    Commit([u8; 32]),
    ShowMore,
}

/// Where the list is scrolled to.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Stand {
    #[default]
    Top,
    /// One thing keeps its place in the panel, whatever comes or goes round
    /// it: what the pointer is on, else the first in sight.
    Keeps {
        key: Key,
        /// Its top, from the panel's, in pixels.
        at: f64,
        /// How far the list was scrolled then, for where that is gone.
        scroll: f64,
        /// It was pressed: it stays there even where the list has too little
        /// above it or below, as long as the pointer is on the list.
        pressed: bool,
    },
    /// The name of the one that was chosen by itself is in sight.
    Shows(String),
}

impl Stand {
    /// How far the list is scrolled, where `place` tells the top and the
    /// height of a thing in it, `top` is where the list begins in the
    /// panel, and `most` is as far as it scrolls.
    pub(super) fn scroll(&self, place: impl Fn(&Key) -> Option<(i32, i32)>, top: f64, height: f64, most: f64) -> f64 {
        match self {
            Self::Top => 0.,
            // All of its heading, and room for what is under it.
            Self::Shows(id) => crate::between(place(&Key::Head(id.clone())).map_or(0., |(y, high)| f64::from(y).min((f64::from(y + 3 * high) - height).max(0.))), 0., most),
            Self::Keeps { key, at, scroll, pressed } => match place(key) {
                // Never under what stands above the list.
                Some((y, _)) if *pressed => f64::from(y) - (at - top).max(0.),
                Some((y, _)) => crate::between(f64::from(y) - (at - top), 0., most),
                None => crate::between(*scroll, 0., most),
            },
        }
    }
}

/// A step for all that have something to it, as the menu offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct All {
    pub push: bool,
    pub ids: Vec<String>,
    pub says: String,
}

/// A commit or a push in several repositories, one after the other, until
/// one of them refuses. What it says at its end names each of them.
#[derive(Debug)]
struct Round {
    push: bool,
    /// Those still to come, each by its id and its name, the one that is at
    /// it first.
    left: VecDeque<(String, String)>,
    /// The names of those that went.
    went: Vec<String>,
    /// Those it passed by, and why.
    passed: Vec<((String, String), String)>,
    /// The message that was in sight, for each of them, and who writes one
    /// where that is empty.
    message: String,
    writer: Option<Writer>,
    /// In whose field that was typed, until the commit there took it.
    from: Option<String>,
    turn: Turn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Begins,
    /// It is read anew, so that what goes is what is there now. Which read
    /// was the last before.
    Reads(u64),
    /// The agent writes its message.
    Writes,
    /// Its commit or its push is on its way (`Work::ended`).
    Runs,
}

/// What a look at the one that is at it came to.
#[derive(Debug, PartialEq, Eq)]
enum Next {
    /// It is at it, and whether there is something else to show of that.
    Waits(bool),
    Went,
    /// It has nothing to do with it any more, and why.
    Passes(String),
    /// Neither it goes nor one after it. Why, where that does not stand in
    /// red at it.
    Stops(Option<String>),
    /// The same, and nobody knows whether this one went: that stands there.
    Lost,
}

impl Round {
    /// Goes on in the one that is at it.
    fn look(&mut self, view: View, work: &mut Work, name: &str, now: Instant) -> Next {
        // The end of its own step alone counts: files are ticked meanwhile,
        // and looks taken, which end as well.
        if self.turn == Turn::Runs {
            return match work.ended.take() {
                Some(Ended::Went) => {
                    work.leaves_none = None;
                    Next::Went
                }
                Some(Ended::Unknown) => Next::Lost,
                None if work.job.as_ref().is_some_and(|job| job.round) => Next::Waits(false),
                _ => Next::Stops(None),
            };
        }
        if let Some(away) = work.away() {
            return Next::Stops(Some(away));
        }
        // What was pressed there before is done first, also a commit that
        // waits for its own words.
        let waits = self.turn != Turn::Writes && (work.commit_written || work.commit_go);
        if work.doing().is_some() || work.looking(Look::Here) || waits {
            return Next::Waits(false);
        }
        match self.turn {
            Turn::Writes if std::mem::take(&mut work.commit_go) => {
                let _ = work.commit(view, false, false);
                self.follows(work)
            }
            // Stopped, or it could not be written: its field says so.
            Turn::Writes if !work.commit_written => Next::Stops(None),
            Turn::Writes => Next::Waits(false),
            Turn::Reads(looks) if work.unread.is_some() || work.looks != looks => self.begin(view, work, name),
            // A tick can have taken the place of its read.
            _ => {
                self.turn = Turn::Reads(work.looks);
                (work.unread, work.ended) = (None, None);
                work.read(view, Look::Here, now);
                Next::Waits(false)
            }
        }
    }

    /// Begins its commit or its push, by what was read of it just now.
    fn begin(&mut self, view: View, work: &mut Work, name: &str) -> Next {
        let Some(state) = work.state.as_ref().filter(|_| work.unread.is_none()) else { return Next::Stops(None) };
        // Where Git waits by now, as in a merge that an agent began, it is
        // said as its row in the list says it.
        if state.paused.is_some() || state.files.iter().any(|row| row.status == 'U') {
            let words = Brief::of(state, None).waiting().map(|(words, _)| words);
            return Next::Stops(words.map(|words| if self.left.len() == 1 { words } else { format!("{words} in {name}") }));
        }
        let why = match self.push {
            true => (state.ahead == 0).then_some("nothing is left to push there"),
            false => (state.staged() == 0).then_some("nothing is staged there any more"),
        };
        let waits = state.programs.is_some();
        if let Some(why) = why {
            return Next::Passes(why.to_owned());
        }
        if self.push {
            work.plan = None;
            work.run(view, Some(Doing::Push), |connection, id| push(connection, id, None));
            return self.follows(work);
        }
        // Its own words are of the last commit: that is not to be made again.
        if work.waits_for_amend() {
            return Next::Stops(None);
        }
        if waits {
            // The notice over its changes has Allow.
            let who = if self.left.len() == 1 { "it" } else { name };
            return Next::Stops(Some(format!("{who} waits for your Allow")));
        }
        if self.from.as_ref() != Some(&work.id) {
            work.give_words(&self.message);
        }
        if work.commit(view, false, false) {
            self.turn = Turn::Writes;
            return Next::Waits(true);
        }
        self.follows(work)
    }

    /// The step that was begun just now is this one's, by whose end it goes on.
    fn follows(&mut self, work: &mut Work) -> Next {
        self.turn = Turn::Runs;
        match work.job.as_mut().filter(|job| job.what.is_some()) {
            Some(job) => {
                job.round = true;
                Next::Waits(true)
            }
            None => Next::Stops(None),
        }
    }

    /// Whether it passed this one by.
    fn passes(&self, id: &str) -> bool {
        self.passed.iter().any(|((of, _), _)| of == id)
    }

    /// The message that did not go to all is in one field at the end: that of
    /// `holds`, which stopped it, or is the next that is left where Git waits
    /// in that one, or was passed by and is the next to commit in. It is not
    /// that one's own, and no other has it, so that it is corrected in one
    /// place.
    fn leaves<'a>(&self, works: impl Iterator<Item = &'a mut Work>, holds: Option<&str>) {
        if self.message.is_empty() {
            return;
        }
        let from = self.from.as_deref();
        // With its commit begun it is there already, as it was corrected.
        let begun = matches!(self.turn, Turn::Writes | Turn::Runs);
        let gone = |from: &str| holds.map_or_else(|| !self.went.is_empty() && !self.passes(from), |id| id != from);
        for work in works {
            if from == Some(work.id.as_str()) {
                if gone(&work.id) {
                    work.clear_of(&self.message);
                }
            } else if holds == Some(work.id.as_str()) && !begun {
                work.give_words(&self.message);
            }
        }
    }

    /// What is said at its end: where it went, and where it did not.
    fn says(&self, why: Option<&str>, lost: bool) -> String {
        let did = if self.push { "pushed" } else { "committed" };
        let not = |names: &[String], why: Option<&str>| {
            let was = if names.len() == 1 { "was" } else { "were" };
            format!("{} {was} not {did}{}.", page::names(names), why.map(|why| format!(": {why}")).unwrap_or_default())
        };
        let left: Vec<String> = self.left.iter().skip(usize::from(lost)).map(|(_, name)| name.clone()).collect();
        let went = (!self.went.is_empty()).then(|| done(self.push, &together(&self.went, "repositories")));
        let passed = self.passed.iter().map(|((_, name), why)| not(std::slice::from_ref(name), Some(why)));
        went.into_iter().chain(passed).chain((!left.is_empty()).then(|| not(&left, why))).collect::<Vec<_>>().join(" ")
    }
}

/// "web and server", and from three on only how many.
pub fn together(names: &[String], many: &str) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        more => format!("{} {many}", more.len()),
    }
}

/// What is said once a step went in these: a push is what happened last, also
/// where it went with its commit.
fn done(pushed: bool, names: &str) -> String {
    if pushed { format!("Pushed {names}.") } else { format!("Committed in {names}.") }
}

/// What the height of the part over the list was measured for, and that.
type Room = ((String, [i32; 3], u64), i32);

/// The order the repositories stand in, by their places in the project.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Order {
    /// Those with changes, each with its files under it.
    pub changed: Vec<usize>,
    /// Those without, a row each.
    pub quiet: Vec<usize>,
    /// How many more stand in one row.
    pub folded: usize,
}

/// What the panel keeps of one row.
pub(super) struct Several {
    connection: Connection,
    row: String,
    pub ones: Vec<One>,
    /// How many repositories stand in a folder without Git whose project
    /// has none.
    pub found: usize,
    /// Why the light read told nothing.
    pub unread: Option<String>,
    clock: Clock,
    reading: Option<mpsc::Receiver<Result<Light, String>>>,
    since: Instant,
    pub chosen: String,
    /// The first choice was made: from then on it is the person's.
    pub settled: bool,
    /// There was something to show of it once.
    pub shown: bool,
    /// Pressed, and chosen as soon as it was read whole.
    next: Option<(String, Instant)>,
    /// Those that stood in one row were asked for.
    quiet: bool,
    pub stand: Stand,
    /// The pointer is on the list.
    pointed: bool,
    /// How high the part over the list is, and what that was measured for:
    /// the chosen one, the panel's size, and how often they were read.
    pub room: std::cell::RefCell<Option<Room>>,
    /// What was done, until the next thing is.
    pub said: Option<String>,
    /// That was done while its person was in another workspace: they are told
    /// as they come back.
    tells: bool,
    round: Option<Round>,
    lost: bool,
    /// How often the light read told something new.
    pub looks: u64,
    /// The folder of one is gone, or there again, and the list of projects
    /// does not have it so yet.
    behind: bool,
}

impl Several {
    pub(super) fn new(connection: Connection, row: String, now: Instant) -> Self {
        Self {
            connection,
            row,
            ones: Vec::new(),
            found: 0,
            unread: None,
            clock: Clock::each(EACH),
            reading: None,
            since: now,
            chosen: String::new(),
            settled: false,
            shown: false,
            next: None,
            quiet: false,
            stand: Stand::Top,
            pointed: false,
            room: std::cell::RefCell::default(),
            said: None,
            tells: false,
            round: None,
            lost: false,
            looks: 0,
            behind: false,
        }
    }

    pub(super) fn is(&self, connection: &Connection, row: &str) -> bool {
        self.row == row && self.connection.same(connection)
    }

    /// Whether another has the same row.
    pub(super) fn is_of(&self, other: &Several) -> bool {
        self.is(&other.connection, &other.row)
    }

    /// Whether its row goes to another window.
    pub(super) fn goes(&self, connection: &Connection, goes: &Goes) -> bool {
        self.connection.same(connection) && goes.workspace(&self.row)
    }

    pub(super) fn place(&self, id: &str) -> Option<usize> {
        self.ones.iter().position(|one| one.of.id == id)
    }

    fn one_mut(&mut self, id: &str) -> Option<&mut One> {
        self.ones.iter_mut().find(|one| one.of.id == id)
    }

    fn name(&self, id: &str) -> String {
        self.ones.iter().find(|one| one.of.id == id).map(|one| visible(&one.of.name)).unwrap_or_default()
    }

    /// Goes along with the repositories the list tells: whether they are
    /// others now.
    pub(super) fn follow(&mut self, told: Vec<Repository>) -> bool {
        if self.ones.len() == told.len() && self.ones.iter().zip(&told).all(|(one, of)| one.of == *of) {
            return false;
        }
        let mut before = std::mem::take(&mut self.ones);
        for of in told {
            let mut one = before.iter().position(|one| one.of.id == of.id).map(|at| before.swap_remove(at)).unwrap_or_default();
            let was_missing = std::mem::replace(&mut one.of, of).missing;
            let gone = one.of.missing;
            // What was counted in it went with its folder, and that it was
            // gone is no news once it is back: the light read says the rest.
            if gone != was_missing && gone != one.brief.as_ref().is_some_and(Brief::gone) {
                one.brief = gone.then(Brief::without_folder);
                self.clock.again(Look::Here);
            }
            self.ones.push(one);
        }
        if self.settled && self.place(&self.chosen).is_none() {
            self.settle();
        }
        true
    }

    /// Takes what the light read told.
    pub(super) fn hear(&mut self, light: Result<Light, String>) {
        match light {
            Ok(light) => {
                (self.found, self.unread) = (light.found, None);
                for (id, mut brief) in light.briefs {
                    if let Some(one) = self.one_mut(&id) {
                        // It asks no server: until its computer notes something
                        // new of a pull request, what was seen of that is newer,
                        // as of one that was opened just now.
                        let noted = std::mem::replace(&mut one.noted, brief.pull.clone());
                        if let Some(before) = one.brief.as_ref().filter(|before| noted == brief.pull && before.branch == brief.branch) {
                            brief.pull.clone_from(&before.pull);
                        }
                        let doubted = Some(brief.gone()).filter(|gone| *gone != one.of.missing);
                        let anew = doubted.is_some() && one.doubted != doubted;
                        (one.doubted, one.brief) = (doubted, Some(brief));
                        self.behind |= anew;
                    }
                }
            }
            Err(reason) => self.unread = Some(reason),
        }
        self.unfold(false);
        if !self.settled {
            self.settle();
        }
    }

    /// Takes what was read whole of its repositories. Of one that could not
    /// be read any more the light read says why, as that its folder is gone,
    /// and is asked at once.
    fn learn_from(&mut self, works: &[Work]) {
        for work in works.iter().filter(|work| self.is(&work.connection, &work.row)).collect::<Vec<_>>() {
            if let Some(state) = &work.state {
                self.learn(&work.id, (work.looks, work.answers), state);
            }
            let failed = work.unread.is_some();
            if let Some(one) = self.one_mut(&work.id)
                && std::mem::replace(&mut one.failed, failed) != failed && failed
            {
                self.clock.again(Look::Here);
            }
        }
    }

    /// Takes what a whole read of one of them told. GitHub answers after Git,
    /// and with its pull request alone.
    fn learn(&mut self, id: &str, (looks, answers): (u64, u64), state: &State) {
        let Some(one) = self.one_mut(id) else { return };
        let news = (one.looks != looks, one.answers != answers);
        (one.looks, one.answers) = (looks, answers);
        if !state.git || news == (false, false) {
            // Of one whose folder is gone the light read says so.
            return;
        }
        let brief = Brief::of(state, one.brief.as_ref());
        if let (false, Some(known)) = (news.0, &mut one.brief) {
            known.pull = brief.pull;
            return;
        }
        (one.asked, one.brief) = (Some(brief.clone()), Some(brief));
        self.unfold(false);
    }

    /// The first with changes is chosen, or the project's own.
    fn settle(&mut self) {
        let first = self.ones.iter().find(|one| one.changed() && one.there()).or_else(|| self.ones.iter().find(|one| one.there())).or(self.ones.first());
        self.chosen = first.map(|one| one.of.id.clone()).unwrap_or_default();
        (self.settled, self.next) = (true, None);
    }

    /// Which stand open: those that changed, while they are few. One that
    /// had changes before stays as it stood, unless all is `afresh`.
    fn unfold(&mut self, afresh: bool) {
        let few = self.ones.iter().filter(|one| one.changed()).count() <= OPEN;
        for one in &mut self.ones {
            let changed = one.changed();
            if !changed {
                (one.opens, one.by_hand) = (false, None);
            } else if afresh || !one.had {
                one.opens = few;
            }
            one.had = changed;
        }
    }

    /// The row comes in front.
    fn arrive(&mut self) {
        if !std::mem::take(&mut self.tells) {
            self.said = None;
        }
        (self.quiet, self.next) = (false, None);
        self.unfold(true);
    }

    pub(super) fn opened(&self, at: usize) -> bool {
        self.ones.get(at).is_some_and(|one| one.changed() && one.by_hand.unwrap_or(one.opens || one.of.id == self.chosen))
    }

    /// Another one is chosen. The one before stays open or folded as it
    /// stood: a press folds nothing but what it is on.
    pub(super) fn turn(&mut self, id: &str) {
        if let Some(open) = self.place(&self.chosen).map(|at| self.opened(at))
            && let Some(one) = self.ones.iter_mut().find(|one| one.of.id == self.chosen)
        {
            one.opens = open;
        }
        self.chosen = id.to_owned();
        (self.next, self.said) = (None, None);
    }

    /// The order they stand in: those with changes, then those without, each
    /// as the project has them. A choice changes nothing in it, nor does a
    /// push. Many that have nothing to say but their name come last, in one
    /// row until that is pressed.
    pub(super) fn order(&self, briefs: &[Option<Brief>]) -> Order {
        let changed = |at: &usize| briefs[*at].as_ref().is_some_and(Brief::changed);
        let plain = |at: &usize| !self.ones[*at].of.missing && briefs[*at].as_ref().is_some_and(Brief::plain);
        let (changed, others): (Vec<usize>, Vec<usize>) = (0..self.ones.len()).partition(changed);
        let (mut rest, mut quiet): (Vec<usize>, Vec<usize>) = others.iter().partition(|at| plain(at));
        let chosen = |at: &usize| self.ones[*at].of.id == self.chosen;
        let folded = rest.iter().filter(|at| !chosen(at)).count();
        if folded <= QUIET {
            return Order { changed, quiet: others, folded: 0 };
        }
        if !self.quiet {
            rest.retain(chosen);
        }
        quiet.append(&mut rest);
        Order { changed, quiet, folded: if self.quiet { 0 } else { folded } }
    }

    /// The next with files to commit after the one with this id, going
    /// round; not that one itself.
    fn after(&self, id: &str) -> Option<String> {
        let at = self.place(id)?;
        let count = self.ones.len();
        (1..count).map(|step| &self.ones[(at + step) % count]).find(|one| one.there() && one.brief.as_ref().is_some_and(|brief| brief.files > 0)).map(|one| one.of.id.clone())
    }

    fn ask(&mut self, view: View, now: Instant) {
        self.clock.asked(Look::Here, now);
        let (tx, answer) = mpsc::channel();
        let (connection, row, waker) = (self.connection.clone(), self.row.clone(), view.waker());
        let reading = std::thread::Builder::new().name("shipping".into()).spawn(move || {
            let told = request(&connection, &["ship", &row, "--repositories"]);
            let light = told.and_then(|body| Light::parse(&body, &row).ok_or_else(|| UPDATE.into()));
            if tx.send(light).is_ok() {
                waker.wake();
            }
        });
        self.reading = reading.is_ok().then_some(answer);
    }

    /// Takes the light read that came: whether it told anything new.
    fn poll(&mut self, now: Instant) -> bool {
        let Some(reading) = &self.reading else { return false };
        let light = match reading.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err(LOST.into()),
            Ok(light) => light,
        };
        self.reading = None;
        let before = (self.settled, self.found, self.unread.clone(), self.ones.iter().map(|one| one.brief.clone()).collect::<Vec<_>>());
        self.hear(light);
        let news = (self.settled, self.found, self.unread.clone(), self.ones.iter().map(|one| one.brief.clone()).collect::<Vec<_>>()) != before;
        self.clock.answered(Look::Here, now, news);
        self.looks += u64::from(news);
        news
    }

    /// The first look takes so long that this is worth a word.
    pub(super) fn late(&self, now: Instant) -> bool {
        !self.shown && now.duration_since(self.since) >= PATIENCE
    }

    /// Which of them is at it in a step for several.
    pub(super) fn at_it(&self) -> Option<(bool, &str)> {
        let round = self.round.as_ref()?;
        Some((round.push, &round.left.front()?.0))
    }

    /// Whether the agent writes for one in a step for several, which goes on
    /// with those words by itself.
    pub(super) fn writes(&self, id: &str) -> bool {
        self.round.as_ref().is_some_and(|round| round.turn == Turn::Writes && round.left.front().is_some_and(|(of, _)| of == id))
    }
}

/// The name on the button: the repository of which row, and since when it is
/// another than before.
pub(super) struct Named {
    row: String,
    id: String,
    since: Option<Instant>,
}

impl Front {
    /// The same for one of the row's repositories.
    fn of(&self, one: &Repository) -> Self {
        Self { id: one.id.clone(), folder: one.folder.clone(), terminal: None, whole: None, repositories: Vec::new(), ..self.clone() }
    }

    /// How it is looked at, as far as the window knows it.
    pub(super) fn sight(&self) -> Sight {
        Sight { panel: self.panel, active: self.active, keeps_up: self.keeps_up, ..Sight::default() }
    }
}

impl Shipping {
    /// What the row in front has several of, if it has.
    pub(super) fn several(&self) -> Option<&Several> {
        let work = self.work()?;
        self.several.iter().find(|several| several.is(&work.connection, &work.row)).filter(|several| several.ones.len() > 1)
    }

    fn several_mut(&mut self) -> Option<&mut Several> {
        let work = self.works.first().filter(|_| self.front)?;
        self.several.iter_mut().find(|several| several.is(&work.connection, &work.row)).filter(|several| several.ones.len() > 1)
    }

    /// The repositories that stand in the folder in front, where that has no
    /// Git and its project took none of them: how many, once that is known.
    pub(super) fn found(&self) -> Option<Option<usize>> {
        let work = self.work()?;
        let several = self.several.iter().find(|several| several.is(&work.connection, &work.row)).filter(|several| several.ones.is_empty())?;
        Some(several.settled.then_some(several.found))
    }

    /// The repository of the row in front with this id, where it was read
    /// whole: the chosen one, or another.
    pub(super) fn work_of(&self, id: &str) -> Option<&Work> {
        let front = self.work()?;
        self.works.iter().find(|work| work.id == id && work.row == front.row && work.connection.same(&front.connection))
    }

    pub(super) fn work_of_mut(&mut self, id: &str) -> Option<&mut Work> {
        let at = self.at(id)?;
        self.works.get_mut(at)
    }

    fn at(&self, id: &str) -> Option<usize> {
        let front = self.work()?;
        self.works.iter().position(|work| work.id == id && work.row == front.row && work.connection.same(&front.connection))
    }

    /// The name that sets the repository with this id apart, where the row
    /// in front has several.
    pub fn name_of(&self, id: &str) -> Option<String> {
        self.several().filter(|several| several.place(id).is_some()).map(|several| several.name(id))
    }

    /// The repository the button takes, by its id: of a row with one, the
    /// row's.
    pub fn chosen(&self) -> Option<&str> {
        self.work().map(|work| work.id.as_str())
    }

    /// Whether one of several has files that are not committed, as the light
    /// read told.
    pub fn has_files(&self, id: &str) -> bool {
        self.several().is_some_and(|several| several.ones.iter().any(|one| one.of.id == id && one.brief.as_ref().is_some_and(|brief| brief.files > 0)))
    }

    /// What the headings say, of each: what is in sight of one that was read
    /// whole, and else what the light read told last.
    pub(super) fn briefs(&self, several: &Several) -> Vec<Option<Brief>> {
        let of = |(at, one): (usize, &One)| {
            let seen = one.there() && (several.chosen == one.of.id || several.opened(at));
            let state = self.work_of(&one.of.id).filter(|_| seen).and_then(|work| work.state.as_ref()).filter(|state| state.git);
            state.map(|state| Brief::of(state, one.brief.as_ref())).or_else(|| one.brief.clone())
        };
        several.ones.iter().enumerate().map(of).collect()
    }

    /// Whether the folder of a repository was found gone, or there again, that
    /// the list of projects has otherwise: said once, and that is read anew.
    pub fn list_behind(&mut self) -> bool {
        let mut behind = false;
        self.several.iter_mut().for_each(|several| behind |= std::mem::take(&mut several.behind));
        behind
    }

    /// What the page of a pull request read of it: Changes says the same from
    /// then on, wherever it names that.
    pub fn saw_pull(&mut self, connection: &Connection, id: &str, mark: &PullMark) {
        let rows = self.several.iter_mut().filter(|several| several.connection.same(connection));
        for pull in rows.filter_map(|several| several.one_mut(id)?.brief.as_mut()?.pull.as_mut()).filter(|pull| pull.number == mark.number) {
            (pull.state, pull.checks) = (mark.state.clone(), mark.checks.clone());
        }
        self.works.iter_mut().filter(|work| work.id == id && work.connection.same(connection)).for_each(|work| work.saw_pull(mark));
    }

    /// What is not committed in each repository of the row in front, as the
    /// diff page has it: those with changes first, as they stand in the
    /// panel. Nothing where there is one alone.
    pub fn beside(&self) -> Vec<Beside> {
        let Some(several) = self.several() else { return Vec::new() };
        let one = |(one, brief): (&One, Option<Brief>)| Beside { of: one.of.id.clone(), name: one.of.name.clone(), short: one.of.short.clone(), files: brief.map(|brief| brief.files), shown: None, called: String::new() };
        let mut all: Vec<Beside> = several.ones.iter().zip(self.briefs(several)).filter(|(one, _)| one.there()).map(one).collect();
        all.sort_by_key(|one| one.files.is_none_or(|files| files == 0));
        all
    }

    /// What the panel is about: of a row with several repositories the
    /// chosen one. The others are read here, all of them lightly, and whole
    /// where they are in sight. And whether there is something else to show.
    pub(super) fn aim(&mut self, view: View, mut front: Front, now: Instant) -> (Front, bool) {
        let told = std::mem::take(&mut front.repositories);
        if told.len() == 1 || told.is_empty() && !front.bare {
            // The only one of a folder without Git is what there is to see.
            let aimed = told.first().map_or_else(|| front.clone(), |one| front.of(one));
            // A step for several goes on to its end with the one that is left.
            self.several.retain(|several| !several.is(&front.connection, &front.row) || several.round.is_some());
            if let Some(several) = self.several.iter_mut().find(|several| several.is(&front.connection, &front.row)) {
                several.follow(told);
            }
            return (aimed, false);
        }
        let known = self.several.iter().position(|several| several.is(&front.connection, &front.row));
        let mut several = match known {
            Some(at) => self.several.swap_remove(at),
            None => Several::new(front.connection.clone(), front.row.clone(), now),
        };
        let arrives = !self.work().is_some_and(|work| work.row == front.row && work.connection.same(&front.connection));
        let mut changed = several.follow(told);
        if arrives {
            several.arrive();
        }
        several.learn_from(&self.works);
        changed |= several.poll(now);
        let sight = front.sight();
        if arrives {
            several.clock.arrive(now, front.pulse.clone(), sight);
        } else {
            several.clock.follow(now, front.pulse.clone(), sight);
        }
        let lost = front.connection.stale() || front.connection.retired();
        if std::mem::replace(&mut several.lost, lost) != lost {
            several.clock.back(now);
        }
        if !lost && several.reading.is_none() && several.clock.wants(Look::Here, now) {
            several.ask(view, now);
        }
        let read = |id: &str, works: &[Work]| works.iter().any(|work| work.id == id && work.row == front.row && (work.state.is_some() || work.unread.is_some()));
        if let Some((id, since)) = several.next.clone()
            && (read(&id, &self.works) || now.duration_since(since) >= PATIENCE)
        {
            several.turn(&id);
            changed = true;
        }
        // Until there is something to choose by, the project's own is read.
        let chosen = several.place(&several.chosen).or(several.ones.first().map(|_| 0));
        let aimed = chosen.map_or_else(|| front.clone(), |at| front.of(&several.ones[at].of));
        // All that is open comes at once: nothing moves for what comes late.
        let open = |at: &usize| several.ones[*at].there() && (several.opened(*at) || several.ones[*at].of.id == aimed.id);
        let whole = || (0..several.ones.len()).filter(open).all(|at| read(&several.ones[at].of.id, &self.works));
        if !several.shown && several.settled && (whole() || now.duration_since(several.since) >= WAITS) {
            (several.shown, changed) = (true, true);
        }
        self.read_beside(view, &front, &mut several, &aimed.id, now);
        let rest = several.clock.rest(now, |_| several.reading.is_some());
        let waits = (!several.shown).then_some(PATIENCE).into_iter().chain(several.next.is_some().then_some(PATIENCE));
        for rest in rest.into_iter().chain(waits) {
            self.wake_in(view, rest, now);
        }
        self.several.push(several);
        (aimed, changed)
    }

    /// Reads those whole that are in sight beside the chosen one: an open
    /// one where the light read told something else of it, and the one whose
    /// diff the page shows as the chosen one, by its clock.
    fn read_beside(&mut self, view: View, front: &Front, several: &mut Several, chosen: &str, now: Instant) {
        for at in 0..several.ones.len() {
            let id = several.ones[at].of.id.clone();
            let page = front.shown.as_ref() == Some(&id);
            let next = several.next.as_ref().is_some_and(|(next, _)| *next == id);
            let takes_part = several.round.as_ref().is_some_and(|round| round.left.iter().any(|(left, _)| *left == id));
            let open = front.panel && several.opened(at);
            if id == chosen || !several.ones[at].there() || !(page || next || takes_part || open) {
                continue;
            }
            let of = front.of(&several.ones[at].of);
            let place = match self.works.iter().position(|work| work.is(&of)) {
                Some(place) => place,
                None => {
                    self.works.push(Work::new(&of).with_kept_words());
                    self.works.len() - 1
                }
            };
            let work = &mut self.works[place];
            if page {
                work.clock.follow(now, front.pulse.clone(), Sight { panel: true, ..front.sight() });
            }
            let one = &mut several.ones[at];
            let due = one.moved(work.state.as_ref()) || page && work.clock.wants(Look::Here, now);
            if due && !work.offline() && work.doing().is_none() && !work.looking(Look::Here) {
                one.asked = Some(one.brief.clone().unwrap_or_default());
                work.read(view, Look::Here, now);
            }
            let rest = work.clock.rest(now, |look| look == Look::There || work.looking(look)).filter(|_| page);
            if let Some(rest) = rest {
                self.wake_in(view, rest, now);
            }
        }
    }

    /// Wakes the window in so long, unless it wakes before.
    pub(super) fn wake_in(&mut self, view: View, rest: Duration, now: Instant) {
        let at = now + rest;
        if self.alarm.is_none_or(|alarm| alarm > at) {
            view.waker().wake_after(rest + Duration::from_millis(2));
            self.alarm = Some(at);
        }
    }

    /// Only the last rows are held, each with all it has. What is written in
    /// another waits on the disk for the next look at it.
    pub(super) fn keep_rows(&mut self) {
        let mut rows: Vec<(Connection, String)> = Vec::new();
        let gone = self.works.extract_if(.., |work| {
            let known = rows.iter().any(|(connection, row)| *row == work.row && connection.same(&work.connection));
            if !known && rows.len() < KEPT {
                rows.push((work.connection.clone(), work.row.clone()));
                return false;
            }
            !known
        });
        gone.for_each(|work| work.keep_words());
        self.several.retain(|several| rows.iter().any(|(connection, row)| several.is(connection, row)));
    }

    /// Another repository of the row, read before, is the chosen one from
    /// now on. So is each that something is done in, by a press on it, a
    /// row's menu or the yes to a question: the button and Return are for the
    /// one a person was at last.
    pub(super) fn turn_to(&mut self, id: &str, now: Instant) {
        let Some(at) = self.at(id).filter(|at| *at > 0) else { return };
        self.works[0].clock.leave();
        let work = self.works.remove(at);
        self.works.insert(0, work);
        self.works[0].clock.back(now);
        if let Some(several) = self.several_mut() {
            several.turn(id);
        }
        (self.hover, self.held) = (None, None);
    }

    /// A press on a repository's name: it is chosen and opened, or, chosen
    /// already, folded and opened again.
    fn press_name(&mut self, view: View, id: &str) {
        let now = Instant::now();
        let read = self.work_of(id).is_some_and(|work| work.state.is_some());
        let Some(several) = self.several_mut() else { return };
        let Some(at) = several.place(id).filter(|at| several.ones[*at].there()) else { return };
        if several.chosen == id {
            let open = several.opened(at);
            several.ones[at].by_hand = Some(!open);
            several.next = None;
            return;
        }
        several.ones[at].by_hand = Some(true);
        if read {
            return self.turn_to(id, now);
        }
        several.next = Some((id.to_owned(), now));
        view.waker().wake_after(PATIENCE + Duration::from_millis(2));
    }

    /// A press on something that is of one repository of the row, by its
    /// place among them. What is done in one chooses it; looking does not.
    pub(super) fn press_in(&mut self, view: View, at: u8, on: On, rect: Option<Rect>) -> Outcome {
        let Some(one) = self.several().and_then(|several| several.ones.get(usize::from(at))) else { return Outcome::Stay };
        let id = one.of.id.clone();
        match on.action {
            Action::Choose => self.press_name(view, &id),
            Action::Settings => return Outcome::Settings,
            Action::OpenAll => return Outcome::Show { of: id, what: None, name: String::new() },
            Action::File(row) => return self.open_row(&id, row),
            action => {
                self.turn_to(&id, Instant::now());
                if self.chosen() == Some(&id) {
                    return self.press_at(view, action, rect);
                }
            }
        }
        Outcome::Stay
    }

    /// Those that stood in one row stand each in its own.
    pub(super) fn show_quiet(&mut self) {
        if let Some(several) = self.several_mut() {
            several.quiet = true;
        }
    }

    /// Whether the button takes a press: what it names was drawn, and where
    /// that is another repository than before, a moment ago.
    pub(super) fn takes_press(&self) -> bool {
        self.shown_front() && (self.several().is_none() || self.named.borrow().as_ref().and_then(|named| named.since).is_none_or(|since| since.elapsed() >= NAMED))
    }

    /// Notes the name that is on the button now.
    pub(super) fn note_name(&self) {
        let Some(work) = self.work() else { return };
        let mut named = self.named.borrow_mut();
        match named.as_mut().filter(|named| named.row == work.row) {
            Some(named) if named.id == work.id => {}
            Some(named) => (named.id, named.since) = (work.id.clone(), Some(Instant::now())),
            None => *named = Some(Named { row: work.row.clone(), id: work.id.clone(), since: None }),
        }
    }

    /// The steps for all repositories that have something to them: where
    /// two or more have files staged, and commits to push.
    pub fn for_all(&self) -> Vec<All> {
        let Some(several) = self.several().filter(|several| several.round.is_none() && !several.lost) else { return Vec::new() };
        let briefs = self.briefs(several);
        let of = |can: &dyn Fn(&Brief) -> bool| -> (Vec<String>, Vec<String>) {
            let those = several.ones.iter().zip(&briefs).filter(|(one, brief)| one.there() && brief.as_ref().is_some_and(|brief| brief.paused.is_none() && brief.conflicts == 0 && can(brief)));
            those.map(|(one, _)| (one.of.id.clone(), visible(&one.of.name))).unzip()
        };
        let mut all = Vec::new();
        let (ids, names) = of(&|brief| brief.staged > 0);
        if ids.len() > 1 {
            let staged: usize = several.ones.iter().zip(&briefs).filter(|(one, _)| ids.contains(&one.of.id)).filter_map(|(_, brief)| brief.as_ref()).map(|brief| brief.staged).sum();
            all.push(All { push: false, ids, says: format!("Commit {} in {}", files_titled(staged), together(&names, "Repositories")) });
        }
        let (ids, names) = of(&|brief| brief.ahead > 0 && brief.behind == 0);
        if ids.len() > 1 {
            let says = if names.len() > 2 { format!("Push in {}", together(&names, "Repositories")) } else { format!("Push {}", together(&names, "")) };
            all.push(All { push: true, ids, says });
        }
        all
    }

    /// Begins a step in several repositories. The message in sight goes to
    /// each of them, whatever was typed for one alone, and `writer` writes one
    /// for each where that is empty. An amend that is open in one of them or
    /// in sight comes first: it is chosen, and nothing is committed anywhere.
    pub fn begin_all(&mut self, view: View, all: All, writer: Option<Writer>) {
        view.request_frame();
        if !all.push && self.said_first(|| super::said::After::All(all.clone(), writer.clone())) {
            return;
        }
        let Some(several) = self.several().filter(|several| several.round.is_none() && !several.lost) else { return };
        let left: VecDeque<(String, String)> = all.ids.iter().map(|id| (id.clone(), several.name(id))).collect();
        let from = several.chosen.clone();
        let amended = std::iter::once(&from).chain(&all.ids).find(|id| !all.push && self.work_of(id).is_some_and(Work::amends)).cloned();
        self.forget_said();
        if let Some(id) = amended {
            self.show_next(&id, Instant::now());
            self.keys = self.work_mut().is_some_and(Work::waits_for_amend);
            return;
        }
        let form = self.work().and_then(|work| work.form.as_ref()).filter(|_| !all.push);
        let message = form.map(|form| form.text.field.value.trim().to_owned()).unwrap_or_default();
        for id in &all.ids {
            if let Some(work) = self.work_of_mut(id) {
                (work.trouble, work.refused, work.notice, work.undo) = (None, None, None, None);
            }
        }
        if let Some(several) = self.several_mut() {
            several.round = Some(Round { push: all.push, left, went: Vec::new(), passed: Vec::new(), message, writer, from: Some(from), turn: Turn::Begins });
        }
        view.waker().wake();
    }

    /// The commit of one in a step for several waits for the agent's words:
    /// its computer and id, and who writes. The window has it write, and
    /// hands them over.
    pub fn wants_words(&self) -> Option<(Connection, String, Option<Writer>)> {
        self.several.iter().find_map(|several| {
            let round = several.round.as_ref().filter(|round| round.turn == Turn::Writes)?;
            let (id, _) = round.left.front()?;
            let work = self.works.iter().find(|work| work.id == *id && several.is(&work.connection, &work.row)).filter(|work| work.commit_written)?;
            Some((work.connection.clone(), work.id.clone(), round.writer.clone()))
        })
    }

    /// What follows by itself in a row with several: the next repository of
    /// a step for all, also while its person is in another workspace, and
    /// after a commit that left nothing to commit the next one that has.
    pub(super) fn go_on(&mut self, view: View, now: Instant) -> bool {
        let mut changed = false;
        for at in 0..self.several.len() {
            if let Some(round) = self.several[at].round.take() {
                changed |= self.go_round(view, at, round, now);
            }
        }
        if self.several_mut().is_some_and(|several| several.round.is_some()) {
            return changed;
        }
        self.move_on(now) || changed
    }

    /// The next in a step for several, in the row at this place. Whether
    /// there is something else to show of it.
    fn go_round(&mut self, view: View, at: usize, mut round: Round, now: Instant) -> bool {
        let front = self.work().is_some_and(|work| self.several[at].is(&work.connection, &work.row));
        let several = &mut self.several[at];
        let mut lost = false;
        let stopped = loop {
            let Some((id, name)) = round.left.front().cloned() else { break None };
            // The one a row has left is the row's own.
            let there = several.place(&id).is_some() || several.ones.is_empty() && id == several.row;
            let next = match self.works.iter_mut().find(|work| work.id == id && several.is(&work.connection, &work.row)) {
                // What has begun ends, also where it left the project since.
                Some(work) if there || round.turn == Turn::Runs => round.look(view, work, &name, now),
                // It is made with the next look at its row, as it takes part.
                None if there => Next::Waits(false),
                _ => Next::Passes("it is not in the project any more".into()),
            };
            match next {
                Next::Waits(shows) => {
                    several.round = Some(round);
                    return front && shows;
                }
                Next::Went => {
                    round.from.take_if(|from| *from == id);
                    round.went.push(name);
                }
                Next::Passes(why) => round.passed.push(((id, name), why)),
                Next::Stops(why) => break Some((id, why)),
                Next::Lost => {
                    lost = true;
                    break Some((id, None));
                }
            }
            round.left.pop_front();
            round.turn = Turn::Begins;
        };
        let said = round.says(stopped.as_ref().and_then(|(_, why)| why.as_deref()), lost);
        // What the last of them left is known here already.
        several.learn_from(&self.works);
        let next = stopped.is_none().then(|| {
            let chosen = self.works.iter().find(|work| work.id == several.chosen && several.is(&work.connection, &work.row))?;
            let bare = chosen.state.as_ref().is_some_and(|state| state.files.is_empty());
            several.after(&chosen.id).filter(|_| bare && !round.push)
        });
        let next = next.flatten();
        // Where Git waits there is no message to write: that is for the next
        // of those that are left.
        let paused = |id: &str| self.works.iter().any(|work| work.id == id && work.state.as_ref().is_some_and(|state| state.paused.is_some()));
        let of = stopped.as_ref().map(|(id, _)| round.left.iter().map(|(left, _)| left).find(|left| !paused(left)).unwrap_or(id));
        let holds = of.or(next.as_ref().filter(|id| round.passes(id))).cloned();
        round.leaves(self.works.iter_mut().filter(|work| several.is(&work.connection, &work.row)), holds.as_deref());
        // The one that stopped it is chosen, with what it said and its message
        // as it was; else the next that has files.
        match stopped.map(|(id, _)| id).or(next) {
            Some(id) if front => self.show_next(&id, now),
            Some(id) => {
                several.turn(&id);
                several.stand = Stand::Shows(id);
            }
            None => {}
        }
        let several = &mut self.several[at];
        // With the others taken out of the project meanwhile it is said as the
        // one says what it did.
        if several.ones.len() < 2 {
            let one = several.ones.first().map_or(&several.row, |one| &one.of.id);
            if let Some(work) = self.works.iter_mut().find(|work| work.id == *one && several.is(&work.connection, &work.row)) {
                work.notice = Some((said, None)).filter(|(said, _)| !said.is_empty());
            }
            return front;
        }
        (several.said, several.tells) = (Some(said).filter(|said| !said.is_empty()), !front);
        front
    }

    /// After a commit that left nothing to commit, the next repository that
    /// has something is chosen; nowhere else does the choice move by itself.
    fn move_on(&mut self, now: Instant) -> bool {
        // A commit that went while its person was in another one takes them
        // from nothing there, nor when they come back.
        let elsewhere = self.of_row().skip(1).filter_map(|work| work.leaves_none.take().map(|_| (work.id.clone(), work.pushed))).last();
        if let Some(several) = self.several_mut()
            && let Some((id, pushed)) = elsewhere
        {
            several.said = Some(done(pushed, &several.name(&id)));
            return true;
        }
        let Some(work) = self.work_mut() else { return false };
        if work.leaves_none.is_none_or(|looks| work.looks <= looks) || work.doing().is_some() {
            return false;
        }
        work.leaves_none = None;
        let left = work.state.as_ref().is_none_or(|state| !state.files.is_empty() || state.paused.is_some());
        if left || work.plan.is_some() || work.trouble.is_some() || work.open_after || work.opening {
            return false;
        }
        let (id, pushed) = (work.id.clone(), work.pushed);
        let Some((next, name)) = self.several().and_then(|several| Some((several.after(&id)?, several.name(&id)))) else { return false };
        self.show_next(&next, now);
        if let Some(several) = self.several_mut() {
            several.said = Some(done(pushed, &name));
        }
        true
    }

    /// One is chosen by itself: its name comes in sight.
    fn show_next(&mut self, id: &str, now: Instant) {
        if self.at(id).is_some() {
            self.turn_to(id, now);
        } else if let Some(several) = self.several_mut() {
            // Not read whole yet: it is, as the chosen one.
            several.turn(id);
        }
        if let Some(several) = self.several_mut() {
            several.stand = Stand::Shows(id.to_owned());
        }
    }

    /// What the closed panel's button says of a row with several: the same
    /// as their headings together.
    pub(super) fn pill_of_all(&self, several: &Several) -> Option<Pill> {
        let briefs: Vec<Brief> = self.briefs(several).into_iter().flatten().collect();
        let conflicts: usize = briefs.iter().map(|brief| brief.conflicts).sum();
        if let Some(paused) = briefs.iter().find_map(|brief| brief.paused) {
            return Some(Pill::Held(conflicts, paused.doing()));
        }
        let files: usize = briefs.iter().map(|brief| brief.files).sum();
        let lines = briefs.iter().fold((0, 0), |sum, brief| (sum.0 + brief.lines.0, sum.1 + brief.lines.1));
        let told = lines != (0, 0) && briefs.iter().all(|brief| brief.complete || brief.files == 0);
        (files > 0).then_some(if told { Pill::Lines(lines.0, lines.1) } else { Pill::Files(files) })
    }

    /// Something happened in the row in front that no pulse tells.
    pub(super) fn look_at_all(&mut self) {
        if let Some(several) = self.several_mut() {
            several.clock.again(Look::Here);
        }
    }

    /// What was said of the last step is over with the next.
    pub(super) fn forget_said(&mut self) {
        if let Some(several) = self.several_mut() {
            several.said = None;
        }
    }

    /// Whether anything turns beside the chosen one.
    pub(super) fn at_work(&self, several: &Several) -> bool {
        several.round.is_some() || several.ones.iter().filter_map(|one| self.work_of(&one.of.id)).any(|work| work.doing().is_some() || work.commit_written)
    }

    /// A question of the panel with the name of the repository it is about,
    /// where it does not say that itself.
    pub fn asks(&self, mut asking: Asking) -> Asking {
        let named = matches!(asking.what, Asked::Allow { .. } | Asked::Publish { .. });
        if let Some(name) = self.name_of(&asking.id).filter(|_| !named) {
            asking.title = scene::in_name(&asking.title, &name);
        }
        asking
    }

    /// A step of the menu that was opened for the repository with this id.
    pub fn take_of(&mut self, view: View, of: &str, step: Step) -> Outcome {
        if self.names(of) { self.take(view, step) } else { Outcome::Stay }
    }

    /// The repository with this id was named where the press was, in a menu or
    /// a question, whichever is on the button by now: it is chosen, and the
    /// press is for that one. Whether it is there.
    pub(super) fn names(&mut self, of: &str) -> bool {
        if self.several().is_none() {
            return true;
        }
        self.turn_to(of, Instant::now());
        let Some(work) = self.work().filter(|work| work.id == of) else { return false };
        self.drawn.replace(Some((work.connection.clone(), work.id.clone())));
        self.named.replace(Some(Named { row: work.row.clone(), id: work.id.clone(), since: None }));
        true
    }

    /// What the pointer rests on says in full.
    pub(super) fn tip(&self, on: On) -> Option<String> {
        let Some(at) = on.of else { return scene::tip(self.work()?, on.action) };
        let several = self.several()?;
        let one = several.ones.get(usize::from(at))?;
        let name = visible(&one.of.name);
        match on.action {
            // What its heading leaves out, and what stands under the pointer
            // no more.
            Action::Choose => {
                let brief = self.briefs(several).swap_remove(usize::from(at)).unwrap_or_default();
                let pull = brief.pull.map(|pull| format!("#{} {}", pull.number, pull.words()));
                let why = Some(brief.problem).filter(|why| !why.is_empty());
                let lines = [Some(visible(&one.of.folder)), pull, why];
                Some(lines.into_iter().flatten().collect::<Vec<_>>().join("\n"))
            }
            Action::OpenAll => Some(format!("Show every change in {name}")),
            Action::StageAll => Some(format!("Stage every changed file in {name}")),
            Action::UnstageAll => Some(format!("Take every file of {name} out of the commit")),
            action => scene::tip(self.work_of(&one.of.id)?, action),
        }
    }

    /// What is at this height of the panel keeps its place there from now
    /// on, whatever comes or goes round it. Something `pressed` does also
    /// where the list has too little over it or under it, until the pointer
    /// leaves the list.
    pub(super) fn keep_place(&mut self, scene: &Scene, area: Rect, y: f64, pressed: bool) {
        let Some(rows) = &scene.rows else { return };
        let from = f64::from(scene.list.y);
        self.stand_at(rows, scene.scroll, from - f64::from(area.y), y - from, pressed);
    }

    fn stand_at(&mut self, rows: &Rows, scroll: f64, list: f64, y: f64, pressed: bool) {
        let Some((what, nth, top)) = rows.at(y + scroll) else { return };
        let Some(key) = self.several().and_then(|several| self.key_of(several, (what, nth))) else { return };
        let Some(several) = self.several_mut() else { return };
        let pressed = pressed || several.pointed && matches!(several.stand, Stand::Keeps { pressed: true, .. });
        several.pointed = true;
        several.stand = Stand::Keeps { key, at: f64::from(top) - scroll + list, scroll, pressed };
    }

    /// The pointer left the list: it lies in its place again, with what was
    /// first in sight there. Whether that moved it.
    pub(super) fn let_place_go(&mut self, scene: &Scene, area: Rect) -> bool {
        let Some(rows) = scene.rows.as_ref().filter(|_| self.several_mut().is_some_and(|several| std::mem::take(&mut several.pointed))) else { return false };
        let scroll = crate::between(scene.scroll, 0., scene.most);
        if scroll > 0. {
            self.stand_at(rows, scroll, f64::from(scene.list.y - area.y), 0., false);
        }
        if let Some(several) = self.several_mut() {
            several.pointed = false;
            if scroll <= 0. {
                several.stand = Stand::Top;
            }
        }
        scroll != scene.scroll
    }

    /// The list is scrolled by so much under the pointer, never further out
    /// of its place than it was.
    pub(super) fn scroll_all(&mut self, scene: &Scene, area: Rect, y: f64, by: f64) {
        let Some(rows) = &scene.rows else { return };
        let scroll = crate::between(scene.scroll - by, scene.scroll.min(0.), scene.scroll.max(scene.most));
        let from = f64::from(scene.list.y);
        self.stand_at(rows, scroll, from - f64::from(area.y), y - from, !(0. ..=scene.most).contains(&scroll));
        if let Some(several) = self.several_mut()
            && let Stand::Keeps { pressed, .. } = &mut several.stand
        {
            *pressed = !(0. ..=scene.most).contains(&scroll);
        }
    }
}

impl Work {
    /// What stands in red for it, and whether a hook said it.
    pub(super) fn fault(&self) -> Option<(&str, bool)> {
        if let Some((reason, _)) = &self.trouble {
            return Some((reason, self.refused.is_some()));
        }
        let form = self.form.as_ref()?;
        Some((form.problem.as_deref()?, form.refused.is_some()))
    }
}

#[cfg(test)]
mod tests;
