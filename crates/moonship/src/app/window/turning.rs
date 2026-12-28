//! A conversation without a project on its way to one (0.50): how it stands,
//! asked before its page opens; that page, which is none of new work and
//! leaves what is written there as it was; the press that takes it to its
//! project, and the one that brings it back.
use super::{
    begins::world,
    menu::{Menu, Offer},
    *,
};
use crate::app::{
    icons::Icon,
    new_work::{Aim, Do, On, begin, turn::Turn},
    new_workspace::{NewWorkspace, Source, Work},
    projects::{self, Workspace},
    text_field::visible,
};
use crate::projects::turn::{How, Look, To, Turned};

/// What a computer was asked of one of its conversations.
struct Asked<T> {
    connection: Connection,
    terminal: u32,
    answer: mpsc::Receiver<Result<T, String>>,
}

/// The press that takes one to its project: from its page, with the key the
/// same press has again, or of a shell, which has none.
struct Goes {
    asked: Asked<Turned>,
    page: Option<(String, String)>,
}

#[derive(Default)]
pub(super) struct Turning {
    /// How one stands, with the folder it made that was pressed.
    look: Option<(Asked<Look>, Option<String>)>,
    goes: Vec<Goes>,
    back: Vec<Asked<()>>,
    /// One that went from its page: its project can have a window of its own,
    /// where whoever still looks at it then goes along.
    along: Option<(Connection, u32)>,
}

pub(super) const NO_ROOM: &str = "This computer has no room for another task right now.";

/// Of one that is in a project already.
const MOVE: &str = "Move to Another Project…";

/// What is said where a computer gave no reason of its own.
fn unsaid(why: String) -> String {
    if why.is_empty() { crate::projects::CHECK.to_owned() } else { why }
}

/// Asks a computer one of these.
fn ask<T: Send + 'static>(view: View, connection: &Connection, terminal: u32, args: Vec<String>, read: fn(&str) -> Option<T>) -> Option<Asked<T>> {
    let (tx, answer) = mpsc::channel();
    let (route, waker) = (connection.clone(), view.waker());
    let asking = std::thread::Builder::new().name("turning".into()).spawn(move || {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let told = projects::request_known(&route, &args).and_then(|body| read(&body).ok_or_else(String::new)).map_err(unsaid);
        if tx.send(told).is_ok() {
            waker.wake();
        }
    });
    asking.is_ok().then(|| Asked { connection: connection.clone(), terminal, answer })
}

impl<T> Asked<T> {
    /// What it answered, once it did.
    fn told(&self) -> Option<Result<T, String>> {
        match self.answer.try_recv() {
            Ok(told) => Some(told),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(crate::projects::CHECK.to_owned())),
        }
    }
}

impl Viewer {
    /// The conversation in Terminal `id` of a computer, or the shell in a
    /// folder that can be a project, while it has none.
    fn turnable(&self, computer: &str, id: u32) -> Option<&Workspace> {
        let bar = self.list_named(computer).filter(|bar| bar.projects.ready)?;
        let ws = bar.workspace_of(id).filter(|_| bar.root(id) == id)?;
        // Out of a project it goes on in another one (0.53).
        if !ws.temp {
            return (bar.projects.offers.moves && bar.agent_in(id).is_some()).then_some(ws);
        }
        if bar.kind(id) != Icon::Prompt {
            return Some(ws);
        }
        // Where a shell went since it opened is not in the list.
        let now = bar.terminal_facts(id).map(|facts| facts.folder.as_str()).filter(|folder| !folder.is_empty()).unwrap_or(&ws.folder);
        let general = if now == ws.folder { bar.projects.offers.general(&ws.id) } else { self.world().find(computer).is_some_and(|there| there.everyday(now)) };
        (!general).then_some(ws)
    }

    /// The shell of a folder without a project where shells alone are open
    /// that can turn that folder into one.
    pub(super) fn turnable_in(&self, computer: &str, workspace: &str) -> Option<u32> {
        let bar = self.list_named(computer)?;
        bar.projects.find(workspace).filter(|ws| ws.temp)?;
        bar.ids().into_iter().find(|&id| bar.has_terminal(id) && bar.workspace_id(id) == Some(workspace) && self.turnable(computer, id).is_some())
    }

