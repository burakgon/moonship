//! Another agent goes on in a chat, as the window has it (0.54): the agents
//! in the chat's "…", the ones that were there before first; the question
//! where the Terminal of the one there closes, or where something that runs
//! beside it ends; and the scheduled tasks of a chat, each with what can be
//! done with it.
use super::confirm::Matter;
use super::menu::{Menu, Offer};
use super::*;
use crate::app::question::{Question, Tone, Words};
use crate::app::talk::other_agent::{AGENT, Ask, TASK, Task};

/// What was asked before it goes on.
#[derive(Debug, Clone)]
pub(super) struct Other {
    pub(super) route: Connection,
    pub(super) terminal: u32,
    pub(super) to: String,
    pub(super) name: String,
    ends: bool,
}

/// A scheduled task that is to go.
#[derive(Debug, Clone)]
pub(super) struct TaskGoes {
    pub(super) route: Connection,
    pub(super) terminal: u32,
    id: String,
}

impl Viewer {
    /// Puts the agents that can go on in the chat of `id` into its menu.
    pub(super) fn agent_items(&self, menu: &mut Menu, id: u32) {
        let route = &self.connection;
        let Some(bar) = self.bar.as_ref().filter(|_| self.talks.can(route, id, AGENT)) else { return };
        let works = self.talks.works(route, id);
        let own = bar.profile_of(id).map(|own| own.agent).or_else(|| bar.agent_in(id));
        let mut sub = Menu::new();
        let row = |sub: &mut Menu, title: String, to: &str, name: &str| {
            sub.add(title, Offer::GoOnWith(id, to.to_owned(), name.to_owned()));
            if works {
                sub.line("Once it has stopped");
                sub.off();
            }
        };
        let had = self.talks.had(route, id);
        for (to, name) in &had {
            row(&mut sub, format!("Back to {name}"), to, name);
        }
        sub.rule();
        for to in self.listed_profiles(route) {
            if to.hidden || Some(to.agent) == own || had.iter().any(|(had, _)| *had == to.id) || !bar.projects.chat_agents.iter().any(|agent| agent == to.agent.name()) {
                continue;
            }
            row(&mut sub, to.called().to_owned(), &to.id, to.called());
            if !works && let Some(left) = super::carried::left_of(route, &to) {
                sub.key(&left.row);
            }
        }
        if !sub.is_empty() {
            menu.sub("Go On Here with", sub);
        }
    }

    /// One of them was chosen: where the agent there has its own Terminal,
    /// that closes, and the person is asked.
    pub(super) fn go_on_with(&mut self, view: View, terminal: u32, to: String, name: String) {
        let route = self.connection.clone();
        if !self.talks.follows(&route, terminal) {
            self.talks.go_on_with(&route, terminal, &to, &name, false);
            return view.request_frame();
        }
        let agent = self.bar.as_ref().and_then(|bar| bar.agent_in(terminal)).map_or("The agent", |agent| agent.title());
        let line = format!("{agent}’s Terminal closes. Its conversation stays in Resume.");
        let words = Words { card: "agent question", cancel: "cancel", accept: "go on" };
        let question = Question::new(words, format!("Go on with {name}?"), vec![(Tone::Plain, line)], &format!("Go On with {name}"));
        self.set_aside();
        self.ask(view, Matter::OtherAgent(Other { route, terminal, to, name, ends: false }), question);
        self.place();
    }

    pub(super) fn go_on_with_now(&mut self, view: View, other: &Other) {
        self.talks.go_on_with(&other.route, other.terminal, &other.to, &other.name, other.ends);
        view.request_frame();
    }

    pub(super) fn other_agent_asks(&mut self, view: View, ask: Ask) {
        match ask {
            Ask::There(terminal) => self.look_at(view, terminal),
            Ask::Ends { terminal, to, name, ends } => {
                let line = format!("This ends with the agent that is here now: {}.", crate::app::page::names(&ends));
                let words = Words { card: "agent question", cancel: "cancel", accept: "go on" };
                let mut question = Question::new(words, format!("Go on with {name}?"), vec![(Tone::Lost, line)], &format!("Go On with {name}"));
                question.hesitate();
                self.set_aside();
                self.ask(view, Matter::OtherAgent(Other { route: self.connection.clone(), terminal, to, name, ends: true }), question);
                self.place();
            }
            Ask::Task(terminal, under, task) => {
                let mut menu = Menu::new();
                self.task_rows(&mut menu, terminal, &task);
                self.offer_at(view, menu, Some(under));
            }
        }
    }

    fn task_rows(&self, menu: &mut Menu, terminal: u32, task: &Task) {
        if !task.why.is_empty() {
            menu.heading(task.why.clone());
        }
        if self.talks.can(&self.connection, terminal, TASK) {
            let offer = |act: &'static str| Offer::ChatTask(terminal, task.id.clone(), task.name.clone(), act);
            if !task.runs {
                menu.add("Run Now", offer("run"));
            }
            if task.paused {
                menu.add("Resume", offer("resume"));
            } else {
                menu.add("Pause", offer("pause"));
            }
            menu.rule();
            menu.add("Remove…", offer("remove"));
            menu.rule();
        }
        menu.add("Scheduled Tasks", Offer::Command(crate::app::menus::Command::ScheduledTasks));
    }

    pub(super) fn chat_task(&mut self, view: View, terminal: u32, id: String, name: &str, act: &'static str) {
        let route = self.connection.clone();
        if act != "remove" {
            self.talks.task(&route, terminal, &id, act);
            return view.request_frame();
        }
        let words = Words { card: "task question", cancel: "cancel", accept: "remove" };
        let line = "It does not write here any more. What it wrote stays.".to_owned();
        let mut question = Question::new(words, format!("Remove “{name}”?"), vec![(Tone::Plain, line)], "Remove");
        question.hesitate();
        self.set_aside();
        self.ask(view, Matter::TaskGoes(TaskGoes { route, terminal, id }), question);
        self.place();
    }

    pub(super) fn task_goes(&mut self, view: View, goes: &TaskGoes) {
        self.talks.task(&goes.route, goes.terminal, &goes.id, "remove");
        view.request_frame();
    }
}
