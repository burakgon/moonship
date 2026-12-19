//! Search in the window: what it can find here, and where a choice leads.
use super::*;
use crate::app::conversations::Conversation;
use crate::app::finder::{Finder, Goal, Outcome, Scope, Starts};
use crate::app::said::Saying;
use crate::app::settings_screen::Now;
use crate::app::text_field::TextField;

impl Viewer {
    /// Opens it, or puts it away if it shows the same already.
    pub(super) fn search(&mut self, view: View, scope: Scope) {
        view.request_frame();
        if self.finding.take().is_some_and(|open| open.scope == scope) {
            return;
        }
        let Some(bar) = &self.bar else { return };
        let front = (self.connection.name(), bar);
        let bars = std::iter::once(front).chain(self.fleet.ready_bars().filter(|(name, _)| *name != front.0));
        let can_chat = |agent: agents::Agent| bar.projects.chat_agents.iter().any(|a| a == agent.chat_name());
        let agents: Vec<Starts> = match &bar.projects.profiles {
            Some(profiles) => profiles.iter().map(|profile| Starts { title: profile.title.clone(), agent: profile.agent, chat: can_chat(profile.agent), profile: Some(profile.id.clone()) }).collect(),
            None => agents::OFFERED
                .into_iter()
                .filter(|agent| self.connection.available(*agent))
                .map(|agent| Starts { title: agent.title().to_owned(), agent, chat: can_chat(agent), profile: None })
                .collect(),
        };
        let temp_in = bar.projects.temps.then(|| bar.abbreviate(&self.temp_folder()));
        let mut finder = Finder::open(bars, scope, self.connection.remote()).with_agents(&agents).with_actions(self.action_runs()).with_temp_in(temp_in);
        if scope == Scope::Servers {
            finder = finder.with_servers(self.read_servers(view));
        }
        finder.belong(self.belongs());
        if scope == Scope::Conversations && !self.connection.stale() {
            finder = finder.with_conversations(self.read_conversations(view));
        }
        // What was said is asked of the computer in front, and of the others
        // that answer and keep conversations.
        if matches!(scope, Scope::Everything | Scope::Conversations) && !self.connection.stale() {
            let keep: Vec<String> = self.fleet.ready_bars().filter(|(_, bar)| bar.projects.conversations).map(|(name, _)| name.to_owned()).collect();
            let others = self.fleet.routes().into_iter().filter(|route| keep.iter().any(|name| name == route.name()) && !route.same(&self.connection));
            let sayings = std::iter::once(self.connection.clone()).chain(others).map(Saying::new).collect();
            finder = finder.with_saying(sayings);
        }
        if let Some(id) = bar.focus()
            && let Some(folder) = bar.works_in(id)
            && !self.connection.stale()
        {
            let known = self.explorer.catalog(&self.connection, bar, id);
            finder = finder.with_files(view, &self.connection, id, folder, known, &self.recent_files);
        }
        self.finding = Some(finder);
        self.pressed = None;
        self.forget_pointer(view);
    }

    pub(super) fn finding_input(&mut self, view: View, event: &Event) -> bool {
        let Some(finder) = &mut self.finding else { return false };
        let (size, scale) = (self.size, self.glyphs.scale);
        match event {
            Event::Wake => {
                if finder.wake(view, &self.recent_files) {
                    view.request_frame();
                }
                return false;
            }
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    finder.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::GoToTerminal | Command::Commands | Command::DevelopmentServers | Command::ResumeConversation | Command::PullRequests) => return false,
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
        if finder.wants_servers() {
            let servers = self.read_servers(view);
            self.finding = self.finding.take().map(|finder| finder.with_servers(servers));
        }
        self.ask_for_conversations(view);
        self.copy_told(view, event);
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.put_search_away(view),
            Outcome::Go(goal) => self.go_to_found(view, goal),
            Outcome::Menu(Goal::Server(route, server), row) => self.server_menu(view, &route, server, row),
            Outcome::Menu(Goal::Resume(route, conversation, _), row) => self.resume_menu(view, route, conversation, row),
            Outcome::Menu(..) => {}
        }
        true
    }

    /// Asks for the conversations once something is typed, where the
    /// computer in front is known to have them.
    fn ask_for_conversations(&mut self, view: View) {
        let has = self.bar.as_ref().is_some_and(|bar| bar.projects.conversations) && !self.connection.stale();
        if has && self.finding.as_ref().is_some_and(Finder::wants_conversations) {
            let conversations = self.read_conversations(view);
            self.finding = self.finding.take().map(|finder| finder.with_conversations(conversations));
        }
    }

    /// The list of projects came, or changed, while Search may be open: it
    /// says whether the computer has conversations, and where they belong.
    pub(super) fn projects_came(&mut self, view: View) {
        if self.finding.is_none() {
            return;
        }
        let belongs = self.belongs();
        if self.finding.as_mut().is_some_and(|finder| finder.belong(belongs)) {
            view.request_frame();
        }
        self.ask_for_conversations(view);
    }

    pub(super) fn put_search_away(&mut self, view: View) {
        self.finding = None;
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    fn go_to_found(&mut self, view: View, goal: Goal) {
        let terminal = self.finding.as_ref().and_then(Finder::terminal);
        self.put_search_away(view);
        match goal {
            Goal::Row(action) => self.list_action(view, action),
            Goal::Tab(computer, id) => self.list_action(view, sidebar::Action::Helper { computer, terminal: id }),
            Goal::File(path, line) => {
                if let Some(id) = terminal {
                    self.open_file(view, id, path, line.unwrap_or(1));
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
                // One that is gone is never another.
                match profile {
                    Some(profile) => self.open_profile_in(view, None, &profile, chat, (&profile.model, &profile.effort)),
                    None => self.opening_failed(view, &gone(&id)),
                }
            }
            Goal::Resume(route, conversation, chat) => self.resume_conversation(view, route, conversation, chat),
            Goal::Action(workspace, id) => self.run_found(view, &workspace, &id),
            Goal::Pull(workspace, number, url) => self.open_pull_page_of(view, workspace, number, url),
            Goal::Said(route, conversation, words) => self.go_to_said(view, route, conversation, &words),
            Goal::Setting(word) => self.show_setting(view, &word),
            Goal::Issue(repo, number) => self.open_issue(view, repo, number),
            Goal::Command(command) => {
                self.return_to_document(view);
                self.handle(view, Event::Command(command as isize));
            }
        }
    }
}

impl Viewer {
    /// A conversation found by what was said in it: on its computer, which
    /// comes in front; in the tab that has it, its find bar at the words, or
    /// resumed as Resume does.
    fn go_to_said(&mut self, view: View, route: Connection, conversation: Conversation, words: &str) {
        if !route.same(&self.connection) && !self.activate(view, route.name(), None) {
            self.opening_failed(view, &format!("{} does not answer now. Try again once it is connected.", route.name()));
            return;
        }
        let Some(terminal) = conversation.terminal else {
            return self.resume_conversation(view, route, conversation, None);
        };
        self.list_action(view, sidebar::Action::Helper { computer: route.name().to_owned(), terminal });
        if words.is_empty() {
            return;
        }
        if let Some(pane) = self.panes.get_mut(self.focused).filter(|pane| pane.id == terminal) {
            pane.open_finding(view);
            pane.edit_finding(view, |field| {
                *field = TextField::new(words.to_owned(), false);
                true
            });
            self.chat_find(view, None);
        }
    }

    /// A setting found by its name: Settings opens there, the keyboard on it.
    fn show_setting(&mut self, view: View, word: &str) {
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
