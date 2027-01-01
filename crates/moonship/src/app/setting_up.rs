//! Moonship in the agents of every computer (ADR 0072): how it stands on
//! each, as its Core tells it with its list, and the card that asks about
//! all of them at once, whatever opened it, and then tells how each goes.
use super::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{self, Float, Kind, State as Face},
    marks,
    question::{even, filled},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::visible,
    theme::{Theme, scale},
};
use crate::agents::Agent;
use crate::chat::js::J;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, modifiers};

/// How Moonship stands in a profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Set,
    /// Some of it was never there.
    Never,
    /// Some of it was, and somebody took it away.
    Gone,
    /// Something of it was changed, or is another's.
    Changed,
    /// It could not be put there: why.
    Cannot,
    /// Codex is still to ask whether it may run the hook.
    Asks,
    /// A word of a later Moonship, which this window is to be updated for.
    Later,
}

impl State {
    fn read(word: &str) -> State {
        match word {
            "set" => State::Set,
            "never" => State::Never,
            "gone" => State::Gone,
            "changed" => State::Changed,
            "cannot" => State::Cannot,
            "asks" => State::Asks,
            _ => State::Later,
        }
    }
}

/// A profile of a computer, and the piece of Moonship's that its state is
/// about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub state: State,
    /// "skill", "hook", "mod" or "extension"; its file there, whole and from
    /// the home folder; whether that is another's; and why it could not be
    /// put there.
    pub part: String,
    pub path: String,
    pub shown: String,
    pub anothers: bool,
    pub why: String,
    /// That Codex asks was said in one of its chats.
    pub heard: bool,
    /// It keeps its own where another profile does, which was told before.
    shares: bool,
}

/// How the agents of one computer are set up.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    /// What the person said of this computer, if they did.
    pub said: Option<bool>,
    pub rows: Vec<Row>,
    /// Why nothing is known of it there, or why it asks once more.
    pub why: String,
}

impl Told {
    /// Reads what a list says of it ([`crate::agents::setup::LISTED`]).
    pub fn read(told: &str) -> Option<Told> {
        let told = J::parse(told)?;
        let row = |row: &J| {
            let word = |key: &str| row.str(key).unwrap_or_default().to_owned();
            Some(Row {
                id: row.str("id").filter(|id| !id.is_empty())?.to_owned(),
                state: State::read(row.str("state")?),
                part: word("part"),
                path: word("path"),
                shown: word("shown"),
                anothers: row.flag("anothers"),
                why: word("why"),
                heard: row.flag("heard"),
                shares: row.flag("shares"),
            })
        };
        Some(Told { said: told.str("said").map(|said| said == "yes"), rows: told.arr("profiles").iter().filter_map(row).collect(), why: told.str("why").unwrap_or_default().to_owned() })
    }

    pub fn row(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|row| row.id == id)
    }

    /// Whether it is not set up in `row`: something was never there, cannot be
    /// put there, or was taken away and nobody said yes since.
    pub fn misses(&self, row: &Row) -> bool {
        matches!(row.state, State::Never | State::Cannot) || row.state == State::Gone && self.said != Some(true)
    }

    fn incomplete(&self) -> bool {
        self.rows.iter().any(|row| self.misses(row))
    }

    /// How many of its accounts have it not, and never had. What cannot be
    /// put there is one of them until somebody said yes.
    pub fn lacks(&self) -> usize {
        let never = |row: &Row| row.state == State::Never || row.state == State::Cannot && self.said.is_none();
        self.rows.iter().filter(|row| !row.shares && never(row)).count()
    }

    /// Whether it is offered by itself: not where the person said no.
    pub fn offered(&self) -> bool {
        self.said != Some(false) && self.lacks() > 0
    }

    /// Whether an agent called `name` is there.
    fn has(&self, name: &str) -> bool {
        self.rows.iter().any(|row| agent(&row.id) == name)
    }

    /// The agents there, each once.
    fn each(&self) -> Vec<Each<'_>> {
        let mut all: Vec<Each<'_>> = Vec::new();
        for row in &self.rows {
            let (name, own) = (agent(&row.id), usize::from(!row.shares));
            let (misses, gone) = (self.misses(row), if row.state == State::Gone { own } else { 0 });
            match all.iter_mut().find(|one| one.name == name) {
                Some(one) => (one.accounts, one.misses, one.gone) = (one.accounts + own, one.misses || misses, one.gone + gone),
                None => all.push(Each { name, accounts: own, misses, gone }),
            }
        }
        all
    }

    /// Them in a line: "Claude Code (5 accounts), Codex, Pi".
    pub fn agents(&self) -> String {
        self.each().iter().map(|one| if one.accounts > 1 { format!("{} ({})", one.title(), one.accounts()) } else { one.title() }).collect::<Vec<_>>().join(", ")
    }
}

/// An agent of a computer, with how many accounts it has there, whether one
/// of them lacks it, and from how many it was taken away.
struct Each<'a> {
    name: &'a str,
    accounts: usize,
    misses: bool,
    gone: usize,
}

