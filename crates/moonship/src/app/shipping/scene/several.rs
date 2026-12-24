//! The panel of a row with several repositories. Over the list stands the
//! chosen one, as a row with one repository shows it, with its name on the
//! button; in the list stands each under its name, with what changed in it.
//! With one repository nothing of this is drawn.
use super::super::several::{Brief, Holds, Key, One, Order, Several};
use super::*;
use crate::app::{look as looks, projects::GONE, pull_marks};
use std::time::Instant;

/// How many signs of a name a button shows.
const NAME: usize = 18;
/// And of them before the sign of the cut, which is in the middle.
const MIDDLE: usize = (NAME - 1).div_ceil(2);
/// How many signs stand there of what sets a name apart from one that would
/// read the same, and how many there are at least behind the cut.
const APART: usize = 3;
/// Where a repository's name begins: over the letters of its files.
const LEFT: f64 = SIDE + 2. + 16. + 7.;
/// How high the part over the list is at least: a branch, a pull request,
/// the message and the button. Whichever of them the chosen one has, the
/// list begins at the same place, so that a choice moves nothing in it.
const TOP: f64 = 2. + 36. + 34. + 6. + FIELD + 40. + 4.;

/// The room that one line needs which says that nothing changed.
const CALM: f64 = 20.;

/// What the part over the list says otherwise where there are several.
#[derive(Default)]
pub struct Among {
    /// The chosen one's name, whole and as a button says it.
    pub name: String,
    pub short: String,
    /// The room its message takes beside its own, and what stands in that
    /// where it has none to write.
    pub spare: i32,
    pub calm: String,
    /// That stands there: nothing under it says it again.
    pub told: bool,
    /// What a step for several is doing.
    pub busy: Option<&'static str>,
    /// What was done last, where the choice went on by itself.
    pub said: Option<String>,
}

/// A name as a button says it, beside the names of the `others` of its
/// project: a long one is cut in its middle, or, where another would read the
/// same, behind what sets the two apart: "customer-not…rvice" and
/// "customer-pay…rvice".
pub fn short<'a>(name: &str, others: impl IntoIterator<Item = &'a str>) -> String {
    let signs: Vec<&str> = vt::graphemes(name).collect();
    if signs.len() <= NAME {
        return name.to_owned();
    }
    let others: Vec<Vec<&str>> = others.into_iter().filter(|other| *other != name).map(|other| vt::graphemes(other).collect()).collect();
    let mut head = MIDDLE;
    loop {
        let tail = (NAME - 1).saturating_sub(head).max(APART);
        let cut = |signs: &[&str]| match signs.len() > head + 1 + tail {
            true => format!("{}…{}", signs[..head].concat(), signs[signs.len() - tail..].concat()),
            false => signs.concat(),
        };
        let shown = cut(&signs);
        let same = |other: &&Vec<&str>| cut(other) == shown;
        match others.iter().filter(same).map(|other| other.iter().zip(&signs).take_while(|(theirs, own)| theirs == own).count()).max() {
            Some(alike) => head = alike + APART,
            None => return shown,
        }
    }
}

/// A name that is cut already in `room` points. What stands before a cut that
/// is behind the middle sets it apart from another: that stays the longest.
fn within(name: &str, room: f64) -> Cow<'_, str> {
    let told = apart(name).filter(|told| wide(Style::Heading, name) > room && wide(Style::Heading, told) <= room);
    let Some(told) = told else { return cut(Style::Heading, name, room) };
    let tail = &name[told.len()..];
    let shorter = tail.char_indices().skip(1).map(|(at, _)| format!("{told}{}", &tail[at..])).find(|shorter| wide(Style::Heading, shorter) <= room);
    Cow::Owned(shorter.unwrap_or_else(|| told.to_owned()))
}

/// What stands before such a cut, with its sign.
fn apart(name: &str) -> Option<&str> {
    let at = name.find('…').filter(|&at| vt::graphemes(&name[..at]).count() > MIDDLE)?;
    Some(&name[..at + '…'.len_utf8()])
}

/// A step or a question with the repository it is for: "Commit 3 Files in
/// web", "Open Pull Request in web…", "Discard all changes in web?".
pub fn in_name(words: &str, name: &str) -> String {
    match words.strip_suffix(['…', '?']) {
        Some(before) => format!("{before} in {name}{}", &words[before.len()..]),
        None => format!("{words} in {name}"),
    }
}

/// What the button says for a step, in `room` points. The name stays in it
/// before anything else, as its `name` is cut already: where both have no
/// room, the step is said in fewer words, and then the name is cut more.
pub fn step(label: &str, step: Option<Step>, name: &str, room: f64) -> String {
    let named = |label: &str, name: &str| match step {
        // It takes the folders of all of them with it.
        Some(Step::Delete) => label.to_owned(),
        Some(Step::Publish) => format!("Publish {name} to GitHub…"),
        _ => in_name(label, name),
    };
    let fits = |words: &str| wide(Style::Heading, words) <= room;
    let fewer = match step {
        Some(Step::Replace) => "Replace Remote Branch…",
        Some(Step::Open) => "Open Request…",
        Some(Step::Continue) => "Continue",
        Some(Step::Commit) if !label.contains("New Branch") => "Commit",
        _ => label,
    };
    // As much of the name as says which one it is.
    let least = apart(name).map_or_else(|| wide(Style::Heading, name).min(64.), |told| wide(Style::Heading, told));
    for label in [label, fewer] {
        let whole = named(label, name);
        let left = room - wide(Style::Heading, &named(label, ""));
        if fits(&whole) || step == Some(Step::Delete) {
            return whole;
        }
        if left >= least {
            return named(label, &within(name, left));
        }
    }
    let left = room - wide(Style::Heading, &named(fewer, ""));
    named(fewer, &within(name, left.max(24.)))
}

