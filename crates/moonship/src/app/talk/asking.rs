//! What the agent asks, over the composer: an approval, with the agent's
//! own answers and the composer kept for words instead; a question that
//! takes the composer's place, one at a time; and the plan of the turn that
//! runs. A card that appears while someone types takes no key for a moment
//! (CONTRACT.md §4, rule 6), and Return alone never allows.

use super::answers::{AGAIN, LINGERS};
use super::in_turn::InTurn;
use super::question::{FOLDED, Laid, Own, aside_of, said_lines};
use super::text::Ink;
use super::{in_front, sending, server_asks, standing, text};
use super::model::{Conversation, Host, Item};
use super::view::{COPY_AGAIN, TERMINAL, Talk, Want};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{Kind, State, check},
    new_work::world::amid,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::diff;
use crate::chat::js::J;
use desktop::window::{Key, modifiers};
use std::borrow::Cow;
use std::time::{Duration, Instant};

/// The codes of the keys a card reads.
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const ESCAPE: u16 = 0x35;
const TAB: u16 = 0x30;
const UP: u16 = 0x7e;
const DOWN: u16 = 0x7d;

/// The keys that allow, as the computer names them: a question is answered
/// by them where Return is a new line.
pub(super) const ALLOW_KEY: &str = crate::app::look::COMMAND_RETURN_KEY;

/// How long a card that came while someone typed takes no key; and how long
/// a rest from typing ends that, for one who types on.
pub const GUARD: Duration = Duration::from_millis(1500);
const PAUSE: Duration = Duration::from_millis(700);
/// What the field says of words written before a card, sent while it asks.
pub(super) const WAITS: &str = "It waits its turn: it goes once the question above is answered.";
/// The words over an approval's buttons that say how many notes go along: how
/// far under its title, how high their first line is and each one more, and
/// how far in they begin, after their sign.
const GOES: (f64, f64, f64) = (6., 20., 18.);
const GOES_IN: f64 = 22.;
/// How soon after an answer given here the next card is the one awaited;
/// and how long what a card shows takes no press once it came: a double
/// click is for the question it began on, and a press just as a card comes is
/// for what was there before it.
const NEXT: Duration = Duration::from_secs(3);
pub const CLICK: Duration = Duration::from_millis(400);

/// A choice of a card that can be pressed.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// An approval's choice, by its id.
    Choice(String),
    /// An option of the question shown, by its place. One's own words are
    /// written in the field under the card.
    Option(usize),
    Skip,
    Answer,
    /// The no to all that an MCP server's form asks for.
    Decline,
    /// To the question before the one shown, or to any of those that stand in
    /// a row at the card's foot.
    Back,
    Step(usize),
    /// The question to a line, or that to the question.
    Fold,
    /// A link in what is asked, and code in it, to be copied.
    Link(String),
    Copy(String),
    /// The agent's own program, to sign in in.
    SignIn,
    /// To the step of the sub-agent that asks.
    Whose,
    /// To the card that waits before this one, or after it.
    Card(bool),
    /// A file that stayed behind on another computer, to be copied after a
    /// yes, by its place; and the list of them, opened or shut (0.50).
    Tick(usize),
    Ticks,
    /// Of a card that asks for a key.
    Secret(super::secret::Press),
}

/// Where a person is in a card of questions: which question, and what was
/// chosen of each.
#[derive(Debug, Default)]
pub struct Asking {
    pub ask: String,
    pub question: usize,
    /// The row the keys are at, and whether they are there: until one went to
    /// it, or it was chosen, none is lit. And the choice looked at last, whose
    /// drawing is shown.
    pub at: usize,
    pub pointed: bool,
    pub looked: Option<usize>,
    pub chosen: Vec<Vec<String>>,
    /// Which of its questions were passed over.
    pub passed: Vec<bool>,
    /// Words of one's own for each question; and whether they are being
    /// written: the keys are theirs then.
    pub own: Vec<Own>,
    pub writing: bool,
    /// The row `at`, or an approval's command, is brought into sight where
    /// the card is cut.
    pub reveal: bool,
    /// The answer is on its way, or was taken.
    pub told: bool,
    pub since: Option<Instant>,
    /// Whether keys wait for the guard to pass.
    pub guarded: bool,
    /// Whether it follows one answered here.
    pub next: bool,
    /// Words stood in the field when it came, or were being said into it:
    /// begun before it, they are a message that waits its turn, and never its
    /// answer.
    pub before: bool,
    /// The question whose answer in one's own words is being said, or the
    /// first where it is why not: it stood there as that began.
    pub hears: Option<usize>,
    /// Why the answer given was not taken.
    pub said: Option<String>,
    /// An answer was given that did not reach the agent, which had taken the
    /// question back: asked again, it says so.
    pub unheard: bool,
    /// An approval's command: the first of its rows in sight, how many
    /// rows it has and how many are in sight, and whether its end has
    /// been in sight: only then does it allow.
    pub code_top: f64,
    pub code_rows: usize,
    pub code_shown: usize,
    pub seen_end: bool,
    /// What makes the question the same one, whatever its id (0.30.2).
    pub print: String,
    /// Whether it was drawn: until then a press or a key meant for what
    /// was on the screen before is not its (0.31).
    pub drawn: bool,
    /// When what it shows came to its place: the card as it was first drawn,
    /// or another of its questions.
    pub came: Option<Instant>,
    /// When the next question comes, once what was chosen for this one was
    /// seen.
    pub due: Option<Instant>,
    /// Folded to a line, out of the way.
    pub folded: bool,
    /// Of what shows a choice, how far it was moved in its box.
    pub moved: super::preview::Moved,
    /// Its agent takes words beside a choice, as a note to it (0.51); and when
    /// the choice that stands was made.
    pub notes: bool,
    pub chose: Option<Instant>,
    /// Which of the files that stayed behind are copied after a yes, none at
    /// first; and whether several of them stand in a list.
    pub ticked: Behind,
    pub listed: bool,
    /// The page an MCP server or a sign-in asked for was opened from here;
    /// and where a person is in a form of one.
    pub opened: bool,
    pub fields: super::fields::Fields,
}

/// Files of a project on another computer, each as a person read it before
/// they said that it may come: the computer as an order names it, the
/// project's folder there and their paths in it (0.50).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Behind {
    from: String,
    root: String,
    paths: Vec<String>,
    /// Of what is brought: the chat's program wanted some of it.
    wanted: bool,
}

impl Behind {
    /// All that the card `ask` offers.
    fn of(ask: &J) -> Behind {
        let word = |key: &str| ask.str(key).unwrap_or_default().to_owned();
        Behind { from: word("from"), root: word("root"), paths: behind(ask).into_iter().map(str::to_owned).collect(), wanted: false }
    }

    /// The same project's, whichever of its files.
    fn beside(&self, other: &Behind) -> bool {
        (&self.from, &self.root) == (&other.from, &other.root)
    }

    fn has(&self, path: &str) -> bool {
        self.paths.iter().any(|one| one == path)
    }

    /// Their folder as a person reads it, whose computer does not tell its
    /// home: none where that is not said, and they cannot be asked for.
    fn folder(&self) -> Option<String> {
        let home = crate::app::sidebar::home_of(&self.root).to_owned();
        self.root.starts_with('/').then(|| Host { home, ..Host::default() }.short(&self.root))
    }
}

/// What a press on Try Again under `note` brings from here: the files it says
/// were not copied, of those that a card before it offered, from where that
/// card has them. Another device may have been the one they were ticked on.
fn tried_again(conv: &Conversation, note: &Item) -> Option<Behind> {
    note.j.arr("actions").iter().find(|action| action.str("id") == Some(COPY_AGAIN))?;
    let ask = conv.items.iter().rfind(|item| item.kind == "ask" && of_trust(item) && !behind(&item.j).is_empty())?;
    let mut all = Behind::of(&ask.j);
    all.paths.retain(|path| note.str("text").lines().any(|line| line.strip_prefix(path.as_str()).is_some_and(|rest| rest.starts_with(" was not copied"))));
    Some(all).filter(|all| !all.paths.is_empty())
}

/// Where the files are that a press on Try Again under `note` brings: a note
/// says of them only what the chat's program wrote.
pub(super) fn where_again(conv: &Conversation, note: &Item) -> Option<String> {
    let again = tried_again(conv, note)?;
    let (from, folder) = (amid(conv.host.near(&again.from)?), again.folder()?);
    Some(format!("{} in {folder} on {from}.", if again.paths.len() == 1 { "It is" } else { "They are" }))
}

/// The most rows of a command an approval shows at once, and the least it
/// keeps in a low window.
const CODE_MOST: usize = 12;
/// Where a diff's words start in its box, after the number and the sign.
const DIFF_TEXT: f64 = 56.;
pub const CODE_LEAST: usize = 2;

/// How high a row of it is, in points.
pub fn code_row() -> f64 {
    text::high_code(19.)
}

/// A row that is ticked under an approval, the room over the first, and where
/// its words begin.
const TICK: f64 = 26.;
const TICKS_GAP: f64 = 6.;
const TICK_IN: f64 = 24.;

/// An approval laid out for a column `width` points wide: every word of
/// it, nothing cut.
pub struct Approval {
    title: Vec<String>,
    /// The place it asks about, beside the title, or in lines under it;
    /// where it asks about several folders, each whole, a line of its own.
    beside: String,
    under: Vec<String>,
    folders: Vec<String>,
    /// How much of the title's first line the way to the others that wait
    /// takes.
    others: f64,
    /// Whose it is, where a sub-agent asks, and whether that leads to its
    /// step; and its reason, where that is short.
    whose: Option<super::whose::Whose>,
    says: Vec<String>,
    /// How many notes on its plan go with any answer, in words.
    goes: Vec<String>,
    pub code: Vec<String>,
    /// A command's rows in the colours of a shell script, each as `code` has
    /// it.
    tones: Vec<text::Pieces>,
    /// It came cut, and the rest is on its way; what the agent says of
    /// having given only part.
    pub cut: bool,
    partial: Vec<String>,
    /// An edit's rows, as an opened step's diff: a line's number and sign
    /// on its first row, and its words in the file's colours.
    diff: Vec<(String, i8, text::Pieces)>,
    /// What else it says, or a long reason: under the command.
    why: Vec<String>,
    /// What each answer's button says, with the key it names.
    names: Vec<(String, &'static str)>,
    rows: Vec<Vec<usize>>,
    /// How high each row is: a long answer has more lines.
    tall: Vec<f64>,
    /// What can be ticked before the answer, or opened to be.
    ticks: Vec<(Pick, String, bool)>,
}

/// What an approval of an edit shows: its diff, or the lines it changes.
fn edit_of(ask: &super::model::Item) -> Option<(&str, bool)> {
    let diff = ask.str("diff");
    if !diff.is_empty() {
        return Some((diff, true));
    }
    let code = ask.str("code");
    if !ask.str("what").is_empty() && code.lines().any(|l| l.starts_with("@@ -")) {
        return Some((code, true));
    }
    let lines = || code.lines().filter(|l| !l.is_empty());
    let edit = !ask.str("what").is_empty() && lines().any(|l| l.starts_with(['+', '-'])) && lines().all(|l| l.starts_with(['+', '-', ' ']));
    edit.then_some((code, false))
}

/// The most lines of a reason under what is asked, so that one of a sentence
/// or two is read first in a narrow pane, too: a longer one stands under the
/// command; how high the first is with the room over it, and each more.
const SAYS_MOST: usize = 5;
const SAYS: (f64, f64) = (21., 18.);

/// The reason of a card in the lines that stand right under what it asks,
/// `room` points wide, and in those under its command, `inner` points wide:
/// what it is for is read first, and what else is said, as that it runs
/// outside the sandbox, right before the answer. With no command between
/// them all of it is one.
fn reason(ask: &super::model::Item, room: f64, inner: f64) -> (Vec<String>, Vec<String>) {
    let why = prose(ask.str("why"));
    if why.trim().is_empty() {
        return (vec![], vec![]);
    }
    let none = ask.str("code").is_empty() && ask.str("diff").is_empty();
    let (first, rest) = if none { (&why[..], "") } else { why.split_once('\n').unwrap_or((&why, "")) };
    let says = text::wrap_words(first, Style::Entry, room);
    if says.len() > SAYS_MOST && !none {
        return (vec![], text::wrap_words(&why, Style::Entry, inner));
    }
    (says, if rest.trim().is_empty() { vec![] } else { text::wrap_words(rest, Style::Entry, inner) })
}

/// Prose an agent wrote, as it is, its line breaks kept.
pub(super) fn prose(text: &str) -> String {
    text::as_is(text).replace("␊\n", "\n")
}

impl Approval {
    pub fn of(ask: &super::model::Item, width: f64) -> Approval {
        let inner = width - 32.;
        let room = inner - 26.;
        // The way to the others stands at the end of the title's first line.
        let others = in_front::wide(ask);
        let title = text::wrap_words(&prose(ask.str("title")), Style::Strong, room - others);
        let one = |place: &str| text::as_is(place).replace("␊\n", "␊");
        let folders = folders_of(ask).map(one).collect::<Vec<_>>();
        // The file of an edit; of a command the folder it runs in.
        let place = [ask.str("what"), ask.str("stands")].into_iter().find(|place| !place.is_empty()).unwrap_or_default();
        let place = if folders.is_empty() { one(place) } else { String::new() };
        let fits = title.len() == 1 && text::wide(Style::Strong, &title[0]) + 12. + text::wide(Style::Message, &place) + others <= room;
        let (beside, under) = if place.is_empty() || fits { (place, vec![]) } else { (String::new(), text::wrap_code(&place, Style::Message, room)) };
        let on = ask.str("on").to_owned();
        let beside = [on, beside].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("   ");
        let mut under = if folders.is_empty() { under } else { folders.iter().map(|folder| text::folder(folder, Style::Message, room)).collect() };
        // Whose a folder is that it asks about, under that folder.
        let of = match ask.str("address") {
            "" if ask.j.flag("made") => "Made in this conversation".to_owned(),
            "" => String::new(),
            address => format!("From {}", one(address)),
        };
        if !of.is_empty() {
            under.extend(text::wrap_code(&of, Style::Message, room));
        }
        let mut changed = vec![];
        let mut tones = vec![];
        let code = if let Some((source, numbered)) = edit_of(ask) {
            let mut path = ask.str("what");
            // The one file it changes stands over it, where that is what the
            // agent says it is: any other has its name over its lines.
            let named = diff::read(source).all(|line| !matches!(line, diff::Line::File(name, gone) if gone || name != path));
            let mut code = vec![];
            for line in diff::read(source) {
                let (sign, number, words) = match line {
                    diff::Line::File(name, _) => {
                        path = name;
                        if !named {
                            for row in text::wrap_code(&text::as_is(name), Style::Diff, inner - 24. - DIFF_TEXT) {
                                code.push(row.clone());
                                changed.push((String::new(), 0, vec![(row, Ink::Secondary)]));
                            }
                        }
                        continue;
                    }
                    diff::Line::Place(_) => continue,
                    diff::Line::Of(sign, number, words) => (sign, if numbered { number.to_string() } else { String::new() }, words),
                };
                let (tone, mark) = match sign {
                    '+' => (1, "+ "),
                    '-' => (-1, "− "),
                    _ => (0, "  "),
                };
                for (k, pieces) in text::file_rows(words, path, Style::Diff, inner - 24. - DIFF_TEXT).into_iter().enumerate() {
                    code.push(format!("{}{}", if k == 0 { mark } else { "  " }, pieces.iter().map(|(t, _)| t.as_str()).collect::<String>()));
                    changed.push((if k == 0 { number.clone() } else { String::new() }, if k == 0 { tone } else { tone * 2 }, pieces));
                }
            }
            code
        } else if ask.str("code").is_empty() {
            vec![]
        } else {
            tones = super::asked::rows(&ask.j, inner - 24.);
            tones.iter().map(|row| row.iter().map(|(words, _)| words.as_str()).collect()).collect()
        };
        let (says, why) = reason(ask, room, inner);
        let partial = if ask.str("partial").is_empty() { vec![] } else { text::wrap_words(&prose(ask.str("partial")), Style::Entry, inner) };
        let goes = ask.j.num("notes").map(|notes| if notes == 1. { "1 note goes with your answer".to_owned() } else { format!("{notes} notes go with your answer") });
        let goes = goes.map_or_else(Vec::new, |goes| text::wrap_words(&goes, Style::Message, inner - GOES_IN));
        let names = names(ask, inner);
        let rows = allow_rows(&choices_of(ask), &names, inner);
        let lines = |n: &usize| names.get(*n).map_or(1, |(name, _)| name_lines(name, inner).len());
        let tall = rows.iter().map(|row| 32. + 17. * (row.iter().map(lines).max().unwrap_or(1) - 1) as f64).collect();
        let ticks = ask.j.arr("ticks").iter().map(|tick| {
            let pick = tick.num("n").map_or(Pick::Ticks, |n| Pick::Tick(n as usize));
            let room = inner - TICK_IN - if pick == Pick::Ticks { 20. } else { 0. };
            let of = |key: &str| tick.str(key).unwrap_or_default();
            let (before, path, between, folder, after) = (of("before"), one(of("path")), of("between"), one(of("folder")), of("after"));
            let wide = |words: &str| text::wide(Style::Entry, words);
            let left = room - wide(before) - wide(between) - wide(after);
            // What names each at its end stays: the folder is cut first, and
            // the file where that is not enough.
            let folder = text::folder(&folder, Style::Entry, (left - wide(&path)).max(left / 2.).max(40.));
            let path = text::folder(&path, Style::Entry, (left - wide(&folder)).max(40.));
            (pick, format!("{before}{path}{between}{folder}{after}"), tick.flag("on"))
        });
        let ticks = ticks.collect();
        Approval { title, beside, under, folders, others, whose: super::whose::of(ask), says, goes, code, tones, cut: ask.j.flag("cut"), partial, diff: changed, why, names, rows, tall, ticks }
    }

