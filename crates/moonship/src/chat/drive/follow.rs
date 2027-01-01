//! A conversation that goes on in a Terminal, shown as a chat without
//! stopping it: Claude Code's own program runs there as it did; this reads
//! the conversation from Claude's transcript as it grows, and the
//! Terminal's Status from the Core. Stop is one Esc into the Terminal, and
//! where that is not heard its program ends and comes back (`hard`); a message
//! is pasted into its prompt, as a person would, once what is typed there is
//! put aside, or written there by Moonship's mod (`fills`); an
//! approval is answered with the number of its answer on the screen. A
//! model, how hard it thinks, a mode and Compact are chosen there with the
//! keys a person has for them (`chosen`), and another conversation is opened
//! there the same way (`shows`); Moonship's mod does those two without a
//! key, where the person has it there (`line`), and tells what fills the
//! context. Nothing of it is kept: it ends a minute
//! after its last client, or once the Terminal, its conversation or its
//! program is gone, or the Terminal shows another, which has a follower of
//! its own.
use super::asks::{self, Asks};
use super::asleep::FELL_ASLEEP;
use super::goal;
use super::prompt::{self, Menu};
use super::transcript::{Transcript, unmarked};
use super::watch::{BEHIND, CLOSED, Fault, HELD_MOST, OUT_OF_REACH, SEEN, Told, Watch, Wrote, not_sent, worked};
use super::{Driver, ELSEWHERE, Event, Message, Withdrawn, closed};
use crate::chat::js::{J, now_ms};
use crate::chat::talk::now::WROTE;
use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod allows;
mod asked;
mod chosen;
mod fills;
pub mod goes;
mod hard;
pub(super) mod inside;
mod kept;
mod left;
pub mod line;
mod measured;
mod raced;
mod recalls;
mod rests;
mod retried;
pub mod sends;
pub mod served;
mod shows;
pub use shows::untouched;
mod typed;
mod way;

/// Of a long conversation, how much of its end keeps the steps' outputs
/// and diffs.
const KEPT: u64 = 16 << 20;
/// The most read of the transcript at once.
const CHUNK: usize = 4 << 20;
/// How often the screen is looked at while a message is typed.
const STEP: Duration = Duration::from_millis(50);
/// How often a screen that is half drawn is looked at again, and how far
/// apart: a frame is whole within a thousandth of a second or two.
const DRAWS: u32 = 4;
const DRAW: Duration = Duration::from_millis(5);
/// How long Claude Code may take to put what is typed aside, and to show a
/// paste.
const SHOWS: Duration = Duration::from_secs(2);
/// How long it may take to show a paste with files: it reads the pictures
/// among them first.
const READS: Duration = Duration::from_secs(15);
/// How long a message may stay in the prompt after its Return before it is
/// told unsure.
const LANDS: Duration = Duration::from_secs(20);
/// How long what a message opened in the Terminal in place of its prompt
/// may stand before the chat tells of it.
const DRAWN: Duration = Duration::from_millis(1500);

/// How long the card of a question waits for its dialog: Claude Code draws
/// it right after its Status tells of it.
const HELD: Duration = Duration::from_millis(600);

/// A client's message on its way into the Terminal.
#[derive(Debug)]
struct Out {
    id: String,
    key: String,
    text: String,
    files: Vec<J>,
    /// What is pasted: the text, and the files' paths.
    words: String,
    /// How they go in by the mod.
    fill: fills::Fill,
    step: Step,
    /// When the step is looked at next, and until when it may take.
    at: Instant,
    until: Instant,
    /// Why it waits, as the client was told: Claude Code is stopped, or
    /// behind another program; and since when.
    behind: Option<(String, Instant)>,
}


#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    /// Held while the Terminal asks something.
    Waits,
    /// The Terminal's gate is shut for it: what stands in the prompt is
    /// looked at.
    Looks,
    /// The mod writes it there.
    Fills,
    /// What was typed there is being put aside.
    Stashes,
    /// Pasted, or written there; Return once the prompt shows it.
    Pastes,
    /// Return pressed: the transcript tells when Claude has it.
    Lands,
    /// Over, and told of: what stood in the prompt before it goes back.
    Returns,
}

#[derive(Debug)]
pub struct Follow {
    watch: Watch,
    told: Told,
    /// The sessions it has followed: another one after each `/clear`.
    served: Vec<String>,
    /// The transcript, its identity, and how far it is read.
    path: Option<PathBuf>,
    file: Option<u64>,
    read: u64,
    partial: Vec<u8>,
    /// Whether it was begun again as a copy of the one it was, in another
    /// folder. And where it is that or runs in the background, whether
    /// something was said there: until then it is read in the transcript of
    /// the one it was left from. And those that are read after this one, up to
    /// its own.
    went_on: bool,
    begun: bool,
    then: VecDeque<PathBuf>,
    reader: Transcript,
    events: Vec<Event>,
    over: bool,
    /// The turn one Esc was pressed in: never a second; and the last sign of
    /// work in the one that runs.
    stopped: Option<String>,
    /// When Esc was pressed for that; how far a Stop is that takes more than
    /// that; and whether its program was ended by one, and has the
    /// conversation again since.
    pressed: Option<Instant>,
    hard: hard::Hard,
    came_back: bool,
    /// When the mod said last that a turn runs, and how many reports of the
    /// Status there had been by then.
    runs: Option<(u64, f64)>,
    worked: Option<rests::Worked>,
    /// The card of what the Terminal asks, while it asks; those of what the
    /// mod says is asked; and what it says leave is asked for.
    card: Option<J>,
    asked: u32,
    raced: raced::Raced,
    allows: allows::Allows,
    state: J,
    out: VecDeque<Out>,
    /// The answers of what the Terminal asks, as its screen showed them
    /// for the card, and until when they are looked for.
    menu: Option<Menu>,
    looking: Option<Instant>,
    /// The Status report the ask came with: one ask is told from the next
    /// by it, or by a new question on the screen; kept once a client
    /// answered, until it asks no more.
    asking: Option<u64>,
    /// What Claude Code asks with a dialog of its own, as the screen showed
    /// it last; which of several questions clients answered; and until when
    /// the card waits for the dialog.
    shown: Option<Asks>,
    answered: Vec<usize>,
    held: Option<Instant>,
    /// The questions asked that are over, as far as the cards tell: their
    /// titles, with the card of one answered in the Terminal, whose answer
    /// the transcript tells once all are answered.
    ended: Vec<(String, Option<J>)>,
    /// The plan its card came with, whole, as its file had it.
    planned: Option<String>,
    /// The Terminal's gate is shut for an answer that goes in.
    alone: bool,
    /// What a client said to change in a plan: the transcript has it, too.
    change: Option<String>,
    lands: Duration,
    /// Those that left the prompt and that Claude Code tells nothing of yet,
    /// each since when; and what stood in the prompt and is not back there.
    unheard: Vec<(String, Instant)>,
    back: fills::Back,
    /// A message was taken: by then the prompt is back, or Claude Code works
    /// or asks, else it shows something of its own there.
    drawn: Option<Instant>,
    notes: u32,
    /// What clients chose, and what there is to choose.
    chosen: chosen::Chosen,
    /// The conversation Claude Code is to show, asked for from here; the one
    /// it was asked for last, until the Core tells of it; and what is read of
    /// that one, while it is read in silence.
    going: Option<shows::Going>,
    opened: Option<shows::Opened>,
    /// When the conversation that is read took another's place, from here or
    /// there.
    came: Option<Instant>,
    quiet: Option<super::transcript::Ended>,
    /// The copy that a going back from here opened last, and those that may
    /// be opened yet.
    copied: Option<shows::Copied>,
    late: Vec<shows::Late>,
    /// What its sub-agents do, while somebody looks.
    inside: inside::Inside,
    /// What the commands print that run now, and those of them that run for a
    /// sub-agent whose conversation is open.
    live: super::live::Live,
    beside: Vec<super::live::Runs>,
    /// The line to Moonship's mod in this Claude Code, and what it measured.
    line: line::Line,
    servers: served::Served,
    measured: measured::Measured,
    /// Which try at an answer it is, where it asks again.
    retried: retried::Retried,
    /// What stands in its prompt and was not sent; and what waits in its
    /// queue and is taken back.
    left: left::Left,
    recalls: recalls::Recalls,
    /// The version of this Claude Code, where it says, when it began, in
    /// microseconds since 1970, and whether it runs in the background, where
    /// another program shows it in the Terminal.
    version: Option<crate::update::Version>,
    began: u64,
    behind: bool,
}

impl Follow {
    /// The conversation the Core `told` of: `read` reads it.
    pub fn new(watch: Watch, told: Told) -> Follow {
        let pid = told.pid;
        let mut follow = Follow {
            watch,
            reader: Transcript::new(&told.folder),
            version: None,
            began: 0,
            behind: false,
            inside: inside::Inside::default(),
            live: Default::default(),
            beside: Vec::new(),
            line: line::Line::new(pid),
            servers: Default::default(),
            measured: measured::Measured::default(),
            retried: retried::Retried::default(),
            left: left::Left::default(),
            recalls: recalls::Recalls::default(),
            told,
            served: Vec::new(),
            path: None,
            file: None,
            read: 0,
            partial: Vec::new(),
            went_on: false,
            begun: false,
            then: VecDeque::new(),
            events: Vec::new(),
            over: false,
            stopped: None,
            pressed: None,
            hard: hard::Hard::default(),
            came_back: false,
            runs: None,
            worked: None,
            card: None,
            asked: 0,
            raced: raced::Raced::default(),
            allows: allows::Allows::default(),
            state: J::obj(),
            out: VecDeque::new(),
            menu: None,
            looking: None,
            asking: None,
            shown: None,
            answered: Vec::new(),
            held: None,
            ended: Vec::new(),
            planned: None,
            alone: false,
            change: None,
            lands: std::env::var("MOONSHIP_FOLLOW_LANDS_MS").ok().and_then(|ms| ms.parse().ok()).map_or(LANDS, Duration::from_millis),
            unheard: Vec::new(),
            back: fills::Back::default(),
            drawn: None,
            notes: 0,
            chosen: chosen::Chosen::default(),
            going: None,
            opened: None,
            came: None,
            quiet: None,
            copied: None,
            late: Vec::new(),
        };
        follow.runs_as(pid);
        follow
    }

    /// Its program ended, and the same conversation opens again in another.
    fn fell_asleep(&mut self) {
        self.grow();
        self.landed(Instant::now());
        // What it left open has ended, too: it does not sleep in a turn, and
        // what went on in the background went with it.
        if !self.ended_hard() {
            self.reader.finish("done");
            self.reader.outlived(f64::INFINITY);
        }
        self.tell();
        self.none_changed(FELL_ASLEEP);
        self.none_shown(FELL_ASLEEP);
        self.none_measured();
        self.none_raced();
        for out in std::mem::take(&mut self.out).into_iter().rev().filter(|out| out.step != Step::Returns) {
            if out.step == Step::Lands { self.unsure(out.id) } else { self.events.push(Event::Unread(out.id)) }
        }
        if let Some(card) = self.card.take() {
            self.events.push(Event::Set(card.with("state", "gone")));
        }
    }

    /// Claude Code runs in process `pid`: what is known of that one.
    fn runs_as(&mut self, pid: i32) {
        self.told.pid = pid;
        self.version = crate::claude::version_of(pid);
        self.began = crate::sys::process(pid).map_or(0, |process| process.started);
        self.behind = crate::claude::session(pid).is_some_and(|session| session.background);
        (self.line, self.measured, self.chosen) = (line::Line::new(pid), measured::Measured::default(), chosen::Chosen::default());
    }