/// The tick of a file that the next press on the button does not take.
pub(super) fn tick(d: &mut Draft<'_>, square: Rect, tick: Tick, state: looks::State) {
    looks::check(&mut d.p, square, false, state, d.theme);
    let ink = d.theme.chrome.secondary;
    match tick {
        Tick::On => d.p.sized(square, Icon::Check, 11., ink),
        Tick::Part => {
            let (width, height) = (d.px(8.), d.px(1.5).max(1));
            d.p.fill(Rect { x: square.x + (square.width - width) / 2, y: square.y + (square.height - height) / 2, width, height }, 1., tint(ink, 255));
        }
        Tick::Off => {}
    }
}

/// In the place of the message, where there is none to write.
pub(super) fn calm(d: &mut Draft<'_>, area: Rect) {
    let Some(words) = d.among.as_ref().map(|among| among.calm.clone()).filter(|_| area.height >= d.px(CALM)) else { return };
    if let Some(among) = &mut d.among {
        among.told = true;
    }
    // Where it is low, its words alone.
    if area.height >= d.px(66.) {
        middle(d, area, Icon::Check, &words, false, None);
    } else {
        d.p.text(area, &words, Style::Quiet, Align::Center, d.theme.chrome.secondary);
        d.say(format_args!("ship empty"), area, &words);
    }
}

/// What was done in others, and what was not, once: it stands before what is
/// said of the chosen one.
pub(super) fn said(d: &mut Draft<'_>, area: Rect, y: i32) -> i32 {
    let Some(said) = d.among.as_mut().and_then(|among| among.said.take()) else { return y };
    let end = d.sentence(area, y, &said, d.theme.chrome.secondary);
    d.say(format_args!("ship said"), Rect { y, height: end - y, ..area }, &said);
    end
}

/// Something in the list, by its place among the project's repositories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// The name of one.
    Head(usize),
    /// Its files, each a row.
    File(usize),
    /// Those without changes that stand in one row.
    Quiet,
    /// The chosen one's commits: their heading, each of them, and the row
    /// that brings more.
    Commits,
    Commit,
    More,
}

#[derive(Clone, Copy, Debug)]
struct Run {
    what: What,
    top: i32,
    each: i32,
    count: usize,
}

/// What stands in the list, from its top: runs of rows of one height.
#[derive(Debug, Default)]
pub struct Rows {
    runs: Vec<Run>,
    full: i32,
}

impl Rows {
    fn add(&mut self, what: What, each: i32, count: usize) {
        if count > 0 {
            self.runs.push(Run { what, top: self.full, each, count });
            self.full += each * count as i32;
        }
    }

    /// The row at this height, or the last one over it: what it is, which of
    /// its kind, and where it begins.
    pub fn at(&self, y: f64) -> Option<(What, usize, i32)> {
        let run = self.runs.iter().rev().find(|run| f64::from(run.top) <= y).or(self.runs.first())?;
        let nth = (((y - f64::from(run.top)) / f64::from(run.each)).max(0.) as usize).min(run.count - 1);
        Some((run.what, nth, run.top + run.each * nth as i32))
    }

    /// Where a row begins, and how high it is.
    fn place(&self, what: What, nth: usize) -> Option<(i32, i32)> {
        let run = self.runs.iter().find(|run| run.what == what && nth < run.count)?;
        Some((run.top + run.each * nth as i32, run.each))
    }
}

/// What came of drawing it, for the scene.
#[derive(Default)]
pub(super) struct Under {
    pub caret: Option<Rect>,
    pub list: Rect,
    pub most: f64,
    pub scroll: f64,
    pub rows: Option<Rows>,
}

/// What a repository's heading shows beside what is told of it.
struct Head<'a> {
    at: usize,
    one: &'a One,
    brief: Option<&'a Brief>,
    chosen: bool,
    open: bool,
    /// What the button of its files at the right says, where they were read.
    stage: Option<(&'static str, Action)>,
    /// The branch on the panel's top line.
    beside: &'a str,
    /// What it is doing while another is chosen.
    doing: Option<&'static str>,
    /// Over the list stands that nothing changed in any of them.
    told: bool,
}

