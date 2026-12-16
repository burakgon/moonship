//! One conversation per managed pane. The console remains accessible for
//! the same helper. A hidden pane neither polls nor owns a worker thread.
mod input;
mod scene;
mod transport;

use crate::app::{
    card::Paint,
    connection::Connection,
    multiline::Editor,
    sidebar::{Bar, Rect, Shown},
    text_field::TextField,
    theme::Theme,
};
use crate::consult::{self, Call, State, Turn};
use crate::wire::Request;
use desktop::window::View;
use scene::Scene;
use std::cell::RefCell;
use transport::{Job, Pending};

#[derive(Default)]
pub(crate) struct Chats {
    hosts: Vec<Host>,
}

struct Host {
    route: Connection,
    stamp: Option<(u64, u64)>,
    received: Option<(u64, u64)>,
    overview: Option<Pending>,
    index: Vec<Turn>,
    threads: Vec<Thread>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Terminal,
    Show,
    Send,
    Mode,
    Latest,
    Refresh,
    Review,
    Keep,
    Accept,
    Find,
    Next,
    Back,
    CloseSearch,
    Copy(usize),
    Stop(usize),
    Cancel(usize),
    Resume(usize),
}

struct Thread {
    terminal: u32,
    console: bool,
    turns: Vec<Turn>,
    /// Only changes for this helper invalidate a full history.
    seen: Vec<(String, State)>,
    read: Option<Pending>,
    send: Option<Pending>,
    editor: Editor,
    /// Binds a draft to the receipt and mode it was composed for.
    anchor: Option<(String, bool)>,
    sent: Option<(String, bool)>,
    edits: bool,
    reading: Option<scene::Position>,
    hover: Option<Action>,
    pressed: Option<Action>,
    confirm: Option<(String, State)>,
    warning: Option<&'static str>,
    retry: bool,
    refreshing: bool,
    copied: Option<usize>,
    transcript: RefCell<scene::Transcript>,
    search: Option<TextField>,
    match_index: usize,
}