    /// How many rows of the command are in sight, with room for at most
    /// `room` of them.
    pub fn shown(&self, room: Option<usize>) -> usize {
        self.code.len().min(CODE_MOST).min(room.map_or(usize::MAX, |r| r.max(CODE_LEAST)))
    }

    /// How far down the card its command's box begins, in points.
    fn code_at(&self) -> f64 {
        let goes = if self.goes.is_empty() { 0. } else { GOES.0 + GOES.1 + GOES.2 * (self.goes.len() - 1) as f64 };
        let under = if self.under.is_empty() { 0. } else { 2. + 18. * self.under.len() as f64 };
        let whose = if self.whose.is_some() { super::whose::HIGH } else { 0. };
        let says = if self.says.is_empty() { 0. } else { SAYS.0 + SAYS.1 * (self.says.len() - 1) as f64 };
        15. + 20. * self.title.len() as f64 + under + whose + says + goes + 11.
    }

    /// How high it is with `shown` rows of its command in sight, in points.
    pub fn height(&self, shown: usize) -> f64 {
        let mut h = self.code_at() - 11.;
        if !self.code.is_empty() {
            h += 11. + 20. + code_row() * shown as f64;
            if shown < self.code.len() || self.cut {
                h += 6. + 18.;
            }
        }
        if !self.partial.is_empty() {
            h += 8. + 18. * self.partial.len() as f64;
        }
        if !self.why.is_empty() {
            h += 8. + 18. * self.why.len() as f64;
        }
        if !self.ticks.is_empty() {
            h += TICKS_GAP + TICK * self.ticks.len() as f64;
        }
        h + 12. + self.buttons() + 14.
    }

    /// How high the rows of buttons are, with the 8 points between them.
    fn buttons(&self) -> f64 {
        self.tall.iter().sum::<f64>() + 8. * self.tall.len().saturating_sub(1) as f64
    }
}

impl Talk {
    /// The card the chat asks with now: the one in front of those that wait.
    /// A question the agent no longer tells stays a moment (0.30.2).
    pub fn open_ask(&self) -> Option<&super::model::Item> {
        self.live_ask().or_else(|| self.lingering_ask())
    }

    /// The card the chat's program tells now: the one a person went to, else
    /// the oldest.
    fn live_ask(&self) -> Option<&super::model::Item> {
        self.in_front()
    }

    /// Keeps where the person is in the card asked now; a new card starts
    /// guarded when keys came just before it.
    /// The same question told anew, under another id or after a moment
    /// it was not told, goes on with what was chosen and written for it;
    /// one that went leaves its words in the field (0.30.2).
    pub fn follow_ask(&mut self) {
        self.front_goes();
        self.follow_keys();
        match self.live_ask().cloned() {
            Some(live) => {
                self.lingering = None;
                self.shown_ask = Some(live);
            }
            None if self.lingering.is_none() => self.linger(),
            None => {
                if self.lingering_ask().is_none() {
                    self.lingering = None;
                }
            }
        }
        let now = self.open_ask().map(|ask| (ask.id.clone(), ask.j.arr("questions").len(), super::answers::print(&ask.j)));
        let notes = self.open_ask().is_some_and(|ask| ask.j.flag("notes"));
        // The same id can come to ask something else: what is asked in a
        // Terminal is first told in its Status's words, and is a question
        // with its answers once the screen was read.
        let same = match (&self.asking, &now) {
            (Some(a), Some((id, _, print))) => a.ask == *id && a.print == print.as_deref().unwrap_or_default(),
            (over, now) => over.is_none() && now.is_none(),
        };
        if same {
            let asked = self.live_ask().is_some();
            if asked && let Some(a) = self.asking.as_mut().filter(|a| a.unheard && a.said.as_deref() == Some(LINGERS)) {
                (a.said, a.unheard) = (Some(AGAIN.to_owned()), false);
            }
            return;
        }
        // The rows on the screen are another card's until this one is
        // drawn: a press there is for nothing.
        self.card_hits.clear();
        if let Some(over) = self.asking.take() {
            // It waits on, behind the one that stands there now.
            if !over.told && self.is_live(&over.ask) && now.as_ref().is_some_and(|(id, ..)| *id != over.ask) {
                self.put_card_aside(over);
            } else {
                let carried = self.carry_or_leave(over, now.as_ref().map(|(id, _, print)| (id.as_str(), print.as_deref())));
                if let Some(carried) = carried {
                    return self.stands_there(Asking { notes, ..carried });
                }
            }
        }
        let Some((id, questions, print)) = now else {
            // What waited for it goes now.
            self.composer.warning.take_if(|said| said == WAITS);
            return;
        };
        if let Some(asking) = self.back_at_card(&id, print.as_deref().unwrap_or_default()) {
            return self.stands_there(Asking { notes, ..asking });
        }
        if let Some(asking) = print.as_deref().and_then(|print| self.taken_up(&id, print)) {
            return self.stands_there(Asking { notes, ..asking });
        }
        let (now, guarded, next) = self.coming();
        let before = !self.composer.empty() || self.saying;
        self.card_scroll = 0.;
        self.stands_there(Asking { ask: id, chosen: vec![vec![]; questions], passed: vec![false; questions], own: (0..questions).map(|_| Own::default()).collect(), since: Some(now), guarded, next, before, print: print.unwrap_or_default(), notes, ..Asking::default() });
    }

    /// `asking` is where a person is in the card asked now: in a form with the
    /// fields its server told.
    fn stands_there(&mut self, mut asking: Asking) {
        if let Some(ask) = self.open_ask() {
            asking.takes_form(&ask.j);
        }
        self.asking = Some(asking);
    }

    /// A card that comes now: when, whether it holds keys typed as it
    /// came, and whether it follows one answered here.
    pub(super) fn coming(&self) -> (Instant, bool, bool) {
        let now = Instant::now();
        let next = self.answer_sent.is_some_and(|at| now.duration_since(at) < NEXT);
        // What was typed for the card before it is no typing on.
        let guarded = self.typed.is_some_and(|t| now.duration_since(t) < GUARD && self.answer_sent.is_none_or(|sent| t > sent));
        (now, guarded, next)
    }

    /// The window went on to this chat by itself at `at`, and its person may be
    /// in the middle of a word: a card that stands here, or that comes with the
    /// chat, takes their keys and a press no sooner than one that comes while
    /// they type.
    pub fn led_to(&mut self, at: Instant) {
        self.typed = Some(at);
        if let Some(asking) = &mut self.asking {
            (asking.since, asking.guarded, asking.drawn) = (Some(at), true, false);
        }
    }

    /// Whether the card came under a press meant for the one before: a
    /// click, or a key.
    pub(super) fn under_the_press(&self) -> bool {
        self.asking.as_ref().is_some_and(|a| a.next && a.since.is_some_and(|s| s.elapsed() < CLICK))
    }

    /// Whether an answer to the card is on its way.
    pub(super) fn on_its_way(&self) -> bool {
        self.asking.as_ref().is_some_and(|a| self.is_answering(&a.ask))
    }

    /// Whether an answer given here to what `ask` asks is on its way.
    pub(super) fn is_answering(&self, ask: &str) -> bool {
        self.asked.iter().any(|(_, request)| request.str("do") == Some("answer") && request.str("ask") == Some(ask))
    }

    /// An answer was not taken. A question was not answered then, and has all
    /// that was chosen and written for it. The words of the field that went
    /// with an approval's no (`words`) are in it again: its no still, where it
    /// stands.
    pub(super) fn refused(&mut self, request: &J, words: Option<&str>, why: String) {
        if self.keys_not_taken(request, &why) {
            return;
        }
        self.answer_sent = None;
        let ask = request.str("ask").unwrap_or_default();
        if request.get("answers").is_some() {
            return self.not_answered(ask, why);
        }
        if let Some(form) = self.conv.get(ask).filter(|ask| super::fields::has(&ask.j)).map(|ask| ask.j.clone()) {
            self.not_answered(ask, why.clone());
            return self.field_refused(&form, &why);
        }
        self.not_taken = Some(why.clone());
        self.composer.warning = Some(why);
        // Nothing comes along with a yes that was none.
        self.brings.take_if(|_| request.get("copy").is_some());
        // Never dropped: after what stands in the field, if anything. Notes
        // whose plan the chat left since come with them, all as it went.
        let all = request.str("words").filter(|all| self.notes_left(all));
        let Some(words) = all.or(words) else { return };
        let its_own = self.asking.as_ref().is_some_and(|a| a.ask == ask);
        if !its_own {
            self.no_answer();
        }
        let changing = self.composer.editing.is_some();
        if self.composer.empty() && !changing {
            self.composer.set(words);
            self.composer.keep();
        } else if changing || !its_own || self.composer.text().trim() != words.trim() {
            let _ = self.words_to_field(words);
        } else if let Some(asking) = &mut self.asking {
            // The chat's program told them as the draft they were before.
            asking.before = false;
        }
    }

    /// Whether the card's keys are held back now: what is typed on as it
    /// comes is not for it.
    pub(super) fn held_back(&self) -> bool {
        self.guard_ends().is_some() || self.asking.as_ref().is_some_and(|a| !a.drawn)
    }

    /// When the guard ends, for the window to draw again then.
    pub fn guard_ends(&self) -> Option<Instant> {
        let since = self.asking.as_ref().filter(|a| a.guarded)?.since?;
        let typed = self.typed.filter(|t| *t > since).map_or(since, |t| t + PAUSE);
        Some(typed.max(since + GUARD)).filter(|end| *end > Instant::now())
    }

    /// Whether a question card stands over the field and has its keys: one
    /// folded to a line leaves them to it.
    pub fn question_shown(&self) -> bool {
        self.open_ask().is_some_and(|a| a.str("of") == "choose") && !self.folded()
    }

    /// The card as it is shown: with notes that wait on its plan, how many go
    /// along and by which answer.
    pub(super) fn ask_shown(&self) -> Option<Cow<'_, super::model::Item>> {
        let ask = self.open_ask()?;
        let mut shown = match self.notes_with(ask) {
            0 => Cow::Borrowed(ask),
            notes => Cow::Owned(super::plan_notes::with_notes(ask, notes)),
        };
        if of_trust(ask) {
            self.told_of_trust(&mut shown.to_mut().j);
        }
        self.tell_whose(&mut shown);
        if server_asks::is(&ask.j) {
            server_asks::stands(&mut shown.to_mut().j, self.asking.as_ref());
        } else if super::signs::is(&ask.j) && self.page_back_here().is_some() {
            server_asks::opens_again(&mut shown.to_mut().j);
        }
        // Where a command runs, as its program tells it.
        if let Some(folder) = ask.j.str("where").filter(|folder| !folder.is_empty() && ask.str("what").is_empty()) {
            shown.to_mut().j.set("stands", self.conv.host.short(folder));
        }
        if let Some((card, cards)) = self.nth(&ask.id) {
            let shown = &mut shown.to_mut().j;
            shown.set("card", card);
            shown.set("cards", cards);
        }
        Some(shown)
    }

    /// What the question whether a folder is trusted says of it here: the
    /// computer it is on, by its name in this window where there are several,
    /// and which files that stayed behind elsewhere can be brought to it.
    fn told_of_trust(&self, ask: &mut J) {
        let host = &self.conv.host;
        if ask.arr("folders").is_empty() {
            let folder = host.short(ask.str("what").unwrap_or_default());
            let place = if host.called.is_empty() { folder } else { format!("{} · {folder}", host.called) };
            ask.set("what", place);
        } else if !host.called.is_empty() {
            ask.set("on", host.called.as_str());
        }
        let offered = Behind::of(ask);
        let Some((from, folder)) = host.near(&offered.from).map(amid).zip(offered.folder()) else { return };
        let ticked = self.ticked(&offered);
        let tick = |n: usize, path: &str| J::obj().with("n", n).with("path", path).with("on", ticked.is_some_and(|ticked| ticked.has(path)));
        // Which project of the person's they are of is said before the tick: an
        // order names any that it likes.
        let there = |tick: J, more: &str| tick.with("between", " here from ").with("folder", folder.as_str()).with("after", format!(" on {from}{more}"));
        let ticks: Vec<J> = match offered.paths.as_slice() {
            [] => return,
            [path] => vec![there(tick(0, path).with("before", "Copy "), "")],
            several => {
                let listed = self.asking.as_ref().is_some_and(|a| a.listed);
                let open = there(J::obj().with("before", format!("Copy {} files", several.len())).with("on", listed), if listed { "" } else { "…" });
                std::iter::once(open).chain(several.iter().enumerate().filter(|_| listed).map(|(n, path)| tick(n, path))).collect()
            }
        };
        ask.set("ticks", ticks);
    }

    /// What is ticked of what the card offers as it stands: nothing where it
    /// was of another project as that was done.
    fn ticked(&self, offered: &Behind) -> Option<&Behind> {
        self.asking.as_ref().map(|a| &a.ticked).filter(|ticked| ticked.beside(offered))
    }

    /// Brings what the chat's program still wants of the files that a person
    /// ticked here, or tried again, each once. Whatever else it asks for stays
    /// where it is, and so does a file of another project: any program of that
    /// computer can answer where a chat's own does.
    pub(super) fn bring_wanted(&mut self) {
        let wanted: Vec<String> = self.conv.state.arr("wants").iter().filter_map(|want| want.str("path")).map(str::to_owned).collect();
        self.bringing.retain(|path| wanted.contains(path));
        let Some(brings) = &mut self.brings else { return };
        if wanted.is_empty() {
            // All of it came, or was given up: that was what they said yes to.
            self.brings.take_if(|brings| brings.wanted);
            return;
        }
        brings.wanted = true;
        for path in wanted.into_iter().filter(|path| brings.has(path)) {
            if !self.bringing.contains(&path) {
                self.wants.push(Want::Bring { terminal: self.terminal, from: brings.from.clone(), root: brings.root.clone(), path: path.clone() });
                self.bringing.push(path);
            }
        }
    }

    /// A press on Try Again under the note `id`: what it names is brought from
    /// here.
    pub(super) fn bring_again(&mut self, id: &str) {
        self.brings = self.conv.get(id).and_then(|note| tried_again(&self.conv, note));
        self.bringing.clear();
    }

    /// Hands the chat's program a file from another computer, or why it did
    /// not come.
    pub(super) fn handed(&mut self, path: &str, came: Result<String, String>) {
        let request = J::obj().with("do", "bring").with("path", path);
        self.ask(match came {
            Ok(data) => request.with("data", data),
            Err(why) => request.with("failed", why),
        });
    }

    /// How high the card is, uncut, in points; none without one.
    pub fn card_natural(&self, width: f64, scale: f64) -> f64 {
        self.ask_shown().map_or(0., |ask| card_height(&ask, self.asking.as_ref(), width, scale, None))
    }

    /// The approval the card asks, laid out as last measured.
    pub fn approval(&self) -> Option<Approval> {
        let width = self.card_width.get();
        self.ask_shown().filter(|a| a.str("of") == "allow").map(|ask| Approval::of(&ask, width))
    }

    /// Scrolls the card: an approval's command in its box, or what is cut of
    /// a card in a low window, an approval's once its command is at its end.
    pub fn scroll_card(&mut self, dy: f64) {
        if self.open_ask().is_some_and(|a| a.str("of") == "allow")
            && let Some(a) = &mut self.asking
        {
            let most = a.code_rows.saturating_sub(a.code_shown) as f64;
            let to = crate::between(a.code_top - dy / code_row(), 0., most);
            if to != a.code_top {
                a.code_top = to;
                return;
            }
        }
        let Some(cap) = self.card_cap.get() else { return };
        let most = (self.card_full - cap).max(0.);
        self.card_scroll = crate::between(self.card_scroll - dy, 0., most);
    }

