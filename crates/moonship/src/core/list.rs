//! The Core's side of a list that stays tidy and of the notifications: the
//! rows a person put away and the workspaces they muted, kept beside
//! Restore's file, and the notifications of this computer. Both are told
//! to every window and phone at the end of the Sidebar; the windows ask
//! for the notifications themselves with `Request::List`.

use super::*;
use crate::notifications::{Kind, New, Notices};
use crate::rows::{Going, Put, Row, Rows, Why};

/// The timer that wakes the Core when a snoozed row's time comes, and to
/// look for rows untouched for days.
pub(super) const TIMER: usize = 1 << 39;

/// How often rows untouched for days are looked for.
const SWEEP: u64 = 600;

#[derive(Default)]
pub(super) struct List {
    rows: Rows,
    notices: Notices,
    /// How many times each Terminal's agent came to need the person, as
    /// last heard: one more is a notification.
    heard: BTreeMap<u32, u64>,
    started: bool,
    /// The revisions last kept in their files, and last told the windows.
    kept: (u64, u64),
    told: (u64, u64),
    /// The Terminal keys went to, as last looked.
    focus: Option<u32>,
    /// The second rows untouched for days were last looked for.
    swept: u64,
    /// The second the timer is set for.
    armed: Option<u64>,
}

impl List {
    /// What this computer kept, for the Keeper `owner` names.
    pub(super) fn load(owner: restore::Owner) -> List {
        let rows = Rows::load(Rows::path().as_deref(), owner);
        let notices = Notices::load(Notices::path().as_deref(), owner);
        let revisions = (rows.revision(), notices.revision());
        List { rows, notices, kept: revisions, told: revisions, swept: seconds(), ..List::default() }
    }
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
        let about = self.about(&new.workspace, new.terminal);
        self.list.notices.post(new, about, false, seconds());
    }

    /// Marks a row Done: why says who. What the settings do not want, a row
    /// that is not here, and a row whose agent is at work or waits marked
    /// by anything but the person are not marked. Whether it was.
    pub(super) fn mark_done(&mut self, row: Row, why: Why) -> bool {
        if !self.row_here(&row) {
            return false;
        }
        if why == Why::Merged && !crate::settings::current().rings.done_when_merged {
            return false;
        }
        if why != Why::Person && self.going(&row).iter().any(|(going, _)| *going != Going::Rests) {
            return false;
        }
        self.list.rows.put(row, Put::Done, why, seconds())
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
        let of = |id: u32| self.layout.since_of(id).map(|(phase, since)| (going(phase), since));
        match row {
            Row::Terminal(tab) => self.terminals.keys().filter(|&&id| self.layout.tab_of(id) == *tab).filter_map(|&id| of(id)).collect(),
            Row::Workspace(ws) => self.layout.workspaces.iter().filter(|(_, w)| *w == ws).filter_map(|(&id, _)| of(id)).collect(),
        }
    }

    /// The Terminals a Restore opened, each for the one of the Keeper
    /// before that sat there.
    pub(super) fn list_restored(&mut self, opened: &BTreeMap<u32, u32>) {
        self.list.rows.renumber(opened);
        self.list.notices.renumber(opened);
    }

    /// What the Sidebar tells of the list: the rows put away, the
    /// workspaces muted, and the notifications' revision and unread count.
    pub(super) fn with_list(&self, sidebar: layout::Sidebar) -> layout::Sidebar {
        let list = crate::rows::Told::of(&self.list.rows, sidebar.clock);
        let unread = u32::try_from(self.list.notices.unread()).unwrap_or(u32::MAX);
        layout::Sidebar { list, notices: (self.list.notices.revision(), unread), ..sidebar }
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
        }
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
        }
        // What the person looks at, they have seen.
        let focus = self.layout.focused();
        if focus != self.list.focus {
            self.list.focus = focus;
            if let Some(id) = focus.filter(|id| self.terminals.contains_key(id)) {
                self.looked_at(id, now);
            }
        }
        if self.list.notices.unread() > 0 && (self.layout_changed || !changed.is_empty()) {
            let (layout, terminals) = (&self.layout, &self.terminals);
            // An agent's is read once its Terminal is no longer unseen.
            self.list.notices.read_where(|n| {
                matches!(n.kind, Kind::Done | Kind::Asks | Kind::Failed) && n.terminal != 0 && terminals.contains_key(&n.terminal) && !layout.unseen(n.terminal)
            });
        }
        let due = self.list.armed.is_some_and(|at| at <= now);
        if due || !changed.is_empty() {
            self.list.armed = None;
            let rows: Vec<Row> = self.list.rows.marks().map(|(row, _)| row.clone()).collect();
            let going: BTreeMap<Row, Vec<(Going, u64)>> = rows
                .into_iter()
                .map(|row| {
                    let of = self.going(&row);
                    (row, of)
                })
                .collect();
            self.list.rows.wake(now, |row| going.get(row).cloned().unwrap_or_default());
        }
        if now >= self.list.swept + SWEEP {
            self.list.swept = now;
            self.sweep_untouched(now);
        }
        self.keep_list(now);
    }

    /// A notification of what an agent came to, as its Status says now.
    fn agent_notice(&mut self, id: u32) {
        let Some(t) = self.terminals.get(&id) else { return };
        let facts = facts(id, t, &self.layout);
        let (kind, did) = match facts.attention_status() {
            "blocked" if facts.attention_kind() == "permission" => (Kind::Asks, "needs your approval"),
            "blocked" => (Kind::Asks, "asks you"),
            "done" => (Kind::Done, "finished"),
            "error" => (Kind::Failed, "stopped with an error"),
            _ => return,
        };
        let agent = crate::conversations::title(facts.agent());
        let agent = if agent.is_empty() { "An agent" } else { agent };
        let workspace = self.layout.workspaces.get(&id).cloned().unwrap_or_default();
        let body = facts.message.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default().to_owned();
        let new = New::new(kind, format!("{agent} {did}")).body(body).workspace(workspace).terminal(id);
        self.notify(new);
    }

    /// The person came to a Terminal: its rows are touched, and what was
    /// posted of it or of its workspace by another part is read.
    fn looked_at(&mut self, id: u32, now: u64) {
        let tab = self.layout.tab_of(id);
        self.list.rows.touch(Row::Terminal(tab), now);
        let workspace = self.layout.workspaces.get(&id).cloned();
        if let Some(ws) = &workspace {
            self.list.rows.touch(Row::Workspace(ws.clone()), now);
        }
        self.list.notices.read_where(|n| {
            matches!(n.kind, Kind::Checks | Kind::Tasks) && (n.terminal == id || n.terminal == tab || workspace.as_deref().is_some_and(|ws| ws == n.workspace))
        });
    }

    /// Reads what was posted of a row: of its workspace, or of the Terminals
    /// of its tab.
    fn read_row(&mut self, row: &Row) {
        let layout = &self.layout;
        self.list.notices.read_where(|n| match row {
            Row::Workspace(ws) => n.workspace == *ws,
            Row::Terminal(tab) => n.terminal != 0 && layout.tab_of(n.terminal) == *tab,
        });
    }

    /// Marks Done the rows whose agents finished and that nobody looked at
    /// for as many days as the settings say: a task's workspace, or an
    /// agent in a project's own folder.
    fn sweep_untouched(&mut self, now: u64) {
        // What was deleted or closed is forgotten.
        let (projects, terminals) = (&self.projects, &self.terminals);
        self.list.rows.forget(|ws| projects.contains(ws), |id| terminals.contains_key(&id));
        let Some(days) = crate::settings::current().rings.done_after else { return };
        let before = now.saturating_sub(u64::from(days) * 24 * 3600);
        let mut rows: BTreeSet<Row> = self.layout.workspaces.values().filter(|ws| self.projects.facts(ws, &[]).is_ok_and(|f| f.shared)).map(|ws| Row::Workspace(ws.clone())).collect();
        rows.extend(self.terminals.keys().filter(|&&id| self.layout.tab_of(id) == id && self.layout.since_of(id).is_some()).map(|&id| Row::Terminal(id)));
        for row in rows {
            if self.list.rows.mark(&row).is_some() {
                continue;
            }
            let going = self.going(&row);
            let last = going.iter().map(|(_, since)| *since).chain(self.list.rows.touched(&row)).max();
            if last.is_some_and(|last| last < before) && going.iter().all(|(going, _)| *going == Going::Rests) {
                self.list.rows.put(row, Put::Done, Why::Untouched, now);
            }
        }
    }

    /// Keeps what changed in its file, has the windows told, and sets the
    /// timer for the next row whose time comes.
    fn keep_list(&mut self, now: u64) {
        let revisions = (self.list.rows.revision(), self.list.notices.revision());
        if revisions.0 != self.list.kept.0
            && let Some(path) = Rows::path()
        {
            self.list.kept.0 = revisions.0;
            if let Err(reason) = restore::write(&path, &self.list.rows.encode()) {
                eprintln!("moonship: {}: {reason}", path.display());
            }
        }
        if revisions.1 != self.list.kept.1
            && let Some(path) = Notices::path()
        {
            self.list.kept.1 = revisions.1;
            if let Err(reason) = restore::write(&path, &self.list.notices.encode(self.owner)) {
                eprintln!("moonship: {}: {reason}", path.display());
            }
        }
        if revisions != self.list.told {
            self.list.told = revisions;
            self.layout_changed = true;
            self.list.armed = None;
        }
        if self.list.armed.is_none() {
            let snoozed = self.list.rows.marks().filter_map(|(_, mark)| match mark.put {
                Put::Snoozed(until) => Some(until),
                _ => None,
            });
            let next = snoozed.chain([self.list.swept + SWEEP]).min().unwrap_or(now + SWEEP).max(now + 1);
            if self.kq.after(TIMER, Duration::from_secs(next - now)).is_ok() {
                self.list.armed = Some(next);
            }
        }
    }

    /// Answers `Request::List`: what a person does to the rows and to the
    /// notifications, in the words `moonship list` takes.
    pub(super) fn list_request(&mut self, words: &[String]) -> Reply {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let now = seconds();
        let row = |word: &str| Row::parse(word).ok_or_else(|| format!("not a row: {word}; a row is a workspace's id or a Terminal's number"));
        let done = |text: &str| Reply::Text { text: format!("{{\"done\":{text}}}") };
        let result: Result<Reply, String> = (|| {
            Ok(match words.as_slice() {
                ["rows"] => Reply::Text { text: self.list.rows.json() },
                ["notifications"] => Reply::Text { text: self.list.notices.json(crate::notifications::MOST) },
                ["notifications", most] => Reply::Text { text: self.list.notices.json(most.parse().map_err(|_| format!("not a number: {most}"))?) },
                ["done", id, rest @ ..] => {
                    let why = rest.first().map_or(Some(Why::Person), |word| Why::named(word)).ok_or("why is person, merged, untouched or task")?;
                    let row = row(id)?;
                    let marked = self.mark_done(row.clone(), why);
                    // What a person put away they have dealt with.
                    if marked && why == Why::Person {
                        self.read_row(&row);
                    }
                    done(&marked.to_string())
                }
                ["snooze", id, until] => {
                    let row = row(id)?;
                    if !self.row_here(&row) {
                        return Err(format!("no row {id} on this computer"));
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
                    let row = row(id)?;
                    if !matches!(row, Row::Workspace(_)) || !self.row_here(&row) {
                        return Err(format!("no workspace {id} on this computer"));
                    }
                    self.read_row(&row);
                    done(&self.list.rows.put(row, Put::Archived, Why::Person, now).to_string())
                }
                ["restore", id] => done(&self.list.rows.restore(&row(id)?).to_string()),
                ["mute", id, how @ ("on" | "off")] => {
                    if !self.projects.contains(id) {
                        return Err(format!("no workspace {id} on this computer"));
                    }
                    done(&self.list.rows.mute(id, *how == "on").to_string())
                }
                ["notify", rest @ ..] => {
                    let words: Vec<String> = rest.iter().map(|word| (*word).to_owned()).collect();
                    let new = New::from_words(&words).ok_or("notify KIND TITLE [BODY WORKSPACE TERMINAL LINK KEY]; kinds are done, asks, failed, checks and tasks")?;
                    self.notify(new);
                    done("true")
                }
                ["read", "all"] => done(&self.list.notices.read_where(|_| true).to_string()),
                [how @ ("read" | "unread"), number] => {
                    let number = number.parse().map_err(|_| format!("not a number: {number}"))?;
                    done(&self.list.notices.mark(number, *how == "read").to_string())
                }
                _ => return Err("moonship list rows | notifications | done ROW | snooze ROW +SECONDS | archive ROW | restore ROW | mute WORKSPACE on|off | notify KIND TITLE [BODY] | read NUMBER|all | unread NUMBER".into()),
            })
        })();
        // Kept and told as the turn ends.
        result.unwrap_or_else(|reason| Reply::Failed { reason })
    }
}
