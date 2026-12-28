//! Search in the window: what it can find here, and where a choice leads.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::conversations::Conversation;
use crate::app::projects::Repository;
use crate::app::finder::{Entry, Finder, Folder, Goal, Known, Listed, Outcome, Scope, Starts, called};
use crate::app::said::Place;
use crate::app::settings_screen::Now;
use crate::app::text_field::TextField;
use crate::app::windows::Word;
use std::hash::{Hash, Hasher};

/// Whether Search answers `command` itself while it shows. Any other takes
/// the window.
pub(super) fn answers(command: Command) -> bool {
    use Command::*;
    matches!(
        command,
        SelectAll | GoToTerminal | Commands | DevelopmentServers | ResumeConversation | NextTerminal | PreviousTerminal | CloseTerminal | ClearScrollback | Bigger | Smaller | ActualSize
    )
}

/// What Search has of other computers in a window of its own, which knows its
/// own computer alone: as the main window told it once Search opened.
#[derive(Default)]
pub(super) struct Beyond {
    places: Vec<Entry>,
    /// Those that keep conversations, and where those belong.
    routes: Vec<Connection>,
    pub(super) known: Vec<Known>,
    offline: Vec<String>,
    edition: u64,
}

impl Viewer {
    /// Opens it on a tab, or shows that tab with what is typed kept; or
    /// puts it away if it shows that tab already.
    pub(super) fn search(&mut self, view: View, scope: Scope) {
        view.request_frame();
        if let Some(open) = &mut self.finding {
            if open.scope == scope {
                self.finding = None;
            } else {
                open.set_scope(view, scope);
                self.search_wants(view);
            }
            return;
        }
        let Some(listed) = self.search_lists() else { return };
        let mut finder = Finder::open(scope, listed);
        finder.edition = self.search_edition();
        finder.belong(self.belongs());
        self.finding = Some(finder);
        self.search_wants(view);
        self.look_beyond(view);
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// Has the main window tell what Search is to find of other computers
    /// in a window of its own.
    fn look_beyond(&self, view: View) {
        if self.main() {
            return;
        }
        let own = self.connection.name().to_owned();
        windows::tell_main(Word::Do(Box::new(move |main, _| {
            let beyond = main.beyond(&own);
            let _ = windows::tell(view, Word::Do(Box::new(|this, view| this.see_beyond(view, beyond))));
        })));
    }

    /// What Search finds here of the computers besides one.
    fn beyond(&self, own: &str) -> Beyond {
        let front = self.bar.as_ref().filter(|bar| bar.projects.conversations && !self.connection.stale()).map(|_| self.connection.clone());
        let routes = front.into_iter().chain(self.others_with_talks()).filter(|route| route.name() != own).collect();
        let known = self.belongs().known.into_iter().filter(|known| known.computer != own).collect();
        let (mut offline, _) = self.fleet.unlisted(&self.connection);
        offline.retain(|name| name != own);
        Beyond { places: Listed::places(self.searched().filter(|(name, _)| *name != own)), routes, known, offline, edition: self.search_edition() }
    }

    fn see_beyond(&mut self, view: View, beyond: Beyond) {
        if !self.main() {
            self.beyond = beyond;
            self.search_follows(view);
        }
    }

    /// The computers whose workspaces Search lists: those that answer, the
    /// one in front first.
    pub(super) fn searched(&self) -> impl Iterator<Item = (&str, &Bar)> {
        let front = self.connection.name();
        self.bar.iter().map(move |bar| (front, bar)).chain(self.fleet.ready_bars().filter(move |(name, _)| *name != front))
    }

    /// What Search lists of the window itself, as it is now.
    fn search_lists(&self) -> Option<Listed> {
        let bar = self.bar.as_ref()?;
        let can_chat = |agent: agents::Agent| bar.projects.chat_agents.iter().any(|a| a == agent.chat_name());
        let agents: Vec<Starts> = match &bar.projects.profiles {
            Some(profiles) => profiles.iter().map(|profile| Starts { title: profile.title.clone(), agent: profile.agent, chat: can_chat(profile.agent), profile: Some(profile.id.clone()) }).collect(),
            None => agents::OFFERED
                .into_iter()
                .filter(|agent| self.connection.available(*agent))
                .map(|agent| Starts { title: agent.title().to_owned(), agent, chat: can_chat(agent), profile: None })
                .collect(),
        };
        let listed = Listed::new(self.searched(), &self.beyond.places, !self.has_browser(), &self.windows_unfit()).with_computers(self.search_computers()).with_cut_off(self.search_cut_off()).with_updates(self.search_updates()).with_elsewhere(self.search_elsewhere()).with_agents(&agents).with_actions(self.action_runs());
        Some(listed.with_repositories_of(self.repositories_go_to()))
    }

    /// Which edition that is: another number as soon as [`Self::search_lists`]
    /// may list otherwise.
    fn search_edition(&self) -> u64 {
        let mut hash = std::hash::DefaultHasher::new();
        for (name, bar) in self.searched() {
            (name, bar.edition()).hash(&mut hash);
        }
        self.beyond.edition.hash(&mut hash);
        self.windows_unfit().iter().for_each(|command| (*command as isize).hash(&mut hash));
        (self.search_updates(), self.search_elsewhere(), self.search_computers(), self.search_cut_off()).hash(&mut hash);
        // Which agents another computer has it may tell on its own.
        if self.connection.remote() {
            agents::OFFERED.map(|agent| self.connection.available(agent)).hash(&mut hash);
        }
        hash.finish()
    }

    /// Has Search list what the window does, while both change: a computer
    /// told its projects, or answers now; a workspace or a tab came, went or
    /// goes by another name; a pull request was read; another workspace is
    /// in front. What is typed, the tab and the row gone to stay.
    pub(super) fn search_follows(&mut self, view: View) {
        let Some(had) = self.finding.as_ref().map(|finder| finder.edition) else { return };
        let edition = self.search_edition();
        if had == edition {
            return;
        }
        let Some(listed) = self.search_lists() else { return };
        let belongs = self.belongs();
        let here = self.lists_files_in_front();
        let Some(mut finder) = self.finding.take() else { return };
        finder.edition = edition;
        let now = |computer: &str, id: &str| {
            let (_, bar) = self.searched().find(|(name, _)| *name == computer)?;
            Some(bar.projects.find(id)?.id.clone())
        };
        if finder.list_again(listed, now) | finder.belong(belongs) {
            view.request_frame();
        }
        if !here {
            finder.forget_files();
        }
        self.finding = Some(finder);
        self.search_wants(view);
    }

    /// Whether the files Search finds are those of the workspace in front:
    /// not once another is, nor where none was known to ask of.
    fn lists_files_in_front(&self) -> bool {
        let Some(bar) = &self.bar else { return true };
        match (self.finding.as_ref().and_then(Finder::terminal), bar.focus()) {
            (Some(id), Some(front)) => id == front || bar.workspace_of(id).is_some_and(|ws| bar.workspace_of(front).is_some_and(|other| other.id == ws.id)),
            (asked, front) => asked == front,
        }
    }

    /// The computers asked for their conversations, and what was said in
    /// them once something is typed in All or in Conversations: the one in
    /// front, and the others that answer and keep any.
    fn keep_talks(&self) -> Vec<Connection> {
        std::iter::once(self.connection.clone()).chain(self.others_with_talks()).chain(self.beyond.routes.iter().cloned()).collect()
    }

    fn others_with_talks(&self) -> impl Iterator<Item = Connection> {
        let others = self.fleet.every_bar().filter(|(_, route, bar, ready)| *ready && bar.projects.conversations && !route.same(&self.connection));
        others.map(|(_, route, ..)| route.clone())
    }

    /// Asks for what the tab shown lists, and has it say so where that
    /// takes long.
    fn search_wants(&mut self, view: View) {
        self.ask_for_search(view);
        if self.finding.as_mut().is_some_and(|finder| finder.tend_waiting(view)) {
            view.request_frame();
        }
    }

    /// What the tab shown lists and was not asked for yet: the servers,
    /// the conversations, the files of the workspace in front. A computer
    /// that does not answer is asked once it does.
    fn ask_for_search(&mut self, view: View) {
        let away = self.connection.stale();
        let (mut offline, telling) = self.fleet.unlisted(&self.connection);
        offline.extend_from_slice(&self.beyond.offline);
        let telling = telling || self.bar.as_ref().is_some_and(|bar| bar.projects.untold());
        let routes = if away { vec![] } else { self.keep_talks() };
        let Some(finder) = &mut self.finding else { return };
        if finder.set_away(away) | finder.set_others(offline, telling) {
            view.request_frame();
        }
        if away {
            return;
        }
        if finder.add_saying(view, &routes) {
            view.request_frame();
        }
        if self.finding.as_ref().is_some_and(Finder::wants_servers) {
            let servers = self.read_every_server(view);
            self.finding = self.finding.take().map(|finder| finder.with_servers(servers));
        }
        self.ask_for_conversations(view);
        if !self.finding.as_ref().is_some_and(Finder::wants_files) {
            return;
        }
        let in_front = self.bar.as_ref().and_then(|bar| bar.focus().filter(|&id| bar.works_in(id).is_some()).map(|id| (id, self.folders_found(bar, id))));
        let Some(finder) = &mut self.finding else { return };
        let (id, folders) = in_front.unwrap_or_default();
        finder.add_files(view, &self.connection, id, folders, &self.recent_files);
    }

    /// The folders Search finds the files of Terminal `id` in, its own first.
    fn folders_found(&self, bar: &Bar, id: u32) -> Vec<Folder> {
        let folder = |(one, at): (Option<&Repository>, sidebar::Stand)| Folder {
            id: one.map(|one| one.id.clone()).unwrap_or_default(),
            name: one.map(|one| one.name.clone()).unwrap_or_default(),
            call: at.call(),
            known: self.explorer.catalog(&self.connection, bar, &at),
        };
        bar.folders_of(id).into_iter().map(folder).collect()
    }

    /// What a narrow Search has no room for, under the "…" that stands for
    /// it: the tabs, each chosen as its key would, and where conversations
    /// are looked for.
    fn search_tabs_menu(&mut self, view: View, tabs: Vec<Scope>, here: Option<bool>, under: Rect) {
        let mut menu = Menu::new();
        for scope in tabs {
            menu.keyed(scope.label(), Offer::Command(scope.command()), scope.command());
        }
        if let Some(here) = here {
            menu.rule();
            for (words, of) in crate::app::finder::CHIPS.into_iter().zip([true, false]) {
                menu.choose(words, here == of, Offer::SearchHere(of));
            }
        }
        menu.end();
        self.offer_at(view, menu, Some(under));
    }

    pub(super) fn finding_input(&mut self, view: View, event: &Event) -> bool {
        let Some(finder) = &mut self.finding else { return false };
        let (size, scale) = (self.size, self.glyphs.scale);
        match event {
            Event::Wake => {
                if finder.wake(view, &self.recent_files) {
                    view.request_frame();
                }
                // The computer in front may have gone, or be back.
                self.search_wants(view);
                return false;
            }
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    finder.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::GoToTerminal | Command::Commands | Command::DevelopmentServers | Command::ResumeConversation) => return false,
                // Its own tabs are the ones in front.
                Some(step @ (Command::NextTerminal | Command::PreviousTerminal)) => {
                    finder.next_tab(view, if step == Command::NextTerminal { 1 } else { -1 });
                    self.search_wants(view);
                    view.request_frame();
                    return true;
                }
                Some(Command::CloseTerminal) => {
                    self.put_search_away(view);
                    return true;
                }
                // A history is never emptied out of sight.
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                Some(_) => {
                    self.put_search_away(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            _ => return false,
        }
        let outcome = finder.input(view, event, size, scale);
        self.search_wants(view);
        self.copy_told(view, event);
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.put_search_away(view),
            Outcome::Go(goal) => self.go_to_found(view, goal),
            Outcome::Menu(Goal::Server(route, server), row) => self.server_menu(view, &route, server, row),
            Outcome::Menu(Goal::Resume(route, conversation, _), row) => self.resume_menu(view, route, conversation, row),
            Outcome::Menu(..) => {}
            Outcome::Tabs(tabs, here, under) => self.search_tabs_menu(view, tabs, here, under),
        }
        true
    }

    /// Asks the computers for their conversations once their tab shows, or
    /// something is typed where the one in front is known to have them; and
    /// then each that comes to answer while Search is open.
    fn ask_for_conversations(&mut self, view: View) {
        let has = self.bar.as_ref().is_some_and(|bar| bar.projects.conversations);
        if !self.finding.as_ref().is_some_and(|finder| finder.wants_conversations(has)) {
            return;
        }
        let routes = self.keep_talks();
        let Some(mut finder) = self.finding.take() else { return };
        if finder.list_conversations(view, &routes, |route| self.read_conversations(view, route)) {
            view.request_frame();
        }
        self.finding = Some(finder);
    }

    pub(super) fn put_search_away(&mut self, view: View) {
        self.finding = None;
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        view.request_frame();
    }

    fn go_to_found(&mut self, view: View, goal: Goal) {
        let terminal = self.finding.as_ref().and_then(Finder::terminal);
        let resumes = self.finding.as_ref().is_some_and(|finder| finder.scope == Scope::Conversations);
        self.put_search_away(view);
        // Lost since it was listed: nothing goes there, and that is said.
        if let Goal::Row(sidebar::Action::Open { computer, .. }) | Goal::Tab(computer, _) = &goal
            && !self.answers(computer)
        {
            return self.no_answer(view, computer);
        }
        // It leads away from the page new work is written on; what the
        // window itself does may not.
        if !matches!(goal, Goal::Command(_) | Goal::Setting(_)) {
            self.page_gives_way(view);
        }
        match goal {
            Goal::Row(action) => self.list_action(view, action),
            Goal::Tab(computer, id) => self.list_action(view, sidebar::Action::Helper { computer, terminal: id }),
            Goal::File(repository, path, line) => {
                let line = line.unwrap_or(1);
                match terminal {
                    Some(id) if repository.is_empty() => self.open_file(view, id, path, line),
                    Some(id) => self.open_file_of(view, &repository, id, path, line),
                    None => {}
                }
            }
            Goal::Server(route, server) => {
                let preview = self.preview(&route, server);
                self.open_server(view, preview);
            }
            // It does what its keys do from the same place.
            Goal::Agent(agent, chat) => self.open_agent_as(view, agent, Some(chat)),
            Goal::Profile(id, chat) => {
                let profile = self.bar.as_ref().and_then(|bar| bar.projects.profiles.as_ref()?.iter().find(|profile| profile.id == id).cloned());
                // One that is gone is never another; one whose plan is used
                // up starts its fallback, and says so, as from "+".
                match profile {
                    Some(profile) => {
                        let profile = self.goes_to(&self.connection.clone(), profile);
                        self.open_profile_in(view, None, &profile, chat, (&profile.model, &profile.effort));
                    }
                    None => self.opening_failed(view, &gone(&id)),
                }
            }
            Goal::Resume(route, conversation, chat) => {
                // Asked to go on, one that sleeps wakes; found in Search it
                // is gone to, as any tab.
                let asleep = conversation.terminal.filter(|_| resumes && route.same(&self.connection));
                self.resume_conversation(view, route, conversation, chat);
                if let Some(id) = asleep {
                    self.wake_here(view, id);
                }
            }
            Goal::Action(workspace, id) => self.run_found(view, &workspace, &id),
            Goal::Pull(workspace, number, url) => self.open_pull_page_of(view, workspace, number, url),
            Goal::Said(route, conversation, place) => self.go_to_said(view, route, conversation, place),
            Goal::Setting(word) => self.show_setting(view, &word),
            Goal::Updates => self.update_all_agents(view),
            Goal::Elsewhere => self.use_account_elsewhere(view),
            Goal::Computers => self.update_computers(view),
            Goal::CutOff => self.go_on_with_all(view),
            // Found, Changes only shows: its keys alone put it away again.
            Goal::Command(Command::Review) => {
                self.leave_pages(view);
                self.show_panel(view, sidebar::Panel::Changes);
            }
            Goal::Command(command) => {
                self.return_to_document(view);
                self.handle(view, Event::Command(command as isize));
            }
        }
    }
}

impl Viewer {
    /// Whether a computer Search listed answers now. Of one that is not its
    /// own the main window says it, where a choice of that leads.
    pub(super) fn answers(&self, computer: &str) -> bool {
        if computer == self.connection.name() { !self.connection.stale() } else { !self.main() || self.fleet.ready_bars().any(|(name, _)| name == computer) }
    }