    /// Reads the conversation so far.
    pub fn read(&mut self) {
        let told = std::mem::take(&mut self.told);
        self.heard(told);
        // A turn the transcript leaves open while Claude Code waits has
        // ended. One that was written in just now may have begun since the
        // Core told this: that one ends as any other, once Claude Code rests
        // over it, or its answer would be a turn of its own.
        let may_run = self.told.reports > 0 && rests::just_now(self.reader.last);
        if self.reader.running() && !self.told.works() && !may_run {
            self.reader.finish(self.rested());
            self.tell();
        }
        if self.started_with(&crate::sys::arguments(self.told.pid)) {
            self.tell_state();
        }
    }

    /// How a turn ended that the transcript leaves open, once Claude Code
    /// waits: it was cut off with the program that ran before this one, where
    /// this one did nothing for it.
    fn rested(&self) -> &'static str {
        if self.reader.worked * 1000.0 < self.began as f64 { "unknown" } else { "done" }
    }

    pub fn folder(&self) -> &str {
        &self.told.folder
    }

    /// What the Core told: a new conversation is read from its start, the
    /// Status asks or no longer does.
    fn heard(&mut self, mut told: Told) {
        told.session = self.read_now(&told);
        // Blocked but for a sign-in: it asks the person something.
        let asks = told.status == "blocked" && told.kind != "auth";
        let anew = counted_anew(&self.told, &told, self.asking);
        let was = self.told.clone();
        // A card answered there ends before what came after it is read; one
        // that Stop's Esc refused goes with its turn.
        if !asks {
            (self.asking, self.menu, self.looking, self.shown, self.held) = (None, None, None, None, None);
            self.asked_there();
        }
        if told.session != self.told.session {
            if !self.told.session.is_empty() {
                self.none_raced();
                self.none_to_allow();
                // What the old conversation said last is read before the new one.
                self.grow();
                self.reader.finish("done");
                // Nothing is heard here of what it had in the background.
                self.reader.outlived(f64::INFINITY);
                self.tell();
                self.came = Some(Instant::now());
            }
            // Under a note, where another went before it (`host::opening`).
            self.events.push(Event::Session(told.session.clone()));
            self.told = told;
            self.begins();
        } else {
            self.told = told;
        }
        self.may_be_left(&was, Instant::now());
        self.raced_with(asks);
        self.no_more_to_stop();
        self.grow();
        self.ends_at_rest(Instant::now());
        self.opening_is_no_work();
        if anew {
            self.asking = Some(self.told.reports);
        }
        // The mod told of it before the Status did.
        if asks && self.asking != Some(self.told.reports) && self.is_told_already() {
            self.asking = Some(self.told.reports);
        }
        if asks && self.asking != Some(self.told.reports) {
            self.asked_there();
            self.asking = Some(self.told.reports);
            self.shown = None;
            self.answered.clear();
            self.ended.clear();
            if self.is_raced() {
                self.held = None;
            } else if self.told.kind == "question" || self.told.message == "approve plan" {
                self.held = Some(Instant::now() + HELD);
                // The mod has all of it, where it is there.
                self.line.come(Instant::now());
                self.look();
            } else {
                self.held = None;
                self.ask_card();
            }
        }
        self.tell_state();
    }

    /// The conversation that is told now is read from its start.
    fn begins(&mut self) {
        if !self.served.contains(&self.told.session) {
            self.served.push(self.told.session.clone());
        }
        self.reader = self.reader.anew(&self.told.folder);
        (self.path, self.file, self.read, self.stopped) = (None, None, 0, None);
        (self.went_on, self.begun, self.then) = (false, false, VecDeque::new());
        self.partial.clear();
    }

    /// Whether Claude Code's list of sessions stands in the Terminal, from
    /// which it goes back to this conversation (0.49): its screen tells
    /// nothing of it.
    fn listed(&self) -> bool {
        self.told.kind == crate::wire::LISTED
    }

    /// Whether what the Core `told` is this conversation, which goes on in
    /// another process: left to the background there, under another name, or
    /// begun again by Claude Code's service.
    fn goes_on_as(&self, told: &Told) -> bool {
        let ours = &self.told.session;
        if told.agent != self.told.agent || ours.is_empty() {
            return false;
        }
        let left = || crate::claude::left_from(told.pid, &told.session).as_ref() == Some(ours);
        let says = || self.path.as_deref().and_then(crate::claude::background::goes_on_in).as_ref() == Some(&told.session);
        told.session == *ours || left() || says()
    }

    /// It does, and is the same for whoever has it open: what it said last
    /// where it was is read first, and nothing is read anew.
    fn moved(&mut self, told: &Told) {
        // Ended as it heard no Stop, it runs again before anybody saw it gone.
        if self.is_ending() {
            self.fell_asleep();
        } else {
            self.grow();
            self.none_changed(ELSEWHERE);
            self.none_shown(ELSEWHERE);
            self.none_measured();
            self.none_raced();
        }
        self.none_to_allow();
        let mut chosen = std::mem::take(&mut self.chosen);
        chosen.elsewhere();
        self.runs_as(told.pid);
        self.chosen = chosen;
        if told.session != self.told.session {
            self.told.session.clone_from(&told.session);
            self.served.push(told.session.clone());
            self.begun = false;
            self.events.push(Event::Head(J::obj().with("session", told.session.as_str())));
        }
    }

    /// The open card ends: answered in the Terminal, or gone with the turn
    /// Stop's Esc refused it in.
    fn asked_there(&mut self) {
        if let Some(card) = self.card.take() {
            let ended = if self.stopped.is_some() && self.stopped.as_deref() == card.str("turn") {
                card.with("state", "gone")
            } else {
                card.with("state", "answered").with("answer", J::obj().with("by", "Terminal"))
            };
            if ended.str("of") == Some("choose") {
                self.ended.push((ended.str("title").unwrap_or_default().to_owned(), Some(ended.clone())));
            }
            self.events.push(Event::Set(ended));
        }
    }

    /// What the transcript told goes on to the clients, but for what they
    /// have from the screen already: of questions asked there the cards that
    /// do not know their answer get it.
    fn tell(&mut self) {
        if let Some(quiet) = &mut self.quiet {
            return quiet.take(self.reader.take());
        }
        if let Some(name) = self.reader.called.news() {
            self.events.push(super::called(&name, self.reader.called.person().is_some()));
        }
        for event in self.reader.take() {
            let Event::Set(mut item) = event else {
                self.events.push(event);
                continue;
            };
            if item.str("kind") == Some("ask") {
                if self.raced_told(&item) {
                    continue;
                }
                let mut left = Vec::new();
                for question in item.arr("questions") {
                    let same = |title: &str| asked::plain(title) == asked::plain(question.str("title").unwrap_or_default());
                    let given = item.get("answer").and_then(|a| a.get("answers")).and_then(|a| a.get(question.str("id").unwrap_or_default())).cloned().unwrap_or_default();
                    let mut told = false;
                    for (_, card) in self.ended.iter_mut().filter(|(title, _)| same(title)) {
                        told = true;
                        if let Some(card) = card.take() {
                            let answer = card.get("answer").cloned().unwrap_or_default().with("answers", J::obj().with("q1", given.clone()));
                            self.events.push(Event::Set(card.with("answer", answer)));
                        }
                    }
                    if !told {
                        left.push(question.clone());
                    }
                }
                let Some(title) = left.first().map(|q| q.str("title").unwrap_or_default().to_owned()) else { continue };
                item = item.with("title", title).with("questions", J::Arr(left));
            } else if item.str("id").is_some_and(|id| id.ends_with("-words")) && self.change.take().is_some() {
                continue;
            } else if item.str("kind") == Some("user") {
                self.leaves(item.str("text").unwrap_or_default(), item.num(WROTE).unwrap_or_default(), false);
            }
            self.events.push(Event::Set(self.can_stop(item)));
        }
    }

    /// The card of what the Terminal asks, in the Status's words until its
    /// screen shows them: an approval has the words and the answers of its
    /// dialog, once they are read whole; anything else is answered in the
    /// Terminal.
    fn ask_card(&mut self) {
        self.asked += 1;
        let mut card = J::obj().with("kind", "ask").with("state", "open");
        // The tool written down without a result may be another than the one
        // asked about: one that still runs, while a sub-agent asks for its
        // own. A question or a plan is it where the Status says so.
        let own = self.reader.asked().filter(|(_, name, _)| match name.as_str() {
            "AskUserQuestion" => self.told.kind != "permission",
            "ExitPlanMode" => self.told.kind.is_empty() || self.told.message == "approve plan",
            _ => false,
        });
        let approval = own.is_none() && matches!(self.told.kind.as_str(), "permission" | "");
        match own.cloned() {
            Some((step, name, input)) if name == "AskUserQuestion" => {
                let question = input.arr("questions").first().cloned().unwrap_or_default();
                let choices: Vec<&str> = question.arr("options").iter().filter_map(|o| o.str("label")).collect();
                card = card.with("id", format!("ask-{step}")).with("of", "allow").with("title", question.str("question").unwrap_or("Claude Code asks you something."));
                if !choices.is_empty() {
                    card.set("why", choices.join(" · "));
                }
            }
            Some((step, name, input)) => {
                card = super::claude::allow_card(card.with("id", format!("ask-{step}")), &name, &input, None, None, &self.told.folder);
            }
            None => {
                card = card.with("id", format!("ask-{}-{}", self.told.reports, self.asked)).with("of", "allow");
                let said = self.told.message.as_str();
                // Of several questions it tells the first.
                let told = said.strip_prefix("answer: ").filter(|question| !question.is_empty() && self.ended.is_empty());
                match told {
                    // Its question, with the answers it offers behind.
                    Some(question) => {
                        let (question, answers) = offered(question);
                        card.set("title", question);
                        if !answers.is_empty() {
                            card.set("why", answers);
                        }
                    }
                    None => {
                        card.set("title", "Claude Code asks something in the Terminal.");
                        let what = said.strip_prefix("approve ").unwrap_or(said);
                        if !what.is_empty() && !what.starts_with("answer: ") {
                            card.set("what", what);
                        }
                    }
                }
            }
        }
        self.asking = Some(self.told.reports);
        if let Some(turn) = self.reader.turn() {
            card.set("turn", turn);
        }
        card.set("choices", J::Arr(Vec::new()));
        card.set("action", J::obj().with("id", "terminal").with("name", "Show Terminal"));
        self.stands(&card);
        self.events.push(Event::Set(card.clone()));
        self.card = Some(card);
        self.menu = None;
        self.looking = approval.then(|| Instant::now() + SHOWS);
        self.look();
    }

    /// What the screen asks: a question other than the one read before is a
    /// new ask, with no Status report between. An approval's card gets its
    /// words and its answers from the dialog alone, both at once: all it
    /// shows, plain yes and no, and the answers that allow more, whole. One
    /// the screen does not show whole is answered in the Terminal.
    fn look(&mut self) {
        if self.asking.is_none() || self.listed() || self.is_raced() {
            return;
        }
        let screen = self.screen().ok().filter(|screen| !screen.modes().synchronized);
        if let Some(asks) = screen.as_ref().and_then(asks::asks) {
            return self.dialog(asks);
        }
        // Answered there: the Status tells of it, or the next question, which
        // gets a card once nothing more is drawn of it if it cannot be read.
        if let Some(shown) = &self.shown {
            if screen.as_ref().is_some_and(|screen| asks::stands(screen) && !asks::may_be(screen, shown)) {
                self.asked_there();
                self.shown = None;
                self.held = Some(Instant::now() + HELD);
            }
            return;
        }
        if let Some(until) = self.held {
            if Instant::now() >= until {
                self.held = None;
                self.ask_card();
            }
            return;
        }
        let Some(menu) = screen.as_ref().and_then(prompt::menu) else { return };
        if self.menu.as_ref().is_some_and(|before| !before.same(&menu)) || self.asks_another(&menu) {
            self.asked_there();
            return self.ask_card();
        }
        let Some(until) = self.looking.filter(|_| self.card.is_some()) else {
            self.menu = Some(menu);
            return;
        };
        if Instant::now() > until {
            self.looking = None;
            self.menu = Some(menu);
            return;
        }
        // The mod has all of it, however little the screen shows.
        if let Some(card) = self.allow_whole(&menu) {
            self.looking = None;
            self.events.push(Event::Set(card.clone()));
            (self.card, self.menu) = (Some(card), Some(menu));
            return;
        }
        // Not drawn whole yet, or not to be seen whole.
        let (Some(body), Some(mut card)) = (menu.body.clone(), self.card.clone()) else { return };
        let choices = allows::choices(&menu);
        self.looking = None;
        card.remove("what");
        match (menu.command.clone(), menu.change.clone()) {
            (Some((command, about)), _) => {
                card.set("title", "Run this command?");
                // The very command, as Claude wrote it down: its line breaks
                // are its own then, and not the screen's.
                match self.reader.asked().filter(|(_, name, input)| name == "Bash" && input.str("command").is_some_and(|command| menu.asks_for(command))) {
                    Some((step, _, input)) => {
                        card.set("code", input.str("command").unwrap_or_default());
                        card.set("step", step.as_str());
                    }
                    None => {
                        card.set("code", command);
                        card.set("drawn", true);
                    }
                }
                if !about.is_empty() {
                    card.set("why", about);
                }
            }
            (_, Some(change)) => {
                card.set("title", if change.whole { "Write this file?" } else { "Make this edit?" });
                card.set("what", change.path);
                card.set("code", change.diff.as_str());
                card.set("diff", change.diff);
                if !change.about.is_empty() {
                    card.set("why", change.about);
                }
            }
            _ => {
                card.set("title", menu.question.as_str());
                card.set("code", body);
                card.set("drawn", true);
            }
        }
        if choices.iter().any(|c| c.flag("main")) {
            card.set("choices", J::Arr(choices));
        }
        self.events.push(Event::Set(card.clone()));
        self.card = Some(card);
        self.menu = Some(menu);
    }

    /// The Terminal's screen as it is now.
    fn screen(&self) -> Result<vt::Screen, String> {
        whole(|| crate::screen_of(&self.watch.terminal.to_string()))
    }

    /// Writes into the Terminal, as keys typed there, while it shows this
    /// conversation still: Claude Code's list of sessions has a prompt, too,
    /// where words begin a new one. The Core writes only while Claude Code
    /// has the Terminal in front.
    fn write(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        let pid = self.told.pid;
        self.watch.write(bytes, |told| told.pid == pid).result()
    }

    /// The message being typed waits, as it stands, for Claude Code to have
    /// the Terminal in front again; its client is told why once.
    fn behind(&mut self, words: String, now: Instant) {
        self.watch.let_go();
        let Some(out) = self.out.front_mut() else { return };
        // Nothing of it was typed: the prompt is looked at anew then.
        if out.step == Step::Looks {
            out.step = Step::Waits;
        }
        out.at = now + BEHIND;
        out.until = out.until.max(now + SHOWS);
        if out.behind.as_ref().is_none_or(|(told, _)| *told != words) {
            let item = out.item().with("state", "sending").with("why", words.as_str());
            let since = out.behind.as_ref().map_or(now, |(_, since)| *since);
            out.behind = Some((words, since));
            self.events.push(Event::Set(item));
        }
    }

    /// Asks the Core what goes on in the Terminal.
    fn hear(&mut self, now: Instant) {
        let began = Instant::now();
        match self.watch.hear(now) {
            Some(Ok(told)) if told.pid != self.told.pid && !self.goes_on_as(&told) => self.end(ELSEWHERE, now),
            Some(Ok(told)) => {
                if told.pid != self.told.pid {
                    self.moved(&told);
                }
                self.comes(now);
                self.beside(now);
                self.heard(told);
                self.says_it_came_back();
                self.landed(now);
                self.never_heard(now);
                self.look();
                self.late_copies();
            }
            Some(Err(why)) => self.end(if Watch::closed(&why) { CLOSED } else { ELSEWHERE }, now),
            // Only a Core out of reach for longer than an update takes ends
            // it: never one read that failed.
            None if self.watch.lost(now) => self.end(OUT_OF_REACH, now),
            None => return,
        }
        if self.held.is_some() {
            self.watch.again(worked(now, began) + STEP);
        }
    }

    /// The Core has another process there than the one this chat is of:
    /// whether the same conversation goes on in it, as it does in one of the
    /// background once it is left. What waits is tried again then.
    fn went_along(&mut self, now: Instant) -> bool {
        let pid = self.told.pid;
        self.hear(now);
        self.told.pid != pid && !self.over
    }

    /// The Terminal, its conversation or its program is gone, or it shows
    /// another: what was not typed yet never is, and its messages say
    /// `why`.
    fn end(&mut self, why: &str, now: Instant) {
        self.none_changed(why);
        self.none_shown(why);
        self.none_measured();
        self.nobody_waits();
        while let Some(out) = self.out.front() {
            match out.step {
                Step::Lands => {
                    let id = out.id.clone();
                    self.unsure(id);
                    self.next_out(now);
                }
                Step::Returns => self.next_out(now),
                _ => self.fail(why, now),
            }
        }
        self.over = true;
    }

    /// Whether message `id` went is not known.
    fn unsure(&mut self, id: String) {
        self.reader.doubt(&id);
        self.events.push(Event::Unsure(id));
    }

    /// The message being typed, a step on: put aside what the person typed
    /// there, paste, or have the mod write it, Return once the prompt shows
    /// it, then wait for the transcript to have it. What the person types
    /// meanwhile waits behind the Terminal's gate, and goes on once the prompt
    /// has let the message go: among its words it would be sent with them.
    fn typing(&mut self, now: Instant) {
        if self.out.front().is_some_and(|out| now >= out.at) {
            self.never_goes(now);
        }
        let Some(out) = self.out.front().filter(|out| now >= out.at) else { return };
        let began = Instant::now();
        let (step, until) = (out.step, out.until);
        // What waits for Claude Code to be in front again goes only while
        // somebody can see it go: never a minute after the last client
        // left, nor after ten minutes.
        if let Some((_, since)) = out.behind {
            let alone = self.watch.unseen(now);
            if alone || now >= since + HELD_MOST {
                return self.fail(&not_sent("Claude Code", alone, step == Step::Pastes), now);
            }
        }
        if step == Step::Fills {
            return self.fills_late(now);
        }
        if step == Step::Returns {
            return self.goes_back("", now);
        }
        if step == Step::Lands {
            // Taken once the prompt no longer shows it: empty, the words put
            // aside back, or something else drawn in its place. The
            // transcript then only ties it to its turn.
            let taken = self.screen().ok().map(|screen| !out.stands(&screen));
            let (id, words) = (self.out[0].id.clone(), self.out[0].words.clone());
            if taken == Some(true) {
                self.events.push(Event::Sent(id.clone()));
                self.left_the_prompt(id, &words, now);
                self.drawn = Some(now + DRAWN);
                self.next_out(now);
            } else if now >= until {
                // Return did not seem to take it: it may have.
                self.unsure(id);
                self.next_out(now);
            } else {
                self.out[0].at = worked(now, began) + STEP;
            }
            return;
        }
        // Held while it asks: the answer is the person's. Looked at again
        // once the Core has told more.
        if step == Step::Waits && self.told.status == "blocked" {
            self.out[0].at = self.watch.after(now);
            return;
        }
        // Stopped with Ctrl-Z, Claude Code leaves the shell's prompt in view,
        // and behind another program that one's screen: whether it has the
        // Terminal in front is asked as the gate is shut, before the screen
        // is judged, and a message not typed yet waits for it as one refused
        // as it is typed does.
        if step == Step::Waits && (self.chosen.busy() || self.going.is_some() || self.recalls.holds()) {
            self.out[0].at = now + STEP;
            return;
        }
        if step == Step::Waits {
            let pid = self.told.pid;
            match self.watch.shut(|told| told.pid == pid) {
                Wrote::Yes | Wrote::Older => {
                    let out = &mut self.out[0];
                    (out.step, out.until, out.at) = (Step::Looks, now + SHOWS, worked(now, began) + SEEN);
                }
                Wrote::Behind(_) => self.behind(crate::wire::held("Claude Code", self.watch.terminal), worked(now, began)),
                Wrote::Elsewhere => {
                    let along = self.went_along(now);
                    match self.out.front_mut() {
                        Some(out) if along => out.at = now + STEP,
                        Some(_) => self.fail(ELSEWHERE, now),
                        None => {}
                    }
                }
                // The Core is out of reach for a moment, or something else
                // is typed there now: asked again.
                Wrote::Not => self.out[0].at = self.watch.soon(worked(now, began)),
            }
            return;
        }
        let Ok(screen) = self.screen() else {
            self.out[0].at = self.watch.after(worked(now, began));
            return;
        };
        let modes = screen.modes();
        // Half drawn still: again, for as long as this step has.
        if modes.synchronized && now < until {
            self.out[0].at = worked(now, began) + STEP;
            return;
        }
        if step == Step::Looks && self.was_filled(&screen, now) {
            return;
        }
        // One that the mod wrote may be higher than the screen.
        let stands = step == Step::Pastes && self.out[0].stands(&screen);
        let shown = prompt::prompt(&screen).filter(|_| modes.bracketed_paste);
        let Some(shown) = shown.or_else(|| stands.then(prompt::Prompt::default)) else {
            // Brought back to the front, it draws its prompt and sets its
            // modes again: a moment for that. What the mod wrote stands there
            // behind what came in front of it right then.
            let out = &mut self.out[0];
            if (out.behind.is_some() || out.fill.done) && now < out.until {
                out.at = worked(now, began) + STEP;
                return;
            }
            if out.fill.done && step == Step::Pastes {
                (out.step, out.at) = (Step::Waits, worked(now, began) + STEP);
                return self.watch.let_go();
            }
            self.fail(ELSEWHERE, now);
            return self.shown_there();
        };
        if step == Step::Looks && self.fills(&shown, now) {
            return;
        }
        let out = &self.out[0];
        let (words, filled) = (out.words.clone(), out.fill.done);
        let result = match step {
            Step::Looks if !shown.draft.is_empty() => {
                if shown.stashed || !shown.sure {
                    return self.fail("There is unsent text in the Terminal's own prompt.", now);
                }
                self.write(b"\x13").map(|()| (Step::Stashes, now + SHOWS))
            }
            Step::Looks | Step::Stashes if shown.draft.is_empty() => {
                // Pasted as a person pastes: nothing in it acts as a key.
                let takes = if out.files.is_empty() { SHOWS } else { READS };
                self.write(&modes.paste(&words)).map(|()| (Step::Pastes, now + takes))
            }
            Step::Stashes if now >= until => return self.fail("There is unsent text in the Terminal's own prompt.", now),
            Step::Pastes if stands => {
                let (item, files) = (out.item(), out.paths());
                // Return as a write of its own, once the paste is in.
                self.write(&self.watch.sends()).map(|()| {
                    self.reader.expect(&words, files, item);
                    (Step::Lands, now + self.lands)
                })
            }
            // Something came in front of it: it goes once that has gone.
            Step::Pastes if now >= until && filled => {
                self.watch.let_go();
                Ok((Step::Waits, until))
            }
            Step::Pastes if now >= until => {
                let empty = shown.draft.trim().is_empty();
                return self.fail(if empty { "The Terminal did not take the message." } else { "There is unsent text in the Terminal's own prompt." }, now);
            }
            _ => Ok((step, until)),
        };
        match result {
            Ok((next, until)) => {
                // It stands in the prompt: Return is a step of its own, once
                // the chat has kept that it goes.
                if next == Step::Pastes && step != Step::Pastes {
                    self.events.push(Event::Goes(self.out[0].id.clone()));
                }
                let out = &mut self.out[0];
                // Written: it no longer waits for Claude Code to be in front.
                if next != out.step {
                    out.behind = None;
                }
                out.step = next;
                out.until = until;
                // What the mod wrote is drawn right after it said so.
                out.at = worked(now, began) + if next == Step::Pastes && filled { DRAW * 2 } else { STEP };
            }
            Err(Fault::Behind(_)) => self.behind(crate::wire::held("Claude Code", self.watch.terminal), worked(now, began)),
            Err(Fault::Failed(why)) => self.fail(&why, now),
        }
    }

    /// The message being typed did not go: its item says why.
    fn fail(&mut self, why: &str, now: Instant) {
        let Some(out) = self.out.front() else { return };
        let item = out.item().with("state", "failed").with("why", why);
        self.events.push(Event::Set(item));
        self.next_out(now);
    }

    /// Claude Code shows something of its own in the Terminal, a picker or a
    /// pager: the chat says so, and leads there.
    fn shown_there(&mut self) {
        self.notes += 1;
        let note = J::obj()
            .with("id", format!("note-there-{}-{}", std::process::id(), self.notes))
            .with("kind", "note")
            .with("tone", "plain")
            .with("text", "Claude Code shows this in the Terminal.")
            .with("action", J::obj().with("id", "terminal").with("name", "Show Terminal"));
        self.stands(&note);
        self.events.push(Event::Set(note));
    }

    /// `item`, which Claude Code's record does not tell, is in the chat from
    /// here on, among what that does.
    fn stands(&mut self, item: &J) {
        self.reader.stands(item.str("id").unwrap_or_default(), now_ms());
    }

    /// What a message opened in the Terminal, once it stands there.
    fn drawn(&mut self, now: Instant) {
        if self.drawn.is_none_or(|at| now < at) {
            return;
        }
        self.drawn = None;
        if self.listed() || matches!(self.told.status.as_str(), "working" | "blocked") {
            return;
        }
        if self.screen().is_ok_and(|screen| prompt::prompt(&screen).is_none()) {
            self.shown_there();
        }
    }

    fn next_out(&mut self, now: Instant) {
        if self.gives_back(now) {
            return;
        }
        self.watch.let_go();
        self.look_at_prompt(now);
        self.out.pop_front();
        if let Some(next) = self.out.front_mut() {
            next.at = now;
        }
    }

    /// The message typed last is in the transcript: the next is typed.
    fn landed(&mut self, now: Instant) {
        let Some(out) = self.out.front().filter(|o| o.step == Step::Lands) else { return };
        if self.events.iter().any(|e| matches!(e, Event::Sent(id) if *id == out.id)) {
            self.next_out(now);
        }
    }

    fn tell_state(&mut self) {
        // Stop only while Claude Code works there.
        let mut can: Vec<J> = ["images", "queue", "steer", "fork", "side", super::open::BACK, "clear", "compact", "goal"].map(J::from).to_vec();
        if self.line.can("context") {
            can.push(J::from("context"));
        }
        if self.line.can("mcp") {
            can.push(J::from("mcp"));
        }
        can.push(J::from("midturn"));
        if self.line.can("prompt") {
            can.push(J::from("unsend"));
        }
        if self.works() {
            can.push(J::from("stop"));
        }
        // For one that did not hear that: until then nobody is told.
        if self.may_end() {
            can.push(J::from(crate::chat::talk::HARD));
        }
        // The Status tells whether it works, with or without a turn in the
        // transcript: a compaction, a long hook. In the moment after Return
        // the mod does.
        let phase = match self.told.status.as_str() {
            "blocked" if !self.is_answered() => "asking",
            _ if self.raced.asks() || self.servers.asks() => "asking",
            _ if self.works() => "working",
            _ => "quiet",
        };
        let mut state = J::obj().with("follows", true).with("form", "chat").with("phase", phase).with("can", J::Arr(can));
        let options = self.options();
        if !options.is_empty() {
            state.set("options", J::Arr(options));
        }
        // None takes away what was told before.
        state.set("back", self.never_back().map_or(J::Null, |why| why.json()));
        state.set("context", self.room().unwrap_or_default());
        state.set("goal", self.reader.goal.as_ref().map_or(J::Null, goal::Goal::state));
        state.set("cut", self.watch.cut_off());
        for (name, said) in self.left_state(phase).into_iter().chain(self.retries_state()) {
            state.set(name, said);
        }
        if state.text() != self.state.text() {
            self.state = state.clone();
            self.events.push(Event::State(state));
        }
    }

    /// Finds the transcript the conversation is read in. One that was left to
    /// the background has its own there only once something is said, and so has
    /// one that goes on in another folder as a copy: until then it is read in
    /// that of the one it was left from. Its own begins with a copy of what was
    /// said since the last compaction, so what was said before is read first.
    fn find(&mut self) {
        use super::claude::transcript_of;
        let own = transcript_of(self.told.pid, &self.told.session);
        let begun = || own.as_deref().is_some_and(crate::claude::begun);
        let from = || {
            let (pid, session) = (self.told.pid, &self.told.session);
            let left = if self.behind { crate::claude::left_from(pid, session) } else { crate::conversations::moved::copied_from("claude", session) };
            left.and_then(|from| transcript_of(pid, &from))
        };
        if !self.behind && !self.went_on {
            self.went_on = self.file.is_none() && from().is_some() && !begun();
            if !self.went_on {
                self.path = own;
                return;
            }
        }
        let begun = begun();
        if self.path.is_some() {
            if begun && self.path != own {
                self.then.extend(own);
            }
        } else if self.file.is_some() {
            // It was gone for a moment.
            self.path = own;
        } else if let Some(last) = own.filter(|_| begun).or_else(from) {
            self.then = crate::claude::before(&last).into();
            self.then.push_back(last);
            self.path = self.then.pop_front();
        }
        self.begun = begun;
    }

    /// Reads what was said that was not read.
    fn grow(&mut self) {
        // A Terminal that tells no conversation has no transcript.
        if self.told.session.is_empty() {
            return;
        }
        if self.path.is_none() || (self.behind || self.went_on) && !self.begun {
            self.find();
        }
        // Before the first message there is no transcript, and it goes by the
        // same key.
        if self.path.is_none() && self.watch.account.is_none() {
            self.watch.account = crate::claude::home_of(self.told.pid);
        }
        self.read_on();
        while let Some(next) = self.then.pop_front() {
            (self.path, self.file, self.read) = (Some(next), None, 0);
            self.partial.clear();
            self.reader.copied = true;
            self.read_on();
        }
    }

    /// Reads what the transcript has that was not read: anew if another
    /// file took its place or it is shorter.
    fn read_on(&mut self) {
        use std::os::unix::fs::MetadataExt;
        let Some(path) = self.path.clone() else { return };
        // In `projects/FOLDER/SESSION.jsonl` of that account's folder.
        self.watch.account = path.ancestors().nth(3).map(Path::to_owned);
        let Ok(mut file) = std::fs::File::open(&path) else {
            self.path = None;
            return;
        };
        let Ok(meta) = file.metadata() else { return };
        let identity = meta.ino() ^ (meta.dev() << 32);
        if self.file.is_some_and(|f| f != identity) || meta.len() < self.read {
            self.reader = self.reader.anew(&self.told.folder);
            self.read = 0;
            self.partial.clear();
        }
        self.file = Some(identity);
        if meta.len() == self.read || file.seek(SeekFrom::Start(self.read)).is_err() {
            return;
        }
        // One left to the background goes on in another process itself.
        let (whole, left) = (self.read == 0, self.behind);
        if !left && (whole || self.reader.waits()) {
            let other = crate::claude::open_beside(self.told.pid, &self.told.session);
            self.reader.shared = other.map(|other| other.min(self.began) as f64 / 1000.0);
        }
        let size = meta.len();
        let book = crate::chat::pictures::Book::new(&path, &meta);
        let mut buffer = vec![0u8; CHUNK];
        while self.read < size {
            let Ok(n) = file.read(&mut buffer) else { break };
            if n == 0 {
                break;
            }
            let mut start = 0;
            for end in buffer[..n].iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(at, _)| at) {
                self.reader.lean = self.read + (end as u64) + KEPT < size;
                // Where the line begins: the first may have before this.
                let before = self.partial.len();
                self.reader.here = Some((book.clone(), self.read + start as u64 - before as u64, before + end - start));
                if before == 0 {
                    self.reader.line(&buffer[start..end]);
                } else {
                    self.partial.extend_from_slice(&buffer[start..end]);
                    let line = std::mem::take(&mut self.partial);
                    self.reader.line(&line);
                }
                start = end + 1;
            }
            // A line not yet whole waits for its end.
            self.partial.extend_from_slice(&buffer[start..n]);
            self.read += n as u64;
            self.tell();
        }
        // What waited in an earlier process of the conversation went with it.
        // What is written while it is followed waits in one that is there.
        if whole && !left {
            let since = self.reader.shared.unwrap_or(self.began as f64 / 1000.0);
            self.reader.unread(since);
            self.reader.outlived(since);
            self.tell();
        }
    }
}