impl Thread {
    fn new(terminal: u32, console: bool) -> Self {
        Self {
            terminal,
            console,
            turns: vec![],
            seen: vec![],
            read: None,
            send: None,
            editor: Editor::new(String::new()),
            anchor: None,
            sent: None,
            edits: false,
            reading: None,
            hover: None,
            pressed: None,
            confirm: None,
            warning: None,
            retry: false,
            refreshing: false,
            copied: None,
            transcript: RefCell::default(),
            search: None,
            match_index: 0,
        }
    }
    fn waiting(&self) -> Option<&Turn> {
        self.turns.iter().find(|t| t.state == State::NeedsInput)
    }
    fn base(&self) -> Option<&Turn> {
        self.waiting().or_else(|| self.turns.last())
    }
    fn stale(&self) -> bool {
        if self.anchor.is_none() {
            // A draft begun while the history was loading was never bound
            // to a question. Review it once the actual question arrives.
            return self.base().is_some() && !self.editor.field.value.is_empty();
        }
        self.anchor.as_ref().is_some_and(|(id, reply)| {
            self.base()
                .is_none_or(|t| t.id != *id || (t.state == State::NeedsInput) != *reply)
        })
    }
    fn bind(&mut self) {
        self.anchor = self.base().map(|t| (t.id.clone(), t.state == State::NeedsInput));
    }
    fn clear(&mut self) {
        self.editor = Editor::new(String::new());
        self.anchor = None;
        self.sent = None;
        self.warning = None;
        self.edits = false;
    }
    fn can_send(&self) -> bool {
        self.send.is_none()
            && self.read.is_none()
            && !self.refreshing
            && !self.retry
            && !self.stale()
            && self.base().is_some()
            && !self.editor.field.value.trim().is_empty()
            && self.editor.field.composing.is_empty()
            && (self.waiting().is_some() || !self.turns.iter().any(|t| t.state == State::Paused))
    }
    fn submit(&mut self, view: View, route: &Connection) {
        if !self.can_send() || route.stale() || route.retired() {
            return;
        }
        let Ok(key) = consult::receipt() else {
            self.warning = Some("Couldn’t prepare this message");
            return;
        };
        let base = self.base().unwrap();
        let parent = base.question.parent;
        let id = base.id.clone();
        let text = self.editor.field.value.clone();
        let task = if base.state == State::NeedsInput {
            base.question.task
        } else {
            self.edits
        };
        let call = if base.state == State::NeedsInput {
            Call::HumanReply {
                parent,
                id,
                text,
                key: key.clone(),
            }
        } else {
            Call::Continue {
                parent,
                id,
                task,
                text,
                key: key.clone(),
            }
        };
        self.sent = Some((key, task));
        self.change(view, route, call);
    }
    fn change(&mut self, view: View, route: &Connection, call: Call) {
        if self.send.is_some() || route.stale() || route.retired() {
            return;
        }
        self.confirm = None;
        self.warning = None;
        self.send = Some(Pending::start(
            view,
            route,
            Job::Change(Box::new(Request::Consult(call))),
        ));
        self.reading = None;
    }
    fn delivered(&self, t: &Turn) -> bool {
        self.sent.as_ref().is_some_and(|(key, task)| {
            t.user
                && t.terminal == self.terminal
                && t.question.key == *key
                && t.question.task == *task
                && t.question.text == self.editor.field.value
                && self.base().is_some_and(|b| b.question.parent == t.question.parent)
        })
    }
    fn fail(&mut self, error: &'static str) {
        self.warning = Some(error);
        self.retry = true;
        self.refreshing = false;
    }
    fn poll(&mut self, view: View) -> bool {
        let mut refresh = false;
        if let Some(result) = self.send.as_ref().and_then(Pending::take) {
            self.send = None;
            match result {
                Ok(v) if matches!(v.as_slice(),[t] if self.delivered(t)) => {
                    self.clear();
                    refresh = true;
                }
                Ok(v) if self.sent.is_none() && matches!(v.as_slice(),[t] if t.terminal==self.terminal) => {
                    refresh = true;
                }
                Ok(_) => self.fail("Delivery unconfirmed. Check the conversation before retrying."),
                Err(e) => self.fail(e),
            }
            if refresh {
                self.seen.clear();
                self.refreshing = true;
            }
            view.request_frame();
        }
        if let Some(result) = self.read.as_ref().and_then(Pending::take) {
            self.read = None;
            match result {
                Ok(v)
                    if v.first().is_some_and(|first| {
                        first.question.parent != 0
                            && v.iter().all(|t| {
                                t.terminal == self.terminal
                                    && t.question.parent == first.question.parent
                                    && !t.id.is_empty()
                            })
                    }) =>
                {
                    if v.iter().any(|t| self.delivered(t)) {
                        self.retry = false;
                        self.clear();
                    }
                    self.refreshing = false;
                    self.turns = v;
                    self.transcript.get_mut().reset();
                    self.pressed = None;
                    if self.confirm.as_ref().is_some_and(|(id, state)| {
                        !self.turns.iter().any(|t| t.id == *id && t.state == *state && t.open())
                    }) {
                        self.confirm = None;
                    }
                }
                Ok(_) => self.fail("Couldn’t verify this conversation."),
                Err(e) => self.fail(e),
            }
            view.request_frame();
        }
        refresh
    }
}

impl Host {
    fn sync(&mut self, view: View, bar: &Bar) {
        let stamp = (bar.inbox_revision(), self.route.interruptions());
        let mut active = false;
        for pane in bar.panes().iter().filter(|s| bar.conversation(s.id)) {
            active = true;
            if !self.threads.iter().any(|t| t.terminal == pane.id) {
                // A helper card can be opened in the middle of a terminal
                // draft or a chain of linked delegations. Preserve that
                // editor. A conversation tab opens in the native reader.
                self.threads.push(Thread::new(pane.id, bar.parent(pane.id).is_some()));
            }
        }
        if self.route.stale()
            || self.route.retired()
            || !active && (self.stamp == Some(stamp) || !bar.has_project_chats())
        {
            return;
        }
        if self.stamp != Some(stamp) && self.overview.is_none() {
            self.stamp = Some(stamp);
            self.overview = Some(Pending::start(view, &self.route, Job::Overview));
        }
        if self.overview.is_some() {
            return;
        }
        for thread in &mut self.threads {
            if thread.read.is_some()
                || thread.send.is_some()
                || thread.retry
                || !bar
                    .panes()
                    .iter()
                    .any(|s| s.id == thread.terminal && bar.conversation(s.id))
            {
                continue;
            }
            let mut latest = self.index.iter().filter(|t| t.terminal == thread.terminal);
            if latest.clone().next().is_none() {
                thread.fail("Conversation unavailable. Try Refresh.");
                continue;
            }
            if latest
                .clone()
                .map(|t| (&t.id, t.state))
                .eq(thread.seen.iter().map(|(id, s)| (id, *s)))
            {
                continue;
            }
            thread.seen = latest.clone().map(|t| (t.id.clone(), t.state)).collect();
            if let Some(t) = latest.next() {
                thread.read = Some(Pending::start(view, &self.route, Job::History(t.id.clone())));
            }
        }
    }
    fn poll(&mut self, view: View) {
        if let Some(result) = self.overview.as_ref().and_then(Pending::take) {
            self.overview = None;
            match result {
                Ok(v) => {
                    self.received = self.stamp;
                    self.index = v;
                }
                Err(e) => {
                    self.received = None;
                    for t in &mut self.threads {
                        t.fail(e);
                    }
                }
            }
            view.request_frame();
        }
        for t in &mut self.threads {
            if t.poll(view) {
                self.stamp = None;
                self.overview = None;
            }
        }
    }
}

