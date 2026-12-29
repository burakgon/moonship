//! Taking an agent's work back, in the window (0.29): the question before
//! a chat goes back to a message, a fork in a tab of its own, a side
//! question in a Split beside its chat, what one turn changed in Changes,
//! a side question's answer into the field of its chat, and another agent
//! that continues a chat, chosen with the one agent picker.
//!
//! The chat's program does the work (`chat/host/takeback.rs`); a new chat
//! that goes on from another is a chat program started with `--from CHAT
//! --at ITEM [--as side|continue]` (`docs/chat.md`), in the same workspace.
use super::confirm::Matter;
use super::*;
use crate::app::question::{Question, Tone, Words};
use crate::app::sidebar::Goes;
use crate::app::changes::{Beside, Home, Shown};
use crate::app::talk::File;
use crate::app::talk::several::Part;
use crate::app::talk::takeback::{Answered, Ask, From};
use crate::app::talk::{Fill, Quote};

/// How a new chat goes on from the chat it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// The same agent, in a tab of its own, from an answer.
    Fork,
    /// The same agent beside it, for a question that does not go into it.
    Side,
    /// Another agent, or another account, with what was said.
    Continue,
}

/// What the window keeps of taking back between two events.
#[derive(Default)]
pub(super) struct Taking {
    /// The chat "Continue with Another Agent…" continues, by its computer
    /// and Terminal, while the agent picker is open for it.
    continuing: Option<(Connection, u32)>,
    /// Copies whose chats' programs are asked whether they can begin, to be
    /// opened once they say so.
    checking: Vec<Checking>,
    /// Copies of all of a chat that go on under another account, asked for.
    pub(super) carrying: Vec<super::carried::Asked>,
    /// Chats told to go on on another computer (0.52).
    pub(super) crossing: Vec<super::crossing::Sent>,
}

/// A copy asked about: of the chat of `terminal` on `route`, after `at`,
/// started as `argv` once its chat's program says it can begin; `asked` is
/// the command it was asked with, where a question of one's own goes along.
struct Checking {
    route: Connection,
    terminal: u32,
    at: String,
    argv: Vec<String>,
    way: Way,
    asked: Option<String>,
    since: Instant,
    /// Where the person was as they asked: only there it comes in front.
    from: Standing,
    /// It opens behind what they went to since: its Terminal, or why it has
    /// none.
    opens: Option<mpsc::Receiver<Result<u32, String>>>,
}

/// How long an answer to whether a copy can begin is waited for: one that
/// comes later opens nothing, as the person went on meanwhile.
const CHECKED: Duration = Duration::from_secs(20);

impl Taking {
    /// Takes out what is asked of the chats that go to another window. The
    /// agent picker does not go: it closed.
    pub(super) fn part(&mut self, route: &Connection, goes: &Goes) -> Taking {
        let checking = self.checking.extract_if(.., |one| one.route.same(route) && goes.has(one.terminal)).collect();
        Taking { continuing: None, checking, carrying: Vec::new(), crossing: Vec::new() }
    }

    pub(super) fn join(&mut self, part: Taking) {
        // A copy of all of one opens behind where that went.
        let Taking { continuing: _, checking, carrying: _, crossing: _ } = part;
        self.checking.extend(checking);
    }
}

impl Viewer {
    /// What a press under a message of a chat asks.
    pub(super) fn takeback(&mut self, view: View, ask: Ask) {
        match ask {
            Ask::Edit { terminal, item } => self.ask_edit(view, terminal, item),
            Ask::Fork { terminal, item } => self.go_on_from(view, terminal, Some(&item), Way::Fork, None),
            Ask::Turn { terminal, parts, n, at } => self.show_turn(view, terminal, &parts, n, at.as_ref()),
            Ask::File { terminal, turn, file } => {
                let call = self.turn_in(terminal, std::slice::from_ref(&file.part), "").into_iter().next().and_then(|one| self.asks_for(&one));
                self.talks.read_file(&self.connection, terminal, turn, file, call);
            }
            Ask::Add { terminal, chat, text } => match self.talks.terminal_of_chat(&self.connection, &chat) {
                Some(main) => {
                    self.talks.fill(&self.connection, main, Fill::quote(Quote { from: "Side question".into(), text, ..Quote::default() }));
                    self.look_at(view, main);
                }
                None => self.talks.takeback_refused(&self.connection, terminal, "The chat this was asked beside is not open in this window."),
            },
            Ask::Go { other } => self.go_to_kin(view, other),
            Ask::Brought { terminal, chat, from, text } => self.brought(view, terminal, &chat, Quote { from, text, ..Quote::default() }),
        }
        view.request_frame();
    }