impl Follow {
    /// Words with an answer are the next message, once the prompt is back:
    /// a no ends Claude Code's turn.
    fn say_after(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        if let Some(words) = answer.str("words").filter(|w| !w.trim().is_empty()) {
            let item = said_with(ask, words, "sending");
            let id = item.str("id").unwrap_or_default().to_owned();
            self.events.push(Event::Set(item));
            let message = Message { id: &id, key: "", text: words, files: &[], steer: false, person: true };
            self.send(&message)?;
        }
        Ok(true)
    }
}

/// How the name of a message ends that is the words given with an answer.
pub const WITH: &str = "-words";

/// Words given with the answer to `ask`, as a message of the person's.
pub fn said_with(ask: &J, words: &str, state: &str) -> J {
    J::obj().with("id", format!("{}{WITH}", ask.str("id").unwrap_or_default())).with("kind", "user").with("text", words).with("files", J::Arr(Vec::new())).with("state", state)
}

impl Driver for Follow {
    /// The program ends, also to give way: what is on its way and not
    /// typed is not, and says so; one typed may have gone.
    fn end(&mut self) {
        Follow::end(self, crate::chat::unsent::NOT_TYPED, Instant::now());
    }

    fn terminal(&mut self) -> Result<std::process::Command, String> {
        Err("It goes on in its Terminal already.".into())
    }

