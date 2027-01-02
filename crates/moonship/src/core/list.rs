//! The Core's side of a list that stays tidy and of the notifications: the
//! rows a person put away and the workspaces they muted, kept beside
//! Restore's file, and the notifications of this computer. Both are told
//! to every window and phone at the end of the Sidebar; the windows ask
//! for the notifications themselves with `Request::List`.

use super::*;
use crate::notifications::{Kind, New, Notices};
use crate::plan_stop::PlanStop;
use crate::restore::Says;
use crate::rows::{Going, Place, Put, Row, Rows, Why};
use std::collections::VecDeque;

#[cfg(test)]
mod reads_back;

/// The timer that wakes the Core when a snoozed row's time comes, and to
/// look for rows untouched for days.
pub(super) const TIMER: usize = 1 << 39;

/// How often rows untouched for days are looked for.
const SWEEP: u64 = 600;

/// How often the files are written at most, however much changes.
const WRITES: Duration = Duration::from_secs(1);

/// How many notifications a program in one Terminal posts in a minute.
const POSTS: usize = 30;

#[derive(Default)]
pub(super) struct List {
    pub(super) rows: Rows,
    pub(super) notices: Notices,
    /// How many times each Terminal's agent came to need the person, as
    /// last heard: one more is a notification.
    heard: BTreeMap<u32, u64>,
    /// Of each agent that rang as it ended its turn and left commands running:
    /// when a person had last written to it, and how many those were.
    stopped: BTreeMap<u32, (u64, usize)>,
    started: bool,
    /// The revisions last kept in their files, and last told the windows.
    kept: (u64, u64),
    told: (u64, u64),
    /// The Terminal keys went to, as last looked.
    focus: Option<u32>,
    /// It was only handed the front, and nobody came to it since.
    handed: bool,
    /// The second rows untouched for days were last looked for, and the one in
    /// which this Core began.
    swept: u64,
    began: u64,
    /// The second the timer is set for.
    armed: Option<u64>,
    /// Rows put away since the turn began, or kept from before this Core:
    /// asked at its end whether an agent there asks now.
    fresh: BTreeSet<Row>,
    /// The timer went off: the snoozed rows are looked at, and it is set
    /// again for what is still to come.
    fired: bool,
    /// When the files were last written, and the Keeper whose Terminals
    /// they name.
    written: Option<Instant>,
    owner: restore::Owner,
    /// Why they could not be, the last time.
    failed: Option<String>,
    /// How each of them read as this Core began, or as it asked once more
    /// before the first time it wrote there.
    read: (Says, Says),
    /// When each Terminal's program posted, in the last minute.
    posts: BTreeMap<u32, VecDeque<Instant>>,
    /// Each Terminal whose conversation waits for its plan, as last heard,
    /// and whether it needed the person then.
    plans: BTreeMap<u32, (PlanStop, bool)>,
    /// Whether those of all Terminals were heard once.
    heard_plans: bool,
    /// The Terminals opened since anyone looked, and whether each is for an
    /// agent ([`Core::began`]).
    pub(super) opened: Vec<(u32, bool)>,
    /// What a person typed in each Terminal last, until it is known whether
    /// its agent works by it.
    pub(super) typed: BTreeMap<u32, wrote::Keys>,
    /// What a person began in each Terminal and nobody said a word in yet.
    pub(super) begun: BTreeMap<u32, wrote::Begun>,
    /// When they last wrote in the workspaces whose project nobody has seen
    /// yet, and looked at them.
    pub(super) unplaced: BTreeMap<String, (u64, u64)>,
    /// The catalog's revision as the rows of what left it were forgotten.
    pub(super) catalog: u64,
    /// The conversations a person marked as unread, and those that came back
    /// unread, until they look at them.
    pub(super) marked: BTreeSet<u32>,
}

impl List {
    /// What this computer kept, for the Keeper `owner` names.
    pub(super) fn load(owner: restore::Owner) -> List {
        let (rows, rows_read) = Rows::load(Rows::path().as_deref(), owner);
        let (notices, notices_read) = Notices::load(Notices::path().as_deref(), owner);
        let revisions = (rows.revision(), notices.revision());
        let fresh = rows.marks().map(|(row, _)| row.clone()).collect();
        let mut list = List::default();
        (list.rows, list.notices, list.kept, list.told, list.swept, list.fresh, list.owner) = (rows, notices, revisions, revisions, seconds(), fresh, owner);
        list.read = (rows_read, notices_read);
        list.began = list.swept;
        list
    }

    /// Writes what changed in the files: the rows, then the notifications.
    /// What could not be written is tried again a second later, and said
    /// once.
    fn write(&mut self) {
        self.asks_again();
        let revisions = (self.rows.revision(), self.notices.revision());
        let mut failed = None;
        let owner = self.owner;
        let mut keep = |path: std::path::PathBuf, bytes: &[u8], read: &mut Says| {
            let aside = match read {
                Says::Unread(why) => Err(std::io::Error::other(why.clone())),
                Says::Part => restore::set_aside(&path),
                Says::Nothing | Says::Whole => Ok(()),
            };
            // What another Keeper left there waits with its Terminals.
            match aside.and_then(|()| restore::path().map_or_else(|| restore::write(&path, bytes), |beside| restore::waits::write(&beside, owner, &path, bytes))) {
                Ok(()) => {
                    *read = Says::Whole;
                    true
                }
                Err(reason) => {
                    failed = Some(format!("{}: {reason}", path.display()));
                    false
                }
            }
        };
        if revisions.0 != self.kept.0
            && let Some(path) = Rows::path()
            && keep(path, &self.rows.encode(), &mut self.read.0)
        {
            self.kept.0 = revisions.0;
        }
        if revisions.1 != self.kept.1
            && let Some(path) = Notices::path()
            && keep(path, &self.notices.encode(self.owner), &mut self.read.1)
        {
            self.kept.1 = revisions.1;
        }
        if let Some(reason) = failed.as_ref().filter(|_| failed != self.failed) {
            eprintln!("moonship: {reason}");
        }
        self.failed = failed;
        self.written = Some(Instant::now());
    }