    /// A command of the menus, for the chat in front.
    pub(super) fn takeback_command(&mut self, view: View, command: Command) {
        let Some(bar) = &self.bar else { return };
        let Some(id) = bar.focus().filter(|&id| self.talks.shows(&self.connection, bar, id) == Some(true)) else {
            self.opening_failed(view, "Show a chat first: this goes on from its last answer.");
            return;
        };
        self.takeback_for(view, id, command);
    }

    /// A command for the chat of Terminal `id`.
    pub(super) fn takeback_for(&mut self, view: View, id: u32, command: Command) {
        match command {
            Command::ForkConversation => self.go_on_from(view, id, None, Way::Fork, None),
            Command::AskOnTheSide => {
                // What is selected comes along, quoted, in the field of the
                // side question, for the question to be written after it.
                let quote = self.talks.selected(&self.connection, id).filter(|text| !text.trim().is_empty()).map(|text| format!("{}\n", crate::app::talk::takeback::quoted("", &text)));
                self.go_on_from(view, id, None, Way::Side, quote.map(Begin::Draft));
            }
            Command::ContinueConversation => self.choose_continuation(view, id),
            _ => {}
        }
    }

    /// `/btw` and `/side`, as `command`, with the question after it: asked at
    /// once, beside the chat. With none, the side question opens for it to be
    /// written.
    pub(super) fn side_question(&mut self, view: View, terminal: u32, command: &str, question: &str) {
        let first = Some(question.trim()).filter(|q| !q.is_empty()).map(|q| Begin::First(q.to_owned(), format!("{command} {q}")));
        self.go_on_from(view, terminal, None, Way::Side, first);
    }

    /// `/fork`: a fork from the last answer.
    pub(super) fn fork_conversation(&mut self, view: View, terminal: u32) {
        self.go_on_from(view, terminal, None, Way::Fork, None);
    }

    /// The question before going back to message `item`.
    fn ask_edit(&mut self, view: View, terminal: u32, item: String) {
        let Some(edit) = self.talks.edit_of(&self.connection, terminal, &item) else { return };
        let message = if edit.words.is_empty() { "The message".to_owned() } else { format!("“{}”", short(&edit.words, 60)) };
        // One button and a box to tick (0.30), as T3 Code and Orca ask it.
        let too = if edit.there { ", in its Terminal too" } else { "" };
        let mut lines = vec![(Tone::Plain, format!("{message} returns to the field to be edited and sent again, and the conversation goes back to before it{too}. Undo brings it all back."))];
        if let Some(agent) = &edit.stops {
            lines.push((Tone::Plain, format!("{agent} is at work: it is stopped first.")));
        }
        if let Err(why) = &edit.files {
            lines.push((Tone::Plain, why.clone()));
        }
        // Of several repositories, which ones the files go back in, in the
        // words of the note that says so afterwards.
        if !edit.within.is_empty() {
            let stays: String = edit.stays.iter().map(|(name, why)| format!(" Those in {name} stay as they are{}", if why.is_empty() { ".".to_owned() } else { format!(": {why}") })).collect();
            lines.push((Tone::Plain, format!("The files can go back too, in {}.{stays}", crate::app::page::names(&edit.within))));
        }
        let words = Words { card: "takeback edit", cancel: "cancel", accept: "keep" };
        let mut question = Question::new(words, "Edit from Here?".to_owned(), lines, "Edit from Here");
        if edit.files.is_ok() {
            // In a Terminal what the person changed since stays, and is named,
            // and so it does in the repositories the chat is not in.
            let yours = match &edit.own {
                _ if edit.there => String::new(),
                Some(name) => format!(" (yours in {name} included)"),
                None if edit.within.is_empty() => " (yours included)".to_owned(),
                None => String::new(),
            };
            question.check = Some((format!("Also take the files back{yours}"), false));
        }
        // The question is answered before a file or a review has the keys.
        self.set_aside();
        self.ask(view, Matter::Rewind { route: self.connection.clone(), terminal, item, files: false }, question);
        self.place();
    }

