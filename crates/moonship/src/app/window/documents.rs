//! A window owns its editor buffers. A parked buffer keeps its original
//! terminal, revision and computer. A matching path on a different route
//! must never revive that draft or accept its Save.
use super::*;
use crate::app::changes::Origin;
use crate::app::files::{Files, Outcome, Recent, Within};
use crate::app::menus::Reach;
use crate::app::projects::Projects;
use crate::app::pull_page::PullPage;
use crate::app::sidebar::{Goes, Stand};
use crate::app::sidebar::documents::{Action, Document};
use crate::app::voice::fields::Hears;
use crate::review::files::Catalog;

const MENU: isize = 1 << 20;

#[derive(Default)]
pub(super) struct Editors {
    parked: VecDeque<Box<Files>>,
    reviews: VecDeque<Changes>,
    pressed: Option<Action>,
    menu: Vec<u64>,
    resize: Option<(f64, i32)>,
    behind: Option<Behind>,
    /// What was behind as the page new work is written on came over it.
    under: Option<Behind>,
}

/// The document a tool or a command took the keyboard from.
#[derive(Clone, Copy, Default)]
struct Behind {
    key: u64,
    /// It is beside the Terminal, and whether keys go to that one.
    beside: bool,
    terminal_focus: bool,
}

/// The documents that go to another window, as they are: what is typed in
/// them with its Undo, and the place one was reading. Which of them was in
/// front, or behind what is.
#[derive(Default)]
pub(super) struct Part {
    files: VecDeque<Box<Files>>,
    reviews: VecDeque<Changes>,
    /// The pages of pull requests, whose tabs are one list for all windows.
    pages: Vec<PullPage>,
    /// What was opened lately in its project is so in both.
    recent: Recent,
    behind: Option<Behind>,
}

/// Takes those out of a list that go, the others staying in their order.
pub(super) fn taken<T>(from: &mut VecDeque<T>, goes: impl Fn(&T) -> bool) -> VecDeque<T> {
    let (part, left) = std::mem::take(from).into_iter().partition(goes);
    *from = left;
    part
}

impl Editors {
    pub fn files(&self) -> impl Iterator<Item = &Files> {
        self.parked.iter().map(|file| &**file)
    }

    pub fn forget(&mut self, route: &Connection, folder: &str) {
        self.parked.retain(|file| !file.connection.same(route) || file.folder != folder);
        self.reviews.retain(|review| !review.connection.same(route) || review.home.folder != folder);
    }

    /// Puts another document, or none, behind what is in front. A review
    /// keeps what it has read only while it is in view.
    fn set_behind(&mut self, next: Option<Behind>) {
        if let Some(old) = std::mem::replace(&mut self.behind, next)
            && self.behind.is_none_or(|b| b.key != old.key)
            && let Some(review) = self.reviews.iter_mut().find(|c| c.tab == old.key)
        {
            review.shelve();
        }
    }

    /// The page new work is written on comes over the Terminals: what was
    /// set aside for it stays under it, apart from what is set aside while
    /// it is there.
    pub fn lay_page(&mut self) {
        self.under = self.behind.take();
    }

    /// The page goes: what is under it is there again.
    pub fn lift_page(&mut self) {
        let under = self.under.take();
        self.set_behind(under);
    }

    /// The notes of these reviews changed in the store: they read it again.
    pub fn given(&mut self, origin: &Origin) {
        for review in self.reviews.iter_mut().filter(|review| origin.is(review)) {
            review.keep_notes();
        }
    }


    pub fn review(&self, key: u64) -> Option<&Changes> {
        self.reviews.iter().find(|review| review.tab == key)
    }

    pub fn file(&self, key: u64) -> Option<&Files> {
        self.parked.iter().find(|f| f.tab == key).map(|f| &**f)
    }

    /// Those that are not in front, for what is said into a note of one.
    pub fn hear(&mut self) -> impl Iterator<Item = &mut dyn Hears> {
        let files = self.parked.iter_mut().map(|file| &mut **file as &mut dyn Hears);
        files.chain(self.reviews.iter_mut().map(|review| review as &mut dyn Hears))
    }

    /// Draws the document that waits behind a tool, without the keyboard.
    pub fn draw(&mut self, key: u64, view: View, at: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        if let Some(file) = self.parked.iter_mut().find(|f| f.tab == key) {
            file.draw_behind(view, at, scale, theme, marks);
        } else if let Some(review) = self.reviews.iter_mut().find(|c| c.tab == key) {
            review.draw(view, at, scale, theme, false, marks);
        }
    }
}

/// The tab of a file. Where files go by repository its path begins with the
/// name of its own, so that two of one name are told apart.
fn entry(file: &Files, bar: &Bar, active: bool) -> Option<Document> {
    let path = file.path()?;
    Some(Document {
        key: file.tab,
        review: false,
        pull: false,
        path: bar.repository_at(&file.stand()).map_or_else(|| path.to_owned(), |name| format!("{name}/{path}")),
        edited: file.edited(),
        active,
        split: file.split,
    })
}