    /// What was not there as this Core began, or could not be read, is looked for
    /// once more before something takes its place: a folder can come late, and a
    /// disk be away for a moment. What was done since is then done in that.
    fn asks_again(&mut self) {
        let unknown = |read: &Says| matches!(read, Says::Nothing | Says::Unread(_));
        if unknown(&self.read.0) && self.rows.revision() != self.kept.0 {
            let (before, read) = Rows::load(Rows::path().as_deref(), self.owner);
            if !unknown(&read) {
                self.fresh.extend(before.marks().map(|(row, _)| row.clone()));
                self.rows.follow(before, self.began);
            }
            self.read.0 = read;
        }
        if unknown(&self.read.1) && self.notices.revision() != self.kept.1 {
            let (before, read) = Notices::load(Notices::path().as_deref(), self.owner);
            if !unknown(&read) {
                self.notices.follow(before);
            }
            self.read.1 = read;
        }
    }

    /// What changed in the last second is written as the Core ends, or as
    /// another version takes over from it.
    pub(super) fn settle(&mut self) {
        self.rows.tell_owed(u64::MAX);
        if self.unwritten() {
            self.write();
        }
    }

    /// Whether one of both files is not written at all, as it does not read now
    /// and something may be in it.
    pub(super) fn shut(&self) -> bool {
        matches!(self.read, (Says::Unread(_), _) | (_, Says::Unread(_)))
    }

    /// Whether something is not written yet.
    pub(super) fn unwritten(&self) -> bool {
        (self.rows.revision(), self.notices.revision()) != self.kept
    }
}

impl Drop for List {
    fn drop(&mut self) {
        self.settle();
    }
}

/// What a Terminal's program told of its plan's stop, while its Status is
/// the error it was told with and its program runs, or sleeps.
pub(super) fn plan_stop(t: &Terminal) -> Option<PlanStop> {
    let record = speaking(t.screen.records()).filter(|record| record.status == vt::Status::Error && (t.exit_status.is_none() || t.asleep().is_some()))?;
    PlanStop::from_osc(record.plan.as_deref()?)
}

/// Whether the settings keep a notification of `kind` in the list: In App.
fn listed(kind: Kind) -> bool {
    crate::settings::current().rings.ways(kind).has(crate::notifications::Ways::APP)
}

/// What goes on in an agent, as a row put away cares.
fn going(phase: Phase) -> Going {
    match phase {
        Phase::Works => Going::Works,
        Phase::Asks => Going::Asks,
        Phase::Failed => Going::Failed,
        Phase::Rests | Phase::Ended => Going::Rests,
    }
}

impl Core {
    /// Posts a notification on this computer: kept, newest last, and told
    /// to every window, which rings it as its settings say.
    pub(super) fn notify(&mut self, new: New) {
        // A kind not In App is not kept at all (0.31).
        if !listed(new.kind) {
            return;
        }
        let about = crate::notifications::clip(&self.about(&new.workspace, new.terminal), crate::notifications::TITLE);
        let number = self.list.notices.post(new, about, false, seconds());
        self.phones.posted(number);
    }

    /// Tells once of files of the projects that were damaged, whatever the
    /// settings say of failures: nothing else says why some are gone.
    pub(super) fn tell_mended(&mut self) {
        if self.projects.take_well() {
            self.list.notices.take_back(crate::projects::DAMAGED);
        }
        if let Some(new) = self.projects.take_mended() {
            eprintln!("moonship: {}. {}", new.title, new.body);
            self.list.notices.post(new, String::new(), false, seconds());
        }
    }

    /// The same of what stands beside the list, as a Core begins: what projects
    /// start with, their settings, actions and setups.
    pub(super) fn mend_beside(&mut self) {
        if let Some(new) = crate::projects::mend_beside() {
            eprintln!("moonship: {}. {}", new.title, new.body);
            self.list.notices.post(new, String::new(), false, seconds());
        }
    }

    /// Marks a row Done: why says who. What the settings do not want, a row
    /// that is not here, and a row whose agent is at work or waits marked
    /// by anything but the person are not marked; one whose agent asks now
    /// is not marked by anyone, and says why. Whether it was.
    pub(super) fn mark_done(&mut self, row: Row, why: Why) -> Result<bool, String> {
        if !self.row_here(&row) {
            return Ok(false);
        }
        if why == Why::Merged && !crate::settings::current().rings.done_when_merged || why != Why::Person && self.held_open(&row) {
            return Ok(false);
        }
        let going = self.going(&row);
        if going.iter().any(|(going, _)| *going == Going::Asks) {
            return if why == Why::Person { Err(crate::rows::ASKS.into()) } else { Ok(false) };
        }
        if why != Why::Person && going.iter().any(|(going, _)| *going != Going::Rests) {
            return Ok(false);
        }
        let marked = self.list.rows.put(row.clone(), Put::Done, why, seconds());
        self.list.fresh.insert(row);
        Ok(marked)
    }