    /// "Turn into Project…" in the menus of such a one of any computer, grey
    /// with why where it is not for now. Whether it is there.
    pub(super) fn turn_item(&self, menu: &mut Menu, computer: &str, id: u32) -> bool {
        let Some((bar, ws)) = self.list_named(computer).zip(self.turnable(computer, id)) else { return false };
        let front = computer == self.connection.name();
        menu.add(if ws.temp { "Turn into Project…" } else { MOVE }, if front { Offer::Turn(id) } else { Offer::TurnThere(computer.to_owned(), id) });
        if !front && !self.answers(computer) {
            // Nobody knows how it stands there.
            menu.key("Not connected");
            menu.off();
        } else if !bar.projects.offers.turns {
            menu.line(&format!("{} has an older Moonship.", bar.computer_called(computer)));
            menu.off();
        } else if let Some(why) = bar.turn_waits(id) {
            menu.key(why);
            menu.off();
        }
        true
    }

    /// The same of one on a computer that is not in front, which is gone to
    /// first, as Open does.
    pub(super) fn turn_there(&mut self, view: View, computer: String, terminal: u32) {
        self.list_action(view, crate::app::sidebar::Action::Agent { computer: computer.clone(), terminal });
        if self.connection.name() == computer && self.bar.as_ref().is_some_and(|bar| bar.has_terminal(terminal)) {
            self.turn_into_project(view, terminal, None);
        }
    }

    /// A conversation of the computer in front is to go on in a project: its
    /// page opens once its computer told how it stands. `folder` is the one it
    /// made that was pressed.
    pub(super) fn turn_into_project(&mut self, view: View, terminal: u32, folder: Option<String>) {
        // It is in front, so that Cancel leads back to it.
        self.look_at(view, terminal);
        match ask(view, &self.connection, terminal, vec!["turn-look".into(), terminal.to_string()], Look::read) {
            Some(asked) => self.starting.turning.look = Some((asked, folder)),
            None => self.toast_failed(view, NO_ROOM),
        }
        view.request_frame();
    }

    /// Whether the conversation of a Terminal is what one looks at.
    fn looks_at(&self, connection: &Connection, terminal: u32) -> bool {
        self.connection.same(connection) && !self.starting.writing() && self.bar.as_ref().and_then(Bar::focus) == Some(terminal)
    }

    fn looked(&mut self, view: View, asked: &Asked<Look>, folder: Option<&str>, told: Result<Look, String>) {
        let terminal = asked.terminal;
        // Whoever went on to something else is not led back from it.
        if !self.looks_at(&asked.connection, terminal) {
            return;
        }
        let look = match told {
            Ok(look) if look.waits.is_empty() => look,
            Ok(look) => return self.toast_failed(view, format!("{}.", look.waits)),
            Err(why) => return self.toast_failed(view, why),
        };
        if look.shell {
            return self.turn_shell(view, terminal, &look);
        }
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        let Some(bar) = &self.bar else { return };
        let agent = bar.terminal_facts(terminal).and_then(|facts| agents::Agent::named(facts.agent()));
        let turn = Turn::new(terminal, bar.name(terminal).into_owned(), agent, look);
        let Some(aim) = Aim::turning(&world, self.connection.name(), turn, folder) else {
            let name = folder.and_then(|folder| folder.rsplit('/').next()).unwrap_or_default();
            return self.toast_failed(view, format!("The folder {} is not there any more.", visible(name)));
        };
        let source = match &aim.on {
            On::Project(root) => bar.projects.main(root).map(|ws| Source::of(ws, bar)),
            _ => None,
        };
        let work = aim.turn.as_ref().and_then(|turn| turn.work.as_ref()).and_then(|id| bar.projects.find(id)).map(Work::of);
        let mut card = NewWorkspace::open(view, &world, aim, source, false, Default::default());
        if let Some(work) = work {
            card = card.with_work(work);
        }
        self.starting.card = Some(card);
        self.starting.auto = false;
        self.starting.back = None;
        self.pressed = None;
        self.lay_page(view, false);
        self.ask_places(view, false);
        view.request_frame();
    }

    /// The folder a shell stands in becomes a project at once, or the shell
    /// goes to the one that folder is of.
    fn turn_shell(&mut self, view: View, terminal: u32, look: &Look) {
        let to = match (&look.project, look.own.first()) {
            (Some(of), _) => To::Project { id: of.id.clone(), work: of.work.clone() },
            (None, Some(own)) => To::Own { folder: own.folder.clone() },
            (None, None) => return,
        };
        match ask(view, &self.connection, terminal, vec!["turn".into(), terminal.to_string(), begin::key(), to.text()], Turned::read) {
            Some(asked) => self.starting.turning.goes.push(Goes { asked, page: None }),
            None => self.toast_failed(view, NO_ROOM),
        }
    }

    /// The button of its page.
    pub(super) fn turn_from_page(&mut self, view: View) {
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        let Some(card) = &mut self.starting.card else { return };
        let (Some(terminal), Some((key, to))) = (card.turns(), card.asks_to_turn(&world)) else { return };
        match ask(view, &card.connection, terminal, vec!["turn".into(), terminal.to_string(), key.clone(), to.clone()], Turned::read) {
            Some(asked) => {
                card.begin(card.aim.turn_underway());
                self.starting.turning.goes.push(Goes { asked, page: Some((key, to)) });
            }
            None => card.refused(NO_ROOM.into()),
        }
        view.request_frame();
    }

