//! Bots are Ask conversations saved on one computer. Opening the page
//! performs no run. The draft keeps the workspace it started in.
mod input;
mod layout;
use super::layout::{Scene, rect};
use super::*;
use crate::app::{multiline::Editor, projects::Bot, reading};
use std::cell::{Ref, RefCell};

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Intent {
    New,
    Name,
    Instructions,
    Choose(Picker),
    Pick(Picker, String),
    Save,
    Cancel,
    Select(String),
    Back,
    Run,
    Review,
    Stop(String),
    Terminal,
    Message,
    Copy,
    CopyMessage(Version, usize),
    Edit,
    Manage,
    Done,
    Schedule(u32),
    Remove,
    Confirm,
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) enum Picker {
    Agent,
    Workspace,
}

impl Picker {
    fn count(self, bar: &Bar) -> usize {
        match self {
            Self::Agent => bar.projects.agents.len(),
            Self::Workspace => bar.projects.workspaces.len(),
        }
    }

    fn key(self, bar: &Bar, i: usize) -> &str {
        match self {
            Self::Agent => &bar.projects.agents[i],
            Self::Workspace => &bar.projects.workspaces[i].id,
        }
    }

    fn selected(self, form: &Form) -> &str {
        match self {
            Self::Agent => &form.agent,
            Self::Workspace => &form.workspace,
        }
    }
}

pub(super) enum Change {
    History(Version),
    Save(Option<String>),
    Run(String),
    Schedule,
    Remove,
}

// A turn may start and finish on another device between two snapshots.
// Both snapshots then say "answered" and have no active receipt. Only
// reuse a transcript from this revision, or this listing on older hosts.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Version {
    id: String,
    revision: Option<String>,
    generation: u64,
}

impl Version {
    fn current(&self, bot: &Bot, bar: &Bar) -> bool {
        self.id == bot.id
            && self.revision == bot.revision
            && (bot.revision.is_some() || bar.projects.generation == self.generation)
    }
}

struct Transcript {
    version: Version,
    // Remember a failed read until Refresh instead of retrying on each frame.
    messages: Option<Vec<Message>>,
}

#[derive(Default)]
pub(super) struct Bots {
    workspace: Option<String>,
    managing: bool,
    // None gives the current editor the keyboard. An action is keyed by
    // intent, so a late state change cannot redirect Return to its neighbor.
    keys: Option<Intent>,
    confirming: Option<(Bot, Intent)>,
    pub form: Option<Form>,
    selected: Option<String>,
    history: Option<Transcript>,
    preview: RefCell<Message>,
    show_instructions: bool,
    message: Option<Editor>,
    // Keep only the unsent text when changing conversations. Undo stacks and
    // composition belong to the current editor, never to the next bot.
    message_for: Option<Bot>,
    drafts: HashMap<String, Unsent>,
    history_scroll: f64,
}

struct Unsent {
    source: Bot,
    text: String,
}

pub(super) struct Form {
    editing: Option<Bot>,
    workspace: String,
    name: TextField,
    agent: String,
    instructions: Editor,
    focus: Intent,
    choosing: Option<Picker>,
}

#[derive(Default)]
struct Message {
    assistant: bool,
    text: String,
    layout: RefCell<MessageLayout>,
}

#[derive(Default)]
struct MessageLayout {
    width: f64,
    rows: Vec<reading::Line>,
    // Markdown rows vary in height. Find the first visible row without
    // measuring or walking an entire long answer on every scroll event.
    ends: Vec<f64>,
}

impl MessageLayout {
    fn height(&self) -> f64 {
        self.ends.last().copied().unwrap_or_default()
    }
}

impl Message {
    // Transcript messages are immutable. Mouse movement, scrolling and
    // typing a new message all share one set of breaks at the current width.
    fn layout(&self, width: f64) -> Ref<'_, MessageLayout> {
        if self.layout.borrow().width != width {
            let rows = reading::layout(&self.text, width, self.assistant);
            let mut y = 0.;
            let ends = rows.iter().map(|line| {
                y += line.kind.height();
                y
            }).collect();
            self.layout.replace(MessageLayout { width, rows, ends });
        }
        self.layout.borrow()
    }
}