    pub(super) fn no_answer(&mut self, view: View, computer: &str) {
        self.opening_failed(view, &format!("{} does not answer now. Try again once it is connected.", called(computer)));
    }

    /// A conversation found by what was said in it: on its computer, which
    /// comes in front; in the tab that has it, or resumed as Resume does.
    /// Its find bar opens where that was said.
    fn go_to_said(&mut self, view: View, route: Connection, conversation: Conversation, place: Place) {
        if let Some(there) = self.window_of_conversation(&route, &conversation) {
            return self.lead(view, there, route.name(), move |there, view| {
                let route = there.connection.clone();
                there.go_to_said(view, route, conversation, place);
            });
        }
        if !route.same(&self.connection) && !self.activate(view, route.name(), None) {
            return self.no_answer(view, route.name());
        }
        let opens = match conversation.terminal {
            Some(terminal) => {
                self.list_action(view, sidebar::Action::Helper { computer: route.name().to_owned(), terminal });
                let there = self.bar.as_ref().and_then(Bar::focus) == Some(terminal);
                if there {
                    self.go_to_opened(view, conversation.title, terminal);
                }
                there
            }
            None => self.resume_conversation(view, route, conversation, None),
        };
        if opens {
            self.opening_at(place);
        }
    }

    /// Opens the find bar of the Terminal in front where Search found what
    /// was said in its conversation.
    pub(super) fn find_place(&mut self, view: View, place: Place) {
        let (Some(bar), Some(pane)) = (&self.bar, self.panes.get_mut(self.focused)) else { return };
        pane.talk = self.talks.covers(&self.connection, bar, pane.id);
        self.talks.begin_find(&self.connection, pane.id, &place);
        pane.open_finding(view);
        pane.edit_finding(view, |field| {
            *field = TextField::new(place.words, false);
            true
        });
        self.chat_find(view, None);
    }

    /// A setting found by its name: Settings opens there, the keyboard on it.
    pub(super) fn show_setting(&mut self, view: View, word: &str) {
        if !self.main() {
            let word = word.to_owned();
            return self.have_main(view, false, move |main, view| main.show_setting(view, &word));
        }
        if word == "keyboard-shortcuts" {
            return self.open_shortcuts(view, false);
        }
        if self.screen.is_none() {
            self.toggle_settings(view);
        }
        let now = Now { settings: &self.settings, chosen: self.remembered };
        if let Some(card) = &mut self.screen {
            card.show(word, &now, self.size, self.glyphs.scale);
        }
        view.request_frame();
    }
}

/// What its computer says of a profile that is not there: in its own words.
pub(super) fn gone(id: &str) -> String {
    format!("There is no profile called {id} on this computer.")
}