impl Each<'_> {
    fn title(&self) -> String {
        Agent::offered(self.name).map_or_else(|| self.name.to_owned(), |agent| agent.title().to_owned())
    }

    /// "5 accounts"; nothing of one alone.
    fn accounts(&self) -> String {
        if self.accounts > 1 { format!("{} accounts", self.accounts) } else { String::new() }
    }

    /// How it stands where nothing is to be done; none while it lacks it.
    fn stands(&self) -> Option<(String, Ink)> {
        match self.gone {
            _ if self.misses => None,
            0 => Some(("Set up".to_owned(), Ink::Done)),
            gone if gone == self.accounts => Some(("Taken away".to_owned(), Ink::Quiet)),
            gone => Some((format!("Set up for {} of {}", self.accounts - gone, self.accounts), Ink::Quiet)),
        }
    }
}

/// The agent a profile is of, by its id.
fn agent(id: &str) -> &str {
    id.split('@').next().unwrap_or(id)
}

/// How the window reaches a computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    There,
    /// Its Moonship is an earlier one, that does not know of this.
    Older,
    /// That is brought up to date, and has come so far; or was not, and why.
    Updates(String),
    NotUpdated(String),
    Away,
}

/// One the card tells of, as the window has it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    /// "local", or its name; and as a row calls it.
    pub name: String,
    pub title: String,
    pub reach: Reach,
    /// None before its Core told it.
    pub told: Option<Told>,
}

impl Machine {
    /// As a sentence calls it.
    fn place(&self) -> String {
        if self.name == "local" { super::agents::this_place().to_owned() } else { visible(&self.title) }
    }
}

/// What one line says of all of them together, in Settings and on the
/// Welcome page, and whether that is that nothing is missing: none where no
/// agent was found, or none of them told.
pub fn summed(machines: &[Machine]) -> Option<(String, bool)> {
    let told: Vec<(&Machine, &Told)> = machines.iter().filter_map(|of| Some((of, of.told.as_ref()?))).filter(|(_, told)| !told.rows.is_empty()).collect();
    let missing: Vec<_> = told.iter().filter(|(_, told)| told.incomplete()).collect();
    let alone = machines.len() == 1;
    Some(match (told.as_slice(), missing.as_slice()) {
        ([], _) => return None,
        (_, []) if alone => ("✓ Set up".to_owned(), true),
        ([one], []) => (format!("✓ On {}", one.0.place()), true),
        (all, []) if all.len() == machines.len() && all.len() == 2 => ("✓ On both computers".to_owned(), true),
        (all, []) if all.len() == machines.len() => (format!("✓ On all {} computers", all.len()), true),
        (some, []) => (format!("✓ On {} computers", some.len()), true),
        (_, [(_, told)]) if alone => {
            let mut lack: Vec<&str> = Vec::new();
            for row in told.rows.iter().filter(|row| told.misses(row)) {
                let title = Agent::offered(agent(&row.id)).map_or(agent(&row.id), |agent| agent.title());
                if !lack.contains(&title) {
                    lack.push(title);
                }
            }
            let none = told.rows.iter().all(|row| told.misses(row));
            (if none { "Not set up".to_owned() } else { format!("Not set up for {}", crate::versions::and(&lack.iter().map(|title| (*title).to_owned()).collect::<Vec<_>>())) }, false)
        }
        (_, [(of, _)]) => (format!("Missing on {}", of.place()), false),
        (_, many) => (format!("Missing on {} computers", many.len()), false),
    })
}

/// What the button beside that line says, which opens the card: where nothing
/// is missing it asks nothing, and shows how each of them stands.
pub fn opens(summed: Option<&(String, bool)>) -> &'static str {
    if summed.is_some_and(|(_, all)| *all) { "Show" } else { "Set Up…" }
}

/// How setting up the agents of a computer goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Goes {
    /// It was asked for, and waits for its Moonship to be updated or for the
    /// computer to come back.
    Wanted,
    Runs,
    Done,
    Failed(String),
}

struct Line {
    of: Machine,
    ticked: bool,
    goes: Option<Goes>,
    /// Its files, each with the word for how it stands: read as the card
    /// opens.
    files: Vec<(String, String, String)>,
}

impl Line {
    /// Whether there is something to do there, or may be.
    fn open(&self) -> bool {
        match self.of.reach {
            Reach::There => self.of.told.as_ref().is_none_or(Told::incomplete),
            _ => true,
        }
    }

    /// How it stands with it, in place of its tick; none while that is still
    /// the person's to say.
    fn sign(&self) -> Option<Mark_> {
        match (&self.goes, &self.of.reach) {
            (Some(Goes::Failed(_)), _) | (Some(_), Reach::NotUpdated(_)) => Some(Mark_::Failed),
            (Some(Goes::Done), _) => Some(Mark_::Done),
            (Some(Goes::Wanted), Reach::Away) => Some(Mark_::Waits),
            (Some(Goes::Runs | Goes::Wanted), _) => Some(Mark_::Turns),
            (None, _) if !self.open() && self.of.told.as_ref().is_some_and(|told| !told.rows.is_empty()) => Some(Mark_::Done),
            (None, _) => None,
        }
    }