impl Bots {
    pub fn can_create(bar: &Bar) -> bool {
        let projects = &bar.projects;
        projects.ready && !projects.busy() && projects.error.is_none()
            && !projects.agents.is_empty() && !projects.workspaces.is_empty()
    }

    pub fn enter(&mut self, bar: &Bar) {
        self.keys = None;
        self.confirming = None;
        self.managing = false;
        self.workspace = bar
            .focus()
            .filter(|_| bar.projects.ready)
            .and_then(|id| bar.projects.workspace(id))
            .map(|ws| ws.id.clone());
        self.invalidate();
    }

    pub fn suspend(&mut self) {
        if let Some(field) = self.field() {
            field.dragging = false;
            field.clear_composing();
        }
        self.invalidate();
    }

    pub fn invalidate(&mut self) {
        self.history = None;
        *self.preview.get_mut() = Message::default();
    }

    pub fn failed(&mut self, version: Version) {
        if self.selected.as_ref() == Some(&version.id) {
            self.history = Some(Transcript {
                version,
                messages: None,
            });
        }
    }

    fn transcript(&self, bot: &Bot, bar: &Bar) -> Option<&Transcript> {
        self.history.as_ref().filter(|t| t.version.current(bot, bar))
    }

    fn messages(&self, bot: &Bot, bar: &Bar) -> Option<&[Message]> {
        self.transcript(bot, bar)?.messages.as_deref()
    }

    fn can_run(&self, bot: &Bot, bar: &Bar) -> bool {
        !bar.projects.busy() && bar.projects.error.is_none() && self.messages(bot, bar).is_some()
    }

    fn select(&mut self, id: Option<String>, bar: &Bar) {
        self.form = None;
        self.keys = None;
        self.managing = false;
        self.confirming = None;
        if self.selected == id {
            return;
        }
        if let (Some(previous), Some(editor), Some(source)) =
            (self.selected.take(), self.message.take(), self.message_for.take())
            && !editor.field.value.is_empty()
        {
            self.drafts.insert(
                previous,
                Unsent {
                    source,
                    text: editor.field.value,
                },
            );
        }
        self.selected = id;
        self.show_instructions = false;
        if let Some(bot) = self.bot(bar) {
            self.composer_for(bot);
        }
        self.history_scroll = 0.;
        self.invalidate();
    }

    fn composer_for(&mut self, bot: &Bot) {
        if let Some(editor) = &self.message
            && self
                .message_for
                .as_ref()
                .is_some_and(|b| b.agent == bot.agent && b.id == bot.id)
        {
            if editor.field.value.is_empty()
                && editor.field.composing.is_empty()
                && self.message_for.as_ref() != Some(bot)
            {
                self.message_for = Some(bot.clone());
            }
            return;
        }
        let draft = self.drafts.remove(&bot.id).filter(|d| d.source.agent == bot.agent);
        let (text, source) = match draft {
            Some(d) => (d.text, d.source),
            None => (String::new(), bot.clone()),
        };
        self.show_instructions = false;
        self.message = Some(Editor::new(text));
        self.message_for = Some(source);
        self.invalidate();
    }

    fn needs_review(&self, bot: &Bot) -> bool {
        self.message_for.as_ref().is_some_and(|seen| seen != bot)
            && self
                .message
                .as_ref()
                .is_some_and(|e| !e.field.value.is_empty() || !e.field.composing.is_empty())
    }

