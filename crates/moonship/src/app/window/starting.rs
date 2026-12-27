//! From "New Work" to its first Terminal: the page in the Main area new
//! work is written on, the folder a new project is in, and those that are
//! being made while the user goes on.
use super::*;
use crate::app::{
    folders::{self, Folders},
    new_workspace::{self, Change, Drafts, Drawer, NewWorkspace, Of, Part, Place, Room, Source, Work},
    projects::{self, Workspace},
    sidebar::{Goes, Holds},
    starts::{self, Landed, Made, News, Start},
    talk::Fill,
};

type Added = mpsc::Receiver<Result<Workspace, String>>;

/// An agent that says nothing of its work for so long after its start is
/// not at work.
const LANDING: Duration = Duration::from_secs(20);

/// Later than this whoever went to another computer for a page there has
/// gone on with something else.
const REACHING: Duration = Duration::from_secs(30);

/// Where the work of a page goes as it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
enum To {
    /// Where its project's does.
    Usual,
    /// To a new branch from what is checked out in the folder it is for.
    Here,
    /// Into the folder of a piece of work that is there already.
    Work(Work),
}

#[derive(Default)]
pub(super) struct Starting {
    card: Option<NewWorkspace>,
    folders: Option<Folders>,
    /// What was written on the page and not started, for each project.
    drafts: Drafts,
    /// The profile whose sign-in a Return on it opened, signed out then.
    signing: Option<String>,
    starts: Vec<Start>,
    /// The agents just started, until each says that it is at work: on
    /// which computer, and since when.
    landed: Vec<(Connection, Landed, Instant)>,
    /// Tells the window the Terminal of the one it waits for.
    awaited: Option<(u64, mpsc::Sender<Result<u32, String>>)>,
    /// The card was asked for before the projects were known: since when it
    /// is waited for, and of which folder (`compose_for`), if not of the
    /// project in front then.
    early: Option<(Instant, Option<(String, To)>)>,
    /// A folder is being chosen, on which computer, and then being added
    /// there: its page comes in front, or the one that is there goes to it.
    wanted: Option<Connection>,
    adding: Option<(Connection, Added)>,
    /// The draft pictures and files were asked for with the page's "+":
    /// they go with its words, also once the page is put away.
    asked_files: Option<(Of, u64)>,
    /// Another computer is gone to for a page there: the one that was in
    /// front, the one gone to and since when. Once that page is there, Esc
    /// goes back to the first.
    left: Option<(String, String, Instant)>,
    back: Option<String>,
    /// The page is up because the window had nothing else to show; and it
    /// was left for something that is not shown yet, so it does not come
    /// back before something was.
    auto: bool,
    declined: bool,
}

/// New work that goes to another window with its project: the page with all
/// that is on it, what was written before and not started, and those that are
/// being made.
#[derive(Default)]
pub(super) struct Along {
    card: Option<NewWorkspace>,
    signing: Option<String>,
    auto: bool,
    drafts: Drawer,
    starts: Vec<Start>,
    landed: Vec<(Connection, Landed, Instant)>,
    awaited: Option<(u64, mpsc::Sender<Result<u32, String>>)>,
}

impl Along {
    /// Whether this one goes, which is being made.
    pub(super) fn has(&self, start: u64) -> bool {
        self.starts.iter().any(|one| one.id == start)
    }

    /// Whether the page does.
    pub(super) fn writing(&self) -> bool {
        self.card.is_some()
    }
}

impl Starting {
    /// Takes out what goes to another window.
    pub(super) fn part(&mut self, route: &Connection, goes: &Goes) -> Along {
        self.keep();
        let card = self.card.take_if(|card| card.connection.same(route) && card.source.as_ref().map_or(goes.all(), |source| goes.project(&source.root)));
        let starts: Vec<Start> = self.starts.extract_if(.., |start| start.connection.same(route) && goes.project(&start.order.source.root)).collect();
        Along {
            signing: self.signing.take_if(|_| card.is_some()),
            auto: card.is_some() && std::mem::take(&mut self.auto),
            drafts: self.drafts.part(|(computer, root)| computer == route.name() && goes.project(root)),
            landed: self.landed.extract_if(.., |(of, one, _)| of.same(route) && (goes.has(one.terminal) || goes.folder(&one.folder))).collect(),
            awaited: self.awaited.take_if(|(id, _)| starts.iter().any(|start| start.id == *id)),
            starts,
            card,
        }
    }

