//! What is asked before something that cannot be taken back, and what then
//! happens. No question shows private text: neither what is pasted nor a
//! draft.
use super::*;
use crate::app::mcp_page::Said;
use crate::app::question::{Part, Question, Tone, Words};
use crate::app::windows::{AtStake, Word};
use pane::{Input, PasteResult, Subscription};

pub(super) enum Matter {
    Quit,
    Paste {
        terminal: u32,
        focused: usize,
        pane: usize,
        subscription: Subscription,
        inputs: Vec<Input>,
        /// Words for an Agent are these, and what they hold leaves once the
        /// paste goes in: the diff's notes and notes on lines of files. A
        /// paste cancelled leaves them.
        given: Option<super::handing::Given>,
    },
    /// The Terminals of a tab, with work in them, or with Helpers the user
    /// saw counted; or with something written in a chat that cannot be put
    /// aside, which the user was told is `lost`. Of the computer at the end of
    /// `route`, which need not be the one in front. The pages of a row that is
    /// closed go with them.
    Close { route: Connection, ids: Vec<u32>, helpers: Vec<u32>, pages: Vec<u32>, lost: bool },
    /// A conversation that is to go on in its other form, its agent at work.
    Form { id: u32, chat: bool },
    /// A workspace: its folder, or its place in the list.
    Delete(upkeep::Deletion),
    /// A saved computer, by its name.
    Remove(String),
    /// The agents of profiles of a computer, to be updated in a Terminal
    /// there, while agents of theirs are at work: by the computer's name,
    /// the profiles' ids and the Terminal's name.
    Update { computer: String, ids: Vec<String>, label: String },
    /// A chat that goes back to before message `item`, the files too where
    /// the other answer is chosen (0.29).
    Rewind { route: Connection, terminal: u32, item: String, files: bool },
    /// Whether to give the agent of the chat of a Terminal what it needs of
    /// Moonship's to go back there.
    SetUp { route: Connection, terminal: u32 },
    /// A step of the panel's Changes that throws away or rewrites.
    Ship(crate::app::shipping::Asking),
    /// A simulator or an emulator to be emptied or deleted, or an app of one.
    Device(super::devices::Grave),
    /// A browser profile's data to clear, or the profile to delete.
    Browser(super::browser_more::Asked),
    /// A server to remove from the list of a computer, or to add to agents'
    /// own lists there.
    Mcp(crate::app::mcp_page::Asked),
    /// The key of a service that hears, by its id.
    ForgetKey(&'static str),
    /// A phone that is to be known here no longer.
    RemovePhone(crate::network::picture::Id),
    /// A project to leave Moonship.
    RemoveProject(removing::Removal),
    /// Every key the settings file sets goes.
    ResetKeys,
    /// The Terminals of a Core of another login, to be started again: with
    /// what they held as this was asked.
    Again(crate::again::Held),
    /// An agent of a computer that would lose these if it were put to sleep.
    Sleep { route: Connection, id: u32, lost: Vec<crate::asleep::Lost> },
    /// Moonship is to go out of the agents of a computer.
    TakeOut(String),
    /// A conversation nobody has open goes for good.
    DeleteConversation(Connection, crate::app::conversations::Conversation),
    /// All of the chat of a Terminal goes on as another account of its agent,
    /// `to`, called `name`; or, where `short`, the new chat `brief` starts, which
    /// is told what was said (0.52).
    Carry { route: Connection, terminal: u32, to: String, name: String, brief: Vec<String>, short: bool },
    /// All of the chat of a Terminal goes on on another computer, once that and
    /// its own one said what that takes (0.52).
    Cross(Box<super::crossing::Crossing>),
    /// What is written in the chat of a Terminal that goes on elsewhere is to
    /// be sent there all the same; or the `other` one is to be opened.
    SendHere { route: Connection, terminal: u32, after: bool, other: bool },
    /// The work of one of several agents on a task is to be kept, and the
    /// others go out of the list.
    Keep(super::abreast::Keeping),
    /// The plan `item` of the chat of a Terminal takes the place of a file of
    /// the project (0.53).
    PlanOver { route: Connection, terminal: u32, item: String },
    /// The words of a link take the place of those on the page of new work,
    /// which stay otherwise (0.54).
    Fill(Box<super::linked::Bringing>),
    /// Another agent goes on in a chat, and what is there ends (0.54).
    OtherAgent(super::other_agent::Other),
    /// A scheduled task of a chat goes.
    TaskGoes(super::other_agent::TaskGoes),
    /// Nothing: something happened, and is told.
    Told,
}

pub(super) struct Asked {
    pub matter: Matter,
    pub question: Question,
}

impl Viewer {
    pub(super) fn ask(&mut self, view: View, matter: Matter, question: Question) {
        self.confirmation = Some(Asked { matter, question });
        self.pressed = None;
        native::set_pointer(Pointer::Arrow);
        self.forget_pointer(view);
        view.request_frame();
    }

