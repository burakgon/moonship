//! What a client asks of a conversation that goes on in its Terminal, and
//! the agent's own program there does ([`Driver::open`]): back to before a
//! message, that undone, a new conversation.
//!
//! In the order of a chat with a program of its own: the files first, then
//! the conversation; where that does not come, the files are put back.
//! Before anything changes, the way back is on the disk (`went`): this
//! program may end at any step, and the next one that reads the
//! conversation says where it stopped. The answer goes to whoever asked, if
//! it is still there; a phone that left finds the note.

use super::files::{Kept, Over};
use super::takeback::{Later, Pending};
use super::*;
use crate::chat::drive::open::{self, Open, Refusal};
use crate::chat::drive::{ELSEWHERE, Event};
use crate::chat::several::{self, Backs};
use crate::chat::talk::{Back, Files, NO_FILES, STAYED};
use crate::chat::went::{self, Found, Went};

/// How much longer it is waited for than the driver's own limit: that says
/// by itself what became of it.
const LONGER: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub(super) enum What {
    /// Before a message, with what taking the files back did, where it was
    /// asked.
    Back(Back, Option<Files>),
    /// The conversation before, with what bringing the files back did.
    Undo(Option<Backs>),
    New,
}

#[derive(Debug)]
struct Asked {
    fd: RawFd,
    key: String,
    what: What,
    until: Instant,
}

/// What the program keeps of it.
#[derive(Debug, Default)]
pub(super) struct Opens {
    /// What the agent's program is asked to show.
    asked: Option<Asked>,
    /// The going back under way, or the one that Undo undoes.
    went: Option<Went>,
    /// While one is under way: the one before it, which Undo undoes again
    /// if this does not come to be.
    first: Option<Option<Went>>,
    /// The one that did not come in time last: the program may open its copy
    /// yet.
    late: Option<Went>,
    /// The Terminal shows another conversation, at nobody's word here: what
    /// is kept of that one is looked for.
    look: bool,
    /// It came to while files were taken back for the one before it.
    elsewhere: bool,
    /// What the driver tells now has turns behind it that ended: another
    /// conversation that it goes to was there before.
    known: bool,
}

impl Opens {
    pub(super) fn wake(&self) -> Option<Instant> {
        self.asked.as_ref().map(|asked| asked.until)
    }

    pub(super) fn busy(&self) -> bool {
        self.asked.is_some()
    }

    /// Whether what goes on was asked with `key`: whoever asks with it now is
    /// answered once it is over.
    pub(super) fn again(&mut self, key: &str, fd: RawFd) -> bool {
        self.asked.as_mut().filter(|asked| asked.key == key).map(|asked| asked.fd = fd).is_some()
    }

    /// The client at `fd` is gone, and its number may be another's next.
    pub(super) fn left(&mut self, fd: RawFd) {
        if let Some(asked) = self.asked.as_mut().filter(|asked| asked.fd == fd) {
            asked.fd = -1;
        }
    }
}

impl Host {
    /// The agent, as what is kept of it is named, and as a person reads it.
    fn agent(&self) -> (String, String) {
        let of = |key: &str| self.talk.head.str(key).unwrap_or_default().to_owned();
        (of("agent"), of("name"))
    }