    /// The conversation of a Terminal back where it was before it turned.
    pub(super) fn turn_back(&mut self, view: View, terminal: u32) {
        match ask(view, &self.connection, terminal, vec!["turn-undo".into(), terminal.to_string()], |_| Some(())) {
            Some(asked) => self.starting.turning.back.push(asked),
            None => self.toast_failed(view, NO_ROOM),
        }
    }

    /// Takes what came of all that. A page whose conversation is not there any
    /// more goes.
    pub(super) fn tend_turning(&mut self, view: View) {
        if let Some((asked, folder)) = self.starting.turning.look.take() {
            match asked.told() {
                Some(told) => self.looked(view, &asked, folder.as_deref(), told),
                None => self.starting.turning.look = Some((asked, folder)),
            }
        }
        let mut went = Vec::new();
        self.starting.turning.goes.retain_mut(|one| match one.asked.told() {
            Some(told) => {
                went.push((one.asked.connection.clone(), one.asked.terminal, one.page.take(), told));
                false
            }
            None => true,
        });
        for (connection, terminal, page, told) in went {
            self.went(view, &connection, terminal, page, told);
        }
        let mut back = Vec::new();
        self.starting.turning.back.retain(|asked| match asked.told() {
            Some(told) => {
                back.push((asked.connection.clone(), told));
                false
            }
            None => true,
        });
        for (connection, told) in back {
            if let Some(bar) = self.bar_of(&connection) {
                bar.projects.refresh();
            }
            if let Err(why) = told {
                self.toast_failed(view, why);
            }
        }
        self.go_along(view);
        let gone = self.starting.card.as_ref().and_then(NewWorkspace::turns).is_some_and(|id| self.bar.as_ref().is_some_and(|bar| !bar.has_terminal(id)));
        if gone && !self.connection.stale() {
            self.put_card_away(view);
        }
    }

    /// Once the list has the conversation in its project.
    fn go_along(&mut self, view: View) {
        let Some((route, id)) = self.starting.turning.along.take() else { return };
        if !self.connection.same(&route) || self.trail.recent(|_| true).is_none_or(|spot| spot.terminal != id) {
            return;
        }
        match self.bar.as_ref().and_then(|bar| bar.workspace_of(id)) {
            Some(ws) if !ws.temp => {
                if self.window_with(route.name(), id).is_some() {
                    self.visit_terminal(view, &route, id);
                }
            }
            _ => self.starting.turning.along = Some((route, id)),
        }
    }

    fn went(&mut self, view: View, connection: &Connection, terminal: u32, page: Option<(String, String)>, told: Result<Turned, String>) {
        if let Some(bar) = self.bar_of(connection) {
            bar.projects.refresh();
        }
        let shown = self.starting.card.as_mut().filter(|card| page.is_some() && card.connection.same(connection) && card.turns() == Some(terminal));
        match (told, shown) {
            // It goes on there, or asks first whether that folder is trusted:
            // either way in the conversation.
            (Ok(turned), shown) => {
                if shown.is_some() {
                    self.put_card_away(view);
                    self.look_at(view, turned.terminal);
                    self.starting.turning.along = Some((connection.clone(), turned.terminal));
                }
                // It went all the same: something of the new folder did not.
                if !turned.warning.is_empty() {
                    self.toast(view, None, turned.warning, None);
                }
            }
            (Err(why), Some(card)) => {
                let (key, to) = page.unwrap_or_default();
                card.fell(to, &key, why);
            }
            (Err(why), None) => self.toast_failed(view, why),
        }
        view.request_frame();
    }

    /// The folders a conversation has of its own, behind the name of the one
    /// that is chosen.
    pub(super) fn own_folders(&self, menu: &mut Menu) {
        let world = self.world();
        let Some(card) = &self.starting.card else { return };
        let (Some(turn), Some(there)) = (&card.aim.turn, world.find(&card.aim.at)) else { return };
        let mut headed = false;
        for (n, (folder, chosen)) in card.aim.owns().into_iter().enumerate() {
            if turn.look.own[n].how == How::Made && !std::mem::replace(&mut headed, true) {
                menu.heading("Made in this conversation");
            }
            let (parent, name) = folder.rsplit_once('/').unwrap_or(("", &folder));
            menu.choose(visible(name), chosen, Offer::Work(Do::Own(n)));
            menu.key(&there.short(if parent.is_empty() { "/" } else { parent }));
        }
    }
}
