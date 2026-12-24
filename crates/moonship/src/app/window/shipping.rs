//! The panel's Changes in the window: which workspace it is about, who gets
//! a press on it, and what that opens.
use super::*;
use crate::app::changes::{Beside, Shown, SourceGroup, SourceItem, Staging};
use crate::app::menus::Reach;
use crate::app::pull_request::{Outcome as Closed, PullRequest};
use crate::app::talk::several::Part as Turn;
use crate::app::files::conflicts::FIRST;
use crate::app::question::{Question, Tone, Words as Asked};
use crate::app::projects::Projects;
use crate::app::sidebar::Goes;
use crate::app::shipping::{All, Asked as ShipAsked, Asking, Front, Opens, Outcome as Pressed, Pick, Seeing, Step};
use std::path::Component;

/// A path without the ".." in it: an agent names a file of another
/// repository from its own folder.
fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => _ = plain.pop(),
            Component::CurDir => {}
            part => plain.push(part),
        }
    }
    plain
}

/// What goes to another window of a workspace's work with Git: the panel's,
/// the form of a pull request that is open and those on their way, and the
/// agent that writes a commit's words.
#[derive(Default)]
pub(super) struct Part {
    works: crate::app::shipping::Part,
    form: Option<PullRequest>,
    forms: Vec<PullRequest>,
    writing: Vec<crate::app::writer::Writing>,
}

impl Viewer {
    /// Takes it out.
    pub(super) fn shipping_part(&mut self, route: &Connection, goes: &Goes) -> Part {
        let of = |card: &PullRequest| card.connection.same(route) && goes.workspace(&card.id);
        let keys = self.writing_message();
        Part {
            works: self.shipping.part(route, goes, keys),
            form: self.pull_request.take_if(|card| of(card)),
            forms: self.pull_requests.extract_if(.., |card| of(card)).collect(),
            writing: self.commit_writing.extract_if(.., |writing| writing.connection.same(route) && goes.workspace(&writing.id)).collect(),
        }
    }

    /// Puts it in. A form that was open is again where this window shows
    /// what it is of, and else waits as one closed does.
    pub(super) fn join_shipping(&mut self, view: View, part: Part, here: bool) {
        let Part { works, form, forms, writing } = part;
        self.shipping.join(works, here);
        self.pull_requests.extend(forms);
        self.commit_writing.extend(writing);
        if let Some(form) = form {
            let own = self.pull_request.replace(form);
            if !here || own.is_some() {
                self.close_request(view);
                self.pull_request = own;
            }
        }
    }

    /// Where the panel shows Changes, if it does.
    pub(super) fn changes_area(&self) -> Option<Rect> {
        self.bar.as_ref().filter(|bar| bar.panel == sidebar::Panel::Changes).and_then(Bar::panel_area)
    }

    /// The workspace the panel is about. While a computer has not said
    /// whether it keeps any, nothing is asked.
    fn shipped(&self, view: View) -> Option<Front> {
        let bar = self.bar.as_ref()?;
        if !bar.projects.ready && bar.projects.error.is_none() {
            return None;
        }
        let (terminal, ws) = (bar.terminal_in_front(), bar.workspace_in_front()?);
        Some(Front {
            connection: self.connection.clone(),
            row: ws.id.clone(),
            id: ws.id.clone(),
            repositories: ws.repositories.clone(),
            bare: bar.projects.several && !ws.has_git() && !ws.temp && !Projects::stands_in(&ws.id),
            shown: self.changes.as_ref().filter(|changes| self.review_in_front(changes, Some(&ws.id))).map(|changes| changes.home.of.clone()),
            terminal,
            folder: terminal.and_then(|id| bar.works_in(id)).unwrap_or_default().to_owned(),
            // A temp project leaves by itself, with its last tab.
            leaves: !ws.main() && !ws.temp,
            pulse: bar.pulse(ws, self.panes.iter().filter_map(|pane| Some((pane.id, pane.row()?)))),
            panel: self.changes_area().is_some() && self.on_screen(view),
            active: self.in_front(view),
            keeps_up: self.keeps_up(view),
            prefix: self.settings.git.prefix.clone(),
            on_default: self.settings.git.on_default,
            // A temp project in a folder inside a repository: Changes reads
            // and acts on the repository whole, and says whose it is: the
            // saved project's name, else its folder's.
            whole: (ws.temp && ws.git && ws.folder != ws.root).then(|| {
                let saved = bar.projects.main(&ws.root).filter(|main| !main.temp).map(|main| bar.called(&main.root, &main.project));
                saved.unwrap_or_else(|| ws.root.rsplit('/').find(|part| !part.is_empty()).unwrap_or("/").to_owned())
            }),
            plain: matches!(bar.abbreviate(&ws.folder).as_str(), "~" | "/"),
        })
    }