impl Shipping {
    /// The panel of a row with several repositories; `work` is the chosen
    /// one's.
    pub(super) fn scene_of(&self, d: &mut Draft<'_>, look: &Look, several: &Several, work: &Work) -> Under {
        let area = look.area;
        if !several.shown {
            let late = || several.late(Instant::now()).then(|| "Reading changes…".to_owned());
            let icon = if d.away.is_some() { Icon::Monitor } else { Icon::Branch };
            let words = d.away.clone().or_else(late).unwrap_or_default();
            middle(d, area, icon, &words, false, None);
            return Under::default();
        }
        let briefs = self.briefs(several);
        let Some(chosen) = several.place(&work.id) else { return Under::default() };
        let quiet = !briefs.iter().flatten().any(Brief::changed);
        let room = self.room(d, area, several, &briefs);
        // That nothing changed stands over the button where that leaves it the
        // room, and then not under it.
        let told = self.measured(d, area, several, &briefs, chosen, true);
        let natural = if room - told >= d.px(CALM) { told } else { self.measured(d, area, several, &briefs, chosen, false) };
        let spare = (room - natural).max(0);
        d.among = Some(self.among(several, chosen, spare, quiet));
        let (y, caret) = self.over(d, area, several, &briefs, chosen, look.step);
        let told = quiet && d.among.as_ref().is_some_and(|among| among.told);
        d.among = Some(Among { told, ..self.among(several, chosen, 0, quiet) });
        // Where Git waits there is no message to take the room.
        let y = if caret.is_none() { y.max(area.y + room.min(natural + spare)) } else { y };
        let list = Rect { y, height: (area.y + area.height - y).max(0), ..area };
        let (rows, order) = self.rows(several, &briefs, work, d.p.scale);
        let most = f64::from(rows.full - list.height).max(0.);
        let scroll = several.stand.scroll(|key| self.place_in(several, &rows, key), f64::from(list.y - area.y), f64::from(list.height), most);
        let top = list.y - scroll.round() as i32;
        d.p.marks.push(Mark::Clip(Some(list)));
        d.clip = Some(list);
        let beside = briefs[chosen].as_ref().map(|brief| brief.branch.clone()).unwrap_or_default();
        for run in &rows.runs {
            // Only what is in sight is laid out.
            let from = ((list.y - top - run.top) / run.each).max(0) as usize;
            for nth in from..run.count {
                let rect = Rect { y: top + run.top + run.each * nth as i32, height: run.each, ..area };
                if rect.y >= list.y + list.height {
                    break;
                }
                if rect.y + rect.height > list.y {
                    self.row_at(d, look, several, &briefs, (run.what, nth), rect, &beside, &order, work);
                }
            }
        }
        d.p.marks.push(Mark::Clip(None));
        d.clip = None;
        slid(d, list, rows.full, most, scroll);
        d.among = None;
        Under { caret, list, most, scroll, rows: Some(rows) }
    }

    /// The part over the list says this of the one at `at`.
    fn among(&self, several: &Several, at: usize, spare: i32, quiet: bool) -> Among {
        let of = &several.ones[at].of;
        let (name, short) = (visible(&of.name), of.short.clone());
        let calm = if quiet { "No changes since the last commit.".to_owned() } else { format!("No changes in {name}.") };
        let busy = several.at_it().map(|(push, _)| if push { Doing::Push.says() } else { Doing::Commit.says() });
        Among { name, short, spare, calm, told: false, busy, said: several.said.clone() }
    }

    /// Draws what stands over the list, with the one at `at` as the chosen
    /// one: where it ends, and the caret.
    fn over(&self, d: &mut Draft<'_>, area: Rect, several: &Several, briefs: &[Option<Brief>], at: usize, step: u8) -> (i32, Option<Rect>) {
        let one = &several.ones[at];
        // What was read before its folder went is of no use any more.
        let read = self.work_of(&one.of.id).filter(|_| one.there()).and_then(|work| Some((work, work.state.as_ref().filter(|state| state.git)?)));
        let (y, caret) = match read {
            Some((work, state)) => self.top(d, area, work, state, step),
            None => {
                let y = self.unread(d, area, several, briefs, at);
                (if d.away.is_none() { said(d, area, y) } else { y }, None)
            }
        };
        (self.others(d, area, y, several, at), caret)
    }

    /// The chosen one before it was read, or where it cannot be: its branch,
    /// and why there is no more to see.
    fn unread(&self, d: &mut Draft<'_>, area: Rect, several: &Several, briefs: &[Option<Brief>], at: usize) -> i32 {
        let one = &several.ones[at];
        let state = State { branch: briefs[at].as_ref().map_or_else(|| one.of.branch.clone(), |brief| brief.branch.clone()), ..State::blank(true) };
        let first = Rect { y: area.y + d.px(2.), height: d.px(36.), ..area };
        let work = self.work_of(&one.of.id);
        let why = briefs[at].as_ref().filter(|_| !one.there()).map(|brief| brief.problem.clone()).filter(|why| !why.is_empty()).or_else(|| one.of.missing.then(|| GONE.to_owned()));
        let gone = why.is_some();
        // Nothing is checked out in a folder that is gone.
        let y = if gone && state.branch.is_empty() { first.y + first.height } else { branch(d, first, &state) };
        let spare = d.among.as_ref().map_or(0, |among| among.spare);
        let place = Rect { y, height: d.px(6. + FIELD + 40.) + spare, ..area };
        let why = why.or_else(|| work.and_then(|work| work.unread.clone()));
        let late = || work.is_none_or(|work| work.late(Instant::now())).then(|| "Reading changes…".to_owned());
        let failed = d.away.is_none() && why.is_some();
        let words = d.away.clone().or_else(|| why.map(|why| d.reason(&why))).or_else(late).unwrap_or_default();
        let icon = if d.away.is_some() { Icon::Monitor } else if failed { Icon::Problem } else { Icon::Branch };
        middle(d, place, icon, &words, failed, (gone && one.own() && d.away.is_none()).then_some(("Settings…", Action::Settings)));
        place.y + place.height
    }

