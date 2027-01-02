//! From "New Work" to its first Terminal: the page in the Main area new
//! work is written on, the folder a new project is in, and those that are
//! being made while the user goes on.
use super::*;
use super::begins::{Brought, For, Known, Making, Returning, world};
use crate::app::{
    agent_picker::Chosen,
    folders::{self, Folders},
    new_tab::Profile,
    new_work::{Aim, Do, Kind, On},
    new_workspace::{Change, Draft, Drafts, Drawer, NewWorkspace, Of, Order, Part, Place, Room, Source, Work},
    sidebar::{Goes, Holds},
    starts::{self, Landed, Made, News, Start, Then},
    talk::Fill,
};

/// An agent that says nothing of its work for so long after its start is
/// not at work.
const LANDING: Duration = Duration::from_secs(20);

/// Later than this whoever went to another computer for a page there has
/// gone on with something else.
const REACHING: Duration = Duration::from_secs(30);

/// So long a press waits for what its computer has yet to tell.
const TELLING: Duration = Duration::from_secs(20);

/// Start was pressed before its computer had told all that it begins with.
struct Waits {
    behind: bool,
    since: Instant,
    /// What the page was for then, and what was written on it.
    aim: Aim,
    words: String,
}

/// What a page is wanted for while its computer has yet to tell what it has:
/// for what is in front then, for a folder in its list, or for none in one.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Early {
    Front,
    Of(String, To),
    Loose(Option<String>),
}

/// Where the work of a page goes as it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum To {
    /// Where its project's does.
    Usual,
    /// To a new branch from what is checked out in the folder it is for.
    Here,
    /// Into the folder of a piece of work that is there already.
    Work(Work),
}

/// So many orders are remembered with the files that went with them.
const SENT: usize = 16;

#[derive(Default)]
pub(super) struct Starting {
    pub(super) card: Option<NewWorkspace>,
    pub(super) folders: Option<Folders>,
    /// What was written on the page and not started, for each project.
    pub(super) drafts: Drafts,
    /// What was begun on the last page beside that: a new project by its
    /// name, and where work without one was written.
    aim: Option<Aim>,
    /// What each computer told of its places and its GitHub.
    pub(super) known: Known,
    /// What was pressed without words, and what comes back of an order that
    /// came to nothing.
    pub(super) making: Vec<Making>,
    pub(super) returning: Vec<Returning>,
    /// The files that went to other computers with the last orders, by the
    /// keys of those: the page of one that comes to nothing has them again.
    pub(super) sent: Vec<(String, Vec<String>)>,
    /// The files that stayed behind on their way to the chats that asked for
    /// them.
    pub(super) brought: Vec<Brought>,
    /// The conversations on their way to a project, and back.
    pub(super) turning: super::turning::Turning,
    waits: Option<Waits>,
    /// The profile whose sign-in a Return on it opened, signed out then.
    signing: Option<String>,
    starts: Vec<Start>,
    /// The agents just started, until each says that it is at work: on
    /// which computer, and since when.
    landed: Vec<(Connection, Landed, Instant)>,
    /// Tells the window the Terminal of the one it waits for.
    awaited: Option<(u64, mpsc::Sender<Result<u32, String>>)>,
    /// The card was asked for before the projects were known: since when it
    /// is waited for, and what for.
    early: Option<(Instant, Early)>,
    /// A folder is being chosen, on which computer and what for.
    pub(super) wanted: Option<(String, For)>,
    /// The draft pictures and files were asked for with the page's "+":
    /// they go with its words, also once the page is put away.
    pub(super) asked_files: Option<(Of, u64)>,
    /// Another computer is gone to for a page there: the one that was in
    /// front, the one gone to and since when. Once that page is there, Esc
    /// goes back to the first.
    left: Option<(String, String, Instant)>,
    pub(super) back: Option<String>,
    /// The page is up because the window had nothing else to show; and it
    /// was left for something that is not shown yet, so it does not come
    /// back before something was.
    pub(super) auto: bool,
    declined: bool,
    /// The page came by itself as the last session of its project closed,
    /// over this Terminal: as long as nothing was done on it, what is brought
    /// in front from elsewhere is shown instead.
    over: Option<u32>,
    pub(super) watched: Option<super::begins::Watched>,
    /// What the page that is asked for is to have on it, once it is there.
    pub(super) brings: Option<(Instant, super::linked::Bringing)>,
    /// The draft whose page was put away last, by its number, and what that
    /// was for: what is still being said there is for it.
    put_down: Option<(u64, Aim)>,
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
        let mut card = self.card.take_if(|card| card.turns().is_none() && card.connection.same(route) && card.source.as_ref().map_or(goes.all(), |source| goes.project(&source.root)));
        // What was pressed on it is this window's to see through: the button is
        // for the next press there, and a press that waits waits no more.
        if let Some(card) = &mut card {
            card.go_ahead();
            self.waits = None;
        }
        let starts: Vec<Start> = self.starts.extract_if(.., |start| start.connection.same(route) && goes.project(&start.row().root)).collect();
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
        let Some(card) = self.card.as_mut().filter(|card| card.turns().is_none()) else { return };
        let of = card.aim.kept_by();
        if self.drafts.on_page().is_some_and(|(before, _)| before != of) {
            self.drafts.becomes(&card.was, &of);
        }
        let (computer, key) = of;
        if let Some(theirs) = self.drafts.follow(&computer, &key, || card.draft()) {
            card.go_on(theirs);
        }
        self.drafts.keep(card.composer.text());
        card.tell_kept(self.drafts.says());
    }

    /// Whether what the page says of its words is another by now: the disk
    /// takes them again, or no more.
    fn kept_anew(&mut self, view: View) -> bool {
        let Some(card) = self.card.as_mut().filter(|card| card.turns().is_none()) else { return false };
        if let Some(wait) = self.drafts.read_again() {
            view.waker().wake_after(wait + Duration::from_millis(20));
        }
        card.tell_kept(self.drafts.says())
    }

    /// Takes the page off, what is on it kept for its project. Whether it
    /// was there.
    pub(super) fn set_down(&mut self) -> bool {
        self.keep();
        let Some(card) = self.card.take() else { return false };
        // That of a conversation has nothing of new work, which is as it was.
        if card.turns().is_some() {
            return true;
        }
        let draft = card.draft();
        self.put_down = self.draft().map(|id| (id, card.aim.clone()));
        self.aim = Some(card.aim.after(!draft.words.trim().is_empty() || !draft.files.is_empty()));
        self.waits = None;
        self.drafts.close(draft);
        true
    }

    /// What the page was for that had this draft on it, once it was put away.
    pub(super) fn left_for(&self, draft: u64) -> Option<&Aim> {
        self.put_down.as_ref().filter(|(id, _)| *id == draft).map(|(_, aim)| aim)
    }

    /// Words said for a draft whose page was put away meanwhile: it has them
    /// the next time. Whether it is known.
    pub(super) fn said_later(&mut self, draft: u64, said: &str) -> bool {
        let Some(of) = self.left_for(draft).map(Aim::kept_by) else { return false };
        self.drafts.add_words((of, draft), said);
        true
    }

    /// What the next page is for before anything is chosen on it: what was
    /// begun of each kind is there still, else it is on this computer.
    pub(super) fn aim_on(&self, computer: &str) -> Aim {
        let last = self.card.as_ref().filter(|card| card.turns().is_none()).map(|card| card.aim.after(!card.draft().words.trim().is_empty())).or_else(|| self.aim.clone());
        last.unwrap_or_default().on_computer(computer)
    }

    /// Whether the page is one on which a conversation turns into a project,
    /// not one of new work.
    pub(super) fn turns(&self) -> bool {
        self.card.as_ref().is_some_and(|card| card.turns().is_some())
    }

    /// Whether leaving now would cut one off half made.
    pub(super) fn underway(&self) -> bool {
        self.starts.iter().any(Start::underway)
    }

    /// This one is still being made: what becomes of it is told by itself.
    pub(super) fn making(&self, id: u64) -> bool {
        self.starts.iter().any(|start| start.id == id && start.underway())
    }

    pub(super) fn start(&self, id: u64) -> Option<&Start> {
        self.starts.iter().find(|start| start.id == id)
    }

    /// Whether its computer tells how far it is.
    pub(super) fn tells(&self, id: u64) -> bool {
        self.start(id).and_then(|start| start.watch.as_ref()).is_some_and(|watch| watch.far.is_some())
    }

    /// Cancels it, for what comes `then`.
    pub(super) fn stop(&mut self, view: View, id: u64, then: Then) {
        if let Some(start) = self.starts.iter_mut().find(|start| start.id == id) {
            start.stop(view, then);
        }
    }
}