    pub(super) fn terminal_paste(&mut self, view: View, index: usize, text: String) {
        if self.sleeps_through(view, index) {
            return;
        }
        let Some(pane) = self.panes.get_mut(index) else { return };
        pane.leave_history(view);
        if text.contains(['\r', '\n']) {
            self.paste_batch(view, index, vec![Input::Paste(text)], None, None);
        } else {
            pane.paste(text);
        }
    }

    /// Whether the paste went in at once. Asked about first, the question
    /// keeps what words for an Agent hold (`given`) until it is answered.
    pub(super) fn paste_batch(&mut self, view: View, index: usize, inputs: Vec<Input>, approved: Option<Subscription>, given: Option<super::handing::Given>) -> bool {
        let Some(pane) = self.panes.get_mut(index) else { return false };
        match pane.paste_batch(inputs, approved) {
            PasteResult::Review(subscription, inputs) => {
                let terminal = pane.id;
                let place = match self.connection.name() {
                    "local" => "this computer",
                    name => name,
                };
                let name = self.bar.as_ref().map(|bar| bar.name(terminal).into_owned()).unwrap_or_else(|| format!("Terminal {terminal}"));
                let (asked, runs) = paste_asked(inputs.iter().map(Input::pasted_lines).sum());
                let lines = vec![(Tone::Plain, format!("{runs}, in {name} on {place}."))];
                let words = Words { card: "paste review", cancel: "cancel", accept: "confirm" };
                let mut question = Question::new(words, asked, lines, "Paste");
                // A Return that was meant for the Terminal pastes nothing.
                question.hesitate();
                let matter = Matter::Paste { terminal, focused: self.focused, pane: index, subscription, inputs, given };
                self.ask(view, matter, question);
                false
            }
            PasteResult::Gone => {
                self.opening_failed(view, "Terminal changed · nothing pasted");
                false
            }
            PasteResult::Sent => true,
        }
    }

    // The same terminal number can name different shells across computers
    // or a reconnect. A paste approval belongs to exactly one subscription.
    pub(super) fn check_paste_target(&mut self, view: View) {
        if let Some(Asked { matter: Matter::Paste { focused, pane, terminal, subscription, .. }, .. }) = &self.confirmation
            && (self.focused != *focused
                || self.panes.get(*pane).is_none_or(|p| p.id != *terminal || lock(&p.live).subscription() != Some(*subscription)))
        {
            self.confirmation = None;
            self.opening_failed(view, "Terminal changed · nothing pasted");
        }
    }

