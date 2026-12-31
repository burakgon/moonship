//! A look at the conversation of the row gone to, in a card of its own
//! beside Search's: what its person asked first, what was said last, which
//! files were changed in it, since when it goes and how much was said. So
//! one can tell it from others before it goes on.
//!
//! Its computer reads it once one rests on its row, and what it told is kept
//! while Search is open. The card stands beside the list where the window is
//! wide enough, else under it, where the longest list ends: in neither place
//! does it move the list, nor itself as another row is gone to.
use crate::app::connection::Connection;
use crate::app::conversations::Conversation;
use crate::app::glyphs::Style;
use crate::app::card::Paint;
use crate::app::renderer::{Align, Mark};
use crate::app::sidebar::Rect;
use crate::app::tasks_page::lines_of;
use crate::app::theme::{Theme, scale};
use crate::chat::js::J;
use desktop::window::View;
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long one rests on a row before its computer is asked.
const REST: Duration = Duration::from_millis(180);
/// How many looks are kept while Search is open.
const KEPT: usize = 40;
/// The most letters of a message broken into lines: more than its lines hold.
const WORDS: usize = 1600;

/// How wide the card is beside the list, at least and at most; how high it is
/// under it; the room between the two, and to the window's edge; and the room
/// inside it. In points.
const SIDE: (f64, f64) = (240., 360.);
const UNDER: (f64, f64) = (140., 190.);
const GAP: f64 = 12.;
const PAD: f64 = 16.;
/// The fewest rows the list keeps where it leaves room for the card under it.
const ROWS: usize = 5;

/// What a computer told of a conversation (`projects conversation`, 0.51).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    /// What its agent calls it by now.
    pub id: String,
    /// The person's first message.
    pub first: String,
    /// The last messages, each with whether it is the person's.
    pub last: Vec<(bool, String)>,
    /// How many the person sent and the agent wrote, where all were counted.
    pub said: Option<(usize, usize)>,
    /// When it was begun, in milliseconds since 1970; 0 where that is not
    /// known.
    pub began: u64,
    /// The files changed in it, those changed last, and how many there are.
    pub files: Vec<String>,
    pub changed: usize,
    /// The file its agent keeps it in, and the command that resumes it in any
    /// terminal of its computer: empty where there is none.
    pub record: String,
    pub resume: String,
}

impl Told {
    pub fn read(body: &str) -> Option<Told> {
        let told = J::parse(body)?;
        (told.num("version") == Some(1.0)).then_some(())?;
        let text = |key: &str| told.str(key).unwrap_or_default().to_owned();
        let count = |n: &J| n.as_num().filter(|n| *n >= 0.).map(|n| n as usize);
        Some(Told {
            id: text("id"),
            first: text("first"),
            last: told.arr("last").iter().filter_map(|said| Some((said.flag("you"), said.str("text")?.to_owned()))).collect(),
            said: match told.arr("said") {
                [you, agent] => count(you).zip(count(agent)),
                _ => None,
            },
            began: told.num("began").filter(|at| *at > 0.).map_or(0, |at| at as u64),
            files: told.arr("files").iter().filter_map(J::as_str).filter(|file| !file.chars().any(char::is_control)).map(str::to_owned).collect(),
            changed: told.get("changed").and_then(count).unwrap_or_default(),
            record: text("record"),
            resume: text("resume"),
        })
    }

    /// When it was begun, when it was used last and how many messages it has.
    fn times(&self, used: u64, now: u64) -> String {
        let when = |at: u64| crate::app::talk::under::when(at as f64, now as f64, crate::sys::utc_offset(at / 1000));
        let began = when(self.began).map(|when| format!("Began {when}"));
        let last = when(used).map(|when| format!("Last used {when}"));
        let said = self.said.map(|(you, agent)| match you + agent {
            1 => "1 message".to_owned(),
            n => format!("{n} messages"),
        });
        [began, last, said].into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }
}

/// Which conversation it is, and as it was when it was last used: one that
/// went on since is read again.
type Key = (String, String, String, String, u64);