    /// The question before the agent of the chat of `terminal` is given what
    /// it needs of Moonship's to go back there, with the file it goes into:
    /// on the computer the agent runs on, by the chat's program.
    pub(super) fn set_up_there(&mut self, view: View, terminal: u32) {
        let Some((agent, file)) = self.talks.needs(&self.connection, terminal) else { return };
        let words = Words { card: "extension card", cancel: "cancel", accept: "set-up" };
        let mut question = Question::new(words, format!("Set up {agent}?"), vec![(Tone::Plain, format!("Moonship adds its extension to {agent}:"))], "Set Up");
        question.block = vec![file];
        // Something is typed in the person's Terminal: it is said before.
        question.after = vec![(Tone::Plain, format!("{agent} loads it with /reload, which Moonship types there now.")), (Tone::Plain, "To take it away later: moonship skill remove".to_owned())];
        self.set_aside();
        self.ask(view, Matter::SetUp { route: self.connection.clone(), terminal }, question);
        self.place();
    }

    /// The answer to the question: back, with the files or without.
    pub(super) fn rewind_now(&mut self, route: &Connection, terminal: u32, item: &str, files: bool) {
        self.talks.rewind(route, terminal, item, files);
    }

    /// What its computer is asked for, to read what a turn changed in one
    /// repository of the workspace in front.
    fn asks_for(&self, one: &Beside) -> Option<crate::review::Call> {
        let Some(Shown::Turn(trees)) = one.shown else { return None };
        let bar = self.bar.as_ref()?;
        Some(Home::in_front(bar, self.shipping.older())?.of_repository(bar.workspace_in_front()?, &one.of).call.turn(trees))
    }

    /// What turn `n` of the chat of `terminal` changed, in Changes: of
    /// several repositories in the first it changed, with a way on to the
    /// others; or at the file `at`.
    fn show_turn(&mut self, view: View, terminal: u32, parts: &[Part], n: usize, at: Option<&File>) {
        if self.bar.as_ref().and_then(Bar::focus) != Some(terminal) {
            self.look_at(view, terminal);
        }
        let all = self.turn_in(terminal, parts, &if n == 0 { crate::app::changes::ALL_OF_CHAT.to_owned() } else { format!("Turn {n} of this chat") });
        let of = at.and_then(|file| self.turn_in(terminal, std::slice::from_ref(&file.part), "").into_iter().next()).map(|one| one.of);
        let Some(one) = all.iter().find(|one| Some(&one.of) == of.as_ref()).or(all.first()).cloned() else { return };
        self.open_review(view, Some(&one.of), one.shown, &one.called);
        if let Some(changes) = &mut self.changes {
            changes.set_beside(all);
            if let Some(file) = at.filter(|_| Some(&one.of) == of.as_ref()) {
                changes.go_to(view, &file.path, None);
            }
        }
    }

    /// The picker, for the agent that continues the chat of `id`.
    pub(super) fn choose_continuation(&mut self, view: View, id: u32) {
        if let Err(why) = self.talks.start_of(&self.connection, id, None) {
            self.talks.takeback_refused(&self.connection, id, &why);
            return;
        }
        if self.bar.as_ref().and_then(Bar::focus) != Some(id) {
            self.look_at(view, id);
        }
        if self.agent_picker.is_some() {
            self.close_agent_picker(view);
        }
        self.open_agent_picker(view);
        let own = self.bar.as_ref().and_then(|bar| bar.profile_of(id).map(|p| (p.agent, Some(p.id.clone()))).or_else(|| bar.agent_in(id).map(|a| (a, None))));
        if let Some(picker) = self.agent_picker.take() {
            let picker = picker.continuing(own);
            // Where nothing else can take it over, it says so and how
            // (0.30), rather than offering the same agent.
            if picker.offers_listed() && !picker.has_choices() {
                self.agent_picker = Some(picker);
                self.close_agent_picker(view);
                self.talks.takeback_refused(&self.connection, id, "No other agent can take this over. Set one up in Settings, Agents.");
                return;
            }
            self.agent_picker = Some(picker);
            self.takeback.continuing = Some((self.connection.clone(), id));
        }
    }