    /// Closes Terminals as asked, now that the Core has told what runs in
    /// each: at once, unless that would end a program's work or leave
    /// Helpers behind; then the user is asked first, once for all of them.
    pub(super) fn close_or_ask(&mut self, view: View, route: &Connection, mut told: Vec<(u32, Option<(String, bool)>)>, pages: Vec<u32>) {
        let here = self.connection.same(route);
        let Some(bar) = self.bar_of(route) else { return };
        told.retain(|(id, _)| bar.ids().contains(id));
        if told.is_empty() {
            // They ended by themselves meanwhile.
            if here {
                self.close_pages(view, &pages);
            }
            return;
        }
        let ids: Vec<u32> = told.iter().map(|&(id, _)| id).collect();
        let helpers: Vec<u32> = ids.iter().flat_map(|&id| bar.helpers_of(id)).collect();
        let mut lines = Vec::new();
        for (_, answer) in told {
            let line = match answer {
                Some((_, false)) => continue,
                Some((name, true)) if !name.is_empty() => (Tone::Busy, format!("{name} is still running.")),
                // Not knowing what runs, the App says so.
                _ => (Tone::Busy, "A program is still running.".into()),
            };
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        if lines.is_empty() && helpers.is_empty() {
            return self.close_terminals(view, route, &ids, &[], &pages, false);
        }
        let title = ids.iter().map(|&id| bar.name(id)).collect::<Vec<_>>().join(" · ");
        let words = Words { card: "close card", cancel: "cancel", accept: "confirm" };
        let mut question = Question::new(words, format!("Close “{title}”?"), lines, "Close");
        // As decided, its Helpers close with it unless the user says
        // otherwise.
        question.check = match helpers.len() {
            0 => None,
            1 => Some(("Close its helper too".into(), true)),
            n => Some((format!("Close its {n} helpers too"), true)),
        };
        // The question is answered before a file or a review has the keys
        // again.
        self.set_aside();
        self.ask(view, Matter::Close { route: route.clone(), ids, helpers, pages, lost: false }, question);
        self.place();
    }

    /// A Terminal gone while it was asked about needs no asking.
    pub(super) fn check_closing(&mut self) {
        let there = |id: &u32| self.bar.as_ref().is_some_and(|bar| bar.ids().contains(id));
        let gone = match self.confirmation.as_mut().map(|asked| &mut asked.matter) {
            Some(Matter::Close { route, ids, .. }) => {
                let bar = if self.connection.same(route) { self.bar.as_ref() } else { self.fleet.bar(route) };
                ids.retain(|id| bar.is_some_and(|bar| bar.ids().contains(id)));
                ids.is_empty()
            }
            Some(Matter::Form { id, .. }) => !there(id),
            Some(Matter::Sleep { route, id, .. }) if route.same(&self.connection) => !there(id),
            _ => false,
        };
        if gone {
            self.confirmation = None;
        }
    }

    /// Quitting asks first where something is lost with it that nobody else
    /// has: about each file with changes in the window it is in, and then
    /// once for all windows about the rest. Whether it did.
    fn asks_before_quitting(&mut self, view: View) -> bool {
        // Finish any outstanding document prompts first. Their final
        // action routes Quit back here. Cancel always leaves drafts intact.
        if self.unsaved_files() > 0 {
            return false;
        }
        if let Some(there) = windows::unsaved(view) {
            let _ = windows::tell(there, Word::Do(Box::new(|there, view| there.handle(view, Event::Command(Command::Quit as isize)))));
            windows::bring_forward(there, self.control);
            return true;
        }
        // What was typed for the MCP servers is kept first, in whichever
        // window their page is.
        for other in windows::others(view) {
            windows::have(other, |other, view| {
                other.settle_mcp(view);
                other.tell_sight(view);
            });
        }
        self.settle_mcp(view);
        let costs = quit_costs(self.all_at_stake(view));
        if costs.is_empty() {
            return false;
        }
        // One that another window asks yet is this one from here on.
        windows::tell_others(view, || Word::Do(Box::new(|there, view| there.withdraw_quit(view))));
        let words = Words { card: "quit conversations", cancel: "stay", accept: "discard" };
        self.ask(view, Matter::Quit, Question::new(words, "Quit Moonship?".into(), costs, "Quit"));
        true
    }

    /// Takes back the question about quitting.
    pub(super) fn withdraw_quit(&mut self, view: View) {
        if self.confirmation.take_if(|asked| matches!(asked.matter, Matter::Quit)).is_some() {
            view.request_frame();
        }
    }

    /// The person said to quit. What they were not told of, as it came in
    /// another window since, is asked about first.
    fn quit_as_told(&mut self, view: View, told: &Question) {
        let now = self.all_at_stake(view);
        if now.files > 0 || quit_costs(now).iter().any(|line| !told.lines.contains(line)) {
            self.handle(view, Event::Command(Command::Quit as isize));
        } else {
            self.quit(view);
        }
    }

    pub(super) fn confirmation_input(&mut self, view: View, event: &Event) -> bool {
        let command = if let Event::Command(number) = event { Command::numbered(*number) } else { None };
        let quitting = matches!(event, Event::Close) || command == Some(Command::Quit);
        // Another question gives way to a quit, which asks its own.
        if quitting && self.confirmation.as_ref().is_some_and(|asked| !matches!(asked.matter, Matter::Quit)) {
            self.confirmation = None;
            view.request_frame();
        }
        let Some(asked) = &mut self.confirmation else { return quitting && self.asks_before_quitting(view) };
        match event {
            // Only the question about quitting holds it up.
            Event::Close | Event::Command(_) => {
                if matches!(asked.matter, Matter::Quit) || command == Some(Command::CloseTerminal) && matches!(asked.matter, Matter::Close { .. }) {
                    return true;
                }
                self.confirmation = None;
                view.request_frame();
                if quitting {
                    return self.asks_before_quitting(view);
                }
                return matches!(command, Some(Command::CloseTerminal)) || matches!(event, Event::Command(_)) && command.is_none();
            }
            // A paste is of the moment it was asked for.
            Event::Focus(false) | Event::Visible(false) if matches!(asked.matter, Matter::Paste { .. }) => {
                self.confirmation = None;
                view.request_frame();
                return false;
            }
            Event::Copy => {
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text("");
                }
                return true;
            }
            // A question's block that holds more than it shows scrolls.
            Event::Key(_) | Event::Mouse(_) | Event::Left | Event::Scroll(_) => {}
            Event::Text(_) | Event::Marked { .. } | Event::Drop { .. } | Event::Paste(_) => return true,
            _ => return false,
        }
        let answer = asked.question.input(event, self.size, self.glyphs.scale);
        view.request_frame();
        let Some(answer) = answer else { return true };
        if let Some(Asked { matter: Matter::Rewind { files, .. }, question }) = &mut self.confirmation {
            *files = matches!(question.check, Some((_, true)));
        }
        if let Some(Asked { matter: Matter::Carry { short: other, .. } | Matter::SendHere { other, .. }, .. }) = &mut self.confirmation {
            *other = answer == Part::Other;
        }
        if let Some(Asked { matter: Matter::Cross(crossing), .. }) = &mut self.confirmation {
            crossing.another = answer == Part::Other;
        }
        if let Some(asked) = self.confirmation.take() {
            if let Matter::Mcp(of) = asked.matter {
                // Its button says no, and that is kept. Esc says nothing.
                let said = match answer {
                    Part::Accept => Said::Yes(matches!(asked.question.check, Some((_, true)))),
                    Part::Other => Said::Other,
                    _ if matches!(event, Event::Key(key) if key.code == 0x35) => Said::Nothing,
                    _ => Said::No,
                };
                self.mcp_answered(view, of, said);
            } else if matches!(answer, Part::Accept | Part::Other) {
                self.go_on(view, asked);
            }
        }
        true
    }