/// What the computer of a conversation has told of it, or why nothing.
type Read = Result<Told, String>;

/// The conversation looked at.
struct At {
    key: Key,
    route: Connection,
    conversation: Conversation,
    /// Whose it is, its project, its branch and its computer.
    place: String,
    since: Instant,
}

#[derive(Default)]
pub(super) struct Looks {
    at: Option<At>,
    /// The one its computer reads now, and since when.
    asked: Option<(Key, mpsc::Receiver<Read>, Instant)>,
    /// What was told, the last one last; or why nothing was.
    kept: VecDeque<(Key, Read)>,
    /// How high the card was at last: so high it stays while the next one is
    /// read.
    high: Cell<i32>,
}

/// Where the card goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Spot {
    pub at: Rect,
    /// It is under the list, wide and low, and not beside it.
    pub under: bool,
}

/// Whether the card has room beside the list in a window so wide, in points.
fn beside(wide: f64) -> bool {
    (wide - crate::app::picker::WIDTH) / 2. - 2. * GAP >= SIDE.0
}

/// The pixels a list of conversations leaves free under it for the card, in a
/// window that has no room beside it: none where the list would be too short.
pub(super) fn spare(size: (usize, usize), scale: f64) -> i32 {
    let points = size.1 as f64 / scale - UNDER.0 - GAP;
    if beside(size.0 as f64 / scale) || crate::app::picker::tabbed_rows(points, super::TABS_HIGH) < ROWS { 0 } else { ((UNDER.0 + GAP) * scale).round() as i32 }
}

/// Where the card goes beside `card`, Search's own, which ends at `deepest`
/// with its longest list; none in a window that has no room for it.
pub(super) fn place(card: Rect, deepest: i32, size: (usize, usize), scale: f64) -> Option<Spot> {
    let px = |n: f64| (n * scale).round() as i32;
    let (wide, high) = (size.0 as i32, size.1 as i32);
    if beside(size.0 as f64 / scale) {
        let x = card.x + card.width + px(GAP);
        let at = Rect { x, y: card.y, width: (wide - x - px(GAP)).min(px(SIDE.1)), height: high - card.y - px(GAP) };
        return Some(Spot { at, under: false });
    }
    let y = deepest.max(card.y + card.height) + px(GAP);
    let height = (high - y - px(8.)).min(px(UNDER.1));
    (height >= px(UNDER.0 - 8.)).then_some(Spot { at: Rect { y, height, ..card }, under: true })
}

/// A part of what the card says: its name, where it has one, and its words,
/// on as many lines as there is room for, of the most it ever has.
struct Part {
    name: &'static str,
    words: Words,
    least: usize,
    most: usize,
    style: Style,
    quiet: bool,
}

enum Words {
    Text(String),
    /// Files, a line each, and how many there are in all.
    Files(Vec<String>, usize),
}

/// A line of the card, where it stands.
struct Line {
    at: Rect,
    words: String,
    style: Style,
    quiet: bool,
}

/// The room of a line, in points, and before the name of a part.
fn high(style: Style) -> f64 {
    if style == Style::Name { 19. } else { 17. }
}
const APART: f64 = 12.;
const NAMED: f64 = 19.;

impl Part {
    fn text(name: &'static str, words: &str, (least, most): (usize, usize)) -> Part {
        Part { name, words: Words::Text(words.to_owned()), least, most, style: Style::Message, quiet: false }
    }

    /// Its lines for this width, at most `most`.
    fn lines(&self, wide: i32, most: usize, scale: f64) -> Vec<String> {
        match &self.words {
            Words::Text(words) => lines_of(words, self.style, wide, most, scale),
            Words::Files(files, all) => {
                let shown = if *all <= most { files.len() } else { files.len().min(most.saturating_sub(1)) };
                let mut lines: Vec<String> = files.iter().take(shown).map(|file| crate::app::look::fit_path(file, self.style, wide, scale)).collect();
                match (shown, all.saturating_sub(shown)) {
                    (_, 0) => {}
                    (0, 1) => lines.push("1 file".into()),
                    (0, n) => lines.push(format!("{n} files")),
                    (_, n) => lines.push(format!("and {n} more")),
                }
                lines
            }
        }
    }