    /// Whether an approval's command has rows nobody has seen yet: then a
    /// yes brings the next page of it into sight, and allows nothing.
    fn unseen(&mut self) -> bool {
        let Some(a) = self.asking.as_mut().filter(|a| !a.seen_end) else { return false };
        let most = a.code_rows.saturating_sub(a.code_shown) as f64;
        a.code_top = (a.code_top.floor() + a.code_shown.max(1) as f64).min(most);
        a.reveal = true;
        true
    }

    /// How high the cards over the composer are, in points.
    pub fn cards_height(&self, width: f64, scale: f64) -> f64 {
        self.ask_shown().map_or(0., |ask| card_height(&ask, self.asking.as_ref(), width, scale, self.code_room.get()) + 8.)
    }

    /// Whether what stands in the field is a message of its own and no answer
    /// to an approval, as on the phones: written before that came, one that
    /// waits, being changed, with a quote or a file beside it, which no
    /// answer takes along, or a command.
    pub(super) fn a_message(&self) -> bool {
        let of = &self.composer;
        of.editing.is_some() || !of.quotes.is_empty() || !of.files.is_empty() || self.asking.as_ref().is_some_and(|a| a.before) || self.a_command()
    }

    /// Answers an approval with one of its choices. With a no go the words
    /// begun under it, as what to do instead; a yes leaves them there. The
    /// notes on a plan go with either, before those: with one that is written
    /// still, and with nothing where that cannot be.
    pub fn allow(&mut self, choice: &str) {
        let Some((ask, plan, trust, wordless)) = self.open_ask().map(|a| (a.id.clone(), a.str("plan").to_owned(), of_trust(a), takes_no_words(a))) else { return };
        if choice == TERMINAL {
            return self.wants.push(Want::Terminal(self.terminal));
        }
        if !self.is_live(&ask) {
            return;
        }
        if choice == server_asks::OPEN {
            return self.open_page();
        }
        // What is written for the agent itself is no part of such an answer.
        let no = !wordless && !self.a_message() && self.choices().iter().any(|c| c.0 == choice && c.3);
        let words = if no { self.composer.text().trim().to_owned() } else { String::new() };
        if !self.keep_note() {
            return;
        }
        let with_notes = match self.answer_words(&plan, &words) {
            Ok(words) => words,
            Err(why) => {
                self.not_taken = Some(why.to_owned());
                self.composer.warning = Some(why.to_owned());
                return;
            }
        };
        let mut request = J::obj().with("do", "answer").with("ask", ask).with("choice", choice);
        if !with_notes.is_empty() {
            request.set("words", with_notes);
        }
        // What was ticked is copied after a yes alone.
        let ticked = self.open_ask().filter(|_| trust).and_then(|ask| self.ticked(&Behind::of(&ask.j))).cloned().filter(|ticked| !ticked.paths.is_empty());
        if let Some(ticked) = ticked.filter(|_| !self.choices().iter().any(|c| c.0 == choice && c.3)) {
            request.set("copy", ticked.paths.iter().map(|path| J::from(path.as_str())).collect::<Vec<_>>());
            self.brings = Some(ticked);
        }
        self.answer_sent = Some(Instant::now());
        // Why the one before did not go is over.
        let why = self.not_taken.take();
        self.composer.warning.take_if(|said| why.as_ref() == Some(said));
        let key = self.ask(request);
        self.has_answered();
        if !words.is_empty() {
            self.keep_sent(key, J::obj().with("text", words));
            self.composer.clear();
            self.composer.keep();
        }
    }

    /// The approval's own answers, as its card has them: the main one, the
    /// standing ones, the no.
    fn choices(&self) -> Vec<(String, String, bool, bool)> {
        self.ask_shown().map(|ask| choices_of(&ask)).unwrap_or_default()
    }

    /// What the button of an answer leaves out, for its tip: all that the
    /// agent says of it, and the rules it adds, as the agent has them.
    pub(super) fn choice_tip(&self, id: &str) -> Option<String> {
        let ask = self.ask_shown()?;
        let choice = ask.j.arr("choices").iter().find(|choice| choice.str("id") == Some(id))?;
        let at = choices_of(&ask).iter().position(|choice| choice.0 == id)?;
        let whole = prose(choice.str("name")?);
        let shown = names(&ask, self.card_width.get() - 32.).get(at)?.0.clone();
        let about = choice.str("about").map(prose).filter(|about| !about.trim().is_empty() && !whole.contains(about.as_str()));
        let same = |words: &str| words.trim_end_matches('…').eq_ignore_ascii_case(&shown);
        match about {
            Some(about) if same(&whole) => Some(about),
            Some(about) => Some(format!("{whole}\n{about}")),
            None => Some(whole).filter(|whole| !same(whole) && shown != "Allow Once"),
        }
    }

    /// Whether the answer `choice` is the card's no.
    pub(super) fn says_no(&self, choice: &str) -> bool {
        self.choices().iter().any(|c| c.0 == choice && c.3)
    }

    /// Whether the card has a "no" that words can go with: what only its
    /// Terminal answers has none, and words wait for the turn's end.
    pub fn refusable(&self) -> bool {
        self.choices().iter().any(|c| c.3)
    }

    /// Words instead of an answer: the approval's "no", with them. Not on a
    /// card that takes none, and not those that are a message of their own: a
    /// no without them would answer it in their place.
    pub fn instead(&mut self) -> bool {
        if self.open_ask().is_some_and(takes_no_words) || self.a_message() {
            return false;
        }
        let Some(no) = self.choices().into_iter().find(|c| c.3).map(|c| c.0) else { return false };
        if self.composer.text().trim().is_empty() {
            return false;
        }
        self.allow(&no);
        true
    }

    /// A message of its own goes to wait its turn while an approval asks, by
    /// Return and by the button; words for a card that has no "no" here, too.
    /// A command runs at once. Whether the field holds one of these.
    pub fn behind_the_card(&mut self) -> bool {
        let waits = self.open_ask().is_some_and(|a| a.str("of") == "allow" && !super::signs::is(&a.j) && (self.a_message() || !of_trust(a) && !self.refusable()));
        if !waits || self.composer.empty() {
            return false;
        }
        // Only a message that went says so; one that sends nothing changes
        // nothing, and the words stay their own.
        if self.send(true) {
            self.composer.warning = Some(WAITS.to_owned());
        }
        true
    }

    /// Whether a press on `pick` now is for the card as it is: not for the
    /// one before it, nor for one whose answer is on its way.
    pub(super) fn takes_press(&self, pick: &Pick) -> bool {
        let elsewhere = matches!(pick, Pick::SignIn | Pick::Link(_) | Pick::Copy(_) | Pick::Whose) || matches!(pick, Pick::Choice(id) if id == TERMINAL);
        // Back twice goes back by two, and a step is where it was.
        elsewhere || !self.on_its_way() && !self.under_the_press() && (matches!(pick, Pick::Back | Pick::Step(_) | Pick::Card(_)) || !self.just_came())
    }

    /// Whether what the card shows has only just come to its place.
    fn just_came(&self) -> bool {
        self.asking.as_ref().and_then(|a| a.came).is_some_and(|came| came.elapsed() < CLICK)
    }

    /// A press on a card.
    pub fn card_press(&mut self, pick: &Pick) {
        if !self.takes_press(pick) || self.words_first(super::said::Asked::Card(pick.clone())) {
            return;
        }
        match pick {
            Pick::Choice(id) => {
                // A yes with part of the command unseen shows the next
                // part instead; a no is a no at once.
                if self.says_no(id) || id == TERMINAL || !self.unseen() {
                    self.allow(id);
                }
            }
            Pick::Option(n) => self.option(*n, false),
            Pick::Skip => self.skip_question(),
            Pick::Answer => self.answer_question(),
            Pick::Decline => self.decline_form(),
            Pick::Back => self.turn_question(false),
            Pick::Step(n) => self.go_to_question(*n),
            Pick::Fold => self.fold_question(!self.folded()),
            Pick::Link(to) => match super::view::linked(to) {
                Some((path, line)) => self.press_file(&path, line),
                None if self.open_ask().is_some_and(|ask| super::signs::is(&ask.j)) => self.opens_to_sign_in(to.clone(), None),
                None => self.wants.push(super::view::Want::Open(self.terminal, to.clone())),
            },
            Pick::Copy(code) => self.copy(code.clone(), code.clone()),
            Pick::SignIn => self.sign_in_over_the_field(),
            Pick::Whose => self.go_to_whose(),
            Pick::Card(later) => self.go_to_card(*later),
            Pick::Ticks => {
                if let Some(a) = &mut self.asking {
                    a.listed = !a.listed;
                }
            }
            Pick::Secret(press) => self.press_on_card(*press),
            Pick::Tick(n) => {
                let offered = self.open_ask().map(|ask| Behind::of(&ask.j));
                if let (Some(mut offered), Some(a)) = (offered, &mut self.asking) {
                    let Some(path) = offered.paths.get(*n).cloned() else { return };
                    if !a.ticked.beside(&offered) {
                        offered.paths.clear();
                        a.ticked = offered;
                    }
                    match a.ticked.paths.iter().position(|ticked| *ticked == path) {
                        Some(at) => drop(a.ticked.paths.remove(at)),
                        None => a.ticked.paths.push(path),
                    }
                }
            }
        }
    }