    /// Back to before message `id`, the files too where `files`: in `all`
    /// repositories of the project, or in the first alone.
    pub(super) fn back_there(&mut self, fd: RawFd, key: &str, id: &str, files: bool, all: bool) -> Result<(), Refusal> {
        let back = self.talk.back_to(id, self.driver.as_ref())?;
        // The turn it began, the first of those that go.
        let told = self.talk.times_there();
        let first = told.turns.iter().position(|turn| back.gone.contains(&turn.id));
        let goes = match (files, first, back.files(all)) {
            (false, ..) => None,
            (true, Some(first), Ok((ways, stay))) => Some((first, ways, stay)),
            _ => {
                let turn = first.and_then(|first| self.talk.item(&told.turns[first].id));
                let why = turn.and_then(|turn| {
                    let told = turn.get("checkpoint")?;
                    Some(several::not_back(told, told.str("why")?))
                });
                return Err(why.unwrap_or_else(|| NO_FILES.to_owned()).into());
            }
        };
        self.driver.may_open(&before(&back))?;
        let from = self.driver.conversation().ok_or(ELSEWHERE)?;
        let last = self.opens.went.clone().map(|went| Box::new(Went { first: None, ..went }));
        let went = Went { from: from.clone(), to: None, message: back.message.clone(), previous: back.previous.clone(), files: Vec::new(), first: last };
        let agent = self.agent().0;
        went.begins(&agent).map_err(|why| format!("The way back could not be kept, so nothing was changed ({why})."))?;
        self.opens.first = Some(self.opens.went.replace(went.clone()));
        self.changes("back");
        let Some((first, ways, stay)) = goes else {
            self.open_there(fd, key, What::Back(back, None));
            return Ok(());
        };
        // Which checkpoints have the files as they are and as they will be
        // is kept before one of them changes: whoever finds this cut short
        // puts them back.
        let kept = Kept(Box::new(move |files| Went { files, ..went }.begins(&agent)));
        let (check, own) = (self.no_other_agent(&ways), ways[0].place == back.ways[0].place);
        if let Some(there) = self.taking.there.as_mut() {
            there.over(Over { key: key.to_owned(), session: from, told, first, ways, what: format!("files as they were before going back to {id}"), check, kept });
        }
        self.taking.later = Some(Later { fd, key: key.to_owned(), what: Pending::Back { back, first: own, stay } });
        Ok(())
    }

    /// The going back undone: the files first, where they had gone back.
    pub(super) fn undo_there(&mut self, fd: RawFd, key: &str) -> Result<(), Refusal> {
        let went = self.opens.went.clone().filter(|_| self.talk.rewound().is_some()).ok_or(open::TOO_LATE)?;
        self.talk.at_rest()?;
        if !went.files.is_empty() && !self.taking.keeps() {
            return Err("This conversation keeps no checkpoints.".into());
        }
        self.driver.may_open(&Open::Again { session: went.from.clone() })?;
        self.changes("undo");
        if went.files.is_empty() {
            self.open_there(fd, key, What::Undo(None));
            return Ok(());
        }
        let ways = went.again();
        let check = self.no_other_agent(&ways);
        if let Some(there) = self.taking.there.as_mut() {
            there.undo(key, &went.from, ways, "files as they were before an undo", check);
        }
        self.taking.later = Some(Later { fd, key: key.to_owned(), what: Pending::Undo });
        Ok(())
    }

    /// A new conversation.
    pub(super) fn new_there(&mut self, fd: RawFd, key: &str) -> Result<(), Refusal> {
        self.talk.at_rest()?;
        self.driver.may_open(&Open::New)?;
        self.changes("new");
        self.open_there(fd, key, What::New);
        Ok(())
    }

    /// A new conversation that begins with the message of `request`. Both the
    /// line and the message are in the chat from now on, which goes once the
    /// new one is there.
    pub(super) fn anew_there(&mut self, fd: RawFd, key: &str, who: &Who, request: &J) -> Result<(), Refusal> {
        self.talk.may_begin(who, request)?;
        self.driver.may_open(&Open::New)?;
        self.changes("new");
        if let Err(why) = self.talk.anew_waits(who, key, request, self.driver.as_mut()) {
            self.changed(Err(STAYED));
            return Err(why.into());
        }
        self.open_there(fd, key, What::New);
        Ok(())
    }

    /// Something else is to be shown there: what is sent waits for it, and
    /// every client is told what goes on.
    fn changes(&mut self, going: &str) {
        self.wait_for_it();
        self.talk.apply(Event::State(J::obj().with("going", going)), self.driver.as_mut());
    }

    /// Whether the Terminal no longer shows the conversation that files were
    /// taken back for, or a chat begins there.
    fn elsewhere(&self) -> bool {
        self.opens.elsewhere || self.yielded || self.driver.over()
    }