    /// How high it is with `lines` lines, after another part or the first.
    fn high(&self, lines: usize, first: bool) -> f64 {
        let over = if self.name.is_empty() { 0. } else { NAMED + if first { 0. } else { APART } };
        over + high(self.style) * lines as f64
    }
}

/// The lines of these parts in a column: each has the least it needs, those
/// further down are left out where that is too much, and the room left is
/// given to those `first` to grow, a line each in turn.
fn flow(parts: Vec<Part>, column: Rect, grow: &[usize], scale: f64) -> (Vec<Line>, i32) {
    let room = f64::from(column.height) / scale;
    let whole: Vec<usize> = parts.iter().map(|part| part.lines(column.width, part.most, scale).len()).collect();
    let mut given: Vec<usize> = parts.iter().zip(&whole).map(|(part, whole)| part.least.min(*whole)).collect();
    let taken = |given: &[usize]| {
        let shown = parts.iter().zip(given).filter(|(_, lines)| **lines > 0);
        shown.enumerate().map(|(at, (part, lines))| part.high(*lines, at == 0)).sum::<f64>()
    };
    while taken(&given) > room {
        let Some(last) = given.iter().rposition(|lines| *lines > 0) else { break };
        given[last] -= 1;
    }
    loop {
        let mut grew = false;
        for &at in grow {
            if given.get(at).is_some_and(|lines| *lines > 0 && *lines < whole[at]) {
                given[at] += 1;
                if taken(&given) > room {
                    given[at] -= 1;
                } else {
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    let px = |n: f64| (n * scale).round() as i32;
    let (mut lines, mut y) = (Vec::new(), 0.);
    let mut line = |from: f64, high: f64, words: String, style: Style, quiet: bool| lines.push(Line { at: Rect { y: column.y + px(from), height: px(high), ..column }, words, style, quiet });
    let mut first = true;
    for (part, count) in parts.iter().zip(&given).filter(|(_, count)| **count > 0) {
        if !part.name.is_empty() {
            y += if first { 0. } else { APART };
            line(y, NAMED, part.name.to_owned(), Style::Helper, true);
            y += NAMED;
        }
        for words in part.lines(column.width, *count, scale) {
            line(y, high(part.style), words, part.style, part.quiet);
            y += high(part.style);
        }
        first = false;
    }
    (lines, px(y))
}

/// A message in plain words: without the signs a conversation draws, and
/// without empty lines.
fn plain(words: &str) -> String {
    let lines = words.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with("```"));
    let mut plain = String::new();
    for line in lines {
        if plain.len() > WORDS {
            break;
        }
        if !plain.is_empty() {
            plain.push('\n');
        }
        plain.extend(crate::conversations::said::plain(line).chars().filter(|c| !c.is_control()).take(WORDS));
    }
    plain
}

impl Looks {
    /// Looks at this conversation of a computer, or at none: `place` says
    /// whose it is, and of what.
    pub fn at(&mut self, view: View, of: Option<(&Connection, &Conversation)>, place: impl FnOnce() -> String) {
        let key = of.map(|(route, c)| (route.name().to_owned(), c.agent.clone(), c.id.clone(), c.profile.clone(), c.used));
        if self.at.as_ref().map(|at| &at.key) == key.as_ref() {
            return;
        }
        self.at = of.zip(key).map(|((route, conversation), key)| At { key, route: route.clone(), conversation: conversation.clone(), place: place(), since: Instant::now() });
        if self.at.is_some() {
            view.waker().wake_after(REST);
        } else {
            self.high.set(0);
        }
    }

    pub fn any(&self) -> bool {
        self.at.is_some()
    }

    /// Takes what came, and asks for the one looked at once one rested on
    /// it. Whether the card says otherwise by it.
    pub fn tend(&mut self, view: View) -> bool {
        let mut news = false;
        if let Some((key, answer, since)) = &self.asked {
            let told = match answer.try_recv() {
                Ok(told) => Some(told),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(UNREAD.into())),
                // It takes long by now, which is said.
                Err(mpsc::TryRecvError::Empty) => {
                    news = since.elapsed() >= super::PATIENCE;
                    None
                }
            };
            if let Some(told) = told {
                self.kept.push_back((key.clone(), told));
                if self.kept.len() > KEPT {
                    self.kept.pop_front();
                }
                self.asked = None;
                news = true;
            }
        }
        let Some(at) = self.at.as_ref().filter(|at| at.since.elapsed() >= REST) else { return news };
        if self.told(&at.key).is_some() || self.asked.as_ref().is_some_and(|(key, ..)| *key == at.key) {
            return news;
        }
        let (tx, rx) = mpsc::channel();
        let (route, waker, conversation) = (at.route.clone(), view.waker(), at.conversation.clone());
        let asked = std::thread::Builder::new().name("conversation-look".into()).spawn(move || {
            if tx.send(ask_of(&route, &conversation)).is_ok() {
                waker.wake();
            }
        });
        if asked.is_ok() {
            view.waker().wake_after(super::PATIENCE);
            self.asked = Some((at.key.clone(), rx, Instant::now()));
        }
        news
    }

    fn told(&self, key: &Key) -> Option<&Read> {
        self.kept.iter().rev().find(|(of, _)| of == key).map(|(_, told)| told)
    }

    /// The lines of the card and where it stands in `spot`, `now` in
    /// milliseconds since 1970. None while nothing is looked at.
    fn lay_out(&self, spot: Spot, scale: f64, now: u64) -> Option<(Rect, Vec<Line>)> {
        let at = self.at.as_ref()?;
        let px = |n: f64| (n * scale).round() as i32;
        let told = self.told(&at.key);
        let inside = Rect { x: spot.at.x + px(PAD), y: spot.at.y + px(PAD - 2.), width: spot.at.width - 2 * px(PAD), height: spot.at.height - 2 * px(PAD - 2.) };
        let lines = if spot.under { 1 } else { 2 };
        let mut head = vec![
            Part { style: Style::Name, ..Part::text("", &at.conversation.title, (1, lines)) },
            Part { quiet: true, ..Part::text("", &at.place, (1, lines)) },
        ];
        let mut said = Vec::new();
        match told {
            Some(Ok(told)) => {
                head.push(Part { quiet: true, ..Part::text("", &told.times(at.conversation.used, now), (1, 2)) });
                let first = Part::text("First Message", &plain(&told.first), (1, if spot.under { 2 } else { 4 }));
                let yours = told.last.iter().rposition(|(you, text)| *you && *text != told.first);
                let answer = told.last.iter().rposition(|(you, _)| !*you);
                let text = |at: Option<usize>| at.map_or(String::new(), |at| plain(&told.last[at].1));
                let mut last = [(yours, Part::text("Your Last Message", &text(yours), (1, 3))), (answer, Part::text("Last Answer", &text(answer), (2, 12)))];
                // As they were said: one that was not answered comes last.
                last.sort_by_key(|(at, _)| *at);
                if spot.under { head.push(first) } else { said.push(first) }
                said.extend(last.into_iter().filter(|(at, _)| at.is_some()).map(|(_, part)| part));
                if told.changed > 0 {
                    let words = Words::Files(told.files.clone(), told.changed.max(told.files.len()));
                    said.push(Part { words, ..Part::text("Changed Files", "", (1, 5)) });
                }
            }
            Some(Err(why)) => head.push(Part { quiet: true, ..Part::text("", why, (1, 4)) }),
            None if self.asked.as_ref().is_some_and(|(key, _, since)| *key == at.key && since.elapsed() >= super::PATIENCE) => head.push(Part { quiet: true, ..Part::text("", super::LOOKING, (1, 1)) }),
            None => {}
        }
        let (lines, deep) = if spot.under {
            // Two columns: what it is and began with, and what came of it.
            let half = (inside.width - px(24.)) / 2;
            let (mut lines, deep) = flow(head, Rect { width: half, ..inside }, &[3, 2], scale);
            let grow: Vec<usize> = (0..said.len()).rev().collect();
            let (more, deeper) = flow(said, Rect { x: inside.x + inside.width - half, width: half, ..inside }, &grow, scale);
            lines.extend(more);
            (lines, deep.max(deeper))
        } else {
            let heads = head.len();
            head.extend(said);
            let grow: Vec<usize> = (0..heads).chain((heads..head.len()).rev()).collect();
            flow(head, inside, &grow, scale)
        };
        let mut high = deep + 2 * px(PAD - 2.);
        if told.is_none() {
            high = high.max(self.high.get());
        }
        let high = high.min(spot.at.height);
        self.high.set(high);
        Some((Rect { height: high, ..spot.at }, lines))
    }

    /// Where the card stands now.
    pub fn rect(&self, spot: Spot, scale: f64) -> Option<Rect> {
        self.lay_out(spot, scale, now()).map(|(card, _)| card)
    }

    pub fn draw(&self, spot: Spot, scale_: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some((card, lines)) = self.lay_out(spot, scale_, now()) else { return };
        let mut p = Paint { marks, scale: scale_ };
        crate::app::look::surface(&mut p, card, scale::DIALOG, theme.plane(if theme.is_dark() { 1 } else { 2 }), true, theme);
        for line in lines {
            p.text(line.at, &line.words, line.style, Align::Start, if line.quiet { theme.chrome.secondary } else { theme.chrome.label });
        }
    }

    /// The card and its lines, as the window's tests read them.
    pub fn describe(&self, spot: Spot, scale: f64) -> String {
        let Some((card, lines)) = self.lay_out(spot, scale, now()) else { return String::new() };
        let mut out = format!("look card {card} {}\n", if spot.under { "under" } else { "beside" });
        for line in lines {
            out += &format!("look-line {} {}\n", line.at, line.words);
        }
        out
    }
}

/// What is said where a computer could not read one.
pub const UNREAD: &str = "This conversation could not be read.";

/// How a computer from before 0.61 answers what says whose conversation is
/// meant, which it does not know.
const TAKES_NO_ACCOUNT: &str = "Name claude";

/// Asks for a look at one that its computer listed, as the account it is of
/// keeps it.
pub fn ask_of(route: &Connection, conversation: &Conversation) -> Read {
    let (own, whose) = ([conversation.agent.as_str(), &conversation.id], conversation.whose());
    let which: Vec<&str> = own.into_iter().chain(whose.iter().map(String::as_str)).collect();
    match ask(route, &which) {
        Err(why) if !whose.is_empty() && why.starts_with(TAKES_NO_ACCOUNT) => ask(route, &own),
        told => told,
    }
}

/// Asks a conversation's computer for a look at it: by its agent and its id, or
/// by the Terminal that holds it.
pub fn ask(route: &Connection, which: &[&str]) -> Read {
    let answer = crate::app::projects::request(route, &[&["conversation"], which].concat());
    let body = answer.map_err(|why| match (why.as_str(), route.name()) {
        (crate::projects::UNKNOWN, "local") => "Update Moonship on this computer to look into its conversations.".to_owned(),
        (crate::projects::UNKNOWN, name) => format!("Update Moonship on {name} to look into its conversations."),
        _ => why,
    })?;
    Told::read(&body).ok_or_else(|| UNREAD.into())
}

fn now() -> u64 {
    crate::chat::js::now_ms() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_797_800_000_000;

    fn told() -> Told {
        Told {
            first: "Mend the parser: it drops the last row of a table".into(),
            last: vec![(true, "Go on".into()), (false, "**All rows** are read now.\n\n```rust\nlet rows = 4;\n```\n- `src/parse.rs` has it".into())],
            said: Some((12, 26)),
            began: NOW - 86_400_000,
            files: (0..7).map(|n| format!("src/part{n}.rs")).collect(),
            changed: 9,
            ..Told::default()
        }
    }

    /// A look at a conversation whose computer told this, or has not yet.
    fn looks(told: Option<Read>) -> Looks {
        let conversation = Conversation { agent: "claude".into(), id: "a".into(), title: "The parser drops a row".into(), folder: "/w/orbit".into(), used: NOW - 60_000, ..Conversation::default() };
        let key: Key = ("local".into(), "claude".into(), "a".into(), String::new(), conversation.used);
        let at = At { key: key.clone(), route: Connection::default(), conversation, place: "Claude Code · orbit · mend-parser".into(), since: Instant::now() };
        Looks { at: Some(at), kept: told.into_iter().map(|told| (key.clone(), told)).collect(), ..Looks::default() }
    }

    fn lines(looks: &Looks, spot: Spot, scale: f64) -> (Rect, Vec<String>) {
        let (card, lines) = looks.lay_out(spot, scale, NOW).unwrap();
        for line in &lines {
            assert!(line.at.y >= card.y && line.at.y + line.at.height <= card.y + card.height && line.at.x >= card.x && line.at.x + line.at.width <= card.x + card.width, "{:?} in {card:?}: {}", line.at, line.words);
        }
        (card, lines.into_iter().map(|line| line.words).collect())
    }

    #[test]
    fn what_a_computer_tells_of_a_conversation_is_read_and_what_it_leaves_out_is_not_made_up() {
        let body = r#"{"version":1,"agent":"claude","id":"a","title":"Hi","first":"Hi","last":[{"you":true,"text":"Hi"},{"you":false,"text":"Hello"},{"text":7}],"files":["a.rs","b\u0007.rs"],"changed":3,"said":[1,2],"began":5,"record":"/w/a.jsonl","resume":"cd /w && claude --resume a","later":1}"#;
        let expected = Told { id: "a".into(), first: "Hi".into(), last: vec![(true, "Hi".into()), (false, "Hello".into())], said: Some((1, 2)), began: 5, files: vec!["a.rs".into()], changed: 3, record: "/w/a.jsonl".into(), resume: "cd /w && claude --resume a".into() };
        assert_eq!(Told::read(body), Some(expected));
        assert_eq!(Told::read(r#"{"version":1,"first":"","last":[],"files":[],"changed":0}"#), Some(Told::default()));
        assert_eq!((Told::read(r#"{"version":2}"#), Told::read("no")), (None, None));
    }

    #[test]
    fn the_card_stands_beside_the_list_else_under_it_and_nowhere_in_a_small_window() {
        for scale in [1., 2.] {
            let size = |w: f64, h: f64| ((w * scale) as usize, (h * scale) as usize);
            let place_in = |w: f64, h: f64| {
                let spare = spare(size(w, h), scale);
                let rows = [crate::app::picker::High::Row; 30];
                let layout = crate::app::picker::Picker::default().lay_out_tabbed(size(w, h), scale, &rows, super::super::TABS_HIGH, spare);
                (layout.card, place(layout.card, layout.deepest(), size(w, h), scale), layout)
            };
            let (card, spot, _) = place_in(1280., 800.);
            let spot = spot.unwrap();
            assert!(!spot.under && spot.at.y == card.y && spot.at.x == card.x + card.width + (12. * scale) as i32 && spot.at.x + spot.at.width <= (1280. * scale) as i32 - (12. * scale) as i32);
            assert_eq!(place_in(1800., 800.).1.unwrap().at.width, (360. * scale) as i32, "no wider than one reads");
            // The list leaves it room where there is none beside it.
            for (w, h) in [(900., 600.), (1000., 700.), (700., 540.)] {
                let (card, spot, layout) = place_in(w, h);
                let spot = spot.unwrap();
                assert!(spot.under && spot.at.y >= card.y + card.height && spot.at.y + spot.at.height <= (h * scale) as i32 && spot.at.width == card.width, "{w}x{h}: {spot:?} {card:?}");
                assert!(layout.rect(4).is_some(), "{w}x{h}");
            }
            assert_eq!(place_in(560., 400.).1, None);
        }
    }

    #[test]
    fn it_says_what_the_conversation_began_with_and_came_to_as_far_as_there_is_room() {
        for scale in [1., 2.] {
            let px = |n: f64| (n * scale) as i32;
            let spot = Spot { at: Rect { x: px(900.), y: px(100.), width: px(320.), height: px(600.) }, under: false };
            let (card, all) = lines(&looks(Some(Ok(told()))), spot, scale);
            assert!(card.height < spot.at.height, "as high as what it says");
            let from = |name: &str| all.iter().position(|line| line == name).unwrap_or_else(|| panic!("{name}: {all:#?}"));
            assert_eq!((all[0].as_str(), all[1].as_str()), ("The parser drops a row", "Claude Code · orbit · mend-parser"));
            assert!(all[2].starts_with("Began "), "{all:#?}");
            assert!(all[2..from("First Message")].join(" ").ends_with("38 messages"), "{all:#?}");
            assert_eq!(all[from("Your Last Message") + 1], "Go on");
            // The signs of Markdown are not shown.
            assert_eq!(all[from("Last Answer") + 1..from("Changed Files")], ["All rows are read now.", "let rows = 4;", "- src/parse.rs has it"]);
            assert_eq!(all[from("Changed Files") + 1..], ["src/part0.rs", "src/part1.rs", "src/part2.rs", "src/part3.rs", "and 5 more"]);
            // In less room there is less of each, and no line is half there.
            for high in [300., 200., 120., 60.] {
                let (card, some) = lines(&looks(Some(Ok(told()))), Spot { at: Rect { height: px(high), ..spot.at }, under: false }, scale);
                assert!(card.height <= px(high) && some.len() < all.len() && some.first().is_none_or(|first| *first == all[0]), "{high}: {some:#?}");
            }
            // Under the list it has two columns.
            let under = Spot { at: Rect { x: px(100.), y: px(500.), width: px(620.), height: px(180.) }, under: true };
            let (_, wide) = lines(&looks(Some(Ok(told()))), under, scale);
            assert!(wide.iter().any(|line| line == "First Message") && wide.iter().any(|line| line == "Last Answer"), "{wide:#?}");
        }
    }

    #[test]
    fn until_it_is_told_the_card_says_what_the_list_knows_and_why_where_nothing_is() {
        let spot = Spot { at: Rect { x: 900, y: 100, width: 320, height: 600 }, under: false };
        let waits = looks(None);
        assert_eq!(lines(&waits, spot, 1.).1, ["The parser drops a row", "Claude Code · orbit · mend-parser"]);
        // It keeps the height it had for the one before.
        waits.high.set(400);
        assert_eq!(lines(&waits, spot, 1.).0.height, 400);
        let old = "Update Moonship on studio to look into its conversations.";
        assert_eq!(lines(&looks(Some(Err(old.into()))), spot, 1.).1[2..].join(" "), old);
        // One not answered: what the person said last stands last. The first
        // message is not said twice.
        let open = Told { last: vec![(false, "Which one?".into()), (true, "The second".into())], ..told() };
        let (_, says) = lines(&looks(Some(Ok(open))), spot, 1.);
        let at = |name: &str| says.iter().position(|line| line == name);
        assert!(at("Last Answer") < at("Your Last Message"), "{says:#?}");
        let once = Told { last: vec![(true, "Hi".into())], first: "Hi".into(), files: vec![], changed: 0, said: Some((1, 0)), began: 0, ..Told::default() };
        let (_, says) = lines(&looks(Some(Ok(once))), spot, 1.);
        assert_eq!(says[3..], ["First Message", "Hi"], "{says:#?}");
        assert!(says[2].starts_with("Last used ") && says[2].ends_with("1 message"), "{says:#?}");
    }
}