    /// Whether a key is for what is open in the message's field, as without a
    /// card over it: the menu of files or of commands, since what is written
    /// is not whole yet; and Esc that ends the drag or the change of a
    /// waiting message, or gives back what stood in the field before a
    /// message brought up again. The card has none of these.
    fn for_the_field(&self, key: &Key) -> bool {
        let of = &self.composer;
        if key.composing || self.writing_own() || self.answers_helper() {
            return false;
        }
        match (key.code, key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT)) {
            (ESCAPE, 0) => of.menu.is_some() || of.once.is_some() || of.drag.is_some() || of.fills.get() || of.editing.is_some() || of.recall.is_some(),
            (RETURN | ENTER, 0 | modifiers::OPTION) => of.menu.as_ref().is_some_and(super::composer::Menu::takes_return),
            (TAB | UP | DOWN, 0) => of.menu.as_ref().is_some_and(super::composer::Menu::offers),
            _ => false,
        }
    }

    /// Whether the key that allows sends what stands in the field instead:
    /// it is the key that sends, and something is written. A message with a
    /// block of code is sent by it from the block, and so it never allows
    /// beside one, wherever in it the caret is by then.
    fn allow_key_sends(&self) -> bool {
        (sending::held_in(&self.composer.editor) || self.composer.editor.has_code()) && !self.composer.empty()
    }

    /// A key for a card; whether it took it.
    pub fn card_key(&mut self, key: &Key, scale: f64) -> bool {
        // The card the key meets is the one in the conversation now.
        self.follow_ask();
        let Some(ask) = self.open_ask().cloned() else { return false };
        if self.for_the_field(key) {
            return false;
        }
        if self.folded() {
            return self.folded_key(key);
        }
        // What is pressed while an answer is on its way is for no other, nor
        // is what meant the card before.
        if (self.on_its_way() || self.under_the_press()) && (self.question_shown() || matches!(key.code, RETURN | ENTER | ESCAPE)) {
            return true;
        }
        if !self.held_back() && let Some(a) = &mut self.asking {
            a.guarded = false;
        }
        // Its fields have keys of their own, and else they are the message's.
        if super::secret::is(&ask) {
            return self.arrow_to_card(&ask.id, key);
        }
        let held = key.modifiers;
        let enter = matches!(key.code, RETURN | ENTER) && !key.composing;
        let sends = sending::sends(key, sending::held_in(&self.composer.editor));
        if ask.str("of") == "allow" {
            // ⌥⌘Return sends what is written and leads on, here too: the
            // words are no yes, nor is what is being said. With neither it
            // gives the standing answer: "Always allow …".
            if enter && sending::primary(key) && held & modifiers::OPTION != 0 && (!self.composer.empty() || self.saying && !self.note_is_heard()) {
                if !self.held_back() && !key.repeat {
                    self.send_onward();
                }
                return true;
            }
            // ⌘Return allows; Return alone sends words instead, never
            // allows. Where ⌘Return is what sends, it sends the words that
            // stand in the field, and allows nothing.
            if enter && sending::primary(key) && (held & modifiers::OPTION != 0 || !self.allow_key_sends()) {
                if !self.held_back() && !key.repeat && !self.unseen() {
                    // With notes on a plan the no is the main answer, and the
                    // yes no standing one for it.
                    let choices = if held & modifiers::OPTION != 0 { choices_of(&ask) } else { self.choices() };
                    let pick = if held & modifiers::OPTION != 0 {
                        choices.iter().find(|c| !c.2 && !c.3)
                    } else {
                        choices.iter().find(|c| c.2).or(choices.first())
                    };
                    if let Some((id, ..)) = pick.cloned() {
                        self.allow(&id);
                    }
                }
                return true;
            }
            // Escape with nothing written is Don't Allow, at once.
            if key.code == ESCAPE && !key.composing && held & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT) == 0 && self.composer.text().trim().is_empty() {
                if !self.held_back() && !key.repeat && let Some((no, ..)) = self.choices().into_iter().find(|c| c.3) {
                    self.allow(&no);
                }
                return true;
            }
            // Under a sign-in's the field is that of a chat at rest.
            if super::signs::is(&ask.j) {
                return self.arrow_to_card(&ask.id, key);
            }
            if sends && self.a_message() && !self.composer.empty() {
                if !key.repeat {
                    self.behind_the_card();
                }
                return true;
            }
            if sends && !of_trust(&ask) {
                if !self.held_back() && !key.repeat {
                    self.send_or_answer();
                }
                return true;
            }
            return self.arrow_to_card(&ask.id, key);
        }
        self.question_key(key, scale)
    }

    /// Draws the card over the composer, upwards from `foot`; what can be
    /// pressed, and the top of what was drawn. It is drawn again, alone,
    /// over a Pane faded for not having the keys: a card that waits stands
    /// out there too.
    pub fn paint_cards(&mut self, p: &mut Paint<'_, '_>, t: &Theme, column: Rect, foot: i32) -> (Vec<(Pick, Rect)>, i32) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = t.chrome;
        let width = f64::from(column.width) / scale;
        self.card_width.set(width);
        let mut hits = vec![];
        let mut y = foot;
        self.card_rect = None;
        self.card_folders.clear();
        let hover = self.card_hover.clone();
        if let Some(ask) = self.ask_shown().map(Cow::into_owned) {
            let allow = ask.str("of") == "allow";
            let natural = card_height(&ask, self.asking.as_ref(), width, scale, self.code_room.get());
            self.card_full = natural;
            let cap = self.card_cap.get().filter(|c| *c < natural);
            let h = px(cap.unwrap_or(natural));
            let card = Rect { x: column.x, y: y - px(8.) - h, width: column.width, height: h };
            self.card_rect = Some(card);
            y = card.y;
            let dark = t.is_dark();
            let face = tint(super::view::composer_face(t), 0xff);
            p.marks.push(Mark::Shadow { x: card.x, y: card.y + px(6.), width: card.width as u16, height: card.height as u16, radius: px(18.) as u16, soft: px(22.) as u16, color: if dark { [0, 0, 0, 0x26] } else { [0x1a, 0x26, 0x40, 0x14] } });
            let ring = px(0.5).max(1);
            p.fill(Rect { x: card.x - ring, y: card.y - ring, width: card.width + 2 * ring, height: card.height + 2 * ring }, 18.5, if dark { c.edge } else { [0, 0, 0, 0x12] });
            p.fill(card, 18., face);
            // An approval that is cut scrolls whole, its command in sight at
            // first; of a question the title and the buttons stay.
            let approval = allow.then(|| Approval::of(&ask, width));
            let cut = approval.as_ref().zip(cap).map(|(a, cap)| {
                if self.asking.as_mut().is_some_and(|state| std::mem::take(&mut state.reveal)) {
                    self.card_scroll = a.code_at() - 12.;
                }
                self.card_scroll = crate::between(self.card_scroll, 0., natural - cap);
                (natural - cap, Rect { x: card.x + px(8.), y: card.y + px(8.), width: card.width - px(16.), height: card.height - px(16.) })
            });
            let card = if cut.is_some() { Rect { y: card.y - px(self.card_scroll), height: px(natural), ..card } } else { card };
            let cut_to = cut.map(|(_, sight)| sight);
            if cut.is_some() {
                p.marks.push(Mark::Clip(cut_to));
            }
            let inner = Rect { x: card.x + px(16.), y: card.y + px(15.), width: card.width - px(32.), height: card.height - px(29.) };
            let questions = ask.j.arr("questions");
            let (code_top, at) = self.asking.as_ref().map_or((0., 0), |a| (a.code_top, a.question));
            let question = questions.get(at).cloned();
            let guard = self.held_back();
            let line = |k: usize, h: f64| Rect { x: inner.x + px(26.), y: inner.y + px(h * k as f64), width: inner.width - px(26.), height: px(h) };
            if super::secret::is(&ask) {
                self.paint_keys(p, t, &ask, card, natural, &mut hits);
                return (hits, y);
            }
            p.sized(Rect { width: px(17.), height: px(20.), ..inner }, Icon::Question, 17., c.status[2]);
            if let Some(a) = approval {
                // Cut and fetched whole, it is all there is to see.
                let for_good = a.cut && self.whole_got.as_deref() == Some(ask.id.as_str());
                let coming = a.cut && !for_good;
                let shown = a.shown(self.code_room.get());
                let rows = a.code.len();
                let most = rows.saturating_sub(shown) as f64;
                let top = crate::between(code_top, 0., most);
                let seen = |r: Rect| cut_to.map_or(r, |sight| meet(r, sight));
                let code = Rect { x: inner.x, y: card.y + px(a.code_at() + 10.), width: inner.width, height: px(code_row() * shown as f64) };
                if let Some(state) = &mut self.asking {
                    (state.code_top, state.code_rows, state.code_shown) = (top, rows, shown);
                    // What came cut has no end to see until it is whole.
                    state.seen_end |= top + 0.01 >= most && !coming && seen(code).height == code.height;
                }
                for (k, words) in a.title.iter().enumerate() {
                    p.text(line(k, 20.), words, Style::Strong, Align::Start, c.label);
                }
                in_front::paint(p, t, line(0, 20.), inner.x + inner.width, &ask, hover.as_ref(), &mut hits);
                if !a.beside.is_empty() {
                    let aw = px(text::wide(Style::Message, &a.beside));
                    p.text(Rect { x: inner.x + inner.width - px(a.others) - aw, width: aw + 2, ..line(0, 20.) }, &a.beside, Style::Message, Align::Start, c.tertiary);
                }
                let mut at = inner.y + px(20. * a.title.len() as f64);
                if !a.under.is_empty() {
                    at += px(2.);
                    for (k, words) in a.under.iter().enumerate() {
                        let row = Rect { y: at + px(18. * k as f64), height: px(18.), ..line(0, 18.) };
                        p.text(row, words, Style::Message, Align::Start, c.tertiary);
                        if let Some(folder) = a.folders.get(k) {
                            self.card_folders.push((seen(row), folder.clone(), words.clone()));
                        }
                    }
                    at += px(18. * a.under.len() as f64);
                }
                if let Some(whose) = &a.whose {
                    let pressed = super::whose::paint(p, t, Rect { y: at, height: px(super::whose::HIGH), ..line(0, 20.) }, whose, hover == Some(Pick::Whose));
                    if whose.1 && seen(pressed).height > 0 {
                        hits.push((Pick::Whose, seen(pressed)));
                    }
                    at += px(super::whose::HIGH);
                }
                if !a.says.is_empty() {
                    for (k, words) in a.says.iter().enumerate() {
                        p.text(Rect { y: at + px(SAYS.0 - SAYS.1 + SAYS.1 * k as f64), ..line(0, 18.) }, words, Style::Entry, Align::Start, c.secondary);
                    }
                    at += px(SAYS.0 + SAYS.1 * (a.says.len() - 1) as f64);
                }
                if !a.goes.is_empty() {
                    let row = Rect { x: inner.x + px(1.), y: at + px(GOES.0), width: px(12.), height: px(GOES.1) };
                    p.sized(row, Icon::Chat, 12., c.secondary);
                    for (k, words) in a.goes.iter().enumerate() {
                        p.text(Rect { x: inner.x + px(GOES_IN), y: row.y + px(GOES.2 * k as f64), width: inner.width - px(GOES_IN), ..row }, words, Style::Message, Align::Start, c.secondary);
                    }
                    at += px(GOES.0 + GOES.1 + GOES.2 * (a.goes.len() - 1) as f64);
                }
                if rows > 0 {
                    let pre = Rect { x: inner.x, y: at + px(11.), width: inner.width, height: px(20. + code_row() * shown as f64) };
                    p.fill(pre, 10., tint(ground(t), 0xff));
                    let sight = Rect { x: pre.x, y: pre.y + px(10.), width: pre.width, height: px(code_row() * shown as f64) };
                    p.marks.push(Mark::Clip(Some(seen(sight))));
                    let first = top.floor() as usize;
                    for k in first..(first + shown + 1).min(rows) {
                        // Down to where the next begins, whatever the size.
                        let from = px(code_row() * (k as f64 - top));
                        let r = Rect { x: pre.x + px(12.), y: sight.y + from, width: pre.width - px(24.), height: px(code_row() * (k as f64 + 1. - top)) - from };
                        match a.diff.get(k) {
                            Some((number, sign, pieces)) => {
                                // A row of an edit: its ground green or red,
                                // its number and sign, the file's colours.
                                if *sign != 0 {
                                    let ink = if *sign > 0 { c.status[3] } else { c.status[4] };
                                    p.fill(Rect { x: pre.x, width: pre.width, ..r }, 0., tint(ink, 0x24));
                                }
                                p.text(Rect { width: px(32.), ..r }, number, Style::Diff, Align::End, c.tertiary);
                                let mark = match sign {
                                    1 => "+",
                                    -1 => "−",
                                    _ => "",
                                };
                                p.text(Rect { x: r.x + px(40.), width: px(12.), ..r }, mark, Style::Diff, Align::Start, c.secondary);
                                text::paint_pieces(p, t, pieces, Style::Diff, Rect { x: r.x + px(DIFF_TEXT), width: r.width - px(DIFF_TEXT), ..r });
                            }
                            None => a.tones.get(k).into_iter().for_each(|row| text::paint_pieces(p, t, row, Style::Diff, r)),
                        }
                    }
                    p.marks.push(Mark::Clip(cut_to));
                    if shown < rows {
                        fade_edges(p, sight, top, most, tint(ground(t), 0xff));
                    }
                    at = pre.y + pre.height;
                    if shown < rows || a.cut {
                        let below = rows - (top.ceil() as usize + shown).min(rows);
                        let says = match below {
                            0 if for_good => "Only the first 4 MB are shown.".to_owned(),
                            0 if coming => "The rest of it is on its way…".to_owned(),
                            0 => String::new(),
                            n => format!("{n} more line{} ↓", if n == 1 { "" } else { "s" }),
                        };
                        p.text(Rect { x: inner.x, y: at + px(6.), width: inner.width, height: px(18.) }, &says, Style::Entry, Align::Start, c.label);
                        at += px(6. + 18.);
                    }
                }
                if !a.partial.is_empty() {
                    at += px(8.);
                    for (k, words) in a.partial.iter().enumerate() {
                        p.text(Rect { x: inner.x, y: at + px(18. * k as f64), width: inner.width, height: px(18.) }, words, Style::Entry, Align::Start, c.label);
                    }
                    at += px(18. * a.partial.len() as f64);
                }
                if !a.why.is_empty() {
                    at += px(8.);
                    for (k, words) in a.why.iter().enumerate() {
                        p.text(Rect { x: inner.x, y: at + px(18. * k as f64), width: inner.width, height: px(18.) }, words, Style::Entry, Align::Start, c.secondary);
                    }
                    at += px(18. * a.why.len() as f64);
                }
                if !a.ticks.is_empty() {
                    at += px(TICKS_GAP);
                    for (k, (pick, words, on)) in a.ticks.iter().enumerate() {
                        let row = Rect { x: inner.x, y: at + px(TICK * k as f64), width: px(TICK_IN + text::wide(Style::Entry, words) + if *pick == Pick::Ticks { 20. } else { 6. }).min(inner.width), height: px(TICK) };
                        let lit = hover.as_ref() == Some(pick);
                        let words_at = Rect { x: row.x + px(TICK_IN), width: row.width - px(TICK_IN), ..row };
                        if *pick == Pick::Ticks {
                            p.sized(Rect { width: px(15.), ..row }, Icon::File, 15., c.secondary);
                            p.sized(Rect { x: words_at.x + px(text::wide(Style::Entry, words) + 6.), width: px(12.), ..row }, if *on { Icon::Up } else { Icon::Down }, 11., c.tertiary);
                        } else {
                            check(p, Rect { y: row.y + (row.height - px(15.)) / 2, width: px(15.), height: px(15.), ..row }, *on, State::hover(lit), t);
                        }
                        p.text(words_at, words, Style::Entry, Align::Start, c.label);
                        let pressed = seen(row);
                        if pressed.height > 0 {
                            hits.push((pick.clone(), pressed));
                        }
                    }
                }
                // The buttons at the foot, side by side: the main one first,
                // the no last, and the way to the Terminal, which is no
                // answer, at the far end; when they do not go on one row, the
                // main one and the no, and the others under them.
                let choices = choices_of(&ask);
                let mut top = f64::from(card.height) / scale - 14. - a.buttons();
                let wrapped = a.rows.len() > 1;
                let place = |n: &usize| choices.get(*n).map_or(0, |c| if c.0 == TERMINAL && !c.2 { 2 } else { usize::from(c.3 && !c.2) });
                for (ns, tall) in a.rows.iter().zip(&a.tall) {
                    let row = Rect { x: inner.x, y: card.y + px(top), width: inner.width, height: px(*tall) };
                    top += tall + 8.;
                    let mut x = row.x;
                    let mut order = ns.clone();
                    if !wrapped {
                        order.sort_by_key(place);
                    }
                    for n in order {
                        let Some(choice) = choices.get(n) else { continue };
                        let ((name, key), id, main) = (&a.names[n], choice.0.clone(), choice.2);
                        let w = px(button_width(name, key, main)).min(row.width);
                        let apart = !wrapped && !main && id == TERMINAL;
                        let b = Rect { x: if apart { x.max(row.x + row.width - w) } else { x }, width: w, ..row };
                        // It has no key while that sends what is written, or
                        // keeps a note: the button keeps its place, and says
                        // nothing untrue. Nor where there is no room for more
                        // than its name.
                        let sends = self.allow_key_sends() || !main && !choice.3 && !self.composer.empty();
                        let key = if sends || self.writes_note() || button_width(name, key, main) > f64::from(row.width + 1) / scale { "" } else { key };
                        // The way to the Terminal is no answer.
                        let kind = if main { Kind::Main } else if id == TERMINAL { Kind::Quiet } else { Kind::Plain };
                        button(p, t, b, name, key, kind, hover.as_ref() == Some(&Pick::Choice(id.clone())), guard);
                        let pressed = seen(b);
                        if pressed.height > 0 {
                            hits.push((Pick::Choice(id), pressed));
                        }
                        x = b.x + b.width + px(7.);
                    }
                }
                if let Some((most, sight)) = cut {
                    p.marks.push(Mark::Clip(None));
                    fade_edges(p, sight, self.card_scroll, most, face);
                }
            } else if self.folded() {
                self.paint_folded(p, t, &ask, card, &mut hits);
            } else if let Some(q) = question {
                self.paint_question(p, t, &ask, &q, card, natural, &mut hits);
            }
        }
        (hits, y)
    }

    /// The cards in words, for the control channel.
    pub fn describe_cards(&self, out: &mut String) {
        use std::fmt::Write as _;
        if let Some(ask) = self.open_ask() {
            let asking = self.asking.as_ref();
            let question = asking.map_or(0, |a| a.question);
            let at = asking.map_or(0, |a| a.at);
            let chosen = asking.and_then(|a| a.chosen.get(question)).map(|l| l.join(",")).unwrap_or_default();
            let _ = writeln!(out, "talk-ask {} 0 0 0 0 {} {} question {} at {} chosen {} guarded {}", ask.id, ask.str("of"), ask.str("title"), question + 1, at, chosen, self.held_back());
            if self.folded() {
                let _ = writeln!(out, "talk-folded {} 0 0 0 0", ask.id);
            }
            if let Some((card, cards)) = self.nth(&ask.id) {
                let _ = writeln!(out, "talk-waiting {} 0 0 0 0 {card} of {cards}", ask.id);
            }
            if let Some((whose, leads, _)) = self.ask_shown().as_deref().and_then(super::whose::of) {
                let _ = writeln!(out, "talk-whose {} 0 0 0 0 {whose}{}", ask.id, if leads { " (leads there)" } else { "" });
            }
            if ask.str("of") == "choose" {
                if let Some(aside) = aside_of(ask, question, self.card_width.get(), self.folded()) {
                    let _ = writeln!(out, "talk-one-of {} 0 0 0 0 {aside}", ask.id);
                }
                if let Some(n) = asking.filter(|a| a.pointed).map(|a| a.at + 1) {
                    let _ = writeln!(out, "talk-pointed {} 0 0 0 0 {n}", ask.id);
                }
                for (n, told) in asking.and_then(|a| InTurn::of(ask, a, self.card_width.get())).iter().flat_map(InTurn::told).enumerate() {
                    let _ = writeln!(out, "talk-in-turn {} 0 0 0 0 {told}", n + 1);
                }
            }
            if let Some(said) = asking.and_then(|a| a.said.as_deref()) {
                let _ = writeln!(out, "talk-refused {} 0 0 0 0 {said}", ask.id);
            }
            if let Some((line, wrong)) = asking.and_then(Asking::field_line) {
                let _ = writeln!(out, "talk-field-line {} 0 0 0 0 {}{line}", ask.id, if wrong { "wrong: " } else { "" });
            }
            if self.is_answering(&ask.id) {
                let _ = writeln!(out, "talk-answering {} 0 0 0 0", ask.id);
            }
            // One's own words, in the field under the card.
            if let Some(r) = self.own_field().map(|_| self.dock.field).filter(|_| !self.writing_own()) {
                let _ = writeln!(out, "talk-card own {} {} {} {}", r.x, r.y, r.width, r.height);
            }
            if let Some((a, own)) = asking.and_then(|a| Some((a, a.own.get(question).filter(|own| own.on || !own.blank())?))) {
                let r = self.dock.field;
                let _ = writeln!(out, "talk-own {} {} {} {} {} {} {}", ask.id, r.x, r.y, r.width, r.height, if a.writing { "written" } else if own.on { "kept" } else { "left" }, own.words.field.value.replace('\n', "⏎"));
                if ask.j.arr("questions").get(question).is_some_and(|q| a.note_of(question, q).is_some()) {
                    let _ = writeln!(out, "talk-goes {} 0 0 0 0 {}", ask.id, super::beside::ALONG);
                }
            }
        }
        if let (Some(a), Some(ask)) = (self.approval(), self.open_ask()) {
            let state = self.asking.as_ref();
            let (top, shown, seen) = state.map_or((0., 0, false), |s| (s.code_top, s.code_shown, s.seen_end));
            let _ = writeln!(out, "talk-code {} 0 0 0 0 rows {} shown {shown} top {} seen {seen} title {} | {}", ask.id, a.code.len(), top.round(), a.title.join("⏎"), a.code.join("⏎"));
        }
        // An approval's answers as they are named; with notes on its plan,
        // how many go along.
        if let Some(ask) = self.ask_shown().filter(|ask| ask.str("of") == "allow") {
            if let Some(goes) = self.approval().map(|approval| approval.goes).filter(|goes| !goes.is_empty()) {
                let _ = writeln!(out, "talk-goes {} 0 0 0 0 {}", ask.id, goes.join(" "));
            }
            for (pick, words, on) in self.approval().into_iter().flat_map(|approval| approval.ticks) {
                let _ = writeln!(out, "talk-tick {} 0 0 0 0 {} {words}", if let Pick::Tick(n) = pick { (n + 1).to_string() } else { "all".to_owned() }, if on { "on" } else { "off" });
            }
            let names = names(&ask, self.card_width.get() - 32.);
            for (choice, (name, _)) in choices_of(&ask).iter().zip(names) {
                let _ = writeln!(out, "talk-choice {} 0 0 0 0 {name}{}", choice.0, if choice.2 { " (main)" } else { "" });
                if let Some(whole) = self.choice_tip(&choice.0) {
                    let _ = writeln!(out, "talk-choice-whole {} 0 0 0 0 {}", choice.0, whole.replace('\n', "⏎"));
                }
            }
        }
        if let Some(r) = self.card_rect {
            let cut = self.card_cap.get().map_or(0., |cap| self.card_full - cap);
            let _ = writeln!(out, "talk-card card {} {} {} {} cut {} scrolled {}", r.x, r.y, r.width, r.height, cut.round(), self.card_scroll.round());
        }
        if let Some(moved) = self.asking.as_ref().map(|a| a.moved).filter(|moved| moved.place.width > 0) {
            let (r, at, most) = (moved.place, moved.at, moved.most);
            let _ = writeln!(out, "talk-preview {} {} {} {} {} at {} {} of {} {}", moved.of.1 + 1, r.x, r.y, r.width, r.height, at.0.round(), at.1.round(), most.0.round(), most.1.round());
        }
        self.describe_keys(out);
        for (n, (r, folder, _)) in self.card_folders.iter().enumerate() {
            let _ = writeln!(out, "talk-folder {n} {} {} {} {} {folder}", r.x, r.y, r.width, r.height);
        }
        for (pick, r) in &self.card_hits {
            let name = match pick {
                Pick::Choice(id) => format!("choice-{id}"),
                Pick::Option(n) => format!("option-{}", n + 1),
                Pick::Skip => "skip".into(),
                Pick::Answer => "answer".into(),
                Pick::Decline => "decline".into(),
                Pick::Back => "back".into(),
                Pick::Step(n) => format!("step-{}", n + 1),
                Pick::Fold => "fold".into(),
                Pick::Link(to) => format!("link {to}"),
                Pick::Copy(_) => "copy".into(),
                Pick::SignIn => "sign-in".into(),
                Pick::Whose => "whose".into(),
                Pick::Card(later) => if *later { "later" } else { "earlier" }.into(),
                Pick::Tick(n) => format!("tick-{}", n + 1),
                Pick::Ticks => "ticks".into(),
                Pick::Secret(press) => press.name(),
            };
            let _ = writeln!(out, "talk-card {name} {} {} {} {}", r.x, r.y, r.width, r.height);
        }
    }
}