    fn follows(&self) -> bool {
        true
    }

    fn types(&self) -> bool {
        true
    }

    fn given(&self) -> crate::chat::holds::servers::Given {
        crate::chat::holds::servers::Given { pid: Some(self.told.pid), ..Default::default() }
    }

    fn conversation(&self) -> Option<String> {
        Some(self.told.session.clone()).filter(|s| !s.is_empty())
    }

    fn home(&self) -> Option<PathBuf> {
        crate::claude::home_of(self.told.pid)
    }

    fn profile(&self) -> Option<String> {
        crate::sys::process(self.told.pid)?;
        let given = crate::sys::variable(self.told.pid, crate::profiles::VARIABLE);
        Some(given.map(|id| id.to_string_lossy().into_owned()).unwrap_or_default())
    }

    fn goes_on_elsewhere(&mut self) {
        if self.screen().is_ok_and(|screen| prompt::goes_on_by_itself(&screen)) {
            let _ = self.write(b"\x1b");
        }
    }

    /// Every session it went on in since it was first followed. One begun a
    /// moment ago is known to the client before it is here.
    fn serves(&mut self, session: &str) -> bool {
        let served = |this: &Self| this.served.iter().any(|s| s == session);
        if !served(self) {
            self.hear(Instant::now());
        }
        // One left to the background goes by the name it had before.
        if !served(self) && self.behind && self.watch.known_as().as_deref() == Some(session) {
            self.served.push(session.to_owned());
        }
        served(self) && !self.over
    }