impl Viewer {
    /// The page for what is in front: its project, or none where that has
    /// none; with nothing in front for the project used last. Where it is
    /// there, the keys go to its words again.
    pub(super) fn new_selected_workspace(&mut self, view: View) {
        self.new_work_in_front(view, true);
    }

    /// The same as a person `asked` for it, or by itself, as a window with
    /// nothing else to show has it: then it stays on the computer in front.
    fn new_work_in_front(&mut self, view: View, asked: bool) {
        // That of a conversation is none of new work: it makes room.
        if self.starting.turns() {
            self.put_card_away(view);
        }
        if self.starting.writing() {
            return self.write_on(view);
        }
        let Some(bar) = &self.bar else { return };
        let computer = self.connection.name().to_owned();
        // The chat of a clone is in a project that is in no list yet.
        let comes = bar.focus().and_then(|terminal| bar.projects.offers.arriving.iter().find(|one| one.terminal == Some(terminal))).map(|one| one.id.clone());
        if let Some(folder) = bar.loose_in_front().map(|ws| ws.folder.clone()) {
            self.new_work_without_project(view, &computer, Some(&folder));
        } else if let Some(id) = comes {
            let mut aim = self.starting.aim_on(&computer);
            aim.arriving(&computer, &id);
            self.compose_for_aim(view, aim);
        } else if let Some(source) = bar.creation_source().map(|ws| Source::of(ws, bar)) {
            self.compose_project(view, source, To::Usual);
        } else if bar.projects.ready && !self.main() {
            // The main window knows the project used last.
            self.have_main(view, true, |main, view| main.new_selected_workspace(view));
        } else if bar.projects.ready {
            // None here: one of another computer, and with none at all one is
            // chosen on the page.
            let mut aim = self.starting.aim_on(&computer);
            aim.take_at_hand(&self.world(), asked);
            self.compose(view, aim, None, To::Usual);
        } else if bar.projects.error.is_some() {
            self.say_unread(view);
        } else {
            self.too_early(view, Early::Front);
        }
    }

    /// The projects are not there yet: it is done as they come. What keeps
    /// them away is said at once.
    fn too_early(&mut self, view: View, what: Early) {
        self.starting.early = Some((Instant::now(), what));
        self.pressed_unreached(view);
    }