impl Chats {
    pub fn drafts(&self) -> impl Iterator<Item = (&Connection, u32)> {
        self.hosts.iter().flat_map(|host| {
            host.threads.iter().filter_map(|thread| {
                let field = &thread.editor.field;
                (!field.value.is_empty() || !field.composing.is_empty()).then_some((&host.route, thread.terminal))
            })
        })
    }

    fn host(&self, route: &Connection) -> Option<&Host> {
        self.hosts.iter().find(|h| h.route.same(route))
    }
    pub fn sync(&mut self, view: View, route: &Connection, bar: &mut Bar, wake: bool) -> bool {
        if wake {
            self.hosts.retain(|h| !h.route.retired());
            for h in &mut self.hosts {
                h.poll(view);
            }
        }
        let visible = bar.panes().iter().any(|s| bar.conversation(s.id));
        if !visible && self.hosts.is_empty() && !(wake && bar.has_project_chats()) {
            return false;
        }
        let host = match self.hosts.iter_mut().find(|h| h.route.same(route)) {
            Some(h) => h,
            None => {
                if !visible && !(wake && bar.has_project_chats()) {
                    return false;
                }
                self.hosts.push(Host {
                    route: route.clone(),
                    stamp: None,
                    received: None,
                    overview: None,
                    index: vec![],
                    threads: vec![],
                });
                self.hosts.last_mut().unwrap()
            }
        };
        if wake && !route.stale() {
            host.threads
                .retain(|t| bar.has_terminal(t.terminal) || t.send.is_some());
        }
        host.sync(view, bar);
        // One short overview per revision includes the pending question,
        // even before a user first looks at that tab. Only a visible pane
        // may start a history read. Never infer a prompt from the PTY.
        let mut changed = wake
            && !route.stale()
            && host.received == Some((bar.inbox_revision(), route.interruptions()))
            && bar.set_chat_summary(&host.index);
        for thread in &host.threads {
            let id = thread.terminal;
            if thread.console {
                changed |= bar.console_chats.insert(id);
            } else {
                changed |= bar.console_chats.remove(&id);
            }
            if wake
                && bar.parent(id).is_none()
                && let Some(first) = thread.turns.first()
                && !bar.chat_titles.contains_key(&id)
            {
                let line = first
                    .question
                    .text
                    .lines()
                    .find(|s| !s.trim().is_empty())
                    .unwrap_or_default();
                let title = crate::app::text_field::visible(line.trim())
                    .chars()
                    .take(120)
                    .collect::<String>();
                if !title.is_empty() {
                    bar.chat_titles.insert(id, title);
                    changed = true;
                }
            }
        }
        changed
    }
    fn each(&self, route: &Connection, bar: &Bar, mut f: impl FnMut(&Thread, &Shown)) {
        let Some(host) = self.host(route) else { return };
        for pane in bar.panes().iter().filter(|s| bar.conversation(s.id)) {
            if let Some(thread) = host.threads.iter().find(|t| t.terminal == pane.id) {
                f(thread, pane);
            }
        }
    }
    pub fn draw(&self, view: View, route: &Connection, bar: &Bar, theme: &Theme, p: &mut Paint<'_, '_>) {
        self.each(route, bar, |thread, shown| {
            let active = bar.selection() == Some(shown.id);
            let scene = thread.scene(shown, p.scale, theme, active);
            if active && let Some(r) = scene.cursor {
                view.set_text_cursor(
                    r.x.max(0) as usize,
                    r.y.max(0) as usize,
                    r.width as usize,
                    r.height as usize,
                );
            }
            p.marks.extend(scene.marks);
        });
    }
    pub fn describe(&self, route: &Connection, bar: &Bar, scale: f64, theme: &Theme, rows: &mut String) {
        self.each(route, bar, |thread, shown| {
            thread
                .scene(shown, scale, theme, bar.selection() == Some(shown.id))
                .describe(thread, rows)
        });
    }
}
