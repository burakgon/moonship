//! What comes back after a restart: how the Terminals there are are kept for
//! it, and how those of before are brought back (ADR-0093).
//!
//! A Terminal of before is at no moment nowhere. It waits where its Keeper left
//! it (`restore::waits`) until the file of this one says on the disk that it is
//! back. And which are opened for which is told to the Keeper before the first
//! of them is: whichever process ends in between, the next one knows what is
//! there already, and begins with what is not. So asking again is always right.
//!
//! What cannot come back now says why, in its place if it can, and waits. None
//! starts as another than it was: not through another profile, not in another
//! folder, and not as a bare shell where a conversation stood.

use super::*;
use crate::asleep;
use crate::notifications::{Kind, New};
use restore::waits::{self, Kept as Beside, Session, Waits};
use restore::{Found, Owner, Took};

/// One Terminal of before: whose it was, and its number there.
type Was = (Owner, u32);

/// How often one is brought back with which this Core ends: then it waits, and
/// keeps nobody from the others.
const TRIES: u32 = 2;

/// How long an agent that came back goes on before its end is its person's:
/// one that ends sooner did not find what it needs, as a folder that is away or
/// its sign-in, and is not done for that.
const SOON: Duration = Duration::from_secs(120);

/// How long what comes back may be kept nowhere before a person is told: a disk
/// that is full for a moment is none of theirs.
const TELLS: Duration = Duration::from_secs(5);

/// How long those that came back wait for the last of them to be open, and for
/// what was put away to be written, where that cannot be while it does not
/// read: a tab is worth more as it is now than what was put away of it.
const AT_MOST: Duration = Duration::from_secs(10);

/// By what these entries of the list are found again.
const WAITING: &str = "tabs waiting";
const LOST: &str = "tabs lost";
const UNKEPT: &str = "tabs not kept";

/// What comes back after a restart cannot be written.
pub(super) struct Unkept {
    why: String,
    since: Instant,
    told: bool,
}

/// What is known of the sessions before beyond the layout.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Back {
    /// Which of their Terminals are this Keeper's by now.
    took: Took,
    /// The file does not say so yet, or not which were tried in vain, as on a
    /// full disk.
    unsaid: bool,
    /// Those that are on their way, each with its number here: until they are
    /// open, and all that was theirs is written under that, they wait where they
    /// were.
    plan: restore::Each,
    /// Why those wait that did not come back as the others did.
    waiting: Vec<String>,
    /// Those of them that no Terminal could be opened for: not told yet.
    unopened: bool,
    /// How often one was tried to be brought back and was not.
    tried: restore::Each,
    /// Since when some are on their way.
    since: Option<Instant>,
    /// What waited as this Core began: nothing else comes back here.
    waited: Option<waits::Waited>,
    /// The layout with which Cores ended one after the other, as it was handed
    /// to this one, which begins without. Until this one has come up, the next
    /// gets that, and the file stays as it is: it may not have been for that.
    pub(super) left_out: Option<Vec<u8>>,
}

/// How a program that came back is resumed, until it told so itself.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Returned {
    resume: Resume,
    since: Instant,
    /// Since when it does not run any more.
    left: Option<Instant>,
    /// It ended soon after it came back, and nobody typed there since.
    ended: bool,
}

/// The tag of what stands behind a layout for the next Core. A layout says how
/// long it is. Only what is not in a file yet is there, as a Core of before 0.62
/// reads no layout with anything behind it, but for [`TAKEN`]: its tabs would
/// have neither names nor Splits.
const BEHIND: u8 = 1;

/// What a Core of before put there, where it had brought back all that waited
/// and the disk was full.
const TAKEN: &[u8] = b"taken";

impl Back {
    fn behind(&self) -> Vec<u8> {
        if !self.unsaid && self.plan.is_empty() {
            return Vec::new();
        }
        let mut w = wire::Writer::default();
        w.tag(BEHIND);
        restore::write_took(&mut w, &self.took);
        restore::write_each(&mut w, &self.plan);
        restore::write_each(&mut w, &self.tried);
        w.finish()
    }

    fn read(bytes: &[u8]) -> Option<Back> {
        let mut r = wire::Reader(bytes.get(4..)?);
        if r.u8()? != BEHIND {
            return None;
        }
        let took = restore::read_took(&mut r)?;
        Some(Back { took, unsaid: true, plan: restore::read_each(&mut r)?, tried: restore::read_each(&mut r)?, ..Back::default() })
    }

    fn takes(&mut self, was: impl IntoIterator<Item = Was>) {
        for (owner, old) in was {
            self.unsaid |= self.took.entry(owner).or_default().insert(old);
        }
    }
}

/// A layout's own bytes, and what stands behind them.
fn apart(bytes: &[u8]) -> (&[u8], &[u8]) {
    let own = bytes.first_chunk::<4>().map_or(0, |len| (u32::from_le_bytes(*len) as usize).saturating_add(4));
    bytes.split_at(own.min(bytes.len()))
}

/// By what every Terminal that is brought back is opened.
struct With<'a> {
    argv: &'a [String],
    cwd: &'a str,
    env: &'a [String],
    /// The name of the shell that lasts, not of the sh that waits for an agent
    /// and then becomes it.
    lasting: Option<String>,
    profiles: crate::profiles::Profiles,
    asleep: Vec<sleeper::Sleeper>,
    /// The record of one of those cannot be read now.
    unread: bool,
}

impl With<'_> {
    /// The folder in which `agent` has its own where it comes back through
    /// `profile`. None where nobody can tell.
    fn keeps(&self, agent: Agent, profile: &str) -> Option<PathBuf> {
        let own = match self.profiles.known(profile) {
            Some(profile) => profile.whole().ok().map(|()| profile.variables())?,
            None if profile.is_empty() => Vec::new(),
            None => return None,
        };
        let home = std::env::var("HOME").ok().map(|home| ("HOME".to_owned(), home));
        let given = self.env.iter().filter_map(|pair| pair.split_once('=')).map(|(name, value)| (name.to_owned(), value.to_owned()));
        crate::profiles::kept_by(agent, &home.into_iter().chain(given).chain(own).collect::<Vec<_>>())
    }

    /// The record of the agent that slept in `old` of `owner`. One that was
    /// already laid down by a Keeper that is gone again is that one's, and is
    /// known by its conversation.
    fn takes_asleep(&mut self, (owner, old): Was, talk: Option<&Talk>) -> Option<sleeper::Sleeper> {
        let its = |sleeper: &sleeper::Sleeper| (sleeper.owner, sleeper.terminal) == (owner, old);
        let same = |sleeper: &sleeper::Sleeper| talk.is_some_and(|talk| talk.slept && talk.command == sleeper.command) && !waits::lives(sleeper.owner);
        let at = self.asleep.iter().position(its).or_else(|| self.asleep.iter().position(same))?;
        Some(self.asleep.swap_remove(at))
    }
}

/// The conversation that stood in a Terminal of before.
struct Talk {
    resume: Resume,
    /// A command Moonship trusts.
    command: Vec<String>,
    /// Where it goes on, or the folder it had that is not there now.
    place: Result<String, String>,
    /// Its agent slept.
    slept: bool,
}