    /// Asks the agent's program for it, the files done: over with `opened`.
    /// It is asked nothing once it shows another one.
    pub(super) fn open_there(&mut self, fd: RawFd, key: &str, what: What) {
        let open = match &what {
            What::Back(back, _) => before(back),
            What::Undo(_) => Open::Again { session: self.opens.went.as_ref().map(|went| went.from.clone()).unwrap_or_default() },
            What::New => Open::New,
        };
        let asked = Asked { fd, key: key.to_owned(), what, until: Instant::now() + open::MOST + LONGER };
        if self.elsewhere() {
            return self.stays(asked, ELSEWHERE.into());
        }
        if let What::Undo(Some(_)) = &asked.what
            && let Some(went) = &self.opens.went
        {
            // The files are there again by now, for whoever reads the copy
            // next.
            let _ = Went { files: Vec::new(), ..went.clone() }.there(&self.agent().0);
        }
        self.opens.asked = Some(asked);
        if let Err(refusal) = self.driver.open(open) {
            return self.opened(Err(refusal));
        }
        // The copy it made is kept before its next turn, in which the
        // program is asked for it.
        for event in self.driver.events() {
            self.hear(event);
        }
    }

    /// The copy of a going back is made: kept under its name too, before the
    /// agent's program is asked to open it.
    fn copied_there(&mut self, session: String) {
        let agent = self.agent().0;
        if let Some(Asked { what: What::Back(_, files), .. }) = &self.opens.asked
            && let Some(went) = self.opens.went.as_mut()
        {
            went.to = Some(session);
            went.files = files.as_ref().map(Files::trees).unwrap_or_default();
            // Not kept: a reader of the copy would not know of it, and this
            // one does.
            let _ = went.begins(&agent).and_then(|()| went.copied(&agent));
        }
    }

    /// The agent's program shows what was asked, or what it showed before.
    fn opened(&mut self, result: Result<String, Refusal>) {
        let Some(asked) = self.opens.asked.take() else { return };
        let session = match result {
            Ok(session) => session,
            Err(refusal) => return self.stays(asked, refusal),
        };
        let agent = self.agent().0;
        if self.talk.head.str("session") != Some(&session) {
            self.talk.apply(Event::Session(session.clone()), self.driver.as_mut());
        }
        let answer = match asked.what {
            What::Back(back, files) => {
                if let Some(went) = self.opens.went.as_mut() {
                    went.to = Some(session.clone());
                    went.files = files.as_ref().map(Files::trees).unwrap_or_default();
                    let _ = went.there(&agent);
                }
                let answer = self.talk.went_there(&back, files.as_ref(), &session);
                if let Some(from) = self.opens.went.as_ref().map(|went| went.from.clone()) {
                    self.files_go_on(&from);
                }
                answer
            }
            What::Undo(files) => {
                if let Some(went) = self.opens.went.take() {
                    went.over(&agent);
                    crate::chat::left::undone(&agent, &went.from, went.to.as_deref());
                }
                self.talk.undid_there(files.map(|files| files.joined(&[])).as_ref());
                J::obj().with("session", session)
            }
            What::New => {
                self.opens.went = None;
                let message = self.talk.another_began(&session, false);
                let answer = J::obj().with("session", session);
                message.into_iter().fold(answer, |answer, id| answer.with("id", id))
            }
        };
        self.opens.first = None;
        self.changed(Ok(()));
        self.answer_there(asked.fd, &asked.key, Ok(answer));
    }

