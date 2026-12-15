//! A project-bound first message. Loading programs, choosing models and
//! waiting for the Core must never retarget a draft when the user switches
//! computers or a shell changes its directory.
use super::{Action, Bar, Connection, Editor, Inbox, View, launcher::Source};
use crate::{
    app::{
        composer::{self, FirstMessage, Submission},
        pane::Ask,
    },
    directory::Provider,
    settings::Settings,
};
use std::sync::mpsc;

pub(super) const STARTERS: [(&str, &str); 3] = [
    (
        "Review changes",
        "Review the current changes. Start with the most consequential bugs and missing tests. Include file and line references for each finding. Do not edit files.",
    ),
    (
        "Explore project",
        "Explain how this project works. Walk me through the main entry points, how to run it and where to make a first change. Do not edit files.",
    ),
    (
        "Check tests",
        "Which tests cover the current changes? Identify important untested cases and propose a short verification plan. Do not edit files.",
    ),
];

pub(super) struct Task {
    pub source: Source,
    preferred:Option<String>,
    pub editor: Editor,
    pub providers: Vec<Provider>,
    pub message: Option<FirstMessage>,
    pub pending: Option<mpsc::Receiver<Vec<Provider>>>,
    pub choose_provider: bool,
    pub cursor: usize,
    pub stale: bool,
    pub note: String,
}

impl Task {
    pub fn busy(&self) -> bool {
        self.message.as_ref().is_some_and(|m| m.waiting.is_some())
    }
    pub fn keep(&self) -> bool {
        self.busy() || !self.editor.field.value.is_empty()
    }
    pub fn picking(&self) -> bool {
        self.choose_provider || self.message.as_ref().is_some_and(FirstMessage::picking)
    }
    pub fn can_submit(&self) -> bool {
        !self.stale
            && !self.choose_provider
            && self.pending.is_none()
            && !self.editor.field.value.trim().is_empty()
            && self.editor.field.composing.is_empty()
            && self.message.as_ref().is_some_and(FirstMessage::ready)
    }

    fn discover(&mut self, view: View) {
        if self.pending.is_some() || self.busy() || self.stale {
            return;
        }
        let route = self.source.route.clone();
        let wake = view.waker();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let _ = std::thread::Builder::new()
            .name("moonship-task-agents".into())
            .spawn(move || {
                let providers = Provider::choices(route.programs());
                if tx.send(providers).is_ok() {
                    wake.wake();
                }
            })
            .map_err(|_| view.waker().wake());
    }

    fn choose(&mut self, view: View, i: usize) {
        let Some(p) = self.providers.get(i).cloned() else {
            return;
        };
        self.choose_provider = false;
        self.cursor = i;
        if self
            .message
            .as_ref()
            .is_some_and(|m| m.provider.agent == p.agent)
        {
            return;
        }
        let mut message = FirstMessage::new(p, &self.source.folder);
        message.separate = self.message.as_ref().is_none_or(|m| m.separate);
        let wake = view.waker();
        message.load(self.source.route.clone(), move || wake.wake());
        self.message = Some(message);
        self.note.clear();
    }

    pub fn action(&mut self, view: View, a: Action) {
        use Action::*;
        use composer::Action as A;
        if self.busy() || self.stale {
            return;
        }
        match a {
            Seed(i)
                if !self.picking()
                    && self.editor.field.value.is_empty()
                    && self.editor.field.composing.is_empty()
                    && self.message.as_ref().is_none_or(|m| !m.task)
                    && let Some((_, prompt)) = STARTERS.get(i) =>
            {
                self.insert(prompt)
            }
            Provider(_) if !self.choose_provider && self.providers.len() == 1 => {
                self.choose_provider = true
            }
            Provider(i) => self.choose(view, i),
            Providers => self.choose_provider = true,
            RetryTask if self.message.is_none() => self.discover(view),
            _ => {
                if a == PickBack {
                    self.choose_provider = false;
                }
                let Some(m) = &mut self.message else { return };
                match a {
                    PickModel if m.model().is_some() => m.act(A::Model),
                    PickEffort if m.level_label().is_some() => m.act(A::Effort),
                    Pick(i)
                        if m.options()
                            .is_some_and(|o| o.rows.iter().any(|(id, _)| *id == i)) =>
                    {
                        m.act(A::Option(i))
                    }
                    PickBack => m.act(A::Back),
                    TabMode => m.act(A::Separate),
                    ReadOnly => m.act(A::Ask),
                    AllowEdits => m.act(A::Task),
                    RetryTask => {
                        let wake = view.waker();
                        m.load(self.source.route.clone(), move || wake.wake());
                    }
                    _ => {}
                }
            }
        }
    }