    /// Changes is read again where a chat's turn, or a command the person
    /// ran through it, ended: what it changed shows without a pulse.
    pub(super) fn chats_ended(&mut self, view: View) {
        let mut any = false;
        for (route, terminal) in self.talks.take_ended() {
            let workspace = self.bar.as_ref().and_then(|bar| bar.workspace_of(terminal)).map(|ws| ws.id.clone());
            if let Some(workspace) = workspace.filter(|_| route.same(&self.connection)) {
                self.shipping.files_changed(&route, &workspace);
                any = true;
            }
        }
        if any {
            self.tend_shipping(view);
        }
    }

    pub(super) fn tend_shipping(&mut self, view: View) {
        let front = self.shipped(view);
        let row = front.as_ref().map(|front| front.row.clone());
        // Nothing is fetched under a question of the panel.
        let asking = self.confirmation.as_ref().is_some_and(|asked| matches!(asked.matter, confirm::Matter::Ship(_)));
        self.shipping.asking(asking);
        if self.shipping.tend(view, front, Instant::now()) {
            view.request_frame();
        }
        if self.shipping.list_behind()
            && let Some(bar) = &mut self.bar
        {
            bar.projects.refresh();
        }
        self.shipping_came(view);
        // A question whose preview came is asked now, unless another is.
        if self.confirmation.is_none()
            && let Some(asking) = self.shipping.question()
        {
            self.ask_step(view, asking);
            view.request_frame();
        }
        // The diff goes along with what the panel reads, and so do the
        // letters in the tree.
        if let Some(changes) = self.changes.as_mut().filter(|changes| Some(&changes.home.workspace) == row.as_ref()) {
            changes.follow(view, &self.shipping.told(&changes.home.of));
            changes.set_staging(view, self.shipping.staging(&changes.home.of));
            if changes.uncommitted() {
                changes.set_beside(self.shipping.beside());
            }
        }
        if let Some(bar) = self.bar.as_ref().filter(|bar| bar.panel == sidebar::Panel::Files && bar.panel().is_some()) {
            let folder = bar.tree_in_front().map(|at| at.folder).unwrap_or_default();
            self.explorer.follow(view, &self.connection, &folder, self.shipping.looks());
        }
        let pill = self.shipping.pill();
        if let Some(bar) = &mut self.bar
            && std::mem::replace(&mut bar.pill, pill) != pill
        {
            self.place();
            view.request_frame();
        }
        let held = self.shipping.held();
        if let Some(bar) = &mut self.bar
            && bar.held != held
        {
            bar.held = held;
            view.request_frame();
        }
    }

    /// What of the changes the card shows, and of which repository, by its
    /// id.
    fn shown_change(&self) -> Option<(String, Shown)> {
        let changes = match self.behind() {
            Some(key) => self.editors.review(key),
            None => self.changes.as_ref(),
        }?;
        Some((changes.home.of.clone(), changes.shown()?))
    }

    /// The file the editor in front shows, by its name in its repository of
    /// the workspace in front, after the id of that.
    fn file_in_front(&self) -> Option<(String, String)> {
        let ws = self.bar.as_ref()?.workspace_in_front()?;
        let file = self.files.as_deref().filter(|file| file.connection.same(&self.connection))?;
        let of = ws.repositories.iter().map(|one| (&one.id, &one.folder)).chain([(&ws.id, &ws.folder)]).find(|(_, folder)| file.is_within(Some(&crate::app::files::Within((*folder).clone()))))?.0;
        Some((of.clone(), file.path()?.to_owned()))
    }

    /// The folder that the changed files of a repository of the workspace in
    /// front are named from, by its id: with one repository the workspace's.
    pub(super) fn folder_of(&self, of: &str) -> Option<String> {
        let ws = self.bar.as_ref()?.workspace_in_front()?;
        Some(ws.repository(of).map_or(ws.changes_from(), |one| &one.folder).to_owned())
    }

    /// The repository of the workspace in front that has a folder in it, by
    /// its id, the innermost where one is in another; with one repository
    /// the workspace's.
    pub(super) fn repository_at(&self, folder: &str) -> String {
        let Some(ws) = self.bar.as_ref().and_then(Bar::workspace_in_front) else { return String::new() };
        let within = |one: &&crate::app::projects::Repository| Path::new(folder).starts_with(&one.folder);
        ws.repositories.iter().filter(within).max_by_key(|one| one.folder.len()).map_or(&ws.id, |one| &one.id).clone()
    }