    /// Puts it in. Its page is on this window's where that is `free` for it;
    /// else what is on it waits in its project.
    fn join(&mut self, view: View, along: Along, free: bool) {
        let Along { card, signing, auto, drafts, starts, landed, awaited } = along;
        self.drafts.join(drafts, card.as_ref().filter(|_| !free).map(NewWorkspace::draft));
        if let Some(mut card) = card.filter(|_| free) {
            card.moved(view);
            (self.card, self.signing, self.auto) = (Some(card), signing, auto);
        }
        self.starts.extend(starts);
        self.landed.extend(landed);
        self.awaited = awaited.or(self.awaited.take());
    }

    /// Whether the page or the folders of a computer are in front of what
    /// the window shows.
    pub(super) fn in_front(&self) -> bool {
        self.card.is_some() || self.folders.is_some()
    }

    /// Whether new work is written: the page is in the Main area.
    pub(super) fn writing(&self) -> bool {
        self.card.is_some()
    }

    /// Whether the page is up for want of anything else to show: what comes
    /// puts it away.
    pub(super) fn gives_way(&self) -> bool {
        self.auto && self.writing()
    }

    /// Whether the folders of a computer are shown, over everything.
    pub(super) fn choosing(&self) -> bool {
        self.folders.is_some()
    }

    /// Shows the folders of a computer for something else than a project.
    pub(super) fn choose_in(&mut self, folders: Folders) {
        (self.folders, self.wanted) = (Some(folders), None);
    }

    pub(super) fn chooser(&mut self) -> Option<&mut Folders> {
        self.folders.as_mut()
    }

    /// What was chosen there is what was wanted.
    pub(super) fn chosen(&mut self) {
        self.folders = None;
    }

    pub(super) fn card(&self) -> Option<&NewWorkspace> {
        self.card.as_ref()
    }

    /// The page, for talking to write on, while the draft that was talked
    /// to is on it.
    pub(super) fn card_with(&mut self, draft: u64) -> Option<&mut NewWorkspace> {
        let there = self.draft() == Some(draft);
        self.card.as_mut().filter(|_| there)
    }

    /// The keys go to the page's words again.
    pub(super) fn write_again(&mut self) {
        if let Some(card) = &mut self.card {
            card.write_again();
        }
    }

    /// The draft on the page, by its number: it keeps that while it goes
    /// from one project to another.
    pub(super) fn draft(&self) -> Option<u64> {
        self.drafts.on_page().map(|(_, id)| id)
    }

    /// Keeps what the page says, as typing does. Where it went to another
    /// project what was written goes along; where nothing was, what is kept
    /// for that one comes onto it.
    pub(super) fn keep(&mut self) {
        let Some(card) = &mut self.card else { return };
        let root = card.source.as_ref().map_or("", |source| &source.root);
        if let Some(theirs) = self.drafts.follow(card.connection.name(), root, || card.draft()) {
            card.go_on(theirs);
        }
        self.drafts.keep(card.composer.text());
        card.tell_kept(self.drafts.says());
    }