    fn over(&self) -> bool {
        self.over
    }

    fn minds(&mut self, at_work: bool) {
        self.watch.minds(at_work);
    }

    fn clients(&mut self, count: usize) {
        self.watch.clients(count);
        self.looked_at(count > 0);
        self.looked_inside(count > 0);
        self.comes(Instant::now());
        self.shows_forms(count > 0);
    }

    fn side(&mut self, step: &J, _member: Option<&str>) -> super::side::Lies {
        self.lies(step)
    }

    fn runs_beside(&mut self, runs: Vec<super::live::Runs>) {
        self.beside = runs;
    }

    fn sub_agents(&mut self) -> Option<super::nested::All> {
        let kept = super::side::folder(self.path.as_ref()?);
        Some(super::nested::All { kept, folder: self.told.folder.clone(), steps: self.reader.sub_agents(), ..Default::default() })
    }

    /// What Claude Code wrote down last is read, and what is on its way to
    /// it is over: a message not sent yet goes back, one sent may have come.
    fn slept(&mut self) -> Option<(Watch, Told)> {
        let slept = self.watch.slept()?;
        self.fell_asleep();
        Some(slept)
    }

    fn woke(&mut self, watch: &mut Watch, told: &Told) -> Result<(), String> {
        std::mem::swap(&mut self.watch, watch);
        self.runs_as(told.pid);
        self.heard(told.clone());
        self.says_it_came_back();
        Ok(())
    }

    fn comes_back(&self) -> bool {
        self.came_back
    }

    fn fds(&self) -> Vec<std::os::fd::RawFd> {
        self.line.fd().into_iter().collect()
    }

    /// Moonship's mod said something.
    fn ready(&mut self, _fd: std::os::fd::RawFd) {
        self.mod_said(Instant::now());
    }

    fn wake(&self) -> Option<Instant> {
        if self.over {
            return Some(Instant::now());
        }
        let typing = self.out.front().map(|o| o.at).or(self.drawn);
        let left = self.left.wake().filter(|_| self.chosen.seen());
        let line = self.line.wake().filter(|_| self.chosen.seen());
        let going = self.going.as_ref().map(shows::Going::wake);
        [Some(self.watch.wake()), typing, self.chosen.wake(), going, left, line, self.recalls.wake(), self.back_at(), self.retries_wake(), self.hard.wake(), self.live.wake(), self.servers_wake()].into_iter().flatten().min()
    }

    fn tick(&mut self, now: Instant) {
        if self.watch.left(now) && self.out.is_empty() && self.going.is_none() {
            self.over = true;
            return;
        }
        self.comes(now);
        self.showing(now);
        self.changing(now);
        self.recalling(now);
        self.typing(now);
        self.back_again(now);
        self.stopping_hard(now);
        self.servers_settle(now);
        self.drawn(now);
        if self.watch.due(now, !self.out.is_empty()) {
            self.hear(now);
        }
        self.look_inside(now);
        self.look_live(now);
        self.looks_whether_it_retries(now);
        if self.chosen.seen() {
            self.looks_at_prompt(now);
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Typed into the Terminal, one message at a time; the files as their
    /// paths. The turn is the transcript's.
    fn send(&mut self, message: &Message) -> Result<bool, String> {
        let mut words = pasted(message.text.trim_end());
        // A paste that begins with `!` runs as a command in Claude Code's
        // prompt: a space before it keeps it words, as Claude keeps them.
        if words.starts_with('!') {
            words.insert(0, ' ');
        }
        for path in paths(message.files) {
            if !words.is_empty() {
                words.push('\n');
            }
            words.push_str(&path);
        }
        let words = closed(&words);
        let now = Instant::now();
        let at = if self.out.is_empty() { now } else { now + LANDS };
        self.out.push_back(Out { id: message.id.to_owned(), key: message.key.to_owned(), text: message.text.to_owned(), files: message.files.to_vec(), words, fill: fills::Fill::default(), step: Step::Waits, at, until: now, behind: None });
        Ok(false)
    }

    /// The number of the answer, pressed once the screen still shows the
    /// same question with the same answers.
    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        if let Some(at) = self.raced_as(ask) {
            return self.gives(at, ask, answer);
        }
        if let Some(went) = self.fills_a_form(ask.str("id").unwrap_or_default(), answer) {
            return went;
        }
        if let Some(asked) = self.shown.clone().filter(|_| self.card.as_ref().is_some_and(|c| c.str("id") == ask.str("id"))) {
            self.choose(&asked, answer)?;
            // What to change in a plan was told with it.
            if !matches!(&asked, Asks::Plan(plan, _) if answer.str("choice") == Some((plan.choices.len() + 1).to_string().as_str())) {
                return self.say_after(ask, answer);
            }
            if let Some(words) = answer.str("words").filter(|w| !w.trim().is_empty()) {
                self.change = Some(words.to_owned());
                let mut said = said_with(ask, words, "sent");
                // Its turn goes on with them: what it says then stands after.
                if let Some(turn) = ask.str("turn") {
                    said.set("turn", turn);
                }
                self.events.push(Event::Set(said));
            }
            return Ok(true);
        }
        let menu = self.menu.clone().filter(|_| self.card.as_ref().is_some_and(|c| c.str("id") == ask.str("id") && !c.arr("choices").is_empty())).ok_or("Answer it in the Terminal.")?;
        let number: u32 = answer.str("choice").and_then(|c| c.parse().ok()).ok_or("That is not one of the choices.")?;
        if !prompt::menu(&self.screen()?).is_some_and(|now| now.same(&menu)) || !menu.answers.iter().any(|(n, _)| *n == number) {
            return Err(allows::ANOTHER.into());
        }
        self.is_last(ask, &menu)?;
        self.write(number.to_string().as_bytes())?;
        // Claude Code drops a key that comes right as its question does, so
        // that nobody allows what they did not read yet: it asks on then,
        // and its card stays to be answered.
        let until = Instant::now() + SHOWS;
        while self.screen().ok().as_ref().and_then(prompt::menu).is_some_and(|now| now.same(&menu) && !now.moved(&menu)) && !self.is_past(ask) {
            if Instant::now() >= until {
                return Err("The Terminal did not take the answer.".into());
            }
            std::thread::sleep(STEP);
        }
        self.card = None;
        self.say_after(ask, answer)
    }

    /// A message not typed yet at all goes back: none of its words, nor a
    /// Ctrl-S for what stood in the prompt, was written. One on its way comes
    /// back from there, and one that waits to be read out of the queue.
    fn withdraw(&mut self, id: &str) -> Withdrawn {
        let Some(at) = self.out.iter().position(|out| !out.id.is_empty() && out.id == id && matches!(out.step, Step::Waits | Step::Looks) && !out.fill.done) else { return self.takes_back(id) };
        if at == 0 {
            self.next_out(Instant::now());
        } else {
            self.out.remove(at);
        }
        Withdrawn::Done
    }

    fn goes_into_turns(&self) -> bool {
        true
    }

    /// One Esc into the Terminal, as a person stops Claude Code there; a
    /// second in the same turn only once the first was not heard, as two of
    /// them close together open its way back.
    fn stop(&mut self, hard: bool) -> Result<(), String> {
        if hard {
            return self.stops_hard(Instant::now());
        }
        // Words of the chat's on their way through the prompt, or being taken
        // out of the queue: it goes in once they are gone, as it would stop
        // nothing among them, and with a queue only send that.
        if self.esc_waits() {
            return Ok(());
        }
        // It stopped already: nothing to press.
        if !self.works() {
            return Ok(());
        }
        let turn = self.reader.turn().unwrap_or_default();
        if self.stopped.as_deref() == Some(turn.as_str()) && self.pressed.is_some_and(|at| at.elapsed() < crate::chat::talk::STOP_GRACE) {
            return Ok(());
        }
        // From Claude Code's list Esc goes back to it, and stops nothing.
        if self.listed() {
            let there = self.alone();
            self.alone = false;
            self.watch.let_go();
            there?;
        }
        self.write(b"\x1b")?;
        (self.stopped, self.pressed) = (Some(turn), Some(Instant::now()));
        Ok(())
    }

    fn opens(&self) -> bool {
        true
    }

    fn may_open(&mut self, what: &super::open::Open) -> Result<(), super::open::Refusal> {
        self.may_show(what)
    }

    fn open(&mut self, what: super::open::Open) -> Result<(), super::open::Refusal> {
        self.show(what)
    }

    fn takes_a_moment(&self, what: &str) -> bool {
        matches!(what, "option" | "compact" | "take" | "name")
    }

    /// A choice, Compact, and words that go out of the prompt there: answered
    /// once Claude Code has done it.
    fn asks(&mut self, key: &str, what: &str, request: &J) -> Result<Option<J>, String> {
        if (what, request.str("at")) == ("look", Some("context")) {
            return self.measures(key).map(|()| None);
        }
        if what == "mcp" || (what, request.str("at")) == ("look", Some("mcp")) {
            return self.asks_of_servers(key, what, request);
        }
        if what == "take" {
            return self.takes(key, request.str("text").unwrap_or_default()).map(|()| None);
        }
        if !self.takes_a_moment(what) {
            return Err(crate::chat::asked::NOT_HERE.into());
        }
        self.change(key, what, request).map(|()| None)
    }

    fn tells_servers(&self) -> bool {
        self.line.can("mcp")
    }

    fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
        Err("Choose it in the Terminal.".into())
    }

    /// One step that goes on in the background is stopped alone; all else is
    /// the Terminal's.
    fn act(&mut self, item: &J, action: &str) -> Result<(), String> {
        if action == "stop" {
            return self.stops_one(item.str("id").unwrap_or_default());
        }
        Err("Do it in the Terminal.".into())
    }

    fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
        Err("Do it in the Terminal.".into())
    }
}

