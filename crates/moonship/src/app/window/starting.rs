//! From "New workspace" to its first Terminal: the card, the folder a new
//! project is in, and those that are being made while the user goes on.
use super::*;
use crate::app::{
    folders::{self, Folders},
    kept,
    new_workspace::{self, Change, NewWorkspace, Place, Source},
    projects::{self, Workspace},
    starts::{News, Start},
};

/// What a folder is chosen for: to work in it, or to start a branch of it
/// on the card.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Wanted {
    Project,
    Card,
}

type Added = mpsc::Receiver<Result<Workspace, String>>;

#[derive(Default)]
pub(super) struct Starting {
    card: Option<NewWorkspace>,
    folders: Option<Folders>,
    /// What was written on the card and not started, and that as its file
    /// has it for the next window.
    draft: String,
    written: String,
    /// The pictures and files that were on it, by their paths: for as long
    /// as the window is open, never in the file.
    files: Vec<String>,
    starts: Vec<Start>,
    count: u64,
    /// Tells the window the Terminal of the one it waits for.
    awaited: Option<(u64, mpsc::Sender<Result<u32, String>>)>,
    /// The card was asked for before the projects were known, and since
    /// when it is waited for.
    early: Option<Instant>,
    wanted: Option<(Wanted, Connection)>,
    adding: Option<(Wanted, Connection, Added)>,
}

impl Starting {
    pub(super) fn in_front(&self) -> bool {
        self.card.is_some() || self.folders.is_some()
    }

    pub(super) fn card(&self) -> Option<&NewWorkspace> {
        self.card.as_ref()
    }

    fn words_file() -> Option<PathBuf> {
        kept::path("drafts", &["new workspace"])
    }

    /// The words of last time, also of a window that is gone.
    fn take_words(&mut self) -> String {
        if self.draft.is_empty() && self.written.is_empty() {
            self.draft = Self::words_file().and_then(|path| kept::get(&path)).and_then(|bytes| String::from_utf8(bytes).ok()).unwrap_or_default();
            self.written = self.draft.clone();
        }
        std::mem::take(&mut self.draft)
    }

    fn take_files(&mut self) -> Vec<String> {
        std::mem::take(&mut self.files)
    }

    fn keep_words(&mut self) {
        let words = self.card.as_ref().map_or(self.draft.as_str(), |card| &card.words.field.value);
        if words != self.written && Self::words_file().is_some_and(|path| kept::put(&path, words.as_bytes()).is_ok()) {
            self.written = words.to_owned();
        }
    }

    /// Whether leaving now would cut one off half made.
    pub(super) fn underway(&self) -> bool {
        self.starts.iter().any(Start::underway)
    }

    /// This one is still being made: what becomes of it is told by itself.
    pub(super) fn making(&self, id: u64) -> bool {
        self.starts.iter().any(|start| start.id == id && start.underway())
    }
}

impl Viewer {
    /// The card for the project in front, or the one used last.
    pub(super) fn new_selected_workspace(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        if self.starting.card.is_some() {
            return;
        }
        if let Some(source) = bar.creation_source().map(|ws| Source::of(ws, bar)) {
            self.compose(view, source, false);
        } else if bar.projects.ready {
            self.want_folder(view, Wanted::Card);
        } else if let Some(reason) = bar.projects.error.clone() {
            self.opening_failed(view, &reason);
        } else {
            self.starting.early = Some(Instant::now());
        }
    }