    /// What went wrong in the others and what was thrown away there: it
    /// stands here whichever is chosen, with the name it is of.
    fn others(&self, d: &mut Draft<'_>, area: Rect, mut y: i32, several: &Several, chosen: usize) -> i32 {
        for (at, one) in several.ones.iter().enumerate().filter(|(at, _)| *at != chosen) {
            let Some(work) = self.work_of(&one.of.id).filter(|_| d.away.is_none()) else { continue };
            let name = visible(&one.of.name);
            d.of = Some(at as u8);
            if let Some((reason, refused)) = work.fault() {
                let (top, words) = (y, format!("{name}: {reason}"));
                y = d.sentence(area, y, &words, d.theme.status_label("error"));
                d.say(format_args!("ship-reason {at}"), Rect { y: top, height: y - top, ..area }, &words);
                if refused {
                    let by = d.writer.map(|writer| writer.by.clone());
                    y = fixes(d, area, y, by.as_deref()) + d.px(4.);
                }
            }
            if let Some(undo) = &work.undo {
                y = undone(d, area, y, undo, Some(&name));
            }
            d.of = None;
        }
        y
    }

    /// How high the part over the list is with the one at `at` chosen, and
    /// no more room than it needs: where it says over the button that nothing
    /// changed (`told`), or under it.
    fn measured(&self, d: &Draft<'_>, area: Rect, several: &Several, briefs: &[Option<Brief>], at: usize, told: bool) -> i32 {
        let (mut marks, mut hits, mut words) = (Vec::new(), Vec::new(), String::new());
        let mut aside = Draft {
            p: Paint { marks: &mut marks, scale: d.p.scale },
            theme: d.theme,
            away: d.away.clone(),
            hits: &mut hits,
            words: &mut words,
            hover: None,
            held: None,
            clip: None,
            writer: d.writer,
            agent: d.agent,
            of: None,
            pale: false,
            front: false,
            among: Some(Among { told, ..self.among(several, at, 0, false) }),
            longest: None,
        };
        self.over(&mut aside, area, several, briefs, at, 0).0 - area.y
    }

    /// How high the part over the list is, whichever of them is chosen: as
    /// high as the one needs that needs most, but no more than half the
    /// panel. Measured anew as another is chosen or read.
    fn room(&self, d: &Draft<'_>, area: Rect, several: &Several, briefs: &[Option<Brief>]) -> i32 {
        let looks = several.ones.iter().filter_map(|one| self.work_of(&one.of.id)).map(|work| work.looks).sum::<u64>();
        let key = (several.chosen.clone(), [area.width, area.height, (d.p.scale * 100.) as i32], looks);
        if let Some((known, high)) = &*several.room.borrow()
            && *known == key
        {
            return *high;
        }
        let read = |at: &usize| self.work_of(&several.ones[*at].of.id).filter(|work| several.ones[*at].there() && work.state.as_ref().is_some_and(|state| state.git));
        let all = (0..several.ones.len()).filter(|at| read(at).is_some());
        // On the default branch the first changed file brings a line or two.
        let lines = |at: &usize| {
            let work = read(at).filter(|work| work.state.as_ref().is_some_and(|state| state.on_default_branch()));
            work.map_or(0, |work| d.px(23.) + if work.branch_first() { d.px(41.) } else if work.offers_branch() { d.px(24.) } else { 0 })
        };
        let least = d.px(TOP) + (0..several.ones.len()).map(|at| lines(&at)).max().unwrap_or(0);
        let most = all.map(|at| self.measured(d, area, several, briefs, at, false)).max().unwrap_or(0);
        let high = least.max(most).min(area.height / 2);
        several.room.replace(Some((key, high)));
        high
    }

    /// What stands in the list, and in which order.
    fn rows(&self, several: &Several, briefs: &[Option<Brief>], work: &Work, scale: f64) -> (Rows, Order) {
        let px = |points: f64| (points * scale).round() as i32;
        let (row, head) = (px(ROW), px(HEAD - 6.));
        let (mut rows, order) = (Rows::default(), several.order(briefs));
        for &at in &order.changed {
            rows.add(What::Head(at), head, 1);
            if several.opened(at) {
                // Room for those not read yet, so that they come into it.
                let state = self.read_of(&several.ones[at].of.id);
                rows.add(What::File(at), row, state.map_or_else(|| briefs[at].as_ref().map_or(0, |brief| brief.files), |state| state.files.len()));
            }
        }
        if !order.changed.is_empty() {
            rows.full += px(6.);
        }
        order.quiet.iter().for_each(|&at| rows.add(What::Head(at), row, 1));
        rows.add(What::Quiet, row, usize::from(order.folded > 0));
        let there = several.place(&work.id).is_some_and(|at| several.ones[at].there());
        let commits = if there { work.commits_shown().len() } else { 0 };
        if commits > 0 {
            rows.full += px(4.);
            rows.add(What::Commits, head, 1);
            rows.add(What::Commit, row, commits);
            rows.add(What::More, row, usize::from(work.more_left() && work.state.as_ref().is_some_and(|state| state.paused.is_none())));
        }
        rows.full += px(8.);
        (rows, order)
    }