    /// Whether nobody but the person marks a row as Done: they said so of it,
    /// or pinned it or a tab of it, which is there to stay as well.
    fn held_open(&self, row: &Row) -> bool {
        let of_it = |id: u32| match row {
            Row::Terminal(tab) => self.layout.tab_of(id) == *tab,
            Row::Workspace(ws) => self.layout.workspaces.get(&id) == Some(ws),
        };
        self.list.rows.is_kept(row) || self.terminals.keys().any(|&id| self.layout.is_pinned(id) && of_it(id))
    }

    /// The conversations a person marked as unread that they looked at since:
    /// each is told of again as it is.
    pub(super) fn read_of_the_marked(&mut self) -> Vec<u32> {
        let (seen, marked) = std::mem::take(&mut self.list.marked).into_iter().partition(|&id| !self.layout.unseen(id));
        self.list.marked = marked;
        BTreeSet::into_iter(seen).collect()
    }

    /// The rows of the Terminals that changed this turn: each one's tab,
    /// and its workspace.
    fn rows_of(&self, changed: &[u32]) -> BTreeSet<Row> {
        let mut rows = BTreeSet::new();
        for &id in changed {
            rows.insert(Row::Terminal(self.layout.tab_of(id)));
            if let Some(ws) = self.layout.workspaces.get(&id) {
                rows.insert(Row::Workspace(ws.clone()));
            }
        }
        rows
    }

    /// What a notification is about as it is called now: its workspace's
    /// name, or its Terminal's.
    fn about(&self, workspace: &str, terminal: u32) -> String {
        if !workspace.is_empty()
            && let Ok(title) = self.projects.workspace_title(workspace)
            && !title.is_empty()
        {
            return title;
        }
        let Some(t) = self.terminals.get(&terminal) else { return String::new() };
        let facts = facts(terminal, t, &self.layout);
        [facts.name, facts.title].into_iter().find(|name| !name.is_empty()).unwrap_or_default()
    }

    fn row_here(&self, row: &Row) -> bool {
        match row {
            Row::Workspace(id) => self.projects.contains(id),
            Row::Terminal(id) => self.terminals.contains_key(id),
        }
    }

    /// What goes on in the agents of a row, each since when: of a
    /// workspace, every Terminal in it; of an agent, it and its Helpers.
    fn going(&self, row: &Row) -> Vec<(Going, u64)> {
        // One that waits for its plan rests until it needs the person, and
        // fails from then.
        let now = seconds();
        let of = |id: u32| {
            let (phase, since) = self.layout.since_of(id)?;
            Some(match self.list.plans.get(&id) {
                Some((stop, _)) if phase == Phase::Failed => match stop.needs_from(now) {
                    Some(from) => (Going::Failed, since.max(from)),
                    None => (Going::Rests, since),
                },
                _ => (going(phase), since),
            })
        };
        match row {
            Row::Terminal(tab) => self.terminals.keys().filter(|&&id| self.layout.tab_of(id) == *tab).filter_map(|&id| of(id)).collect(),
            Row::Workspace(ws) => self.layout.workspaces.iter().filter(|(_, w)| *w == ws).filter_map(|(&id, _)| of(id)).collect(),
        }
    }

    /// The list's timer went off: what is due is looked at as the turn ends,
    /// and the timer set again for what is still to come, even where it
    /// went off before its second.
    pub(super) fn list_timer(&mut self) {
        self.list.fired = true;
        self.list.armed = None;
    }

    /// A row as its word names it: a workspace by its id, or by that of one
    /// of its repositories, as a notification names it; an agent by the
    /// number of any Terminal of its tab, as its tab.
    fn row_named(&self, word: &str) -> Result<Row, String> {
        match Row::parse(word) {
            Some(Row::Terminal(id)) => Ok(Row::Terminal(self.layout.tab_of(id))),
            Some(Row::Workspace(id)) => Ok(Row::Workspace(self.projects.row_of(&id).map_or_else(|| id.clone(), str::to_owned))),
            None => Err(format!("not a row: {word}; a row is a workspace's id or a Terminal's number")),
        }
    }

    /// The Terminals a Restore opened, each for the one of the Keeper `owner`
    /// before that sat there, whose rows and notifications are in `rows` and
    /// `notices`: where those are another's, as that one ended before it wrote
    /// its own, nothing is known of them.
    pub(super) fn list_restored(&mut self, owner: restore::Owner, rows: &Path, notices: &Path, opened: &BTreeMap<u32, u32>) {
        if let Some(theirs) = Rows::read(rows, owner) {
            self.list.rows.brought_back(theirs, opened);
        }
        if let Some(theirs) = Notices::read(notices, owner) {
            self.list.notices.brought_back(&theirs, opened);
        }
        // They are what they were, not begun now.
        self.list.opened.clear();
        self.projects.take_made();
    }

    /// Terminal `new` goes on with the conversation of `old`, in its place.
    pub(super) fn list_goes_on(&mut self, old: u32, new: u32) {
        self.list.rows.goes_on(old, new);
        self.list.opened.retain(|(id, _)| *id != new);
    }