/// The screen `look` finds, once it is whole: one that is half drawn shows
/// neither what was there nor what comes, and its cursor is on its way.
fn whole(mut look: impl FnMut() -> Result<vt::Screen, String>) -> Result<vt::Screen, String> {
    let mut screen = look()?;
    for _ in 0..DRAWS {
        if !screen.modes().synchronized {
            break;
        }
        std::thread::sleep(DRAW);
        screen = look()?;
    }
    Ok(screen)
}

/// Words as a paste keeps them: no control character but tabs and line ends.
fn pasted(words: &str) -> String {
    words.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|&c| matches!(c, '\t' | '\n') || !c.is_control()).collect()
}

/// A question as the Status tells it, and the answers it offers behind it:
/// in the parentheses that end it, as an answer may have its own.
fn offered(words: &str) -> (&str, &str) {
    let mut open = 0;
    let begins = words.char_indices().rev().take_while(|_| words.ends_with(')')).find(|(_, c)| {
        open += i32::from(*c == ')') - i32::from(*c == '(');
        open == 0
    });
    match begins {
        Some((at, _)) if words[..at].ends_with(' ') && words[at..].contains(" · ") => (words[..at].trim_end(), &words[at + 1..words.len() - 1]),
        _ => (words, ""),
    }
}

/// The paths of a message's files, as they go into its words.
fn paths(files: &[J]) -> Vec<String> {
    files.iter().filter_map(|f| f.str("path")).map(str::to_owned).collect()
}

impl Out {
    /// Its item, but for how far it is.
    fn item(&self) -> J {
        J::obj().with("id", self.id.as_str()).with("kind", "user").with("text", self.text.as_str()).with("files", J::Arr(self.files.clone())).with("key", self.key.as_str())
    }

    fn paths(&self) -> Vec<String> {
        paths(&self.files)
    }

    /// Whether the field shows this message.
    fn shown(&self, draft: &str) -> bool {
        let alone = self.text.trim().is_empty() && !self.files.is_empty();
        shows(draft, &self.words, alone)
    }
}

/// Whether the field shows what was just pasted: its beginning, or Claude
/// Code's short form of a long paste, after a mark for each picture whose
/// path was among the words; of pictures `alone`, nothing but the marks.
fn shows(draft: &str, words: &str, alone: bool) -> bool {
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let bare = unmarked(draft);
    if alone && bare.trim().is_empty() && !draft.trim().is_empty() {
        return true;
    }
    // The prompt's first row holds the first line, or its start.
    let first = words.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
    let begins: String = squash(first).chars().take(40).collect();
    let there = squash(bare);
    there.starts_with("[Pasted text #") || (!begins.is_empty() && there.starts_with(&begins))
}

/// Whether `now` is what `was` told of a Terminal that still asks the same,
/// counted anew by another Core, as after an update: its reports went back
/// while the card for `asking` is open. That card stays (0.31).
pub(crate) fn counted_anew(was: &Told, now: &Told, asking: Option<u64>) -> bool {
    asking.is_some_and(|at| now.reports < at) && now.status == "blocked" && was.status == now.status && was.kind == now.kind && was.message == now.message && was.session == now.session
}

#[cfg(test)]
mod tests {
    use super::{DRAWS, offered, shows, whole};

    #[test]
    fn a_screen_that_is_half_drawn_is_looked_at_again_and_not_for_ever() {
        let drawn = |bytes: &str| {
            let mut screen = vt::Screen::new(20, 4);
            screen.feed(bytes.as_bytes());
            screen
        };
        // `halves` looks find it half drawn.
        let looks = |halves: u32| {
            let mut looked = 0;
            let screen = whole(|| {
                looked += 1;
                Ok(drawn(if looked > halves { "\x1b[?2026hhalf a thought\x1b[?2026l" } else { "\x1b[?2026hhalf" }))
            });
            (looked, screen.unwrap().rows()[0].trim_end().to_owned())
        };
        assert_eq!(looks(0), (1, "half a thought".into()));
        assert_eq!(looks(2), (3, "half a thought".into()));
        assert_eq!(looks(u32::MAX), (DRAWS + 1, "half".into()));
        assert!(whole(|| Err("gone".into())).is_err());
    }

    #[test]
    fn a_question_is_told_from_its_answers_also_where_one_has_parentheses() {
        assert_eq!(offered("Tea or coffee? (Tea · Coffee)"), ("Tea or coffee?", "Tea · Coffee"));
        assert_eq!(offered("Which database? (SQLite (Recommended) · PostgreSQL · Redis)"), ("Which database?", "SQLite (Recommended) · PostgreSQL · Redis"));
        assert_eq!(offered("Which one (for now)? (One · Two (2))"), ("Which one (for now)?", "One · Two (2)"));
        // No answers behind it, or none that can be told.
        assert_eq!(offered("Go on (as said)"), ("Go on (as said)", ""));
        assert_eq!(offered("Which? (Sad :( · Glad)"), ("Which? (Sad :( · Glad)", ""));
        assert_eq!(offered("Which?"), ("Which?", ""));
    }

    #[test]
    fn a_paste_shows_by_its_first_line_or_as_pasted_text() {
        assert!(shows("Say the single word two.", "Say the single word two.", false));
        assert!(shows("first line", "first line\nsecond line\nthird", false));
        assert!(shows("Run the shell command: sleep 12 && echo over and then some more words that wr", "Run the shell command: sleep 12 && echo over and then some more words that wrap", false));
        assert!(shows("[Pasted text #1 +60 lines]", "line 1\nline 2", false));
        assert!(!shows("half a thought", "from the window", false));
        // Behind a letter of the person's that a busy computer showed late.
        assert!(!shows("hfrom the window", "from the window", false) && !shows("h[Pasted text #1 +60 lines]", "line 1\nline 2", false));
        assert!(!shows("", "from the window", false));
        // A picture's path becomes a mark before the words; of pictures
        // alone, nothing else stands there.
        assert!(shows("[Image #1] [Image #12] Look at these", "Look at these\n/tmp/a.png\n/tmp/b.jpg", false));
        assert!(shows("[Image #3] [Pasted text #4 +11 lines]", "line 1\nline 2\n/tmp/a.png", false));
        assert!(shows("[Image #7]", "/tmp/a.png", true) && shows("/tmp/a.png", "/tmp/a.png", true));
        assert!(!shows("[Image #7]", "Look at this\n/tmp/a.png", false), "its words are not there yet");
        assert!(!shows("", "/tmp/a.png", true) && !shows("half a thought", "/tmp/a.png", true));
    }
}

/// The follower's turns, each at the time it asked for, on a clock of the
/// test's own: whatever ends it, it never asks for a time it has served.
#[cfg(test)]
mod turns {
    use super::super::watch::{CLOSED, OUT_OF_REACH, SLOWEST, Told, Watch};
    use super::super::{Driver, Withdrawn};
    use super::{Event, Follow, J, Out, Step, now_ms};
    use crate::wire::{Reply, Request};
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// What the stand-in Core answers: the Terminal's Status, that its agent
    /// sleeps, that the Terminal is gone, or nothing any more, out of reach.
    #[derive(Clone, Copy)]
    enum Core {
        Tells(&'static str),
        Sleeps,
        Closed,
        Away,
    }

    fn told(status: &str) -> Told {
        Told { agent: "claude".into(), pid: i32::MAX, session: String::new(), folder: "/nowhere".into(), status: status.into(), kind: "auth".into(), message: String::new(), reports: 1, keys: 0, cut: false }
    }

    /// A follower whose Core answers as `core` says, with nobody there
    /// since `start`.
    fn follower(core: &Arc<Mutex<Core>>, start: Instant) -> Follow {
        typed_in(core, start, None)
    }

    /// The same, whose keys the Core takes into `keys`, where there is that.
    fn typed_in(core: &Arc<Mutex<Core>>, start: Instant, keys: Option<&Arc<Mutex<Vec<u8>>>>) -> Follow {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        let (core, keys) = (Arc::clone(core), keys.cloned());
        std::thread::spawn(move || {
            while let Ok(frame) = crate::wire::receive(&mut theirs, crate::wire::MAX_FRAME) {
                let reply = match (*core.lock().unwrap(), Request::decode(&frame)) {
                    (Core::Away, _) => return,
                    (Core::Closed, Some(Request::Talk { id })) => Reply::Failed { reason: format!("no terminal {id}") },
                    (core @ (Core::Tells(_) | Core::Sleeps), Some(Request::Talk { .. })) => {
                        let told = match core {
                            Core::Tells(status) => told(status),
                            _ => Told { pid: 0, ..told(crate::asleep::TALK_ASLEEP) },
                        };
                        Reply::Talk { session: told.session, folder: told.folder, pid: told.pid, status: told.status, kind: told.kind, message: told.message, reports: told.reports, agent: told.agent, keys: told.keys, cut: told.cut }
                    }
                    (Core::Tells(_), Some(Request::WriteFor { bytes, .. })) if keys.is_some() => {
                        keys.iter().for_each(|keys| keys.lock().unwrap().extend(&bytes));
                        Reply::Done
                    }
                    _ => Reply::Failed { reason: "Not in this test.".into() },
                };
                if crate::wire::send(&mut theirs, &reply.encode()).is_err() {
                    return;
                }
            }
        });
        Follow::new(Watch::stand_in(7, ours, start), told("blocked"))
    }

    /// A message of a client's that waits to be typed.
    fn waits(follow: &mut Follow, id: &str, now: Instant) {
        let words = format!("the words of {id}");
        follow.out.push_back(Out { id: id.into(), key: format!("key-{id}"), text: words.clone(), files: Vec::new(), words, fill: Default::default(), step: Step::Waits, at: now, until: now, behind: None });
    }

    /// Turns it as the chat's loop does, from `from` until `until` or its
    /// end, each at the time the one before asked for, which is always
    /// later: the times served.
    fn turns(follow: &mut Follow, from: Instant, until: Instant) -> Vec<Instant> {
        let mut served = Vec::new();
        let mut now = from;
        while now < until {
            follow.tick(now);
            served.push(now);
            if follow.over() {
                break;
            }
            let wake = follow.wake().unwrap();
            assert!(wake > now, "after its turn at {:?} it asked to wake at {:?}", now - from, wake.saturating_duration_since(from));
            now = wake;
        }
        served
    }

    fn failed(events: &[Event]) -> Vec<(String, String)> {
        let item = |event: &Event| match event {
            Event::Set(item) if item.str("state") == Some("failed") => Some((item.str("text")?.to_owned(), item.str("why")?.to_owned())),
            _ => None,
        };
        events.iter().filter_map(item).collect()
    }

    #[test]
    fn nobody_there_and_nothing_waiting_it_ends_a_minute_on_and_wakes_once_meanwhile() {
        let core = Arc::new(Mutex::new(Core::Tells("idle")));
        let start = Instant::now();
        let mut follow = follower(&core, start);
        let served = turns(&mut follow, start, start + Duration::from_secs(600));
        assert!(follow.over());
        assert_eq!(served.len(), 2, "{served:?}");
        assert_eq!(served[1] - start, Duration::from_secs(60));
        assert!(failed(&follow.events()).is_empty());
    }