    pub(super) fn seeing(&self, area: Rect) -> Seeing {
        let (front, file) = (self.shown_change(), self.file_in_front());
        Seeing {
            area,
            of: front.as_ref().map(|(of, _)| of).or(file.as_ref().map(|(of, _)| of)).cloned().unwrap_or_default(),
            scale: self.glyphs.scale,
            step: self.bar.as_ref().map_or(0, Bar::step),
            now: SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs()),
            front: front.map(|(_, shown)| shown),
            file: file.map(|(_, path)| path),
            older: self.fleet.older(self.connection.name()).map(|version| (self.connection.name().to_owned(), version)),
            writer: self.commit_writer(),
            agent: self.agent_here(),
        }
    }

    /// Draws it, and tells where the caret is while a message is written.
    pub(super) fn draw_shipping(&self, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        self.shipping.draw(&self.seeing(self.changes_area()?), &self.theme, marks)
    }

    pub(super) fn describe_shipping(&self) -> String {
        self.changes_area().map(|area| self.shipping.describe(&self.seeing(area), &self.theme)).unwrap_or_default()
    }

    /// Whether an arc turns in the panel.
    pub(super) fn shipping_turns(&self) -> bool {
        self.changes_area().is_some() && self.shipping.turns() || self.pull_request.as_ref().is_some_and(PullRequest::turns)
    }

    /// Whether keys go to the message of a commit.
    pub(super) fn writing_message(&self) -> bool {
        self.changes_area().is_some() && self.shipping.typing()
    }

    /// Whether the panel has the keys, in whichever of its tabs shows: the
    /// message of a commit, or the files and their search. What the middle
    /// shows draws no caret then.
    pub(super) fn panel_has_keys(&self) -> bool {
        let files = self.bar.as_ref().is_some_and(|bar| bar.panel == sidebar::Panel::Files && bar.panel_area().is_some());
        self.writing_message() || files && (self.explorer.focused || self.explorer.searching())
    }

    /// Whether the Pane in front has them, its Terminal or its chat: no
    /// panel, no card or page in front, no document but one beside it that
    /// left them there, no search over it.
    pub(super) fn pane_has_keys(&self) -> bool {
        let covered = self.starting.writing() || self.tool_in_front() || self.middle_open();
        let document = self.has_dialog() && !self.for_terminal(&Event::Key(native::Key::default()));
        !self.panel_has_keys()
            && !covered
            && !document
            && self.panes.get(self.focused).and_then(Pane::says).is_none_or(|says| says.text.is_none())
    }

    pub(super) fn shipping_input(&mut self, view: View, event: &Event) -> bool {
        if self.card_in_front() || self.pressed.is_some() || self.held.is_some() {
            return false;
        }
        // A command passes the message by, whether it comes from a menu or
        // by its keys, and what it opens has the keys then.
        let command = match event {
            Event::Command(number) => Command::numbered(*number),
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => shortcut_of(key),
            _ => None,
        };
        if command.is_some_and(|command| command.reach() != Reach::Document) {
            if matches!(command.map(Command::reach), Some(Reach::Front | Reach::Terminal)) {
                self.shipping.let_go();
            }
            return false;
        }
        let Some(area) = self.changes_area() else { return false };
        if let Event::Mouse(mouse) = event
            && self.bar.as_ref().is_some_and(|bar| bar.panel_grip(mouse.x, mouse.y))
        {
            return false;
        }
        let look = self.seeing(area);
        let Some(pressed) = self.shipping.input(view, event, &look, &self.theme) else { return false };
        if matches!(event, Event::Mouse(mouse) if mouse.kind == MouseKind::Moved) {
            self.forget_pointer(view);
        }
        self.copy_told(view, event);
        self.shipped_press(view, pressed);
        true
    }

    fn shipped_press(&mut self, view: View, pressed: Pressed) {
        match pressed {
            Pressed::Stay => {}
            Pressed::Show { of, what, name } => self.open_change(view, &of, what, &name),
            Pressed::File(of, path) => self.open_changed_file(view, &of, path),
            Pressed::Page(number, url) => self.open_pull_page(view, number, url),
            Pressed::Write => self.write_commit(view),
            Pressed::Open => {
                if let Some(of) = self.shipping.chosen().map(str::to_owned) {
                    self.open_pull_request(view, &of);
                }
            }
            Pressed::Settings => self.open_repositories(view),
            Pressed::Delete => {
                if let Some(id) = self.bar.as_ref().and_then(Bar::workspace_in_front).map(|ws| ws.id.clone()) {
                    self.delete_workspace(view, &id);
                }
            }
            Pressed::Menu(steps, rect) => self.steps_menu(view, steps, rect),
            Pressed::About(of, path, gone) => self.change_menu(view, of, path, gone),
            Pressed::Resolve(of, path, under) => self.resolve_menu(view, of, path, under),
            Pressed::Update => self.update_computer(view),
            Pressed::Ask(mut asking) => {
                // Asking the agent says which agent.
                if asking.what == ShipAsked::Output
                    && let Some(writer) = self.commit_writer()
                {
                    asking.accept = format!("Ask {} to Fix It", writer.by);
                }
                self.ask_step(view, asking)
            }
            Pressed::Commit(commit, web, under) => self.commit_menu(view, commit, web, under),
            Pressed::Hand(of, text) => {
                // With no agent there, a new one is offered.
                let id = self.bar.as_ref().and_then(Bar::terminal_in_front).unwrap_or(0);
                let text = self.about(&of, text);
                self.ask_agent(view, id, handing::Words { text, notes: None, files: Vec::new() });
            }
        }
        view.request_frame();
    }

    /// Asks before a step that throws away or rewrites, in a sentence that
    /// says what happens.
    fn ask_step(&mut self, view: View, asking: Asking) {
        let asking = self.shipping.asks(asking);
        let lines = asking.lines.iter().map(|(lost, line)| (if *lost { Tone::Lost } else { Tone::Plain }, line.clone())).collect();
        let words = Asked { card: "ship question", cancel: "cancel", accept: "confirm" };
        let mut question = Question::new(words, asking.title.clone(), lines, &asking.accept);
        question.check = asking.check.clone().map(|check| (check, false));
        question.block = asking.block.clone();
        self.set_aside();
        self.ask(view, confirm::Matter::Ship(asking), question);
    }

    /// The person said yes to a step of the panel.
    pub(super) fn step_answered(&mut self, view: View, asking: Asking, checked: bool) {
        // The yes to what a hook printed is the agent asked to fix it.
        if asking.what == ShipAsked::Output {
            if let Some(words) = self.shipping.output_words(&asking.id) {
                self.shipped_press(view, Pressed::Hand(asking.id, words));
            }
            return;
        }
        let pressed = self.shipping.answered(view, asking, checked);
        self.shipped_press(view, pressed);
    }

    /// What came of the panel's steps that the window takes on: the stash's
    /// entries, the branches a commit can be picked onto, the form of a
    /// pull request after a commit and its push, a commit that waited for
    /// its message.
    fn shipping_came(&mut self, view: View) {
        self.shipping.go_on_writing(view);
        self.write_for_all(view);
        let of = self.shipping.chosen().unwrap_or_default().to_owned();
        let under = self.changes_area().and_then(|area| self.shipping.under_button(&self.seeing(area), &self.theme));
        if let Some(list) = self.shipping.take_stashes()
            && let Some(under) = under
        {
            self.stash_menu(view, &of, list, under);
        }
        // The branches of a commit's Cherry-Pick onto… are read first: their
        // menu follows at the commit.
        if let Some((hash, subject, branches)) = self.shipping.take_onto()
            && let Some(under) = self.changes_area().and_then(|area| self.shipping.commit_button(&self.seeing(area), &self.theme, &hash)).or(under)
        {
            let mut menu = menu::Menu::new();
            menu.caption("Cherry-Pick onto");
            if branches.is_empty() {
                menu.heading("No other branch here");
            }
            for branch in branches {
                menu.add(crate::app::text_field::visible(&branch), menu::Offer::Ship(of.clone(), Pick::Onto { hash: hash.clone(), subject: subject.clone(), branch }));
            }
            menu.end();
            self.offer_at(view, menu, Some(under));
        }
        if let Some(of) = self.shipping.take_opening(self.pull_request.is_some()) {
            self.open_pull_request(view, &of);
        }
    }

    /// A commit's "…": its changes, or the agent of the workspace asked to
    /// explain it; its hash or message copied; reverted, picked onto
    /// another branch or checked out; and its page on GitHub.
    fn commit_menu(&mut self, view: View, commit: crate::app::shipping::Commit, web: Option<String>, under: Option<Rect>) {
        let mut menu = menu::Menu::new();
        let of = self.shipping.chosen().unwrap_or_default().to_owned();
        let ship = |pick: Pick| menu::Offer::Ship(of.clone(), pick);
        let short: String = commit.hash.chars().take(7).collect();
        menu.add("Show Changes", ship(Pick::Show { key: commit.key, subject: commit.subject.clone() }));
        if let Some(writer) = self.commit_writer() {
            menu.add(format!("Ask {} to Explain It", writer.by), ship(Pick::Explain { hash: commit.hash.clone(), subject: commit.subject.clone() }));
        }
        menu.rule();
        menu.add("Copy Hash", menu::Offer::Copy(commit.hash.clone()));
        menu.key(&short);
        menu.add("Copy Message", menu::Offer::Copy(commit.subject.clone()));
        menu.rule();
        menu.add("Revert…", ship(Pick::Revert { hash: commit.hash.clone(), subject: commit.subject.clone() }));
        menu.add("Cherry-Pick onto…", ship(Pick::ChooseOnto { hash: commit.hash.clone(), subject: commit.subject.clone() }));
        menu.add("Check Out This Commit…", ship(Pick::CheckOut { hash: commit.hash.clone(), subject: commit.subject.clone() }));
        if let Some(web) = web {
            menu.rule();
            menu.add("Open on GitHub", menu::Offer::Web(format!("{web}/commit/{}", commit.hash)));
        }
        // Its "…" ends the commit's row.
        menu.end();
        self.offer_at(view, menu, under);
    }

    /// Git's stash of the repository with this id: each entry with Apply,
    /// and Drop….
    fn stash_menu(&mut self, view: View, of: &str, list: Vec<crate::app::shipping::Stash>, under: Rect) {
        let mut menu = menu::Menu::new();
        let title = self.shipping.name_of(of).map_or_else(|| "Stashes".to_owned(), |name| format!("Stashes in {name}"));
        menu.caption(&title);
        if list.is_empty() {
            menu.heading("The stash is empty");
        }
        for stash in list {
            let name = crate::app::text_field::visible(stash.message.trim_start_matches("On ").split_once(": ").map_or(stash.message.as_str(), |(_, rest)| rest));
            let mut sub = menu::Menu::new();
            sub.add("Apply", menu::Offer::Ship(of.to_owned(), Pick::Apply { hash: stash.hash.clone(), message: stash.message.clone() }));
            sub.rule();
            sub.add("Drop…", menu::Offer::Ship(of.to_owned(), Pick::Drop { hash: stash.hash.clone(), message: name.clone() }));
            sub.danger();
            menu.sub(name, sub);
        }
        menu.end();
        self.offer_at(view, menu, Some(under));
    }

    /// Stage, or Unstage, of a changed file's right-click menu.
    pub(super) fn staging_items(&self, menu: &mut menu::Menu, of: &str, path: &str) {
        if let Some((paths, staged)) = self.shipping.staging_of(of, path) {
            let (title, pick) = if staged { ("Unstage", Pick::Unstage(paths)) } else { ("Stage", Pick::Stage(paths)) };
            menu.add(title, menu::Offer::Ship(of.to_owned(), pick));
        }
    }

    /// A choice of one of the panel's menus, for the repository of this id.
    pub(super) fn ship_pick(&mut self, view: View, of: &str, pick: Pick) {
        let pressed = self.shipping.pick(view, of, pick);
        self.shipped_press(view, pressed);
    }

    /// Asks before the changes of these files of a repository are discarded.
    pub(super) fn discard_changes(&mut self, view: View, of: &str, files: Vec<String>) {
        let pressed = self.shipping.discard(view, of, files);
        self.shipped_press(view, pressed);
    }

    pub(super) fn settle_conflict(&mut self, view: View, of: &str, path: String, how: &'static str) {
        let pressed = self.shipping.settle(view, of, path, how);
        self.shipped_press(view, pressed);
    }

    /// The list of what a diff can be of, under the chip that names it: in
    /// groups, with a field on top that finds a commit, a turn or a branch.
    pub(super) fn sources_menu(&mut self, view: View, under: Rect) {
        let of = self.changes.as_ref().map(|changes| changes.home.of.clone()).unwrap_or_default();
        let shown = self.shown_change().map(|(_, shown)| shown);
        let mut items = self.diff_sources(&of, &shown);
        // A turn of a chat (takeback's), where that is what is shown and
        // the chat in front did not list it.
        let turn = self.changes.as_ref().and_then(|changes| changes.turn());
        if let Some((shown, name)) = turn
            && !items.iter().any(|item| item.shown.as_ref() == Some(&shown))
        {
            let at = items.iter().position(|item| item.group > SourceGroup::Turns).unwrap_or(items.len());
            items.insert(at, SourceItem { title: name.clone(), end: String::new(), shown: Some(shown), name, group: SourceGroup::Turns, held: true, beside: None });
        }
        if let Some(changes) = &mut self.changes {
            changes.open_sources(items, under);
        }
        view.request_frame();
    }

    /// The repositories of the workspace in front, for the source menu: each
    /// with how many files changed there, in what the page shows, or else
    /// among what is not committed. Nothing where there is one alone.
    fn diff_repositories(&self, of: &str) -> Vec<SourceItem> {
        let shown = self.changes.as_ref().map(|changes| changes.beside()).unwrap_or_default();
        let all = if shown.len() > 1 { shown.to_vec() } else { self.shipping.beside() };
        let end = |files: usize| match files {
            0 => "No changes".to_owned(),
            1 => "1 file".to_owned(),
            files => format!("{files} files"),
        };
        let row = |one: &Beside| SourceItem {
            title: one.name.clone(),
            end: one.files.map(end).unwrap_or_default(),
            shown: one.shown.clone(),
            name: one.called.clone(),
            group: SourceGroup::Repositories,
            held: one.of == of,
            beside: Some((one.clone(), all.clone())),
        };
        all.iter().map(row).collect()
    }

    /// The same as the diff page shows, in another repository of the
    /// workspace.
    pub(super) fn open_in_another(&mut self, view: View, one: &Beside, all: Vec<Beside>) {
        self.open_change(view, &one.of, one.shown.clone(), &one.called);
        if let Some(changes) = self.changes.as_mut().filter(|changes| changes.home.of == one.of) {
            changes.set_beside(all);
        }
    }

    /// The rows of the source menu for the repository of this id: which one
    /// of several, Uncommitted, This Branch, the commits, the turns of the
    /// chat in front, and Compare with….
    fn diff_sources(&self, of: &str, shown: &Option<Shown>) -> Vec<SourceItem> {
        let mut items = self.diff_repositories(of);
        let sources = self.shipping.sources(of);
        let commits = sources.iter().filter(|source| matches!(source.shown, Some(Shown::Commit(_)))).count();
        for source in sources {
            let held = match (shown, &source.shown) {
                (Some(Shown::File(_) | Shown::Side(..)), None) => true,
                (Some(shown), Some(source)) => shown == source,
                _ => false,
            };
            // "Uncommitted   2 files": the name, and what is at its end.
            let (title, end) = match source.title.split_once("   ") {
                Some((title, end)) => (title.to_owned(), end.to_owned()),
                None => (source.title.clone(), String::new()),
            };
            let group = if source.heading.is_some() { SourceGroup::Commits } else { SourceGroup::Top };
            items.push(SourceItem { title, end, shown: source.shown, name: source.name, group, held, beside: None });
        }
        if commits > 5 {
            let at = items.iter().rposition(|item| item.group == SourceGroup::Commits).map_or(items.len(), |at| at + 1);
            items.insert(at, SourceItem { title: format!("Show All {commits} Commits ›"), end: String::new(), shown: None, name: String::new(), group: SourceGroup::More, held: false, beside: None });
        }
        for (name, files, all) in self.chat_turns() {
            let held = shown.is_some() && all.iter().any(|one| one.shown == *shown);
            // At the first repository it changed.
            let Some(one) = all.first().cloned() else { continue };
            items.push(SourceItem { title: name.clone(), end: files, shown: one.shown.clone(), name, group: SourceGroup::Turns, held, beside: Some((one, all)) });
        }
        let compared = matches!(shown, Some(Shown::Compare(_)));
        items.push(SourceItem { title: "Compare with…".into(), end: "branch or commit".into(), shown: None, name: String::new(), group: SourceGroup::Compare, held: compared, beside: None });
        items
    }

    /// What a turn of the chat of `terminal` changed in each repository of
    /// the workspace in front, as the diff page has it, which calls it
    /// `name`. A turn that names none is of the one its chat is in.
    pub(super) fn turn_in(&self, terminal: u32, parts: &[Turn], name: &str) -> Vec<Beside> {
        let Some(bar) = &self.bar else { return Vec::new() };
        let Some(ws) = bar.workspace_in_front() else { return Vec::new() };
        let one = |part: &Turn| {
            let (from, to) = part.trees.as_ref()?;
            let shown = Some(Shown::Turn(crate::review::Trees::of(from, to)?));
            let of = match (part.id.as_str(), part.folder.as_str()) {
                ("", "") => self.repository_at(bar.works_in(terminal).unwrap_or(&ws.folder)),
                (id, folder) => ws.repositories.iter().find(|one| one.id == id || one.folder == folder)?.id.clone(),
            };
            let of_several = ws.repository(&of).filter(|_| ws.several());
            let (own, short) = of_several.map(|one| (one.name.clone(), one.short.clone())).unwrap_or_default();
            Some(Beside { of, name: own, short, files: part.files.map(|files| files as usize), shown, called: name.to_owned() })
        };
        parts.iter().filter_map(one).collect()
    }

    /// The turns of the chat in front that a diff can be of: what each is
    /// called, how many files it changed, and in which repositories.
    fn chat_turns(&self) -> Vec<(String, String, Vec<Beside>)> {
        // Behind the page new work is written on there is none in front.
        let Some(id) = self.bar.as_ref().and_then(Bar::focus).filter(|_| !self.starting.writing()) else { return Vec::new() };
        self.talks
            .turns_of(&self.connection, id)
            .into_iter()
            .map(|(n, words, files, parts)| {
                let name = if words.is_empty() { format!("Turn {n}") } else { format!("Turn {n} · {words}") };
                let files = match files {
                    Some(0) => "none".to_owned(),
                    Some(1) => "1 file".to_owned(),
                    Some(files) => format!("{files} files"),
                    None => String::new(),
                };
                let all = self.turn_in(id, &parts, &name);
                (name, files, all)
            })
            .collect()
    }

    /// Asks the panel to stage a file, or one change of it.
    pub(super) fn stage_change(&mut self, view: View, staging: Staging) {
        let pressed = self.shipping.stage(view, staging);
        self.shipped_press(view, pressed);
    }

    /// Whether the list of branches to switch to took an event.
    pub(super) fn switch_input(&mut self, view: View, event: &Event) -> bool {
        if !self.shipping.switching() {
            return false;
        }
        // Only what a person does goes to the list: a frame it took as its
        // own would ask for the next one, and so on without end.
        match event {
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            Event::Command(number) => {
                match Command::numbered(*number) {
                    Some(Command::SelectAll) => self.shipping.switch_select_all(),
                    Some(Command::CloseTerminal) => self.shipping.close_switcher(),
                    // A history is never emptied out of sight.
                    Some(Command::ClearScrollback) => {}
                    Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                    Some(_) => {
                        self.shipping.close_switcher();
                        return false;
                    }
                }
                view.request_frame();
                return true;
            }
            _ => return false,
        }
        let Some(pressed) = self.shipping.switch_input(view, event, self.size, self.glyphs.scale) else { return false };
        self.shipped_press(view, pressed);
        true
    }

    pub(super) fn draw_switcher(&self, view: View, marks: &mut Vec<Mark<'_>>) {
        if let Some(at) = self.shipping.draw_switcher(self.size, self.glyphs.scale, &self.theme, marks) {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_switcher(&self) -> String {
        self.shipping.describe_switcher(self.size, self.glyphs.scale)
    }

    /// A step chosen from the menu under the button, for the repository of
    /// this id.
    pub(super) fn take_step(&mut self, view: View, of: &str, step: Option<Step>) {
        match step {
            Some(step) => {
                let pressed = self.shipping.take_of(view, of, step);
                self.shipped_press(view, pressed);
            }
            None => {
                self.shipping.refresh();
                self.tend_shipping(view);
            }
        }
    }

    /// Which repositories the project in front has, in Settings.
    fn open_repositories(&mut self, view: View) {
        if let Some(root) = self.bar.as_ref().and_then(Bar::workspace_in_front).map(|ws| ws.root.clone()) {
            self.open_project_tab(view, root, self.connection.name().to_owned(), "repositories");
        }
    }

    /// A step for several repositories, one after the other. Who writes for
    /// them is asked here: it goes on also in front of another computer.
    pub(super) fn take_step_for_all(&mut self, view: View, all: All) {
        let writer = self.shipping.chosen().and_then(|of| self.writer_of(&self.connection, of));
        self.shipping.begin_all(view, all, writer);
        self.tend_shipping(view);
    }

    /// Where the panel lay over the card, the card is in sight again.
    pub(super) fn unveil(&mut self) {
        if self.bar.as_mut().is_some_and(|bar| bar.peek_panel(false)) {
            self.place();
        }
    }

    /// The diff of a repository of the workspace in front, by its id, at
    /// what was pressed; none is all that is not committed.
    pub(super) fn open_change(&mut self, view: View, of: &str, what: Option<Shown>, name: &str) {
        // Where Git has no diff of a file, the file itself opens, if there
        // is one.
        if let Some(Shown::File(path)) = &what
            && let Some((opens, false)) = self.shipping.row_of(of, path)
        {
            if opens == Opens::File {
                self.open_changed_file(view, of, path.clone());
            }
            return;
        }
        self.unveil();
        self.open_review(view, Some(of), what, name);
    }

    /// A file the agent of Terminal `id` changed, by the name its chat gives
    /// it where it says how many lines: what changed in it, as its row in
    /// Changes opens it, and once that is committed the file.
    pub(super) fn open_changed_by(&mut self, view: View, id: u32, path: &str) {
        // One change to several files names them all: the first of them that
        // still has any.
        let mut names = std::iter::once(path).chain(path.split(", "));
        if let Some((of, changed)) = names.find_map(|name| self.changed_there(id, name)) {
            return self.open_change(view, &of, Some(Shown::File(changed)), "");
        }
        let first = path.split(", ").next().unwrap_or(path).to_owned();
        let route = self.connection.clone();
        self.talks.press_hit(view, &route, id, &crate::app::talk::Hit::File(first, 1));
        self.chat_wants(view);
    }

    /// The name in Changes of a file of the workspace in front with changes
    /// that are not committed, as the chat of Terminal `id` names it: from
    /// its own folder, from the home folder or whole. Before it the id of its
    /// repository.
    fn changed_there(&self, id: u32, name: &str) -> Option<(String, String)> {
        let bar = self.bar.as_ref()?;
        let ws = bar.workspace_in_front().filter(|ws| bar.workspace_id(id) == Some(ws.id.as_str()))?;
        let whole = if name.starts_with('~') { name.into() } else { plain(&Path::new(bar.works_in(id)?).join(name)) };
        let whole = bar.abbreviate(whole.to_str()?);
        let mut folders: Vec<(&str, &str)> = ws.repositories.iter().map(|one| (one.id.as_str(), one.folder.as_str())).collect();
        if folders.is_empty() {
            folders.push((&ws.id, ws.changes_from()));
        }
        // The innermost, where one repository is in another.
        folders.sort_by_key(|(_, folder)| std::cmp::Reverse(folder.len()));
        let (of, inside) = folders.into_iter().find_map(|(of, folder)| Some((of, Path::new(&whole).strip_prefix(bar.abbreviate(folder)).ok()?)))?;
        Some((of.to_owned(), self.shipping.changed(of, inside.to_str()?)?))
    }

    /// The file itself of a repository, as it is on disk; one in conflict at
    /// the first of Git's markers.
    pub(super) fn open_changed_file(&mut self, view: View, of: &str, path: String) {
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.workspace_in_front().is_some()) else { return };
        let id = bar.terminal_in_front().unwrap_or(0);
        let torn = matches!(self.shipping.row_of(of, &path), Some((Opens::File, _)));
        self.open_file_of(view, of, id, path, if torn { FIRST } else { 1 });
    }

    pub(super) fn copy_changed_path(&mut self, view: View, of: &str, path: &str) {
        let Some(folder) = self.folder_of(of) else { return };
        if let Some(path) = Path::new(&folder).join(path).to_str() {
            self.copy_and_say(view, path);
        }
    }

    /// Opens the panel at Changes, or closes it there.
    pub(super) fn toggle_changes(&mut self, view: View) {
        let Some(bar) = &mut self.bar else { return };
        let shown = bar.panel().is_some() && bar.panel == sidebar::Panel::Changes;
        bar.panel = sidebar::Panel::Changes;
        if shown || bar.panel().is_none() {
            self.toggle_panel(view);
        }
        view.request_frame();
    }

    /// The card that opens a pull request of the repository of this id.
    fn open_pull_request(&mut self, view: View, of: &str) {
        let Some(ws) = self.bar.as_ref().and_then(Bar::workspace_in_front) else { return };
        let root = ws.repository(of).map_or_else(|| ws.root.clone(), |one| one.source.clone());
        let Some((connection, id, way, kept)) = self.shipping.request(of) else { return };
        self.unveil();
        self.set_aside();
        // One closed on its way comes back as it is.
        let away = self.pull_requests.iter().position(|card| card.id == id);
        self.pull_request = Some(match away {
            Some(at) => self.pull_requests.swap_remove(at),
            None => PullRequest::open(view, connection, id, way, kept),
        });
        // Its open pull requests, to stack this one on.
        if let Some(card) = &mut self.pull_request {
            card.stacks = self.pulls.stacks_of(&root);
        }
        self.place();
        view.request_frame();
    }

    /// The card goes. One that is on its way is followed to its end.
    fn close_request(&mut self, view: View) {
        if let Some(card) = self.pull_request.take() {
            self.shipping.requested(&card.connection, &card.id, None, card.kept());
            if card.opening() {
                self.pull_requests.push(card);
            }
        }
        view.request_frame();
    }

    /// What was written for a commit or for a pull request, also on a card
    /// that is open, waits for the next window.
    pub(super) fn keep_shipping_words(&mut self) {
        for card in self.pull_request.iter().chain(&self.pull_requests) {
            self.shipping.requested(&card.connection, &card.id, None, card.kept());
        }
        self.shipping.keep_words();
    }

    /// Takes what the computers said of pull requests.
    pub(super) fn tend_requests(&mut self, view: View) {
        if let Some(card) = &mut self.pull_request
            && let Some(outcome) = card.wake(view)
            && outcome.is_ok()
            && let Some(card) = self.pull_request.take()
        {
            self.shipping.requested(&card.connection, &card.id, Some(outcome), None);
            self.pull_marks.again();
            self.return_to_document(view);
        }
        let mut requests = std::mem::take(&mut self.pull_requests);
        requests.retain_mut(|card| {
            let outcome = card.wake(view);
            let done = outcome.is_some();
            if done {
                self.pull_marks.again();
                self.shipping.requested(&card.connection, &card.id, outcome, card.kept());
            }
            !done
        });
        self.pull_requests.append(&mut requests);
    }

    /// The card gets every event that is for what is in front.
    pub(super) fn request_input(&mut self, view: View, event: &Event) -> bool {
        let Some(card) = &mut self.pull_request else { return false };
        if card.connection.retired() {
            self.close_request(view);
            return false;
        }
        match event {
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            Event::Command(number) => {
                match Command::numbered(*number) {
                    Some(Command::SelectAll) => card.select_all(),
                    Some(Command::CloseTerminal) => self.close_request(view),
                    // A history is never emptied out of sight.
                    Some(Command::ClearScrollback) => {}
                    Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                    Some(_) => {
                        self.close_request(view);
                        return false;
                    }
                }
                view.request_frame();
                return true;
            }
            _ => return false,
        }
        let of = card.id.clone();
        let outcome = card.input(view, event, self.size, self.glyphs.scale);
        self.copy_told(view, event);
        match outcome {
            Closed::Close => self.close_request(view),
            Closed::Menu(under, items) => {
                let mut menu = super::menu::Menu::new();
                for item in items {
                    match item {
                        Some((title, _, word)) if word == "none" => menu.heading(title),
                        Some((title, ticked, word)) => menu.choose(title, ticked, super::menu::Offer::Pull(format!("form:{word}"))),
                        None => menu.rule(),
                    }
                }
                self.offer_at(view, menu, Some(under));
            }
            // A file of what the pull request takes in: the branch's diff
            // at it, the form kept as it was written.
            Closed::File(path) => {
                self.close_request(view);
                let branch = self.shipping.sources(&of).into_iter().find(|source| matches!(source.shown, Some(Shown::Branch(_))));
                match branch {
                    Some(source) => {
                        self.open_change(view, &of, source.shown, &source.name);
                        if let Some(changes) = &mut self.changes {
                            changes.go_to(view, &path, None);
                        }
                    }
                    None => self.open_change(view, &of, Some(Shown::File(path)), ""),
                }
            }
            Closed::Stay => {}
        }
        true
    }

    /// What a menu of the form that opens a pull request picked.
    pub(super) fn request_pick(&mut self, view: View, word: &str) {
        if let Some(card) = &mut self.pull_request {
            card.pick(word);
            view.request_frame();
        }
    }

    pub(super) fn draw_request(&self, view: View, marks: &mut Vec<Mark<'_>>) {
        let (Some(card), Some(bar)) = (&self.pull_request, &self.bar) else { return };
        if let Some(at) = card.draw(bar.step(), self.size, self.glyphs.scale, &self.theme, marks) {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_request(&self) -> String {
        self.pull_request.as_ref().map(|card| card.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}