    /// What the Sidebar tells of the list: the rows put away, the
    /// workspaces muted, and the notifications' revision and unread count.
    pub(super) fn with_list(&self, sidebar: layout::Sidebar) -> layout::Sidebar {
        let list = crate::rows::Told::of(&self.list.rows, sidebar.clock);
        // Of the kinds every client knows: a window of this version adds
        // the others from its own list (0.31).
        let unread = u32::try_from(self.list.notices.unread_of(&crate::notifications::FIRST_KINDS)).unwrap_or(u32::MAX);
        let plans = self.terminals.iter().filter_map(|(&id, t)| Some((id, plan_stop(t)?))).collect();
        let wrote = self.list.rows.wrote();
        layout::Sidebar { list, notices: (self.list.notices.revision(), unread), plans, wrote, tells_wrote: true, said: Some(self.list.rows.said()), ..sidebar }
    }

    /// Once a turn: notes what the agents came to, wakes the rows whose
    /// time came or whose agent asks, keeps what changed in its files and
    /// has the windows told.
    pub(super) fn tend_list(&mut self) {
        let now = seconds();
        if !self.list.started {
            self.list.started = true;
            // What came before this Core was heard by the one before.
            self.list.heard = self.terminals.keys().map(|&id| (id, self.layout.marks(id))).collect();
            self.list.focus = self.layout.focused();
            let terminals = &self.terminals;
            self.list.notices.forget_programs(|id| !terminals.contains_key(&id));
        }
        let due = std::mem::take(&mut self.list.fired) || self.list.armed.is_some_and(|at| at <= now);
        self.hear_plans(now, due || !self.list.heard_plans);
        self.list.heard_plans = true;
        let changed: Vec<u32> = self.changed.iter().copied().collect();
        for &id in &changed {
            let marks = self.layout.marks(id);
            match self.list.heard.insert(id, marks) {
                Some(heard) if marks > heard => self.agent_notice(id),
                None if marks > 0 => self.agent_notice(id),
                _ => {}
            }
        }
        if changed.iter().any(|id| !self.terminals.contains_key(id)) {
            let terminals = &self.terminals;
            self.list.heard.retain(|id, _| terminals.contains_key(id));
            self.list.stopped.retain(|id, _| terminals.contains_key(id));
            self.list.posts.retain(|id, _| terminals.contains_key(id));
            self.list.typed.retain(|id, _| terminals.contains_key(id));
            self.list.rows.closed(|id| terminals.contains_key(&id));
            // What a program posted is replaced by none once it ended.
            self.list.notices.forget_programs(|id| !terminals.contains_key(&id));
            self.take_back_begun();
        }
        // What the person looks at, they have seen.
        let focus = self.layout.focused();
        if focus != self.list.focus {
            // Until now they looked at what they leave.
            let left = std::mem::replace(&mut self.list.focus, focus);
            if let Some(id) = left.filter(|id| self.terminals.contains_key(id)) {
                self.looked(id, now);
            }
            if let Some(id) = focus.filter(|id| self.terminals.contains_key(id)) {
                self.looked_at(id, now);
            }
        }
        self.tend_wrote(&changed, due);
        self.tend_turns(&changed);
        if self.list.notices.unread() > 0 && (self.layout_changed || !changed.is_empty()) {
            let (layout, terminals) = (&self.layout, &self.terminals);
            // An agent's is read once its Terminal is no longer unseen, but for
            // one the person marked unread since.
            self.list.notices.seen_where(|n| {
                let of = crate::notifications::asked_by(n).unwrap_or(n.terminal);
                matches!(n.kind, Kind::Done | Kind::Asks | Kind::Failed | Kind::Limit) && of != 0 && terminals.contains_key(&of) && !layout.unseen(of)
            });
        }
        // Asked about: the rows of the Terminals that changed and those put
        // away this turn, each only where it is put away; the snoozed ones
        // when the timer says one's time came.
        let mut looked = std::mem::take(&mut self.list.fresh);
        looked.extend(self.rows_of(&changed));
        looked.retain(|row| self.list.rows.mark(row).is_some());
        if due || !looked.is_empty() {
            if due {
                self.list.armed = None;
            }
            let going: BTreeMap<Row, Vec<(Going, u64)>> = looked.iter().map(|row| (row.clone(), self.going(row))).collect();
            self.list.rows.wake(now, &looked, |row| going.get(row).cloned().unwrap_or_default());
        }
        if now >= self.list.swept + SWEEP {
            self.list.swept = now;
            self.sweep_untouched(now);
        }
        self.keep_list(now);
    }

    /// Hears which conversations wait for their plan: of the Terminals
    /// that changed, and of all when the timer went off. One that came to
    /// need the person while its Status stayed the error it was, as one
    /// that could not go on at its reset, needs them again: it rings as
    /// what an agent came to does. One that goes on by itself rings
    /// nothing more.
    fn hear_plans(&mut self, now: u64, all: bool) {
        let ids: Vec<u32> = if all { self.terminals.keys().chain(self.list.plans.keys()).copied().collect() } else { self.changed.iter().copied().collect() };
        for id in ids {
            let Some(stop) = self.terminals.get(&id).and_then(plan_stop) else {
                self.layout_changed |= self.list.plans.remove(&id).is_some();
                continue;
            };
            let needs = stop.needs_you(now);
            let before = self.list.plans.get(&id).map(|(was, needed)| (was == &stop, *needed));
            // Told anew in the Sidebar, with another time to wake at.
            if before.is_none_or(|(same, _)| !same) {
                self.list.armed = None;
                self.layout_changed = true;
            }
            let line = stop.line(now, &crate::plan_stop::clock(now));
            self.list.plans.insert(id, (stop, needs));
            if before.is_some_and(|(_, needed)| !needed) && needs {
                self.layout.needs_again(id);
                self.changed.insert(id);
                (self.layout_changed, self.memory_changed) = (true, true);
            } else if before.is_none_or(|(same, _)| !same) {
                // Its notification says what the row says, as it was; also
                // the one a Core before posted.
                self.list.notices.reword(&crate::notifications::program_key(id, "plan"), line);
            }
        }
    }