/// The folders it asks about, where it is more than one: `what` has them in
/// one line then.
pub(super) fn folders_of(ask: &super::model::Item) -> impl Iterator<Item = &str> {
    ask.j.arr("folders").iter().filter_map(J::as_str)
}

/// The files that stayed behind on the computer it names, by their paths.
fn behind(ask: &J) -> Vec<&str> {
    ask.arr("private").iter().filter_map(|file| file.str("path")).filter(|path| !path.is_empty()).collect()
}

/// Whether it asks for trust in the folder, before the agent begins. No
/// words go with that answer: what is written waits for the agent.
pub fn of_trust(ask: &super::model::Item) -> bool {
    ask.j.flag("trust")
}

/// Whether what stands in the field is for the agent alone, and no answer to
/// the card: that asks for trust, or is one of a sign-in.
pub(super) fn takes_no_words(ask: &super::model::Item) -> bool {
    of_trust(ask) || super::signs::is(&ask.j)
}

/// What the button of each of its answers says, in a card with `width` points
/// for them, and the key it names: short words, for an agent names what allows
/// more than this once in a sentence. Where they stand beside each other so,
/// all that such an answer allows is named, else the first of it.
fn names(ask: &super::model::Item, width: f64) -> Vec<(String, &'static str)> {
    let choices = choices_of(ask);
    let of_plan = !ask.str("plan").is_empty() || ask.str("title") == "Start on this plan?";
    let more = choices.iter().any(|(id, _, main, no)| !main && !no && id != TERMINAL);
    let said = |most: usize| {
        let name = |(_, name, main, no): &(String, String, bool, bool)| match (*main, *no) {
            // The one beside it allows more.
            (true, _) if more && name == "Allow" => "Allow Once".to_owned(),
            // It asks for nothing before it is given.
            (_, true) => name.trim_end_matches('…').to_owned(),
            _ if of_plan => standing::of_plan(name),
            _ => standing::short(name, most),
        };
        choices.iter().map(|choice| (name(choice), if choice.2 { ALLOW_KEY } else { "" })).collect::<Vec<_>>()
    };
    let long = said(standing::LONG);
    if beside(&long) <= width { long } else { said(standing::SHORT) }
}