    /// Takes the page off, what is on it kept for its project. Whether it
    /// was there.
    fn set_down(&mut self) -> bool {
        self.keep();
        let Some(card) = self.card.take() else { return false };
        self.drafts.close(card.draft());
        true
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
    /// The page for the project in front, or for the folder in front that is
    /// none, or for the project used last. Where it is there, the keys go to
    /// its words again.
    pub(super) fn new_selected_workspace(&mut self, view: View) {
        if self.starting.writing() {
            return self.write_on(view);
        }
        let Some(bar) = &self.bar else { return };
        if let Some(loose) = bar.loose_in_front().map(|ws| ws.id.clone()) {
            self.new_work_at(view, &loose);
        } else if let Some(source) = bar.creation_source().map(|ws| Source::of(ws, bar)) {
            self.compose(view, Some(source), To::Usual);
        } else if bar.projects.ready && !self.main() {
            // A temp project's: the main window knows the project used last.
            self.have_main(view, true, |main, view| main.new_selected_workspace(view));
        } else if bar.projects.ready {
            self.want_folder(view);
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
            self.compose(view, Some(source), if here { To::Here } else { To::Usual });
        }
    }

    /// Opens the card for a project, by its folder.
    pub(super) fn new_workspace_of(&mut self, view: View, project: &str) {
        self.compose_for(view, project, To::Usual);
    }

    /// Opens the page of a workspace's project with that workspace's folder
    /// chosen: what is written goes on there, on the branch it has. A
    /// project's own folder and a temp project have nothing to choose.
    pub(super) fn new_work_at(&mut self, view: View, workspace: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.find(workspace) else { return };
        let (project, to) = if ws.temp || ws.main() {
            (Some(ws), To::Usual)
        } else {
            (bar.projects.main(&ws.root), To::Work(Work::of(ws)))
        };
        if let Some(source) = project.map(|ws| Source::of(ws, bar)) {
            self.compose(view, Some(source), to);
        }
    }

    /// Opens the card for the project a folder is in, or from the branch
    /// checked out in it, or for the work in it. While the projects are being
    /// read, as those of a computer just gone to are, it opens once they tell
    /// of that folder: never for another. A folder, not a row's id: the rows
    /// shown until then have ids of their own.
    fn compose_for(&mut self, view: View, folder: &str, to: To) {
        let Some(bar) = &self.bar else { return };
        let projects = &bar.projects;
        let known = match &to {
            To::Usual => projects.main_of(folder),
            To::Here => projects.saved().find(|ws| ws.folder == folder),
            To::Work(work) => projects.find(&work.id),
        };
        match known {
            Some(ws) if matches!(to, To::Work(_)) => {
                let id = ws.id.clone();
                self.new_work_at(view, &id);
            }
            Some(ws) => {
                let source = Source::of(ws, bar);
                self.compose(view, Some(source), to);
            }
            None if projects.error.is_none() && (!projects.ready || projects.busy() && !self.connection.stale()) => {
                self.starting.early = Some((Instant::now(), Some((folder.to_owned(), to))));
            }
            // Not known any more: the card asks for the project itself.
            None => self.new_selected_workspace(view),
        }
    }

    fn compose(&mut self, view: View, source: Option<Source>, to: To) {
        // What was written on a page of another computer for it comes onto a
        // page here first, and goes with that.
        let brings = source.as_ref().is_some_and(|source| self.starting.drafts.brings(self.connection.name(), &source.root));
        if let Some(there) = source.as_ref().filter(|_| !brings).and_then(|source| self.window_of_page(&source.id)) {
            let computer = self.connection.name().to_owned();
            return self.lead(view, there, &computer, move |there, view| there.compose(view, source, to));
        }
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
            self.starting.early = Some((Instant::now(), source.map(|source| (source.folder, to))));
            return;
        }
        // What is on a page that is there stays its project's.
        let there = self.starting.set_down();
        let draft = self.starting.drafts.open(self.connection.name(), source.as_ref().map_or("", |source| &source.root));
        let mut card = NewWorkspace::open(view, bar, self.connection.clone(), source, to == To::Here, draft).with_form(self.settings.chat);
        if let To::Work(work) = to {
            card = card.with_work(work);
        }
        card.tell_kept(self.starting.drafts.says());
        self.starting.card = Some(card.signing_in(self.starting.signing.as_deref()));
        self.starting.auto = false;
        let left = self.starting.left.take().filter(|(_, to, since)| to == self.connection.name() && since.elapsed() < REACHING);
        self.starting.back = left.map(|(from, ..)| from);
        self.pressed = None;
        self.lay_page(view, there);
        if brings {
            self.hand_page(view, false);
        }
        view.request_frame();
    }

    /// Where another window has the project that was chosen on the page, it
    /// goes there with what is written on it, and is to `start` there where
    /// that was pressed already. Here what was before it is there again.
    /// Whether it went.
    fn hand_page(&mut self, view: View, start: bool) -> bool {
        let Some(source) = self.starting.card.as_ref().and_then(|card| card.source.clone()) else { return false };
        let Some(there) = self.window_of_page(&source.id) else { return false };
        let Some(goes) = self.bar.as_mut().map(|bar| bar.goes_to(&Holds::Project(source.root))) else { return false };
        let (route, back) = (self.connection.clone(), self.starting.back.take());
        let along = self.starting_part(view, &route, &goes);
        self.lead(view, there, route.name(), move |there, view| {
            there.join_starting(view, along, true);
            if start {
                there.start_card(view);
            }
        });
        if let Some(back) = back {
            self.go_to(view, &back);
        }
        true
    }

