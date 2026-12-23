//! From "New Work" to its first Terminal: the page in the Main area new
//! work is written on, the folder a new project is in, and those that are
//! being made while the user goes on.
use super::*;
use crate::app::{
    folders::{self, Folders},
    kept,
    new_workspace::{self, Change, NewWorkspace, Part, Place, Room, Source},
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

/// Said on a card that holds an issue's words, of the person's own.
const KEPT_ASIDE: &str = "Your earlier draft is kept, and comes back once this one is started or left.";

#[derive(Default)]
pub(super) struct Starting {
    card: Option<NewWorkspace>,
    folders: Option<Folders>,
    /// What was written on the card and not started, and that as its file
    /// has it for the next window.
    draft: String,
    written: String,
    /// Why that file could not be read, where it could not: it is never
    /// written over, and the page says so.
    unread: Option<String>,
    /// The pictures and files that were on it, by their paths: for as long
    /// as the window is open, never in the file.
    files: Vec<String>,
    /// The profile chosen on it by hand, the same: it comes back with them;
    /// and so does whether its agent opens as a chat.
    chosen: Option<String>,
    form: Option<bool>,
    /// What was written before an issue's words took the card: it comes
    /// back once that card is sent or left.
    aside: Option<(String, Vec<String>, Option<String>)>,
    /// The profile whose sign-in a Return on it opened, signed out then.
    signing: Option<String>,
    starts: Vec<Start>,
    count: u64,
    /// Tells the window the Terminal of the one it waits for.
    awaited: Option<(u64, mpsc::Sender<Result<u32, String>>)>,
    /// The card was asked for before the projects were known: since when it
    /// is waited for, and of which folder (`compose_for`), if not of the
    /// project in front then.
    early: Option<(Instant, Option<(String, bool)>)>,
    wanted: Option<(Wanted, Connection)>,
    adding: Option<(Wanted, Connection, Added)>,
    /// The page asked for pictures and files with its "+": they go with
    /// its words, also once it is put away.
    asked_files: bool,
    /// The page is up because the window had nothing else to show; and it
    /// was left for something that is not shown yet, so it does not come
    /// back before something was.
    auto: bool,
    declined: bool,
}

impl Starting {
    /// Whether the page or the folders of a computer are in front of what
    /// the window shows.
    pub(super) fn in_front(&self) -> bool {
        self.card.is_some() || self.folders.is_some()
    }

    /// Whether new work is written: the page is in the Main area.
    pub(super) fn writing(&self) -> bool {
        self.card.is_some()
    }

    /// Whether the folders of a computer are shown, over everything.
    pub(super) fn choosing(&self) -> bool {
        self.folders.is_some()
    }

    pub(super) fn card(&self) -> Option<&NewWorkspace> {
        self.card.as_ref()
    }

    /// The page, for talking to write on (voice, 0.29).
    pub(super) fn card_mut(&mut self) -> Option<&mut NewWorkspace> {
        self.card.as_mut()
    }

    /// The keys go to the page's words again.
    pub(super) fn write_again(&mut self) {
        if let Some(card) = &mut self.card {
            card.write_again();
        }
    }

    /// Keeps what the page says, as typing does.
    pub(super) fn keep(&mut self) {
        self.keep_words();
    }

    fn words_file() -> Option<PathBuf> {
        kept::path("drafts", &["new workspace"])
    }

    /// The words of last time, also of a window that is gone. A file of them
    /// that is there and cannot be read is not taken for none.
    fn take_words(&mut self) -> String {
        if self.draft.is_empty() && self.written.is_empty() {
            let read = Self::words_file().map_or(Ok(None), |path| kept::read(&path));
            let read = read.and_then(|bytes| bytes.map(|b| String::from_utf8(b).map_err(|_| "they are not text".to_owned())).transpose());
            (self.draft, self.unread) = match read {
                Ok(words) => (words.unwrap_or_default(), None),
                Err(why) => (String::new(), Some(why)),
            };
            self.written = self.draft.clone();
        }
        std::mem::take(&mut self.draft)
    }

    /// What the page says where the words of last time could not be read.
    fn unread_words(&self) -> Option<String> {
        let why = self.unread.as_deref()?;
        Some(format!("The words written here last time could not be read ({why}): what you write now is not kept until they can be."))
    }

    fn take_files(&mut self) -> Vec<String> {
        std::mem::take(&mut self.files)
    }

    fn keep_words(&mut self) {
        // Never over words that could not be read.
        if self.unread.is_some() {
            return;
        }
        // The person's words are kept, not an issue's over them.
        // What is linked goes with them, as the page reads it back (0.31).
        let words = match &self.aside {
            Some((aside, ..)) => aside.clone(),
            None => self.card.as_ref().map_or_else(|| self.draft.clone(), |card| card.composer.text().to_owned()),
        };
        if words != self.written && Self::words_file().is_some_and(|path| kept::put(&path, words.as_bytes()).is_ok()) {
            self.written = words;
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
    /// The page for the project in front, or the one used last. Where it
    /// is there, the keys go to its words again.
    pub(super) fn new_selected_workspace(&mut self, view: View) {
        if self.starting.writing() {
            return self.write_on(view);
        }
        let Some(bar) = &self.bar else { return };
        if let Some(source) = bar.creation_source().map(|ws| Source::of(ws, bar)) {
            self.compose(view, Some(source), false);
        } else if bar.projects.ready {
            self.want_folder(view, Wanted::Card);
        } else if let Some(reason) = bar.projects.error.clone() {
            self.opening_failed(view, &reason);
        } else {
            self.starting.early = Some((Instant::now(), None));
        }
    }

    /// From a row: a checkout of its own goes on from its branch. The
    /// project's own folder starts where the project does.
    pub(super) fn new_workspace(&mut self, view: View, id: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == id) else { return };
        // Nothing branches from a temp project before it is kept.
        let here = ws.linked() && !ws.temp;
        let source = if here { Some(ws) } else { bar.projects.main(&ws.root) };
        if let Some(source) = source.map(|ws| Source::of(ws, bar)) {
            self.compose(view, Some(source), here);
        }
    }

    /// Opens the card for a project, by its folder.
    pub(super) fn new_workspace_of(&mut self, view: View, project: &str) {
        self.compose_for(view, project, false);
    }

    /// Opens the page for the project of a workspace.
    pub(super) fn new_work_at(&mut self, view: View, workspace: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.find(workspace) else { return };
        // A temp project is of no other project.
        let project = if ws.temp { Some(ws) } else { bar.projects.main(&ws.root) };
        if let Some(source) = project.map(|ws| Source::of(ws, bar)) {
            self.compose(view, Some(source), false);
        }
    }

    /// Opens the card for the project a folder is in, or, if `here`, from the
    /// branch checked out in it. While the projects are being read, as those
    /// of a computer just gone to are, it opens once they tell of that
    /// folder: never for another. A folder, not a row's id: the rows shown
    /// until then have ids of their own.
    fn compose_for(&mut self, view: View, folder: &str, here: bool) {
        let Some(bar) = &self.bar else { return };
        let projects = &bar.projects;
        let known = if here { projects.saved().find(|ws| ws.folder == folder) } else { projects.main_of(folder) };
        match known.map(|ws| Source::of(ws, bar)) {
            Some(source) => self.compose(view, Some(source), here),
            None if projects.error.is_none() && (!projects.ready || projects.busy() && !self.connection.stale()) => {
                self.starting.early = Some((Instant::now(), Some((folder.to_owned(), here))));
            }
            // Not known any more: the card asks for the project itself.
            None => self.new_selected_workspace(view),
        }
    }

    fn compose(&mut self, view: View, source: Option<Source>, here: bool) {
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
            self.starting.early = Some((Instant::now(), source.map(|source| (source.folder, here))));
            return;
        }
        let draft = (self.starting.take_words(), self.starting.take_files());
        let (chosen, form) = (self.starting.chosen.take(), self.starting.form.take());
        let kept = self.starting.unread_words().map(|why| (why, true)).or_else(|| self.starting.aside.is_some().then(|| (KEPT_ASIDE.to_owned(), false)));
        let card = NewWorkspace::open(view, bar, self.connection.clone(), source, here, draft).with_form(self.settings.chat).with_form_chosen(form).with_chosen(chosen).with_kept_note(kept);
        self.starting.card = Some(card.signing_in(self.starting.signing.as_deref()));
        self.starting.auto = false;
        self.pressed = None;
        self.lay_page(view);
        view.request_frame();
    }

    /// The page comes over what is in front, which waits under it, and has
    /// the keys.
    fn lay_page(&mut self, view: View) {
        self.set_aside();
        self.editors.lay_page();
        self.shipping.let_go();
        self.explorer.focused = false;
        self.tell_page(view);
    }

    /// The page is not there any more: what was in front of it waits in its
    /// tab, and what was under it is there again.
    fn lift_page(&mut self, view: View) {
        self.park_editor();
        self.editors.lift_page();
        self.shipping.let_go();
        self.explorer.focused = false;
        self.tell_page(view);
    }

    /// Puts the card away. What is on it is there again the next time.
    pub(super) fn put_card_away(&mut self, view: View) {
        if self.starting.card.is_some() {
            self.close_page_picker(view);
        }
        if std::mem::take(&mut self.starting.auto) {
            self.starting.declined = self.bar.as_ref().is_some_and(Bar::nothing);
        }
        if let Some(card) = self.starting.card.take() {
            self.starting.files = card.paths();
            self.starting.draft = card.composer.text().to_owned();
            self.starting.chosen = card.chosen_by_hand();
            self.starting.form = card.form_chosen();
            // An issue's card left: what was written before it is back.
            if let Some((draft, files, chosen)) = self.starting.aside.take() {
                (self.starting.draft, self.starting.files, self.starting.chosen) = (draft, files, chosen);
            }
            self.lift_page(view);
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
            self.tell_failure(view, &format!("Cannot ask for a folder: {reason}"));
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
            if let (Wanted::Card, Some(card)) = (wanted, &mut self.starting.card) {
                card.adding_folder();
            }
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
                    (Some(card), Wanted::Card, Some(source)) => {
                        card.change(view, Change::Project(source));
                        card.just_added();
                        // Return was pressed while it was read: it starts now.
                        if card.take_waiting() {
                            self.start_card(view);
                        }
                    }
                    (None, Wanted::Card, Some(source)) => self.compose(view, Some(source), false),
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

    /// Where the page is, and how large: the Main area of the window.
    fn page_room(&self) -> Option<Room> {
        let bar = self.bar.as_ref()?;
        Some(Room { size: self.size, area: bar.main_area(), scale: self.glyphs.scale, keys: self.agent_picker.is_none() && !self.panel_has_keys() })
    }

    /// Whether a point is on the page rather than on what lies beside it or
    /// over it: the list over a narrow window, the panel, the strip.
    fn on_page(&self, x: f64, y: f64) -> bool {
        self.bar.as_ref().is_some_and(|bar| bar.main_area().contains(x, y) && !bar.owns(x) && !bar.panel_covers(x))
    }

    /// Leaves the page for what was chosen in the Sidebar: what is written
    /// on it stays for the next time.
    pub(super) fn leave_new_work(&mut self, view: View, action: &sidebar::Action) {
        let leaves = !matches!(action, sidebar::Action::Hide | sidebar::Action::Notice | sidebar::Action::New | sidebar::Action::Computer(_) | sidebar::Action::Fold { .. });
        if leaves && self.starting.card.is_some() {
            self.put_card_away(view);
        }
    }

    /// Chat | Terminal on the page: how what it starts opens.
    fn new_work_form(&mut self, view: View, chat: bool) {
        self.change_card(view, Change::Form(chat));
        view.request_frame();
    }

    /// The page, or the folders over it, get every event that is for what
    /// is in front; the Sidebar, the strip and the panel stay in reach
    /// beside the page, and what of its project stands in front of it has
    /// its own.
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
        if let Event::Files(paths) = event
            && std::mem::take(&mut self.starting.asked_files)
        {
            match &mut self.starting.card {
                Some(card) => card.attach_files(paths),
                None => self.starting.files.extend(paths.iter().cloned()),
            }
            view.request_frame();
            return true;
        }
        if !self.starting.in_front() {
            return false;
        }
        // Settings, a page over the page, has what is pressed and typed, and
        // the commands that are its own; any other puts both away.
        if self.screen.is_some() {
            let its = match event {
                Event::Command(number) => Command::numbered(*number).is_none_or(super::setting_card::answers),
                _ => true,
            };
            if its {
                return false;
            }
        }
        if self.connection.retired() {
            self.starting.folders = None;
            self.put_card_away(view);
            return false;
        }
        let over = self.starting.choosing();
        if !over && !self.writes() {
            return self.before_page(view, event);
        }
        // The panel beside the page has its own, and so have the forms it
        // opens; and what the list and the panel over a narrow window have
        // of Esc comes before the page's.
        if !over && (self.pull_request.is_some() || self.shipping.switching() || self.for_panel(event)) {
            return false;
        }
        if let Event::Key(key) = event
            && !over
            && key.kind == Some(KeyKind::Down)
            && key.code == ESCAPE
            && !key.composing
            && self.bar.as_ref().is_some_and(|bar| bar.peeking() || bar.panel_over().is_some())
        {
            return self.let_go(view);
        }
        let (size, scale) = (self.size, self.glyphs.scale);
        match event {
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Picture(_) | Event::Text(_) | Event::Drop { .. } | Event::Marked { .. } | Event::Scroll(_)
            | Event::Copy | Event::Left => {}
            Event::Command(number) => {
                match Command::numbered(*number) {
                    Some(Command::NewWorkspace) if let Some(card) = &mut self.starting.card => {
                        self.starting.folders = None;
                        card.write_again();
                    }
                    Some(Command::SelectAll) => match (&mut self.starting.folders, &mut self.starting.card) {
                        (Some(folders), _) => folders.select_all(),
                        (None, Some(card)) => card.select_all(),
                        (None, None) => {}
                    },
                    // ⌘E chooses a new branch and opens the card of its
                    // details.
                    Some(Command::UseSelectionForFind) => {
                        let room = self.page_room();
                        if let (None, Some(card), Some(bar), Some(room)) = (&self.starting.folders, &mut self.starting.card, &self.bar, room) {
                            card.turn_details(bar, room);
                        }
                    }
                    // With nothing behind it, the page stays.
                    Some(Command::CloseTerminal) if self.starting.folders.take().is_none() && !self.nothing_behind() => self.put_card_away(view),
                    Some(Command::CloseTerminal) => {}
                    // A history is never emptied out of sight.
                    Some(Command::ClearScrollback) => {}
                    Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                    Some(command) if !over && let Some(done) = self.page_command(view, command) => return done,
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
        // What is pressed beside the page is the window's; the page has
        // the rest, and nothing goes on to the workspace behind it. A
        // pointer that is held stays with what it was pressed on.
        let page = match event {
            Event::Mouse(mouse) => {
                let held = matches!(mouse.kind, MouseKind::Dragged | MouseKind::Up);
                if held && self.pressed.is_some() {
                    return false;
                }
                let within = self.held.is_none() && self.on_page(mouse.x, mouse.y);
                if mouse.kind == MouseKind::Down {
                    self.middle_pressed = within;
                }
                within || held && self.middle_pressed
            }
            Event::Scroll(scroll) => self.on_page(scroll.x, scroll.y),
            _ => true,
        };
        if !page {
            if let Event::Mouse(mouse) = event {
                // A press beside the page puts the card of a branch's
                // details away.
                if mouse.kind == MouseKind::Down
                    && let Some(card) = &mut self.starting.card
                {
                    card.close_options();
                }
                let room = self.page_room();
                if mouse.kind == MouseKind::Moved
                    && let (Some(card), Some(room), Some(bar)) = (&mut self.starting.card, room, &self.bar)
                {
                    card.input(view, &Event::Left, bar, room);
                }
                // The project's tabs are pressed and moved, the window's
                // edges dragged, and it is moved by its top, as with a
                // Terminal in front.
                return self.chrome_input(view, event);
            }
            return false;
        }
        if matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Down) && self.page_takes_keys(view, event) {
            return true;
        }
        if matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Moved) {
            self.forget_pointer(view);
        }
        let Some(room) = self.page_room() else { return true };
        let (Some(card), Some(bar)) = (&mut self.starting.card, &self.bar) else { return true };
        let outcome = card.input(view, event, bar, room);
        self.copy_told(view, event);
        let nothing_behind = self.nothing_behind();
        let (Some(card), Some(bar)) = (&mut self.starting.card, &self.bar) else { return true };
        if let Event::Mouse(mouse) = event
            && mouse.kind == MouseKind::Moved
        {
            view.tool_tip(card.tip(mouse.x, mouse.y, bar, room).as_deref());
        }
        let route = card.connection.clone();
        match outcome {
            new_workspace::Outcome::Stay => {}
            // With nothing behind it, the page stays.
            new_workspace::Outcome::Close if nothing_behind => {}
            new_workspace::Outcome::Close => self.put_card_away(view),
            new_workspace::Outcome::Folder => self.want_folder(view, Wanted::Card),
            new_workspace::Outcome::Form(chat) => self.new_work_form(view, chat),
            new_workspace::Outcome::Menu(Part::Agent, rect) => self.pick_agent(view, rect),
            new_workspace::Outcome::Menu(_, rect) => self.card_menu(view, rect),
            new_workspace::Outcome::Start => self.start_card(view),
            // The project's page in Settings, where its setup is changed;
            // the page stays behind it (0.31).
            new_workspace::Outcome::Settings => {
                if let Some(root) = card.source.as_ref().map(|source| source.root.clone()) {
                    let computer = Some(route.name().to_owned());
                    self.open_projects(view, crate::app::projects_page::Pick::Project(root), computer);
                    self.show_project_tab("setup");
                }
            }
            // "Make This the Default for orbit": its computer keeps where
            // the project's work goes from now.
            new_workspace::Outcome::Always(folder) => {
                if let Some(root) = card.source.as_ref().map(|source| source.root.clone()) {
                    let place = match folder {
                        Some(true) => "folder",
                        Some(false) => "branch",
                        None => "none",
                    };
                    self.set_always_place(view, &route, &root, place);
                }
            }
            new_workspace::Outcome::Files => {
                self.starting.asked_files = true;
                if let Err(reason) = view.choose_files("Choose pictures or files to send", "Add") {
                    self.starting.asked_files = false;
                    eprintln!("moonship: {reason}");
                }
            }
            new_workspace::Outcome::Resume(conversation) => {
                self.put_card_away(view);
                self.resume_conversation(view, route, conversation, None);
            }
            new_workspace::Outcome::Conversations => {
                self.put_card_away(view);
                self.handle(view, Event::Command(Command::ResumeConversation as isize));
            }
        }
        true
    }

    /// The agent, its account, model and effort: the chip of the page's
    /// composer opens the agent picker in *choose* under it, on what the
    /// page has chosen, for its computer.
    fn pick_agent(&mut self, view: View, chip: Rect) {
        let Some(card) = &self.starting.card else { return };
        let (connection, chosen) = (card.connection.clone(), card.chosen());
        self.choose_agent(view, &connection, chip, &chosen);
    }

    /// What the picker the page opened chose: the page takes it.
    pub(super) fn page_chose(&mut self, view: View, chosen: &crate::app::agent_picker::Chosen) {
        if let Some(card) = &mut self.starting.card {
            card.take(view, chosen);
            view.request_frame();
        }
    }

    /// The picker the page opened made what is chosen the default of the
    /// profile `id`, or no more: on the page it stays chosen either way.
    pub(super) fn page_holds(&mut self, id: &str) {
        if let Some(card) = &mut self.starting.card {
            card.hold_choice(id);
        }
    }

    /// The picker goes with the page that opened it.
    fn close_page_picker(&mut self, view: View) {
        if self.agent_picker.is_some() {
            self.close_agent_picker(view);
        }
    }

    fn start_card(&mut self, view: View) {
        if self.starting.card.is_some() {
            self.close_page_picker(view);
        }
        // A profile its computer read as signed out could only fail: its
        // sign-in opens as the Agents page opens it, and what is written
        // waits on the page for it.
        if let Some((computer, profile)) = self.starting.card.as_ref().and_then(|card| Some((card.connection.name().to_owned(), card.signed_out()?.clone()))) {
            self.starting.signing = Some(profile.id.clone());
            self.put_card_away(view);
            self.sign_in_on(view, &computer, &profile);
            return;
        }
        self.starting.signing = None;
        // Without a project, Return asks for its folder first; while that
        // is read, it waits, and starts once it is.
        if let Some(card) = self.starting.card.as_mut().filter(|card| card.source.is_none()) {
            if card.adding() {
                card.wait_for_folder();
                view.request_frame();
                return;
            }
            return self.want_folder(view, Wanted::Card);
        }
        // Its folder made a project a moment ago: Return waits for the
        // list to have its row, and starts once it does.
        if let (Some(card), Some(bar)) = (self.starting.card.as_mut(), &self.bar)
            && card.unlisted(bar)
        {
            card.wait_for_folder();
            view.request_frame();
            return;
        }
        let (Some(card), Some(_)) = (self.starting.card.take(), &self.bar) else { return };
        self.lift_page(view);
        let mut order = card.order();
        // As a chat where the card says so and the computer can; a profile
        // in Moonship's words.
        let profile = bar_profile(self.bar.as_ref(), &order.profile);
        // A profile whose plan is used up starts its fallback, and says so.
        let profile = self.fall_back_order(&card.connection.clone(), profile, &mut order);
        // One that is gone is never another: the card stays, and says so.
        if profile.is_none() && !order.profile.is_empty() {
            let mut card = card;
            card.refused(super::finding::gone(&order.profile));
            self.starting.card = Some(card);
            self.lay_page(view);
            view.request_frame();
            return;
        }
        self.keep_open_as(view, card.form_chosen());
        // An issue's card sent: what was written before it is back.
        if let Some((draft, files, chosen)) = self.starting.aside.take() {
            (self.starting.draft, self.starting.files, self.starting.chosen) = (draft, files, chosen);
        }
        let program = match &profile {
            Some(profile) => crate::app::new_tab::start_words(profile, order.chat, "", "").remove(0),
            None => self.program_for(&order.agent, Some(order.chat)),
        };
        let Some(bar) = &self.bar else { return };
        // Without a word to tell it by, work in the project's folder is a
        // tab of the row that folder has. An earlier Moonship keeps one row
        // for a folder whatever it is called.
        let tab = (order.place == Place::Folder && order.files.is_empty() && (order.words.trim().is_empty() || !bar.projects.named_workspaces))
            .then(|| bar.projects.workspaces.iter().find(|ws| ws.id == order.source.id).cloned())
            .flatten();
        if let Some(ws) = tab {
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
        // Add Project…: the Projects page at Add, on the card's computer;
        // what was written stays with the card.
        if matches!(change, Change::AddProject) {
            let computer = self.starting.card.as_ref().map(|card| card.connection.name().to_owned());
            return self.open_projects(view, crate::app::projects_page::Pick::Add, computer);
        }
        if let Some(card) = &mut self.starting.card {
            card.change(view, change);
        }
    }

    /// The same words for a project of another computer.
    pub(super) fn card_elsewhere(&mut self, view: View, computer: &str, project: &str) {
        self.put_card_away(view);
        if self.go_to(view, computer) {
            self.new_workspace_of(view, project);
        } else {
            // Not to be reached now: the card is where it was, and its words.
            self.new_selected_workspace(view);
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
        // What was begun since is kept aside while this card is up.
        if self.starting.aside.is_none() && (!self.starting.draft.trim().is_empty() || !self.starting.files.is_empty()) {
            self.starting.aside = Some((std::mem::take(&mut self.starting.draft), std::mem::take(&mut self.starting.files), self.starting.chosen.take()));
        }
        let kept = self.starting.aside.is_some().then(|| (KEPT_ASIDE.to_owned(), false));
        self.starting.card = Some(NewWorkspace::again(view, bar, self.connection.clone(), start.order, says).with_kept_note(kept));
        self.lay_page(view);
        view.request_frame();
    }

    /// Whether the window would show nothing without the page.
    fn nothing_behind(&self) -> bool {
        self.bar.as_ref().is_some_and(Bar::nothing)
    }

    /// A window with nothing to show shows the page, on the project in
    /// front or used last, or, with none, on none: its folder is asked for.
    /// What comes to be shown puts that page away, its words kept; and
    /// once it was left for something still to come it waits for that.
    pub(super) fn tend_empty(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        // A project forgotten while the page is on it: the page goes on
        // with the one in front or used last, or with none.
        if bar.projects.ready
            && let Some(card) = &mut self.starting.card
            && card.follow_list(view, bar, || bar.creation_source().map(|ws| Source::of(ws, bar)))
        {
            view.request_frame();
        }
        // A profile set up anew while the page is on it: the chip says what
        // it starts with now, and so does the picker open under it.
        if bar.projects.ready
            && let Some(card) = &mut self.starting.card
            && card.follow_profiles(bar.projects.profiles.as_deref())
        {
            let chosen = card.chosen();
            if let Some(picker) = &mut self.agent_picker {
                picker.follow_chosen(&chosen);
            }
            view.request_frame();
        }
        let listed = match (self.starting.card.as_mut(), &self.bar) {
            (Some(card), Some(bar)) => card.take_listed(bar),
            _ => false,
        };
        if listed {
            self.start_card(view);
        }
        let Some(bar) = &self.bar else { return };
        let nothing = bar.nothing();
        if !nothing {
            self.starting.declined = false;
            if self.starting.auto && self.starting.card.is_some() {
                self.put_card_away(view);
            }
            return;
        }
        let calm = bar.projects.ready
            && !self.starting.declined
            && self.starting.card.is_none()
            && self.starting.folders.is_none()
            && self.starting.adding.is_none()
            && self.starting.awaited.is_none()
            && !self.starting.underway()
            && self.project_actions.startup.is_none()
            && !self.opening()
            && !self.has_dialog()
            && !self.connection.retired()
            && !self.connection.disconnected()
            && !self.connection.stale();
        if !calm {
            return;
        }
        let source = bar.creation_source().map(|ws| Source::of(ws, bar));
        self.compose(view, source, false);
        self.starting.auto = self.starting.card.is_some();
    }

    /// Takes what came in from the workers.
    pub(super) fn tend_starts(&mut self, view: View) {
        // Later than this whoever asked has gone on with something else.
        let early = self.starting.early.take().filter(|(since, _)| since.elapsed() < Duration::from_secs(10));
        if let Some((since, of)) = early {
            match of {
                Some((folder, here)) => self.compose_for(view, &folder, here),
                None => self.new_selected_workspace(view),
            }
            // Still too early: waited for since then, not since now.
            if let Some(again) = &mut self.starting.early {
                again.0 = since;
            }
        }
        let changed = self.starting.card.as_mut().is_some_and(|card| card.wake(view)) | self.starting.folders.as_mut().is_some_and(Folders::wake);
        if changed {
            view.request_frame();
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

    pub(super) fn bar_at(&self, route: &Connection) -> Option<&Bar> {
        if self.connection.same(route) { self.bar.as_ref() } else { self.fleet.bar(route) }
    }

    pub(super) fn bar_of(&mut self, route: &Connection) -> Option<&mut Bar> {
        if self.connection.same(route) { self.bar.as_mut() } else { self.fleet.bar_mut(route) }
    }

    /// Draws the page over the workspace in front, and the branches it
    /// lists over the window. Where the caret is tells an input method
    /// where to put its candidates.
    pub(super) fn draw_new_work(&self, view: View, marks: &mut Vec<Mark<'_>>) {
        let (Some(bar), Some(card), Some(room)) = (&self.bar, &self.starting.card, self.page_room()) else { return };
        let caret = card.draw(bar, room, &self.theme, marks);
        if let Some(at) = caret.filter(|_| self.starting.folders.is_none()) {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    /// Draws the folders of a computer over the window.
    pub(super) fn draw_starting(&self, view: View, marks: &mut Vec<Mark<'_>>) {
        let Some(folders) = &self.starting.folders else { return };
        let at = folders.draw(self.size, self.glyphs.scale, &self.theme, marks);
        view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
    }

    pub(super) fn describe_starting(&self) -> String {
        let (size, scale) = (self.size, self.glyphs.scale);
        let page = match (&self.bar, self.starting.card.as_ref().filter(|_| self.screen.is_none() && self.writes()), self.page_room()) {
            (Some(bar), Some(card), Some(room)) => card.describe(bar, room),
            _ => String::new(),
        };
        match &self.starting.folders {
            Some(folders) => page + &folders.describe(size, scale),
            None => page,
        }
    }
}

/// The profile of this id that the computer in the window lists.
fn bar_profile(bar: Option<&Bar>, id: &str) -> Option<crate::app::new_tab::Profile> {
    bar?.projects.profiles.as_ref()?.iter().find(|profile| !id.is_empty() && profile.id == id).cloned()
}

