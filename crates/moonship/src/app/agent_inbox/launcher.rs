//! The interactive path is separate from a tracked message. Resolve programs
//! on the chosen host and bind optional access to one explicit launch.
use super::*;
use crate::{
    agents::{AGENTS, Agent},
    launch::{Options, Tab},
    wire::{self, Reply},
};
use std::{io, sync::mpsc, time::Duration};

// The sidebar and the selected terminal's folder arrive separately.
// Never resolve a late folder against another connection or terminal.
pub(super) struct AwaitingSource {
    route: Connection,
    epoch: u64,
    id: Option<u32>,
}

#[derive(Clone)]
pub(super) struct Source {
    pub route: Connection,
    pub epoch: u64,
    pub id: u32,
    pub folder: String,
}

impl Source {
    fn connected(&self) -> bool {
        !self.route.stale() && !self.route.retired() && self.route.interruptions() == self.epoch
    }
    pub(super) fn current(&self, sources: &[(&Connection, &Bar)]) -> bool {
        self.connected()
            && sources.first().is_some_and(|(c, b)| {
                self.route.same(c)
                    && b.has_terminal(self.id)
                    && b.works_in(self.id) == Some(self.folder.as_str())
            })
    }
}

enum Event {
    Programs(Vec<Agent>),
    Opened(u32),
    Failed(String),
    Unknown,
}

pub(super) struct Launcher {
    pub source: Source,
    pub installed: Vec<Agent>,
    pub chosen: Option<Agent>,
    pub grants: Options,
    pub warning: Option<String>,
    pub copied: bool,
    pub stale: bool,
    pub focus: Option<Action>,
    pub loaded: bool,
    key: Option<String>,
    result: Option<mpsc::Receiver<Event>>,
}

impl Launcher {
    fn open(view: View, source: Source) -> Self {
        let mut card = Self {
            source,
            installed: vec![],
            chosen: None,
            grants: Options::default(),
            warning: None,
            copied: false,
            stale: false,
            focus: None,
            loaded: false,
            key: None,
            result: None,
        };
        card.request(view, Request::Programs);
        card
    }
    pub fn busy(&self) -> bool {
        self.result.is_some()
    }
    pub fn retry(&self) -> bool {
        self.key.is_some() && !self.busy() && self.warning.is_some()
    }
    pub fn alerts(&self) -> bool {
        self.chosen.is_some_and(|a| a != Agent::OpenCode)
    }
    pub fn can_open(&self) -> bool {
        !self.stale
            && !self.busy()
            && self.loaded
            && self.chosen.is_some()
            && self.source.connected()
    }

    fn request(&mut self, view: View, request: Request) {
        let (give, take) = mpsc::channel();
        self.result = Some(take);
        self.warning = None;
        let source = self.source.clone();
        let waker = view.waker();
        let spawn = std::thread::Builder::new()
            .name("moonship-new-agent".into())
            .spawn(move || {
                let answer = exchange(&source, request);
                if give.send(answer).is_ok() {
                    waker.wake();
                }
            });
        if spawn.is_err() {
            view.waker().wake();
        }
    }

    fn update(&mut self, view: View, sources: &[(&Connection, &Bar)]) -> Option<u32> {
        if self.stale {
            return None;
        }
        if !self.source.current(sources) {
            self.stale = true;
            self.grants = Options::default();
            self.result = None;
            self.warning = Some(
                if self.key.is_some() {
                    "Check the tabs on the original computer. The connection changed."
                } else {
                    "The computer or folder changed. Open New Agent Tab again."
                }
                .into(),
            );
            view.request_frame();
            return None;
        }
        let event = match self.result.as_ref()?.try_recv() {
            Ok(e) => e,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Event::Unknown,
        };
        self.result = None;
        view.request_frame();
        match event {
            Event::Opened(id) => return Some(id),
            Event::Programs(agents) => {
                self.loaded = true;
                self.chosen = self
                    .chosen
                    .filter(|a| agents.contains(a))
                    .or_else(|| agents.first().copied());
                self.installed = agents;
                self.focus = None;
            }
            Event::Failed(reason) => {
                self.warning = Some(reason);
                self.key = None;
            }
            Event::Unknown => {
                self.warning = Some(
                    if self.key.is_some() {
                        "No confirmation. Retry to check this exact tab."
                    } else {
                        "Couldn’t check installed agents."
                    }
                    .into(),
                )
            }
        }
        None
    }

    fn act(&mut self, view: View, action: Action) {
        use Action::*;
        if self.busy() || self.stale {
            return;
        }
        if matches!(action, CopyMcp) && self.chosen.is_none() && self.loaded {
            self.copied = view.set_pasteboard_text(&self.grants.stdio()).is_ok();
            if !self.copied {
                self.warning = Some("Couldn’t copy. Use the command shown above.".into())
            }
            return;
        }
        if self.retry() && action != StartTab {
            return;
        }
        if self.focus != Some(action) {
            self.focus = None;
        }
        self.copied = false;
        match action {
            ReloadApps => {
                self.reset();
                self.loaded = false;
                self.installed.clear();
                self.request(view, Request::Programs);
            }
            StartTab if self.can_open() => {
                let Some(agent) = self.chosen else { return };
                let key = match self.key.clone().map_or_else(consult::receipt, Ok) {
                    Ok(key) => key,
                    Err(_) => {
                        self.warning = Some("Couldn’t create a request. Try again.".into());
                        return;
                    }
                };
                self.key = Some(key.clone());
                self.request(
                    view,
                    Request::AgentTab(Tab {
                        parent: self.source.id,
                        folder: self.source.folder.clone(),
                        agent,
                        options: self.grants,
                        key,
                    }),
                );
            }
            Choose(agent) if self.installed.contains(&agent) && self.chosen != Some(agent) => {
                self.chosen = Some(agent);
                self.reset()
            }
            Other if self.chosen.is_some() => {
                self.chosen = None;
                self.reset();
            }
            ReviewSwitch if self.loaded => {
                self.grants.review = !self.grants.review;
                self.warning = None;
            }
            BrowserSwitch if self.loaded => {
                self.grants.browser = !self.grants.browser;
                self.warning = None;
            }
            QuestionSwitch if self.alerts() => {
                self.grants.questions = !self.grants.questions;
                self.warning = None;
            }
            _ => {}
        }
    }
    fn reset(&mut self) {
        self.grants = Options::default();
        self.key = None;
        self.warning = None;
    }

