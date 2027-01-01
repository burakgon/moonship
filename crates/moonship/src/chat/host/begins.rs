//! A start that waits for its folder (`drive::coming`, 0.50), as the program
//! brings it on: a file that came goes to the message that awaits it, and
//! once nothing is awaited any more, and nobody changes what waits, the start
//! is given its place and this program becomes what stands there: the chat
//! with its agent, or the agent's own program in this Terminal. Either has
//! all that was written meanwhile as one message.

use super::*;
use crate::chat::SetupPlan;
use crate::chat::drive::{Event, path_words};
use crate::projects::begin::first;
use crate::projects::begin::place::{self, Placed};
use std::os::unix::process::CommandExt;

/// So long the words may be that a program is started with, in bytes: longer
/// ones are given to it as a file.
const ARGUMENT: usize = 96 << 10;

impl Host {
    /// Looks what the start waits for, and brings it on.
    pub(super) fn begins(&mut self) {
        let Some(coming) = self.driver.begins() else { return };
        let (came, chats) = (coming.came(), coming.chats());
        let (ready, placed) = (coming.may_begin(), coming.has_place());
        for (name, path) in came {
            self.talk.came_for(&name, &path);
        }
        if !(ready || placed) || self.talk.unfinished() {
            return;
        }
        if ready {
            // A piece of work is named after what is said first, and an agent
            // in its Terminal is handed all of it as it starts.
            let mut words = self.talk.waiting_words(false);
            if words.is_empty() && !chats {
                words = self.talk.waiting_words(true);
            }
            if let Some(coming) = self.driver.begins() {
                coming.place(words);
            }
            return;
        }
        let Some((placed, key)) = self.driver.begins().and_then(|coming| Some((coming.placed()?, coming.key().to_owned()))) else { return };
        let why = if chats { self.becomes_chat(&key, &placed) } else { self.becomes_program(&key, &placed) };
        // It could not: this one goes on.
        place::not_begun(&key);
        self.listens_again();
        if let Some(coming) = self.driver.begins() {
            coming.unplaced(&why, Some(placed));
        }
    }

    /// The chat goes on with its agent, in the folder it was given: this
    /// program begins anew, as after an update. Returns only with why not.
    fn becomes_chat(&mut self, key: &str, placed: &Placed) -> String {
        let begun = self.talk.head.clone();
        let mut head = J::obj().with("folder", placed.folder.as_str()).with("begin", "").with("placed", key).with("owed", J::Null);
        let (mut setups, mut says) = (Vec::new(), Vec::new());
        // As a new chat takes them: a word, and its value.
        for [flag, value] in placed.argv.get(2..).unwrap_or_default().as_chunks().0 {
            match flag.as_str() {
                "--model" | "--effort" | "--mode" => head.set(flag.trim_start_matches('-'), value.as_str()),
                "--says" => says.extend(first::given(value)),
                flag => drop(SetupPlan::take(&mut setups, flag, value)),
            }
        }
        self.talk.as_one();
        self.talk.apply(Event::Head(SetupPlan::keep(&SetupPlan::named(setups), head)), self.driver.as_mut());
        for note in says {
            self.talk.put(note);
        }
        if !placed.warning.is_empty() {
            self.talk.put(J::obj().with("id", "placed-amiss").with("kind", "note").with("tone", "bad").with("text", placed.warning.as_str()));
        }
        self.talk.kept();
        // What was written for it is in the record of the start until then,
        // and after that in the conversation alone.
        if !self.talk.hands_over() {
            return UNKEPT.to_owned();
        }
        self.leaves();
        place::begun(key);
        let chat = self.talk.chat.clone();
        let mut command = std::process::Command::new(&placed.program);
        command.args(["chat", "--open", &chat, "--begun"]);
        let why = executed(command, placed);
        let was = ["folder", "model", "effort", "mode", "setup", "setups"].into_iter().fold(J::obj().with("begin", key).with("placed", ""), |was, name| was.with(name, begun.get(name).cloned().unwrap_or_default()));
        self.talk.apply(Event::Head(was), self.driver.as_mut());
        why
    }