impl Talk {
    /// That of Terminal `old`: what its programs told is a command Moonship
    /// trusts and was heard by this user. The nearest to the Terminal's own goes
    /// on of those whose folder is there; `stands` is that of the Terminal, where
    /// that is there.
    fn of(saved: &Layout, old: u32, own: Option<&str>, stands: Option<&str>, cwd: &str) -> Option<Talk> {
        let slept = saved.resumes_by(old).any(|(pid, told)| pid == 0 && told.started == 0);
        let there = |folder: &str| Path::new(folder).is_dir();
        let mut all: Vec<(&Resume, Vec<String>)> = saved.resumes(old).filter(|told| told.uid == sys::uid()).filter_map(|told| Some((told, resume::trusted(&told.argv)?))).collect();
        all.sort_by_key(|(told, _)| (told.depth, std::cmp::Reverse(told.time)));
        let place = |told: &Resume| match (told.cwd.as_str(), told.folder.as_str()) {
            ("", found) if !found.is_empty() && there(found) => Ok(found.to_owned()),
            ("", found) => match [stands, Some(found), saved.folder(old), own].into_iter().flatten().find(|folder| !folder.is_empty()) {
                Some(folder) if there(folder) => Ok(folder.to_owned()),
                Some(away) => Err(away.to_owned()),
                None => Ok(cwd.to_owned()),
            },
            (named, _) if there(named) => Ok(named.to_owned()),
            (named, _) => Err(named.to_owned()),
        };
        let at = all.iter().position(|(told, _)| place(told).is_ok()).unwrap_or(0);
        let (told, command) = all.into_iter().nth(at)?;
        Some(Talk { place: place(told), resume: told.clone(), command, slept })
    }

    /// A chat shows what was said there, and starts nothing by itself.
    fn is_chat(&self) -> bool {
        self.command.first().is_some_and(|word| word == "moonship")
    }
}

/// A conversation as a Terminal has it.
#[derive(Debug, Clone)]
struct Talks {
    /// Its agent, none of a chat, and the name it has there.
    agent: Option<Agent>,
    id: String,
    /// The profile it goes through, and the folder in which the agent keeps it,
    /// where anybody can tell that.
    profile: String,
    home: Option<PathBuf>,
}

impl Talks {
    /// The one that `command` opens, which Moonship trusts.
    fn of(command: &[String], profile: &str, home: impl Fn(Agent) -> Option<PathBuf>) -> Option<Talks> {
        let (agent, id) = match (crate::chat::opened_by(command), command) {
            (Some(chat), _) => (None, chat),
            (None, [agent, _, id, ..]) => (Some(Agent::offered(agent)?), id.as_str()),
            _ => return None,
        };
        Some(Talks { agent, id: id.to_owned(), profile: profile.to_owned(), home: agent.and_then(home) })
    }

    /// Whether both have one name.
    fn is_called(&self, other: &Talks) -> bool {
        (self.agent, &self.id) == (other.agent, &other.id)
    }

    /// Whether both are one. Each account has its own by the same name, and one may
    /// be a copy that a person made of the other: they are told apart by where they
    /// are kept, and where that says nothing by what the profiles are called. A chat
    /// is Moonship's own, whoever's agent speaks in it.
    fn is(&self, other: &Talks) -> bool {
        let slug = |talks: &Talks| talks.profile.split_once('@').map(|(_, slug)| slug.to_owned());
        let kept = || crate::conversations::one_of_one_name(self.agent?.chat_name(), &self.id, self.home.as_deref()?, other.home.as_deref()?);
        self.is_called(other) && (self.agent.is_none() || kept().unwrap_or_else(|| slug(self) == slug(other)))
    }
}

/// That of Terminal `id` of `saved`, where it has one and no other beside it.
/// `keeps` tells in which folder an agent has its own that goes through a profile.
fn talks(saved: &Layout, id: u32, keeps: impl Fn(Agent, &str) -> Option<PathBuf>) -> Option<Talks> {
    let profile = saved.profile(id);
    let told = saved.resumes(id).filter(|told| told.uid == sys::uid()).filter_map(|told| resume::trusted(&told.argv));
    let mut all = told.filter_map(|command| Talks::of(&command, profile, |agent| keeps(agent, profile)));
    let one = all.next()?;
    all.all(|other| other.is_called(&one)).then_some(one)
}

/// Those of `sessions` that are not to come back, as their conversation is `open`
/// here or comes back with another session: two agents in one would write into
/// each other's words (ADR-0093). The latest session has it. Where its file is
/// damaged, and need not say then whom it took it from, the one before has it.
fn twice<'a>(sessions: impl DoubleEndedIterator<Item = &'a restore::Saved> + Clone, mut open: Vec<Talks>, keeps: impl Fn(Agent, &str) -> Option<PathBuf>) -> BTreeSet<Was> {
    let mut twice = BTreeSet::new();
    let mut earlier = sessions;
    while let Some(saved) = earlier.next_back() {
        let was = |own: &Talks| {
            // Nor need it say whose it is.
            let same = |there: Talks| there.is(own) || own.profile.is_empty() && there.is_called(own);
            earlier.clone().any(|one| one.layout.terminals().into_iter().any(|id| talks(&one.layout, id, &keeps).is_some_and(same)))
        };
        let (again, own): (Vec<_>, Vec<_>) = saved.layout.terminals().into_iter().filter_map(|id| Some((id, talks(&saved.layout, id, &keeps)?)))
            .partition(|(_, talks)| open.iter().any(|open| open.is(talks)) || !saved.whole && was(talks));
        twice.extend(again.into_iter().map(|(id, _)| (saved.owner, id)));
        open.extend(own.into_iter().map(|(_, talks)| talks));
    }
    twice
}

/// What became of one that was to come back.
enum Came {
    As(u32),
    /// There is nothing for it to come back to, and nothing it had.
    Over,
    /// It waits on: why.
    Waits(String),
}