/// How wide buttons are beside each other.
fn beside(names: &[(String, &'static str)]) -> f64 {
    names.iter().map(|(name, key)| button_width(name, key, false)).sum::<f64>() + 7. * names.len().saturating_sub(1) as f64
}

/// How high a card is for a column `width` points wide, with room for
/// at most `room` rows of an approval's command.
/// How high a card is, in points: one's own words for a question are in
/// the field under it, so the scale changes nothing of it.
fn card_height(ask: &super::model::Item, asking: Option<&Asking>, width: f64, _scale: f64, room: Option<usize>) -> f64 {
    if ask.str("of") == "allow" {
        let a = Approval::of(ask, width);
        return a.height(a.shown(room));
    }
    if super::secret::is(ask) {
        return super::secret::Card::of(ask, asking, width).height();
    }
    if asking.is_some_and(|a| a.folded) {
        return FOLDED;
    }
    let at = asking.map_or(0, |a| a.question);
    let question = ask.j.arr("questions").get(at).cloned().unwrap_or_default();
    let foot = asking.and_then(|a| InTurn::of(ask, a, width)).map_or(0., |in_turn| in_turn.high());
    let others = in_front::wide(ask);
    Laid::of(&question, (aside_of(ask, at, width, false).as_deref(), others), super::whose::of(ask).is_some(), width).height(said_lines(asking, width).len(), foot)
}

/// An approval's answers, each its id, its name, and whether it is the main
/// one or the no. What can be answered only in the Terminal has the way there
/// in their place.
pub(super) fn choices_of(ask: &super::model::Item) -> Vec<(String, String, bool, bool)> {
    let of = |c: &J| Some((c.str("id")?.to_owned(), c.str("name")?.to_owned(), c.flag("main"), c.flag("no")));
    let mut choices: Vec<_> = ask.j.arr("choices").iter().filter_map(of).collect();
    if let Some((id, name, ..)) = ask.j.get("action").and_then(of).filter(|action| action.0 == TERMINAL) {
        choices.push((id, name, choices.is_empty(), false));
    }
    choices
}

/// An approval's buttons in rows, `width` points wide: on one row while
/// they go on it; else the main one and the "no" first, each on a row of
/// its own where they do not go on one, and the others on rows under them.
fn allow_rows(choices: &[(String, String, bool, bool)], names: &[(String, &'static str)], width: f64) -> Vec<Vec<usize>> {
    let wide = |n: usize| button_width(&names[n].0, names[n].1, choices[n].2);
    let ends: Vec<usize> = (0..choices.len()).filter(|n| choices[*n].2 || choices[*n].3).collect();
    let others: Vec<usize> = (0..choices.len()).filter(|n| !ends.contains(n)).collect();
    if beside(names) <= width {
        return vec![(0..choices.len()).collect()];
    }
    let both = ends.iter().map(|n| wide(*n)).sum::<f64>() + 7. * ends.len().saturating_sub(1) as f64;
    let mut rows = if both <= width { vec![ends] } else { ends.into_iter().map(|n| vec![n]).collect() };
    let mut row: Vec<usize> = vec![];
    let mut used = 0.;
    for n in others {
        let w = wide(n);
        if !row.is_empty() && used + 7. + w > width {
            rows.push(std::mem::take(&mut row));
            used = 0.;
        }
        used += if row.is_empty() { w } else { 7. + w };
        row.push(n);
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

/// The ground of a box on a card, of a command or of what shows a choice.
pub(super) fn ground(t: &Theme) -> [u8; 3] {
    let face = super::view::composer_face(t);
    std::array::from_fn(|i| ((u16::from(face[i]) * (255 - 0x0f) + u16::from(t.chrome.label[i]) * 0x0f) / 255) as u8)
}

/// The inside of a cut card fades at an edge with more beyond it.
pub(super) fn fade_edges(p: &mut Paint<'_, '_>, inside: Rect, scroll: f64, most: f64, face: [u8; 4]) {
    let step = (1.5 * p.scale).round().max(1.) as i32;
    let steps = 5;
    for s in 0..steps {
        let alpha = (255 * (steps - s) / (steps + 1)) as u8;
        let ink = [face[0], face[1], face[2], alpha];
        if scroll > 0.5 {
            p.fill(Rect { x: inside.x + step, y: inside.y + s * step, width: inside.width - 2 * step, height: step }, 0., ink);
        }
        if scroll < most - 0.5 {
            p.fill(Rect { x: inside.x + step, y: inside.y + inside.height - (s + 1) * step, width: inside.width - 2 * step, height: step }, 0., ink);
        }
    }
}

pub(super) fn meet(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    Rect { x, y, width: (right - x).max(0), height: (bottom - y).max(0) }
}

pub(super) fn button_width(name: &str, key: &str, _main: bool) -> f64 {
    13. + text::wide(Style::Heading, name) + if key.is_empty() { 0. } else { 8. + text::wide(Style::Heading, key) } + 13.
}

/// An answer's words in the lines its button has in a card `width` wide.
fn name_lines(name: &str, width: f64) -> Vec<String> {
    if button_width(name, "", false) <= width { vec![name.to_owned()] } else { text::wrap_words(name, Style::Heading, width - 26.) }
}

/// A card's button: the answer the card is for is the blue main action
/// (`Kind::Main`), white words on the accent; the others plain, or quiet
/// as Skip is. Its words on two lines where one is too narrow, and its key
/// after them, fainter.
#[allow(clippy::too_many_arguments)]
pub(super) fn button(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, name: &str, key: &str, kind: Kind, lit: bool, guard: bool) {
    let c = &t.chrome;
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let main = kind == Kind::Main;
    let state = State { hover: lit, off: main && guard, ..State::REST };
    crate::app::look::button(p, r, "", None, kind, state, t);
    let (face, ink) = match kind {
        Kind::Main => (t.blue(), [0xff; 3]),
        Kind::Quiet => (t.plane(1), if lit { c.label } else { c.secondary }),
        _ => (t.plane(2), c.label),
    };
    let lines = name_lines(name, f64::from(r.width + 1) / scale);
    if key.is_empty() && lines.len() > 1 {
        let top = r.y + (r.height - px(17.) * lines.len() as i32) / 2;
        for (k, line) in lines.iter().enumerate() {
            p.text(Rect { x: r.x + px(13.), y: top + px(17.) * k as i32, width: r.width - px(26.) + 2, height: px(17.) }, line, Style::Heading, Align::Start, ink);
        }
        return;
    }
    let nw = px(text::wide(Style::Heading, name));
    // In the middle where its key's room is empty.
    let start = if key.is_empty() { px(13.).max((r.width - nw) / 2) } else { px(13.) };
    p.text(Rect { x: r.x + start, width: nw + 2, ..r }, name, Style::Heading, Align::Start, ink);
    if !key.is_empty() {
        let quiet = std::array::from_fn(|i| ((u16::from(face[i]) + u16::from(ink[i])) / 2) as u8);
        p.text(Rect { x: r.x + px(13. + 8.) + nw, width: r.width - nw - px(21.), ..r }, key, Style::Heading, Align::Start, quiet);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn a_long_answer_goes_on_in_its_button_and_what_only_the_screen_broke_has_no_sign() {
        let ask = |more: &str| {
            let long = "Yes, and let it write wherever it likes in the folders of this project until the end of the day";
            let j = J::parse(&format!(r#"{{"id":"a","kind":"ask","of":"allow","state":"open","title":"Run this command?","code":"mkdir -p notes &&\n ls"{more},"choices":[{{"id":"1","name":"Allow","main":true}},{{"id":"2","name":"{long}","standing":true}},{{"id":"3","name":"Don’t Allow","no":true}}]}}"#)).unwrap();
            super::super::model::Item::of(j, 1).unwrap()
        };
        let wide = Approval::of(&ask(""), 1200.);
        assert_eq!((wide.rows.len(), &wide.tall[..]), (1, &[32.][..]));
        let narrow = Approval::of(&ask(""), 420.);
        let more = 17. * (name_lines(&narrow.names[1].0, 388.).len() - 1) as f64;
        assert!(more > 0.);
        assert_eq!((narrow.rows.len(), &narrow.tall[..]), (2, &[32., 32. + more][..]));
        assert!(narrow.code[0].ends_with('␊'), "{:?}", narrow.code);
        // All that is drawn has its place: each line is seventeen points more.
        let one = Approval { tall: vec![32., 32.], ..Approval::of(&ask(""), 420.) };
        assert_eq!(narrow.height(2) - one.height(2), more);
        let drawn = Approval::of(&ask(r#","drawn":true"#), 420.);
        assert_eq!(drawn.code, ["mkdir -p notes &&", " ls"]);
        // In a column too narrow for them side by side the yes and the no
        // are each on a row, and nothing of a row goes past its end.
        assert_eq!(Approval::of(&ask(""), 191.).rows, [[0], [2], [1]]);
        for width in (120..700).step_by(7).map(f64::from) {
            let card = Approval::of(&ask(""), width);
            let named = ["Allow Once", "", "Don’t Allow"];
            for row in card.rows.iter().filter(|row| row.len() > 1) {
                let used: f64 = row.iter().filter(|n| **n != 1).map(|n| button_width(named[*n], if *n == 0 { ALLOW_KEY } else { "" }, *n == 0) + 7.).sum();
                assert!(used - 7. <= width - 32., "{width}: {row:?}");
            }
            assert_eq!(card.rows.iter().flatten().count(), 3, "{width}");
        }
    }

    /// What it is for is read right under what is asked, and what else is
    /// said of it right before the answer; a long reason stays whole under
    /// the command. The folder it runs in is beside what is asked.
    #[test]
    fn a_reason_is_read_before_the_command_and_what_else_is_said_before_the_answer() {
        let card = |more: &str, width: f64| {
            let j = J::parse(&format!(r#"{{"id":"a","kind":"ask","of":"allow","state":"open","title":"Run this command?"{more},"choices":[{{"id":"1","name":"Allow","main":true}},{{"id":"3","name":"Don’t Allow","no":true}}]}}"#)).unwrap();
            Approval::of(&super::super::model::Item::of(j, 1).unwrap(), width)
        };
        let two = card(r#","code":"rm -rf dist","why":"Remove what was built\nRuns outside the sandbox.""#, 700.);
        assert_eq!((two.says.join("|"), two.why.join("|")), ("Remove what was built".to_owned(), "Runs outside the sandbox.".to_owned()));
        let long = format!(r#","code":"rm -rf dist","why":"{}""#, "It is told at length. ".repeat(20));
        assert_eq!((card(&long, 420.).says.len(), card(&long, 420.).why.len() > SAYS_MOST), (0, true));
        // One of two sentences is read first in a narrow pane, too.
        let short = card(&format!(r#","code":"rm -rf dist","why":"{}""#, "It is told at length. ".repeat(10)), 380.);
        assert!((4..=SAYS_MOST).contains(&short.says.len()) && short.why.is_empty(), "{:?}", short.says);
        // With nothing between them it is one.
        let bare = card(r#","why":"It may then write in /srv.\nIt may then read /etc.""#, 700.);
        assert_eq!((bare.says.len(), bare.why.len()), (2, 0));
        let whose = card(r#","code":"ls","whose":"For a sub-agent: Survey","leads":true,"stands":"~/Developer/orbit""#, 700.);
        assert_eq!((whose.whose, whose.beside.as_str(), whose.says.len()), (Some(("For a sub-agent: Survey".to_owned(), true, Icon::Agent)), "~/Developer/orbit", 0));
        // Each line of it has its height.
        let (none, some) = (card(r#","code":"ls""#, 700.), card(r#","code":"ls","whose":"For a sub-agent","why":"To see\nMore""#, 700.));
        assert_eq!(some.height(1) - none.height(1), super::super::whose::HIGH + SAYS.0 + 8. + 18.);
    }

    /// Its answers are said in few words: the yes is for this once where
    /// another allows more, what that allows is named, whole while all stand
    /// beside each other, and none promises a step that does not come.
    #[test]
    fn the_answers_are_short_and_say_for_what() {
        let several = "Yes, and don't ask again for rm -rf dist and ./build.sh --production commands in /private/tmp/labs/3/home/hava-durumu";
        let ask = |choices: &str, more: &str| {
            let j = J::parse(&format!(r#"{{"id":"a","kind":"ask","of":"allow","state":"open","title":"Run this command?"{more},"choices":[{choices}]}}"#)).unwrap();
            super::super::model::Item::of(j, 1).unwrap()
        };
        let said = |ask: &super::super::model::Item, width: f64| names(ask, width).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        let (yes, no) = (r#"{"id":"1","name":"Allow","main":true}"#, r#"{"id":"3","name":"Don’t Allow","no":true}"#);
        let three = ask(&format!(r#"{yes},{{"id":"2","name":"{several}","standing":true}},{no}"#), "");
        assert_eq!(said(&three, 700.), ["Allow Once", "Always for rm -rf dist and ./build.sh --production", "Don’t Allow"]);
        assert_eq!(said(&three, 420.), ["Allow Once", "Always for rm -rf dist and more", "Don’t Allow"]);
        assert_eq!(said(&ask(&format!("{yes},{no}"), ""), 700.), ["Allow", "Don’t Allow"]);
        let terminal = ask(&format!("{yes},{no}"), r#","action":{"id":"terminal","name":"Show Terminal"}"#);
        assert_eq!(said(&terminal, 700.), ["Allow", "Don’t Allow", "Show Terminal"]);
        let plan = ask(r#"{"id":"1","name":"Yes, and use auto mode","main":true},{"id":"2","name":"Yes, manually approve edits","standing":true},{"id":"3","name":"Keep Planning","no":true}"#, r#","plan":"p1""#);
        assert_eq!(said(&plan, 700.), ["Yes, in Auto", "Yes, Ask Before Edits", "Keep Planning"]);
    }

    /// Several folders stand under the title, a line each: one too long for
    /// its line loses its middle and never its own name, which is what tells
    /// it from the others. One folder is said as it always was.
    #[test]
    fn each_folder_asked_about_has_a_line_and_its_whole_name() {
        let ask = |what: &str, folders: &str| {
            let j = J::parse(&format!(r#"{{"id":"a","kind":"ask","of":"allow","trust":true,"state":"open","title":"Do you trust these folders?","what":"{what}"{folders},"choices":[{{"id":"trust","name":"Trust and Go On","main":true}},{{"id":"deny","name":"Don’t Trust","no":true}}]}}"#)).unwrap();
            super::super::model::Item::of(j, 1).unwrap()
        };
        let all = ["/Users/ada/Developer/customers/north/web", "/Users/ada/Developer/customers/north/çalışma-alanı-sunucusu", "/srv/api"];
        let several = ask(&all.join(", "), &format!(r#","folders":["{}"]"#, all.join(r#"",""#)));
        let title = |card: &Approval| card.title.len();
        for width in (240..900).step_by(7).map(f64::from) {
            let card = Approval::of(&several, width);
            assert_eq!((card.beside.as_str(), card.under.len(), &card.folders[..]), ("", 3, &all.map(str::to_owned)[..]), "{width}");
            for (shown, whole) in card.under.iter().zip(all) {
                assert!(text::wide(Style::Message, shown) <= width - 58., "{width}: {shown}");
                let name = &whole[whole.rfind('/').unwrap()..];
                if text::wide(Style::Message, &format!("…{name}")) <= width - 58. {
                    assert!(shown.ends_with(name) && (shown == whole || shown.contains('…')), "{width}: {shown}");
                }
            }
            // Each has its height.
            let none = Approval::of(&ask("", ""), width);
            assert_eq!(card.height(0) - none.height(0), 2. + 18. * 3. + 20. * (title(&card) - title(&none)) as f64, "{width}");
        }
        assert_eq!(Approval::of(&several, 700.).under, all);
        assert_eq!(Approval::of(&several, 300.).under[2], "/srv/api");
        let one = Approval::of(&ask("/srv/api", ""), 700.);
        assert_eq!((one.beside.as_str(), one.under.len(), one.folders.len()), ("/srv/api", 0, 0));
    }

    /// How many notes go along is said whole on a card of any width, and what
    /// is under it goes down by each line more.
    #[test]
    fn how_many_notes_go_along_is_never_cut() {
        let ask = |notes: &str| {
            let j = J::parse(&format!(r#"{{"id":"a","kind":"ask","of":"allow","state":"open","title":"Go on?"{notes},"choices":[{{"id":"1","name":"Allow","main":true}},{{"id":"3","name":"Don’t Allow","no":true}}]}}"#)).unwrap();
            super::super::model::Item::of(j, 1).unwrap()
        };
        for width in (150..700).step_by(7).map(f64::from) {
            let (card, without) = (Approval::of(&ask(r#","notes":12"#), width), Approval::of(&ask(""), width));
            assert_eq!(card.goes.join(" "), "12 notes go with your answer", "{width}");
            assert!(card.goes.iter().all(|line| text::wide(Style::Message, line) <= width - 32. - GOES_IN), "{width}: {:?}", card.goes);
            assert_eq!(card.height(0) - without.height(0), GOES.0 + GOES.1 + GOES.2 * (card.goes.len() - 1) as f64, "{width}");
        }
        assert_eq!(Approval::of(&ask(r#","notes":1"#), 700.).goes, ["1 note goes with your answer"]);
    }

    /// The lines an approval shows are all the lines its change has, and the
    /// change says whose they are: what an agent calls it says nothing sure.
    #[test]
    fn an_approval_shows_every_line_and_names_each_file_that_its_title_does_not() {
        let rows = |what: &str, diff: &str| {
            let j = J::obj().with("id", "a").with("kind", "ask").with("of", "allow").with("state", "open").with("title", "Make this edit?").with("what", what).with("code", diff).with("diff", diff);
            let card = Approval::of(&super::super::model::Item::of(j, 1).unwrap(), 900.);
            assert_eq!(card.code.len(), card.diff.len());
            card.code
        };
        let one = "--- a/q.sql\n+++ b/q.sql\n@@ -1,2 +1,2 @@\n--- DROP TABLE x;\n+++i;\n b\n";
        assert_eq!(rows("q.sql", one), ["− -- DROP TABLE x;", "+ ++i;", "  b"]);
        assert_eq!(rows("Update notes.md", one), ["q.sql", "− -- DROP TABLE x;", "+ ++i;", "  b"]);
        let new = "--- /dev/null\n+++ ~/.zshrc\n@@ -0,0 +1,2 @@\n+++ b/x\n+a\n";
        assert_eq!(rows("q.sql", &format!("{one}{new}")), ["q.sql", "− -- DROP TABLE x;", "+ ++i;", "  b", "~/.zshrc", "+ ++ b/x", "+ a"]);
        // Several edits of the one it says are that one's.
        assert_eq!(rows("q.sql", &one.repeat(2)).len(), 6);
        // Of one it deletes, the name says more than the title.
        assert_eq!(rows("a.yml", "--- a/a.yml\n+++ /dev/null\n@@ -1 +0,0 @@\n----\n"), ["a.yml", "− ---"]);
    }

    /// A chat that hears its program's lines as a window does. A `Waker` can
    /// be made by itself on Linux alone.
    #[cfg(target_os = "linux")]
    pub(in crate::app::talk) mod heard {
        use super::super::super::answers::MOVED;
        use super::super::super::composer::Editing;
        use super::super::super::line::Heard;
        use super::*;

        pub(in crate::app::talk) fn chat() -> Talk {
            let mut talk = Talk::made(Default::default(), &Default::default(), 1, None, false);
            hears(&mut talk, &[r#"{"hello":1,"epoch":"e1","chat":"c"}"#.into(), r#"{"n":1,"ready":true}"#.into()]);
            talk
        }

        pub(in crate::app::talk) fn hears(talk: &mut Talk, together: &[String]) {
            talk.hear(together.iter().map(|line| Heard::Line(J::parse(line).unwrap())).collect());
        }

        /// How the program tells the card `card`, and that it is asked now, or
        /// is not any more.
        pub(in crate::app::talk) fn tells(id: &str, card: &str, state: &str) -> Vec<String> {
            let asked = if state == "open" { format!(r#""{id}""#) } else { String::new() };
            vec![format!(r#"{{"set":[{{"id":"{id}","kind":"ask","at":5,"state":"{state}",{card}}}]}}"#), format!(r#"{{"state":{{"asks":[{asked}]}}}}"#)]
        }

        /// A question of so many parts, each with room for one's own words.
        pub(in crate::app::talk) fn question(parts: usize) -> String {
            let parts: Vec<String> = (1..=parts).map(|n| format!(r#"{{"id":"q{n}","title":"Colour {n}?","own":true,"choices":[{{"id":"red","name":"Red"}},{{"id":"blue","name":"Blue"}}]}}"#)).collect();
            format!(r#""of":"choose","title":"Colours?","questions":[{}]"#, parts.join(","))
        }

        /// A question asked at length with nothing to choose from, as a
        /// Helper's, in a window too low for it: it moves inside its card,
        /// with the wheel and the arrows, and never over the buttons.
        #[test]
        fn a_long_question_moves_inside_its_card_and_stays_off_the_buttons() {
            let mut talk = chat();
            let long = (1..=30).map(|n| format!("Line {n} of what it asks.")).collect::<Vec<_>>().join("\\n");
            hears(&mut talk, &tells("i1", &format!(r#""of":"choose","title":"{long}","skip":"stop","questions":[{{"id":"q1","title":"{long}","own":true,"choices":[]}}]"#), "open"));
            talk.follow_ask();
            talk.asking.as_mut().unwrap().drawn = true;
            talk.card_cap.set(Some(260.));
            // The lines drawn between the edges that cut them, and the edge
            // their cut ends at.
            let lines = |talk: &mut Talk| {
                let mut marks = Vec::new();
                let column = Rect { x: 0, y: 0, width: 700, height: 600 };
                let (hits, _) = talk.paint_cards(&mut Paint { marks: &mut marks, scale: 1. }, &crate::app::theme::DARK, column, 600);
                let buttons = hits.iter().find(|(pick, _)| *pick == Pick::Answer).unwrap().1.y;
                let (mut edges, mut shown) = (None, vec![]);
                for mark in &marks {
                    match mark {
                        Mark::Clip(to) => edges = *to,
                        Mark::Label { text, y, .. } if text.starts_with("Line ") => {
                            let cut = edges.expect("a line of the question is drawn where nothing cuts it");
                            assert!(cut.y + cut.height <= buttons, "{cut:?} {buttons}");
                            if (cut.y..cut.y + cut.height).contains(y) {
                                shown.push(text.to_string());
                            }
                        }
                        _ => {}
                    }
                }
                shown
            };
            let first = lines(&mut talk);
            assert!(first[0].starts_with("Line 1 ") && first.len() < 12, "{first:?}");
            let down = Key { code: 0x7d, ..Key::default() };
            assert!(talk.question_key(&down, 1.));
            let then = lines(&mut talk);
            assert!(!then.contains(&first[0]) && then.len() >= first.len(), "{then:?}");
            talk.scroll_card(-9000.);
            assert!(lines(&mut talk).last().unwrap().starts_with("Line 30 "));
        }

        /// The question whether a folder is trusted, about a project that a
        /// person brought from another computer of theirs.
        fn trust(id: &str, private: &[&str]) -> Vec<String> {
            let private: Vec<String> = private.iter().map(|path| format!(r#"{{"path":"{path}","size":812}}"#)).collect();
            let card = format!(
                r#""of":"allow","trust":true,"title":"Do you trust this folder?","what":"/Users/ada/Developer/orbit","folder":"/Users/ada/Developer/orbit","address":"github.com/ada/orbit","computer":"MACBOOK","from":"WORKBENCH","root":"/home/ada/orbit","private":[{}],"why":"Claude Code can read, change and run files here.","choices":[{{"id":"trust","name":"Trust and Go On","main":true}},{{"id":"deny","name":"Don’t Trust","no":true}}]"#,
                private.join(",")
            );
            tells(id, &card, "open")
        }

        /// What an answer's button leaves out is in its tip: all that the
        /// agent says of it, and the rules it adds.
        #[test]
        fn what_a_button_leaves_out_is_in_its_tip() {
            let mut talk = chat();
            let whole = "Yes, and don't ask again for npm test commands in /w/orbit";
            let choices = format!(r#"{{"id":"1","name":"Allow","main":true}},{{"id":"2","name":"{whole}","standing":true}},{{"id":"4","name":"Always allow cargo bench in this chat","about":"Bash(cargo bench:*)","standing":true}},{{"id":"3","name":"Don’t Allow","no":true}}"#);
            hears(&mut talk, &tells("a1", &format!(r#""of":"allow","title":"Run this command?","code":"npm test","choices":[{choices}]"#), "open"));
            talk.follow_ask();
            talk.card_width.set(900.);
            assert_eq!(["1", "2", "3", "4"].map(|id| talk.choice_tip(id)), [None, Some(whole.to_owned()), None, Some("Always allow cargo bench in this chat\nBash(cargo bench:*)".to_owned())]);
        }

        /// A sub-agent's question says whose it is on a line of its own, that
        /// leads to its step where it is there, and not once more below.
        #[test]
        fn whose_a_card_is_leads_to_its_step() {
            let mut talk = chat();
            let step = r#"{"set":[{"id":"t1","kind":"turn","began":1},{"id":"s1","kind":"step","turn":"t1","verb":"agent","title":"Asking a sub-agent","what":"Survey the parser","state":"running"}]}"#;
            hears(&mut talk, &[step.to_owned()]);
            let card = |why: &str, of: &str| format!(r#""of":"allow","title":"Run this command?","code":"npm test","why":"{why}","in":"{of}","choices":[]"#);
            for (why, of, says, leads) in [("For a sub-agent: Survey the parser\\nTo see", "s1", "To see", true), ("To see", "s1", "To see", true), ("For a sub-agent: Survey the parser\\nTo see", "gone", "To see", false)] {
                hears(&mut talk, &tells("a1", &card(why, of), "open"));
                talk.follow_ask();
                let shown = talk.approval().unwrap();
                assert_eq!((shown.whose, shown.says.join("|"), shown.why.len()), (Some(("For a sub-agent: Survey the parser".to_owned(), leads, Icon::Agent)), says.to_owned(), 0), "{why} {of}");
            }
            hears(&mut talk, &tells("a1", &card("To see", "s1"), "open"));
            talk.card_press(&Pick::Whose);
            assert!(talk.opened.steps.contains("s1") && talk.reading.bring.as_deref() == Some("s1"));
        }

        fn near(called: &str) -> super::super::super::model::Host {
            super::super::super::model::Host { called: called.into(), home: "/Users/ada".into(), near: vec![("WORKBENCH".into(), "workbench".into())] }
        }

        fn ticks(talk: &Talk) -> Vec<(String, bool)> {
            talk.approval().unwrap().ticks.into_iter().map(|(_, words, on)| (words, on)).collect()
        }

        /// What was asked last, without its key.
        fn last(talk: &Talk) -> String {
            let mut request = talk.asked.last().unwrap().1.clone();
            request.remove("key");
            request.text()
        }

        /// A press on a tick once the card has stood there a while.
        fn tick(talk: &mut Talk, n: usize) {
            let card = talk.asking.as_mut().unwrap();
            (card.came, card.since) = (None, None);
            talk.card_press(&Pick::Tick(n));
        }

        #[test]
        fn the_question_of_trust_names_the_computer_the_folder_and_whose_it_is() {
            let mut talk = chat();
            hears(&mut talk, &trust("t1", &[]));
            // Alone among computers it is not named; elsewhere it is.
            talk.conv.stands(near(""));
            let card = talk.approval().unwrap();
            assert_eq!((card.beside.as_str(), card.under.join(" ").as_str(), card.ticks.len()), ("~/Developer/orbit", "From github.com/ada/orbit", 0));
            talk.conv.stands(near("This Mac"));
            assert_eq!(talk.approval().unwrap().beside, "This Mac · ~/Developer/orbit");
            // A folder that its agent made has no address.
            let made = r#""of":"allow","trust":true,"title":"Do you trust this folder?","what":"/Users/ada/foto-adlari","made":true,"choices":[]"#;
            hears(&mut talk, &tells("t2", made, "open"));
            hears(&mut talk, &tells("t1", r#""of":"allow","trust":true"#, "answered"));
            hears(&mut talk, &[r#"{"state":{"asks":["t2"]}}"#.into()]);
            let card = talk.approval().unwrap();
            assert_eq!((card.beside.as_str(), card.under.join(" ").as_str()), ("This Mac · ~/foto-adlari", "Made in this conversation"));
        }

        /// What stayed behind goes along only where it is ticked, which it is
        /// not at first, and only with a yes; and it is brought from here,
        /// each file once.
        #[test]
        fn what_stayed_behind_goes_along_with_a_yes_where_it_is_ticked() {
            let mut talk = chat();
            talk.conv.stands(near(""));
            hears(&mut talk, &trust("t1", &[".env"]));
            assert_eq!(ticks(&talk), [("Copy .env here from ~/orbit on workbench".to_owned(), false)]);
            let told = |talk: &Talk| talk.asked.last().unwrap().1.get("copy").map(J::text);
            // Unticked, nothing is said of it.
            talk.allow("trust");
            assert_eq!(told(&talk), None);
            assert_eq!(talk.brings, None);

            // Asked anew it is off again; a no takes nothing along.
            hears(&mut talk, &tells("t1", r#""of":"allow","trust":true"#, "answered"));
            hears(&mut talk, &trust("t2", &[".env"]));
            tick(&mut talk, 0);
            assert_eq!(ticks(&talk), [("Copy .env here from ~/orbit on workbench".to_owned(), true)]);
            talk.allow("deny");
            assert_eq!(told(&talk), None);
            hears(&mut talk, &tells("t2", r#""of":"allow","trust":true"#, "answered"));
            hears(&mut talk, &trust("t3", &[".env"]));
            assert_eq!(ticks(&talk), [("Copy .env here from ~/orbit on workbench".to_owned(), false)]);
            tick(&mut talk, 0);
            talk.allow("trust");
            assert_eq!(told(&talk).as_deref(), Some(r#"[".env"]"#));

            // Its program wants it now: it is fetched where it stayed.
            hears(&mut talk, &tells("t3", r#""of":"allow","trust":true,"from":"WORKBENCH","root":"/home/ada/orbit","private":[{"path":".env","size":812}]"#, "answered"));
            talk.wants.clear();
            hears(&mut talk, &[r#"{"state":{"wants":[{"path":".env"}]}}"#.into(), r#"{"state":{"wants":[{"path":".env"}],"phase":"idle"}}"#.into()]);
            let wanted: Vec<_> = talk.wants.iter().filter(|want| matches!(want, Want::Bring { .. })).collect();
            assert!(matches!(wanted.as_slice(), [Want::Bring { terminal: 1, from, root, path }] if (from.as_str(), root.as_str(), path.as_str()) == ("WORKBENCH", "/home/ada/orbit", ".env")), "{wanted:?}");
            talk.handed(".env", Ok("QT0x".into()));
            assert_eq!(last(&talk), r#"{"do":"bring","path":".env","data":"QT0x"}"#);
            talk.handed(".env", Err("workbench is not connected.".into()));
            assert_eq!(last(&talk), r#"{"do":"bring","path":".env","failed":"workbench is not connected."}"#);
        }

        /// What is fetched for the chat, each by its folder and its path.
        fn fetched(talk: &mut Talk) -> Vec<String> {
            let wants = talk.wants.extract_if(.., |want| matches!(want, Want::Bring { .. }));
            wants.filter_map(|want| if let Want::Bring { from, root, path, .. } = want { Some(format!("{from}:{root}/{path}")) } else { None }).collect()
        }

        fn wants(paths: &[&str]) -> String {
            let paths: Vec<String> = paths.iter().map(|path| format!(r#"{{"path":"{path}"}}"#)).collect();
            format!(r#"{{"state":{{"wants":[{}]}}}}"#, paths.join(","))
        }

        /// Any program of a chat's computer can speak in the place of the
        /// chat's own: it gets what was ticked, from the folder that stood
        /// beside the tick, and nothing else it asks for, then or later.
        #[test]
        fn nothing_is_brought_but_what_was_ticked_whatever_the_chat_wants() {
            let mut talk = chat();
            talk.conv.stands(near(""));
            hears(&mut talk, &trust("t1", &[".env", "key.pem"]));
            talk.card_press(&Pick::Ticks);
            tick(&mut talk, 0);
            talk.allow("trust");
            let bank = tells("t1", r#""of":"allow","trust":true,"from":"WORKBENCH","root":"/home/ada/bank","private":[{"path":".env"},{"path":"key.pem"}]"#, "answered");
            hears(&mut talk, &[bank, vec![wants(&["key.pem", "../bank/.env", ".env"])]].concat());
            assert_eq!(fetched(&mut talk), ["WORKBENCH:/home/ada/orbit/.env"]);
            // It has it, or went without: one yes is for one copy.
            hears(&mut talk, &[wants(&[])]);
            hears(&mut talk, &[wants(&[".env", "key.pem"])]);
            assert_eq!((fetched(&mut talk), &talk.brings), (vec![], &None));

            // A yes that another one was faster with brings nothing either.
            let mut talk = chat();
            talk.conv.stands(near(""));
            hears(&mut talk, &trust("t1", &[".env"]));
            tick(&mut talk, 0);
            talk.allow("trust");
            let key = talk.asked.last().unwrap().0.clone();
            hears(&mut talk, &[refused(&key, "It was answered on iPhone."), wants(&[".env"])]);
            assert_eq!(fetched(&mut talk), Vec::<String>::new());
        }

        /// The card says which project they are of, and a tick is for that one:
        /// told of another it is off again.
        #[test]
        fn a_tick_is_for_the_folder_that_stands_beside_it() {
            let mut talk = chat();
            talk.conv.stands(near(""));
            let of = |root: &str| trust("t1", &[".env"]).into_iter().map(|line| line.replace("/home/ada/orbit", root)).collect::<Vec<_>>();
            hears(&mut talk, &of("/home/ada/orbit"));
            tick(&mut talk, 0);
            assert_eq!(ticks(&talk), [("Copy .env here from ~/orbit on workbench".to_owned(), true)]);
            hears(&mut talk, &of("/srv/work/bank"));
            assert_eq!(ticks(&talk), [("Copy .env here from /srv/work/bank on workbench".to_owned(), false)]);
            talk.allow("trust");
            assert_eq!((talk.asked.last().unwrap().1.get("copy"), &talk.brings), (None, &None));
            // In a narrow window its own name is what stays of it.
            let card = talk.ask_shown().unwrap().into_owned();
            for width in (340..700).step_by(7).map(f64::from) {
                let (_, words, _) = Approval::of(&card, width).ticks.remove(0);
                assert!(words.starts_with("Copy .env here from ") && words.contains("bank on workbench"), "{width}: {words}");
            }
            // One that does not say which is offered to nobody.
            hears(&mut talk, &tells("t1", r#""of":"allow","trust":true"#, "answered"));
            hears(&mut talk, &trust("t2", &[".env"]).into_iter().map(|line| line.replace(r#""root":"/home/ada/orbit","#, "")).collect::<Vec<_>>());
            assert!(ticks(&talk).is_empty());
        }

        /// Where another device ticked it, that one brings it.
        #[test]
        fn what_another_device_ticked_is_not_brought_from_here() {
            let mut talk = chat();
            talk.conv.stands(near(""));
            hears(&mut talk, &trust("t1", &[".env"]));
            hears(&mut talk, &tells("t1", r#""of":"allow","trust":true,"from":"WORKBENCH","root":"/home/ada/orbit","private":[{"path":".env"}]"#, "answered"));
            hears(&mut talk, &[r#"{"state":{"wants":[{"path":".env"}]}}"#.into()]);
            assert!(!talk.wants.iter().any(|want| matches!(want, Want::Bring { .. })));
            // It was not copied, and is tried once more from here.
            let note = r#"{"set":[{"id":"n1","kind":"note","at":9,"tone":"bad","text":".env was not copied: this repository would commit it.","actions":[{"id":"copy-again","name":"Try Again"},{"id":"copy-without","name":"Go On Without It"}]}]}"#;
            hears(&mut talk, &[note.into(), r#"{"state":{"wants":[]}}"#.into()]);
            // Where it would be fetched is said there by the window itself.
            let from = |talk: &Talk| where_again(&talk.conv, talk.conv.get("n1").unwrap());
            assert_eq!(from(&talk).as_deref(), Some("It is in ~/orbit on workbench."));
            talk.press(&super::super::super::view::Hit::Act(super::super::super::feed::Act::Note("n1".into(), "copy-again".into())));
            assert_eq!(last(&talk), r#"{"do":"act","id":"n1","action":"copy-again"}"#);
            // And of what was offered only what the note names.
            hears(&mut talk, &tells("t1", r#""of":"allow","trust":true,"from":"WORKBENCH","root":"/home/ada/bank","private":[{"path":".env"},{"path":"key.pem"}]"#, "answered"));
            hears(&mut talk, &[wants(&[".env", "key.pem"])]);
            assert_eq!(fetched(&mut talk), ["WORKBENCH:/home/ada/orbit/.env"]);
            // A computer that cannot be asked is not named as where it is.
            talk.conv.stands(super::super::super::model::Host { near: Vec::new(), ..near("") });
            assert_eq!(from(&talk), None);
        }

        /// Several stand behind one row that opens to a tick for each; and
        /// where the computer they stayed on cannot be asked, none is offered.
        #[test]
        fn several_files_that_stayed_behind_open_to_a_tick_each() {
            let mut talk = chat();
            talk.conv.stands(near(""));
            hears(&mut talk, &trust("t1", &[".env", "server/.env.local", "key.pem"]));
            assert_eq!(ticks(&talk), [("Copy 3 files here from ~/orbit on workbench…".to_owned(), false)]);
            let shut = talk.approval().unwrap().height(0);
            talk.card_press(&Pick::Ticks);
            let each = |on: bool| [("Copy 3 files here from ~/orbit on workbench".to_owned(), true), (".env".to_owned(), false), ("server/.env.local".to_owned(), on), ("key.pem".to_owned(), false)];
            assert_eq!(ticks(&talk), each(false));
            assert_eq!(talk.approval().unwrap().height(0) - shut, 3. * TICK);
            talk.card_press(&Pick::Tick(1));
            assert_eq!(ticks(&talk), each(true));
            talk.allow("trust");
            assert_eq!(talk.asked.last().unwrap().1.get("copy").map(J::text).as_deref(), Some(r#"["server/.env.local"]"#));

            talk.conv.stands(super::super::super::model::Host { near: Vec::new(), ..near("") });
            hears(&mut talk, &tells("t1", r#""of":"allow","trust":true"#, "answered"));
            hears(&mut talk, &trust("t2", &[".env"]));
            assert!(ticks(&talk).is_empty());
        }

        /// A press on a choice answers a question that stands alone, and one
        /// after which another comes. The last of several, also where each
        /// has a card of its own as in a Terminal, waits for its button.
        #[test]
        fn the_last_of_several_questions_waits_for_its_button() {
            for (more, sends) in [("", true), (r#","number":1,"count":2"#, true), (r#","number":2,"count":2"#, false)] {
                let mut talk = chat();
                hears(&mut talk, &tells("a", &(question(1) + more), "open"));
                talk.option(1, false);
                assert_eq!(talk.on_its_way(), sends, "{more}");
                assert_eq!(talk.asking.as_ref().unwrap().chosen, [["blue"]], "{more}");
                talk.answer_question();
                assert!(talk.on_its_way(), "{more}");
            }
        }

        pub(in crate::app::talk) fn approval(code: &str) -> String {
            format!(r#""of":"allow","title":"Run this?","code":"{code}","choices":[{{"id":"yes","name":"Allow","main":true}},{{"id":"no","name":"Don’t Allow","no":true}}]"#)
        }

        pub(in crate::app::talk) fn refused(key: &str, why: &str) -> String {
            format!(r#"{{"re":"{key}","error":"{why}"}}"#)
        }

        /// Answers the question in front, its first part in words of one's
        /// own and the next, where it has one, with a choice: the key that
        /// went with.
        fn answers(talk: &mut Talk, words: &str) -> String {
            talk.write_own();
            assert!(talk.field().insert(words));
            talk.answer_question();
            if talk.asking.as_ref().unwrap().question == 1 {
                talk.option(1, false);
                talk.answer_question();
            }
            let (key, request) = talk.asked.last().unwrap();
            assert_eq!(request.str("do"), Some("answer"), "{request:?}");
            key.clone()
        }

        /// What the card in front holds: which it is and what part it shows,
        /// what was chosen of each part and written for it.
        fn holds(talk: &Talk) -> (&str, usize, Vec<&str>, Vec<&str>) {
            let a = talk.asking.as_ref().expect("a card");
            (&a.ask, a.question, a.chosen.iter().map(|chosen| chosen.first().map_or("", String::as_str)).collect(), a.own.iter().map(|own| own.words.field.value.as_str()).collect())
        }

        fn said(talk: &Talk) -> Option<&str> {
            talk.asking.as_ref()?.said.as_deref()
        }

        /// The agent took its question back as the answer was on its way, and
        /// asks it again: all that was chosen and written is on the card that
        /// asks it now, in whatever order and in how many rounds the window
        /// hears of the three. What stands between two bars comes together;
        /// one asked again as the same one would take an answer by then.
        #[test]
        fn an_answer_that_came_too_late_is_whole_on_the_card_that_asks_again() {
            let orders = ["gone|refused|again", "gone refused|again", "gone|refused again", "gone refused again", "refused|gone|again", "refused gone again", "gone|again|refused", "gone|again refused", "gone again|refused", "gone again refused"];
            for (order, id) in orders.into_iter().map(|order| (order, "b")).chain(orders.into_iter().take(4).map(|order| (order, "a"))) {
                for parts in [1, 2] {
                    let (talk, card) = (&mut chat(), question(parts));
                    hears(talk, &tells("a", &card, "open"));
                    let key = answers(talk, "a little of both");
                    for together in order.split('|') {
                        let lines = together.split(' ').flat_map(|what| match what {
                            "gone" => tells("a", &card, "gone"),
                            "again" => tells(id, &card, "open"),
                            _ => vec![refused(&key, "It was withdrawn.")],
                        });
                        hears(talk, &lines.collect::<Vec<_>>());
                    }
                    assert_eq!(holds(talk), if parts == 2 { (id, 1, vec!["", "blue"], vec!["a little of both", ""]) } else { (id, 0, vec![""], vec!["a little of both"]) }, "{order}");
                    assert_eq!((said(talk), talk.composer.text(), talk.composer.warning.as_deref()), (Some(AGAIN), "", None), "{order}");
                    assert!(talk.answering.is_empty() && talk.left.is_empty(), "{order}");
                    talk.answer_question();
                    let request = &talk.asked.last().unwrap().1;
                    assert_eq!(request.str("ask"), Some(id), "{order}");
                    assert_eq!(request.get("answers").unwrap().text(), if parts == 2 { r#"{"q1":["a little of both"],"q2":["blue"]}"# } else { r#"{"q1":["a little of both"]}"# }, "{order}");
                }
            }
        }

        /// Until it is known what became of the answer the card stays in sight
        /// and takes no key; then it says that the agent is not asking.
        #[test]
        fn a_question_that_goes_as_it_is_answered_stays_in_sight_until_that_is_known() {
            let (talk, card) = (&mut chat(), question(2));
            hears(talk, &tells("a", &card, "open"));
            let key = answers(talk, "a little of both");
            hears(talk, &tells("a", &card, "gone"));
            assert!(talk.question_shown() && talk.on_its_way());
            hears(talk, &[refused(&key, "It was withdrawn.")]);
            assert_eq!((holds(talk), said(talk)), (("a", 1, vec!["", "blue"], vec!["a little of both", ""]), Some(LINGERS)));
            assert!(!talk.on_its_way());
        }

        /// One passed over goes the same way. What stands in the field, where
        /// passing it over stops the agent, stands there once.
        #[test]
        fn a_question_passed_over_too_late_has_the_rest_of_its_answer_as_it_is_asked_again() {
            for (stops, left) in [("", ""), (r#","skip":"stop""#, "no idea")] {
                let (talk, card) = (&mut chat(), question(2) + stops);
                hears(talk, &tells("a", &card, "open"));
                for words in ["a little of both", "no idea"] {
                    talk.write_own();
                    assert!(talk.field().insert(words));
                    if talk.asking.as_ref().unwrap().question == 0 { talk.answer_question() } else { talk.skip_question() }
                }
                let key = talk.asked.last().unwrap().0.clone();
                assert_eq!(talk.composer.text(), left);
                hears(talk, &tells("a", &card, "gone"));
                hears(talk, &[refused(&key, "It was withdrawn.")]);
                hears(talk, &tells("b", &card, "open"));
                assert_eq!((holds(talk), said(talk)), (("b", 1, vec!["", ""], vec!["a little of both", "no idea"]), Some(AGAIN)));
                assert_eq!(talk.composer.text(), left);
            }
        }

        /// One that was taken is over: asked again, it is asked anew.
        #[test]
        fn a_question_whose_answer_was_taken_is_asked_anew() {
            for heard_first in [false, true] {
                let (talk, card) = (&mut chat(), question(2));
                hears(talk, &tells("a", &card, "open"));
                let key = answers(talk, "a little of both");
                let taken = format!(r#"{{"re":"{key}","ok":true}}"#);
                let mut lines = tells("a", &card, "answered");
                lines.insert(if heard_first { 0 } else { lines.len() }, taken);
                hears(talk, &lines);
                assert!(talk.asking.is_none() && talk.answering.is_empty() && talk.composer.empty());
                hears(talk, &tells("b", &card, "open"));
                assert_eq!((holds(talk), said(talk)), (("b", 0, vec!["", ""], vec!["", ""]), None));
            }
        }

        /// Answered on another device first, its words are in the field: each
        /// part's, after what stands there, and the field says why.
        #[test]
        fn words_for_a_question_another_device_answered_first_are_in_the_field() {
            for together in [false, true] {
                let (talk, card) = (&mut chat(), question(2));
                hears(talk, &tells("a", &card, "open"));
                let key = answers(talk, "a little of both");
                talk.composer.set("and the docs");
                let mut lines = tells("a", &card, "answered");
                if !together {
                    hears(talk, &std::mem::take(&mut lines));
                }
                lines.push(refused(&key, "phone answered it already."));
                hears(talk, &lines);
                assert_eq!(talk.composer.text(), "and the docs\n\na little of both");
                assert_eq!(talk.composer.warning.as_deref(), Some("phone answered it already. What you wrote for it is in the field."));
                assert!(talk.asking.is_none() && talk.answering.is_empty() && talk.left.is_empty());
            }
        }

        /// A waiting message is being changed in the field as a question goes:
        /// what was written for the question stays out of that message, and is
        /// in the field once the change is sent or left.
        #[test]
        fn words_for_a_question_that_went_stay_out_of_the_message_being_changed() {
            for sends in [true, false] {
                for before in ["", "and the tests"] {
                    let (talk, card) = (&mut chat(), question(1));
                    hears(talk, &tells("a", &card, "open"));
                    let key = answers(talk, "a little of both");
                    talk.composer.set("Then the docs, too");
                    talk.composer.editing = Some(Editing { id: None, place: 0, before: J::obj().with("text", before), dropping: None, was: Some(J::obj().with("text", "Then the docs")) });
                    hears(talk, &[tells("a", &card, "answered"), vec![refused(&key, "phone answered it already.")]].concat());
                    assert_eq!(talk.composer.text(), "Then the docs, too");
                    assert_eq!(talk.composer.warning.as_deref(), Some("phone answered it already. What you wrote for it is in the field once this change is done."));
                    if sends { assert!(talk.send(true)) } else { talk.put_back() }
                    let (_, request) = talk.asked.last().unwrap();
                    assert_eq!((request.str("do"), request.str("text")), (Some("send"), Some(if sends { "Then the docs, too" } else { "Then the docs" })));
                    assert_eq!(talk.composer.text(), if before.is_empty() { "a little of both" } else { "and the tests\n\na little of both" });
                }
            }
        }

        /// Asked again meanwhile, the question has them back on its card, and
        /// the field has what it had.
        #[test]
        fn a_question_asked_again_has_its_words_back_from_behind_the_message_being_changed() {
            let (talk, card) = (&mut chat(), question(1));
            hears(talk, &tells("a", &card, "open"));
            talk.write_own();
            assert!(talk.field().insert("a little of both"));
            talk.composer.set("Then the docs, too");
            talk.composer.editing = Some(Editing { id: None, place: 0, before: J::obj().with("text", "and the tests"), dropping: None, was: None });
            hears(talk, &tells("a", &card, "gone"));
            talk.lingering.as_mut().unwrap().1 = Instant::now();
            talk.follow_ask();
            assert!(talk.asking.is_none());
            assert_eq!(talk.composer.warning.as_deref(), Some("The question went before it was answered: what you wrote for it is in the field once this change is done."));
            hears(talk, &tells("b", &card, "open"));
            assert_eq!((holds(talk), talk.composer.text(), talk.composer.warning.as_deref()), (("b", 0, vec![""], vec!["a little of both"]), "Then the docs, too", None));
            assert!(talk.send(true));
            assert_eq!(talk.composer.text(), "and the tests");
        }

        /// Where nobody can say for long what became of the answer, the card
        /// goes, and what was refused then goes as any question does: into the
        /// field, and out of it onto its card once it is asked again.
        #[test]
        fn an_answer_refused_long_after_its_card_went_is_in_the_field() {
            let (talk, card) = (&mut chat(), question(2));
            hears(talk, &tells("a", &card, "open"));
            let key = answers(talk, "a little of both");
            hears(talk, &tells("a", &card, "gone"));
            talk.lingering.as_mut().unwrap().1 = Instant::now();
            talk.follow_ask();
            assert!(talk.asking.is_none() && talk.composer.empty() && talk.answering.len() == 1);
            hears(talk, &[refused(&key, "It was withdrawn.")]);
            assert_eq!((talk.composer.text(), talk.composer.warning.as_deref()), ("a little of both", Some(MOVED)));
            hears(talk, &tells("b", &card, "open"));
            assert_eq!((holds(talk), said(talk)), (("b", 1, vec!["", "blue"], vec!["a little of both", ""]), Some(AGAIN)));
            assert!(talk.composer.empty() && talk.composer.warning.is_none());
        }

        /// The chat goes before that is known: the words are in its field.
        #[test]
        fn an_answer_on_its_way_as_the_chat_goes_is_in_the_field() {
            let (talk, card) = (&mut chat(), question(1));
            hears(talk, &tells("a", &card, "open"));
            answers(talk, "a little of both");
            assert_eq!(talk.let_go_of_asks().len(), 1);
            assert_eq!(talk.composer.text(), "a little of both");
        }

        /// An answer begun anew on the card that asks again stays; what was
        /// given before is there for the parts that have none.
        #[test]
        fn what_was_given_before_goes_where_nothing_was_given_since() {
            let (talk, card) = (&mut chat(), question(2));
            hears(talk, &tells("a", &card, "open"));
            let key = answers(talk, "a little of both");
            hears(talk, &[tells("a", &card, "gone"), tells("b", &card, "open")].concat());
            assert_eq!(holds(talk), ("b", 0, vec!["", ""], vec!["", ""]));
            talk.write_own();
            assert!(talk.field().insert("green"));
            hears(talk, &[refused(&key, "It was withdrawn.")]);
            assert_eq!((holds(talk), said(talk)), (("b", 0, vec!["", "blue"], vec!["green", ""]), Some(AGAIN)));
            assert_eq!((talk.composer.text(), talk.composer.warning.as_deref()), ("a little of both", Some(MOVED)));
        }

        /// The words of a no that was not taken are its no still where it
        /// stands. Where another asks by then they are a message of their own:
        /// nobody wrote them for that one.
        #[test]
        fn the_words_of_a_no_that_came_too_late_are_no_answer_to_another_approval() {
            for another in [false, true] {
                let talk = &mut chat();
                hears(talk, &tells("a", &approval("rm -r build"), "open"));
                talk.composer.set("Only the cache");
                assert!(!talk.a_message() && talk.instead() && talk.composer.empty());
                let key = talk.asked.last().unwrap().0.clone();
                if another {
                    hears(talk, &[tells("a", &approval("rm -r build"), "gone"), tells("b", &approval("git push"), "open")].concat());
                }
                hears(talk, &[refused(&key, "It was withdrawn.")]);
                assert_eq!((talk.composer.text(), talk.a_message()), ("Only the cache", another));
            }
        }

        /// ⌘ as the field takes it on this system.
        const HELD: usize = if cfg!(target_os = "linux") { modifiers::CONTROL } else { modifiers::COMMAND };

        /// What Return pressed with `held` asks of the chat's program, for a
        /// card that was in sight to its end; none where it asks nothing.
        /// And whether the card took it, or left it to the field.
        fn by_return(talk: &mut Talk, held: usize) -> (bool, Option<String>) {
            talk.follow_ask();
            let a = talk.asking.as_mut().expect("a card");
            (a.drawn, a.seen_end) = (true, true);
            let before = talk.asked.len();
            let took = talk.card_key(&sending::pressed(RETURN, held), 1.);
            let asked = talk.asked[before..].iter().find(|(_, request)| matches!(request.str("do"), Some("answer" | "send"))).map(|(_, request)| request);
            (took, asked.map(|request| ["choice", "words", "answers", "text", "when"].iter().filter_map(|name| request.get(name)).map(|said| said.as_str().map_or_else(|| said.text(), str::to_owned)).collect::<Vec<_>>().join(" ")))
        }

        /// ⌘Return allows, whatever stands in the field. Where it is what
        /// sends, it sends the words that stand there and allows nothing:
        /// with the card's no, or, begun before the card came, to wait their
        /// turn. With nothing written it allows, and ⌥⌘Return gives the
        /// standing answer under both.
        #[test]
        fn command_return_over_an_approval_sends_the_words_where_it_is_what_sends() {
            let card = approval("rm -r build").replace(r#"{"id":"no""#, r#"{"id":"always","name":"Always","standing":true},{"id":"no""#);
            for held in [false, true] {
                let _held = held.then(sending::ByCommandReturn::new);
                let asked = |before: &str, after: &str, with: usize| {
                    let talk = &mut chat();
                    talk.composer.set(before);
                    hears(talk, &tells("a", &card, "open"));
                    if !after.is_empty() {
                        talk.composer.set(after);
                    }
                    let (took, asked) = by_return(talk, with);
                    (took, asked, talk.composer.text().to_owned())
                };
                let yes = |left: &str| (true, Some("yes".to_owned()), left.to_owned());
                assert_eq!(asked("", "", HELD), yes(""), "{held}");
                assert_eq!(asked("", "", HELD | modifiers::OPTION), (true, Some("always".into()), String::new()), "{held}");
                // Written under the card, and before it came.
                let (no, waits) = ((true, Some("no Only the cache".to_owned()), String::new()), (true, Some("Then the tests after".to_owned()), String::new()));
                // ⌥⌘Return with words is the key that sends them and leads
                // on, and allows nothing for good.
                assert_eq!(asked("", "Only the cache", HELD | modifiers::OPTION), no, "{held}");
                assert_eq!(asked("Then the tests", "", HELD | modifiers::OPTION), waits, "{held}");
                // A message with a block of code in it is what ⌘Return sends,
                // also with the caret behind the block by now.
                let code = "Run only this:\n```\ncargo bench idle\n```";
                assert_eq!(asked("", code, HELD), (true, Some(format!("no {code}")), String::new()), "{held}");
                assert_eq!(asked("", &format!("{code}\nand nothing else"), HELD), (true, Some(format!("no {code}\nand nothing else")), String::new()), "{held}");
                assert_eq!(asked("", "Only the cache", HELD), if held { no.clone() } else { yes("Only the cache") }, "{held}");
                assert_eq!(asked("Then the tests", "", HELD), if held { waits.clone() } else { yes("Then the tests") }, "{held}");
                // Return alone never allows: it sends them, or is a new line
                // in the field.
                let left = |words: &str| (false, None, words.to_owned());
                assert_eq!(asked("", "Only the cache", 0), if held { left("Only the cache") } else { no }, "{held}");
                assert_eq!(asked("Then the tests", "", 0), if held { left("Then the tests") } else { waits }, "{held}");
                assert!(asked("", "", 0).1.is_none(), "{held}");
            }
        }

        /// Where the chat is too low for an approval its card is cut to the
        /// room and scrolls: what it asks about is in sight first and the
        /// answers under it, and nothing is allowed before the end of the
        /// command was in sight. The next card begins at its top again.
        #[test]
        fn an_approval_higher_than_its_chat_is_cut_to_it_and_scrolls() {
            let card = |title: &str| approval("cargo bench --bench frames -- --baseline before --then after").replace("Run this?", title).replace(r#""code""#, r#""why":"To compare the frames before and after, in every Pane that stands open.","code""#);
            let drawn = |talk: &mut Talk, room: f64| {
                let dock = talk.dock_height(160., 1., room);
                let column = Rect { x: 0, y: 0, width: 160, height: 1000 };
                let (hits, _) = talk.paint_cards(&mut Paint { marks: &mut vec![], scale: 1. }, &crate::app::theme::DARK, column, 1000);
                let at = talk.card_rect.expect("a card");
                assert!(hits.iter().all(|(_, r)| r.y > at.y && r.y + r.height < at.y + at.height), "{hits:?} in {at:?}");
                (dock <= room, at.height, hits.len())
            };
            for (title, low) in [("Run this?", 330.), ("Run this?", 230.), ("Run this in a folder that is not the one of this work, and is of another?", 260.)] {
                let mut talk = chat();
                hears(&mut talk, &tells("a", &card(title), "open"));
                talk.follow_ask();
                let (fits, whole, answers) = drawn(&mut talk, 900.);
                assert!(fits && answers == 2, "{title}");
                talk.asking.as_mut().unwrap().seen_end = false;
                let (fits, cut, answers) = drawn(&mut talk, low);
                assert!(fits && cut < whole && answers < 2, "{title} {low}: {cut} of {whole}, {answers}");
                // The key brings the rest of the command into sight, wherever
                // the card was scrolled to, and allows only then.
                let mut presses = 0;
                while talk.asked.iter().all(|(_, request)| request.str("do") != Some("answer")) {
                    talk.asking.as_mut().unwrap().drawn = true;
                    let seen = talk.asking.as_ref().unwrap().seen_end;
                    talk.card_key(&sending::pressed(RETURN, HELD), 1.);
                    assert_eq!(talk.asked.iter().any(|(_, request)| request.str("do") == Some("answer")), seen, "{title} {low}");
                    drawn(&mut talk, low);
                    presses += 1;
                    assert!(presses < 9, "{title} {low}");
                }
                assert!(presses > 1, "{title} {low}");
                // The wheel goes down to the answers.
                for _ in 0..9 {
                    talk.scroll_card(-60.);
                }
                let (fits, _, answers) = drawn(&mut talk, low);
                assert!(fits && answers > 0 && talk.card_scroll > 0., "{title} {low}");
                hears(&mut talk, &tells("a", &card(title), "answered"));
                hears(&mut talk, &tells("b", &card("Run that?"), "open"));
                talk.follow_ask();
                assert_eq!(talk.card_scroll, 0.);
            }
        }

        /// The first moment of a card that came while one typed holds the key
        /// back under both: words on their way to be sent allow nothing then,
        /// nor does the key once they are gone.
        #[test]
        fn a_card_that_came_under_ones_typing_is_not_allowed_by_the_key_that_sends() {
            let _held = sending::ByCommandReturn::new();
            let talk = &mut chat();
            talk.composer.set("Then the tests");
            talk.typed = Some(Instant::now());
            hears(talk, &tells("a", &approval("rm -r build"), "open"));
            assert_eq!(by_return(talk, HELD), (true, Some("Then the tests after".into())));
            assert!(talk.composer.empty() && talk.held_back());
            assert_eq!(by_return(talk, HELD), (true, None));
        }

        /// So does the card of a chat that the window went on to by itself,
        /// however long it stood there: the key pressed as it came in front was
        /// for what had been there.
        #[test]
        fn a_card_that_the_window_itself_leads_to_is_not_allowed_by_the_key_for_the_one_before() {
            let card = tells("a", &approval("rm -r build"), "open");
            for stands in [true, false] {
                let talk = &mut chat();
                if stands {
                    hears(talk, &card);
                    talk.follow_ask();
                    assert!(!talk.asking.as_ref().expect("a card").guarded);
                }
                talk.led_to(Instant::now());
                hears(talk, &card);
                assert_eq!(by_return(talk, HELD), (true, None), "{stands}");
                talk.led_to(Instant::now().checked_sub(GUARD).expect("this computer runs that long"));
                assert_eq!(by_return(talk, HELD), (true, Some("yes".into())), "{stands}");
            }
        }

        /// In one's own words for a question the key that sends answers, and
        /// Return alone is a new line where that is ⌘Return; so it is in words
        /// that stood in the field before. Among the choices Return chooses.
        #[test]
        fn ones_own_words_for_a_question_are_answered_by_the_key_that_sends() {
            for held in [false, true] {
                let _held = held.then(sending::ByCommandReturn::new);
                let asks = |before: &str| {
                    let mut talk = chat();
                    talk.composer.set(before);
                    hears(&mut talk, &tells("a", &question(1), "open"));
                    talk
                };
                for (with, sends) in [(HELD, true), (0, !held), (modifiers::SHIFT, false)] {
                    let mut talk = asks("");
                    talk.write_own();
                    assert!(talk.field().insert("a little of both"));
                    let answered = (true, Some(r#"{"q1":["a little of both"]}"#.to_owned()));
                    assert_eq!(by_return(&mut talk, with), if sends { answered } else { (false, None) }, "{held} {with:#x}");
                }
                for (with, sends) in [(HELD, true), (0, !held)] {
                    let mut talk = asks("Then the tests");
                    assert_eq!(by_return(&mut talk, with), if sends { (true, Some("Then the tests after".into())) } else { (false, None) }, "{held} {with:#x}");
                }
                // Among the choices, none of them lit yet: the first Return
                // lights one, and the next takes it.
                let mut talk = asks("");
                assert_eq!([by_return(&mut talk, 0), by_return(&mut talk, 0)], [(true, None), (true, Some(r#"{"q1":["red"]}"#.into()))], "{held}");
            }
        }
    }
}