    /// The picker closed: what it was open for is over.
    pub(super) fn picker_closed(&mut self) {
        self.takeback.continuing = None;
    }

    /// What the picker started, if it was open to continue a chat: the
    /// agent chosen goes on with it, in its workspace. Whether it did.
    /// A continuation started with a profile whose plan is used up goes on
    /// with its fallback, as a new start does and as the picker's row says,
    /// where that picker offers the fallback: one shown, whose agent has a
    /// chat here. Else it goes on with the profile chosen, whose chat tells
    /// its limit.
    pub(super) fn continuation_falls_back(&mut self, start: crate::app::agent_picker::Start) -> crate::app::agent_picker::Start {
        let connection = self.connection.clone();
        if !self.takeback.continuing.as_ref().is_some_and(|(route, _)| route.same(&connection)) {
            return start;
        }
        match self.falls_to(&connection, &start.profile) {
            Some(to) if !to.hidden && self.offers_of(&connection).chats(to.agent) => self.fall_back(&connection, start),
            _ => start,
        }
    }

    pub(super) fn start_continuation(&mut self, view: View, start: &crate::app::agent_picker::Start) -> bool {
        let Some((route, id)) = self.takeback.continuing.take() else { return false };
        if !route.same(&self.connection) {
            return false;
        }
        let profile = self.bar.as_ref().and_then(|bar| bar.projects.profiles.as_ref()?.iter().find(|p| p.id == start.profile).cloned());
        let argv = match (&profile, start.argv.first()) {
            (_, Some(word)) if word.starts_with("chat:") => start.argv.clone(),
            (Some(profile), _) if self.bar.as_ref().is_some_and(|bar| bar.projects.chat_agents.iter().any(|name| name == profile.agent.chat_name())) => {
                let (model, effort) = start.choice(profile);
                crate::app::new_tab::start_words(profile, true, &model, &effort)
            }
            (Some(profile), _) => {
                self.close_agent_picker(view);
                self.talks.takeback_refused(&self.connection, id, &format!("{} has no chat here yet: choose an agent that has one.", profile.agent.title()));
                return true;
            }
            (None, _) => {
                self.close_agent_picker(view);
                self.talks.takeback_refused(&self.connection, id, "Choose an agent to continue with.");
                return true;
            }
        };
        self.close_agent_picker(view);
        // Another account of the same agent goes on with all of it; the new
        // chat that is told what was said is the other answer.
        if let Some(to) = profile.filter(|to| self.carries_to(id, to)) {
            self.ask_carry(view, id, &to.id, false, Some(argv));
        } else {
            self.continue_with(view, id, argv);
        }
        true
    }

    /// A new chat that `argv` starts goes on from the chat of `id`: it is told
    /// what was said there.
    pub(super) fn continue_with(&mut self, view: View, id: u32, argv: Vec<String>) {
        self.launch_from(view, id, argv, None, Way::Continue, None);
    }

    /// Says in the chat of `terminal` why no copy of it begins. The question
    /// it was `asked` with is in its field again.
    fn not_begun(&mut self, route: &Connection, terminal: u32, asked: Option<&str>, why: &str) {
        match asked {
            Some(asked) => self.talks.side_refused(route, terminal, asked, why),
            None => self.talks.takeback_refused(route, terminal, why),
        }
    }