impl Core {
    /// Takes the layout a previous Core kept, as it holds now: Terminals
    /// it does not know become Tabs, those gone leave it. Of one it cannot
    /// read, or with which Cores ended one after the other, it takes what the
    /// file has of the same Terminals. Then looks at what runs in front of each
    /// shell, as a program may have left while no Core ran, and judges every
    /// Status, as the rebuilt screens report it: what was judged before
    /// marks nothing again.
    pub(super) fn take_layout(&mut self, bytes: &[u8]) {
        let (layout, behind) = apart(bytes);
        let own = match self.restore_path.as_deref().map(restore::look) {
            Some(Found::Saved(saved)) if saved.owner == self.owner => Some(*saved),
            _ => None,
        };
        let falls = falls();
        let handed = Layout::decode(layout).filter(|_| falls < FALLS);
        let kept = || own.as_ref().map(|own| own.layout.clone()).filter(|_| falls < FALLS + 1);
        self.layout = handed.or_else(kept).unwrap_or_default();
        // Where the file itself has less than that, or is gone, it is written
        // once more: no file says what these bytes do.
        let held = |own: &restore::Saved| {
            let bytes = restore::encode(own.owner, &own.layout, &own.temps, &own.took, &own.tried);
            let there = self.restore_path.as_deref().and_then(|path| std::fs::read(path).ok());
            if there.is_some_and(|there| there == bytes) { bytes } else { vec![0] }
        };
        self.kept = own.as_ref().map(held).unwrap_or_default();
        self.back = Back::read(behind).unwrap_or_default();
        // Where none was handed, these say so, for what stands behind them.
        self.back.left_out = (falls >= FALLS).then(|| if layout.is_empty() { vec![0; 4] } else { layout.to_vec() });
        self.lie_again();
        // Those of updates are no one's to see, and stay so.
        let ids: Vec<u32> = self.terminals.keys().copied().filter(|&id| !self.aside(id)).collect();
        self.layout.reconcile(&ids);
        if let Some(own) = own {
            for (owner, ids) in own.took {
                self.back.took.entry(owner).or_default().extend(ids);
            }
            // The Keeper knows of one more where the last one ended at it.
            for (was, n) in own.tried {
                let tried = self.back.tried.entry(was).or_default();
                *tried = n.max(*tried);
            }
            // What came back and told nothing yet comes back once more.
            for id in own.layout.terminals().into_iter().filter(|id| ids.contains(id)) {
                let told = own.layout.resumes_by(id).find(|(pid, told)| *pid == 0 && told.started != 0).map(|(_, told)| told.clone());
                self.returns(id, told);
            }
        }
        self.goes_on_bringing_back(behind == TAKEN);
        projects::keep_names(&mut self.projects, &mut self.layout);
        // Upgrading from before Projects, the first known folder is the
        // best available launch location. Parents always precede Helpers.
        for &id in &ids {
            if let Some(row) = self.layout.workspaces.get(&id).and_then(|w| self.row_now(w)).or_else(|| self.row_it_works_in(id)) {
                self.layout.workspaces.insert(id, row);
            } else if let Some(folder) = self.layout.folder(id).map(String::from) {
                self.remember_workspace(id, self.layout.opener(id), &folder);
            }
        }
        // What closed its last Terminal while no Core ran leaves, if it was
        // without a project.
        self.leave_empty();
        self.look_at_all(&ids);
        self.keep_layout();
    }

    /// Those that slept here while no record said so yet lie down again where
    /// they lay, as the layout has them: no Keeper holds anything of them.
    fn lie_again(&mut self) {
        let terminals = &self.terminals;
        let lay: Vec<(Was, u32)> = self.back.plan.iter().filter(|(_, new)| !terminals.contains_key(new) && self.layout.contains(**new)).map(|(was, new)| (*was, *new)).collect();
        if lay.is_empty() {
            return;
        }
        let waits = self.see_waits();
        let mut with = With { argv: &[], cwd: "", env: &[], lasting: None, profiles: crate::profiles::read(), asleep: sleeper::all(), unread: sleeper::unread() };
        let mut asleep = Vec::new();
        for (was, new) in lay {
            let Some(Session { saved, .. }) = waits.sessions.iter().find(|session| session.saved.owner == was.0) else { continue };
            let own = self.layout.workspaces.get(&new).and_then(|workspace| self.projects.temp_folder(workspace));
            let stands = saved.layout.folder(was.1).filter(|folder| Path::new(folder).is_dir());
            let talk = Talk::of(&saved.layout, was.1, own, stands, with.cwd);
            // Where the Keeper was not told yet to open the others, all of them
            // come back together, in the order they had.
            let Ok(Some(sleeper)) = self.lies(&mut with, was, &saved.layout, talk.as_ref()) else { return };
            asleep.push((new, sleeper));
        }
        for (new, sleeper) in asleep {
            self.sleeps_on(new, sleeper);
        }
    }

    /// Goes on where the Core before ended as it brought Terminals back: those
    /// it opened are back, with all that was kept of them, and the others wait.
    /// `all` says that of before 0.62 all are.
    fn goes_on_bringing_back(&mut self, all: bool) {
        let waits = self.see_waits();
        if all && let Some(session) = waits.sessions.iter().find(|session| session.in_place()) {
            self.back.takes(session.saved.layout.terminals().into_iter().map(|old| (session.saved.owner, old)));
        }
        self.back.plan.retain(|_, new| self.terminals.contains_key(new));
        if !self.back.plan.is_empty() {
            self.took_in(&waits, &self.back.plan.clone(), &[]);
        }
        if all {
            self.see_waits();
        }
    }

    /// Those on their way are back once the Keeper has all of them open and what
    /// was theirs is written here: what is not, the next Core would have to take
    /// in again. They are so together. Were the computer to go off with some of
    /// them back alone, these would stand before the others after that. It is
    /// looked again until they are.
    fn arrive(&mut self) {
        let late = self.back.since.get_or_insert_with(Instant::now).elapsed() >= AT_MOST;
        let answered = !self.one_opens();
        if answered && !self.back.plan.is_empty() {
            // As it is after this turn, in which the row of one that was refused
            // may have left it.
            self.list.settle();
        }
        if answered || late {
            let terminals = &self.terminals;
            let (waits, came): (BTreeMap<Was, u32>, BTreeMap<Was, u32>) = if !self.list.unwritten() || self.list.shut() && late {
                std::mem::take(&mut self.back.plan).into_iter().partition(|(_, new)| terminals.get(new).is_some_and(|t| !t.rest.is_kept() || opens(t)))
            } else {
                (std::mem::take(&mut self.back.plan), BTreeMap::new())
            };
            self.back.plan = waits;
            let (arrived, unopened) = (!came.is_empty(), std::mem::take(&mut self.back.unopened));
            self.back.takes(came.into_keys());
            if arrived || unopened {
                // What is without a project lasts by its tabs from now on, and no
                // more as what waits.
                let waits = self.see_waits();
                self.leave_empty();
                if unopened {
                    let waiting = self.back.waiting.clone();
                    self.tell_waiting(&waiting, &waits, &[]);
                }
            }
        }
        if self.back.plan.is_empty() {
            self.back.since = None;
        } else {
            self.keeps_again();
        }
    }

    /// Whether the Keeper is yet to open one of those on their way.
    fn one_opens(&self) -> bool {
        self.back.plan.values().filter_map(|new| self.terminals.get(new)).any(opens)
    }

    /// The layout as the next Core takes it. It calls a row by its id alone:
    /// what that is without a project is in a file beside.
    pub(super) fn layout_held(&self) -> Vec<u8> {
        self.projects.temps_stay();
        let mut bytes = self.layout_alone();
        bytes.extend(self.back.behind());
        bytes
    }

    fn layout_alone(&self) -> Vec<u8> {
        self.back.left_out.clone().unwrap_or_else(|| self.layout.encode())
    }

    /// Hands the layout to the Keeper, which keeps it for the next Core:
    /// every change to it comes here, and so do the followers' news, but
    /// for what only the Core reads in it, which waits for the next turn.
    pub(super) fn keep_layout(&mut self) {
        self.layout_changed = true;
        self.memory_changed = false;
        self.restore_changed = true;
        if self.keeper_current {
            self.send_keeper(&ToKeeper::Layout { bytes: self.layout_held() });
        }
    }

    /// Hands the layout to the Keeper where only what the next Core has to
    /// know of it changed: no follower needs to hear of that.
    pub(super) fn keep_memory(&mut self) {
        if std::mem::take(&mut self.memory_changed) && self.keeper_current {
            self.send_keeper(&ToKeeper::Layout { bytes: self.layout_held() });
        }
    }