    pub fn controls(&self) -> Vec<Action> {
        use Action::*;
        if self.stale || self.busy() {
            return vec![];
        }
        if self.retry() {
            return vec![StartTab];
        }
        let mut items = Vec::new();
        if self.chosen.is_some() {
            items.push(StartTab);
        }
        items.extend(self.installed.iter().copied().map(Choose));
        items.push(Other);
        if self.loaded {
            if self.alerts() {
                items.push(QuestionSwitch);
            }
            items.extend([ReviewSwitch, BrowserSwitch]);
            if self.chosen.is_none() {
                items.push(CopyMcp);
            }
        }
        items.push(ReloadApps);
        items
    }
}

fn exchange(source: &Source, request: Request) -> Event {
    let launch = matches!(request, Request::AgentTab(_));
    let review = matches!(&request, Request::AgentTab(t) if t.options.review);
    let send = || -> io::Result<Reply> {
        let mut s = source.route.stream(false)?;
        let timeout = Some(Duration::from_secs(if source.route.remote() {
            10
        } else {
            4
        }));
        s.set_read_timeout(timeout)?;
        s.set_write_timeout(timeout)?;
        if !source.connected() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        wire::send(&mut s, &request.encode())?;
        let frame = wire::receive(&mut s, 1 << 20)?;
        Reply::decode(&frame).ok_or_else(|| io::ErrorKind::InvalidData.into())
    };
    match send() {
        Ok(Reply::Opened { id }) if launch && id > 0 => Event::Opened(id),
        Ok(Reply::Text { text }) if !launch => {
            let Ok(available) = crate::directory::decode_programs(&text) else {
                return Event::Unknown;
            };
            Event::Programs(
                AGENTS
                    .into_iter()
                    .filter(|a| {
                        available
                            .iter()
                            .any(|(n, s)| n == a.name() && *s == "available")
                    })
                    .collect(),
            )
        }
        Ok(Reply::Failed { reason }) => {
            let reason = if reason == "malformed request" {
                if review {
                    "Update Moonship on the selected computer to use Git review.".to_string()
                } else {
                    "Update Moonship on the selected computer to open agent tabs.".to_string()
                }
            } else {
                single(&reason).chars().take(180).collect()
            };
            Event::Failed(reason)
        }
        _ => Event::Unknown,
    }
}

impl Inbox {
    pub fn await_source(&mut self, route: &Connection, id: Option<u32>) {
        self.awaiting_source = Some(AwaitingSource {
            route: route.clone(),
            epoch: route.interruptions(),
            id,
        });
    }

    pub fn cancel_pending_source(&mut self) {
        self.awaiting_source = None;
    }

    pub fn set_source(&mut self, route: &Connection, id: u32, folder: &str) {
        self.awaiting_source = None;
        self.source = Some(Source {
            route: route.clone(),
            epoch: route.interruptions(),
            id,
            folder: folder.into(),
        });
    }

    pub fn launch(&mut self, view: View) {
        if let Some(source) = self.source.clone() {
            self.composing = None;
            self.help = true;
            self.detail = None;
            self.help_scroll = 0.;
            self.notice = None;
            self.launcher = Some(Launcher::open(view, source));
            view.request_frame();
        }
    }
    pub fn opened(&mut self) -> Option<u32> {
        self.opened.take()
    }
    pub(super) fn launch_action(&mut self, view: View, a: Action) {
        if let Some(card) = self.launcher.as_mut() {
            card.act(view, a);
        }
    }
    pub(super) fn update_launcher(&mut self, view: View, sources: &[(&Connection, &Bar)]) {
        if !self.visible {
            return;
        }
        if let Some(mut waiting) = self.awaiting_source.take()
            && let Some(&(route, bar)) = sources.first()
            && waiting.route.same(route)
            && !route.retired()
            && !route.disconnected()
            && waiting.epoch == route.interruptions()
            && waiting.id.is_none_or(|id| Some(id) == bar.focus())
        {
            waiting.id = bar.focus();
            if let Some(id) = waiting.id
                && let Some(folder) = bar.works_in(id)
                && !route.stale()
            {
                self.source = Some(Source {
                    route: waiting.route,
                    epoch: waiting.epoch,
                    id,
                    folder: folder.into(),
                });
                view.request_frame();
            } else {
                self.awaiting_source = Some(waiting);
            }
        }
        if let Some(l) = &mut self.launcher {
            if let Some(id) = l.update(view, sources) {
                self.opened = Some(id);
                self.launcher = None;
                self.visible = false;
            }
        } else if self.source.as_ref().is_some_and(|s| !s.current(sources)) {
            self.source = None;
            view.request_frame();
        }
    }
}