    /// A new chat that goes on from the chat of `terminal`: from `item`, or
    /// from its last whole turn.
    fn go_on_from(&mut self, view: View, terminal: u32, item: Option<&str>, way: Way, words: Option<Begin>) {
        let route = self.connection.clone();
        let asked = words.as_ref().and_then(Begin::asked).map(str::to_owned);
        if way == Way::Side && self.talks.is_side(&route, terminal) {
            self.not_begun(&route, terminal, asked.as_deref(), "A side question cannot have a side question of its own.");
            return;
        }
        // Antigravity forks nothing, nor an agent that never began this
        // conversation: another agent can go on with it.
        let needs = if way == Way::Side { "side" } else { "fork" };
        if way != Way::Continue && !self.talks.can(&route, terminal, needs) {
            self.not_begun(&route, terminal, asked.as_deref(), "This chat's agent cannot go on from a copy of it: Continue with Another Agent can.");
            return;
        }
        let Some(bar) = &self.bar else { return };
        let profile = bar.profile_of(terminal).cloned();
        let from = match self.talks.start_of(&route, terminal, item) {
            Ok(from) => from,
            Err(why) => {
                self.not_begun(&route, terminal, asked.as_deref(), &why);
                return;
            }
        };
        // The same agent, the account it runs with as well. The model and
        // the effort are that chat's, which its copy reads by itself.
        let argv = match &profile {
            Some(profile) if profile.agent.chat_name() == from.agent => vec![crate::app::new_tab::start_word(profile, true)],
            _ => vec![format!("chat:{}", from.agent)],
        };
        self.launch_from(view, terminal, argv, Some(from), way, words);
    }

    /// Starts chat words `argv` as a copy of the chat of `terminal`, in its
    /// workspace: a side question in a Split to its right.
    fn launch_from(&mut self, view: View, terminal: u32, mut argv: Vec<String>, from: Option<From>, way: Way, words: Option<Begin>) {
        let from = match from.map_or_else(|| self.talks.start_of(&self.connection, terminal, None), Ok) {
            Ok(from) => from,
            Err(why) => {
                self.talks.takeback_refused(&self.connection, terminal, &why);
                return;
            }
        };
        argv.extend(["--from".to_owned(), from.chat.clone(), "--at".to_owned(), from.at.clone()]);
        match way {
            Way::Fork => {}
            Way::Side => argv.extend(["--as".to_owned(), "side".to_owned()]),
            Way::Continue => argv.extend(["--as".to_owned(), "continue".to_owned()]),
        }
        let asked = words.as_ref().and_then(Begin::asked).map(str::to_owned);
        match words {
            Some(Begin::First(text, _)) => argv.extend(["--first".to_owned(), text]),
            Some(Begin::Draft(text)) => argv.extend(["--draft".to_owned(), text]),
            None => {}
        }
        // The agent's own record is read first, by the chat's program: a
        // copy it cannot begin opens no tab, and the chat says why.
        if way != Way::Continue && self.talks.check_fork(&self.connection, terminal, &from.at, way == Way::Side) {
            // One whose chat closed meanwhile is never answered.
            if self.takeback.checking.len() >= 8 {
                self.takeback.checking.remove(0);
            }
            let (route, from, at) = (self.connection.clone(), self.standing(), from.at);
            self.takeback.checking.push(Checking { route, terminal, at, argv, way, asked, since: Instant::now(), from, opens: None });
            return;
        }
        self.open_from(view, terminal, argv, way);
    }