    /// The agent's own program takes this one's place in the Terminal, with
    /// all that was written as its first words. Returns only with why not.
    fn becomes_program(&mut self, key: &str, placed: &Placed) -> String {
        self.talk.keep_files();
        let mut argv = placed.argv.clone();
        let words = self.talk.waiting_words(true).replace('\0', "");
        let words = if words.len() > ARGUMENT { in_a_file(&words).unwrap_or(words) } else { words };
        if !placed.task.is_empty()
            && let Some(last) = argv.last_mut()
            && let Some(before) = last.strip_suffix(placed.task.as_str()).map(str::to_owned)
        {
            *last = before + &words;
        } else if !words.is_empty()
            && let Some(coming) = self.driver.begins()
        {
            // It got its place without any: they were written meanwhile.
            argv.extend(coming.given(&words));
        }
        let amiss = self.driver.begins().map(|coming| coming.amiss().to_owned()).unwrap_or_default();
        self.leaves();
        self.show.leaves(&[amiss.as_str(), placed.warning.as_str()]);
        // Never out of sight with words in it that no agent has.
        let conversation = crate::chat::journal::path(&self.talk.chat).filter(|_| !self.talk.owes());
        place::begun(key);
        if let Some(conversation) = &conversation {
            place::put_by(key, conversation, false);
        }
        let mut command = std::process::Command::new(&placed.program);
        if let Some((name, words)) = argv.split_first() {
            command.arg0(name).args(words);
        }
        let why = executed(command, placed);
        if let Some(conversation) = &conversation {
            place::put_by(key, conversation, true);
        }
        why
    }

    /// Lets go of all that the next program in this Terminal takes.
    fn leaves(&mut self) {
        self.awake(false);
        self.let_go();
        self.raw = None;
    }

    /// Takes it all again, where no other program came to be there.
    fn listens_again(&mut self) {
        if let Ok(listener) = listen(&self.path, true) {
            let _ = self.kq.change(listener.as_raw_fd() as usize, sys::EVFILT_READ, sys::EV_ADD, 0);
            self.listener = listener;
        }
        self.own = identity(&self.path);
        if self.interactive {
            self.raw = sys::RawMode::editor(0).ok();
        }
        let at = self.driver.begins().map(|coming| coming.at().to_owned()).unwrap_or_default();
        self.show.resume(&self.talk.chat, &at);
        self.show.pause(false);
    }

    /// Whose field a waiting message is in: it goes back as it was once that
    /// client is gone (`left_editing`).
    pub(super) fn edits(&mut self, fd: RawFd, who: &Who, request: &J) {
        let id = request.str("id").unwrap_or_default();
        if self.talk.edits(who, id) {
            self.editors.retain(|_, edited| edited != id);
            self.editors.insert(fd, id.to_owned());
        } else if self.editors.get(&fd).is_some_and(|edited| edited == id) {
            self.editors.remove(&fd);
        }
    }

    pub(super) fn left_editing(&mut self, fd: RawFd) {
        if let Some(id) = self.editors.remove(&fd) {
            self.talk.put_back(&id);
        }
    }
}

/// Runs `command` in the place of this program, in the folder and with the
/// environment that `placed` says. Returns only with why it did not.
fn executed(mut command: std::process::Command, placed: &Placed) -> String {
    command.current_dir(&placed.folder).env_clear().envs(placed.env.iter().filter_map(|said| said.split_once('=')));
    command.exec().to_string()
}

/// Words too long to start a program with, as the file they are in.
fn in_a_file(words: &str) -> Option<String> {
    let path = crate::uploads::written("message.md", words).ok()?;
    Some(format!("What to do is in this file.{}", path_words(&J::obj().with("path", path.display().to_string()))))
}
