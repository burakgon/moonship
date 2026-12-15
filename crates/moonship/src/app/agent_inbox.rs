//! Agent Inbox. Terminal attention and permission-controlled conversations
//! share a view. Only the latter accept a typed reply. Opening or previewing
//! a result never collects it on behalf of the original agent.
mod input;
pub(crate) mod chat;
mod launcher;
mod layout;
mod task;
mod transport;

use super::{
    connection::Connection, multiline::Editor, search::fold, sidebar::Bar, text_field::TextField,
};
use crate::consult::{self, Call, State, Turn};
use crate::wire::Request;
use desktop::window::View;
use transport::{Job, Pending};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    host: usize,
    terminal: u32,
    receipt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Needs,
    Active,
    Results,
}
impl Filter {
    const ALL: [Self; 4] = [Self::All, Self::Needs, Self::Active, Self::Results];
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Needs => "Needs you",
            Self::Active => "Live",
            Self::Results => "Results",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Close,
    Back,
    Search,
    Clear,
    Refresh,
    Filter(Filter),
    Row(usize),
    History,
    Related(usize),
    Visit,
    Dismiss,
    Discard,
    Send,
    Copy,
    CopyDraft,
    Answer,
    Cancel,
    Confirm,
    Keep,
    Resume,
    Parent,
    Help,
    NewTab,
    NewTask,
    Seed(usize),
    Write,
    Provider(usize),
    Providers,
    PickModel,
    PickEffort,
    Pick(usize),
    PickBack,
    TabMode,
    ReadOnly,
    AllowEdits,
    Submit,
    RetryTask,
    Choose(crate::agents::Agent),
    Other,
    ReloadApps,
    BrowserSwitch,
    ReviewSwitch,
    QuestionSwitch,
    CopyMcp,
    StartTab,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Activity {
    Form,
    Approval,
    Auth,
    Error,
    Attention,
    InProgress,
    Idle,
    Saved,
    Finished,
    Turn(State),
}
impl Activity {
    fn group(self) -> Filter {
        use Activity::*;
        match self {
            Turn(State::NeedsInput | State::Paused | State::Failed)
            | Form
            | Approval
            | Auth
            | Error
            | Attention
            | Saved => Filter::Needs,
            Idle | InProgress | Turn(State::Running | State::Queued | State::Stopping) => {
                Filter::Active
            }
            Finished | Turn(_) => Filter::Results,
        }
    }
    fn label(self) -> &'static str {
        use Activity::*;
        match self {
            Approval => "Approval",
            Auth => "Sign in",
            Form => "Question",
            Error | Turn(State::Failed) => "Failed",
            Turn(State::NeedsInput) => "Reply",
            Turn(State::Paused) => "Paused",
            Turn(State::Stopping) => "Stopping",
            Turn(State::Queued) => "Queued",
            Turn(State::Clarified) => "Replied",
            Turn(State::Cancelled) => "Cancelled",
            InProgress | Turn(State::Running) => "Working",
            Finished | Turn(State::Answered) => "Done",
            Attention => "Waiting",
            Idle => "Ready",
            Saved => "Draft",
        }
    }
    fn color(self) -> &'static str {
        match self {
            Self::Error | Self::Turn(State::Failed) => "error",
            Self::Idle | Self::Turn(State::Cancelled) => "idle",
            _ => match self.group() {
                Filter::Needs => "blocked",
                Filter::Results => "done",
                _ => "working",
            },
        }
    }
}

