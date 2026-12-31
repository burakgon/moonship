//! A Stop that Claude Code does not hear. It is told so after ten seconds
//! (`chat::talk`), with what more can be done: Esc goes in once more, Moonship's
//! mod ends the turn, where it is there, and where neither helps the program is
//! ended and the same conversation opens again in its Terminal, as of one that
//! slept. What it had at work in the background ends with it, and the chat names
//! that; what stood unsent in its prompt comes back there.
use super::*;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// How long Esc and the mod have before the program is ended.
const HEARS: Duration = Duration::from_secs(2);
/// How often it is seen what became of ending it.
const LOOKS: Duration = Duration::from_millis(100);

/// How far a Stop is that takes whatever it needs.
#[derive(Debug, Default)]
pub(super) enum Hard {
    #[default]
    No,
    /// Esc and the mod were asked then.
    Asked(Instant),
    /// Its program is being ended, and then woken; or why it is not.
    Ends(Receiver<Result<(), String>>),
    /// It was ended, which the Core has yet to tell.
    Ended,
}

impl Hard {
    /// When it is looked at next.
    pub(super) fn wake(&self) -> Option<Instant> {
        match self {
            Hard::No | Hard::Ended => None,
            Hard::Asked(at) => Some(*at + HEARS),
            Hard::Ends(_) => Some(Instant::now() + LOOKS),
        }
    }
}

/// Has the program in Terminal `terminal` ended and started again in its
/// conversation, on the side: its conversation is kept first, which is read as
/// a whole.
fn ends(terminal: u32) -> Receiver<Result<(), String>> {
    let (tell, came) = channel();
    std::thread::spawn(move || {
        let mut core = crate::cli::local_connection(false).ok().flatten().ok_or_else(|| "Moonship could not be reached. Try again.".to_owned());
        let _ = tell.send(core.as_mut().map_err(|why| why.clone()).and_then(|core| crate::asleep::again(core, terminal)));
    });
    came
}

impl Follow {
    /// Whether its program can be ended and come back: not where the
    /// conversation goes on in the background, which would go on there.
    pub(super) fn may_end(&self) -> bool {
        !self.behind && !self.told.session.is_empty()
    }

    /// Stops Claude Code, whatever that takes.
    pub(super) fn stops_hard(&mut self, now: Instant) -> Result<(), String> {
        if !self.works() || !matches!(self.hard, Hard::No) {
            return Ok(());
        }
        // One that is stopped itself, or behind another program, takes no key
        // and is ended all the same.
        let _ = self.write(b"\x1b");
        if self.line.can("abort") {
            self.line.ask(J::obj().with("do", "abort"), HEARS);
        }
        (self.stopped, self.pressed) = (self.reader.turn(), Some(now));
        self.hard = Hard::Asked(now);
        Ok(())
    }

    /// Looks what became of it.
    pub(super) fn stopping_hard(&mut self, now: Instant) {
        match &self.hard {
            Hard::No | Hard::Ended => {}
            Hard::Asked(_) if !self.works() => self.hard = Hard::No,
            Hard::Asked(at) if now < *at + HEARS => {}
            Hard::Asked(_) => self.hard = Hard::Ends(ends(self.watch.terminal)),
            // That it sleeps is heard as of any other.
            Hard::Ends(came) => match came.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Ok(())) => self.hard = Hard::Ended,
                Err(TryRecvError::Disconnected) => self.hard = Hard::No,
                Ok(Err(why)) => {
                    self.hard = Hard::No;
                    self.notes += 1;
                    self.says(&format!("hard-{}-{}", std::process::id(), self.notes), "warn", &format!("Claude Code could not be ended. {why}"));
                }
            },
        }
    }

    /// Whether its program is being ended for a Stop, or was right now.
    pub(super) fn is_ending(&self) -> bool {
        matches!(self.hard, Hard::Ends(_) | Hard::Ended)
    }

    /// Its program is gone, and was ended for that: what it had at work is
    /// told, and what stood in its prompt goes back there once it can.
    pub(super) fn ended_hard(&mut self) -> bool {
        if matches!(std::mem::take(&mut self.hard), Hard::No) {
            return false;
        }
        self.reader.finish("stopped");
        self.reader.loses("");
        self.keeps_draft();
        self.came_back = true;
        true
    }

    /// The conversation is open again after that: the chat says so.
    pub(super) fn says_it_came_back(&mut self) {
        if std::mem::take(&mut self.came_back) {
            self.notes += 1;
            self.says(&format!("back-{}-{}", std::process::id(), self.notes), "plain", "Claude Code did not hear Stop, so it was ended and this conversation opened again.");
        }
    }

    pub(super) fn says(&mut self, id: &str, tone: &str, text: &str) {
        let note = J::obj().with("id", format!("note-{id}")).with("kind", "note").with("tone", tone).with("text", text);
        self.stands(&note);
        self.events.push(Event::Set(note));
    }

    /// Stops the work of `step` alone, which goes on in the background: by the
    /// mod, for Claude Code has no key for one of them.
    pub(super) fn stops_one(&mut self, step: &str) -> Result<(), String> {
        const NONE: &str = "It has ended already, or cannot be stopped alone.";
        let task = self.reader.task_of(step).ok_or(NONE)?.to_owned();
        let asked = self.line.can("stop").then(|| self.line.ask(J::obj().with("do", "stop").with("task", task), HEARS)).flatten().ok_or(NONE)?;
        let came = self.line.answer_to(asked, HEARS);
        // What else came meanwhile.
        self.mod_said(Instant::now());
        came.ok_or("Claude Code did not answer. Try again.")?.map_err(|_| NONE)?;
        // Of what is stopped so its record says nothing.
        self.reader.stopped_one(step, now_ms());
        self.tell();
        Ok(())
    }

    /// `item` as it is told: a step whose work goes on in the background says
    /// that it can be stopped alone, where it can.
    pub(super) fn can_stop(&self, item: J) -> J {
        let alone = item.flag("background") && item.str("state") == Some("doing") && self.line.can("stop") && item.str("id").is_some_and(|id| self.reader.task_of(id).is_some());
        if alone { item.with("stop", true) } else { item }
    }

    /// The mod came or went: what goes on in the background is told anew.
    pub(super) fn may_stop_now(&mut self) {
        let behind: Vec<_> = self.reader.behind().into_iter().map(|item| Event::Set(self.can_stop(item))).collect();
        self.events.extend(behind);
    }
}