    /// What stands under its name.
    fn says(&self) -> (String, Ink) {
        if let Some(Goes::Failed(why)) = &self.goes {
            return (why.clone(), Ink::Failed);
        }
        let quiet = |words: &str| (words.to_owned(), Ink::Quiet);
        match (&self.of.reach, &self.of.told) {
            (Reach::Updates(step), _) => (format!("Moonship · {step}"), Ink::Quiet),
            (Reach::NotUpdated(why), _) => (format!("Its Moonship was not updated. {why}"), Ink::Failed),
            (Reach::Older, _) => quiet("Moonship is updated there first."),
            (Reach::Away, _) => quiet("Not connected. It is set up when it comes back."),
            (Reach::There, None) => quiet("Its agents are being looked for…"),
            (Reach::There, Some(told)) if !told.why.is_empty() => (told.why.clone(), Ink::Failed),
            (Reach::There, Some(told)) if told.rows.is_empty() => quiet("No agent is installed there."),
            (Reach::There, Some(told)) => (told.agents(), Ink::Quiet),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    Plain,
    Quiet,
    Failed,
    Done,
}

/// What can be pressed on the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    /// The tick of a computer, by its place in the list; and of what comes
    /// later.
    Tick(usize),
    Later,
    Details,
    Again(usize),
    /// Puts the card away: "Not Now", or "Close" once it goes.
    Close,
    Go,
}

/// What the window does after an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
    /// The person said yes: the rows say of which computers.
    Go,
    /// The same again of one, by its name.
    Again(String),
}

enum Piece {
    Words(String, Ink, Style, Align),
    /// Before a sentence that says what it is good for.
    Good,
    /// An agent by its mark.
    Tile(Option<Agent>),
    Tick(At, bool, bool),
    Sign(Mark_),
    Button(At, String, Kind, bool),
    Rule,
    /// The arrow of what opens, and whether it is open.
    Arrow(bool),
}

/// How a computer is marked once it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark_ {
    Waits,
    Turns,
    Done,
    Failed,
}

/// Files that are put, each by what it is and where it goes.
type Files = Vec<(String, String)>;

/// Where its parts lie. What is between the title and the answers scrolls
/// where the window is too low for all of it.
struct Laid {
    card: Rect,
    head: Vec<(Piece, Rect)>,
    view: Rect,
    full: i32,
    group: Rect,
    /// The files, in a quiet block.
    block: Option<Rect>,
    rows: Vec<(Piece, Rect)>,
    /// Each computer's, whole.
    lines: Vec<Rect>,
    foot: Vec<(Piece, Rect)>,
}

/// How wide it is, in points, where the window has the room: what it is good
/// for stands in a line each. And how far those stand from their marks.
const WIDE: f64 = 540.;
const GOOD: f64 = 18.;

pub struct SettingUp {
    lines: Vec<Line>,
    later: bool,
    details: bool,
    focus: Option<At>,
    hover: Option<At>,
    held: Option<At>,
    /// How far what is between the title and the answers is scrolled, in
    /// points.
    top: f64,
    /// The person said yes.
    going: bool,
    step: std::cell::Cell<u8>,
}

impl SettingUp {
    pub fn new(machines: Vec<Machine>) -> SettingUp {
        let mut card = SettingUp { lines: Vec::new(), later: true, details: false, focus: None, hover: None, held: None, top: 0., going: false, step: std::cell::Cell::new(0) };
        card.take(machines);
        card.focus = Some(if card.asks() { At::Go } else { At::Close });
        card
    }

    /// Takes the computers as they are now: whether that changes what shows.
    pub fn take(&mut self, machines: Vec<Machine>) -> bool {
        let before: Vec<_> = self.lines.iter().map(|line| line.of.clone()).collect();
        if before == machines {
            return false;
        }
        let mut old = std::mem::take(&mut self.lines);
        for of in machines {
            let line = match old.iter().position(|line| line.of.name == of.name) {
                Some(at) => Line { of, ..old.swap_remove(at) },
                None => {
                    let mut line = Line { of, ticked: true, goes: None, files: Vec::new() };
                    // One of which the person said no is ticked by them.
                    line.ticked = line.open() && line.of.told.as_ref().is_none_or(|told| told.said != Some(false) || told.rows.is_empty());
                    line
                }
            };
            self.lines.push(line);
        }
        true
    }

    /// The files of a computer, as its Core answered.
    pub fn files(&mut self, name: &str, answer: &str) {
        let Some(line) = self.lines.iter_mut().find(|line| line.of.name == name) else { return };
        let Some(told) = J::parse(answer) else { return };
        let word = |file: &J, key: &str| file.str(key).unwrap_or_default().to_owned();
        line.files = told.arr("files").iter().map(|file| (word(file, "part"), word(file, "shown"), word(file, "stands"))).collect();
    }

    /// Whether it still asks, and has something to ask.
    pub fn asks(&self) -> bool {
        !self.going && self.lines.iter().any(Line::open)
    }

    /// Whether what comes later is set up too.
    pub fn later(&self) -> bool {
        self.later
    }