    /// Hands the layout to the Keeper before going on, as far as its
    /// socket takes it: a client told of a change finds it after any crash.
    pub(super) fn keep_layout_now(&mut self) {
        self.keep_layout();
        self.reach_keeper();
    }

    /// Waits until the Keeper's socket took all that it was sent.
    fn reach_keeper(&mut self) {
        if !self.keeper.outbox.is_empty() {
            let _ = self.keeper.stream.set_nonblocking(false);
            self.flush_keeper();
            let _ = self.keeper.stream.set_nonblocking(true);
        }
    }

    /// What comes back after a reboot, and which of it is without a project:
    /// of that, what an agent has a conversation in, with all its tabs. A
    /// shell alone does not come back.
    fn restorable(&self) -> (Layout, BTreeSet<String>) {
        let mut saved = self.layout.restorable();
        for (id, pid, found) in self.claudes_kept() {
            if saved.contains(id) && saved.resumes(id).all(|told| resume::trusted(&told.argv).is_none()) {
                saved.set_resume(id, pid, found);
            }
        }
        // What was brought back a moment ago comes back once more.
        for (&id, returned) in &self.returned {
            if saved.contains(id) && saved.resumes(id).next().is_none() {
                // Told apart from one that slept, which began at no time.
                let started = returned.resume.started.max(1);
                saved.set_resume(id, 0, Resume { started, ..returned.resume.clone() });
            }
        }
        // What its program took back a moment ago is not over yet.
        for (&id, (at, pid, told)) in &self.took_back {
            if at.elapsed() < GRACE && saved.contains(id) && saved.resumes(id).all(|told| resume::trusted(&told.argv).is_none()) {
                saved.set_resume(id, *pid, told.clone());
            }
        }
        // How each stood at rest: nothing of that is news once it is back.
        for (&id, &stood) in &self.stood {
            if saved.contains(id) && saved.resumes(id).next().is_some() {
                saved.stand(id, stood);
            }
        }
        let talks = |id: u32| self.terminals.get(&id).is_some_and(|t| t.rest.sleeper.is_some()) || saved.resumes(id).any(|r| r.uid == sys::uid() && resume::trusted(&r.argv).is_some());
        let temps: Vec<(u32, &String)> = saved.workspaces.iter().filter(|(_, workspace)| self.projects.is_temp(workspace)).map(|(&id, workspace)| (id, workspace)).collect();
        let kept: BTreeSet<String> = temps.iter().filter(|(id, _)| talks(*id)).map(|(_, workspace)| (*workspace).clone()).collect();
        let gone: Vec<u32> = temps.into_iter().filter(|(id, workspace)| saved.contains(*id) && !kept.contains(*workspace)).map(|(id, _)| id).collect();
        for id in gone {
            if saved.contains(id) {
                saved.remove(id);
            }
        }
        // An agent asleep sleeps on, by its record, and what nobody read of it
        // waits on; a Core of before, which reads neither, opens its
        // conversation as of any agent.
        for (id, sleeper) in self.sleepers().filter(|(id, _)| saved.contains(*id)).collect::<Vec<_>>() {
            if self.layout.unseen(id) {
                saved.waits_on(id);
            }
            saved.set_resume(id, 0, Resume { started: 0, depth: 0, uid: sys::uid(), time: 0, argv: sleeper.command.clone(), cwd: sleeper.folder.clone(), folder: String::new() });
        }
        // What was at work is told as cut off then. Not since when, which would
        // have the file written with each turn's second.
        for &id in &self.at_work {
            if saved.contains(id) && saved.resumes(id).next().is_some() {
                saved.stamp(id, Some(Phase::Works), 0);
            }
        }
        // Those on their way are where they were.
        for id in self.back.plan.values() {
            if saved.contains(*id) {
                saved.remove(*id);
            }
        }
        (saved, kept)
    }

    /// Writes what comes back after a reboot, if it changed. The serve loop
    /// does at each turn, before the turn's requests are heard. What a Keeper
    /// before left there is put where it waits first.
    pub(super) fn keep_restorable(&mut self) {
        self.restore_changed = false;
        self.at_work.retain(|id| self.terminals.contains_key(id));
        self.keep_returned();
        self.note_stands();
        self.keep_sleepers();
        self.arrive();
        let (saved, temps) = self.restorable();
        self.stood.retain(|id, _| saved.resumes(*id).next().is_some());
        self.projects.kept_are(&temps);
        if self.back.left_out.is_some() {
            return;
        }
        let Some(path) = &self.restore_path else { return };
        let bytes = restore::encode(self.owner, &saved, &self.projects.temps_of(&temps), &self.back.took, &self.back.tried);
        // Nothing of what waits is moved for a file that would say nothing. Where
        // it was already, this one says whose the place is.
        let nothing = self.kept.is_empty() && self.back.took.is_empty() && saved.terminals().is_empty() && !waits::nobodys(path);
        if bytes == self.kept || nothing {
            self.memory_changed |= !nothing && std::mem::take(&mut self.back.unsaid);
            return self.kept_again();
        }
        match waits::write(path, self.owner, path, &bytes) {
            Ok(()) => {
                self.kept = bytes;
                self.kept_again();
                // The Keeper need not tell it any more.
                self.memory_changed |= std::mem::take(&mut self.back.unsaid);
                self.flush_kept();
            }
            Err(e) => {
                let why = e.to_string();
                let unkept = self.unkept.get_or_insert_with(|| Unkept { why: String::new(), since: Instant::now(), told: false });
                if unkept.why != why {
                    eprintln!("moonship: what comes back after a restart is not kept yet: {why}");
                    unkept.why.clone_from(&why);
                }
                if !unkept.told && unkept.since.elapsed() >= TELLS {
                    unkept.told = true;
                    let folder = path.parent().unwrap_or(path).display();
                    let body = format!("Nothing can be written in {folder}: {why}. What runs goes on, but after a restart the tabs opened since would be missing. Moonship tries again by itself.");
                    self.list.notices.post(New::new(Kind::Failed, "Your tabs cannot be kept".to_owned()).body(body).key(UNKEPT), String::new(), false, seconds());
                }
                self.keeps_again();
            }
        }
    }

    /// The file says what it has to: nobody need be told otherwise any more.
    fn kept_again(&mut self) {
        if self.unkept.take().is_some_and(|unkept| unkept.told) {
            self.list.notices.take_back(UNKEPT);
        }
    }

    /// Lets go of how those that came back are resumed: they told so by
    /// themselves, were found in a conversation, or are over. One that ends is
    /// kept for a moment, should the computer go down, and one that ended soon
    /// after it came until somebody types there.
    pub(super) fn keep_returned(&mut self) {
        let (layout, terminals, claudes, mut look) = (&self.layout, &self.terminals, &self.claudes, false);
        self.returned.retain(|id, returned| {
            let found = claudes.get(id).is_some_and(|found| found.kept);
            let Some(t) = terminals.get(id).filter(|_| !found && layout.resumes(*id).next().is_none()) else { return false };
            if goes_on(t) {
                returned.left = None;
                return true;
            }
            let left = *returned.left.get_or_insert_with(Instant::now);
            returned.ended |= left.duration_since(returned.since) < SOON && t.keyed.is_none();
            let over = !returned.ended && left.elapsed() >= GRACE;
            // Who waits for the end of one that ended at once: [`Core::let_go_of_before`].
            look |= left.elapsed() < GRACE;
            !over
        });
        self.took_back.retain(|id, (at, ..)| terminals.contains_key(id) && at.elapsed() < GRACE);
        if look || !self.took_back.is_empty() {
            let _ = self.kq.after(KEEP, GRACE);
        }
    }