    /// What the answers of the chats' programs asked of the window: a copy
    /// opens, or its chat says why not; Changes is read again where files
    /// were taken back, as at a turn's end.
    pub(super) fn takeback_answered(&mut self, view: View) {
        for (route, terminal, answered) in self.talks.take_answered() {
            match answered {
                Answered::Fork { at, result } => {
                    let Some(place) = self.takeback.checking.iter().position(|c| c.opens.is_none() && c.route.same(&route) && c.terminal == terminal && c.at == at) else { continue };
                    let checking = self.takeback.checking.remove(place);
                    let why = match result {
                        Ok(()) if checking.since.elapsed() > CHECKED => "The chat took too long to say whether it can go on from there: ask again.".to_owned(),
                        Ok(()) => {
                            if route.same(&self.connection) && self.stands_still(view, checking.from) {
                                self.open_from(view, terminal, checking.argv, checking.way);
                            } else {
                                self.open_behind(checking);
                            }
                            view.request_frame();
                            continue;
                        }
                        Err(why) => why,
                    };
                    self.not_begun(&route, terminal, checking.asked.as_deref(), &why);
                    view.request_frame();
                }
                Answered::Files => {
                    let workspace = self.bar.as_ref().and_then(|bar| bar.workspace_of(terminal)).map(|ws| ws.id.clone());
                    if let Some(workspace) = workspace.filter(|_| route.same(&self.connection)) {
                        self.shipping.files_changed(&route, &workspace);
                        self.tend_shipping(view);
                    }
                }
                Answered::Carried(there, session) => self.carried_there(view, &route, terminal, there, &session),
            }
        }
        self.tend_crossings(view);
        // Those that open behind: one that does not is told of in the chat
        // it was asked in.
        let mut failed = Vec::new();
        self.takeback.checking.retain_mut(|one| {
            let Some(opens) = &one.opens else { return true };
            let why = match opens.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return true,
                Ok(Ok(_)) => return false,
                Ok(Err(why)) => why,
                Err(mpsc::TryRecvError::Disconnected) => "Could not confirm terminal.".to_owned(),
            };
            failed.push((one.route.clone(), one.terminal, one.asked.take(), why));
            false
        });
        for (route, terminal, asked, why) in failed {
            self.not_begun(&route, terminal, asked.as_deref(), &why);
            view.request_frame();
        }
    }

    /// What starts `argv`, a copy of the chat of `terminal`, in its
    /// workspace: a side question in a Split to its right. Its computer is
    /// not asked to look at it.
    fn copy_request(&self, route: &Connection, terminal: u32, argv: Vec<String>, way: Way) -> Option<Request> {
        let bar = self.bar_at(route)?;
        let (_, start, env) = route.shell(&self.settings);
        let cwd = bar.works_in(terminal).or_else(|| bar.held_folder()).map_or(start, str::to_owned);
        if way == Way::Side {
            return Some(Request::Beside { id: terminal, side: 1, argv, cwd, env, focus: false });
        }
        let workspace = bar.projects.workspace(terminal).filter(|_| bar.projects.ready).cloned();
        Some(Self::request_in(bar, route, workspace, argv, cwd, env))
    }

    /// Starts it, and goes there.
    fn open_from(&mut self, view: View, terminal: u32, argv: Vec<String>, way: Way) {
        let Some(request) = self.copy_request(&self.connection, terminal, argv, way) else { return };
        if way != Way::Side {
            self.set_aside();
        }
        self.start_terminal(view, request, Some(match way {
            Way::Fork => "fork",
            Way::Side => "side question",
            Way::Continue => "continuation",
        }));
    }

    /// Starts one the person did not wait for: it is in the list, and what
    /// they went to stays in front.
    fn open_behind(&mut self, mut one: Checking) {
        let request = self.copy_request(&one.route, one.terminal, std::mem::take(&mut one.argv), one.way);
        let to = if one.route.same(&self.connection) { Some(self.requests.clone()) } else { self.fleet.requests(&one.route) };
        let (tell, opens) = mpsc::channel();
        if let (Some(request), Some(to)) = (request, to) {
            let _ = to.send((request, Some(Asker::Opened(tell))));
        }
        one.opens = Some(opens);
        self.takeback.checking.push(one);
    }
}

/// Words a new chat begins with: its first message, sent at once, with the
/// command it was written after, or words in its field, unsent.
enum Begin {
    First(String, String),
    Draft(String),
}

impl Begin {
    /// The command a question was asked with, as it was written.
    fn asked(&self) -> Option<&str> {
        match self {
            Begin::First(_, asked) => Some(asked),
            Begin::Draft(_) => None,
        }
    }
}

/// Words cut to `most` characters, with an ellipsis where they were.
pub(super) fn short(words: &str, most: usize) -> String {
    if words.chars().count() <= most {
        return words.to_owned();
    }
    let cut: String = words.chars().take(most).collect();
    format!("{}…", cut.trim_end())
}