    /// Whether the agent in Terminal `id`, which comes to `status` with `left`
    /// commands it started still running, is where it was when it last rang:
    /// nobody wrote to it since, and no fewer go on. What it watches has it
    /// look again and again, and each time it ends its turn as it did.
    pub(super) fn stops_again(&mut self, id: u32, status: Option<vt::Status>, left: Option<usize>) -> bool {
        let Some(left) = left else {
            if status == Some(vt::Status::Done) {
                self.list.stopped.remove(&id);
            }
            return false;
        };
        let wrote = self.list.rows.times(Place::Terminal, &id.to_string()).map_or(0, |(wrote, _)| wrote);
        if self.list.stopped.get(&id).is_some_and(|&(before, were)| wrote <= before && left >= were) {
            return true;
        }
        self.list.stopped.insert(id, (wrote, left));
        false
    }

    /// A notification of what an agent came to, as its Status says now.
    fn agent_notice(&mut self, id: u32) {
        let Some(t) = self.terminals.get(&id) else { return };
        let facts = facts(id, t, &self.layout);
        let agent = crate::conversations::title(facts.agent());
        let agent = if agent.is_empty() { "An agent" } else { agent };
        let workspace = self.layout.workspaces.get(&id).cloned().unwrap_or_default();
        if facts.sleep == crate::asleep::NOT_WOKEN {
            return self.notify(New::new(Kind::Failed, format!("{agent} did not wake")).body(facts.sleep_says).workspace(workspace).terminal(id));
        }
        // A plan's stop is no error: one of its own, with the words of the
        // way it waits, which takes the place of the one before of it.
        if facts.attention_status() == "error"
            && let Some(stop) = plan_stop(t)
        {
            let now = seconds();
            let new = New::new(Kind::Limit, stop.title(agent)).body(stop.line(now, &crate::plan_stop::clock(now))).workspace(workspace).terminal(id);
            self.notify(new.key(crate::notifications::program_key(id, "plan")));
            return;
        }
        let (kind, did) = match facts.attention_status() {
            "blocked" if facts.attention_kind() == "permission" => (Kind::Asks, "needs your approval"),
            "blocked" if facts.attention_kind() == "waits" => (Kind::Asks, "waits for you"),
            "blocked" => (Kind::Asks, "asks you"),
            "done" => (Kind::Done, "finished"),
            "error" => (Kind::Failed, "stopped with an error"),
            _ => return,
        };
        let body = facts.attention_message().lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default().to_owned();
        let new = New::new(kind, format!("{agent} {did}")).body(body);
        // What an agent asks that was begun from a chat is answered in that
        // chat: its notification is of it, and leads there.
        self.notify(match (kind == Kind::Asks).then(|| self.asks_in_chat_of(id)).flatten() {
            Some(chat) => {
                let workspace = self.layout.workspaces.get(&chat).cloned().unwrap_or_default();
                new.workspace(workspace).terminal(chat).key(crate::notifications::program_key(id, "asks in a chat"))
            }
            None => new.workspace(workspace).terminal(id),
        });
    }

    /// Terminal `id` is asked for. Where it was only handed the front, they
    /// come to it now, though it is where it was.
    pub(super) fn come_to(&mut self, id: u32) {
        // Nor did they look at one that was only handed it, which they leave.
        if std::mem::take(&mut self.list.handed) && self.terminals.contains_key(&id) {
            self.list.focus = None;
        }
    }

    /// The person came to a Terminal: its rows are touched, and what was
    /// posted of it or of its workspace by another part is read.
    fn looked_at(&mut self, id: u32, now: u64) {
        let tab = self.layout.tab_of(id);
        self.looked(id, now);
        self.list.rows.touch(Row::Terminal(tab), now);
        let workspace = self.layout.workspaces.get(&id).cloned();
        if let Some(ws) = &workspace {
            self.list.rows.touch(Row::Workspace(ws.clone()), now);
        }
        let of = workspace.map(|ws| self.projects.ids_of(&ws)).unwrap_or_default();
        self.list.notices.read_where(|n| matches!(n.kind, Kind::Checks | Kind::Tasks) && (n.terminal == id || n.terminal == tab || of.contains(&n.workspace)));
        let layout = &self.layout;
        // What a Helper asks in this one's chat stands there now.
        self.list.notices.read_where(|n| crate::notifications::asked_by(n).is_some_and(|of| of != n.terminal) && layout.tab_of(n.terminal) == tab);
        self.list.notices.looks_at(|n| n.terminal != 0 && layout.tab_of(n.terminal) == tab);
    }

    /// Reads what was posted of a row: of its workspace and each of its
    /// repositories, or of the Terminals of its tab.
    fn read_row(&mut self, row: &Row) {
        let layout = &self.layout;
        let of = if let Row::Workspace(ws) = row { self.projects.ids_of(ws) } else { Vec::new() };
        self.list.notices.read_where(|n| match row {
            Row::Workspace(_) => of.contains(&n.workspace),
            Row::Terminal(tab) => n.terminal != 0 && layout.tab_of(n.terminal) == *tab,
        });
    }