    /// Whoever was there finds it as it was left for half an hour. Until then
    /// it looks once a minute whether its Terminal is still there, and ends
    /// soon after that is closed, or Moonship gone.
    #[test]
    fn once_somebody_was_there_it_stays_for_half_an_hour_and_looks_once_a_minute_whether_its_terminal_is_there() {
        for (after, ends) in [(None, 1800), (Some(Core::Closed), 420), (Some(Core::Away), 480)] {
            let core = Arc::new(Mutex::new(Core::Tells("idle")));
            let mut follow = follower(&core, Instant::now());
            follow.clients(1);
            follow.clients(0);
            let left = Instant::now();
            let mut served = turns(&mut follow, left, left + Duration::from_secs(330));
            assert!(!follow.over() && served.len() <= 7, "{served:?}");
            if let Some(after) = after {
                *core.lock().unwrap() = after;
            }
            let next = follow.wake().unwrap();
            served.extend(turns(&mut follow, next, left + Duration::from_secs(3600)));
            let lived = *served.last().unwrap() - left;
            assert!(follow.over() && lived <= Duration::from_secs(ends) && lived >= Duration::from_secs(ends - 70), "{lived:?}");
            assert!(served.len() <= 33, "{} turns", served.len());
        }
    }

    /// The row of its Terminal says in every list how many sub-agents are at
    /// work: it looks on for that with nobody there, every few seconds and
    /// however long they take, and ends as any other once they are done.
    #[test]
    fn nobody_there_and_sub_agents_at_work_it_looks_on_and_ends_once_they_are_done() {
        let core = Arc::new(Mutex::new(Core::Tells("busy")));
        let mut follow = follower(&core, Instant::now());
        follow.clients(1);
        follow.minds(true);
        follow.clients(0);
        let left = Instant::now();
        let hours = Duration::from_secs(2 * 3600);
        let served = turns(&mut follow, left, left + hours);
        assert!(!follow.over());
        let longest = served.windows(2).map(|two| two[1] - two[0]).max().unwrap();
        assert!(longest <= Duration::from_secs(6) && served.len() <= 2 * 3600 / 5 + 10, "{} turns, {longest:?} at most between two", served.len());
        follow.minds(false);
        let next = follow.wake().unwrap();
        turns(&mut follow, next, left + hours + Duration::from_secs(120));
        assert!(follow.over());
    }

    #[test]
    fn nobody_there_and_a_message_waiting_it_stays_quietly_until_the_terminal_is_closed() {
        let core = Arc::new(Mutex::new(Core::Tells("blocked")));
        let start = Instant::now();
        let mut follow = follower(&core, start);
        waits(&mut follow, "m1", start);
        waits(&mut follow, "m2", start);
        // Ten minutes while the agent asks the person something there.
        let ten = start + Duration::from_secs(600);
        let served = turns(&mut follow, start, ten);
        assert!(!follow.over());
        assert!(served.len() <= 600 + 10, "{} turns in ten minutes", served.len());
        let late: Vec<Duration> = served.windows(2).filter(|w| w[0] - start > Duration::from_secs(10)).map(|w| w[1] - w[0]).collect();
        assert!(late.iter().all(|gap| *gap >= SLOWEST), "{late:?}");
        assert!(failed(&follow.events()).is_empty());
        // The Core says the Terminal was closed: both are told not sent.
        *core.lock().unwrap() = Core::Closed;
        let last = *served.last().unwrap();
        let next = follow.wake().unwrap();
        let end = turns(&mut follow, next, ten + Duration::from_secs(600));
        assert!(follow.over() && *end.last().unwrap() - last <= SLOWEST * 2, "{:?}", end.last().map(|e| *e - last));
        let failed = failed(&follow.events());
        assert_eq!(failed, [("the words of m1".to_owned(), CLOSED.to_owned()), ("the words of m2".to_owned(), CLOSED.to_owned())]);
    }

    /// Among words in the prompt Esc stops nothing, and it would send what
    /// stands in the queue: it waits for what is being typed, which goes out of
    /// the prompt again before Return where it was taken back.
    #[test]
    fn a_stop_waits_for_the_words_in_the_prompt_and_for_those_that_are_taken_back() {
        let begin = || {
            let (core, keys) = (Arc::new(Mutex::new(Core::Tells("working"))), Arc::default());
            let start = Instant::now();
            let mut follow = typed_in(&core, start, Some(&keys));
            follow.told = told("working");
            for id in ["m1", "m2"] {
                waits(&mut follow, id, start);
            }
            (follow, keys, start)
        };
        let pressed = |keys: &Arc<Mutex<Vec<u8>>>| keys.lock().unwrap().clone();
        let back = |follow: &mut Follow| -> Vec<Event> { follow.events().into_iter().filter(|event| matches!(event, Event::Unread(_) | Event::Kept(_) | Event::Unsure(_))).collect() };
        let run = |follow: &mut Follow, start: Instant, times: std::ops::Range<u64>| times.step_by(10).for_each(|ms| follow.tick(start + Duration::from_millis(ms)));
        // The mod wrote the first there, and Return was not pressed yet.
        let (mut follow, keys, start) = begin();
        (follow.out[0].step, follow.out[0].fill.done) = (Step::Pastes, true);
        assert_eq!(follow.withdraw("m2"), Withdrawn::Done, "nothing of it was typed");
        assert_eq!(follow.withdraw("m1"), Withdrawn::Asked);
        follow.stop(false).unwrap();
        assert_eq!(pressed(&keys), b"");
        run(&mut follow, start, 0..500);
        assert_eq!((back(&mut follow), follow.out.len(), pressed(&keys)), (vec![Event::Unread("m1".into())], 0, b"\x1b".to_vec()));
        // Pasted, it goes, and is looked for in the queue: it was read, or is
        // never heard of. Then Esc, and what waited behind it not before.
        let (mut follow, keys, start) = begin();
        let (words, files, item) = (follow.out[0].words.clone(), follow.out[0].paths(), follow.out[0].item());
        follow.reader.expect(&words, files, item);
        (follow.out[0].step, follow.out[0].until) = (Step::Lands, start + Duration::from_millis(300));
        assert_eq!(follow.withdraw("m1"), Withdrawn::Asked);
        follow.stop(false).unwrap();
        run(&mut follow, start, 0..250);
        assert!(back(&mut follow).is_empty() && pressed(&keys).is_empty(), "it is on its way");
        run(&mut follow, start, 300..1700);
        assert_eq!((follow.out.front().map(|out| out.step), pressed(&keys)), (Some(Step::Waits), Vec::new()));
        run(&mut follow, start, 1700..2100);
        assert_eq!((back(&mut follow).last(), pressed(&keys)), (Some(&Event::Kept("m1".into())), b"\x1b".to_vec()));
    }

    #[test]
    fn as_claude_code_falls_asleep_what_was_not_typed_goes_back_and_it_goes_on_with_the_next_one() {
        let core = Arc::new(Mutex::new(Core::Tells("blocked")));
        let start = Instant::now();
        let mut follow = follower(&core, start);
        for id in ["m1", "m2", "m3"] {
            waits(&mut follow, id, start);
        }
        // Its Return was sent already.
        (follow.out[0].step, follow.out[0].until) = (Step::Lands, start + Duration::from_secs(60));
        follow.clients(1);
        assert!(follow.slept().is_none());
        *core.lock().unwrap() = Core::Sleeps;
        let next = Instant::now() + Duration::from_secs(1);
        follow.tick(next);
        let (mut watch, slept) = follow.slept().unwrap();
        assert!(slept.sleeps() && !follow.over() && follow.out.is_empty());
        // Each goes to the head of the queue: the last first.
        let back: Vec<Event> = follow.events().into_iter().filter(|event| matches!(event, Event::Unread(_) | Event::Unsure(_))).collect();
        assert_eq!(back, [Event::Unread("m3".into()), Event::Unread("m2".into()), Event::Unsure("m1".into())]);
        // The next one's process is asked about, by the watch it gave away.
        *core.lock().unwrap() = Core::Tells("idle");
        let awake = Told { pid: i32::MAX - 1, ..told("idle") };
        follow.woke(&mut watch, &awake).unwrap();
        assert_eq!((follow.told.pid, follow.told.status.as_str()), (i32::MAX - 1, "idle"));
        assert!(follow.watch.hear(next + Duration::from_secs(1)).is_some_and(|heard| heard.is_ok()) && watch.hear(next).is_none());
    }