    /// From a row: a checkout of its own goes on from its branch. The
    /// project's own folder starts where the project does.
    pub(super) fn new_workspace(&mut self, view: View, id: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == id) else { return };
        let here = ws.linked();
        let source = if here { Some(ws) } else { bar.projects.main(&ws.root) };
        if let Some(source) = source.map(|ws| Source::of(ws, bar)) {
            self.compose(view, source, here);
        }
    }

    /// Opens the card for a project, by its folder.
    pub(super) fn new_workspace_of(&mut self, view: View, project: &str) {
        let Some(bar) = &self.bar else { return };
        let of = bar.projects.main(project).or_else(|| bar.projects.workspaces.iter().find(|ws| ws.root == project));
        match of.map(|ws| Source::of(ws, bar)) {
            Some(source) => self.compose(view, source, false),
            // Not known any more: the card asks for the project itself.
            None => self.new_selected_workspace(view),
        }
    }

    fn compose(&mut self, view: View, source: Source, here: bool) {
        let Some(bar) = &self.bar else { return };
        // On a computer that was lost the card says so, and what is written
        // on it can be started once that is back.
        if self.connection.retired() {
            return;
        }
        if !bar.projects.ready && self.connection.disconnected() {
            let reason = format!("{} is not connected.", self.connection.name());
            return self.opening_failed(view, &reason);
        }
        let waits = self.connection.stale() && !self.connection.disconnected();
        if waits || !bar.projects.ready {
            self.starting.early = Some(Instant::now());
            return;
        }
        let draft = (self.starting.take_words(), self.starting.take_files());
        self.starting.card = Some(NewWorkspace::open(view, bar, self.connection.clone(), source, here, draft).with_form(self.settings.chat));
        self.pressed = None;
        view.request_frame();
    }

    /// Puts the card away. What is on it is there again the next time.
    fn put_card_away(&mut self, view: View) {
        if let Some(mut card) = self.starting.card.take() {
            card.settle();
            if card.kept()
                && let Some(bar) = &mut self.bar
            {
                bar.projects.refresh();
            }
            self.starting.files = card.paths();
            self.starting.draft = card.words.field.value;
        }
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        view.request_frame();
    }

    pub(super) fn want_folder(&mut self, view: View, wanted: Wanted) {
        self.starting.wanted = Some((wanted, self.connection.clone()));
        if self.connection.remote() || self.control {
            self.starting.folders = Some(Folders::open(view, self.connection.clone()));
        } else if let Err(reason) = view.choose_folder("Choose the folder of a project", "Open") {
            self.opening_failed(view, &format!("Cannot ask for a folder: {reason}"));
        }
        view.request_frame();
    }

    pub(super) fn folder_chosen(&mut self, view: View, path: Option<String>) {
        let Some((wanted, connection)) = self.starting.wanted.take() else { return };
        // Nothing chosen: whatever asked for it is still there.
        let Some(path) = path else { return };
        let (tx, rx) = mpsc::channel();
        let (route, waker) = (connection.clone(), view.waker());
        let adding = std::thread::Builder::new().name("add-project".into()).spawn(move || {
            if tx.send(projects::add(&route, &path)).is_ok() {
                waker.wake();
            }
        });
        if adding.is_ok() {
            self.starting.adding = Some((wanted, connection, rx));
        }
    }

    fn folder_added(&mut self, view: View, wanted: Wanted, connection: &Connection, answer: Result<Workspace, String>) {
        if !self.connection.same(connection) {
            return;
        }
        match answer {
            Ok(ws) => {
                self.starting.folders = None;
                if let Some(bar) = &mut self.bar {
                    bar.projects.refresh();
                }
                let source = self.bar.as_ref().map(|bar| Source::of(&ws, bar));
                match (&mut self.starting.card, wanted, source) {
                    (Some(card), Wanted::Card, Some(source)) => card.change(view, Change::Project(source)),
                    (None, Wanted::Card, Some(source)) => self.compose(view, source, false),
                    (_, Wanted::Project, _) => self.resume_or_open(view, &ws),
                    (_, Wanted::Card, None) => {}
                }
                view.waker().wake();
            }
            Err(reason) => {
                if let Some(folders) = &mut self.starting.folders {
                    self.starting.wanted = Some((wanted, connection.clone()));
                    folders.failed(reason);
                } else if let Some(card) = &mut self.starting.card {
                    card.failed(reason);
                } else {
                    self.opening_failed(view, &reason);
                }
            }
        }
        view.request_frame();
    }

    /// The folder may be a project already, with work going on in it.
    fn resume_or_open(&mut self, view: View, ws: &Workspace) {
        let open = self.bar.as_ref().and_then(|bar| {
            let known = bar.projects.workspaces.iter().find(|known| known.id == ws.id)?;
            bar.workspace_terminal(known)
        });
        match open {
            Some(id) => self.look_at(view, id),
            None => self.open_workspace_tab(view, ws.id.clone()),
        }
    }

    /// Tells the control channel what a Copy left on the pasteboard.
    pub(super) fn copy_told(&mut self, view: View, event: &Event) {
        if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
            reply_text(&view.pasteboard_text().unwrap_or_default());
        }
    }

    /// The card, or the folders over it, get every event that is for what
    /// is in front.
    pub(super) fn starting_input(&mut self, view: View, event: &Event) -> bool {
        let taken = self.starting_event(view, event);
        self.starting.keep_words();
        taken
    }

    fn starting_event(&mut self, view: View, event: &Event) -> bool {
        if let Event::Folder(path) = event {
            self.folder_chosen(view, path.clone());
            return true;
        }
        if !self.starting.in_front() {
            return false;
        }
        if self.connection.retired() {
            self.starting.folders = None;
            self.put_card_away(view);
            return false;
        }
        let (size, scale) = (self.size, self.glyphs.scale);
        match event {
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Picture(_) | Event::Text(_) | Event::Drop { .. } | Event::Marked { .. } | Event::Scroll(_)
            | Event::Copy | Event::Left => {}
            Event::Command(number) => {
                match Command::numbered(*number) {
                    Some(Command::NewWorkspace) if self.starting.card.is_some() => self.starting.folders = None,
                    Some(Command::SelectAll) => match (&mut self.starting.folders, &mut self.starting.card) {
                        (Some(folders), _) => folders.select_all(),
                        (None, Some(card)) => card.select_all(),
                        (None, None) => {}
                    },
                    // ⌘E opens the field of the project's setup.
                    Some(Command::UseSelectionForFind) => {
                        if let (None, Some(card)) = (&self.starting.folders, &mut self.starting.card) {
                            card.edit_setup();
                        }
                    }
                    Some(Command::CloseTerminal) if self.starting.folders.take().is_none() => self.put_card_away(view),
                    Some(Command::CloseTerminal) => {}
                    // A history is never emptied out of sight.
                    Some(Command::ClearScrollback) => {}
                    Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                    Some(_) => {
                        self.starting.folders = None;
                        self.put_card_away(view);
                        return false;
                    }
                }
                view.request_frame();
                return true;
            }
            _ => return false,
        }
        if let Some(folders) = &mut self.starting.folders {
            let outcome = folders.input(view, event, size, scale);
            self.copy_told(view, event);
            match outcome {
                folders::Outcome::Stay => {}
                folders::Outcome::Close => {
                    self.starting.folders = None;
                    self.starting.wanted = None;
                }
                folders::Outcome::Chosen(path) => self.folder_chosen(view, Some(path)),
            }
            return true;
        }
        let Some(card) = &mut self.starting.card else { return true };
        let outcome = card.input(view, event, size, scale);
        self.copy_told(view, event);
        let Some(card) = &mut self.starting.card else { return true };
        if let Event::Mouse(mouse) = event
            && mouse.kind == MouseKind::Moved
        {
            view.tool_tip(card.tip(mouse.x, mouse.y, size, scale).as_deref());
        }
        match outcome {
            new_workspace::Outcome::Stay => {}
            new_workspace::Outcome::Close => self.put_card_away(view),
            new_workspace::Outcome::Menu(part, rect) => self.card_menu(view, part, rect),
            new_workspace::Outcome::Start => self.start_card(view),
        }
        true
    }

    fn start_card(&mut self, view: View) {
        let (Some(card), Some(_)) = (self.starting.card.take(), &self.bar) else { return };
        let mut order = card.order();
        // As a chat where the card says so and the computer can; a profile
        // in Moonship's words.
        let profile = bar_profile(self.bar.as_ref(), &order.profile);
        // One that is gone is never another: the card stays, and says so.
        if profile.is_none() && !order.profile.is_empty() {
            let mut card = card;
            card.refused(super::finding::gone(&order.profile));
            self.starting.card = Some(card);
            view.request_frame();
            return;
        }
        let program = match &profile {
            Some(profile) => crate::app::new_tab::start_words(profile, order.chat, "", "", "").remove(0),
            None => self.program_for(&order.agent, Some(order.chat)),
        };
        let Some(bar) = &self.bar else { return };
        // Without a word to tell it by, work in the project's folder is a
        // tab of the row that folder has. An earlier Moonship keeps one row
        // for a folder whatever it is called.
        if order.place == Place::Folder
            && order.files.is_empty()
            && (order.words.trim().is_empty() || !bar.projects.named_workspaces)
            && let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == order.source.id).cloned()
        {
            native::set_pointer(Pointer::Arrow);
            view.tool_tip(None);
            view.request_frame();
            if let Some(profile) = profile {
                let model = if order.default || !order.choice.model.is_empty() { (order.choice.model.as_str(), order.choice.effort.as_str()) } else { (profile.model.as_str(), profile.effort.as_str()) };
                return self.open_profile_in(view, Some(ws), &profile, order.chat, model);
            }
            return match agents::Agent::named(order.agent.strip_prefix("chat:").unwrap_or(&order.agent)) {
                Some(agent) => self.open_agent_in(view, Some(ws), agent, Some(order.chat)),
                None => self.open_workspace_tab(view, ws.id),
            };
        }
        let chat = program.starts_with("chat:");
        order.agent = program;
        self.starting.count += 1;
        let start = Start::new(view, self.starting.count, card.connection.clone(), &bar.projects, order);
        let name = start.name();
        self.starting.starts.push(start);
        self.await_start(view, self.starting.count, name);
        self.opening_chat(chat);
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        self.list_starts(view);
        view.request_frame();
    }

    fn await_start(&mut self, view: View, id: u64, name: String) {
        let answer = self.wait_for_start(view, id, name);
        self.starting.awaited = Some((id, answer));
    }

    pub(super) fn change_card(&mut self, view: View, change: Change) {
        if matches!(change, Change::Folder) {
            return self.want_folder(view, Wanted::Card);
        }
        // What was chosen last stands there next time, and behind the "+".
        if let Change::Form(chat) = change {
            self.set_open_as(view, chat);
        }
        if let Some(card) = &mut self.starting.card {
            card.change(view, change);
        }
    }

    /// The card for a project, with the field of its setup open: from the
    /// "Setup Command…" of its menu.
    pub(super) fn setup_command(&mut self, view: View, id: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == id) else { return };
        let Some(source) = bar.projects.main(&ws.root).map(|ws| Source::of(ws, bar)) else { return };
        if self.starting.card.is_none() {
            self.compose(view, source, false);
        }
        if let Some(card) = &mut self.starting.card {
            card.edit_setup();
        }
    }

    /// The same words for a project of another computer.
    pub(super) fn card_elsewhere(&mut self, view: View, computer: &str, id: &str) {
        self.put_card_away(view);
        if self.go_to(view, computer)
            && let Some(bar) = &self.bar
            && let Some(source) = bar.projects.workspaces.iter().find(|ws| ws.id == id).map(|ws| Source::of(ws, bar))
        {
            self.compose(view, source, false);
        }
    }

    /// A press on one that is being made, or could not be.
    pub(super) fn open_start(&mut self, view: View, id: u64) {
        let starts = &mut self.starting.starts;
        let Some(at) = starts.iter().position(|start| start.id == id) else { return };
        if starts[at].failed().is_none() {
            let (route, name) = (starts[at].connection.clone(), starts[at].name());
            if self.connection.same(&route) || self.go_to(view, route.name()) {
                self.await_start(view, id, name);
            }
            return;
        }
        let start = starts.remove(at);
        self.list_starts(view);
        if !self.connection.same(&start.connection) && !self.go_to(view, start.connection.name()) {
            return;
        }
        self.reopen(view, start);
    }

    pub(super) fn dismiss_start(&mut self, view: View, id: u64) {
        self.starting.starts.retain(|start| start.id != id || start.underway());
        self.list_starts(view);
    }

    /// The card as it was, with what went wrong. What was begun since stays
    /// for the next one.
    fn reopen(&mut self, view: View, start: Start) {
        let Some(bar) = &self.bar else { return };
        let says = start.failed().unwrap_or_default().to_owned();
        self.starting.card = Some(NewWorkspace::again(view, bar, self.connection.clone(), start.order, says));
        view.request_frame();
    }

    /// Takes what came in from the workers.
    pub(super) fn tend_starts(&mut self, view: View) {
        // Later than this whoever asked has gone on with something else.
        let early = self.starting.early.take().filter(|since| since.elapsed() < Duration::from_secs(10));
        if early.is_some() {
            self.new_selected_workspace(view);
            if self.starting.early.is_some() {
                self.starting.early = early;
            }
        }
        let changed = self.starting.card.as_mut().is_some_and(|card| card.wake(view)) | self.starting.folders.as_mut().is_some_and(Folders::wake);
        if changed {
            view.request_frame();
        }
        // A setup that was changed is so in the list, for the next card.
        if self.starting.card.as_mut().is_some_and(NewWorkspace::kept)
            && let Some(bar) = &mut self.bar
        {
            bar.projects.refresh();
        }
        if let Some((.., answer)) = &self.starting.adding {
            let answer = match answer.try_recv() {
                Err(mpsc::TryRecvError::Empty) => None,
                Err(_) => Some(Err("The folder could not be added. Try again.".to_owned())),
                Ok(answer) => Some(answer),
            };
            if let Some(answer) = answer
                && let Some((wanted, connection, _)) = self.starting.adding.take()
            {
                self.folder_added(view, wanted, &connection, answer);
            }
        }
        let news: Vec<_> = self.starting.starts.iter_mut().filter_map(Start::poll).collect();
        for item in news {
            match item {
                News::Made { id, terminal, warning } => self.start_made(view, id, terminal, warning),
                News::Failed(id) => self.start_failed(view, id),
            }
        }
        self.list_starts(view);
    }

    fn start_made(&mut self, view: View, id: u64, terminal: u32, warning: Option<String>) {
        let Some(start) = self.starting.starts.iter().find(|start| start.id == id) else { return };
        let route = start.connection.clone();
        if let Some(bar) = self.bar_of(&route) {
            bar.projects.refresh();
            if warning.is_some() {
                bar.word = warning;
            }
        }
        if self.waits_for(id)
            && let Some((_, answer)) = self.starting.awaited.take_if(|(awaited, _)| *awaited == id)
        {
            self.park_editor();
            let _ = answer.send(Ok(terminal));
        }
        view.waker().wake();
    }

    fn start_failed(&mut self, view: View, id: u64) {
        if !self.waits_for(id) {
            return;
        }
        // Whoever waits for it sees at once what is wrong, with everything
        // as it was written.
        self.stop_waiting(view);
        if let Some(at) = self.starting.starts.iter().position(|start| start.id == id) {
            let start = self.starting.starts.remove(at);
            self.reopen(view, start);
        }
    }

    /// Tells each computer's list of those on their way to it.
    pub(super) fn list_starts(&mut self, view: View) {
        let mut starts = std::mem::take(&mut self.starting.starts);
        starts.retain(|start| self.bar_of(&start.connection).is_none_or(|bar| !start.settled(&bar.projects)));
        let mut changed = false;
        let routes: Vec<_> = std::iter::once(self.connection.clone()).chain(self.fleet.routes()).collect();
        for route in routes {
            let Some(bar) = self.bar_of(&route) else { continue };
            let rows: Vec<_> = starts
                .iter()
                .filter(|start| start.connection.same(&route) && !start.listed(&bar.projects))
                .map(Start::row)
                .collect();
            if bar.starting != rows {
                bar.starting = rows;
                changed = true;
            }
        }
        self.starting.starts = starts;
        if changed {
            self.update_groups(view);
            if let Some(bar) = &mut self.bar {
                bar.lay_out(self.size, self.glyphs.scale);
            }
            view.request_frame();
        }
    }

    pub(super) fn bar_of(&mut self, route: &Connection) -> Option<&mut Bar> {
        if self.connection.same(route) { self.bar.as_mut() } else { self.fleet.bar_mut(route) }
    }

    /// Draws what is in front. Where the caret is tells an input method
    /// where to put its candidates.
    pub(super) fn draw_starting(&self, view: View, marks: &mut Vec<Mark<'_>>) {
        let Some(bar) = &self.bar else { return };
        let (size, scale) = (self.size, self.glyphs.scale);
        let caret = match (&self.starting.folders, &self.starting.card) {
            (Some(folders), _) => Some(folders.draw(size, scale, &self.theme, marks)),
            (None, Some(card)) => card.draw(bar, size, scale, &self.theme, marks),
            (None, None) => None,
        };
        if let Some(at) = caret {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_starting(&self) -> String {
        let (size, scale) = (self.size, self.glyphs.scale);
        match (&self.starting.folders, &self.starting.card) {
            (Some(folders), _) => folders.describe(size, scale),
            (None, Some(card)) => card.describe(size, scale),
            (None, None) => String::new(),
        }
    }
}

/// The profile of this id that the computer in the window lists.
fn bar_profile(bar: Option<&Bar>, id: &str) -> Option<crate::app::new_tab::Profile> {
    bar?.projects.profiles.as_ref()?.iter().find(|profile| !id.is_empty() && profile.id == id).cloned()
}