    /// The newest notifications of the kinds a client knows, each of a
    /// repository with the row it is of.
    fn notices_told(&self, most: usize, kinds: Option<&str>) -> Reply {
        let row = |id: &str| self.projects.row_of(id);
        Reply::Text { text: self.list.notices.json_of(most, &crate::notifications::known(kinds), &row) }
    }

    /// What was deleted or closed is forgotten.
    pub(super) fn forget_gone(&mut self) {
        let (projects, terminals) = (&self.projects, &self.terminals);
        if projects.is_unread() {
            return;
        }
        self.list.rows.forget(|ws| projects.contains(ws), |id| terminals.contains_key(&id), |root| projects.has_project(root));
        self.list.catalog = projects.revision();
    }

    /// Marks Done the rows whose agents finished and that nobody looked at
    /// for as many days as the settings say: a task's workspace, or an
    /// agent in a project's own folder.
    fn sweep_untouched(&mut self, now: u64) {
        self.forget_gone();
        let Some(days) = crate::settings::current().rings.done_after else { return };
        let before = now.saturating_sub(u64::from(days) * 24 * 3600);
        let mut rows: BTreeSet<Row> = self.layout.workspaces.values().filter(|ws| self.projects.facts(ws, &[]).is_ok_and(|f| f.shared)).map(|ws| Row::Workspace(ws.clone())).collect();
        rows.extend(self.terminals.keys().filter(|&&id| self.layout.tab_of(id) == id && self.layout.since_of(id).is_some()).map(|&id| Row::Terminal(id)));
        for row in rows {
            if self.list.rows.mark(&row).is_some() || self.held_open(&row) {
                continue;
            }
            let going = self.going(&row);
            let last = going.iter().map(|(_, since)| *since).chain(self.list.rows.touched(&row)).max();
            if last.is_some_and(|last| last < before) && going.iter().all(|(going, _)| *going == Going::Rests) {
                self.list.rows.put(row, Put::Done, Why::Untouched, now);
            }
        }
    }

    /// Keeps what changed in its files, once a second at most, has the
    /// windows told, and sets the timer for the next row whose time comes,
    /// or for what is still to be written.
    fn keep_list(&mut self, now: u64) {
        let revisions = (self.list.rows.revision(), self.list.notices.revision());
        let mut wait = None;
        if self.list.unwritten() {
            match self.list.written.map(|at| at.elapsed()).filter(|since| *since < WRITES) {
                Some(since) => wait = Some(WRITES - since),
                None => {
                    self.list.write();
                    self.flush_kept();
                    // For the first of them the tabs of before made way.
                    self.restore_changed |= self.kept.is_empty();
                }
            }
        }
        if revisions != self.list.told {
            self.list.told = revisions;
            self.layout_changed = true;
            self.list.armed = None;
        }
        if self.list.rows.owed().is_some_and(|due| self.list.armed.is_some_and(|at| at > due.max(now + 1))) {
            self.list.armed = None;
        }
        if self.list.armed.is_none() {
            let snoozed = self.list.rows.marks().filter_map(|(_, mark)| match mark.put {
                Put::Snoozed(until) => Some(until),
                _ => None,
            });
            // A plan used up until its reset needs the person from then.
            let resets = self.list.plans.values().filter(|(stop, needs)| !needs && stop.case == crate::plan_stop::Case::UsedUp).filter_map(|(stop, _)| stop.until);
            let next = snoozed.chain(resets).chain(self.list.rows.owed()).chain([self.list.swept + SWEEP]).min().unwrap_or(now + SWEEP).max(now + 1);
            if self.kq.after(TIMER, Duration::from_secs(next - now)).is_ok() {
                self.list.armed = Some(next);
            }
        }
        // What is still to be written comes sooner: the timer is set again
        // once it went off.
        if let Some(wait) = wait
            && self.list.armed.is_some_and(|at| at > now + 1)
            && self.kq.after(TIMER, wait + Duration::from_millis(10)).is_ok()
        {
            self.list.armed = Some(now + 1);
        }
    }