    fn go_on(&mut self, view: View, Asked { matter, question }: Asked) {
        match matter {
            Matter::Quit => self.quit_as_told(view, &question),
            Matter::Paste { pane, terminal, focused, subscription, inputs, given } => {
                if focused == self.focused && self.panes.get(pane).is_some_and(|p| p.id == terminal) {
                    match given {
                        Some(given) => self.write_words_for_agent(view, pane, inputs, Some(subscription), given),
                        None => {
                            self.paste_batch(view, pane, inputs, Some(subscription), None);
                        }
                    }
                }
            }
            Matter::Close { route, ids, helpers, pages, lost } => {
                let with = lost || matches!(question.check, Some((_, true)));
                self.close_terminals(view, &route, &ids, if with { &helpers } else { &[] }, &pages, lost);
            }
            Matter::Form { id, chat } => self.stop_for_form(view, id, chat),
            Matter::Delete(deletion) => self.delete_now(view, deletion, question),
            Matter::Keep(keeping) => self.keep_now(view, keeping),
            Matter::PlanOver { route, terminal, item } => self.talks.save_plan_over(&route, terminal, &item),
            Matter::Fill(brings) => self.fill_page(view, *brings),
            Matter::OtherAgent(other) => self.go_on_with_now(view, &other),
            Matter::TaskGoes(goes) => self.task_goes(view, &goes),
            Matter::Remove(name) => self.fleet.run(view, name, computers::Doing::Remove),
            Matter::Update { computer, ids, label } => self.update_now(view, computer, ids, label),
            Matter::Rewind { route, terminal, item, files } => self.rewind_now(&route, terminal, &item, files),
            Matter::SetUp { route, terminal } => self.talks.set_up(&route, terminal),
            Matter::Ship(asking) => self.step_answered(view, asking, matches!(question.check, Some((_, true)))),
            Matter::Device(grave) => self.grave_answered(view, grave),
            Matter::Browser(asked) => self.browser_go_on(view, asked, matches!(question.check, Some((_, true)))),
            Matter::ForgetKey(id) => self.voice_forgotten(view, id),
            Matter::RemovePhone(id) => self.remove_phone(view, id),
            Matter::RemoveProject(removal) => self.remove_now(view, removal, question),
            Matter::ResetKeys => self.change_keys(view, crate::app::shortcuts::Change::ResetAll),
            Matter::Again(held) => self.again_answered(view, held),
            Matter::Sleep { route, id, lost } => self.put_to_sleep_knowing(view, route, id, lost),
            Matter::TakeOut(computer) => self.take_moonship_out(view, computer, matches!(question.check, Some((_, true)))),
            Matter::DeleteConversation(route, conversation) => self.delete_conversation(view, route, conversation),
            Matter::Carry { route, terminal, brief, short: true, .. } => {
                if route.same(&self.connection) {
                    self.continue_with(view, terminal, brief);
                }
            }
            Matter::Carry { route, terminal, to, name, .. } => self.carry_now(view, (route, terminal), &to, name, matches!(question.check, Some((_, true)))),
            Matter::Cross(crossing) => self.cross_now(view, *crossing, matches!(question.check, Some((_, true)))),
            Matter::SendHere { route, terminal, after, other } => self.send_here_answered(view, &route, terminal, after, other),
            // Of the MCP Servers page the answers are its own.
            Matter::Mcp(_) | Matter::Told => {}
        }
    }
}

/// What quitting now would lose or cut short, in words.
fn quit_costs(stake: AtStake) -> Vec<(Tone, String)> {
    let mut lines = Vec::new();
    if stake.pulls {
        lines.push((Tone::Lost, "What you wrote on the page of a pull request and did not send is lost.".into()));
    }
    if stake.tasks {
        lines.push((Tone::Lost, "A new scheduled task you did not save is lost.".into()));
    }
    lines.extend(stake.servers);
    if stake.making {
        lines.push((Tone::Busy, "A workspace is still being made. It would stay half done.".into()));
    }
    lines.extend(stake.leaving.map(|line| (Tone::Busy, line.into())));
    lines
}

/// How a paste of so many lines is asked about, and what each may do where
/// it goes. One is asked about too, as it ends with a Return.
fn paste_asked(lines: usize) -> (String, &'static str) {
    match lines {
        1 => ("Paste this line?".into(), "It ends with a Return, so it may run as a command at once"),
        _ => (format!("Paste {} lines?", crate::app::pane::thousands(lines)), "Each line may run as a command"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paste_is_asked_about_by_how_many_lines_it_has() {
        let asked = |text: &str| paste_asked(Input::Paste(text.into()).pasted_lines()).0;
        // One line that ends with a Return would run as well.
        for one in ["ls -la\n", "ls -la\r", "ls -la\r\n"] {
            assert_eq!(asked(one), "Paste this line?");
        }
        for two in ["cd /\nls", "cd /\r\nls\r\n", "\nls"] {
            assert_eq!(asked(two), "Paste 2 lines?");
        }
        assert_eq!(asked(&"echo\n".repeat(1204)), "Paste 1,204 lines?");
    }
}