    /// Takes out the new work that goes to another window. Where the page
    /// does, what was under it is there again.
    pub(super) fn starting_part(&mut self, view: View, route: &Connection, goes: &Goes) -> Along {
        if self.starting.card.is_some() {
            self.close_page_picker(view);
        }
        let along = self.starting.part(route, goes);
        if along.writing() {
            self.starting.back = None;
            self.lift_page(view);
        }
        along
    }

    /// Puts it in. The page is over what came with it where that is in front
    /// `here`.
    pub(super) fn join_starting(&mut self, view: View, along: Along, here: bool) {
        let comes = here && along.writing();
        if comes && self.starting.writing() {
            self.put_card_away(view);
        }
        self.starting.join(view, along, comes);
        if comes {
            self.lay_page(view, false);
        }
        self.list_starts(view);
    }

    /// The page comes over what is in front, which waits under it, and has
    /// the keys. Where one was `there`, this one takes its place.
    fn lay_page(&mut self, view: View, there: bool) {
        if there {
            self.write_on(view);
        } else {
            self.set_aside();
            self.editors.lay_page();
            self.shipping.let_go();
            self.explorer.focused = false;
        }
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

    /// Another computer is gone to for a page there: Esc on that comes back
    /// to where one was before.
    pub(super) fn page_from_here(&mut self, to: &str) {
        let from = self.starting.back.take().unwrap_or_else(|| self.connection.name().to_owned());
        self.starting.left = Some((from, to.to_owned(), Instant::now()));
    }

    /// The computer gone to shows what was asked for. Where that is no page
    /// there is none to come back from.
    pub(super) fn arrived(&mut self) {
        if self.starting.card.is_none() && self.starting.early.is_none() {
            self.starting.left = None;
        }
    }

    /// Esc and ⌘W on the page: where one was before is there again. With
    /// nothing there, the page stays.
    fn back_from_page(&mut self, view: View) {
        let back = self.starting.back.take();
        if back.is_none() && self.nothing_behind() {
            return;
        }
        self.put_card_away(view);
        if let Some(back) = back {
            self.go_to(view, &back);
        }
    }

    /// Puts the card away. What is on it is there again the next time.
    pub(super) fn put_card_away(&mut self, view: View) {
        self.starting.back = None;
        if self.starting.card.is_some() {
            self.close_page_picker(view);
        }
        if std::mem::take(&mut self.starting.auto) {
            self.starting.declined = self.bar.as_ref().is_some_and(Bar::nothing);
        }
        if self.starting.set_down() {
            self.lift_page(view);
        }
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        view.request_frame();
    }

    pub(super) fn want_folder(&mut self, view: View) {
        self.no_repository();
        self.starting.wanted = Some(self.connection.clone());
        if self.connection.remote() || self.control {
            self.starting.folders = Some(Folders::open(view, self.connection.clone()));
        } else if let Err(reason) = view.choose_folder("Choose the folder of a project", "Open") {
            self.tell_failure(view, &format!("Cannot ask for a folder: {reason}"));
        }
        view.request_frame();
    }

    /// Puts the folders of a computer away with none chosen. The system's own
    /// panel is no part of the window: what is chosen there still comes.
    pub(super) fn put_folders_away(&mut self) {
        if self.starting.folders.take().is_some() {
            self.starting.wanted = None;
            self.no_repository();
        }
    }

    pub(super) fn folder_chosen(&mut self, view: View, path: Option<String>) {
        if self.repository_chosen(view, path.as_deref()) {
            return;
        }
        let Some(connection) = self.starting.wanted.take() else { return };
        // Nothing chosen: whatever asked for it is still there.
        let Some(path) = path else { return };
        // No page is there to take it: its own comes, as that of a folder
        // given from outside, and has what is typed until then.
        if !self.starting.in_front() {
            return self.open_folder(view, &path);
        }
        let (tx, rx) = mpsc::channel();
        let (route, waker) = (connection.clone(), view.waker());
        let adding = std::thread::Builder::new().name("add-project".into()).spawn(move || {
            if tx.send(projects::add(&route, &path)).is_ok() {
                waker.wake();
            }
        });
        if adding.is_ok() {
            self.starting.adding = Some((connection, rx));
            if let Some(card) = &mut self.starting.card {
                card.adding_folder();
            }
        }
    }

    fn folder_added(&mut self, view: View, connection: &Connection, answer: Result<Workspace, String>) {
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
                match (&mut self.starting.card, source) {
                    (Some(card), Some(source)) => {
                        card.change(view, Change::Project(Box::new(source)));
                        card.just_added();
                        let waited = card.take_waiting();
                        self.starting.keep();
                        // Return was pressed while it was read: it starts now.
                        if !self.hand_page(view, waited) && waited {
                            self.start_card(view);
                        }
                    }
                    (None, Some(source)) => self.compose(view, Some(source), To::Usual),
                    (_, None) => {}
                }
                view.waker().wake();
            }
            Err(reason) => {
                if let Some(folders) = &mut self.starting.folders {
                    self.starting.wanted = Some(connection.clone());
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

    /// Tells the control channel what a Copy left on the pasteboard.
    pub(super) fn copy_told(&mut self, view: View, event: &Event) {
        if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
            reply_text(&view.private_pasteboard_text().unwrap_or_default());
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
        use sidebar::Action;
        // Settings and Search stand over it.
        let leaves = !matches!(action, Action::Hide | Action::Notice | Action::New | Action::Settings | Action::Search);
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
        self.starting.keep();
        taken
    }

    fn starting_event(&mut self, view: View, event: &Event) -> bool {
        if let Event::Folder(path) = event {
            // The system's panel answers: no list of folders is over the
            // window.
            self.starting.folders = None;
            self.folder_chosen(view, path.clone());
            return true;
        }
        if let Event::Files(paths) = event
            && let Some(asked) = self.starting.asked_files.take()
        {
            let there = self.starting.draft() == Some(asked.1);
            match self.starting.card.as_mut().filter(|_| there) {
                Some(card) => card.attach_files(paths),
                None => self.starting.drafts.add_files(asked, paths),
            }
            view.request_frame();
            return true;
        }
        if !self.starting.in_front() {
            return false;
        }
        // Settings or Search, over the page, has what is pressed and typed,
        // and the commands that are its own; any other puts it away. The
        // folders of a computer, asked for there, stand over it.
        if (self.screen.is_some() || self.finding.is_some()) && !self.starting.choosing() {
            let answers = if self.finding.is_some() { super::finding::answers } else { super::setting_card::answers };
            let its = match event {
                Event::Command(number) => Command::numbered(*number).is_none_or(answers),
                _ => true,
            };
            if its {
                return false;
            }
            if self.finding.is_some() {
                self.put_search_away(view);
            }
            self.close_settings(view, true);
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
            // What is pressed there is let go of there.
            if matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Down) {
                self.middle_pressed = false;
            }
            return false;
        }
        if let Event::Key(key) = event
            && !over
            && key.kind == Some(KeyKind::Down)
            && key.code == ESCAPE
            && !key.composing
            && self.bar.as_ref().is_some_and(Bar::over_card)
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
                    Some(Command::CloseTerminal) if self.starting.folders.take().is_some() => {}
                    // With nothing open there is only the window to close.
                    Some(Command::CloseTerminal) if self.starting.back.is_none() && self.nothing_behind() => self.close_empty(view),
                    Some(Command::CloseTerminal) => self.back_from_page(view),
                    // A history is never emptied out of sight.
                    Some(Command::ClearScrollback) => {}
                    Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                    Some(command) if !over && let Some(done) = self.page_command(view, command) => return done,
                    // They come over the page, which is there again after.
                    Some(
                        Command::Settings | Command::Shortcuts | Command::Agents | Command::Projects | Command::Computers | Command::GoToTerminal
                        | Command::Commands | Command::DevelopmentServers | Command::ResumeConversation,
                    ) => {
                        self.starting.folders = None;
                        return false;
                    }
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
                folders::Outcome::Close => self.put_folders_away(),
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
        let (Some(card), Some(bar)) = (&mut self.starting.card, &self.bar) else { return true };
        if let Event::Mouse(mouse) = event
            && mouse.kind == MouseKind::Moved
        {
            view.tool_tip(card.tip(mouse.x, mouse.y, bar, room).as_deref());
        }
        let route = card.connection.clone();
        match outcome {
            new_workspace::Outcome::Stay => {}
            new_workspace::Outcome::Close => self.back_from_page(view),
            new_workspace::Outcome::Folder => self.want_folder(view),
            new_workspace::Outcome::Form(chat) => self.new_work_form(view, chat),
            new_workspace::Outcome::Menu(Part::Agent, rect) => self.pick_agent(view, rect),
            new_workspace::Outcome::Menu(Part::AddRepository, rect) => {
                if let Some(root) = card.source.as_ref().map(|source| source.root.clone()) {
                    self.offer_repositories(view, route.name(), &root, rect);
                }
            }
            new_workspace::Outcome::Menu(_, rect) => self.card_menu(view, rect),
            new_workspace::Outcome::Start => self.start_card(view),
            // The project's page in Settings, where its setup is changed;
            // the page stays behind it (0.31).
            new_workspace::Outcome::Settings => {
                if let Some(root) = card.source.as_ref().map(|source| source.root.clone()) {
                    self.open_project_tab(view, root, route.name().to_owned(), "setup");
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
                self.starting.asked_files = self.starting.drafts.on_page();
                if let Err(reason) = view.choose_files("Choose pictures or files to send", "Add") {
                    self.starting.asked_files = None;
                    eprintln!("moonship: {reason}");
                }
            }
            new_workspace::Outcome::Resume(conversation) => {
                self.put_card_away(view);
                self.resume_conversation(view, route, conversation, None);
            }
            new_workspace::Outcome::Conversations => self.handle(view, Event::Command(Command::ResumeConversation as isize)),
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
            self.put_card_away(view);
            // One on the Agents page ends as that is left.
            self.starting.signing = self.sign_in_on(view, &computer, &profile).then(|| profile.id.clone());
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
            return self.want_folder(view);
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
            self.lay_page(view, false);
            view.request_frame();
            return;
        }
        self.keep_open_as(view, card.form_chosen());
        self.starting.drafts.sent();
        let program = match &profile {
            Some(profile) => crate::app::new_tab::start_words(profile, order.chat, "", "").remove(0),
            None => self.program_for(&order.agent, Some(order.chat)),
        };
        let Some(bar) = &self.bar else { return };
        // Without a word to tell it by, work in a folder that is there is a
        // tab of the row that folder has. An earlier Moonship keeps one row
        // for a folder whatever it is called.
        let row = match &order.place {
            Place::Folder => Some(order.source.own().0),
            Place::Work(work) => Some(work.id.as_str()),
            _ => None,
        };
        let tab = row
            .filter(|_| order.files.is_empty() && (order.words.trim().is_empty() || !bar.projects.named_workspaces))
            .and_then(|id| bar.projects.workspaces.iter().find(|ws| ws.id == *id).cloned());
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
        let start = Start::new(view, starts::number(), card.connection.clone(), &bar.projects, order);
        let (id, name) = (start.id, start.name());
        self.starting.starts.push(start);
        self.await_start(view, id, name);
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
            return self.want_folder(view);
        }
        // Add Project…: the Projects page at Add, on the card's computer;
        // what was written stays with the card.
        if matches!(change, Change::AddProject) {
            let computer = self.starting.card.as_ref().map(|card| card.connection.name().to_owned());
            return self.open_projects(view, crate::app::projects_page::Pick::Add, computer);
        }
        if let Some(card) = &mut self.starting.card {
            let goes = matches!(change, Change::Project(_));
            card.change(view, change);
            self.starting.keep();
            if goes {
                self.hand_page(view, false);
            }
        }
    }

    /// The same words for a project of another computer.
    pub(super) fn card_elsewhere(&mut self, view: View, computer: &str, project: &str) {
        let Some(card) = &self.starting.card else { return };
        let before = card.source.as_ref().map(|source| source.folder.clone());
        self.starting.drafts.carry(computer, project, &card.draft());
        self.page_from_here(computer);
        self.put_card_away(view);
        if self.go_to(view, computer) {
            return self.new_workspace_of(view, project);
        }
        // Not to be reached now: the card is where it was, and its words.
        match before {
            Some(folder) => self.new_workspace_of(view, &folder),
            None => self.new_selected_workspace(view),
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
        // What it was made of stays with it until its computer is in front.
        let route = starts[at].connection.clone();
        if !self.connection.same(&route) && !self.go_to(view, route.name()) {
            return;
        }
        self.reopen(view, id);
    }

    pub(super) fn dismiss_start(&mut self, view: View, id: u64) {
        self.starting.starts.retain(|start| start.id != id || start.underway());
        self.list_starts(view);
    }

    /// The card as it was, with what went wrong. What was begun since stays
    /// for the next one.
    fn reopen(&mut self, view: View, id: u64) {
        let Some(at) = self.starting.starts.iter().position(|start| start.id == id) else { return };
        let there = self.starting.set_down();
        let start = self.starting.starts.remove(at);
        let Some(bar) = &self.bar else { return };
        let says = start.failed().unwrap_or_default().to_owned();
        self.starting.drafts.again(self.connection.name(), &start.order.source.root, &start.order.words);
        self.starting.card = Some(NewWorkspace::again(view, bar, self.connection.clone(), start.order, says));
        self.starting.keep();
        self.list_starts(view);
        self.lay_page(view, there);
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
            self.starting.keep();
            view.request_frame();
        }
        // A profile set up anew while the page is on it: the chip says what
        // it starts with now, and so does the picker open under it. An agent
        // installed meanwhile can be chosen on it.
        if bar.projects.ready
            && let Some(card) = &mut self.starting.card
            && card.follow_agents(&bar.projects)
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
        // With nothing open in it a workspace's own window says what can be
        // opened there: new work is a project's.
        if matches!(bar.window_holds(), sidebar::Holds::Workspace(_)) {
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
        self.compose(view, source, To::Usual);
        self.starting.auto = self.starting.card.is_some();
    }

    /// Takes what came in from the workers.
    pub(super) fn tend_starts(&mut self, view: View) {
        // Later than this whoever asked has gone on with something else.
        let early = self.starting.early.take().filter(|(since, _)| since.elapsed() < Duration::from_secs(10));
        if let Some((since, of)) = early {
            match of {
                Some((folder, to)) => self.compose_for(view, &folder, to),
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
                && let Some((connection, _)) = self.starting.adding.take()
            {
                self.folder_added(view, &connection, answer);
            }
        }
        let news: Vec<_> = self.starting.starts.iter_mut().filter_map(Start::poll).collect();
        for item in news {
            match item {
                News::Made(id, made) => self.start_made(view, id, made),
                News::Failed(id) => self.start_failed(view, id),
            }
        }
        self.list_starts(view);
    }

    fn start_made(&mut self, view: View, id: u64, Made { terminal, warning, unsent }: Made) {
        let Some(start) = self.starting.starts.iter().find(|start| start.id == id) else { return };
        let route = start.connection.clone();
        if unsent {
            let (text, local) = (start.order.words.clone(), start.order.files.clone());
            self.talks.fill(&route, terminal, Fill { text, local, ..Fill::default() });
        }
        if let Some(landed) = start.landed(terminal) {
            self.starting.landed.push((route.clone(), landed, Instant::now()));
            view.waker().wake_after(LANDING + Duration::from_millis(1));
        }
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
        self.reopen(view, id);
    }

    /// Tells each computer's list of those on their way to it.
    pub(super) fn list_starts(&mut self, view: View) {
        let mut starts = std::mem::take(&mut self.starting.starts);
        starts.retain(|start| self.bar_of(&start.connection).is_none_or(|bar| !start.settled(&bar.projects)));
        let mut landed = std::mem::take(&mut self.starting.landed);
        landed.retain(|(route, one, since)| {
            // One that the list does not have yet has said nothing either.
            let quiet = |bar: &mut Bar| bar.projects.workspace(one.terminal).is_none() || bar.says_nothing_yet(one);
            since.elapsed() < LANDING && self.bar_of(route).is_some_and(quiet)
        });
        let mut changed = false;
        let routes: Vec<_> = std::iter::once(self.connection.clone()).chain(self.fleet.routes()).collect();
        for route in routes {
            let Some(bar) = self.bar_of(&route) else { continue };
            let rows: Vec<_> = starts
                .iter()
                .filter(|start| start.connection.same(&route) && !start.listed(&bar.projects))
                .map(Start::row)
                .collect();
            let quiet: Vec<_> = landed.iter().filter(|(of, ..)| of.same(&route)).map(|(_, one, _)| one.clone()).collect();
            if bar.starting != rows || bar.landed != quiet {
                (bar.starting, bar.landed) = (rows, quiet);
                changed = true;
            }
        }
        self.starting.landed = landed;
        // The words of those that are not there yet stay in their project's
        // file: a window that ends before keeps them.
        let going = starts.iter().filter(|start| start.unmade() && !start.order.words.is_empty());
        self.starting.drafts.going(going.map(|start| ((start.connection.name().to_owned(), start.order.source.root.clone()), start.order.words.clone())).collect());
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