    /// The commands by which the agents that run or sleep in Terminal `id` go back
    /// into their conversations: as they told, were found, or were brought back.
    pub(super) fn ways_back_of(&self, id: u32) -> Vec<Vec<String>> {
        if let Some(sleeper) = self.terminals.get(&id).and_then(|t| t.rest.sleeper.as_ref()) {
            return vec![sleeper.command.clone()];
        }
        let back = self.returned.get(&id).filter(|returned| returned.left.is_none()).map(|returned| returned.resume.clone());
        let found = self.claudes_kept().filter(|(there, ..)| *there == id).map(|(.., found)| found);
        back.into_iter().chain(self.layout.resumes(id).cloned()).chain(found).filter(|told| told.uid == sys::uid()).filter_map(|told| resume::trusted(&told.argv)).collect()
    }

    /// The conversations that are open here: in each an agent runs or sleeps, or a
    /// chat goes on with it. One that ended has none open any more, though its way
    /// back is kept for a moment yet: a tab of before that were left out for it
    /// would be nowhere.
    fn open_now(&self, with: &With) -> Vec<Talks> {
        let runs = |pid: Pid, told: &Resume| told.uid == sys::uid() && sys::process(pid).is_some_and(|process| process.started == told.started);
        let found: Vec<(u32, Pid, Resume)> = self.claudes_kept().collect();
        let mut open = Vec::new();
        for (&id, t) in &self.terminals {
            let profile = self.layout.profile(id);
            if let Some(sleeper) = &t.rest.sleeper {
                open.extend(Talks::of(&sleeper.command, profile, |_| sleeper.keeps()));
                continue;
            }
            if let Some(returned) = self.returned.get(&id).filter(|_| goes_on(t)) {
                open.extend(resume::trusted(&returned.resume.argv).and_then(|command| Talks::of(&command, profile, |agent| with.keeps(agent, profile))));
            }
            let found = found.iter().filter(|(there, ..)| *there == id).map(|(_, pid, told)| (*pid, told));
            for (pid, told) in self.layout.resumes_by(id).chain(found).filter(|(pid, told)| runs(*pid, told)) {
                let Some(command) = resume::trusted(&told.argv) else { continue };
                let kept = |agent| crate::profiles::kept_by_program(agent, pid);
                open.extend(Talks::of(&command, profile, kept));
                let goes_on_with = crate::chat::opened_by(&command).and_then(crate::chat::journal::session);
                if let Some((agent, session)) = goes_on_with.and_then(|(agent, session)| Some((Agent::offered(&agent)?, session))) {
                    open.push(Talks { agent: Some(agent), id: session, profile: profile.to_owned(), home: kept(agent) });
                }
            }
        }
        open
    }

    /// Whether the agent runs that came back in Terminal `id`, or did a moment
    /// ago.
    pub(super) fn stays_back(&self, id: u32) -> bool {
        self.layout.resumes(id).next().is_some()
            || self.returned.get(&id).is_some_and(|returned| returned.left.is_none_or(|left| left.elapsed() < GRACE))
            || self.claudes_kept().any(|(found, ..)| found == id)
    }

    /// Writes once more in a while what could not be written: a full disk has
    /// room again at some time, and nothing else may change until then.
    pub(super) fn keeps_again(&self) {
        let _ = self.kq.after(KEEP, KEEP_AGAIN);
    }

    /// Has what was written of what comes back put on the disk itself, a
    /// moment later.
    pub(super) fn flush_kept(&self) {
        self.flusher.iter().for_each(restore::Flusher::changed);
    }

    /// Terminal `id` came back with what it `told` before, if anything.
    fn returns(&mut self, id: u32, told: Option<Resume>) {
        if self.terminals.get(&id).is_some_and(|t| t.rest.sleeper.is_none()) {
            self.returned.extend(told.map(|resume| (id, Returned { resume, since: Instant::now(), left: None, ended: false })));
        }
    }

    /// Whether a chat came back in Terminal `id` whose program only begins: it
    /// did not say yet that it is one.
    pub(super) fn chat_comes_back(&self, id: u32) -> bool {
        self.returned.get(&id).is_some_and(|returned| returned.left.is_none() && crate::chat::opened_by(&returned.resume.argv).is_some())
    }

    /// Someone typed into Terminal `id`. Where an agent came back and ended,
    /// they go on with the shell.
    pub(super) fn typed_where_it_returned(&mut self, id: u32) {
        if self.returned.get(&id).is_some_and(|returned| returned.ended) {
            self.returned.remove(&id);
            self.restore_changed = true;
        }
    }

    /// What waits to be brought back. What is without a project stays in the
    /// list for it.
    fn see_waits(&mut self) -> Waits {
        let Some(path) = &self.restore_path else { return Waits::default() };
        let mut waits = waits::waits(path, self.owner, &self.back.took);
        waits.of_before(path, &mut self.back.waited);
        self.back.took.clone_from(&waits.took);
        self.projects.none_waits();
        for session in waits.sessions.iter().filter(|session| !session.lives) {
            self.projects.come_back(&session.saved.temps, &session.saved.layout.workspaces);
        }
        waits
    }