    /// What was read of one whole. Of one whose folder was gone then, and is
    /// there again, that is nothing.
    fn read_of(&self, id: &str) -> Option<&State> {
        self.work_of(id)?.state.as_ref().filter(|state| state.git)
    }

    /// The row that shows this, by where it is now.
    fn place_in(&self, several: &Several, rows: &Rows, key: &Key) -> Option<(i32, i32)> {
        let state = |id: &str| self.work_of(id).and_then(|work| work.state.as_ref());
        match key {
            Key::Head(id) => rows.place(What::Head(several.place(id)?), 0),
            Key::File(id, path, nth) => {
                let nth = match (state(id), path) {
                    (Some(state), Some(path)) => state.files.iter().position(|row| row.path == *path)?,
                    _ => *nth,
                };
                rows.place(What::File(several.place(id)?), nth)
            }
            Key::Quiet => rows.place(What::Quiet, 0),
            Key::Commits => rows.place(What::Commits, 0),
            Key::Commit(key) => rows.place(What::Commit, self.work()?.commits_shown().iter().position(|commit| commit.key == *key)?),
            Key::ShowMore => rows.place(What::More, 0),
        }
    }

    /// What a row shows, to find it again.
    pub(in crate::app::shipping) fn key_of(&self, several: &Several, (what, nth): (What, usize)) -> Option<Key> {
        let id = |at: usize| several.ones.get(at).map(|one| one.of.id.clone());
        Some(match what {
            What::Head(at) => Key::Head(id(at)?),
            What::File(at) => {
                let id = id(at)?;
                let path = self.work_of(&id).and_then(|work| Some(work.state.as_ref()?.files.get(nth)?.path.clone()));
                Key::File(id, path, nth)
            }
            What::Quiet => Key::Quiet,
            What::Commits => Key::Commits,
            What::Commit => Key::Commit(self.work()?.commits_shown().get(nth)?.key),
            What::More => Key::ShowMore,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn row_at(&self, d: &mut Draft<'_>, look: &Look, several: &Several, briefs: &[Option<Brief>], (what, nth): (What, usize), rect: Rect, beside: &str, order: &Order, work: &Work) {
        match what {
            What::Head(at) => {
                let one = &several.ones[at];
                let chosen = one.of.id == several.chosen;
                let its = self.work_of(&one.of.id);
                let state = self.read_of(&one.of.id).filter(|state| state.paused.is_none() && !state.files.is_empty());
                let left_out = |state: &State| state.files.iter().any(|row| !row.staged || row.unstaged);
                let stage = state.filter(|_| d.away.is_none()).map(|state| if left_out(state) { ("Stage All", Action::StageAll) } else { ("Unstage All", Action::UnstageAll) });
                let at_it = several.at_it().filter(|(_, id)| *id == one.of.id).map(|(push, _)| if push { Doing::Push.says() } else { Doing::Commit.says() });
                // A commit that an agent writes the message of is on its way.
                let waits = its.filter(|its| its.commit_written).map(|_| Doing::Commit.says());
                let doing = its.and_then(Work::doing).filter(|doing| *doing != Doing::Stage).map(Doing::says).or(at_it).or(waits).filter(|_| !chosen);
                let told = d.among.as_ref().is_some_and(|among| among.told);
                heading(d, rect, &Head { at, one, brief: briefs[at].as_ref(), chosen, open: several.opened(at), stage, beside, doing, told }, look.step);
            }
            What::File(at) => {
                let one = &several.ones[at];
                let chosen = one.of.id == several.chosen;
                let Some(its) = self.work_of(&one.of.id) else { return };
                let Some(state) = self.read_of(&one.of.id) else {
                    if let Some(reason) = its.unread.as_ref().filter(|_| nth == 0) {
                        let text = Rect { x: rect.x + d.px(LEFT), width: rect.width - d.px(LEFT + SIDE), ..rect };
                        let shown = ended(Style::Note, reason, f64::from(text.width) / d.p.scale);
                        d.p.text(text, &shown, Style::Note, Align::Start, d.theme.status_label("error"));
                        d.say(format_args!("ship-unread {at}"), text, reason);
                    }
                    return;
                };
                (d.of, d.pale, d.front) = ((!chosen).then_some(at as u8), !chosen, look.of == one.of.id);
                if state.paused.is_some() {
                    file(d, rect, its, state, nth, look);
                } else {
                    listed(d, rect, state, nth, look);
                }
                (d.of, d.pale, d.front) = (None, false, true);
            }
            What::Quiet => {
                let words = format!("{} more without changes", order.folded);
                if d.over(Action::Quiet) {
                    d.p.fill(Rect { x: rect.x + d.px(4.), width: rect.width - d.px(8.), ..rect }, 6., d.theme.chrome.hover);
                }
                chevron(d, rect, false);
                d.p.text(Rect { x: rect.x + d.px(LEFT), width: d.wide(Style::Note, &words), ..rect }, &words, Style::Note, Align::Start, d.theme.chrome.secondary);
                d.say(format_args!("ship quiet"), rect, &words);
                d.hit(Action::Quiet, rect);
            }
            What::Commits => {
                let Some(state) = &work.state else { return };
                let own = state.commits.as_ref().filter(|own| !own.list.is_empty());
                let title = own.and(state.from()).map_or_else(|| "Commits".to_owned(), |base| format!("Commits since {}", visible(base)));
                let count = own.map_or_else(|| work.commits_shown().len(), |own| own.list.len() + work.paged.len());
                let buttons: &[(&str, Action)] = if own.is_some() { &[("Open Diff", Action::Own)] } else { &[] };
                // The name is the part that has to stay.
                let name = d.short().unwrap_or_default();
                let links = if own.is_some() { wide(Style::Message, "Open Diff") + 14. } else { 0. };
                let room = f64::from(rect.width) / d.p.scale - 2. * SIDE - 2. - links - 6. - wide(Style::Note, &count.to_string());
                let named = in_name(&title, &name);
                let title = if wide(Style::Note, &named) <= room { named } else { in_name("Commits", &name) };
                group_head(d, rect, &title, count, buttons);
            }
            What::Commit => {
                let remoteless = work.state.as_ref().is_some_and(|state| state.remote.is_empty() && state.remoteless);
                d.front = look.of == work.id;
                if let Some(commit) = work.commits_shown().get(nth) {
                    single(d, rect, commit, nth, look, remoteless);
                }
                d.front = true;
            }
            What::More => show_more(d, rect),
        }
    }
}

/// Whether what is under a name is open.
fn chevron(d: &mut Draft<'_>, row: Rect, open: bool) {
    let at = Rect { x: row.x + d.px(SIDE + 3.), width: d.px(14.), ..row };
    d.p.sized(at, if open { Icon::Down } else { Icon::Right }, 11., d.theme.chrome.secondary);
}

/// What a heading has room for, the first that fits: the word "files" goes
/// first, then the branch, the lines, what is to be pushed, and how many
/// files. Its name is there at all times, and so is a conflict.
struct Fit {
    name: String,
    files: String,
    branch: bool,
    lines: bool,
    waits: bool,
}

/// The heading of a repository: its name as it is written, how many files
/// changed in it, and at the right its pull request, what it waits for and
/// its lines; under the pointer in their place what can be done with all of
/// it. One without changes is a row like a file's.
fn heading(d: &mut Draft<'_>, row: Rect, head: &Head<'_>, step: u8) {
    let c = d.theme.chrome;
    let nothing = Brief::default();
    let brief = head.brief.unwrap_or(&nothing);
    let (changed, there) = (brief.changed(), head.one.there());
    let text = if changed { Rect { y: row.y + d.px(12.), height: d.px(18.), ..row } } else { row };
    let full = visible(&head.one.of.name);
    d.of = Some(head.at as u8);
    let links: Vec<(&str, Action)> = head.stage.into_iter().chain(changed.then_some(("Open Diff", Action::OpenAll))).collect();
    let of_name = || std::iter::once(Action::Choose).chain(links.iter().map(|&(_, action)| action));
    // Its links come under a pointer that moves there, never under a press:
    // that is for what was there before it.
    let pointed = there && of_name().any(|action| d.pointed(action));
    if there && of_name().any(|action| d.over(action)) {
        let lit = if changed { Rect { y: text.y - d.px(4.), height: d.px(26.), ..row } } else { row };
        d.p.fill(Rect { x: row.x + d.px(4.), width: row.width - d.px(8.), ..lit }, 6., c.hover);
    }
    if there {
        d.hit(Action::Choose, row);
    }
    if changed && brief.files > 0 {
        chevron(d, text, head.open);
    }
    let (left, right) = (row.x + d.px(LEFT), row.x + row.width - d.px(SIDE));
    let scale = d.p.scale;
    let mut room = f64::from(right - left) / scale;
    let mut end = right;
    // Its folder is gone, or is no repository: that in the place of all else.
    // Of the chosen one it stands over the list, with the way to Settings.
    let over = head.chosen && !there;
    let problem = if over { "" } else if head.one.of.missing { GONE } else { brief.problem.as_str() };
    let mut said = Vec::new();
    if !there && !over && head.one.own() {
        let width = d.wide(Style::Message, "Settings…") + d.px(10.);
        let link = Rect { x: right - width, y: text.y + (text.height - d.px(20.)) / 2, width, height: d.px(20.) };
        if d.over(Action::Settings) {
            d.p.fill(link, 5., c.hover);
        }
        d.p.text(link, "Settings…", Style::Message, Align::Center, looks::link_ink(d.theme));
        d.say(format_args!("ship-settings {}", head.at), link, "Settings…");
        d.hit(Action::Settings, link);
        end = link.x - d.px(6.);
    } else if let Some(doing) = head.doing {
        let width = d.wide(Style::Note, doing);
        d.p.text(Rect { x: right - width, width, ..text }, doing, Style::Note, Align::Start, c.secondary);
        let side = d.px(12.);
        end = right - width - d.px(6.) - side;
        d.p.sized(Rect { x: end, width: side, ..text }, Icon::Spinner(step), 12., c.secondary);
        end -= d.px(8.);
        said.push(doing.to_owned());
    } else if pointed && changed && d.away.is_none() {
        for &(label, action) in links.iter().rev() {
            let width = d.wide(Style::Message, label) + d.px(10.);
            let rect = Rect { x: end - width, y: text.y - d.px(1.), width, height: d.px(20.) };
            if d.over(action) {
                d.p.fill(rect, 5., c.hover);
            }
            d.p.text(rect, label, Style::Message, Align::Center, looks::link_ink(d.theme));
            let name = match action {
                Action::StageAll => "stage-all",
                Action::UnstageAll => "unstage-all",
                _ => "open-diff",
            };
            d.say(format_args!("ship-{name} {}", head.at), rect, label);
            d.hit(action, rect);
            end = rect.x - d.px(4.);
        }
    }
    let shows = there && end == right;
    room -= f64::from(right - end) / scale;
    // How wide each part is, with the gap before it.
    let files = match brief.files {
        1 => "1 file".to_owned(),
        count => format!("{count} files"),
    };
    let branch = visible(&brief.branch);
    let other = there && !branch.is_empty() && branch != head.beside;
    let waiting = brief.waiting().filter(|_| shows);
    let pull = brief.pull.as_ref().filter(|_| shows);
    let lines = Some(brief.lines).filter(|lines| shows && *lines != (0, 0) && brief.complete);
    let note = |words: &str| if words.is_empty() { 0. } else { wide(Style::Note, words) + 8. };
    let branch_wide = 14. + wide(Style::Note, &branch).min(60.) + 8.;
    let pull_wide = pull.map_or(0., |pull| 26. + wide(Style::Age, &format!("#{}", pull.number)) + 8.);
    let lines_wide = lines.map_or(0., |(added, removed)| {
        [('+', added), ('−', removed)].into_iter().filter(|(_, count)| *count > 0).map(|(sign, count)| wide(Style::Count, &signed(sign, count)) + 3.).sum::<f64>() + 5.
    });
    let held_up = waiting.as_ref().is_some_and(|(_, holds)| *holds != Holds::Nothing);
    let waits_wide = waiting.as_ref().map_or(0., |(words, _)| note(words));
    let need = |fit: &Fit| {
        wide(Style::Title, &fit.name) + note(&fit.files) + pull_wide
            + if fit.branch { branch_wide } else { 0. }
            + if fit.lines { lines_wide } else { 0. }
            + if fit.waits || held_up { waits_wide } else { 0. }
    };
    let (number, cut_name) = (brief.files.to_string(), head.one.of.short.clone());
    let what = if !there || !changed && !problem.is_empty() { problem.to_owned() } else if changed { if brief.files > 0 { files } else { String::new() } } else if head.brief.is_some() && !head.told { "No changes".into() } else { String::new() };
    let fewer = if changed && brief.files > 0 { number } else { String::new() };
    let fits = |name: &str, files: &str, branch: bool, lines: bool, waits: bool| Fit { name: name.to_owned(), files: files.to_owned(), branch: branch && other, lines, waits };
    let tries = [
        fits(&full, &what, true, true, true),
        fits(&cut_name, &what, true, true, true),
        fits(&cut_name, &fewer, true, true, true),
        fits(&cut_name, &fewer, false, true, true),
        fits(&cut_name, &fewer, false, false, true),
        fits(&cut_name, &fewer, false, false, false),
        fits(&cut_name, "", false, false, false),
    ];
    // What stands in its way is cut at its end before it is left out.
    let sentence = !there || !changed && !problem.is_empty();
    let fit = if sentence { fits(&cut_name, "", false, false, true) } else { tries.into_iter().find(|fit| need(fit) <= room).unwrap_or_else(|| fits(&cut_name, "", false, false, false)) };
    let ink = if head.chosen { c.label } else { c.secondary };
    // From the right: its lines, its pull request, what it waits for.
    if let Some(lines) = lines.filter(|_| fit.lines) {
        let (start, _) = d.lines(text, Style::Count, Some(lines));
        end = start - d.px(5.);
    }
    if let Some(pull) = pull {
        end = pull_marks::draw(Some(pull), Rect { x: row.x, ..text }, end, d.theme, &mut d.p);
    }
    if let Some((words, holds)) = waiting.as_ref().filter(|_| held_up || fit.waits) {
        let width = d.wide(Style::Note, words);
        let ink = match holds {
            Holds::Torn => d.theme.status_label("error"),
            Holds::Up => d.theme.status_label("blocked"),
            Holds::Nothing => c.secondary,
        };
        d.p.text(Rect { x: end - width, width, ..text }, words, Style::Note, Align::Start, ink);
        end -= width + d.px(8.);
    }
    let name = cut(Style::Title, &fit.name, f64::from((end - left).max(0)) / scale).into_owned();
    let mut x = left + d.wide(Style::Title, &name);
    d.p.text(Rect { x: left, width: x - left, ..text }, &name, Style::Title, Align::Start, ink);
    x += d.px(8.);
    let beside = if sentence { ended(Style::Note, problem, f64::from((end - x).max(0)) / scale) } else { fit.files };
    if beside.chars().count() > 1 || beside.chars().all(|sign| sign.is_ascii_digit()) && !beside.is_empty() {
        let width = d.wide(Style::Note, &beside);
        d.p.text(Rect { x, width, ..text }, &beside, Style::Note, Align::Start, c.tertiary);
        x += width + d.px(8.);
    }
    if fit.branch {
        d.p.sized(Rect { x, width: d.px(11.), ..text }, Icon::Branch, 11., c.tertiary);
        x += d.px(14.);
        let shown = cut(Style::Note, &branch, f64::from((end - x).max(0)) / scale).into_owned();
        d.p.text(Rect { x, width: d.wide(Style::Note, &shown), ..text }, &shown, Style::Note, Align::Start, c.tertiary);
    }
    let mut words = head.said(brief, problem, other.then_some(branch.as_str()));
    if !said.is_empty() {
        words += &format!(" | {}", said.join(" | "));
    }
    d.say(format_args!("ship-repository {}", head.at), row, &words);
    d.of = None;
}

impl Head<'_> {
    /// The heading read aloud: "web, chosen, 3 files, 42 added, 7 removed".
    fn said(&self, brief: &Brief, problem: &str, other: Option<&str>) -> String {
        let mut words = vec![visible(&self.one.of.name)];
        words.extend(self.chosen.then(|| "chosen".to_owned()));
        if brief.files > 0 {
            words.push(files(brief.files));
        } else if !problem.is_empty() {
            words.push(problem.trim_end_matches('.').to_owned());
        } else if self.brief.is_some() && !brief.changed() && !self.told && self.one.there() {
            words.push("No changes".into());
        }
        words.extend(other.map(|branch| format!("on {branch}")));
        // As it is drawn: what is being done, in the place of what it waits
        // for.
        words.extend(brief.waiting().filter(|_| self.doing.is_none()).map(|(words, _)| words));
        words.extend(brief.pull.as_ref().map(|pull| format!("#{} {}", pull.number, pull.words())));
        let (added, removed) = brief.lines;
        if brief.complete {
            words.extend((added > 0).then(|| format!("{added} added")));
            words.extend((removed > 0).then(|| format!("{removed} removed")));
        }
        let words = words.join(", ");
        match (brief.files > 0, self.open) {
            (false, _) => words,
            (true, true) => format!("{words} | open"),
            (true, false) => format!("{words} | folded"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_says_its_repository_and_loses_words_before_the_name() {
        let of = |label: &str, what: Option<Step>, name: &str, room: f64| step(label, what, name, room);
        assert_eq!(of("Commit 3 Files", Some(Step::Commit), "web", 400.), "Commit 3 Files in web");
        assert_eq!(of("Open Pull Request…", Some(Step::Open), "web", 400.), "Open Pull Request in web…");
        assert_eq!(of("Publish to GitHub…", Some(Step::Publish), "web", 400.), "Publish web to GitHub…");
        // It takes the folders of all of them.
        assert_eq!(of("Delete Workspace…", Some(Step::Delete), "web", 400.), "Delete Workspace…");
        let long = &short("a-name-that-goes-on-for-long", []);
        assert_eq!(of("Push Branch", Some(Step::Push), long, 400.), "Push Branch in a-name-th…for-long");
        let narrow = of("Commit 120 Files", Some(Step::Commit), long, 170.);
        assert!(narrow.starts_with("Commit in a") && narrow.contains('…') && !narrow.contains("120"), "{narrow}");
    }

    /// Two that would read the same are cut behind what sets them apart, and
    /// a button with less room takes away the end first, then its words.
    #[test]
    fn long_names_that_are_alike_are_told_apart_where_they_are_cut() {
        let all = |names: &[&str]| names.iter().map(|name| short(name, names.iter().copied())).collect::<Vec<_>>();
        let two = ["customer-notifications-service", "customer-payments-service"];
        assert_eq!(all(&two), ["customer-not…rvice", "customer-pay…rvice"]);
        // With nothing beside it, or what is told apart already, in the middle.
        assert_eq!(all(&[two[0], "server", "customer-notifications-gateway"]), ["customer-…-service", "server", "customer-…-gateway"]);
        assert_eq!(all(&[two[0], "server", two[1], "customer-payouts-service"]), ["customer-not…rvice", "server", "customer-paymen…ice", "customer-payout…ice"]);
        assert_eq!(all(&["müşteri-bildirimleri-servisi", "müşteri-bildirim-kuyruğu-servisi"]), ["müşteri-bildirimler…isi", "müşteri-bildirim-ku…isi"]);
        assert_eq!(all(&["the-front-end-of-the-shop-one-service", "the-front-end-of-the-shop-two-service"]), ["the-front-end-of-the-shop-one…ice", "the-front-end-of-the-shop-two…ice"]);
        // One is the beginning of the other.
        assert_eq!(all(&["customer-service-of-service", "customer-service"]), ["customer-…-service", "customer-service"]);

        let names = all(&two);
        let on = |label: &str, room: f64| names.iter().map(|name| step(label, Some(Step::Commit), name, room)).collect::<Vec<_>>();
        assert_eq!(on("Commit 1 File", 400.)[0], "Commit 1 File in customer-not…rvice");
        for room in (200..400).map(f64::from) {
            let both = on("Commit 1200 Files", room);
            assert!(both[0].contains("customer-not…") && both[1].contains("customer-pay…"), "{room}: {both:?}");
            assert!(both.iter().all(|words| wide(Style::Heading, words) <= room), "{room}: {both:?}");
        }
    }
}