    fn bot<'a>(&self, bar: &'a Bar) -> Option<&'a Bot> {
        let id = self.selected.as_ref()?;
        bar.projects.bots.iter().find(|b| b.id == *id)
    }

    fn editor(&mut self) -> Option<&mut Editor> {
        if self.keys.is_some() {
            return None;
        }
        if let Some(form) = &mut self.form {
            return (form.choosing.is_none() && form.focus == Intent::Instructions).then_some(&mut form.instructions);
        }
        if self.managing {
            return None;
        }
        self.message.as_mut()
    }

    fn field(&mut self) -> Option<&mut TextField> {
        if self.keys.is_some() {
            return None;
        }
        if let Some(form) = &mut self.form {
            return form.choosing.is_none().then_some(if form.focus == Intent::Name {
                &mut form.name
            } else {
                &mut form.instructions.field
            });
        }
        if self.managing {
            return None;
        }
        self.message.as_mut().map(|m| &mut m.field)
    }

    fn decode(body: &str) -> Option<Vec<Message>> {
        let root = projects::read(body)?;
        projects::array(&root, "messages")?
            .iter()
            .map(|v| {
                let assistant = match v.get("role")?.as_str()? {
                    "user" => false,
                    "assistant" => true,
                    _ => return None,
                };
                Some(Message {
                    assistant,
                    text: v.get("text")?.as_str()?.into(),
                    ..Message::default()
                })
            })
            .collect()
    }
}

impl Pages {
    pub(in super::super) fn has_bot_drafts(&self) -> bool {
        let b = &self.bots;
        !b.drafts.is_empty()
            || b.message.as_ref().is_some_and(|m| !m.field.value.is_empty() || !m.field.composing.is_empty())
            || b.form.as_ref().is_some_and(|f| {
                let instructions = &f.instructions.field;
                !f.name.composing.is_empty()
                    || !instructions.composing.is_empty()
                    || match &f.editing {
                        Some(saved) => f.name.value != saved.name || instructions.value != saved.instructions
                            || f.workspace != saved.workspace || f.agent != saved.agent,
                        None => !f.name.value.is_empty() || !instructions.value.is_empty(),
                    }
            })
    }

    // Use the revision the person saw when they started the action. Older
    // hosts that supplied no token still accept the original argument list.
    fn send_bot(&mut self, view: View, route: &Connection, change: Change, args: &[&str], seen: Option<&str>) {
        let args: Vec<_> = args.iter().copied().chain(seen).collect();
        self.send(view, route, Job::Bot(change), &args);
    }
}

impl Viewer {
    pub(super) fn refresh_bot(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let p = &mut self.pages;
        let b = &mut p.bots;
        if !bar.projects.ready {
            return;
        }
        if b.workspace.is_none() {
            b.workspace = bar
                .focus()
                .and_then(|t| bar.projects.workspace(t))
                .map(|w| w.id.clone());
        }
        if bar.projects.busy() || b.form.is_some() {
            return;
        }
        b.drafts.retain(|id, draft| {
            bar.projects
                .bots
                .iter()
                .any(|bot| bot.id == *id && bot.agent == draft.source.agent)
        });
        let Some(bot) = b.bot(bar) else {
            if b.selected.is_some() {
                b.message = None;
                b.select(None, bar);
            }
            return;
        };
        b.composer_for(bot);
        if b.confirming.as_ref().is_some_and(|(expected, _)| expected != bot) {
            b.confirming = None;
            b.keys = None;
            p.notice = Some("The bot changed. Review its current settings.".into());
        }
        if p.pending.is_some() {
            return;
        }
        if b.transcript(bot, bar).is_some() {
            return;
        }
        let version = Version {
            id: bot.id.clone(),
            revision: bot.revision.clone(),
            generation: bar.projects.generation,
        };
        b.invalidate();
        p.send(
            view,
            &self.connection,
            Job::Bot(Change::History(version)),
            &["bot-history", &bot.id],
        );
    }

    pub(super) fn bot_finished(&mut self, change: Change, body: &str) {
        let p = &mut self.pages;
        let b = &mut p.bots;
        let Some(bar) = &mut self.bar else { return };
        match change {
            Change::History(version) => {
                if b.bot(bar).is_some_and(|bot| version.current(bot, bar)) {
                    b.history = Some(Transcript {
                        version,
                        messages: Bots::decode(body),
                    });
                }
                return;
            }
            Change::Save(existing) => {
                // The host appends the new bot and returns its snapshot.
                let id = existing.or_else(|| {
                    projects::read(body).and_then(|v| projects::text(projects::array(&v, "bots")?.last()?, "id"))
                });
                b.select(id, bar);
                p.scroll = 0.;
            }
            Change::Schedule => {
                b.confirming = None;
            }
            Change::Remove => {
                b.message = None;
                b.select(None, bar);
            }
            Change::Run(id) => {
                if b.selected.as_ref() == Some(&id) {
                    b.show_instructions = false;
                    b.message = Some(Editor::new(String::new()));
                    b.history_scroll = 0.;
                    b.invalidate();
                }
            }
        }
        bar.projects.refresh();
    }