    /// As of a message that a hook of the person's held back: no answer
    /// comes, and nothing says so.
    #[test]
    fn a_turn_that_the_transcript_leaves_open_has_ended_as_claude_code_falls_asleep() {
        let core = Arc::new(Mutex::new(Core::Sleeps));
        let start = Instant::now();
        let mut follow = follower(&core, start);
        follow.clients(1);
        follow.reader.line(br#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:13.000Z","message":{"role":"user","content":"Draw"}}"#);
        follow.tick(Instant::now() + Duration::from_secs(1));
        follow.slept().unwrap();
        let ends: Vec<Option<String>> = follow.events().iter().filter_map(|event| match event {
            Event::Set(item) if item.str("kind") == Some("turn") => Some(item.str("end").map(str::to_owned)),
            _ => None,
        }).collect();
        assert_eq!(ends, [None, Some("done".to_owned())]);
    }

    /// As after /clear, or once another was opened there with /resume.
    #[test]
    fn a_sub_agent_is_at_work_no_more_once_the_terminal_has_another_conversation() {
        let mut follow = follower(&Arc::new(Mutex::new(Core::Tells("idle"))), Instant::now());
        follow.told.session = "the-one-before".into();
        for line in [
            r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.000Z","message":{"role":"user","content":"Go"}}"#,
            r#"{"type":"assistant","uuid":"a1","timestamp":"2026-12-16T23:13:12.000Z","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Agent","input":{"description":"Look"}}],"stop_reason":"tool_use"}}"#,
            r#"{"type":"user","uuid":"r1","timestamp":"2026-12-16T23:13:13.000Z","message":{"role":"user","content":[{"tool_use_id":"t1","type":"tool_result","content":"Launched."}]},"toolUseResult":{"isAsync":true,"agentId":"a1"}}"#,
        ] {
            follow.reader.line(line.as_bytes());
        }
        follow.heard(Told { session: "the-next-one".into(), ..told("idle") });
        let step = |event: Event| if let Event::Set(item) = event { item.str("state").filter(|_| item.str("id") == Some("t1")).map(str::to_owned) } else { None };
        assert_eq!(follow.events().into_iter().filter_map(step).next_back().as_deref(), Some("stopped"));
        assert!(follow.reader.subagents().is_empty());
    }

    /// One that began in the moment in which its chat was opened, after the
    /// Core had told that Claude Code waits, goes on: ended there, its answer
    /// stood in a second one.
    #[test]
    fn a_turn_that_begins_as_its_chat_opens_is_one_with_its_answer() {
        let ends = |at: f64, reports: u64| {
            let core = Arc::new(Mutex::new(Core::Tells("idle")));
            let mut follow = follower(&core, Instant::now());
            (follow.told.status, follow.told.reports) = ("idle".into(), reports);
            let row = |kind: &str, uuid: &str, more: &str| format!(r#"{{"type":"{kind}","uuid":"{uuid}","timestamp":"{}","message":{{"role":"{kind}"{more}}}}}"#, super::super::claude::iso(at));
            follow.reader.line(row("user", "u1", r#","content":"Draw""#).as_bytes());
            follow.read();
            follow.reader.line(row("assistant", "a1", r#","id":"m1","stop_reason":"end_turn","content":[{"type":"text","text":"Drawn."}]"#).as_bytes());
            let turn = |event: &Event| match event {
                Event::Set(item) if item.str("kind") == Some("turn") => Some(format!("{} {}", item.str("id").unwrap(), item.str("end").unwrap_or("runs"))),
                _ => None,
            };
            follow.tell();
            follow.events().iter().filter_map(turn).collect::<Vec<_>>()
        };
        assert_eq!(ends(now_ms() - 500.0, 1), ["t-u1 runs", "t-u1 done"]);
        // One of before was over, and so is one whose agent tells no Status:
        // nothing else would end that.
        for (at, reports) in [(now_ms() - 60_000.0, 1), (now_ms() - 500.0, 0)] {
            assert_eq!(ends(at, reports), ["t-u1 runs", "t-u1 done", "t-a1 runs", "t-a1 done"]);
        }
    }

    /// As one that was cut, or whose answer a hook held back: its Status is
    /// at rest and nothing more is written.
    #[test]
    fn a_turn_that_the_transcript_leaves_open_ends_once_claude_code_rested_for_a_moment() {
        let core = Arc::new(Mutex::new(Core::Tells("idle")));
        let start = Instant::now();
        let mut follow = follower(&core, start);
        let after = |ms: u64| start + Duration::from_millis(ms);
        let begins = |follow: &mut Follow, uuid: &str| follow.reader.line(format!(r#"{{"type":"user","uuid":"{uuid}","timestamp":"2026-12-16T23:13:13.000Z","message":{{"role":"user","content":"Draw"}}}}"#).as_bytes());
        begins(&mut follow, "u1");
        // It works, then rests; what is written meanwhile counts as work.
        for (ms, status, read) in [(0, "working", 1), (8_900, "working", 1), (9_000, "idle", 1), (9_500, "idle", 2), (11_000, "idle", 2)] {
            (follow.told.status, follow.read) = (status.into(), read);
            follow.ends_at_rest(after(ms));
            assert!(follow.reader.running(), "{ms}");
        }
        follow.ends_at_rest(after(11_600));
        assert!(!follow.reader.running());
        // One stopped from here says so, and one whose agent tells no Status
        // is let be.
        begins(&mut follow, "u2");
        follow.told.status = "working".into();
        follow.ends_at_rest(after(20_000));
        (follow.stopped, follow.told.status) = (Some("t-u2".into()), "idle".into());
        follow.no_more_to_stop();
        follow.ends_at_rest(after(22_100));
        begins(&mut follow, "u3");
        follow.told.reports = 0;
        for ms in [30_000, 90_000] {
            follow.ends_at_rest(after(ms));
        }
        assert!(follow.reader.running());
        let ends: Vec<String> = follow.events().iter().filter_map(|event| match event {
            Event::Set(item) if item.str("kind") == Some("turn") => item.str("end").map(str::to_owned),
            _ => None,
        }).collect();
        assert_eq!(ends, ["done", "stopped"]);
    }

    /// As one that ran when its computer restarted: the Claude Code that opens
    /// the conversation again writes in it by itself, and that is no work on it.
    #[test]
    fn a_turn_that_ended_with_the_program_before_this_one_was_cut_off() {
        const BEGAN: u64 = 1_797_462_000_000_000; // 2026-12-16T23:00:00Z
        let start = Instant::now();
        let line = |kind: &str, at: &str, more: &str| format!(r#"{{"type":"{kind}","uuid":"{at}","timestamp":"2026-12-16T{at}.000Z",{more}}}"#);
        let calls = |at: &str| line("assistant", at, r#""message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"make"}}],"stop_reason":"tool_use"}"#);
        let result = |at: &str, more: &str| line("user", at, &format!(r#""message":{{"role":"user","content":[{{"tool_use_id":"t1","type":"tool_result","content":"ok"}}]}}{more}"#));
        let filler = |at: &str| line("assistant", at, r#""message":{"id":"m2","model":"<synthetic>","stop_reason":"stop_sequence","content":[{"type":"text","text":"No response requested."}]}"#);
        let unknown = r#","toolUseResult":"[Tool call interrupted]","toolDenialKind":"interrupted","toolCallEnded":"end_unknown""#;
        for (since, how) in [
            (vec![], "unknown"),
            (vec![result("23:00:02", unknown), filler("23:00:02")], "unknown"),
            // It goes on in this one, as where it was left to the background.
            (vec![result("23:00:02", ""), filler("23:00:03")], "done"),
        ] {
            for again in [true, false] {
                let mut follow = follower(&Arc::new(Mutex::new(Core::Tells("idle"))), start);
                (follow.began, follow.told.status) = (BEGAN, "idle".into());
                follow.reader.line(line("user", "22:58:00", r#""message":{"role":"user","content":"Make it"}"#).as_bytes());
                follow.reader.line(calls("22:59:00").as_bytes());
                since.iter().for_each(|line| follow.reader.line(line.as_bytes()));
                // It is read once it is back, or was read as that came.
                if again {
                    follow.read();
                } else {
                    [0, 2_100].into_iter().for_each(|ms| follow.ends_at_rest(start + Duration::from_millis(ms)));
                }
                let ends: Vec<String> = follow.events().iter().filter_map(|event| match event {
                    Event::Set(item) if item.str("kind") == Some("turn") => item.str("end").map(str::to_owned),
                    _ => None,
                }).collect();
                assert_eq!(ends, [how], "{since:?} {again}");
            }
        }
    }

    /// The mod tells at once that a turn runs, and the Core is asked for the
    /// Status four times a second: that turn is work meanwhile and can be
    /// stopped, but not for long, nor against what the Status says next.
    #[test]
    fn a_turn_that_began_a_moment_ago_is_work_and_can_be_stopped_until_the_status_says_another_thing() {
        let start = Instant::now();
        let mut follow = follower(&Arc::new(Mutex::new(Core::Tells("idle"))), start);
        (follow.told.status, follow.told.reports) = ("idle".into(), 3);
        follow.reader.line(br#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:13.000Z","message":{"role":"user","content":"Draw"}}"#);
        assert!(!follow.works() && follow.stop(false).is_ok(), "nothing says so, and there is nothing to press");
        follow.runs(now_ms() - 2_500.0);
        assert!(!follow.works(), "that is long ago");
        follow.runs(now_ms());
        // This Core takes no key: Esc was pressed.
        assert!(follow.works() && follow.stop(false).is_err());
        // It worked and rests, both between two looks; the stop is known of
        // the turn that is seen only then.
        (follow.stopped, follow.told.reports) = (Some("t-u1".into()), 5);
        assert!(!follow.works());
        for ms in [0, 2_100] {
            follow.no_more_to_stop();
            follow.ends_at_rest(start + Duration::from_millis(ms));
        }
        let ends = |event: &Event| if let Event::Set(item) = event { item.str("end").map(str::to_owned) } else { None };
        assert_eq!(follow.events().iter().find_map(ends).as_deref(), Some("stopped"));
        follow.runs(now_ms());
        assert!(!follow.works(), "no turn runs");
    }

    /// Stopped before the Status was looked at even once, a message is back
    /// in the prompt as that is: it is said at once, and not first told as a
    /// turn that was stopped, with its words left in both places.
    #[test]
    fn a_message_stopped_before_the_first_look_at_the_status_is_known_to_be_back_in_the_prompt() {
        let start = Instant::now();
        let mut follow = follower(&Arc::new(Mutex::new(Core::Tells("idle"))), start);
        (follow.told.status, follow.told.reports) = ("idle".into(), 3);
        follow.reader.expect("Draw", Vec::new(), J::obj().with("id", "i1").with("kind", "user").with("text", "Draw"));
        follow.runs(now_ms());
        follow.reader.typed_now("Draw", &[], now_ms());
        follow.stopped = follow.reader.turn();
        // Right before Return was through it stands there, too.
        follow.ends_at_rest(start);
        follow.stands_again("Draw");
        assert!(failed(&follow.events()).is_empty());
        // It worked and rested before the first look at it.
        follow.worked = None;
        follow.told.reports = 5;
        follow.no_more_to_stop();
        follow.ends_at_rest(start);
        follow.stands_again("Draw");
        assert_eq!(failed(&follow.events()), [("Draw".to_owned(), "Stopped before Claude Code read it.".to_owned())]);
        assert!(follow.reader.turn().is_none());
    }

    #[test]
    fn a_core_out_of_reach_for_a_minute_ends_it_with_its_message_told_not_sent_and_it_waits_ever_longer_meanwhile() {
        let core = Arc::new(Mutex::new(Core::Tells("blocked")));
        let start = Instant::now();
        let mut follow = follower(&core, start);
        // A client is there: asked four times a second.
        follow.clients(1);
        waits(&mut follow, "m1", start);
        let there = turns(&mut follow, start, start + Duration::from_secs(5));
        assert!(there.len() >= 15, "{} turns", there.len());
        *core.lock().unwrap() = Core::Away;
        let (gone, next) = (*there.last().unwrap(), follow.wake().unwrap());
        let served = turns(&mut follow, next, gone + Duration::from_secs(600));
        assert!(follow.over());
        let lasted = *served.last().unwrap() - gone;
        assert!(lasted >= Duration::from_secs(60) && lasted <= Duration::from_secs(62), "{lasted:?}");
        assert!(served.len() <= 70, "{} turns while the Core was away", served.len());
        let gaps: Vec<Duration> = served.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps.iter().skip(4).all(|gap| *gap >= SLOWEST / 2), "{gaps:?}");
        assert_eq!(failed(&follow.events()), [("the words of m1".to_owned(), OUT_OF_REACH.to_owned())]);
    }

    /// A message that waits for Claude Code to be in front again, as the
    /// Core refused it since `since`.
    fn held(follow: &mut Follow, id: &str, since: Instant) {
        waits(follow, id, since);
        if let Some(out) = follow.out.back_mut() {
            out.behind = Some((crate::wire::held("Claude Code", 7), since));
        }
    }

    #[test]
    fn a_message_that_waits_for_claude_code_in_front_is_not_sent_after_ten_minutes_with_its_client_there() {
        let core = Arc::new(Mutex::new(Core::Tells("blocked")));
        let start = Instant::now();
        let mut follow = follower(&core, start);
        follow.clients(1);
        held(&mut follow, "m1", start);
        let before = turns(&mut follow, start, start + Duration::from_secs(599));
        assert!(failed(&follow.events()).is_empty() && !follow.over());
        let next = follow.wake().unwrap();
        turns(&mut follow, next, start + Duration::from_secs(602));
        assert_eq!(failed(&follow.events()), [("the words of m1".to_owned(), super::not_sent("Claude Code", false, false))]);
        assert!(*before.last().unwrap() - start >= Duration::from_secs(598));
    }

    #[test]
    fn a_message_that_waits_for_claude_code_in_front_is_not_sent_a_minute_after_its_last_client_went() {
        let core = Arc::new(Mutex::new(Core::Tells("blocked")));
        let start = Instant::now();
        let mut follow = follower(&core, start);
        // Nobody there since `start`.
        held(&mut follow, "m1", start);
        turns(&mut follow, start, start + Duration::from_secs(59));
        assert!(failed(&follow.events()).is_empty() && !follow.over());
        let next = follow.wake().unwrap();
        let served = turns(&mut follow, next, start + Duration::from_secs(120));
        assert_eq!(failed(&follow.events()), [("the words of m1".to_owned(), super::not_sent("Claude Code", true, false))]);
        // Nothing waits any more: it ends.
        assert!(follow.over() && *served.last().unwrap() - start <= Duration::from_secs(62), "{:?}", served.last().map(|at| *at - start));
    }
}