    /// Answers `Request::List`: what a person does to the rows and to the
    /// notifications, in the words `moonship list` takes. A program in a
    /// Terminal reads them, posts checks and tasks in its own name, and puts
    /// away or brings back its own row alone.
    pub(super) fn list_request(&mut self, client: RawFd, words: &[String]) -> Reply {
        if words.iter().map(|word| word.len() + 4).sum::<usize>() > crate::notifications::LARGEST_REQUEST {
            return Reply::Failed { reason: format!("A request of the list is {} KiB at most.", crate::notifications::LARGEST_REQUEST >> 10) };
        }
        // Who asks: a person, from a window, a phone, another computer or
        // the command line outside the Terminals, or the Core's own
        // helpers; or a program, in a Terminal where it is known. What
        // only a person asks was refused to a program before this.
        let asker = self.who_asks(client);
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let now = seconds();
        let done = |text: &str| Reply::Text { text: format!("{{\"done\":{text}}}") };
        // A program puts away or brings back the row of its own Terminal
        // alone; the rest is a person's.
        let own = |core: &Core, row: &Row, cannot: &str| match asker.terminal() {
            Some(id) if *row == Row::Terminal(core.layout.tab_of(id)) => Ok(()),
            _ => asker.refuse(cannot),
        };
        let result: Result<Reply, String> = (|| {
            Ok(match words.as_slice() {
                ["rows"] => Reply::Text { text: self.list.rows.json() },
                ["worked", since] => Reply::Text { text: self.worked(since.parse().map_err(|_| format!("not a number: {since}"))?)? },
                // A chat says it of its own Terminal, or of the one it
                // follows, once for each message and answer of the person's
                // (0.50).
                ["wrote", id] => {
                    let id: u32 = id.parse().map_err(|_| format!("not a number: {id}"))?;
                    own(self, &Row::Terminal(self.layout.tab_of(id)), "say that you wrote in another Terminal")?;
                    if !self.terminals.contains_key(&id) {
                        return Err(format!("no terminal {id}"));
                    }
                    self.wrote(id, now);
                    done("true")
                }
                // All that a chat says of itself for the row of its Terminal,
                // each time that is another than before (0.51): `draft` where
                // something in its field was never sent, `agents=N` while so
                // many sub-agents are at work.
                ["chat", id, says @ ..] => {
                    let id: u32 = id.parse().map_err(|_| format!("not a number: {id}"))?;
                    own(self, &Row::Terminal(self.layout.tab_of(id)), "speak for the chat of another Terminal")?;
                    if !self.terminals.contains_key(&id) {
                        return Err(format!("no terminal {id}"));
                    }
                    done(&self.list.rows.stands(id, crate::rows::Stands::read(says.iter().copied())).to_string())
                }
                ["used"] => self.used(),
                // A client tells the kinds it knows (0.31); one that does not
                // is told of the first kinds alone, its count with them.
                ["notifications"] => self.notices_told(crate::notifications::MOST, None),
                ["notifications", "kinds", kinds] => self.notices_told(crate::notifications::MOST, Some(kinds)),
                ["notifications", most] => self.notices_told(most.parse().map_err(|_| format!("not a number: {most}"))?, None),
                ["notifications", most, "kinds", kinds] => self.notices_told(most.parse().map_err(|_| format!("not a number: {most}"))?, Some(kinds)),
                ["done", id, rest @ ..] => {
                    let why = rest.first().map_or(Some(Why::Person), |word| Why::named(word)).ok_or("why is person, merged, untouched or task")?;
                    let row = self.row_named(id)?;
                    own(self, &row, "put away another Terminal's row")?;
                    let marked = self.mark_done(row.clone(), why)?;
                    // What a person put away they have dealt with.
                    if marked && why == Why::Person {
                        self.read_row(&row);
                    }
                    done(&marked.to_string())
                }
                ["snooze", id, until] => {
                    let row = self.row_named(id)?;
                    own(self, &row, "snooze another Terminal's row")?;
                    if !self.row_here(&row) {
                        return Err(format!("no row {id} on this computer"));
                    }
                    // Only the person puts a question off.
                    if !asker.person() && self.going(&row).iter().any(|(going, _)| *going == Going::Asks) {
                        return Err("It asks you. Only you snooze it, in a Moonship window.".into());
                    }
                    let until = match until.strip_prefix('+') {
                        Some(after) => after.parse::<u64>().ok().map(|after| now.saturating_add(after)),
                        None => until.parse().ok(),
                    };
                    let until = until.ok_or("until is a second, or + and how many from now")?;
                    if until <= now {
                        return Err("That time has passed. Choose another time.".into());
                    }
                    if until - now > crate::rows::LONGEST_SNOOZE {
                        return Err("A row is snoozed for a year at most.".into());
                    }
                    done(&self.list.rows.put(row, Put::Snoozed(until), Why::Person, now).to_string())
                }
                ["archive", id] => {
                    let row = self.row_named(id)?;
                    if !matches!(row, Row::Workspace(_)) || !self.row_here(&row) {
                        return Err(format!("no workspace {id} on this computer"));
                    }
                    if self.going(&row).iter().any(|(going, _)| *going == Going::Asks) {
                        return Err(crate::rows::ASKS.into());
                    }
                    self.read_row(&row);
                    self.list.fresh.insert(row.clone());
                    done(&self.list.rows.put(row, Put::Archived, Why::Person, now).to_string())
                }
                ["restore", id] => {
                    let row = self.row_named(id)?;
                    own(self, &row, "bring back another Terminal's row")?;
                    done(&self.list.rows.restore(&row).to_string())
                }
                ["mute", id, how @ ("on" | "off")] => {
                    // A workspace, or one agent of a project's own folder by
                    // its tab.
                    let row = match self.row_named(id)? {
                        Row::Workspace(ws) if self.projects.contains(&ws) => Row::Workspace(ws),
                        Row::Terminal(tab) if self.terminals.contains_key(&tab) => Row::Terminal(tab),
                        _ => return Err(format!("no workspace or Terminal {id} on this computer")),
                    };
                    done(&self.list.rows.mute(row, *how == "on").to_string())
                }
                // No rule marks it as Done from now on, or any may again
                // (0.51).
                ["keep", id, how @ ("on" | "off")] => {
                    let row = self.row_named(id)?;
                    if !self.row_here(&row) {
                        return Err(format!("no row {id} on this computer"));
                    }
                    done(&self.list.rows.keep(row, *how == "on").to_string())
                }
                // Those that were at work as every program here ended are left
                // as they are, each with its own Continue (0.52).
                ["cut", "leave"] => done(&self.list.rows.leave_cut().to_string()),
                // Marked as unread by the person (0.51): it waits to be
                // looked at as an answer nobody read does, and rings nothing.
                // One that works, asks or failed says that instead.
                ["unseen", id] => {
                    let id: u32 = id.parse().map_err(|_| format!("not a number: {id}"))?;
                    if !self.terminals.contains_key(&id) {
                        return Err(format!("no terminal {id}"));
                    }
                    if self.layout.since_of(id).is_none_or(|(phase, _)| phase != Phase::Rests) {
                        return Err(crate::rows::NOT_AT_REST.into());
                    }
                    let new = !self.layout.unseen(id);
                    if let refused @ Reply::Failed { .. } = self.change_layout(|layout| {
                        layout.waits_on(id);
                        Ok(())
                    }) {
                        return Ok(refused);
                    }
                    self.list.marked.insert(id);
                    self.changed.insert(id);
                    done(&new.to_string())
                }
                // Read elsewhere than in a window, as on a phone (0.40): the
                // answer is new no more, and the front stays where it is, so
                // that no window goes there from under who types in it. A
                // window says of what it has in front that the answer `alone`
                // was seen (0.41.1): the person had come there before, and
                // what was posted of the workspace since is not read by it.
                ["seen", id, alone @ ..] if matches!(alone, [] | ["alone"]) => {
                    let id = id.parse().map_err(|_| format!("not a number: {id}"))?;
                    let new = self.layout.unseen(id) || self.list.notices.holds(id);
                    if let refused @ Reply::Failed { .. } = self.change_layout(|layout| layout.saw(id)) {
                        return Ok(refused);
                    }
                    if new && alone.is_empty() {
                        self.looked_at(id, now);
                    }
                    done(&new.to_string())
                }
                // A window closed that had `was` in front, and the one that
                // has it now shows `id`: the front goes on there, unless
                // somebody asked for another meanwhile. Nobody is at that
                // window, so nothing is seen or read by it (0.42.2). With
                // `looked` they are, and come to it as by `Request::Focus`.
                ["front", id, "for", was, looked @ ..] if matches!(looked, [] | ["looked"]) => {
                    let number = |word: &str| word.parse::<u32>().map_err(|_| format!("not a number: {word}"));
                    let (id, was) = (number(id)?, number(was)?);
                    let left = self.layout.focused() == Some(was);
                    if left && !looked.is_empty() {
                        self.come_to(id);
                        if let refused @ Reply::Failed { .. } = self.change_layout(|layout| layout.focus(id)) {
                            return Ok(refused);
                        }
                    } else if left {
                        if let refused @ Reply::Failed { .. } = self.change_layout(|layout| layout.hand_front(id)) {
                            return Ok(refused);
                        }
                        (self.list.focus, self.list.handed) = (Some(id), true);
                    }
                    done(&left.to_string())
                }
                ["notify", rest @ ..] => {
                    let words: Vec<String> = rest.iter().map(|word| (*word).to_owned()).collect();
                    let mut new = New::from_words(&words).ok_or("notify KIND TITLE [BODY WORKSPACE TERMINAL LINK KEY]; kinds are done, asks, failed, checks and tasks")?;
                    match asker {
                        crate::who::Who::Person => self.notify(new),
                        // A program speaks in its own name, of what is meant
                        // for programs, a few times a minute, never in place
                        // of another's, and a press goes to it alone.
                        // One whose Terminal is not known speaks for none.
                        who => {
                            let Some(id) = who.terminal() else { return Err(who.refusal("post a notification in another Terminal's name")) };
                            if !matches!(new.kind, Kind::Checks | Kind::Tasks) {
                                return Err("Moonship cannot tell a person from a program inside a Terminal, so one there posts only checks and tasks.".into());
                            }
                            let posts = self.list.posts.entry(id).or_default();
                            while posts.front().is_some_and(|at| at.elapsed() >= Duration::from_secs(60)) {
                                posts.pop_front();
                            }
                            if posts.len() >= POSTS {
                                return Err(format!("Too many notifications from Terminal {id} in a minute."));
                            }
                            posts.push_back(Instant::now());
                            if !new.key.is_empty() {
                                new.key = crate::notifications::program_key(id, &new.key);
                            }
                            new.terminal = if self.terminals.contains_key(&id) { id } else { 0 };
                            new.workspace = self.layout.workspaces.get(&id).cloned().unwrap_or_default();
                            if listed(new.kind) {
                                let number = self.list.notices.post(new, crate::notifications::program_about(id), false, now);
                                self.phones.posted(number);
                            }
                        }
                    }
                    done("true")
                }
                // What a client was not shown, it does not mark read.
                ["read", "all"] => {
                    let known = crate::notifications::known(None);
                    done(&self.list.notices.read_where(|notice| known.contains(&notice.kind)).to_string())
                }
                ["read", "all", "kinds", kinds] => {
                    let known = crate::notifications::known(Some(kinds));
                    done(&self.list.notices.read_where(|notice| known.contains(&notice.kind)).to_string())
                }
                [how @ ("read" | "unread"), number] => {
                    let number = number.parse().map_err(|_| format!("not a number: {number}"))?;
                    done(&self.list.notices.mark(number, *how == "read").to_string())
                }
                _ => return Err("moonship list rows | notifications | done ROW | snooze ROW +SECONDS | archive ROW | restore ROW | mute ROW on|off | notify KIND TITLE [BODY WORKSPACE TERMINAL LINK KEY] | read NUMBER|all | unread NUMBER | seen TERMINAL [alone] | unseen TERMINAL | keep ROW on|off | cut leave | front TERMINAL for TERMINAL".into()),
            })
        })();
        // Kept and told as the turn ends.
        result.unwrap_or_else(|reason| Reply::Failed { reason })
    }
}