fn review_tab(changes: &Changes, active: bool) -> Document {
    Document {
        key: changes.tab,
        path: changes.title(),
        review: true,
        pull: false,
        edited: false,
        active,
        split: None,
    }
}

impl Viewer {
    /// Whether a file or changes have a tab anywhere: that is the window's
    /// alone, and goes with it.
    pub(super) fn has_documents(&self) -> bool {
        let mut files = self.files.iter().chain(&self.editors.parked);
        self.changes.is_some() || !self.editors.reviews.is_empty() || files.any(|file| file.path().is_some())
    }

    pub(super) fn active_document(&self) -> Option<u64> {
        self.changes
            .as_ref()
            .map(|c| c.tab)
            .or_else(|| self.files.as_ref().filter(|f| !f.terminal_focus).map(|f| f.tab))
            .or_else(|| self.pull_in_front().filter(|_| self.pull_focus))
    }

    pub(super) fn resume_review(&mut self, view: View, workspace: &str) -> bool {
        let here = |review: &Changes| review.connection.same(&self.connection) && review.home.workspace == workspace;
        let Some(i) = self.editors.reviews.iter().position(here) else { return false };
        let mut review = self.editors.reviews.remove(i).unwrap();
        if review.shelved() {
            review.renew(view);
        }
        self.park_editor();
        self.changes = Some(review);
        view.request_frame();
        true
    }

    pub(super) fn reachable(&self, spot: Spot) -> bool {
        let Some(doc) = spot.document else { return true };
        self.bar.as_ref().is_some_and(|bar| self.document_at(&self.connection, bar, spot.terminal, doc).is_some())
    }

    pub(super) fn document_at(&self, route: &Connection, bar: &Bar, id: u32, key: u64) -> Option<Document> {
        let folder = bar.works_in(id)?;
        // Also one of any repository of its workspace.
        let there = |file: &Files| file.folder == folder || file.stand().workspace.is_some_and(|of| bar.workspace_of(id).is_some_and(|ws| ws.by_repository() && ws.holds(&of)));
        if let Some(review) = self
            .changes
            .iter()
            .chain(&self.editors.reviews)
            .find(|c| c.tab == key && c.connection.same(route) && bar.workspace_of(id).is_some_and(|ws| ws.id == c.home.workspace))
        {
            return Some(review_tab(review, false));
        }
        self.files
            .iter()
            .chain(&self.editors.parked)
            .find(|f| f.tab == key && f.connection.same(route) && there(f))
            .and_then(|f| entry(f, bar, false))
    }