fn single(s: &str) -> String {
    clean(s).split_whitespace().collect::<Vec<_>>().join(" ")
}
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| {
            (!c.is_control() || matches!(*c, '\n' | '\t'))
                && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .collect()
}
fn agent_name(s: &str) -> String {
    crate::agents::Agent::named(s).map_or_else(|| single(s), |a| a.title().to_owned())
}
#[derive(Clone, PartialEq, Eq)]
struct Entry {
    key: Key,
    name: String,
    title: String,
    summary: String,
    folder: String,
    activity: Activity,
    inferred: bool,
    alive: bool,
    questions: u32,
    revision: u64,
    working: bool,
    turn: Option<Turn>,
}
impl Entry {
    fn origin(&self, host: &Host) -> String {
        let computer = host.name();
        let mut parts = vec![computer, format!("#{}", self.key.terminal)];
        if !self.folder.is_empty() {
            parts.push(self.folder.clone());
        }
        parts.join("  ·  ")
    }
    fn label(&self) -> String {
        if self.inferred {
            format!("Likely {}", self.activity.label().to_ascii_lowercase())
        } else if self.activity == Activity::Form && self.questions > 1 {
            format!("{} questions", self.questions)
        } else if self.activity == Activity::Turn(State::Answered)
            && self.turn.as_ref().is_some_and(|t| t.unread)
        {
            "Ready".to_owned()
        } else {
            self.activity.label().to_owned()
        }
    }
}

struct Host {
    route: Connection,
    epoch: u64,
    present: bool,
    revision: Option<u64>,
    requested: u64,
    loading: Option<Pending>,
    turns: Vec<Turn>,
    issue: Option<&'static str>,
    programs: Vec<Entry>,
    live: Vec<u32>,
    activity: Option<u64>,
}
impl Host {
    fn name(&self) -> String {
        if self.route.remote() {
            self.route.name().to_owned()
        } else {
            "This computer".to_owned()
        }
    }
    fn ready(&self) -> bool {
        self.present
            && !self.route.retired()
            && !self.route.stale()
            && self.route.interruptions() == self.epoch
    }
    fn update_activity(&mut self, bar: &Bar, index: usize) -> bool {
        let revision = bar.activity_revision();
        if self.activity == Some(revision) {
            return false;
        }
        self.activity = Some(revision);
        let live = bar
            .ids()
            .into_iter()
            .filter(|&id| bar.terminal_facts(id).is_none_or(|f| f.exited.is_none()))
            .collect::<Vec<_>>();
        let programs = Self::terminals(bar, index, &live);
        if self.programs == programs && self.live == live {
            return false;
        }
        self.programs = programs;
        self.live = live;
        true
    }
    fn entries(&self, index: usize) -> Vec<Entry> {
        let mut rows = Vec::new();
        // The first overview replaces provisional terminal notices with the
        // corresponding receipts and ranks questions ahead of results. Publishing
        // both lists a frame apart could put a different agent under the pointer.
        // Only wait for this computer. Later refreshes keep the last good list.
        if !self.present
            || self.revision.is_none() && self.turns.is_empty() && self.loading.is_some()
        {
            return rows;
        }
        for turn in &self.turns {
            let q = &turn.question;
            let title = single(&q.text);
            let answer = single(&turn.answer);
            let activity = Activity::Turn(turn.state);
            let folder = std::path::Path::new(&q.cwd)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let name = agent_name(&q.agent);
            let summary = if answer.is_empty() {
                let task = if q.task { "Task" } else { "Ask" };
                format!("{name}  ·  {task} from #{}", q.parent)
            } else {
                answer
            };
            rows.push(Entry {
                key: Key {
                    host: index,
                    terminal: turn.terminal,
                    receipt: turn.id.clone(),
                },
                name,
                title,
                summary,
                folder,
                activity,
                inferred: false,
                alive: self.live.contains(&turn.terminal),
                questions: 0,
                revision: 0,
                working: turn.state == State::Running,
                turn: Some(turn.clone()),
            });
        }
        for p in &self.programs {
            if p.alive && !self.turns.iter().any(|t| t.terminal == p.key.terminal) {
                rows.push(p.clone());
            }
        }
        rows
    }
    fn terminals(bar: &Bar, index: usize, live: &[u32]) -> Vec<Entry> {
        live.iter()
            .filter_map(|&id| {
                let f = bar.terminal_facts(id)?;
                let kind = f.attention_kind();
                let status = f.attention_status();
                let activity = match (status, kind) {
                    ("blocked", "question") => Activity::Form,
                    ("blocked", "permission") => Activity::Approval,
                    ("blocked", "auth") => Activity::Auth,
                    ("blocked", _) => Activity::Attention,
                    ("working", _) => Activity::InProgress,
                    ("error", _) => Activity::Error,
                    ("done", _) => Activity::Finished,
                    ("idle", _) if !f.app.is_empty() && !f.conversation => Activity::Idle,
                    _ if f.conversation => Activity::Finished,
                    _ => return None,
                };
                let title = single(&bar.name(id));
                let name = if f.app.is_empty() {
                    "Terminal".into()
                } else {
                    agent_name(&f.app)
                };
                let summary = if f.questions > 0 {
                    if f.status == "working" {
                        format!("{name} is still working. Answer in its Terminal.")
                    } else {
                        format!("Answer in the {name} Terminal.")
                    }
                } else if !f.message.trim().is_empty() {
                    single(&f.message)
                } else if f.conversation {
                    format!("Open the {name} conversation.")
                } else {
                    format!("{name}  ·  Interactive Terminal")
                };
                Some(Entry {
                    key: Key {
                        host: index,
                        terminal: id,
                        receipt: String::new(),
                    },
                    name,
                    title,
                    summary,
                    folder: bar.folder_label(id),
                    activity,
                    inferred: f.inferred,
                    alive: true,
                    questions: f.questions,
                    revision: f.question_revision,
                    working: status == "working" || f.status == "working",
                    turn: None,
                })
            })
            .collect()
    }
}