    /// It shows what it showed before, for `refusal`: the files are put back
    /// first where they had changed, each where it still is as that left it,
    /// then it is said.
    fn stays(&mut self, asked: Asked, refusal: Refusal) {
        let changed = match &asked.what {
            What::Back(_, Some(files)) => Some((files.backs.again(), "going back")),
            What::Undo(Some(backs)) => Some((backs.again(), "undo")),
            _ => None,
        };
        if let Some((ways, by)) = changed
            && let Some(from) = self.opens.went.as_ref().map(|went| went.from.clone())
            && let Some(there) = self.taking.there.as_mut()
        {
            let mend = format!("{}-mend", asked.key);
            there.undo(&mend, &from, ways, "files put back as the conversation stayed as it was", None);
            self.taking.later = Some(Later { fd: asked.fd, key: mend, what: Pending::Mend { key: asked.key, why: refusal, by } });
            return;
        }
        // The message a new one was to begin with is given back to whoever
        // sent it, if they are still there.
        self.talk.anew_stays(asked.fd >= 0);
        self.stayed();
        self.answer_there(asked.fd, &asked.key, Err(refusal));
    }

    /// Nothing changed in the end: what was kept for it goes, and what Undo
    /// undid before it, it undoes again. In a conversation that is no longer
    /// shown it does once that is, for which it stays on the disk.
    pub(super) fn stayed(&mut self) {
        let why = if self.elsewhere() { ELSEWHERE } else { STAYED };
        if let Some(first) = self.opens.first.take() {
            let agent = self.agent().0;
            if let Some(went) = std::mem::replace(&mut self.opens.went, first) {
                went.late(&agent);
                self.opens.late = Some(Went { files: Vec::new(), ..went });
            }
        }
        if let Some(went) = &self.opens.went {
            let _ = went.there(&self.agent().0);
        }
        if std::mem::take(&mut self.opens.elsewhere) {
            self.opens.went = None;
        }
        self.changed(Err(why));
    }

    /// It is over: what was sent meanwhile goes, once its files are kept as
    /// before any message, or is not sent where the conversation it was
    /// meant for did not come, and says why.
    pub(super) fn changed(&mut self, came: Result<(), &str>) {
        self.talk.apply(Event::State(J::obj().with("going", J::Null)), self.driver.as_mut());
        if self.talk.changed(came) {
            self.taking.ahead(&mut self.talk);
            if !self.talk.gate {
                self.talk.open_gate(self.driver.as_mut());
            }
        }
        if self.opens.look {
            self.look_there();
        }
    }

    pub(super) fn answer_there(&mut self, fd: RawFd, key: &str, result: Result<J, Refusal>) {
        let line = self.answered(key, result);
        self.taking.due.push((fd, line));
    }

    /// All that the driver told at once.
    pub(super) fn hear_all(&mut self, events: Vec<Event>) {
        let ended = |event: &Event| matches!(event, Event::Set(item) if item.str("kind") == Some("turn") && item.get("end").is_some());
        let last = events.iter().rposition(ended);
        for (at, event) in events.into_iter().enumerate() {
            self.opens.known = last.is_some_and(|last| last > at);
            self.hear(event);
        }
    }

    /// What the driver told, of which the conversation its Terminal shows is
    /// this program's to follow, the rest the conversation's.
    pub(super) fn hear(&mut self, event: Event) {
        match event {
            Event::Copied(session) => self.copied_there(session),
            Event::Opened(result) => self.opened(result),
            // Another one, and nobody here asked for it: typed there. Files
            // that are taken back meanwhile are the one before's, and are
            // put back by what is kept of it.
            Event::Session(session) if self.driver.follows() && self.opens.asked.is_none() && self.talk.head.str("session").is_some_and(|was| !was.is_empty() && was != session) => {
                self.talk.apply(Event::Session(session.clone()), self.driver.as_mut());
                if self.came_late(&session) {
                    return;
                }
                if self.taking.busy() {
                    self.opens.elsewhere = true;
                } else {
                    self.opens.went = None;
                }
                self.opens.look = true;
                self.talk.another_began(&session, self.opens.known);
            }
            event => self.talk.apply(event, self.driver.as_mut()),
        }
    }

    /// Whether conversation `session`, shown at nobody's word now, is the
    /// copy of a going back that was given up: it came after all, and is
    /// undone as any other.
    fn came_late(&mut self, session: &str) -> bool {
        let late = self.opens.late.take().filter(|went| went.to.as_deref() == Some(session) && !self.taking.busy());
        let Some(went) = late else { return false };
        let Ok(back) = self.talk.back_to(went.message.str("id").unwrap_or_default(), self.driver.as_ref()) else { return false };
        let _ = went.there(&self.agent().0);
        self.talk.went_there(&back, None, session);
        self.files_go_on(&went.from);
        self.opens.went = Some(went);
        true
    }