    /// Brings back the Terminals that wait to be: each running `argv` in its
    /// folder, or in `cwd` if that is gone, with `env`.
    pub(super) fn bring_back(&mut self, argv: &[String], cwd: &str, env: Vec<String>) -> Reply {
        let waits = self.see_waits();
        let Waits { sessions, .. } = &waits;
        let lasting = argv.first().and_then(|shell| Path::new(shell).file_name()).map(|name| name.to_string_lossy().into_owned());
        let mut with = With { argv, cwd, env: &env, lasting, profiles: crate::profiles::read(), asleep: sleeper::all(), unread: sleeper::unread() };
        // What the Keeper has until all of them are there.
        let before = self.layout_alone();
        let (mut came, mut over, mut waiting) = (BTreeMap::new(), Vec::new(), Vec::new());
        let twice = twice(sessions.iter().filter(|session| !session.lives).map(|session| &session.saved), self.open_now(&with), |agent, profile| with.keeps(agent, profile));
        self.opens = Some(Vec::new());
        // The latest first: what of an earlier one was not back by then comes
        // behind what was, as it would have there.
        let mut front = None;
        for session in sessions.iter().rev().filter(|session| !session.lives) {
            let owner = session.saved.owner;
            let mut saved = session.saved.layout.clone();
            projects::keep_names(&mut self.projects, &mut saved);
            let mut opened = BTreeMap::new();
            for old in saved.terminals() {
                if self.back.plan.contains_key(&(owner, old)) {
                    continue;
                }
                if twice.contains(&(owner, old)) {
                    over.push((owner, old));
                    continue;
                }
                let tried = self.back.tried.entry((owner, old)).or_default();
                if *tried >= TRIES {
                    waiting.push("Moonship ended each time it opened it.".to_owned());
                    continue;
                }
                // A Core that ends with this one leaves it at that.
                *tried += 1;
                (self.back.unsaid, self.restore_changed) = (true, true);
                if self.keeper_current {
                    self.send_keeper(&ToKeeper::Layout { bytes: [before.clone(), self.back.behind()].concat() });
                    self.reach_keeper();
                }
                told_keeper("try the next one");
                match self.brings_back(&mut with, (owner, old), &saved, &opened) {
                    Came::As(new) => drop(opened.insert(old, new)),
                    Came::Over => over.push((owner, old)),
                    Came::Waits(why) => waiting.push(why),
                }
                self.back.tried.remove(&(owner, old));
            }
            front = front.or_else(|| saved.focused().and_then(|id| opened.get(&id)).copied());
            self.layout.restore(saved, &opened);
            came.extend(opened.into_iter().map(|(old, new)| ((owner, old), new)));
        }
        // A person looks at what they looked at last.
        if let Some(id) = front {
            let _ = self.layout.hand_front(id);
        }
        let opens = self.opens.take().unwrap_or_default();
        let mut damaged = waits.damaged.clone();
        let mut ids: Vec<u32> = came.values().copied().collect();
        ids.sort_unstable();
        if !came.is_empty() || !over.is_empty() {
            // From here on whoever comes next knows them by this.
            self.back.plan.extend(came.iter().map(|(was, new)| (*was, *new)));
            self.does_without();
            self.keep_layout_now();
            told_keeper("have them opened");
            if self.keeper_link >= 4 {
                self.send_keeper(&ToKeeper::Together { count: opens.len() as u32 });
            }
            for open in &opens {
                self.send_keeper(open);
                #[cfg(debug_assertions)]
                self.reach_keeper();
                told_keeper("have the next one opened");
            }
            self.reach_keeper();
            // Only now: with its record there and none of the others, the one
            // that sleeps would be back alone, and they come in behind it.
            told_keeper("write who sleeps");
            self.keep_sleepers();
            told_keeper("take in what was theirs");
            self.took_in(&waits, &came, &over);
            self.keep_restorable();
            self.keep_layout_now();
            told_keeper("see what still waits");
            // This Keeper's own file may stand by now where one was that is
            // damaged, which went with what waits.
            damaged = self.see_waits().damaged;
        }
        self.leave_empty();
        self.tell_waiting(&waiting, &waits, &damaged);
        self.back.waiting = waiting;
        Reply::Restored { ids }
    }

    /// Brings back Terminal `old` of `saved`, which a Keeper before had, in
    /// the workspace it was in. `opened` are those that are back of the same one.
    fn brings_back(&mut self, with: &mut With, (owner, old): Was, saved: &Layout, opened: &BTreeMap<u32, u32>) -> Came {
        let workspace = saved.workspaces.get(&old).and_then(|workspace| self.row_now(workspace));
        // Older layouts have no workspace IDs. Parents are restored
        // first, so a Helper can inherit its opener's new association.
        let parent = saved.opener(old).and_then(|parent| opened.get(&parent));
        let workspace = workspace.or_else(|| parent.and_then(|parent| self.layout.workspaces.get(parent)).cloned());
        // What is without a project goes on in its own folder and in no
        // other: that may be on a drive that is away.
        let there = |folder: &&str| Path::new(folder).is_dir();
        let own = workspace.as_deref().and_then(|workspace| self.projects.temp_folder(workspace)).map(str::to_owned);
        let folder = saved.folder(old).filter(there).or_else(|| own.as_deref().filter(there));
        let talk = Talk::of(saved, old, own.as_deref(), folder, with.cwd);
        // What is resumed goes on as it was set up, in its profile's
        // home; the shell that follows it is none of the profile's.
        let through = crate::profiles::Through { profile: saved.profile(old), extras: saved.extras(old) };
        match self.lies(with, (owner, old), saved, talk.as_ref()) {
            Ok(None) => {}
            Ok(Some(sleeper)) => {
                let id = self.lay_back(sleeper, with.lasting.as_deref(), (through.profile, through.extras), workspace);
                if saved.unseen(old) {
                    self.layout.waits_on(id);
                }
                return Came::As(id);
            }
            Err(why) => return Came::Waits(why),
        }
        let Some(talk) = talk else {
            // A shell alone has nothing to come back for in a folder that is
            // away.
            if own.is_some() && folder.is_none() {
                return Came::Over;
            }
            return match self.open_in(with.argv, folder.unwrap_or(with.cwd), with.env, None, workspace.as_deref(), None) {
                Ok(id) => self.named_as(with, id),
                Err(e) => Came::Waits(e.to_string()),
            };
        };
        let profile = with.profiles.kept(through);
        let theirs: Vec<String> = profile.iter().flat_map(|profile| profile.environment_with(through.extras)).map(|(name, _)| name).collect();
        let Some(program) = self.resumed(talk.command, with.argv, with.env, &theirs) else { return Came::Waits("Cannot start the shell. Check the settings on this computer.".into()) };
        let (Ok(folder) | Err(folder)) = talk.place;
        // A chat whose profile is away is told its name: it is there to be read,
        // and starts nothing.
        let through = (profile.is_some() || with.profiles.away(through.profile).is_some()).then_some(through);
        match self.open_in(&program, &folder, with.env, None, workspace.as_deref(), through) {
            Ok(id) => {
                self.returns(id, Some(talk.resume));
                self.named_as(with, id)
            }
            Err(e) => Came::Waits(e.to_string()),
        }
    }

    /// The agent of Terminal `was` of `saved` that lies down there and is not
    /// started, if it is one: it slept, or what it needs is not there now, and
    /// it says so. It goes on in its conversation once a person wakes it. An
    /// error is why it is to wait.
    fn lies(&self, with: &mut With, was: Was, saved: &Layout, talk: Option<&Talk>) -> Result<Option<sleeper::Sleeper>, String> {
        if let Some(sleeper) = with.takes_asleep(was, talk) {
            return Ok(Some(sleeper));
        }
        let Some(talk) = talk.filter(|talk| !talk.is_chat()) else { return Ok(None) };
        // Never through another account than its own.
        let why = with.profiles.away(saved.profile(was.1)).or_else(|| talk.place.is_err().then(|| asleep::FOLDER_GONE.to_owned()));
        if !talk.slept && why.is_none() {
            return Ok(None);
        }
        if talk.slept && with.unread {
            return Err("What was kept of the agent that sleeps there cannot be read now.".into());
        }
        let (Ok(folder) | Err(folder)) = &talk.place;
        let state = why.clone().map_or(sleeper::State::Asleep, sleeper::State::NotWoken);
        match sleep::laid(talk.command.clone(), folder.clone(), self.owner) {
            Some(sleeper) => Ok(Some(sleeper::Sleeper { state, ..sleeper })),
            None => Err(why.unwrap_or_else(|| asleep::NO_WAY_BACK.to_owned())),
        }
    }