#[cfg(test)]
mod tests {
    use super::super::chosen::tests::follow;
    use super::*;

    /// At rest there is nothing to stop, and one that ends its turn meanwhile
    /// is not ended for it.
    #[test]
    fn it_is_ended_only_where_neither_the_key_nor_the_mod_is_heard() {
        let (mut reader, now) = (follow(), Instant::now());
        reader.told.status = "idle".into();
        reader.stops_hard(now).unwrap();
        assert!(matches!(reader.hard, Hard::No) && reader.may_end());
        reader.told.status = "working".into();
        reader.stops_hard(now).unwrap();
        reader.stopping_hard(now + HEARS / 2);
        assert!(matches!(reader.hard, Hard::Asked(at) if at == now));
        assert_eq!(reader.hard.wake(), Some(now + HEARS));
        reader.told.status = "idle".into();
        reader.stopping_hard(now + HEARS);
        assert!(matches!(reader.hard, Hard::No));
        // One that goes on in the background would go on there.
        reader.behind = true;
        assert!(!reader.may_end());
    }

    /// As it falls asleep by itself or for its person nothing is said of it,
    /// and why it could not be ended is.
    #[test]
    fn that_it_was_ended_is_said_once_it_is_back() {
        let mut reader = follow();
        let notes = |reader: &mut Follow| reader.events().iter().filter_map(|event| if let Event::Set(item) = event { item.str("text").map(str::to_owned) } else { None }).collect::<Vec<_>>();
        assert!(!reader.ended_hard() && !reader.comes_back());
        reader.says_it_came_back();
        assert!(notes(&mut reader).is_empty());
        reader.hard = Hard::Asked(Instant::now());
        assert!(reader.ended_hard() && reader.comes_back() && matches!(reader.hard, Hard::No));
        reader.says_it_came_back();
        assert_eq!(notes(&mut reader), ["Claude Code did not hear Stop, so it was ended and this conversation opened again."]);
        assert!(!reader.comes_back());
        // Back before anybody saw it gone, it says the same.
        let (tell, came) = channel();
        tell.send(Ok(())).unwrap();
        drop(tell);
        reader.hard = Hard::Ends(came);
        reader.stopping_hard(Instant::now());
        reader.stopping_hard(Instant::now());
        reader.moved(&Told { pid: reader.told.pid - 1, ..reader.told.clone() });
        reader.says_it_came_back();
        assert_eq!(notes(&mut reader), ["Claude Code did not hear Stop, so it was ended and this conversation opened again."]);
        assert!(!reader.comes_back() && matches!(reader.hard, Hard::No));
        let (tell, came) = channel();
        tell.send(Err("It has begun to work.".to_owned())).unwrap();
        reader.hard = Hard::Ends(came);
        reader.stopping_hard(Instant::now());
        assert_eq!(notes(&mut reader), ["Claude Code could not be ended. It has begun to work."]);
        assert!(matches!(reader.hard, Hard::No));
    }
}