    /// After what the driver told was taken in: a message that went makes a
    /// going back final, typed in the Terminal too.
    pub(super) fn heard(&mut self) {
        if self.opens.look && !self.taking.busy() {
            self.look_there();
        }
        if self.opens.asked.is_none() && !self.taking.busy() && self.opens.went.is_some() && (self.talk.rewound().is_none() || self.talk.followed()) {
            self.talk.settle_back();
            if let Some(went) = self.opens.went.take() {
                went.over(&self.agent().0);
            }
        }
    }

    /// The driver said nothing of it in all this time.
    pub(super) fn late_there(&mut self, now: Instant) {
        let Some(asked) = self.opens.asked.as_ref().filter(|asked| now >= asked.until) else { return };
        let name = self.agent().1;
        let refusal = match asked.what {
            What::Back(..) => open::not_back(&name),
            What::Undo(_) => open::not_undone(&name),
            What::New => open::in_the_terminal(),
        };
        self.opened(Err(refusal));
    }

    /// What is kept of the conversation the Terminal shows, as it begins to
    /// be read here: gone back in, with Undo, or cut short in that.
    pub(super) fn look_there(&mut self) {
        if !self.driver.opens() || self.opens.asked.is_some() || self.taking.busy() {
            return;
        }
        self.opens.look = false;
        let Some(session) = self.driver.conversation() else { return };
        let agent = self.agent().0;
        match went::found(&agent, &session, self.driver.went_back()) {
            None => {}
            // Something was typed there while nobody read it.
            Some(Found::There(went)) if self.talk.followed_by_more(went.previous.as_deref()) => went.over(&agent),
            Some(Found::There(went)) => {
                let files = Files::kept(&went.files, self.talk.head.str("folder").unwrap_or_default());
                self.talk.note_of_back(&went.message, files.as_ref());
                // The one it went back in is not one cut short.
                let _ = went.there(&agent);
                self.files_go_on(&went.from);
                self.opens.went = Some(went);
            }
            Some(Found::Cut(went)) => {
                if went.files.is_empty() {
                    return self.cut_there(&went, None);
                }
                let ways = went.again();
                let check = self.no_other_agent(&ways);
                let Some(there) = self.taking.there.as_mut() else {
                    return self.cut_there(&went, Some(Err("their checkpoints are not kept here.")));
                };
                // Each where it is still as the going back left it.
                let key = format!("cut-{session}");
                there.undo(&key, &went.from, ways, "files as a going back cut short left them", check);
                self.taking.later = Some(Later { fd: -1, key, what: Pending::Cut(went) });
                self.talk.changes();
            }
        }
    }

    /// The files of a going back cut short are put back, or not, for why.
    pub(super) fn put_right(&mut self, went: &Went, result: &Result<Backs, String>) {
        let came = if self.elsewhere() { Err(ELSEWHERE) } else { Ok(()) };
        self.opens.elsewhere = false;
        let all = result.as_ref().map(|files| files.joined(&[]));
        self.cut_there(went, Some(all.as_ref().map_err(|why| why.as_str())));
        self.changed(came);
    }

    /// A going back was cut short, and it is said what became of its files:
    /// the one before it can be undone again, if there was one.
    fn cut_there(&mut self, went: &Went, files: Option<Result<&crate::chat::checkpoint::Restored, &str>>) {
        went.cut(&self.agent().0);
        self.talk.cut_short(files);
        if went.first.is_some() {
            self.look_there();
        }
    }
}

/// What the agent's program is asked for a going back.
fn before(back: &Back) -> Open {
    Open::Before { message: back.message.clone(), previous: back.previous.clone() }
}

#[cfg(test)]
pub(super) mod tests;