    pub(super) fn bot_action(&mut self, view: View, intent: Intent) {
        let Some(bar) = &self.bar else { return };
        let p = &mut self.pages;
        if p.pending
            .as_ref()
            .is_some_and(|r| !matches!(r.job, Job::Bot(Change::History(_))))
        {
            return;
        }
        p.notice = None;
        let b = &mut p.bots;
        b.keys = None;
        match intent {
            Intent::New if !Bots::can_create(bar) => {}
            Intent::New | Intent::Edit => {
                let existing = if intent == Intent::Edit { b.bot(bar) } else { None };
                let workspace = match bar.projects.workspaces.as_slice() {
                    [] => {
                        p.notice = Some("Add a project before creating a bot.".into());
                        return;
                    }
                    [only] => Some(&only.id),
                    _ => b.workspace.as_ref(),
                };
                let Some(agent) = existing.map(|bot| &bot.agent).or_else(|| bar.projects.agents.first()) else {
                    p.notice = Some("Install an Ask agent on this computer and refresh Bots.".into());
                    return;
                };
                b.form = Some(Form {
                    editing: existing.cloned(),
                    workspace: existing.map(|bot| &bot.workspace).or(workspace).cloned().unwrap_or_default(),
                    name: TextField::new(existing.map(|bot| bot.name.clone()).unwrap_or_default(), true),
                    agent: agent.clone(),
                    instructions: Editor::new(existing.map(|bot| bot.instructions.clone()).unwrap_or_default()),
                    focus: Intent::Name,
                    choosing: None,
                });
                p.scroll = 0.;
            }
            Intent::Cancel => {
                b.form = None;
                b.confirming = None;
            }
            Intent::Manage => {
                b.managing = true;
                b.confirming = None;
            }
            Intent::Done => {
                b.managing = false;
                b.confirming = None;
            }
            Intent::Schedule(0) => {
                if let Some(bot) = b.bot(bar) {
                    p.send_bot(
                        view,
                        &self.connection,
                        Change::Schedule,
                        &["bot-schedule", &bot.id, "0"],
                        bot.revision.as_deref(),
                    );
                }
            }
            Intent::Schedule(_) | Intent::Remove => {
                if let Some(bot) = b.bot(bar)
                    && (intent == Intent::Remove || b.can_run(bot, bar))
                {
                    b.confirming = Some((bot.clone(), intent));
                }
            }
            Intent::Confirm => {
                let Some((expected, choice)) = b.confirming.take() else {
                    return;
                };
                if b.bot(bar) != Some(&expected)
                    || bar.projects.busy()
                    || matches!(choice, Intent::Schedule(_)) && !b.can_run(&expected, bar)
                {
                    p.notice = Some("The bot changed. Review its current settings.".into());
                    return;
                }
                match choice {
                    Intent::Schedule(n) => p.send_bot(
                        view,
                        &self.connection,
                        Change::Schedule,
                        &["bot-schedule", &expected.id, &n.to_string()],
                        expected.revision.as_deref(),
                    ),
                    Intent::Remove => p.send_bot(
                        view,
                        &self.connection,
                        Change::Remove,
                        &["bot-remove", &expected.id],
                        expected.revision.as_deref(),
                    ),
                    _ => {}
                }
            }
            Intent::Name | Intent::Instructions => {
                if let Some(f) = &mut b.form {
                    f.focus = intent;
                }
            }
            Intent::Choose(picker) => {
                if let Some(f) = &mut b.form {
                    f.choosing = (f.choosing != Some(picker)).then_some(picker);
                    p.scroll = 0.;
                    let count = picker.count(bar);
                    if f.choosing.is_some()
                        && let Some(index) = (0..count).find(|&i| picker.key(bar, i) == picker.selected(f))
                        && let Some(scene) = self.page_scene()
                    {
                        input::reveal(&mut self.pages.scroll, &scene, 36., count, index);
                    }
                }
            }
            Intent::Pick(picker, value) => {
                if let Some(f) = &mut b.form
                    && f.choosing == Some(picker)
                {
                    match picker {
                        Picker::Agent => f.agent = value,
                        Picker::Workspace if f.editing.is_none() => f.workspace = value,
                        Picker::Workspace => return,
                    }
                    f.choosing = None;
                    p.scroll = 0.;
                }
            }
            Intent::Save => {
                let Some(f) = &b.form else { return };
                let name = f.name.value.trim();
                let instructions = &f.instructions.field.value;
                if name.is_empty() || instructions.trim().is_empty() {
                    p.notice = Some("Enter a name and instructions.".into());
                    return;
                }
                let request = if let Some(original) = &f.editing {
                    if b.bot(bar) != Some(original) {
                        p.notice = Some("This bot changed. Keep a copy of your edits and reopen it.".into());
                        return;
                    }
                    ["bot-edit", original.id.as_str(), name, &f.agent, instructions]
                } else if bar.projects.workspaces.iter().any(|w| w.id == f.workspace) {
                    ["bot-add", f.workspace.as_str(), name, &f.agent, instructions]
                } else {
                    p.notice = Some("Choose a workspace for this bot.".into());
                    return;
                }
                .map(str::to_owned);
                let id = f.editing.as_ref().map(|bot| bot.id.clone());
                let revision = f.editing.as_ref().and_then(|bot| bot.revision.clone());
                p.send_bot(
                    view,
                    &self.connection,
                    Change::Save(id),
                    &request.each_ref().map(String::as_str),
                    revision.as_deref(),
                );
            }
            Intent::Select(id) => {
                b.select(Some(id), bar);
                view.waker().wake();
            }
            Intent::Stop(turn) => {
                if let Some(bot) = b.bot(bar).filter(|bot| {
                    bot.turn.as_ref() == Some(&turn) && matches!(bot.status.as_str(), "running" | "needs_input")
                }) {
                    p.send(view, &self.connection, Job::Update, &["bot-stop", &bot.id, &turn]);
                }
            }
            Intent::Run | Intent::Review => {
                let Some(bot) = b
                    .bot(bar)
                    .filter(|bot| !matches!(bot.status.as_str(), "running" | "stopping"))
                else {
                    return;
                };
                if !b.can_run(bot, bar) {
                    return;
                }
                if b.needs_review(bot) || intent == Intent::Review {
                    if p.pending.is_none() {
                        b.composer_for(bot);
                        b.show_instructions = b
                            .message_for
                            .as_ref()
                            .is_some_and(|old| old.instructions != bot.instructions);
                        b.message_for = Some(bot.clone());
                        b.history_scroll = 0.;
                    }
                    return;
                }
                let text = b.message.as_ref().map(|m| m.field.value.clone()).unwrap_or_default();
                if bot.status == "needs_input" && text.trim().is_empty() {
                    p.notice = Some("Write a reply or dismiss the question.".into());
                    return;
                }
                let revision = b.message_for.as_ref().unwrap_or(bot).revision.clone();
                p.send_bot(
                    view,
                    &self.connection,
                    Change::Run(bot.id.clone()),
                    &["bot-run", &bot.id, &text],
                    revision.as_deref(),
                );
            }
            Intent::Back => b.select(None, bar),
            Intent::Message => {}
            Intent::Copy | Intent::CopyMessage(..) => {
                let Some(bot) = b.bot(bar) else { return };
                let Some(messages) = b.messages(bot, bar) else { return };
                let message = match intent {
                    Intent::CopyMessage(version, index) if version.current(bot, bar) => messages.get(index),
                    Intent::Copy => messages.last(),
                    _ => return,
                };
                if let Some(msg) = message && view.set_pasteboard_text(&msg.text).is_err() {
                    p.notice = Some("Couldn’t copy the message. Try again.".into());
                }
            }
            Intent::Terminal => {
                if let Some(bot) = b.bot(bar).filter(|b| bar.has_terminal(b.terminal)) {
                    p.close();
                    self.look_at(view, bot.terminal);
                }
            }
        }
    }
}