    /// Where it asks of one computer alone, the agents there: they are its
    /// rows, and there is none to be left out.
    fn alone(&self) -> Option<Vec<Each<'_>>> {
        let [line] = self.lines.as_slice() else { return None };
        line.of.told.as_ref().map(Told::each).filter(|all| !all.is_empty())
    }

    /// Whether a computer that is asked about is to be set up.
    fn chooses(&self, line: &Line) -> bool {
        line.ticked || self.alone().is_some()
    }

    /// The computers that are to be set up, and those that are not.
    pub fn chosen(&self) -> (Vec<String>, Vec<String>) {
        let open = self.lines.iter().filter(|line| line.open());
        let (yes, no): (Vec<&Line>, Vec<&Line>) = open.partition(|line| self.chooses(line));
        let names = |lines: Vec<&Line>| lines.into_iter().map(|line| line.of.name.clone()).collect();
        (names(yes), names(no))
    }

    pub fn goes(&mut self, name: &str, goes: Goes) {
        self.going = true;
        if let Some(line) = self.lines.iter_mut().find(|line| line.of.name == name) {
            line.goes = Some(goes);
        }
        if !matches!(self.focus, Some(At::Again(_))) {
            self.focus = Some(At::Close);
        }
    }

    /// Those that are still to be asked, with how the window reaches them.
    pub fn wanted(&self) -> Vec<(String, Reach)> {
        self.lines.iter().filter(|line| line.goes == Some(Goes::Wanted)).map(|line| (line.of.name.clone(), line.of.reach.clone())).collect()
    }

    /// How many are set up, once all of them are or wait for the computer to
    /// come back; none while one still goes or was not.
    pub fn over(&self) -> Option<usize> {
        let went = |line: &&Line| line.goes.is_some();
        let well = |line: &Line| line.goes == Some(Goes::Done) || line.goes == Some(Goes::Wanted) && line.of.reach == Reach::Away;
        (self.going && self.lines.iter().filter(went).all(well)).then(|| self.lines.iter().filter(|line| line.goes == Some(Goes::Done)).count())
    }

    /// Whether something on it turns, to be drawn again soon.
    pub fn turns(&self) -> bool {
        self.lines.iter().any(|line| line.goes == Some(Goes::Runs) || line.goes.is_some() && matches!(line.of.reach, Reach::Updates(_)))
    }

    pub fn step(&self, step: u8) {
        self.step.set(step);
    }

    fn title(&self) -> String {
        if self.going {
            let one = |mark: Mark_| self.lines.iter().any(|line| line.goes.is_some() && line.sign() == Some(mark));
            return match (one(Mark_::Turns), one(Mark_::Failed)) {
                (true, _) => "Setting up your agents…",
                (_, true) => "Not all of your agents are set up",
                _ => "Your agents are set up",
            }.to_owned();
        }
        let open: Vec<&Line> = self.lines.iter().filter(|line| line.open()).collect();
        match open.as_slice() {
            [] if self.lines.iter().all(|line| line.of.told.as_ref().is_some_and(|told| told.rows.is_empty())) => "No agent was found".to_owned(),
            [] => "Your agents are set up".to_owned(),
            [one] if one.of.name == "local" => "Set up your agents?".to_owned(),
            [one] => format!("Set up your agents on {}?", one.of.place()),
            many => format!("Set up your agents on {} computers?", many.len()),
        }
    }

    /// What it is good for: only what is true of an agent that was found,
    /// and is not there without it.
    fn good_for(&self) -> Vec<&'static str> {
        let has = |name: &str| self.lines.iter().any(|line| line.of.told.as_ref().is_some_and(|told| told.has(name)));
        let mut says = vec!["Your agents can ask each other, use the browser and run servers in tabs."];
        if has("claude") {
            says.push("Claude Code goes on with its conversation after a restart.");
        }
        match (has("claude"), has("pi")) {
            (true, true) => says.push("You see how full a conversation in a Terminal is, with Claude Code and Pi."),
            (true, false) => says.push("You see how full a conversation in a Terminal is, with Claude Code."),
            (false, true) => says.push("Edit from Here also works in the chat of Pi in a Terminal."),
            _ => {}
        }
        says
    }

    fn lay_out(&self, size: (usize, usize), scale_: f64) -> Laid {
        let px = |n: f64| (n * scale_).round() as i32;
        let wide = |style: Style, words: &str| (style.wide(words) * scale_).ceil() as i32;
        let width = px(WIDE).min(size.0 as i32 - 2 * px(12.)).max(0);
        let inner = width - 2 * px(20.);
        let lines_in = |words: &str, style: Style, room: i32| -> Vec<String> { even(words, style, f64::from(room) / scale_).into_iter().map(|row| words[row].trim_end().to_owned()).collect() };
        let words = |words: String, ink: Ink, style: Style| Piece::Words(words, ink, style, Align::Start);

        // From the card's own corner, moved where the card is at the end.
        let x = px(20.);
        let mut head = Vec::new();
        let mut y = px(18.);
        for line in lines_in(&self.title(), Style::Headline, inner) {
            head.push((words(line, Ink::Plain, Style::Headline), Rect { x, y, width: inner, height: px(22.) }));
            y += px(22.);
        }
        y += px(6.);
        let top = y;

        // What scrolls, from the top of its view.
        let mut rows = Vec::new();
        let mut y = 0;
        if self.asks() {
            // One computer alone has no line of its own that says it.
            let why = self.alone().and(self.lines.first()).and_then(|line| line.of.told.as_ref()).map_or("", |told| told.why.as_str());
            if !why.is_empty() {
                for line in lines_in(why, Style::Quiet, inner) {
                    rows.push((words(line, Ink::Plain, Style::Quiet), Rect { x, y, width: inner, height: px(19.) }));
                    y += px(19.);
                }
                y += px(9.);
            }
            for says in self.good_for() {
                let after = px(GOOD);
                rows.push((Piece::Good, Rect { x, y, width: px(12.), height: px(19.) }));
                for line in filled(says, Style::Quiet, f64::from(inner - after) / scale_) {
                    rows.push((words(says[line].to_owned(), Ink::Plain, Style::Quiet), Rect { x: x + after, y, width: inner - after, height: px(19.) }));
                    y += px(19.);
                }
                y += px(3.);
            }
            y += px(9.);
        }
        let begins = y;
        let (inside, box_) = (px(14.), px(16.));
        let (from, mut lines) = (x + inside + box_ + px(11.), Vec::new());
        // One computer alone is told by its agents.
        let alone = self.alone();
        for (at, one) in alone.iter().flatten().enumerate() {
            let side = px(20.);
            if at > 0 {
                rows.push((Piece::Rule, Rect { x: x + inside, y, width: inner - inside, height: px(1.).max(1) }));
            }
            let row = Rect { x, y: y + px(9.), width: inner, height: side };
            rows.push((Piece::Tile(Agent::offered(one.name)), Rect { x: x + inside - (side - box_) / 2, y: row.y, width: side, height: side }));
            // How it stands, at the row's end.
            let end = match one.stands() {
                Some((says, ink)) => {
                    let w = wide(Style::Note, &says);
                    Some((words(says, ink, Style::Note), Rect { x: x + inner - inside - w, y: row.y, width: w, height: side }))
                }
                None if matches!(self.lines[0].goes, Some(Goes::Runs | Goes::Wanted)) => Some((Piece::Sign(Mark_::Turns), Rect { x: x + inner - inside - box_, y: row.y + (side - box_) / 2, width: box_, height: box_ })),
                None => None,
            };
            let to = end.as_ref().map_or(x + inner - inside, |(_, r)| r.x - px(10.));
            let title = one.title();
            let w = wide(Style::Title, &title).min(to - from);
            rows.push((words(title, Ink::Plain, Style::Title), Rect { x: from, y: row.y, width: w, height: side }));
            if one.accounts > 1 {
                rows.push((words(one.accounts(), Ink::Quiet, Style::Note), Rect { x: from + w + px(8.), y: row.y, width: (to - from - w - px(8.)).max(0), height: side }));
            }
            rows.extend(end);
            y += side + px(18.);
        }
        for (at, line) in self.lines.iter().enumerate() {
            let row = y;
            if alone.is_some() && !matches!(line.goes, Some(Goes::Failed(_))) {
                lines.push(Rect { x, y: begins, width: inner, height: y - begins });
                continue;
            }
            if at > 0 || alone.is_some() {
                rows.push((Piece::Rule, Rect { x: x + inside, y, width: inner - inside, height: px(1.).max(1) }));
            }
            y += px(10.);
            let mark = Rect { x: x + inside, y: y + (px(18.) - box_) / 2, width: box_, height: box_ };
            let sign = line.sign();
            match sign {
                Some(sign) => rows.push((Piece::Sign(sign), mark)),
                None if self.going || !line.open() => {}
                None => rows.push((Piece::Tick(At::Tick(at), line.ticked, false), mark)),
            }
            // What stands at the end of the first line: a button, or that it
            // is set up.
            let mut end = x + inner - inside;
            let again = sign == Some(Mark_::Failed);
            if again {
                let w = look::button_wide("Try Again", false, scale_);
                rows.push((Piece::Button(At::Again(at), "Try Again".into(), Kind::Plain, false), Rect { x: end - w, y: y - px(4.), width: w, height: px(26.) }));
                end -= w + px(10.);
            } else if sign == Some(Mark_::Done) {
                let w = wide(Style::Note, "Set up");
                rows.push((Piece::Words("Set up".into(), Ink::Done, Style::Note, Align::Start), Rect { x: end - w, y, width: w, height: px(18.) }));
                end -= w + px(10.);
            }
            rows.push((words(visible(&line.of.title), if self.going && line.goes.is_none() { Ink::Quiet } else { Ink::Plain }, Style::Title), Rect { x: from, y, width: end - from, height: px(18.) }));
            y += px(19.);
            let (says, ink) = line.says();
            // Beside a button, which is higher than the first line.
            let room = if again { end - px(6.) } else { x + inner - inside } - from;
            for line in lines_in(&says, Style::Note, room) {
                rows.push((words(line, ink, Style::Note), Rect { x: from, y, width: room, height: px(16.) }));
                y += px(16.);
            }
            y += px(10.);
            lines.push(Rect { x, y: row, width: inner, height: y - row });
        }
        let group = Rect { x, y: begins, width: inner, height: y - begins };
        let mut block = None;
        if self.asks() {
            y += px(12.);
            let line = Rect { x, y, width: inner, height: px(22.) };
            rows.push((Piece::Tick(At::Later, self.later, false), Rect { x, y: y + px(3.), width: box_, height: box_ }));
            rows.push((words("Also agents, accounts and computers that I add later".into(), Ink::Plain, Style::Quiet), Rect { x: x + px(24.), width: inner - px(24.), ..line }));
            y += px(28.);
            rows.push((Piece::Arrow(self.details), Rect { x: x + px(1.), y: y + px(4.), width: px(14.), height: px(14.) }));
            rows.push((words("Details".into(), Ink::Quiet, Style::Quiet), Rect { x: x + px(24.), y, width: wide(Style::Quiet, "Details") + px(8.), height: px(22.) }));
            y += px(24.);
            if self.details {
                let at = y;
                y += px(8.);
                for (title, files) in self.files_told() {
                    rows.push((words(title, Ink::Plain, Style::Note), Rect { x: x + px(10.), y, width: inner - px(20.), height: px(18.) }));
                    y += px(18.);
                    for (part, file) in files {
                        let after = px(76.);
                        rows.push((words(part, Ink::Quiet, Style::Note), Rect { x: x + px(10.), y, width: after - px(8.), height: px(17.) }));
                        let room = inner - px(20.) - after;
                        rows.push((words(look::fit_path(&file, Style::Code, room, scale_), Ink::Quiet, Style::Code), Rect { x: x + px(10.) + after, y, width: room, height: px(17.) }));
                        y += px(17.);
                    }
                    y += px(6.);
                }
                y += px(4.);
                block = Some(Rect { x, y: at, width: inner, height: y - at });
                y += px(6.);
                for line in lines_in("What you changed yourself stays as it is. To take all of it away: Settings › Agents › … › Take Moonship Out of These Agents.", Style::Note, inner) {
                    rows.push((words(line, Ink::Quiet, Style::Note), Rect { x, y, width: inner, height: px(16.) }));
                    y += px(16.);
                }
            }
        }
        y += px(6.);
        let full = y;
        let answers = px(10. + 28. + 16.);
        let most = size.1 as i32 - 2 * px(8.);
        let high = (top + full + answers).min(most).max(0);
        let card = look::dialog_at(size, high, scale_);
        let card = Rect { x: (size.0 as i32 - width) / 2, width, ..card };
        let view = Rect { x: card.x, y: card.y + top, width, height: (card.height - top - answers).max(0) };
        let scrolled = (crate::between(self.top, 0., f64::from((full - view.height).max(0)) / scale_) * scale_).round() as i32;
        let moved = |r: Rect, dy: i32| Rect { x: r.x + card.x, y: r.y + dy, ..r };
        let down = view.y - scrolled;

        let mut foot = Vec::new();
        let y = card.y + card.height - px(16. + 28.);
        let mut end = card.x + width - px(20.);
        let mut button = |at: At, says: &str, kind: Kind, off: bool| {
            let w = look::button_wide(says, false, scale_).max(px(72.)).min(inner / 2);
            foot.push((Piece::Button(at, says.to_owned(), kind, off), Rect { x: end - w, y, width: w, height: px(28.) }));
            end -= w + px(8.);
        };
        if self.asks() {
            button(At::Go, "Set Up", Kind::Main, self.chosen().0.is_empty());
            button(At::Close, "Not Now", Kind::Plain, false);
        } else {
            button(At::Close, if self.going && self.over().is_none() { "Close" } else { "Done" }, Kind::Plain, false);
        }
        Laid {
            card,
            head: head.into_iter().map(|(piece, r)| (piece, moved(r, card.y))).collect(),
            view,
            full,
            group: moved(group, down),
            block: block.map(|r| moved(r, down)),
            rows: rows.into_iter().map(|(piece, r)| (piece, moved(r, down))).collect(),
            lines: lines.into_iter().map(|r| moved(r, down)).collect(),
            foot,
        }
    }

    /// What is put, by the computers it is put on: those that have the same
    /// files as another are told with it.
    fn files_told(&self) -> Vec<(String, Files)> {
        let mut told: Vec<(Vec<String>, Files)> = Vec::new();
        for line in self.lines.iter().filter(|line| line.open() && self.chooses(line)) {
            let files: Files = line.files.iter().filter(|(.., stands)| matches!(stands.as_str(), "never" | "gone" | "earlier")).map(|(part, shown, _)| (part.clone(), shown.clone())).collect();
            if files.is_empty() {
                continue;
            }
            match told.iter_mut().find(|(_, same)| *same == files) {
                Some((names, _)) => names.push(visible(&line.of.title)),
                None => told.push((vec![visible(&line.of.title)], files)),
            }
        }
        told.into_iter().map(|(names, files)| (crate::versions::and(&names), files)).collect()
    }

    fn controls(&self, laid: &Laid) -> Vec<(At, Rect, bool)> {
        let mut all = Vec::new();
        for (piece, r) in laid.rows.iter().chain(&laid.foot) {
            match piece {
                Piece::Tick(at @ At::Tick(n), _, off) => all.push((at.clone(), laid.lines.get(*n).copied().unwrap_or(*r), *off)),
                // Its words are pressed with it.
                Piece::Tick(at, _, off) => all.push((at.clone(), Rect { width: laid.group.width, ..*r }, *off)),
                Piece::Arrow(_) => all.push((At::Details, Rect { x: r.x, y: r.y - (r.height / 3), width: laid.group.width / 3, height: r.height * 5 / 3 }, false)),
                Piece::Button(at, _, _, off) => all.push((at.clone(), *r, *off)),
                _ => {}
            }
        }
        all
    }

    fn at(&self, laid: &Laid, x: f64, y: f64) -> Option<At> {
        let seen = |at: &At| matches!(at, At::Close | At::Go) || laid.view.contains(x, y);
        self.controls(laid).into_iter().rev().find(|(at, r, off)| !off && r.contains(x, y) && seen(at)).map(|(at, ..)| at)
    }

    /// Whether a pixel of the window is the card's.
    pub fn inside(&self, x: f64, y: f64, size: (usize, usize), scale: f64) -> bool {
        self.lay_out(size, scale).card.contains(x, y)
    }

    fn press(&mut self, at: At) -> Outcome {
        match at {
            At::Tick(n) => {
                if let Some(line) = self.lines.get_mut(n) {
                    line.ticked = !line.ticked;
                }
            }
            At::Later => self.later = !self.later,
            At::Details => self.details = !self.details,
            At::Again(n) => return self.lines.get(n).map_or(Outcome::Stay, |line| Outcome::Again(line.of.name.clone())),
            At::Close => return Outcome::Close,
            At::Go if self.chosen().0.is_empty() => {}
            At::Go => return Outcome::Go,
        }
        Outcome::Stay
    }

    pub fn input(&mut self, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.repeat && !key.composing => {
                self.held = None;
                let laid = self.lay_out(size, scale);
                let order: Vec<At> = self.controls(&laid).into_iter().filter(|(.., off)| !off).map(|(at, ..)| at).collect();
                let at = self.focus.as_ref().and_then(|focus| order.iter().position(|at| at == focus));
                match key.code {
                    0x35 => return Outcome::Close,
                    0x30 if !order.is_empty() => {
                        let next = match at {
                            Some(at) if key.modifiers & modifiers::SHIFT != 0 => (at + order.len() - 1) % order.len(),
                            Some(at) => (at + 1) % order.len(),
                            None => 0,
                        };
                        self.focus = Some(order[next].clone());
                        self.reveal(size, scale);
                    }
                    0x24 | 0x4c if key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) == 0 => {
                        let at = match self.focus.clone() {
                            // Return says yes wherever a tick is chosen.
                            Some(At::Tick(_) | At::Later | At::Details) | None if self.asks() => At::Go,
                            Some(at) => at,
                            None => At::Close,
                        };
                        return self.press(at);
                    }
                    0x31 => {
                        if let Some(at) = self.focus.clone() {
                            return self.press(at);
                        }
                    }
                    _ => {}
                }
            }
            Event::Mouse(mouse) => {
                let laid = self.lay_out(size, scale);
                let at = self.at(&laid, mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(if at.is_some() { Pointer::Link } else { Pointer::Arrow });
                        self.hover = at;
                    }
                    MouseKind::Down if mouse.button == 0 => self.held = at,
                    MouseKind::Up if mouse.button == 0 => {
                        if let Some(held) = self.held.take().filter(|held| Some(held) == at.as_ref()) {
                            return self.press(held);
                        }
                    }
                    _ => {}
                }
            }
            Event::Scroll(scroll) => {
                let laid = self.lay_out(size, scale);
                if laid.view.contains(scroll.x, scroll.y) {
                    let by = if scroll.precise { scroll.dy } else { scroll.dy * 30. };
                    self.top = crate::between(self.top - by, 0., f64::from((laid.full - laid.view.height).max(0)) / scale);
                }
            }
            Event::Left => (self.hover, self.held) = (None, None),
            Event::Focus(false) | Event::Visible(false) => self.held = None,
            _ => {}
        }
        Outcome::Stay
    }

    /// Scrolls what the keys are on into sight.
    fn reveal(&mut self, size: (usize, usize), scale: f64) {
        let laid = self.lay_out(size, scale);
        let Some((_, r, _)) = self.controls(&laid).into_iter().find(|(at, ..)| Some(at) == self.focus.as_ref() && !matches!(at, At::Close | At::Go)) else { return };
        let by = (laid.view.y - r.y).max(0) - (r.y + r.height - laid.view.y - laid.view.height).max(0);
        self.top = crate::between(self.top - f64::from(by) / scale, 0., f64::from((laid.full - laid.view.height).max(0)) / scale);
    }

    pub fn draw(&self, size: (usize, usize), scale_: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let laid = self.lay_out(size, scale_);
        let mut p = Paint { marks, scale: scale_ };
        look::scrim(&mut p, size, theme);
        look::float(&mut p, laid.card, Float::Dialog, theme);
        let ink = |ink: Ink| match ink {
            Ink::Plain => c.label,
            Ink::Quiet => c.secondary,
            Ink::Failed => theme.status_label("error"),
            Ink::Done => theme.status_label("done"),
        };
        let face = |at: &At, off: bool| Face { hover: self.hover.as_ref() == Some(at) && !off, pressed: self.held.as_ref() == Some(at), off, focus: self.focus.as_ref() == Some(at) };
        let one = |p: &mut Paint<'_, '_>, piece: &Piece, r: Rect| match piece {
            Piece::Words(words, of, style, align) => p.text(r, words, *style, *align, ink(*of)),
            Piece::Good => p.sized(r, Icon::Check, 11., theme.accent()),
            Piece::Tile(agent) => marks::tile(p, r, *agent, theme),
            Piece::Tick(at, on, off) => look::check(p, r, *on, face(at, *off), theme),
            Piece::Sign(sign) => {
                let (icon, ink) = match sign {
                    Mark_::Waits => (Icon::Clock, c.secondary),
                    Mark_::Turns => (Icon::Spinner(self.step.get()), theme.accent()),
                    Mark_::Done => (Icon::Complete, theme.status_label("done")),
                    Mark_::Failed => (Icon::Warn, theme.status_label("error")),
                };
                p.sized(r, icon, 14., ink);
            }
            Piece::Button(at, words, kind, off) => look::button(p, r, words, None, if *off { Kind::Plain } else { *kind }, face(at, *off), theme),
            Piece::Rule => look::row_rule(p, r.x, r.y, r.width, theme),
            Piece::Arrow(open) => {
                if self.focus == Some(At::Details) {
                    look::ring(p, r, 4., theme);
                }
                p.sized(r, if *open { Icon::Down } else { Icon::Right }, 11., if self.hover == Some(At::Details) { c.label } else { c.secondary });
            }
        };
        for (piece, r) in &laid.head {
            one(&mut p, piece, *r);
        }
        p.marks.push(Mark::Clip(Some(laid.view)));
        look::group(&mut p, laid.group, theme);
        if let Some(block) = laid.block {
            p.fill(block, scale::CONTROL, tint(c.label, 0x0c));
        }
        for (piece, r) in &laid.rows {
            one(&mut p, piece, *r);
        }
        p.marks.push(Mark::Clip(None));
        // Where there is more than is in sight, how far it is.
        let most = laid.full - laid.view.height;
        if most > 0 && laid.view.height > 0 {
            let high = (laid.view.height * laid.view.height / laid.full).max(p.px(20.)).min(laid.view.height);
            let top = (self.top * scale_ / f64::from(most)).clamp(0., 1.);
            let at = laid.view.y + (f64::from(laid.view.height - high) * top) as i32;
            p.fill(Rect { x: laid.view.x + laid.view.width - p.px(7.), y: at, width: p.px(3.), height: high }, 1.5, tint(c.secondary, 0x6e));
        }
        for (piece, r) in &laid.foot {
            one(&mut p, piece, *r);
        }
    }

    /// Where it is and what it shows, as the window's tests read it.
    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write as _;
        let laid = self.lay_out(size, scale);
        let word = |at: &At| match at {
            At::Tick(n) => format!("-tick {}", self.lines[*n].of.name),
            At::Later => " later".into(),
            At::Details => " details".into(),
            At::Again(n) => format!("-again {}", self.lines[*n].of.name),
            At::Close => " close".into(),
            At::Go => " go".into(),
        };
        let mut out = format!("setup card {} {}\n", laid.card, self.title());
        for (at, line) in self.lines.iter().enumerate() {
            let of = laid.lines[at];
            let hidden = if of.y + of.height <= laid.view.y || of.y >= laid.view.y + laid.view.height { " hidden" } else { "" };
            let tick = laid.rows.iter().find_map(|(piece, _)| if let Piece::Tick(At::Tick(n), on, _) = piece { (*n == at).then_some(*on) } else { None });
            let mark = match (line.sign(), tick) {
                (Some(Mark_::Waits), _) => "waits",
                (Some(Mark_::Turns), _) => "turns",
                (Some(Mark_::Done), _) => "done",
                (Some(Mark_::Failed), _) => "failed",
                (None, Some(on)) => if on { "on" } else { "off" },
                (None, None) => "none",
            };
            let _ = writeln!(out, "setup-row {} {of} {mark}{hidden} | {} | {}", line.of.name, visible(&line.of.title), line.says().0);
        }
        for (one, r) in self.alone().iter().flatten().zip(laid.rows.iter().filter_map(|(piece, r)| matches!(piece, Piece::Tile(_)).then_some(r))) {
            let _ = writeln!(out, "setup-agent {} {r} {} | {} | {}", one.name, if one.misses { "lacks" } else { "set" }, one.title(), one.accounts());
        }
        for (piece, r) in laid.rows.iter().chain(&laid.foot) {
            let (at, says, on) = match piece {
                Piece::Tick(at, on, _) => (at, "", if *on { " on" } else { " off" }),
                Piece::Button(at, words, _, off) => (at, words.as_str(), if *off { " dim" } else { "" }),
                Piece::Arrow(open) => (&At::Details, "Details", if *open { " open" } else { "" }),
                _ => continue,
            };
            let focused = if self.focus.as_ref() == Some(at) { " focused" } else { "" };
            let _ = writeln!(out, "setup{} {r}{on}{focused} | {says}", word(at));
        }
        out
    }

    /// Every line it shows, from its title to its answers.
    pub fn read(&self, size: (usize, usize), scale: f64) -> String {
        let laid = self.lay_out(size, scale);
        let said = laid.head.iter().chain(&laid.rows).chain(&laid.foot).filter_map(|(piece, _)| match piece {
            Piece::Words(words, ..) | Piece::Button(_, words, ..) => Some(words.as_str()),
            _ => None,
        });
        said.collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests;