struct Detail {
    item: Entry,
    epoch: u64,
    full: Option<Turn>,
    // Only a verified reply can advance its own open detail. A second client
    // or a program on this terminal cannot take over a local draft.
    follow: Option<String>,
    history: Vec<Turn>,
    fetching_history: Option<Pending>,
    expanded: bool,
    loading: Option<Pending>,
    offset: f64,
    confirm: bool,
    lines: std::cell::RefCell<layout::Body>,
}
struct Draft {
    key: Key,
    // Keep a short preview if an answer on another device retires this
    // receipt. Never bind a draft to its replacement on the same terminal.
    source: Entry,
    editor: Editor,
    retry: Option<(String, String)>,
}

pub enum Outcome {
    Stay,
    Close,
    Visit(Connection, u32),
    Start,
}

pub struct Inbox {
    pub visible: bool,
    hosts: Vec<Host>,
    entries: Vec<Entry>,
    filter: Filter,
    query: TextField,
    selection: Option<Key>,
    scroll: f64,
    detail: Option<Detail>,
    drafts: Vec<Draft>,
    sending: Option<(Key, Pending)>,
    hover: Option<Action>,
    pressed: Option<Action>,
    notice: Option<String>,
    source: Option<launcher::Source>,
    awaiting_source: Option<launcher::AwaitingSource>,
    launcher: Option<launcher::Launcher>,
    tasks: Vec<task::Task>,
    composing: Option<usize>,
    /// A new task or tab was asked for outside this page.
    direct: bool,
    opened: Option<u32>,
    help: bool,
    help_scroll: f64,
}