    /// From a row: a checkout of its own goes on from its branch. The
    /// project's own folder starts where the project does.
    pub(super) fn new_workspace(&mut self, view: View, id: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == id) else { return };
        if ws.temp {
            let (computer, folder) = (self.connection.name().to_owned(), ws.folder.clone());
            return self.new_work_without_project(view, &computer, Some(&folder));
        }
        let here = ws.linked();
        let source = if here { Some(ws) } else { bar.projects.main(&ws.root) };
        if let Some(source) = source.map(|ws| Source::of(ws, bar)) {
            self.compose_project(view, source, if here { To::Here } else { To::Usual });
        }
    }

    /// New Work without a Project…: its page at once, whatever is in front;
    /// on the page of new work the last of its three kinds.
    pub(super) fn new_work_of_none(&mut self, view: View) {
        if !self.main() {
            return self.have_main(view, true, |main, view| main.new_work_of_none(view));
        }
        // That of a conversation is none of new work: it makes room.
        if self.starting.turns() {
            self.put_card_away(view);
        }
        if self.starting.writing() {
            self.put_folders_away();
            self.write_on(view);
            return self.page_does(view, Do::Kind(Kind::NoProject));
        }
        let computer = self.connection.name().to_owned();
        self.new_work_without_project(view, &computer, None);
    }

    /// New work without a project on a computer, in one of its folders: with
    /// none said in that of the draft that was left there, else in its home
    /// folder. Where the computer is not to be reached the page says so.
    pub(super) fn new_work_without_project(&mut self, view: View, computer: &str, folder: Option<&str>) {
        if !self.main() {
            let (computer, folder) = (computer.to_owned(), folder.map(str::to_owned));
            return self.have_main(view, true, move |main, view| main.new_work_without_project(view, &computer, folder.as_deref()));
        }
        let front = computer == self.connection.name();
        if !front && self.world().find(computer).is_some_and(|there| there.link == crate::app::new_work::world::Link::There) {
            return self.go_to_computer(view, computer.to_owned(), computers::Then::Loose(folder.map(str::to_owned)));
        }
        if front && self.bar.as_ref().is_some_and(|bar| !bar.projects.ready && bar.projects.error.is_none()) && !self.connection.disconnected() {
            return self.too_early(view, Early::Loose(folder.map(str::to_owned)));
        }
        let there = folder.map(str::to_owned).or_else(|| self.starting.drafts.loose_left(computer)).unwrap_or_default();
        let home = self.world().find(computer).and_then(|there| there.home());
        let there = if home.as_deref() == Some(there.trim_end_matches('/')) { String::new() } else { there };
        let mut aim = self.starting.aim_on(self.connection.name());
        aim.loose(computer, &there);
        self.compose(view, aim, None, To::Usual);
    }

    /// New work in a project of a computer that is not there: its page opens
    /// all the same, and says so. Whether it did.
    pub(super) fn work_away(&mut self, view: View, computer: &str, project: &str) -> bool {
        use crate::app::new_work::world::Link;
        if !self.main() || computer == self.connection.name() || self.world().find(computer).is_none_or(|there| there.link == Link::There) {
            return false;
        }
        let mut aim = self.starting.aim_on(self.connection.name());
        aim.project(computer, project);
        self.compose(view, aim, None, To::Usual);
        true
    }

    /// The page for what an aim says, where that is no row of the list.
    pub(super) fn compose_for_aim(&mut self, view: View, aim: Aim) {
        let source = match &aim.on {
            On::Project(root) if aim.at == self.connection.name() => self.bar.as_ref().and_then(|bar| bar.projects.main(root).map(|ws| Source::of(ws, bar))),
            _ => None,
        };
        self.compose(view, aim, source, To::Usual);
    }

    fn compose_project(&mut self, view: View, source: Source, to: To) {
        let computer = self.connection.name().to_owned();
        let mut aim = self.starting.aim_on(&computer);
        aim.project(&computer, &source.root);
        self.compose(view, aim, Some(source), to);
    }

    /// Opens the card for a project, by its folder.
    pub(super) fn new_workspace_of(&mut self, view: View, project: &str) {
        self.compose_for(view, project, To::Usual);
    }

    /// Opens the page of a workspace's project with that workspace's folder
    /// chosen: what is written goes on there, on the branch it has. A
    /// project's own folder has nothing to choose, and what is in no project
    /// goes on in its folder.
    pub(super) fn new_work_at(&mut self, view: View, workspace: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.find(workspace) else { return };
        if ws.temp {
            let (computer, folder) = (self.connection.name().to_owned(), ws.folder.clone());
            return self.new_work_without_project(view, &computer, Some(&folder));
        }
        let (project, to) = if ws.main() { (Some(ws), To::Usual) } else { (bar.projects.main(&ws.root), To::Work(Work::of(ws))) };
        if let Some(source) = project.map(|ws| Source::of(ws, bar)) {
            self.compose_project(view, source, to);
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
                self.compose_project(view, source, to);
            }
            None if projects.error.is_none() && (!projects.ready || projects.busy() && !self.connection.stale()) => {
                let folder = folder.to_owned();
                self.too_early(view, Early::Of(folder, to));
            }
            // Not known any more: the card asks for the project itself.
            None => self.new_selected_workspace(view),
        }
    }

    fn compose(&mut self, view: View, aim: Aim, source: Option<Source>, to: To) {
        if let Some(there) = source.as_ref().and_then(|source| self.window_of_page(&source.id)) {
            let computer = self.connection.name().to_owned();
            let brings = self.starting.brings.take();
            return self.lead(view, there, &computer, move |there, view| {
                there.starting.brings = brings;
                there.compose(view, aim, source, to);
            });
        }
        let Some(bar) = &self.bar else { return };
        // On a computer that was lost the card says so, and what is written
        // on it can be started once that is back.
        if self.connection.retired() {
            return;
        }
        let front = aim.at == self.connection.name();
        if front && !bar.projects.ready && self.connection.disconnected() {
            if self.pressed_unreached(view) {
                return;
            }
            let reason = format!("{} is not connected.", if self.connection.remote() { self.connection.name() } else { "This computer" });
            return self.opening_failed(view, &reason);
        }
        let waits = self.connection.stale() && !self.connection.disconnected();
        if front && (waits || !bar.projects.ready) {
            return self.too_early(view, source.map_or(Early::Front, |source| Early::Of(source.folder, to)));
        }
        // What is on a page that is there stays its project's.
        let there = self.starting.set_down();
        let left = self.starting.left.take().filter(|(_, to, since)| to == self.connection.name() && since.elapsed() < REACHING);
        self.starting.back = left.map(|(from, ..)| from);
        self.compose_over(view, (aim, source, to), there, None);
    }

    /// The page for that, with what was written for it and not started, over
    /// what is in front or in place of the one that was `there`. Where nothing
    /// was, with what was `chosen` before.
    pub(super) fn compose_over(&mut self, view: View, (aim, source, to): (Aim, Option<Source>, To), there: bool, chosen: Option<Draft>) {
        let mut aim = aim;
        let of = aim.kept_by();
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        self.starting.drafts.becomes(&aim.kept_before(&world), &of);
        let draft = self.starting.drafts.open(&of.0, &of.1);
        if let Some(kept) = &draft.aim {
            aim.again(kept);
        }
        let draft = chosen.filter(|_| draft.nothing()).unwrap_or(draft);
        let mut card = NewWorkspace::open(view, &world, aim, source, to == To::Here, draft).with_form(self.settings.chat);
        if let To::Work(work) = to {
            card = card.with_work(work);
        }
        card.tell_kept(self.starting.drafts.says());
        self.starting.card = Some(card.signing_in(self.starting.signing.as_deref()));
        (self.starting.auto, self.starting.over) = (false, None);
        self.pressed = None;
        self.lay_page(view, there);
        self.ask_places(view, true);
        view.request_frame();
        self.bring_to_page(view);
    }

    /// Where another window has the project that was chosen on the page, it
    /// goes there with what is written on it, and is to `start` there where
    /// that was pressed already, behind it or not. Here what was before it is
    /// there again.
    /// Whether it went.
    pub(super) fn hand_page(&mut self, view: View, start: Option<bool>) -> bool {
        let Some(source) = self.starting.card.as_ref().filter(|card| card.turns().is_none()).and_then(|card| card.source.clone()) else { return false };
        let Some(there) = self.window_of_page(&source.id) else { return false };
        let Some(goes) = self.bar.as_mut().map(|bar| bar.goes_to(&Holds::Project(source.root))) else { return false };
        let (route, back) = (self.connection.clone(), self.starting.back.take());
        let along = self.starting_part(view, &route, &goes);
        self.lead(view, there, route.name(), move |there, view| {
            there.join_starting(view, along, true);
            if let Some(behind) = start {
                there.start_card(view, behind);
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
    pub(super) fn lay_page(&mut self, view: View, there: bool) {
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
    pub(super) fn lift_page(&mut self, view: View) {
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
    pub(super) fn back_from_page(&mut self, view: View) {
        let back = self.starting.back.take();
        if back.is_none() && self.nothing_behind() {
            return;
        }
        self.put_card_away(view);
        if let Some(back) = back {
            self.go_to(view, &back);
        }
    }

    /// The last session of a project closed here: its page is there for what
    /// comes next, where a press on the project leads to as well.
    pub(super) fn project_emptied(&mut self, view: View, project: &str) {
        let Some(bar) = &self.bar else { return };
        let (nothing, front) = (bar.nothing(), bar.focus());
        self.new_workspace_of(view, project);
        if self.starting.card.is_some() {
            // With nothing else open either it is there for want of anything
            // to show, as in a window that begins with nothing.
            (self.starting.auto, self.starting.over) = (nothing, front.filter(|_| !nothing));
        }
    }

    /// What is brought in front from elsewhere takes the place of a page that
    /// came by itself, as long as nothing was done on it.
    pub(super) fn page_lets_by(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let Some(over) = self.starting.over.filter(|_| self.starting.card.is_some()) else { return };
        let front = bar.focus();
        if !bar.ids().contains(&over) {
            // The one under it closed too.
            (self.starting.auto, self.starting.over) = (bar.nothing(), front);
        } else if front.is_some_and(|front| front != over) {
            self.put_card_away(view);
        }
    }

    /// Puts the card away. What is on it is there again the next time.
    pub(super) fn put_card_away(&mut self, view: View) {
        (self.starting.back, self.starting.over) = (None, None);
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

    /// A folder of the computer in front is chosen for new work.
    pub(super) fn want_folder(&mut self, view: View) {
        let computer = self.connection.name().to_owned();
        self.ask_folder(view, &computer, For::Work);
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
        let Some((computer, what)) = self.starting.wanted.take() else { return };
        self.starting.folders = None;
        // Nothing chosen: whatever asked for it is still there.
        let Some(path) = path else { return };
        match what {
            For::Work => self.work_in_folder(view, &computer, &path),
            For::Making => self.page_does(view, Do::PutIn(path)),
            For::Loose => self.page_does(view, Do::Loose(path)),
            For::Named(None) => {
                if let Some(card) = &mut self.starting.card {
                    card.names(&path);
                    self.starting.keep();
                }
                view.request_frame();
            }
            For::Named(Some(id)) => self.folder_for_chat(view, &computer, id, &path, true),
            For::Goes(id) => self.folder_for_chat(view, &computer, id, &path, false),
        }
    }

    /// A folder that was asked for by a chat goes to it, where its computer is
    /// there still.
    fn folder_for_chat(&mut self, view: View, computer: &str, id: u32, folder: &str, named: bool) {
        if let Some(route) = self.route_of(computer) {
            self.talks.folder_chosen(view, &route, id, folder, named);
            view.request_frame();
        }
    }

    /// Tells the control channel what a Copy left on the pasteboard.
    pub(super) fn copy_told(&mut self, view: View, event: &Event) {
        if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
            reply_text(&view.private_pasteboard_text().unwrap_or_default());
        }
    }

    /// Where the page is, and how large: the Main area of the window.
    pub(super) fn page_room(&self) -> Option<Room> {
        let bar = self.bar.as_ref()?;
        Some(Room { size: self.size, area: bar.main_area(), scale: self.glyphs.scale, keys: self.agent_picker.is_none() && !self.keys_beside(), whole: bar.whole() || self.starting.turns() })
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
    pub(super) fn new_work_form(&mut self, view: View, chat: bool) {
        self.change_card(Change::Form(chat));
        view.request_frame();
    }

    /// The page, or the folders over it, get every event that is for what
    /// is in front; the Sidebar, the strip and the panel stay in reach
    /// beside the page, and what of its project stands in front of it has
    /// its own.
    pub(super) fn starting_input(&mut self, view: View, event: &Event) -> bool {
        let of = |starting: &Starting| starting.card.as_ref().and_then(|card| Some(card.source.as_ref()?.root.clone()));
        let before = of(&self.starting);
        let does = match event {
            Event::Mouse(mouse) => mouse.kind == MouseKind::Down,
            Event::Key(_) | Event::Text(_) | Event::Marked { .. } | Event::Paste(_) | Event::Picture(_) | Event::Drop { .. } | Event::Files(_) | Event::Folder(_) => true,
            _ => false,
        };
        let taken = self.starting_event(view, event);
        if does && taken {
            self.starting.over = None;
        }
        self.starting.keep();
        self.go_with_page(view);
        // The project chosen on it may have a window of its own.
        if self.starting.card.is_some() && of(&self.starting) != before {
            self.hand_page(view, None);
        }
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
                    Some(Command::NewWorkspace) if !over && self.starting.turns() => self.new_selected_workspace(view),
                    Some(Command::NewWorkWithoutProject) => self.new_work_of_none(view),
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
                        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
                        if let (None, Some(card), Some(room)) = (&self.starting.folders, &mut self.starting.card, room) {
                            card.turn_details(&world, room);
                        }
                    }
                    // The agent it starts with, from its picker, and how
                    // hard that thinks. What it may do is chosen in its chat.
                    Some(Command::ChooseModel) => {
                        let room = self.page_room();
                        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
                        if let (None, Some(card), Some(room)) = (&self.starting.folders, &mut self.starting.card, room) {
                            let outcome = card.choose_agent(&world, room);
                            self.new_work_outcome(view, outcome);
                        }
                    }
                    Some(command @ (Command::LessEffort | Command::MoreEffort)) => {
                        if let (None, Some(card)) = (&self.starting.folders, &mut self.starting.card) {
                            card.step_effort(command == Command::MoreEffort);
                        }
                    }
                    Some(command @ (Command::ChooseAccess | Command::NextAccess)) => self.does_not_fit(view, command),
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
                        | Command::Commands | Command::DevelopmentServers | Command::ResumeConversation | Command::NewHomeTerminal,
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
                let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
                if mouse.kind == MouseKind::Moved
                    && let (Some(card), Some(room)) = (&mut self.starting.card, room)
                {
                    card.input(view, &Event::Left, &world, room);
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
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        let Some(card) = &mut self.starting.card else { return true };
        let outcome = card.input(view, event, &world, room);
        if let Event::Mouse(mouse) = event
            && mouse.kind == MouseKind::Moved
        {
            view.tool_tip(card.tip(mouse.x, mouse.y, &world, room).as_deref());
        }
        self.copy_told(view, event);
        let menu = matches!((event, &outcome), (Event::Mouse(mouse), crate::app::new_workspace::Outcome::Stay) if mouse.kind == MouseKind::Down && mouse.second());
        self.new_work_outcome(view, outcome);
        if menu {
            self.words_menu(view);
        }
        true
    }

    /// The agent, its account, model and effort: the chip of the page's
    /// composer, or that of one that starts beside it, opens the agent picker
    /// in *choose* under the card, on what the page has chosen for that one,
    /// for its computer.
    pub(super) fn pick_agent(&mut self, view: View, part: Part, chip: Rect) {
        let Some(card) = &mut self.starting.card else { return };
        card.pick(part);
        let (connection, chosen) = (card.connection.clone(), card.chosen_now());
        self.choose_agent(view, &connection, chip, &chosen);
        self.tell_adds();
    }

    /// Tells the picker the page opened whether one more agent can be given
    /// the task, and whether it is one of several already.
    pub(super) fn tell_adds(&mut self) {
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        let Some(card) = self.starting.card.as_ref().filter(|card| card.picking()) else { return };
        let (adds, several) = (card.adds(&world), card.with_others());
        if let Some(picker) = &mut self.agent_picker {
            picker.adding(adds, several);
        }
    }

    /// What the picker the page opened chose: the page takes it.
    pub(super) fn page_chose(&mut self, view: View, chosen: &Chosen) {
        if let Some(card) = &mut self.starting.card {
            card.take(chosen);
            view.request_frame();
        }
        self.tell_adds();
    }

    /// One more agent gets the task: the one `chosen` in the picker for it,
    /// else the next that can start. The picker is on that one from then on.
    pub(super) fn page_adds(&mut self, view: View, chosen: Option<&Chosen>) {
        let Some(room) = self.page_room() else { return };
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        let Some(card) = &mut self.starting.card else { return };
        let Some(n) = card.add_other(&world, chosen) else { return };
        let under = card.card_rect(&world, room);
        self.starting.keep();
        self.pick_agent(view, Part::Other(n), under);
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

    /// Starts what is on the page and leads there; or `behind` the page,
    /// which stays for the next.
    pub(super) fn start_card(&mut self, view: View, behind: bool) {
        // What is being said into its field goes along: it starts for the
        // person, behind the page or not, once that stands.
        if self.voice.saying().is_some_and(|(target, _)| matches!(target, crate::app::voice::Target::NewWork(draft) if self.starting.draft() == Some(*draft))) {
            return self.ends_saying(view, usize::from(behind));
        }
        if self.starting.card.as_ref().is_some_and(|card| card.turns().is_some()) {
            return self.turn_from_page(view);
        }
        if self.starting.card.is_some() {
            self.close_page_picker(view);
        }
        let Some(card) = &mut self.starting.card else { return };
        // A profile its computer read as signed out could only fail.
        if card.starts() && card.signed_out().is_some() {
            return self.sign_in_from_page(view);
        }
        self.starting.signing = None;
        if let Some(why) = card.key_gone() {
            card.refused(why);
            return view.request_frame();
        }
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        // Its folder was added a moment ago and has no row in the list yet, or
        // its computer, just connected, has not said where its projects go:
        // Return waits for that, and starts once it is there.
        if card.untold(&world) {
            card.wait();
            let route = world.find(&card.aim.at).map(|there| there.route.clone());
            self.starting.waits = Some(Waits { behind, since: Instant::now(), aim: card.aim.clone(), words: card.draft().words });
            if let Some(route) = route {
                self.starting.known.ask_again(view, &card.aim.at, &route);
            }
            view.waker().wake_after(TELLING);
            view.request_frame();
            return;
        }
        if !card.starts() {
            return self.make_from_page(view);
        }
        let mut orders = card.orders(&world);
        if orders.iter().any(|order| order.begins.is_none() && order.source.id.is_empty()) {
            return;
        }
        let Some(mut card) = self.starting.card.take() else { return };
        if !behind {
            self.lift_page(view);
        }
        // One that is gone is never another: the card stays, and says so.
        // Of several none starts then.
        let gone = orders.iter().map(|order| &order.profile).find(|id| !id.is_empty() && bar_profile(self.bar.as_ref(), id).is_none());
        if let Some(gone) = gone {
            card.refused(super::finding::gone(gone));
            self.starting.card = Some(card);
            self.lay_page(view, behind);
            view.request_frame();
            return;
        }
        // As a chat where the card says so and the computer can; a profile
        // in Moonship's words. One whose plan is used up starts its fallback,
        // and says so.
        let connection = card.connection.clone();
        let mut profiles = vec![];
        for order in &mut orders {
            let profile = bar_profile(self.bar.as_ref(), &order.profile);
            profiles.push(self.fall_back_order(&connection, profile, order));
        }
        card.tell_apart(&mut orders);
        let mut each = orders.into_iter().zip(profiles);
        let Some((mut order, profile)) = each.next() else { return };
        let others: Vec<Order> = each.map(|(order, profile)| Order { agent: self.program_of(&order, profile.as_ref()), ..order }).collect();
        self.keep_open_as(view, card.form_chosen());
        self.starting.aim = Some(card.aim.sent());
        self.starting.waits = None;
        self.starting.drafts.sent();
        if let Some(begins) = order.begins.as_ref().filter(|_| card.connection.remote() && !order.files.is_empty()) {
            let drop = self.starting.sent.len().saturating_sub(SENT - 1);
            self.starting.sent.drain(..drop);
            self.starting.sent.push((begins.key.clone(), order.files.clone()));
        }
        let program = self.program_of(&order, profile.as_ref());
        let Some(bar) = &self.bar else { return };
        // Without a word to tell it by, work in a folder that is there is a
        // tab of the row that folder has. An earlier Moonship keeps one row
        // for a folder whatever it is called.
        let row = match &order.place {
            _ if order.begins.is_some() => None,
            Place::Folder => Some(order.source.own().0),
            Place::Work(work) => Some(work.id.as_str()),
            _ => None,
        };
        let tab = row
            .filter(|_| order.files.is_empty() && (order.words.trim().is_empty() || !bar.projects.named_workspaces))
            .and_then(|id| bar.projects.workspaces.iter().find(|ws| ws.id == *id).cloned());
        if let Some(ws) = tab {
            if behind {
                self.lift_page(view);
            }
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
        let key = card.key_for(&order.text());
        if let Some(begins) = &mut order.begins {
            begins.key = key;
        }
        let start = Start::new(view, starts::number(), connection.clone(), &bar.projects, order);
        let (id, name) = (start.id, start.name());
        self.starting.starts.push(start);
        let mut ids = vec![id];
        for order in others {
            let start = Start::new(view, starts::number(), connection.clone(), &bar.projects, order);
            ids.push(start.id);
            self.starting.starts.push(start);
        }
        if behind {
            self.started_behind(view, &ids, card);
            self.list_starts(view);
            return;
        }
        // Of several the first is led to, and the others go on beside it.
        self.begins_behind(&ids[1..], &connection);
        self.await_start(view, id, name);
        self.opening_chat(chat);
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        self.list_starts(view);
        view.request_frame();
    }

    /// The program an order starts, in the words its computer takes.
    fn program_of(&self, order: &Order, profile: Option<&Profile>) -> String {
        match profile {
            Some(profile) => crate::app::new_tab::start_words(profile, order.chat, "", "").remove(0),
            None => self.program_for(&order.agent, Some(order.chat)),
        }
    }

    /// The sign-in of the profile that is chosen opens as the Agents page
    /// opens it, and what is written waits on the page for it.
    pub(super) fn sign_in_from_page(&mut self, view: View) {
        let Some((computer, profile)) = self.starting.card.as_ref().and_then(|card| Some((card.connection.name().to_owned(), card.signed_out()?.clone()))) else { return };
        self.put_card_away(view);
        // One on the Agents page ends as that is left.
        self.starting.signing = self.sign_in_on(view, &computer, &profile).then(|| profile.id.clone());
    }

    fn await_start(&mut self, view: View, id: u64, name: String) {
        let answer = self.wait_for_start(view, id, name);
        self.starting.awaited = Some((id, answer));
    }

    fn change_card(&mut self, change: Change) {
        if let Some(card) = &mut self.starting.card {
            card.change(change);
            self.starting.keep();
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
        if !self.starting.starts.iter().any(|start| start.id == id) {
            self.forget_behind(id);
        }
        self.list_starts(view);
    }

    /// The card as it was, with what went wrong. What was begun since stays
    /// for the next one. Of one task that several agents were given, those
    /// that came to nothing come back together.
    fn reopen(&mut self, view: View, id: u64) {
        let Some(at) = self.starting.starts.iter().position(|start| start.id == id) else { return };
        let there = self.starting.set_down();
        let start = self.starting.starts.remove(at);
        // Whoever cancelled it knows why it was not made.
        let says = start.failed().filter(|_| !start.cancelled()).unwrap_or_default().to_owned();
        let (computer, key) = start.order.kept_by(self.connection.name());
        self.starting.drafts.again(&computer, &key, &start.order.words);
        let task = start.order.among.as_ref().map(|among| among.key.clone());
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        let mut card = NewWorkspace::again(view, &world, start.connection.name(), start.order, says);
        let mut came = vec![];
        if let Some(task) = task {
            let starts = &mut self.starting.starts;
            let too = |start: &mut Start| start.failed().is_some() && start.order.among.as_ref().is_some_and(|among| among.key == task);
            for start in starts.extract_if(.., too).collect::<Vec<_>>() {
                if card.failed_too(&start.order) {
                    came.push(start.id);
                } else {
                    starts.push(start);
                }
            }
        }
        self.starting.card = Some(card);
        self.starting.keep();
        for id in came {
            self.forget_behind(id);
        }
        self.list_starts(view);
        self.lay_page(view, there);
        view.request_frame();
    }

    /// One of several that have one task came to nothing while the page is
    /// there that came back with another of them, as it was: it comes onto
    /// that as well. Whether it did.
    fn comes_too(&mut self, view: View, id: u64) -> bool {
        let Some(at) = self.starting.starts.iter().position(|start| start.id == id) else { return false };
        let order = &self.starting.starts[at].order;
        if !self.starting.card.as_mut().is_some_and(|card| card.comes_back_with(order) && card.failed_too(order)) {
            return false;
        }
        self.starting.starts.remove(at);
        self.starting.keep();
        self.forget_behind(id);
        self.list_starts(view);
        view.request_frame();
        true
    }

    /// Whether the window would show nothing without the page.
    fn nothing_behind(&self) -> bool {
        self.bar.as_ref().is_some_and(Bar::nothing)
    }

    /// A window with nothing to show shows the page, on the project in
    /// front or used last, or, with none, on none: one is chosen on it.
    /// What comes to be shown puts that page away, its words kept; and
    /// once it was left for something still to come it waits for that.
    pub(super) fn tend_empty(&mut self, view: View) {
        // What the page stands on is there by now, or is gone: the page says
        // so, and goes on with what was written.
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        if let Some(card) = &mut self.starting.card {
            let (changed, fell) = card.follow_list(view, &world);
            let (route, at) = (card.connection.clone(), card.aim.at.clone());
            if changed {
                self.starting.keep();
                view.request_frame();
            }
            match fell {
                // What was written for it comes with its own page.
                Some(fell) if fell.words => self.take_back(view, &at, &fell.id),
                Some(fell) => self.forget_coming(route, fell.id),
                None => {}
            }
        }
        self.tend_waits(view);
        self.go_with_page(view);
        let Some(bar) = &self.bar else { return };
        // A profile set up anew while the page is on it: the chip says what
        // it starts with now, and so does the picker open under it. An agent
        // installed meanwhile can be chosen on it.
        if bar.projects.ready
            && let Some(card) = self.starting.card.as_mut().filter(|card| card.connection.same(&self.connection))
            && card.follow_agents(&bar.projects)
        {
            let chosen = card.chosen_now();
            if let Some(picker) = &mut self.agent_picker {
                picker.follow_chosen(&chosen);
            }
            view.request_frame();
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
        // And one that ended twice as it opened says that.
        if bar.plain {
            return;
        }
        let calm = bar.projects.ready
            && !self.starting.declined
            && self.starting.card.is_none()
            && self.starting.folders.is_none()
            && self.starting.awaited.is_none()
            && !self.starting.underway()
            && self.project_actions.startup.is_none()
            && !self.opening()
            && !self.has_dialog()
            && !self.connection.retired()
            && !self.connection.disconnected()
            && !self.connection.stale()
            // The tabs that were open are on their way.
            && !self.connection.tabs_to_come();
        if !calm {
            return;
        }
        self.new_work_in_front(view, false);
        self.starting.auto = self.starting.card.is_some();
    }

    /// Starts what Start was pressed on, once its computer has told what that
    /// begins with. Where it does not, the page says so.
    fn tend_waits(&mut self, view: View) {
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        let Some(card) = &mut self.starting.card else { return };
        let Some(Waits { behind, since, aim, words }) = &self.starting.waits else { return };
        let (behind, at) = (*behind, &card.aim.at);
        // Whoever chose something else since, or wrote on, presses again:
        // nothing starts that was not there at the press.
        let same = card.aim.stays(aim, &world) && card.draft().words == *words;
        let there = world.find(at).filter(|there| !there.off());
        if same && there.is_some() && card.untold(&world) {
            if since.elapsed() < TELLING && !self.starting.known.is_silent(at) {
                return;
            }
            let called = world.called(at).to_owned();
            card.refused(format!("{called} did not answer. Try again."));
            self.starting.waits = None;
            return view.request_frame();
        }
        card.go_ahead();
        self.starting.waits = None;
        // It may have told more than that, as that it has the repository or a
        // folder of this name: what the page says then comes before a start,
        // as at any other press.
        if same && there.is_some() && !card.asks_first(&world) && !self.hand_page(view, Some(behind)) {
            self.start_card(view, behind);
        }
        view.request_frame();
    }

    /// Takes what came in from the workers.
    pub(super) fn tend_starts(&mut self, view: View) {
        self.follow_ours(view);
        // Later than this whoever asked has gone on with something else.
        let early = self.starting.early.take().filter(|(since, _)| since.elapsed() < Duration::from_secs(10));
        if let Some((since, of)) = early {
            let computer = self.connection.name().to_owned();
            match of {
                Early::Of(folder, to) => self.compose_for(view, &folder, to),
                Early::Loose(folder) => self.new_work_without_project(view, &computer, folder.as_deref()),
                Early::Front => self.new_selected_workspace(view),
            }
            // Still too early: waited for since then, not since now.
            if let Some(again) = &mut self.starting.early {
                again.0 = since;
            }
        }
        let mut changed = self.tend_places(view) | self.starting.folders.as_mut().is_some_and(Folders::wake);
        if self.starting.writing() {
            // A computer that came since tells what it has too.
            self.ask_places(view, false);
        }
        self.tend_making(view);
        self.tend_fallen(view);
        self.tend_taken_back(view);
        self.tend_brought();
        self.tend_turning(view);
        let world = world(&self.connection, self.bar.as_ref(), &self.fleet, &self.starting.known);
        if let Some(card) = &mut self.starting.card {
            changed |= card.wake(view, &world);
        }
        changed |= self.starting.kept_anew(view);
        if changed {
            self.starting.keep();
            self.go_with_page(view);
            view.request_frame();
        }
        let news: Vec<_> = self.starting.starts.iter_mut().filter_map(Start::poll).collect();
        for item in news {
            match item {
                News::Made(id, made) => self.start_made(view, id, made),
                News::Failed(id) => self.start_failed(view, id),
            }
        }
        for start in &mut self.starting.starts {
            if start.tend(view) {
                view.request_frame();
            }
        }
        self.list_starts(view);
        self.tend_behind(view);
    }

    fn start_made(&mut self, view: View, id: u64, Made { terminal, warning, unsent, .. }: Made) {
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
        self.made_behind(id, terminal);
        view.waker().wake();
    }

    fn start_failed(&mut self, view: View, id: u64) {
        if self.goes_on_in_folder(view, id) {
            return;
        }
        if !self.waits_for(id) {
            if self.comes_too(view, id) {
                return;
            }
            if let Some(name) = self.starting.starts.iter().find(|start| start.id == id).map(Start::name) {
                self.failed_behind(view, id, &name);
            }
            return;
        }
        // Whoever waits for it sees at once what is wrong, with everything
        // as it was written.
        self.stop_waiting(view);
        self.reopen(view, id);
    }

    /// One that was cancelled for the project's own folder begins there, as
    /// the one it was: what was typed for it and whoever waits for it stay
    /// with it. What of the first is still there is said.
    fn goes_on_in_folder(&mut self, view: View, id: u64) -> bool {
        let Some(at) = self.starting.starts.iter().position(|start| start.id == id && start.then() == Some(Then::Folder)) else { return false };
        let start = &self.starting.starts[at];
        let cancelled = start.failed().is_some_and(|why| why.starts_with(crate::projects::progress::CANCELLED));
        let (Some(order), true, route) = (start.order.in_folder(), cancelled, start.connection.clone()) else { return false };
        let left = start.failed().filter(|_| !start.cancelled()).map(str::to_owned);
        let Some(bar) = self.bar_at(&route) else { return false };
        self.starting.starts[at] = Start::new(view, id, route, &bar.projects, order);
        if let Some(left) = left {
            self.toast(view, None, left, None);
        }
        self.list_starts(view);
        view.request_frame();
        true
    }

    /// Tells each computer's list of those on their way to it.
    pub(super) fn list_starts(&mut self, view: View) {
        let mut starts = std::mem::take(&mut self.starting.starts);
        starts.retain(|start| self.bar_of(&start.connection).is_none_or(|bar| !start.settled(bar)));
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
                .filter(|start| start.connection.same(&route) && !start.listed(bar))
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
        // What several agents were given is one thing that was written.
        let mut tasks = std::collections::HashSet::new();
        let going = starts.iter().filter(|start| start.unmade() && !start.order.words.is_empty()).filter(|start| start.order.among.as_ref().is_none_or(|among| tasks.insert(among.key.clone())));
        self.starting.drafts.going(going.map(|start| (start.order.kept_by(start.connection.name()), start.order.words.clone())).collect());
        self.starting.starts = starts;
        if changed {
            self.update_groups(view);
            if let Some(bar) = &mut self.bar {
                bar.lay_out(self.size, self.glyphs.scale);
            }
            view.request_frame();
        }
    }

    /// Has the list mark the projects for whose new work something waits that
    /// was written and never started.
    pub(super) fn tell_unstarted(&mut self, view: View) {
        let drafts = &mut self.starting.drafts;
        if self.bar.as_mut().is_some_and(|bar| bar.tell_unstarted(|computer, root| drafts.waits(computer, root))) {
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
        let (Some(card), Some(room)) = (&self.starting.card, self.page_room()) else { return };
        let caret = card.draw(&self.world(), room, &self.theme, marks);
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
        let page = match (self.starting.card.as_ref().filter(|_| self.screen.is_none() && self.writes()), self.page_room()) {
            (Some(card), Some(room)) => card.describe(&self.world(), room),
            _ => String::new(),
        };
        match &self.starting.folders {
            Some(folders) => page + &folders.describe(size, scale),
            None => page,
        }
    }
}

/// The profile of this id that the computer in the window lists.
fn bar_profile(bar: Option<&Bar>, id: &str) -> Option<Profile> {
    bar?.projects.profiles.as_ref()?.iter().find(|profile| !id.is_empty() && profile.id == id).cloned()
}