    /// It is called after the shell that lasts there, until its programs tell.
    fn named_as(&mut self, with: &With, id: u32) -> Came {
        if let Some(name) = &with.lasting {
            self.layout.set_program(id, name.clone());
        }
        Came::As(id)
    }

    /// To those of `waits` that `came` what was put away, the notifications and
    /// what went to a project are theirs again. Those that are `over` have
    /// nothing to come back to.
    fn took_in(&mut self, waits: &Waits, came: &BTreeMap<Was, u32>, over: &[Was]) {
        for session in &waits.sessions {
            let Session { saved, .. } = session;
            let opened: BTreeMap<u32, u32> = came.iter().filter(|((owner, _), _)| *owner == saved.owner).map(|((_, old), new)| (*old, *new)).collect();
            if opened.is_empty() {
                continue;
            }
            self.list_restored(saved.owner, &session.file(Beside::List), &session.file(Beside::Notifications), &opened);
            self.turns_brought_back(saved.owner, &session.file(Beside::Turned), &opened);
            for (old, new) in &opened {
                if self.layout.resumes(*new).next().is_none() && !self.returned.contains_key(new) {
                    self.returns(*new, Talk::of(&saved.layout, *old, None, None, "").map(|talk| talk.resume));
                }
                if self.terminals.get(new).is_some_and(|t| t.rest.sleeper.is_none()) {
                    self.stands_as_before(*new, &saved.layout, *old);
                }
            }
        }
        self.back.takes(over.iter().copied());
        // Before the file says that they are back, what is theirs is written.
        self.list.settle();
        self.restore_changed = true;
    }

    /// The Keeper opened one more, or said that it cannot. With the last of those
    /// that came back all of them are kept from now on.
    pub(super) fn keeper_answered(&mut self) {
        self.restore_changed |= !self.back.plan.is_empty() && !self.one_opens();
    }

    /// Terminal `id` is closed. One of before that had not arrived is not to come
    /// back once more for that, whatever becomes of the others: whoever closed it
    /// is through with it.
    pub(super) fn closes_as_it_comes(&mut self, id: u32) {
        let Some(was) = self.back.plan.iter().find(|(_, new)| **new == id).map(|(was, _)| *was) else { return };
        self.back.plan.remove(&was);
        self.back.takes([was]);
        self.see_waits();
        self.keeper_answered();
    }

    /// What was to run in Terminal `id`, which came back, could not be started,
    /// for `reason`: its agent sleeps there instead and says so. What cannot
    /// sleep, as a shell or a chat, waits on where it was: a tab without a
    /// Terminal would be gone with this Core. False where nothing came back
    /// there.
    pub(super) fn not_back(&mut self, id: u32, reason: &str) -> bool {
        if !self.sleeps_instead(id, reason) {
            let Some(was) = self.back.plan.iter().find(|(_, new)| **new == id).map(|(was, _)| *was) else { return false };
            self.back.plan.remove(&was);
            self.back.waiting.push(reason.to_owned());
            self.back.unopened = true;
            // What is without a project stays in the list for it.
            self.see_waits();
            self.list.notices.wait_on(id);
            self.close(id);
            self.keep_layout();
        }
        self.keeper_answered();
        true
    }

    fn sleeps_instead(&mut self, id: u32, reason: &str) -> bool {
        let Some(Returned { resume, .. }) = self.returned.get(&id).cloned() else { return false };
        let Some(command) = resume::trusted(&resume.argv) else { return false };
        let folder = [&resume.cwd, &resume.folder].into_iter().find(|folder| !folder.is_empty()).cloned().or_else(|| self.layout.folder(id).map(str::to_owned)).unwrap_or_default();
        if !self.lies_there(id, command, folder, reason) {
            return false;
        }
        self.returned.remove(&id);
        true
    }

    /// Says in the list what is not back, and why: once for the same. What is
    /// `damaged` is told once for all, and where it is.
    fn tell_waiting(&mut self, waiting: &[String], waits: &Waits, damaged: &[PathBuf]) {
        self.list.notices.take_back(WAITING);
        let lost = self.restore_path.as_deref().and_then(|path| waits::give_up(path, damaged).pop()).map(|kept| lost(&kept));
        let part = waits.sessions.iter().any(|session| !session.lives && !session.saved.whole).then(partly);
        let told: Vec<New> = [lost.or(part), told(waiting, &waits.unread)].into_iter().flatten().collect();
        for new in &told {
            eprintln!("moonship: {}. {}", new.title, new.body);
            self.list.notices.post(new.clone(), String::new(), false, seconds());
        }
        // Nobody else tells it, should this Core end now.
        if !told.is_empty() {
            self.list.settle();
        }
    }

    /// The program of a Terminal that resumes `trusted`, a command ADR 0006
    /// knows, and is the shell `argv` once it ends. A chat opens again in
    /// this very Moonship; an agent is found by its bare name.
    pub(super) fn resumed(&self, trusted: Vec<String>, argv: &[String], env: &[String], theirs: &[String]) -> Option<Vec<String>> {
        let mut command = vec![self.exe.to_str()?.to_owned()];
        match trusted.first().map(String::as_str) {
            Some("moonship") => command.extend(trusted.into_iter().skip(1)),
            _ => command.extend(["exec-agent".to_owned()].into_iter().chain(trusted)),
        }
        // A configured command may itself be an agent. The first word then
        // says nothing about the login shell.
        let shell = env.iter().find_map(|s| s.strip_prefix("SHELL=")).or_else(|| argv.first().map(String::as_str))?;
        resume::wrapped(shell, &self.launch_argv(argv, false).ok()?, command, theirs)
    }
}

/// Whether the Keeper is yet to open this one.
fn opens(t: &Terminal) -> bool {
    t.pid == 0 && t.rest.sleeper.is_none()
}

/// The Keeper knows what it was told by now, and `next` is what follows: a test
/// can have the Core end in between.
fn told_keeper(next: &str) {
    let _ = crate::fall::step(next, Path::new("as the Keeper was told"));
}

/// What a person reads of those that are not back: how many, and why the first
/// of them is not.
fn told(waiting: &[String], unread: &[String]) -> Option<New> {
    let (title, why) = match (waiting, unread) {
        ([], []) => return None,
        ([], [why, ..]) => ("Tabs of before cannot be read".to_owned(), format!("{why}.")),
        ([why], _) => ("1 tab is not back yet".to_owned(), ended(why)),
        ([why, ..], _) => (format!("{} tabs are not back yet", waiting.len()), ended(why)),
    };
    Some(New::new(Kind::Failed, title).body(format!("{why} Nothing of it is lost: Moonship tries again the next time it opens.")).key(WAITING))
}

/// The same of those that nobody can bring back: the file that has them, which
/// is kept at `path`, tells nothing any more.
fn lost(path: &Path) -> New {
    let body = format!("The file that has them is damaged. It is kept at {}.", crate::projects::tools::tilde(path));
    New::new(Kind::Failed, "Tabs of before are lost".to_owned()).body(body).key(LOST)
}

/// The same where something of the file did not read.
fn partly() -> New {
    New::new(Kind::Failed, "Some tabs may be missing".to_owned()).body("The file that has them was damaged. What could be read of it is back.".to_owned()).key(LOST)
}