impl Inbox {
    pub fn new() -> Self {
        Self {
            visible: true,
            hosts: vec![],
            entries: vec![],
            filter: Filter::All,
            query: TextField::new(String::new(), false),
            selection: None,
            scroll: 0.,
            detail: None,
            drafts: vec![],
            sending: None,
            hover: None,
            pressed: None,
            notice: None,
            source: None,
            awaiting_source: None,
            launcher: None,
            tasks: vec![],
            composing: None,
            direct: false,
            opened: None,
            help: false,
            help_scroll: 0.,
        }
    }
    pub fn reopen(&mut self) {
        self.visible = true;
        self.hover = None;
        self.pressed = None;
        self.help = false;
        self.source = None;
        self.awaiting_source = None;
        self.composing = None;
        self.direct = false;
        self.launcher = None;
        self.detail = None;
        self.query = TextField::new(String::new(), false);
        self.filter = Filter::All;
        self.scroll = 0.;
        self.selection = None;
        self.refresh();
    }
    pub fn started_elsewhere(&mut self) {
        self.direct = true;
    }
    /// The page in front was opened from elsewhere, so Escape returns
    /// there. The list is only a step for those who came through it.
    fn direct(&self) -> bool {
        self.direct && (self.composing.is_some() || self.launcher.is_some())
    }
    pub fn ticking(&self) -> bool {
        self.visible || self.sending.is_some() || self.tasks.iter().any(task::Task::busy)
    }
    pub fn retain_drafts(&self) -> bool {
        self.tasks.iter().any(task::Task::keep)
            || self.sending.is_some()
            || self.drafts.iter().any(|d| !d.editor.field.value.is_empty())
    }
    fn refresh(&mut self) {
        for h in &mut self.hosts {
            h.revision = None;
        }
    }
    pub fn sync(&mut self, view: View, sources: &[(&Connection, &Bar)]) {
        self.update_tasks(view, sources);
        self.update_launcher(view, sources);
        for h in &mut self.hosts {
            h.present = false;
        }
        let mut dirty = false;
        for &(route, bar) in sources {
            if route.retired() || route.stale() {
                continue;
            }
            let index = self
                .hosts
                .iter()
                .position(|h| h.route.same(route))
                .unwrap_or_else(|| {
                    self.hosts.push(Host {
                        route: route.clone(),
                        present: true,
                        epoch: route.interruptions(),
                        revision: None,
                        requested: 0,
                        loading: None,
                        turns: vec![],
                        issue: None,
                        programs: vec![],
                        live: vec![],
                        activity: None,
                    });
                    self.hosts.len() - 1
                });
            let h = &mut self.hosts[index];
            h.present = true;
            if route.interruptions() != h.epoch {
                h.epoch = route.interruptions();
                h.activity = None;
                h.revision = None;
                h.loading = None;
                h.turns.clear();
                h.issue = None;
                dirty = true;
            }
            dirty |= h.update_activity(bar, index);
            if let Some(result) = h.loading.as_ref().and_then(Pending::take) {
                h.loading = None;
                h.revision = Some(h.requested);
                match result {
                    Ok(turns) => {
                        h.turns = turns;
                        h.issue = None;
                    }
                    Err(error) => {
                        h.turns.clear();
                        h.issue = Some(error);
                    }
                }
                dirty = true;
            }
            let revision = bar.inbox_revision();
            if h.revision != Some(revision) && h.loading.is_none() {
                h.requested = revision;
                // With no conversation, avoid probing an older computer.
                if revision == 0 {
                    h.turns.clear();
                    h.issue = None;
                    h.revision = Some(0);
                } else {
                    h.loading = Some(Pending::start(view, route, Job::Overview));
                }
                dirty = true;
            }
        }
        for h in &mut self.hosts {
            if !h.present && (h.activity.is_some() || h.revision.is_some() || h.loading.is_some()) {
                h.revision = None;
                h.loading = None;
                h.turns.clear();
                h.programs.clear();
                h.live.clear();
                h.activity = None;
                dirty = true;
            }
        }
        if dirty {
            let mut entries = self
                .hosts
                .iter()
                .enumerate()
                .flat_map(|(i, h)| h.entries(i))
                .collect::<Vec<_>>();
            for draft in &self.drafts {
                if !draft.editor.field.value.is_empty()
                    && !entries.iter().any(|e| e.key == draft.key)
                    && self.sending.as_ref().is_none_or(|(k, _)| *k != draft.key)
                {
                    let mut item = draft.source.clone();
                    item.activity = Activity::Saved;
                    item.alive = false;
                    item.summary = "No longer waiting here. Copy your draft or discard it.".into();
                    entries.push(item);
                }
            }
            entries.sort_by_key(|e| match e.activity.group() {
                Filter::Needs => 0,
                Filter::Results if e.turn.as_ref().is_some_and(|t| t.unread) => 1,
                Filter::Active => 2,
                _ => 3,
            });
            if self.entries != entries {
                // Do not lose a click to another terminal's status update. A row
                // may move, but pressing it must never select a different task.
                if let Some(Action::Row(i) | Action::Related(i)) = self.pressed
                    && self.entries.get(i).map(|e| &e.key) != entries.get(i).map(|e| &e.key)
                {
                    self.pressed = None;
                }
                self.entries = entries;
                self.hover = None;
                let filtered = self.filtered();
                if !filtered
                    .iter()
                    .any(|&i| self.selection.as_ref() == Some(&self.entries[i].key))
                {
                    self.select(filtered.first().copied());
                    self.scroll = 0.;
                }
            }
            view.request_frame();
        }
        if let Some(d) = &mut self.detail {
            if let Some(result) = d.fetching_history.as_ref().and_then(Pending::take) {
                d.fetching_history = None;
                let host = &self.hosts[d.item.key.host];
                if host.ready() && host.epoch == d.epoch {
                    match result {
                        Ok(mut turns) => {
                            let current = d.item.turn.as_ref().map_or(0, |t| t.number);
                            // The selected receipt stays authoritative. Later messages,
                            // even on the same terminal, cannot become its reply target.
                            turns.retain(|t| {
                                t.terminal == d.item.key.terminal
                                    && t.number < current
                                    && t.id != d.item.key.receipt
                            });
                            turns.sort_by_key(|t| std::cmp::Reverse(t.number));
                            d.history = turns;
                            if d.history.is_empty() {
                                d.expanded = false;
                                self.notice = Some("Earlier messages are unavailable".to_string());
                            }
                        }
                        Err(error) => {
                            self.notice = Some(error.into());
                            d.expanded = false;
                        }
                    }
                }
                view.request_frame();
            }
            if let Some(result) = d.loading.as_ref().and_then(Pending::take) {
                d.loading = None;
                match result {
                    Ok(mut turns) => d.full = turns.pop().filter(|t| t.id == d.item.key.receipt),
                    Err(error) => self.notice = Some(error.to_string()),
                }
                view.request_frame();
            }
            if let Some(entry) = self.entries.iter().find(|e| e.key == d.item.key)
                && d.item != *entry
            {
                if entry.turn.is_some()
                    && entry.activity != Activity::Saved
                    && d.item.activity != entry.activity
                    && self.hosts[entry.key.host].epoch == d.epoch
                {
                    d.full = None;
                    d.loading = Some(Pending::start(
                        view,
                        &self.hosts[entry.key.host].route,
                        Job::Read(entry.key.receipt.clone()),
                    ));
                }
                if entry.activity != d.item.activity {
                    d.offset = 0.;
                }
                d.item = entry.clone();
                d.confirm = false;
                self.pressed = None;
                view.request_frame();
            }
        }
        if let Some((key, task)) = &self.sending
            && let Some(done) = task.take()
        {
            let key = key.clone();
            let replying = task.replying;
            self.sending = None;
            match done {
                Ok(turns) if replying && !self.acknowledged(&key, &turns) => {
                    self.notice =
                        Some("Reply unconfirmed. Check the conversation before retrying.".into());
                }
                Ok(turns) => {
                    if replying {
                        self.drafts.retain(|d| d.key != key);
                    }
                    if let Some(d) = &mut self.detail
                        && d.item.key == key
                    {
                        if replying {
                            d.follow = Some(turns[0].id.clone());
                            d.confirm = false;
                        } else {
                            self.detail = None;
                        }
                        self.notice = Some(if replying { "Reply sent" } else { "Updated" }.into());
                    }
                }
                Err(error) => {
                    self.notice = Some(error.into());
                }
            }
            // Either the Sidebar notice or the acknowledgement can arrive first.
            self.hosts[key.host].revision = None;
            self.pressed = None;
            view.waker().wake();
            view.request_frame();
        }
        if let Some(d) = self.detail.as_ref()
            && let Some(receipt) = &d.follow
            && self.visible
            && self.hosts[d.item.key.host].epoch == d.epoch
            && let Some(i) = self.entries.iter().position(|e| {
                e.key.host == d.item.key.host
                    && e.key.terminal == d.item.key.terminal
                    && e.key.receipt == *receipt
            })
        {
            self.open(view, i);
            self.pressed = None;
        }
    }