    /// Until a computer has told its workspaces a row stands for each
    /// folder its Terminals are in. A review opened on one goes on with the
    /// workspace it turns out to be.
    pub(super) fn settle_reviews(&mut self) {
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.projects.ready) else { return };
        for review in self.changes.iter_mut().chain(&mut self.editors.reviews) {
            if Projects::stands_in(&review.home.workspace) && review.connection.same(&self.connection)
                && let Some(home) = Home::of(bar, review.home.terminal, self.shipping.older()).filter(|home| !Projects::stands_in(&home.workspace))
            {
                review.home = home;
                self.notebooks.settle(review);
            }
        }
    }

    /// Whether a file waits, with what is typed in it, until its repository is
    /// back in the project it was taken out of.
    pub(super) fn waits_for_repository(&self, file: &Files) -> bool {
        file.stand().workspace.is_some_and(|id| self.bar_at(&file.connection).is_some_and(|bar| bar.projects.taken_out(&id)))
    }

    /// What is open of a repository that was taken out of its project goes
    /// from sight with it. A file and the page of its pull request wait, with
    /// what was written there, and have their tabs again once it is back. Its
    /// diff closes.
    fn put_by_taken_out(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let out = |connection: &Connection, id: &str| connection.same(&self.connection) && bar.projects.taken_out(id);
        let reviews: Vec<u64> = self.editors.reviews.iter().filter(|review| out(&review.connection, &review.home.of)).map(|review| review.tab).collect();
        let review = self.changes.as_ref().filter(|changes| out(&changes.connection, &changes.home.of)).map(|changes| changes.tab);
        let file = self.files.as_ref().filter(|file| file.stand().workspace.is_some_and(|id| out(&file.connection, &id))).map(|file| file.tab);
        let page = self.pull_page.as_ref().filter(|page| out(&page.connection, &page.id)).map(|_| self.pull_in_front());
        for key in reviews {
            self.close_behind(view, key);
        }
        if review.is_some() {
            self.put_away_changes();
        }
        if file.is_some() {
            self.park_editor();
        }
        if page.is_some() {
            self.close_pull_page(view);
        }
        if let Some(key) = review.or(file).or(page.flatten()) {
            self.document_closed(key);
            view.request_frame();
        }
        for at in 0..self.editors.parked.len() {
            if self.waits_for_repository(&self.editors.parked[at])
                && let Some(words) = self.editors.parked[at].waits_out()
            {
                self.toast_failed(view, words);
            }
        }
    }

    pub(super) fn sync_document_tabs(&mut self, view: View) {
        self.settle_reviews();
        self.bring_back_pull_tabs();
        self.forget_pull_tabs();
        self.put_by_taken_out(view);
        let workspace_in_front = self.bar.as_ref().and_then(Bar::workspace_in_front).map(|ws| ws.id.clone());
        // A diff page is its workspace's: another workspace in front, it
        // waits in its own workspace's tabs and comes back with it. No
        // page shows one workspace's files under another's.
        if self.changes.as_ref().is_some_and(|changes| !self.review_in_front(changes, workspace_in_front.as_deref())) {
            if let Some(mut review) = self.changes.take() {
                review.shelve();
                if self.editors.behind.is_some_and(|behind| behind.key == review.tab) {
                    self.editors.set_behind(None);
                }
                self.editors.reviews.push_back(review);
            }
            view.request_frame();
        }
        let pulls = self.pull_documents(workspace_in_front.as_deref());
        let Some(bar) = &mut self.bar else { return };
        self.editors
            .reviews
            .retain(|c| !c.connection.retired() && (!c.connection.same(&self.connection) || bar.keeps(&c.home.workspace)));
        let entries = if self.editors.parked.is_empty()
            && self.files.is_none()
            && self.changes.is_none()
            && self.editors.reviews.is_empty()
            && pulls.is_empty()
        {
            Vec::new()
        } else {
            let workspace = bar.workspace_in_front().map(|ws| ws.id.as_str());
            let in_front = self.changes.is_some() || self.files.as_ref().is_some_and(|f| f.path().is_some());
            let behind = self.editors.behind.filter(|_| !in_front).map(|b| b.key);
            let mut entries = self
                .editors
                .parked
                .iter()
                .filter(|f| f.connection.same(&self.connection) && bar.has_file(&f.stand()))
                .filter_map(|f| entry(f, bar, Some(f.tab) == behind))
                .collect::<Vec<_>>();
            entries.extend(self.files.as_ref().and_then(|f| entry(f, bar, true)));
            entries.extend(
                self.editors
                    .reviews
                    .iter()
                    .filter(|c| c.connection.same(&self.connection) && Some(c.home.workspace.as_str()) == workspace)
                    .map(|c| review_tab(c, Some(c.tab) == behind)),
            );
            entries.extend(self.changes.as_ref().map(|c| review_tab(c, true)));
            entries.extend(pulls);
            entries.sort_by_key(|d| d.key);
            entries
        };
        if bar.set_documents(entries) {
            let open = self
                .files
                .iter()
                .chain(&self.editors.parked)
                .filter(|f| f.connection.same(&self.connection) && !self.waits_for_repository(f))
                .map(|f| f.tab)
                .chain(self.changes.iter().chain(&self.editors.reviews).map(|c| c.tab))
                .chain(pull_tabs::tabs().iter().map(|tab| tab.tab))
                .collect::<std::collections::HashSet<_>>();
            self.trail.retain(|s| s.document.is_none_or(|key| open.contains(&key)));
            self.place();
            view.request_frame();
        }
        let agent = self.agent_here();
        if let Some(changes) = &mut self.changes
            && std::mem::replace(&mut changes.agent, agent.clone()) != agent
        {
            view.request_frame();
        }
        let asks = self.files.as_ref().map(|file| self.ask_label(file.id));
        // Over a file stands the name it is found under in the list of files,
        // and stays there where that is gone.
        let project = self.files.as_ref().and_then(|file| self.bar.as_ref()?.called_at(&file.stand()));
        if let Some(file) = &mut self.files {
            file.project = project.or(file.project.take());
            file.tab_close = self.bar.as_ref().and_then(|bar| bar.close_document(file.tab));
            file.window = self.size;
            file.asks = asks.unwrap_or_default();
            if self.bar.as_ref().and_then(Bar::file_dock).is_none() {
                file.terminal_focus = false;
            }
        }
    }

    /// Whether a diff page is of the workspace in front, on the computer in
    /// front.
    pub(super) fn review_in_front(&self, review: &Changes, workspace: Option<&str>) -> bool {
        review.connection.same(&self.connection) && Some(review.home.workspace.as_str()) == workspace
    }

    fn park_review(&mut self) {
        if self.changes.as_ref().is_some_and(Changes::can_switch)
            && let Some(mut review) = self.changes.take()
        {
            if self.editors.behind.is_none_or(|b| b.key != review.tab) {
                review.shelve();
            }
            self.editors.reviews.push_back(review);
        }
    }

    /// What is typed in the reviews of a computer that ended, and not kept
    /// as a note, stays for its lines.
    pub(super) fn keep_reviews(&mut self, route: &Connection) {
        let mut left = VecDeque::new();
        for review in std::mem::take(&mut self.editors.reviews) {
            match review.connection.same(route) {
                true => self.notebooks.store(review),
                false => left.push_back(review),
            }
        }
        self.editors.reviews = left;
    }

    /// Files open on a computer whose Terminals began anew stand beside those
    /// of their folder, with what is typed in them.
    pub(super) fn move_files(&mut self) {
        let (Some(bar), here) = (&self.bar, &self.connection) else { return };
        let before = |file: &&mut Box<Files>| file.connection.name() == here.name() && !file.connection.same(here);
        for file in self.files.iter_mut().chain(&mut self.editors.parked).filter(before) {
            file.connection = here.clone();
            file.id = bar.ids().into_iter().find(|&id| bar.works_in(id) == Some(file.folder.as_str())).unwrap_or(0);
        }
    }

    /// Takes out the documents of what goes to another window.
    pub(super) fn documents_part(&mut self, route: &Connection, goes: &Goes) -> Part {
        let file = |file: &Files| file.connection.same(route) && goes.stands(&file.stand());
        let review = |review: &Changes| review.connection.same(route) && goes.workspace(&review.home.workspace);
        let page = |page: &PullPage| page.connection.same(route) && goes.workspace(&page.id);
        let beside = self.bar.as_ref().and_then(Bar::file_dock).is_some();
        let tab = self.pull_in_front();
        let mut part = Part::default();
        if let Some(mut review) = self.changes.take_if(|changes| review(changes)) {
            review.in_window();
            part.behind = Some(Behind { key: review.tab, ..Behind::default() });
            part.reviews.push_back(review);
        }
        // A picker opened from a Terminal has no document to keep.
        if let Some(mut file) = self.files.take_if(|f| file(f)).filter(|f| f.path().is_some() || f.unsaved()) {
            part.behind = part.behind.or(Some(Behind { key: file.tab, beside, terminal_focus: file.terminal_focus }));
            file.shelve();
            part.files.push_back(file);
        }
        if let Some(open) = self.pull_page.take_if(|open| page(open)) {
            let split = tab.map(|key| Behind { key, beside: true, terminal_focus: !self.pull_focus });
            part.behind = part.behind.or(split);
            part.pages.push(open);
        }
        part.files.append(&mut taken(&mut self.editors.parked, |f| file(f)));
        part.reviews.append(&mut taken(&mut self.editors.reviews, review));
        part.pages.extend(self.pull_pages.extract_if(.., |open| page(open)));
        part.recent = self.recent_files.clone();
        let its = |behind: &mut Behind| {
            let mut keys = part.files.iter().map(|f| f.tab).chain(part.reviews.iter().map(|review| review.tab));
            keys.any(|key| key == behind.key)
        };
        // Under a page of new work that does not go it was in front.
        let (behind, under) = (self.editors.behind.take_if(its), self.editors.under.take_if(its));
        part.behind = part.behind.or(behind).or(under);
        (self.editors.pressed, self.editors.resize) = (None, None);
        part
    }

    /// Puts them in behind their tabs. The one that was in front comes there
    /// again where what it is of is what one looks at `here`.
    pub(super) fn join_documents(&mut self, view: View, part: Part, here: bool) {
        let Part { files, reviews, pages, recent, behind } = part;
        self.editors.parked.extend(files.into_iter().map(|mut file| {
            file.in_window(view);
            file
        }));
        self.editors.reviews.extend(reviews.into_iter().map(|mut review| {
            if !here || behind.is_none_or(|behind| behind.key != review.tab) {
                review.shelve();
            }
            review
        }));
        PullPage::join(&mut self.pull_pages, pages);
        self.recent_files.join(recent);
        if here {
            self.editors.set_behind(behind);
        }
    }

    pub(super) fn park_editor(&mut self) {
        self.park_review();
        // A pull request in front goes behind its tab.
        self.park_pull();
        // A picker opened from a shell has no document to keep.
        if let Some(mut file) = self.files.take_if(|f| f.path().is_some() || f.unsaved()) {
            file.shelve();
            self.editors.parked.push_back(file);
        }
        self.files = None;
        self.pressed = None;
    }

    /// Makes room for a tool or a command. The document stays in view
    /// behind it, and comes back once that has ended without going
    /// anywhere.
    pub(super) fn set_aside(&mut self) {
        let beside = self.bar.as_ref().and_then(Bar::file_dock).is_some();
        let behind = match (&self.changes, &self.files) {
            (Some(review), _) => Some(Behind { key: review.tab, ..Behind::default() }),
            (_, Some(file)) if file.path().is_some() => {
                Some(Behind { key: file.tab, beside, terminal_focus: file.terminal_focus })
            }
            _ => None,
        };
        if behind.is_some() {
            self.editors.set_behind(behind);
        }
        self.park_editor();
    }

    /// The document in view behind a tool. The tabs tell which, as they
    /// know what belongs to this Terminal.
    pub(super) fn behind(&self) -> Option<u64> {
        let shown = self.bar.as_ref()?.open_documents().iter().find(|d| d.active)?.key;
        let in_front = self.changes.as_ref().map(|c| c.tab).or(self.files.as_ref().map(|f| f.tab));
        (in_front != Some(shown)).then_some(shown)
    }

    /// Another place was chosen: a document set aside waits in its tab.
    /// One beside the Terminals stays beside the next in its folder.
    pub(super) fn leave_document(&mut self) {
        match &mut self.editors.behind {
            Some(behind) if behind.beside => behind.terminal_focus = true,
            _ => self.editors.set_behind(None),
        }
    }

    /// The same, and one beside the Terminals waits in its tab as well.
    pub(super) fn leave_document_in_its_tab(&mut self) {
        self.editors.set_behind(None);
    }

    /// The document in front has closed. The one before it at this
    /// Terminal comes back, if it was not the Terminal itself.
    pub(super) fn document_closed(&mut self, closed: u64) {
        // In front of the page new work is written on, the page is.
        let here = self.bar.as_ref().and_then(Bar::selection).filter(|_| !self.starting.writing());
        let before = self
            .trail
            .recent(|s| Some(s.terminal) == here && s.document != Some(closed))
            .and_then(|s| s.document)
            .map(|key| Behind { key, ..Behind::default() });
        self.editors.set_behind(before);
    }

    /// Brings back the document set aside, once nothing is in front and no
    /// press or new terminal is still to be settled.
    pub(super) fn return_to_document(&mut self, view: View) {
        if self.editors.behind.is_none()
            || self.card_in_front()
            || self.pressing()
            || self.opening()
            || self.files.as_ref().is_some_and(|f| f.path().is_none())
        {
            return;
        }
        // A document opened since has taken its place.
        if self.files.is_some() || self.changes.is_some() {
            self.editors.set_behind(None);
            return;
        }
        let Some(behind) = self.editors.behind else { return };
        self.show_document(view, behind.key);
        self.editors.set_behind(None);
        if behind.beside
            && let Some(file) = self.files.as_mut().filter(|f| f.tab == behind.key)
        {
            file.terminal_focus = behind.terminal_focus;
        } else if behind.beside && self.pull_in_front() == Some(behind.key) {
            self.pull_focus = !behind.terminal_focus;
        }
    }

    pub(super) fn document_opened(&mut self, view: View, previous: Option<Box<Files>>, line: usize) {
        self.park_review();
        self.park_pull();
        if let Some(old) = previous {
            self.editors.parked.push_back(old);
        }
        let Some(current) = &self.files else { return };
        // Quick Open and a diff link can name a file that is already open.
        // Keep the buffer's original disk revision for conflict detection.
        if let Some(index) = self.editors.parked.iter().position(|f| {
            f.connection.same(&current.connection) && f.folder == current.folder && f.path() == current.path()
        }) {
            let mut next = self.editors.parked.remove(index).unwrap();
            next.attached = self.file_attached(&next);
            next.come_to(line);
            if next.attached {
                next.recheck(view);
            }
            self.files = Some(next);
        }
    }

    /// Brings back a file that is open behind another: whether it is in front
    /// now.
    pub(super) fn return_to_file(&mut self, view: View, at: &Stand, path: &str, line: usize, within: Option<&Within>) -> bool {
        let Some(bar) = &self.bar else { return false };
        let here = &self.connection;
        let Some(file) = self
            .editors
            .parked
            .iter_mut()
            .find(|f| f.connection.same(here) && (f.folder == at.folder && f.path() == Some(path) && f.is_within(within) || bar.stands(&f.stand()) && f.is_file(&at.folder, path)))
        else {
            return false;
        };
        // What it was read through is gone, such as its repository from a
        // project: it goes on where it is asked for.
        if !bar.stands(&file.stand()) {
            file.read_at(at.clone());
        }
        let key = file.tab;
        // A picker opened from a shell has no document of its own. Never
        // let it block switching to a real buffer.
        if self.files.as_ref().is_some_and(|f| f.path().is_none() && !f.unsaved()) {
            self.files = None;
        }
        self.show_document(view, key);
        let Some(file) = self.files.as_deref_mut().filter(|f| f.tab == key) else { return false };
        file.come_to(line);
        true
    }

    pub(super) fn show_document(&mut self, view: View, key: u64) {
        if self.is_pull_tab(key) {
            if self.changes.as_ref().is_none_or(Changes::can_switch) && self.files.as_ref().is_none_or(|f| f.can_switch()) {
                self.show_pull_tab(view, key);
            }
            return;
        }
        if self.changes.as_ref().is_some_and(|c| c.tab == key || !c.can_switch()) {
            return;
        }
        if let Some(f) = &mut self.files {
            f.terminal_focus = false;
        }
        if self.files.as_ref().is_some_and(|f| f.tab == key || !f.can_switch()) {
            return;
        }
        if let Some(review) = self.editors.reviews.iter().find(|review| review.tab == key) {
            let workspace = review.home.workspace.clone();
            if self.bar.as_ref().and_then(Bar::workspace_in_front).is_some_and(|ws| ws.id == workspace) {
                self.resume_review(view, &workspace);
            }
            return;
        }
        let Some(index) = self.editors.parked.iter().position(|f| f.tab == key) else {
            return;
        };
        let Some(bar) = self.bar.as_ref() else {
            return;
        };
        let file = &self.editors.parked[index];
        if !file.connection.same(&self.connection) || !bar.has_file(&file.stand()) {
            return;
        }
        let mut next = self.editors.parked.remove(index).unwrap();
        self.park_editor();
        next.attached = self.file_attached(&next);
        if next.attached {
            next.recheck(view);
        }
        self.files = Some(next);
        self.pressed = None;
        view.request_frame();
    }

    /// Files were renamed or moved, by their paths from `top`: their tabs go
    /// with them, those of the same workspace also into another of its
    /// `folders`.
    pub(super) fn files_moved(&mut self, view: View, route: &Connection, top: &str, paths: [&str; 2], folders: &[(Stand, Arc<Catalog>)]) {
        let [from, to] = paths.map(|path| format!("{}/{path}", top.trim_end_matches('/')));
        let of = |at: &Stand| self.bar.as_ref().and_then(|bar| bar.workspace_at(at)).map(|ws| ws.id.clone());
        let theirs = folders.first().and_then(|(at, _)| of(at));
        for file in self.files.iter_mut().map(|f| &mut **f).chain(self.editors.parked.iter_mut().map(|f| &mut **f)) {
            if file.connection.same(route) {
                let folders = if of(&file.stand()) == theirs { folders } else { &[] };
                file.moved(view, &from, &to, folders);
            }
        }
        view.request_frame();
    }

    fn file_attached(&self, f: &Files) -> bool {
        self.connection.same(&f.connection)
            && !f.connection.retired()
            && !f.connection.stale()
            && self
                .bar
                .as_ref()
                .is_some_and(|b| b.stands(&f.stand()))
    }

    /// The strip's split button puts the file in front beside the Terminal,
    /// or back. Whether there is one to.
    /// A file's or a pull request's tab beside the Terminal, or back among
    /// the tabs, from its menu (0.31): it comes in front, and the strip's
    /// split of before puts it there.
    pub(super) fn move_document(&mut self, view: View, key: u64, beside: bool) {
        self.show_document(view, key);
        let docked = if self.is_pull_tab(key) {
            pull_tabs::tabs().iter().any(|tab| tab.tab == key && tab.split.is_some())
        } else {
            self.files.as_ref().is_some_and(|file| file.tab == key && file.split.is_some())
        };
        if docked != beside {
            self.document_action(view, Action::Split(key));
        }
    }

    /// What came for files that are behind their tabs by now: one that was
    /// saved shows so, one that was to close then does, and of one that
    /// could not be saved the window says why, wherever one looks.
    pub(super) fn hear_behind(&mut self, view: View) {
        let mut i = 0;
        while i < self.editors.parked.len() {
            let out = self.waits_for_repository(&self.editors.parked[i]);
            let file = &mut self.editors.parked[i];
            if !file.listens() {
                i += 1;
                continue;
            }
            let (key, (outcome, trouble)) = (file.tab, file.hear(view, &mut self.recent_files, out));
            let saved = std::mem::take(&mut file.saved).then(|| (file.connection.clone(), file.stand()));
            let asks = file.asks();
            if let Some((connection, at)) = saved {
                self.file_saved(view, &connection, &at);
            }
            if let Some(words) = trouble {
                self.toast_failed(view, words);
            }
            match outcome {
                Outcome::Close => {
                    self.editors.parked.remove(i);
                    self.behind_closed(key);
                }
                Outcome::Command(n) => return self.handle(view, Event::Command(n)),
                // Of what was typed since it was saved it asks in front.
                _ if asks => self.show_document(view, key),
                _ => i += 1,
            }
        }
    }

    fn behind_closed(&mut self, key: u64) {
        if self.behind() == Some(key) && self.active_document() != Some(key) {
            self.editors.set_behind(None);
        }
    }

    /// Closes a document in the back. One with changes that are not saved
    /// comes to the front, to ask about them; one that is being saved goes
    /// once it is.
    fn close_behind(&mut self, view: View, key: u64) {
        if let Some(i) = self.editors.reviews.iter().position(|review| review.tab == key)
            && let Some(review) = self.editors.reviews.remove(i)
        {
            self.notebooks.store(review);
        } else if let Some(i) = self.editors.parked.iter().position(|file| file.tab == key) {
            if self.editors.parked[i].closes_once_saved() {
                return;
            }
            if self.editors.parked[i].unsaved() {
                self.show_document(view, key);
            } else {
                self.editors.parked.remove(i);
            }
        }
        self.behind_closed(key);
    }

    pub(super) fn document_action(&mut self, view: View, a: Action) {
        match a {
            Action::Split(key) if self.is_pull_tab(key) => self.split_pull_tab(key),
            Action::Close(key) if self.is_pull_tab(key) => self.close_pull_tab(view, key),
            Action::Split(key) => {
                if let Some(f) = &mut self.files
                    && f.tab == key
                {
                    f.split = if f.split.is_some() { None } else { Some(5000) };
                    f.terminal_focus = false;
                }
            }
            Action::Select(key) => self.show_document(view, key),
            Action::Close(key) => {
                if self.active_document() != Some(key) && self.files.as_ref().is_none_or(|file| file.tab != key) {
                    self.close_behind(view, key);
                }
                if self.changes.as_ref().is_some_and(|c| c.tab == key && c.can_switch()) {
                    self.put_away_changes();
                    self.document_closed(key);
                }
                if let Some(f) = &mut self.files
                    && f.tab == key
                    && matches!(f.close_tab(view), Outcome::Close)
                {
                    self.files = None;
                    self.document_closed(key);
                }
            }
        }
        view.request_frame();
    }

    /// Steps through the tabs where files stand among them: whether they do.
    fn step_document(&mut self, view: View, delta: isize) -> bool {
        let Some(bar) = &self.bar else { return false };
        let documents = bar.open_documents();
        if documents.is_empty() {
            return false;
        }
        let file = documents.iter().find(|document| document.active).filter(|_| self.active_document().is_some());
        let Some(front) = file.map(|file| Tab::File(file.key)).or_else(|| Some(Tab::Panes(vec![bar.selection()?]))) else { return false };
        let mut turn = bar.in_turn();
        let Some(from) = turn.iter().position(|tab| *tab == front) else { return false };
        let next = (from as isize + delta).rem_euclid(turn.len() as isize) as usize;
        match turn.swap_remove(next) {
            Tab::Panes(ids) => {
                if bar.file_dock().is_some()
                    && let Some(f) = &mut self.files
                {
                    f.terminal_focus = true;
                } else {
                    self.park_editor();
                }
                self.look_at(view, ids[0]);
            }
            Tab::File(key) => self.show_document(view, key),
        }
        view.request_frame();
        true
    }

    pub(super) fn document_input(&mut self, view: View, event: &Event) -> bool {
        // The normal save/discard dialog also protects edits left on a
        // different computer. Process one file per explicit response.
        if matches!(event, Event::Close)
            || matches!(event,Event::Command(n) if Command::numbered(*n)==Some(Command::Quit))
        {
            if !self.files.as_ref().is_some_and(|f| f.unsaved())
                && let Some(i) = self.editors.parked.iter().position(|f| f.unsaved() && !self.waits_for_repository(f))
            {
                let mut next = self.editors.parked.remove(i).unwrap();
                // Cancel must also leave the clean tab that was in front
                // of this draft open, including its scroll and undo state.
                if self.files.as_ref().is_some_and(|f| f.path().is_some()) {
                    self.park_editor();
                }
                next.attached = self.file_attached(&next);
                self.files = Some(next);
            }
            return false;
        }
        // Esc puts the edge of a file or a pull request that is dragged back,
        // as that of a split: it is let go of where it was pressed.
        if let Some((from, _)) = self.editors.resize
            && matches!(event, Event::Key(key) if key.kind == Some(KeyKind::Down) && key.code == ESCAPE && !key.composing)
        {
            let there = native::Mouse { kind: MouseKind::Up, button: 0, x: from, y: 0., modifiers: 0, clicks: 1 };
            view.request_frame();
            return self.document_input(view, &Event::Mouse(there));
        }
        let Some(bar) = self.bar.as_ref() else { return false };
        if matches!(event, Event::Focus(false) | Event::Resized { .. } | Event::Command(_)) {
            self.editors.pressed = None;
            self.editors.resize = None;
        }
        // The keys a Terminal would take as shortcuts are the same here.
        let command = match event {
            Event::Command(n) => Command::numbered(*n),
            Event::Key(k) if k.kind == Some(KeyKind::Down) && !k.composing => {
                shortcut_of(k).or_else(|| (self.changes.is_none() && self.lineless() && Files::is_line_key(k)).then_some(Command::GoToLine))
            }
            _ => None,
        };
        let in_front = self.files.is_some() || self.changes.is_some();
        // A Split changes in sight, so a tool in front of it goes away. A
        // history is never emptied out of sight.
        let covered = bar.file_replaces_terminal()
            || command == Some(Command::ClearScrollback) && self.tool_in_front();
        if covered && let Some(behind) = command.filter(|c| c.reach() == Reach::Behind) {
            if matches!(behind, Command::PreviousMessage | Command::NextMessage) {
                self.does_not_fit(view, behind);
            }
            return true;
        }
        if self.chrome_blocked() {
            self.editors.pressed = None;
            return false;
        }
        if matches!(command, Some(Command::NextTerminal | Command::PreviousTerminal)) {
            return self.step_document(view, if command == Some(Command::NextTerminal) { 1 } else { -1 });
        }
        if in_front && let Some(command) = command {
            let reach = match command {
                Command::NavigateBack | Command::NavigateForward => {
                    self.navigate(view, if command == Command::NavigateBack { -1 } else { 1 });
                    return true;
                }
                // Each puts away again what it opened.
                _ => command.reach(),
            };
            if reach == Reach::Document {
                let unfit = match &self.changes {
                    Some(_) => Self::only_of_a_file(command),
                    None => self.lineless() && Self::of_lines(command),
                };
                if unfit {
                    self.does_not_fit(view, command);
                }
                return unfit;
            }
            if matches!(event, Event::Key(_)) {
                self.handle(view, Event::Command(command as isize));
                return true;
            }
            match reach {
                Reach::Terminal => self.park_editor(),
                Reach::Front => self.set_aside(),
                Reach::Document | Reach::Window | Reach::Behind => {}
            }
            view.request_frame();
            return false;
        }
        if let Event::Command(n) = event
            && (MENU..MENU << 1).contains(n)
        {
            if let Some(&key) = self.editors.menu.get((n - MENU) as usize) {
                self.show_document(view, key);
            }
            self.editors.menu.clear();
            self.context = None;
            return true;
        }
        let Event::Mouse(m) = event else { return false };
        if let Some((from, width)) = self.editors.resize {
            if m.kind == MouseKind::Up {
                self.editors.resize = None;
            }
            let full = f64::from(bar.main_area().width).max(1.);
            let share = ((f64::from(width) + (from - m.x)) * 10000. / full).round().clamp(1000., 9000.) as u16;
            let pull = self.pull_in_front().filter(|_| self.files.is_none());
            if let Some(file) = &mut self.files
                && matches!(m.kind, MouseKind::Up | MouseKind::Dragged)
            {
                file.split = Some(share);
            }
            // A pull request's tab beside the chat is as wide as dragged.
            if let Some(key) = pull
                && matches!(m.kind, MouseKind::Up | MouseKind::Dragged)
            {
                self.share_pull_tab(key, share);
                if m.kind == MouseKind::Up {
                    self.keep_pull_tabs();
                }
            }
            return true;
        }
        if self.pressed.is_none()
            && bar.file_divider().is_some_and(|r| r.contains(m.x, m.y))
            && let Some(dock) = bar.file_dock()
        {
            if m.kind == MouseKind::Down && m.button == 0 {
                if m.clicks == 2 {
                    if let Some(file) = &mut self.files {
                        file.split = Some(5000);
                    }
                } else {
                    self.editors.resize = Some((m.x, dock.width));
                }
            }
            if let Some(b) = &mut self.bar {
                b.point_at(Some((m.x, m.y)));
            }
            native::set_pointer(Pointer::ResizeAcross);
            view.request_frame();
            return true;
        }
        let hit = bar.document_at(m.x, m.y);
        if m.kind == MouseKind::Up
            && let Some(action) = self.editors.pressed.take()
        {
            if m.button == 0 && hit == Some(action) {
                self.document_action(view, action);
            }
            return true;
        }
        if self.pressed.is_some() || self.held.is_some() {
            return false;
        }
        if let Some(f) = &mut self.files
            && let Some(dock) = bar.file_dock()
            && m.kind == MouseKind::Down
            && bar.main_area().contains(m.x, m.y)
        {
            if m.x >= f64::from(dock.x) {
                f.terminal_focus = false;
                view.request_frame();
            } else if bar.button_at(m.x, m.y).is_none() {
                f.terminal_focus = true;
                view.request_frame();
                return false;
            }
        }
        if hit.is_some() {
            match m.kind {
                MouseKind::Down if m.button == 0 => self.editors.pressed = hit,
                MouseKind::Moved => {
                    view.tool_tip(bar.document_tip(m.x, m.y));
                    native::set_pointer(Pointer::Link);
                    if let Some(b) = &mut self.bar {
                        b.point_at(Some((m.x, m.y)));
                    }
                    view.request_frame();
                }
                _ => {}
            }
            return true;
        }
        if (self.files.is_some() || self.changes.is_some())
            && m.kind == MouseKind::Down
            && m.button == 0
            && bar.tab_at(m.x, m.y).is_some()
        {
            self.set_aside();
            view.request_frame();
        }
        false
    }

    /// Whether a command passes the file or the review in front, for the
    /// window to answer.
    pub(super) fn for_window(&self, event: &Event) -> bool {
        matches!(event, Event::Command(n) if Command::numbered(*n)
            .is_some_and(|c| matches!(c.reach(), Reach::Window | Reach::Behind)))
    }

    pub(super) fn for_terminal(&self, event: &Event) -> bool {
        let Some(f) = self.files.as_ref().filter(|f| f.alongside_tree()) else {
            return false;
        };
        let Some(bar) = &self.bar else { return false };
        let Some(dock) = bar.file_dock() else { return false };
        match event {
            Event::Mouse(m) => self.pressed.is_some() || m.x < f64::from(dock.x) && bar.main_area().contains(m.x, m.y),
            Event::Scroll(s) => s.x < f64::from(dock.x) && bar.main_area().contains(s.x, s.y),
            Event::Key(_)
            | Event::Text(_)
            | Event::Paste(_)
            | Event::Drop { .. }
            | Event::Marked { .. }
            | Event::Copy => f.terminal_focus,
            Event::Command(n) if f.terminal_focus => matches!(
                Command::numbered(*n),
                Some(
                    Command::Find
                        | Command::FindPrevious
                        | Command::FindNext
                        | Command::SelectAll
                        | Command::PageUp
                        | Command::PageDown
                        | Command::ScrollToTop
                        | Command::ScrollToBottom
                        | Command::ClearScrollback
                )
            ),
            _ => false,
        }
    }
}