/// A sentence, whatever said it.
fn ended(why: &str) -> String {
    let mut letters = why.trim_end().chars();
    let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
    let end = if why.trim_end().ends_with(['.', '!', '?']) { "" } else { "." };
    format!("{first}{}{end}", letters.as_str())
}

/// After how many Cores that ended one after the other the next one begins
/// without the layout it is handed, and with one more without any.
pub(super) const FALLS: u32 = 3;

/// How many did, as the Keeper tells.
pub(super) fn falls() -> u32 {
    std::env::var(link::FALLS).ok().and_then(|falls| falls.parse().ok()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session of `owner` with a tab for each of `talks`, its profile and the
    /// last figure of its conversation: none for a shell.
    fn session(owner: u32, whole: bool, talks: &[(u32, &str, u32)]) -> restore::Saved {
        let mut layout = Layout::default();
        for &(id, profile, figure) in talks {
            layout.add(id);
            layout.set_profile(id, profile.into(), String::new());
            if figure != 0 {
                let argv = ["claude", "--resume", &format!("00000000-0000-4000-8000-{figure:012}")].map(str::to_owned).to_vec();
                layout.set_resume(id, 70 + id as Pid, Resume { started: 9, depth: 1, uid: sys::uid(), time: 8, argv, cwd: String::new(), folder: String::new() });
            }
        }
        restore::Saved { whole, ..restore::decode(&restore::encode((owner, u64::from(owner) * 10), &layout, &[], &Took::new(), &BTreeMap::new())).unwrap() }
    }

    /// Those of `sessions`, the oldest first, that do not come back while `open` is
    /// here: each by the number of its Keeper and its own.
    fn not_back(sessions: &[restore::Saved], open: &[(&str, u32)]) -> Vec<(u32, u32)> {
        let open = open.iter().map(|(profile, figure)| Talks { agent: Some(Agent::Claude), id: format!("00000000-0000-4000-8000-{figure:012}"), profile: profile.to_string(), home: None }).collect();
        twice(sessions.iter(), open, |_, _| None).into_iter().map(|((pid, _), id)| (pid, id)).collect()
    }

    #[test]
    fn a_conversation_comes_back_once_whoever_has_it() {
        let (first, next) = (session(50, true, &[(1, "", 7), (2, "", 8), (3, "", 0)]), session(60, true, &[(1, "", 9), (2, "", 7), (3, "", 0)]));
        // Opened by hand in the session after, and open here by now.
        assert_eq!(not_back(&[first.clone(), next.clone()], &[]), [(50, 1)]);
        assert_eq!(not_back(&[first.clone(), next.clone()], &[("", 7), ("", 8)]), [(50, 1), (50, 2), (60, 2)]);
        // Of two tabs of one session both are what the person had.
        assert!(not_back(&[session(50, true, &[(1, "", 7), (2, "", 7)])], &[]).is_empty());
        // The same number in another account is another conversation.
        let other = session(60, true, &[(1, "claude@work", 7)]);
        assert!(not_back(&[first.clone(), other.clone()], &[]).is_empty());
        assert_eq!(not_back(&[first, other], &[("claude@work", 7)]), [(60, 1)]);
    }

    /// As the Keeper tells it, which says what the system said.
    #[test]
    fn why_a_terminal_did_not_open_is_said_in_words() {
        for (number, words) in [(sys::ENXIO, "no Terminal left"), (sys::ENOSPC, "no Terminal left"), (sys::EAGAIN, "another program"), (sys::ENOMEM, "another program"), (sys::EMFILE, "as many files"), (sys::ENFILE, "as many files")] {
            let said = why_not_opened(&io::Error::from_raw_os_error(number).to_string());
            assert!(said.contains(words) && !said.contains("os error"), "{number}: {said}");
        }
        for other in ["Permission denied (os error 13)", "nul byte found in provided data at position: 3", ""] {
            assert_eq!(why_not_opened(other), other);
        }
    }

    /// An agent may be set up, or started with words of its own.
    #[test]
    fn a_conversation_is_one_however_its_agent_was_started() {
        let id = "00000000-0000-4000-8000-000000000007";
        let talks = |profile: &str, command: &[&str]| Talks::of(&command.iter().map(|word| word.to_string()).collect::<Vec<_>>(), profile, |_| None).unwrap();
        let chat = ["moonship", "chat", "--open", "0123456789abcdef0123456789abcdef"];
        let each = [
            vec![talks("", &["claude", "--resume", id]), talks("claude", &["claude", "--resume", id])],
            vec![talks("claude@work", &["claude", "--resume", id])],
            vec![talks("", &["codex", "resume", id]), talks("codex", &["codex", "resume", id, "--no-daemon"])],
            vec![talks("", &["pi", "--session", id]), talks("pi", &["pi", "--session", id, "--no-tools"])],
            vec![talks("", &chat), talks("claude@work", &chat)],
        ];
        for (at, one) in each.iter().enumerate() {
            for (other_at, other) in each.iter().enumerate() {
                assert!(one.iter().all(|one| other.iter().all(|other| one.is(other) == (at == other_at))), "{one:?} {other:?}");
            }
        }
    }

    /// The power went while tabs came back, and the file of who took them in is
    /// there in part: it need not say from whom, nor whose account it was.
    #[test]
    fn of_a_damaged_file_the_one_before_has_what_both_have() {
        let before = session(50, true, &[(1, "claude@work", 7), (2, "", 8), (3, "", 0)]);
        for profile in ["claude@work", ""] {
            let after = session(60, false, &[(1, profile, 7), (2, "", 8), (3, "", 0), (4, "", 9)]);
            assert_eq!(not_back(&[before.clone(), after.clone()], &[]), [(60, 1), (60, 2)], "{profile}");
            // And so twice over.
            let third = session(70, false, &[(1, profile, 7), (5, "", 9), (6, "", 10)]);
            assert_eq!(not_back(&[before.clone(), after, third], &[]), [(60, 1), (60, 2), (70, 1), (70, 5)], "{profile}");
        }
        // One that says all is believed.
        assert_eq!(not_back(&[before, session(60, true, &[(1, "claude@work", 7)])], &[]), [(50, 1)]);
    }

    /// A Core of before 0.62 reads no layout that has anything behind it, and
    /// begins with bare tabs. So what the file says is nowhere else.
    #[test]
    fn what_the_file_says_stands_behind_no_layout() {
        const BEFORE: Owner = (50, 500);
        let mut back = Back { tried: BTreeMap::from([((BEFORE, 3), TRIES), ((BEFORE, 4), 1)]), ..Back::default() };
        for took in [&[][..], &[(BEFORE, 1)]] {
            back.takes(took.iter().copied());
            back.unsaid = true;
            assert_eq!(Back::read(&back.behind()).unwrap(), back);
            let file = restore::decode(&restore::encode((70, 900), &Layout::default(), &[], &back.took, &back.tried)).unwrap();
            assert_eq!((&file.took, &file.tried, file.whole), (&back.took, &back.tried, true));
            back.unsaid = false;
            assert_eq!(back.behind(), b"");
        }
        // While some are on their way it is told all the same.
        back.plan.insert((BEFORE, 2), 9);
        assert_eq!(Back::read(&back.behind()).unwrap(), Back { unsaid: true, ..back });
    }
}