    fn acknowledged(&self, key: &Key, turns: &[Turn]) -> bool {
        let [next] = turns else { return false };
        self.drafts
            .iter()
            .find(|d| &d.key == key)
            .and_then(|d| d.source.turn.as_ref())
            .is_some_and(|t| {
                let q = &t.question;
                let a = &next.question;
                next.terminal == key.terminal
                    && next.number > t.number
                    && next.depth == t.depth
                    && a.agent == q.agent
                    && a.model == q.model
                    && a.task == q.task
                    && a.cwd == q.cwd
            })
    }

    fn filtered(&self) -> Vec<usize> {
        let q = fold(&self.query.value);
        let words = q.split_whitespace().collect::<Vec<_>>();
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                if self.filter != Filter::All && e.activity.group() != self.filter {
                    return None;
                }
                if !words.is_empty() {
                    let s = fold(&format!(
                        "{} {} {} {} {} {}",
                        e.title,
                        e.name,
                        e.summary,
                        e.origin(&self.hosts[e.key.host]),
                        e.label(),
                        e.activity.group().label()
                    ));
                    if !words.iter().all(|w| s.contains(w)) {
                        return None;
                    }
                }
                Some(i)
            })
            .collect()
    }
    fn select(&mut self, index: Option<usize>) {
        self.selection = index
            .and_then(|i| self.entries.get(i))
            .map(|e| e.key.clone());
    }
    fn edited(&mut self) {
        self.select(self.filtered().first().copied());
        self.scroll = 0.;
        self.hover = None;
        self.pressed = None;
        self.notice = None;
    }
    fn draft(&self) -> Option<&Draft> {
        let key = &self.detail.as_ref()?.item.key;
        self.drafts.iter().find(|d| &d.key == key)
    }
    fn draft_mut(&mut self) -> Option<&mut Draft> {
        let key = &self.detail.as_ref()?.item.key;
        self.drafts.iter_mut().find(|d| &d.key == key)
    }
    fn current(&self) -> bool {
        let Some(d) = &self.detail else {
            return false;
        };
        let h = &self.hosts[d.item.key.host];
        h.ready()
            && d.item.activity != Activity::Saved
            && d.follow.is_none()
            && h.epoch == d.epoch
            && self.entries.iter().any(|e| e.key == d.item.key)
            && (d.item.turn.is_none() || h.loading.is_none() && h.issue.is_none())
    }
    fn waiting(&self) -> bool {
        self.detail.as_ref().is_some_and(|d| {
            d.follow.is_none()
                && d.item.activity == Activity::Turn(State::NeedsInput)
                && d.full
                    .as_ref()
                    .is_some_and(|t| t.state == State::NeedsInput && t.id == d.item.key.receipt)
        })
    }
    fn has_draft(&self) -> bool {
        self.draft()
            .is_some_and(|d| !d.editor.field.value.is_empty())
    }
    fn can_reply(&self) -> bool {
        self.detail.as_ref().is_some_and(|d| !d.confirm) && (self.waiting() || self.has_draft())
    }
    fn reply_target(&self) -> bool {
        self.waiting()
            && self.current()
            && self.detail.as_ref().is_some_and(|d| {
                let h = &self.hosts[d.item.key.host];
                d.item.alive
                    && d.full
                        .as_ref()
                        .is_some_and(|t| h.live.contains(&t.question.parent))
            })
    }
    fn ready_to_send(&self) -> bool {
        self.sending.is_none()
            && self.can_reply()
            && self.reply_target()
            && self.draft().is_some_and(|d| {
                !d.editor.field.value.trim().is_empty() && d.editor.field.composing.is_empty()
            })
    }
    fn open(&mut self, view: View, i: usize) {
        let Some(entry) = self.entries.get(i).cloned() else {
            return;
        };
        let host = &self.hosts[entry.key.host];
        let saved = entry.activity == Activity::Saved;
        if !host.ready() && !saved {
            return;
        }
        let loading = entry
            .turn
            .as_ref()
            .filter(|_| !saved)
            .map(|t| Pending::start(view, &host.route, Job::Read(t.id.clone())));
        self.drafts.retain(|d| !d.editor.field.value.is_empty());
        if entry.turn.is_some() && !self.drafts.iter().any(|d| d.key == entry.key) {
            self.drafts.push(Draft {
                key: entry.key.clone(),
                source: entry.clone(),
                editor: Editor::new(String::new()),
                retry: None,
            });
        }
        self.detail = Some(Detail {
            item: entry,
            epoch: host.epoch,
            loading,
            full: None,
            follow: None,
            history: vec![],
            fetching_history: None,
            expanded: false,
            offset: 0.,
            confirm: false,
            lines: Default::default(),
        });
        self.select(Some(i));
        self.notice = None;
        self.query.clear_composing();
    }

    fn mutate(&mut self, view: View, a: Action) {
        if self.sending.is_some() || !self.current() {
            return;
        }
        let Some(d) = &self.detail else {
            return;
        };
        let key = d.item.key.clone();
        let request = match a {
            Action::Dismiss if d.item.questions > 0 && d.item.revision != 0 => {
                Request::DismissQuestions {
                    id: key.terminal,
                    revision: d.item.revision,
                }
            }
            Action::Send if self.ready_to_send() => {
                let parent = d.full.as_ref().unwrap().question.parent;
                let draft = self.draft_mut().unwrap();
                let text = draft.editor.field.value.clone();
                let token = if let Some((old, k)) = &draft.retry
                    && &text == old
                {
                    k.clone()
                } else {
                    let Ok(token) = consult::receipt() else {
                        self.notice = Some("Could not create a reply id".into());
                        return;
                    };
                    draft.retry = Some((text.clone(), token.clone()));
                    token
                };
                Request::Consult(Call::HumanReply {
                    parent,
                    id: key.receipt.clone(),
                    text,
                    key: token,
                })
            }
            Action::Confirm
                if d.confirm
                    && let Some(turn) = &d.full
                    && turn.open() =>
            {
                Request::Consult(Call::Cancel {
                    parent: turn.question.parent,
                    id: turn.id.clone(),
                    queued_only: matches!(turn.state, State::Queued | State::Paused),
                })
            }
            Action::Resume
                if let Some(turn) = &d.full
                    && turn.state == State::Paused =>
            {
                Request::Consult(Call::Resume {
                    parent: turn.question.parent,
                    id: turn.id.clone(),
                })
            }
            _ => return,
        };
        let route = &self.hosts[key.host].route;
        self.notice = None;
        self.sending = Some((key, Pending::start(view, route, Job::Change(Box::new(request)))));
    }
    fn act(&mut self, view: View, a: Action) -> Outcome {
        use Action::*;
        self.hover = None;
        self.pressed = None;
        match a {
            Close => {
                self.launcher = None;
                return Outcome::Close;
            }
            NewTask => {
                self.direct = false;
                self.new_task(view)
            }
            Submit => return Outcome::Start,
            Seed(_) | Providers | Provider(_) | PickModel | PickEffort | Pick(_) | TabMode
            | ReadOnly | AllowEdits | RetryTask | PickBack => {
                if let Some(task) = self.task_mut() {
                    task.action(view, a);
                }
            }
            NewTab => {
                self.direct = false;
                self.launch(view)
            }
            Choose(_) | Other | ReloadApps | BrowserSwitch | ReviewSwitch | QuestionSwitch
            | CopyMcp | StartTab => self.launch_action(view, a),
            Back => {
                self.composing = None;
                self.launcher = None;
                self.detail = None;
                self.help = false;
                self.notice = None;
            }
            Help => {
                self.composing = None;
                self.detail = None;
                self.help = true;
                self.help_scroll = 0.;
                self.notice = None;
            }
            Clear => {
                self.query = TextField::new(String::new(), false);
                self.edited();
            }
            Filter(f) => {
                self.filter = f;
                self.edited();
            }
            History if self.current() => {
                if let Some(d) = &mut self.detail {
                    d.expanded = !d.expanded;
                    d.offset = 0.;
                    self.notice = None;
                    if d.expanded && d.history.is_empty() && d.fetching_history.is_none() {
                        d.fetching_history = Some(Pending::start(
                            view,
                            &self.hosts[d.item.key.host].route,
                            Job::History(d.item.key.receipt.clone()),
                        ));
                    }
                }
            }
            Row(i) | Related(i) => {
                self.composing = None;
                self.help = false;
                self.launcher = None;
                self.open(view, i)
            }
            Refresh => {
                self.refresh();
                self.notice = None;
                if let Some(d) = &mut self.detail
                    && d.item.turn.is_some()
                    && d.item.activity != Activity::Saved
                    && self.hosts[d.item.key.host].epoch == d.epoch
                    && self.hosts[d.item.key.host].ready()
                {
                    d.loading = Some(Pending::start(
                        view,
                        &self.hosts[d.item.key.host].route,
                        Job::Read(d.item.key.receipt.clone()),
                    ));
                }
                view.waker().wake();
            }
            Visit | Parent if self.current() => {
                let i = &self.detail.as_ref().unwrap().item;
                let id = if a == Parent
                    && let Some(t) = &i.turn
                {
                    t.question.parent
                } else {
                    i.key.terminal
                };
                if id != 0 && self.hosts[i.key.host].live.contains(&id) {
                    return Outcome::Visit(self.hosts[i.key.host].route.clone(), id);
                }
            }
            CopyDraft => {
                if let Some(d) = self.task() {
                    self.notice = Some(
                        if view.set_pasteboard_text(&d.editor.field.value).is_ok() {
                            "Draft copied"
                        } else {
                            "Could not copy"
                        }
                        .into(),
                    );
                } else if let Some(d) = self.draft() {
                    self.notice = Some(
                        if view.set_pasteboard_text(&d.editor.field.value).is_ok() {
                            "Draft copied"
                        } else {
                            "Could not copy"
                        }
                        .into(),
                    );
                }
            }
            Copy => {
                if let Some(t) = self.detail.as_ref().and_then(|d| d.full.as_ref()) {
                    self.notice = Some(
                        if view
                            .set_pasteboard_text(if t.answer.is_empty() {
                                &t.question.text
                            } else {
                                &t.answer
                            })
                            .is_ok()
                        {
                            "Copied"
                        } else {
                            "Could not copy"
                        }
                        .into(),
                    );
                }
            }
            Cancel | Keep => {
                if let Some(d) = &mut self.detail {
                    d.confirm = a == Cancel;
                    self.notice = None;
                }
            }
            Discard if self.sending.is_none() && !self.waiting() && self.has_draft() => {
                if let Some(d) = self.detail.take() {
                    self.drafts.retain(|draft| draft.key != d.item.key);
                    self.entries
                        .retain(|e| e.activity != Activity::Saved || e.key != d.item.key);
                    self.edited();
                }
            }
            Dismiss | Send | Confirm | Resume => self.mutate(view, a),
            _ => {}
        }
        Outcome::Stay
    }
}