    fn update(&mut self, view: View, sources: &[(&Connection, &Bar)]) -> Option<u32> {
        if !self.stale && !self.source.current(sources) {
            self.stale = true;
            self.pending = None;
            self.choose_provider = false;
            if let Some(m) = &mut self.message
                && m.picking()
            {
                m.act(composer::Action::Back);
            }
            view.request_frame();
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                ready => {
                    self.providers = ready.unwrap_or_default();
                    self.pending = None;
                    // A custom executable runs with account permissions.
                    // Never auto-select one when several are available.
                    if let Some(name)=self.preferred.take() {
                        if let Some(i)=self.providers.iter().position(|p|p.agent==name){self.choose(view,i);}
                        else{self.choose_provider=true;}
                    }else if self.providers.len() == 1 {
                        self.choose(view, 0);
                    }
                    view.request_frame();
                }
            }
        }
        if let Some(m) = &mut self.message {
            if m.refresh(&self.source.route) {
                view.request_frame();
            }
            match m.check_submission(&self.source.route) {
                Submission::Sent(id) => return Some(id),
                Submission::Failed => view.request_frame(),
                Submission::Waiting => {}
            }
        }
        None
    }

    pub fn step(&mut self, by: isize) {
        if self.choose_provider {
            self.cursor = self
                .cursor
                .saturating_add_signed(by)
                .min(self.providers.len().saturating_sub(1));
        } else if let Some(m) = &mut self.message
            && m.picking()
        {
            m.step(by);
        }
    }
    pub fn insert(&mut self, text: &str) {
        if self.busy() || self.choose_provider {
            return;
        }
        if let Some(m) = &mut self.message
            && m.filter(text)
        {
            return;
        }
        self.editor.field.clear_composing();
        self.note.clear();
        if !self.editor.insert(text) {
            self.note = "Message too long. Try a shorter request.".into();
        }
    }
}

impl Inbox {
    pub(super) fn task(&self) -> Option<&Task> {
        self.tasks.get(self.composing?)
    }
    pub(super) fn task_mut(&mut self) -> Option<&mut Task> {
        self.tasks.get_mut(self.composing?)
    }
    pub fn prefer_agent(&mut self,view:View,name:String) {
        if let Some(task)=self.task_mut() && !task.keep() {
            if task.pending.is_some(){task.preferred=Some(name);}
            else if let Some(i)=task.providers.iter().position(|p|p.agent==name){task.choose(view,i);}
        }
    }
    pub fn new_task(&mut self, view: View) {
        let Some(source) = self.source.clone() else {
            return;
        };
        self.detail = None;
        self.help = false;
        self.launcher = None;
        self.notice = None;
        self.query.clear_composing();
        self.tasks.retain(Task::keep);
        self.composing = Some(
            self.tasks
                .iter()
                .position(|t| {
                    t.source.id == source.id
                        && t.source.epoch == source.epoch
                        && t.source.route.same(&source.route)
                        && t.source.folder == source.folder
                        && !t.stale
                })
                .unwrap_or_else(|| {
                    let mut t = Task {
                        source,
                        preferred:None,
                        editor: Editor::new(String::new()),
                        providers: vec![],
                        message: None,
                        pending: None,
                        choose_provider: false,
                        cursor: 0,
                        stale: false,
                        note: String::new(),
                    };
                    t.discover(view);
                    self.tasks.push(t);
                    self.tasks.len() - 1
                }),
        );
        view.request_frame();
    }

    pub fn submit(
        &mut self,
        connection: &Connection,
        bar: &Bar,
        settings: &Settings,
        requests: &mpsc::Sender<Ask>,
    ) {
        let Some(task) = self.task_mut() else { return };
        if !task.source.current(&[(connection, bar)]) {
            task.stale = true;
            return;
        }
        if task.can_submit()
            && let Some(m) = &mut task.message
        {
            m.submit(
                task.source.id,
                Some(&task.source.folder),
                &task.editor.field.value,
                connection,
                settings,
                requests,
            );
        }
    }

    pub(super) fn update_tasks(&mut self, view: View, sources: &[(&Connection, &Bar)]) {
        for (index, t) in self.tasks.iter_mut().enumerate() {
            if let Some(id) = t.update(view, sources) {
                t.editor = Editor::new(String::new());
                // Opening the result must never change focus if the user
                // already switched to another task, terminal or computer.
                if self.visible && self.composing == Some(index) && !t.stale {
                    self.opened = Some(id);
                    self.composing = None;
                    self.visible = false;
                }
                view.request_frame();
            }
        }
    }
}
