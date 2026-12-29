//! What Claude Code's own program shows in a Terminal, read off its screen
//! as Claude Code 2.1.357 draws it: the line a message is typed on, between
//! two rules, what stands beside it, and the numbered answers of what it asks.
use super::alone::Stands;
use vt::{Attrs, Cell, Color, ColorKind, Screen};

pub mod models;

/// What the line a message is typed on begins with. Older versions draw `>`
/// where `❯` stands, and `!` stands there once the line is to go to the
/// shell.
const SIGNS: [char; 3] = ['❯', '>', '!'];

/// The line a message is typed on.
#[derive(Debug, Default, PartialEq)]
pub struct Prompt {
    /// What is typed there; empty when it shows only words of Claude Code's
    /// own. A line for the shell has its `!`, also with nothing behind it:
    /// whatever came in there would be run.
    pub draft: String,
    /// Whether that was typed. Where it may as well be Claude Code's own, no
    /// key goes in: not one that would send it, nor one that puts it aside.
    pub sure: bool,
    /// Words typed earlier are put aside already (Ctrl+S).
    pub stashed: bool,
    /// An answer runs: the sign before the line has a color then, or is dim.
    pub works: bool,
}

impl Prompt {
    /// Whether what is typed there has to stay where it is as a command goes
    /// in: Claude Code keeps one line that was put aside, whose place it
    /// would take, and brings a command or a line for the shell back only
    /// once it is asked to. So has what may not have been typed.
    pub fn stays(&self) -> bool {
        let first = self.draft.split_whitespace().next().unwrap_or_default();
        let command = first.starts_with('!') || first.strip_prefix('/').is_some_and(|name| !name.contains('/'));
        command || !first.is_empty() && (self.stashed || !self.sure)
    }
}

/// What Claude Code asks, with its numbered answers.
#[derive(Debug, PartialEq, Clone)]
pub struct Menu {
    pub question: String,
    /// Each answer's number and words; `None` where they may go on past
    /// what the screen shows.
    pub answers: Vec<(u32, Option<String>)>,
    /// What the dialog shows above its question, from its upper rule, with
    /// its line breaks: `None` unless the screen shows all of it, and it all
    /// of what it asks about.
    pub body: Option<String>,
    /// The command of a dialog that asks for one alone, and what else the
    /// dialog says about it.
    pub command: Option<(String, String)>,
    /// The change of one that asks to edit or write a file.
    pub change: Option<Change>,
    /// What it asks about, row by row as the screen shows it, and whether from
    /// its first row on: one that is higher than the screen is cut at its top.
    pub shows: Vec<String>,
    pub first: bool,
    /// What it says beside that: why it asks, in sentences.
    pub beside: Vec<String>,
    /// Whether all of its answers are on the screen, and its keys below them.
    pub all: bool,
    /// The size of the screen it stands on.
    size: (u16, u16),
}

/// A change to a file, as the dialog that asks for it shows it.
#[derive(Debug, PartialEq, Clone)]
pub struct Change {
    pub path: String,
    /// As a unified diff.
    pub diff: String,
    /// What else the dialog says about it.
    pub about: String,
    /// All of the file is written, and not a part of it changed.
    pub whole: bool,
}

/// How many columns `words` take.
fn wide(words: &str) -> usize {
    vt::graphemes(words).map(vt::cluster_width).sum()
}

impl Menu {
    /// The same ask, to the letter; on a screen of another size, however its
    /// width wraps it.
    pub fn same(&self, other: &Menu) -> bool {
        if self.size == other.size {
            return (&self.question, &self.answers, &self.body) == (&other.question, &other.answers, &other.body);
        }
        // A word longer than a row is broken, too.
        let plain = |words: &str| words.split_whitespace().collect::<String>();
        let told = |menu: &Menu| (plain(&menu.question), menu.answers.iter().map(|(n, words)| (*n, words.as_deref().map(plain))).collect::<Vec<_>>(), menu.body.as_deref().map(plain));
        told(self) == told(other)
    }

    /// Whether the screen shows another part of a dialog than `other` has, and
    /// be it one that looks the same but for that.
    pub fn moved(&self, other: &Menu) -> bool {
        self.size == other.size && self.shows != other.shows
    }

    /// Whether what the screen shows of the dialog is `words`: all of them, or
    /// their end where it is cut at its top. How they were broken over rows, or
    /// that a blank stood there, is not told by it.
    pub fn is_of(&self, words: &str) -> bool {
        let barred = self.shows.iter().all(|row| row.trim_start().starts_with('│'));
        let shown: String = self.shows.iter().map(|row| if barred { row.replacen('│', "", 1) } else { row.clone() }).collect();
        let (shown, words) = (bare(&shown), bare(words));
        !shown.is_empty() && if self.first { shown == words } else { words.ends_with(&shown) }
    }

    /// Whether the dialog asks for `command`, sign by sign: its rows end
    /// where the command's lines do, or where the next word had no room. The
    /// spaces at a row's end are not seen.
    pub fn asks_for(&self, command: &str) -> bool {
        let Some((drawn, _)) = &self.command else { return false };
        // Beside its bar, and one column that stays free.
        let room = (self.size.0 as usize).saturating_sub(4);
        let mut left = command.trim_end();
        let mut rows = drawn.split('\n').peekable();
        while let Some(row) = rows.next() {
            let Some(rest) = left.strip_prefix(row) else { return false };
            let Some(next) = rows.peek() else { return rest.is_empty() };
            let words = rest.trim_start_matches(' ');
            if let Some(line) = words.strip_prefix('\n') {
                left = line;
                continue;
            }
            let spaces = rest.len() - words.len();
            let word = words.split([' ', '\n']).next().unwrap_or_default();
            if wide(row) + spaces + wide(word) <= room {
                return false;
            }
            // Of the spaces between two words, some may end the row above.
            left = &rest[spaces.saturating_sub(next.len() - next.trim_start_matches(' ').len())..];
        }
        false
    }
}

/// `words` without their blanks.
pub(super) fn bare(words: &str) -> String {
    words.chars().filter(|c| !c.is_whitespace()).collect()
}

/// A row that tells the dialog shows only part of what it holds.
fn folded(text: &str) -> bool {
    text.contains("more lines") || text.contains("ctrl+o to expand") || (text.contains("… +") && text.contains(" lines")) || (text.trim_start().starts_with('↑') && text.contains("more line"))
}

/// The words by which a dialog says that it leaves out some of what it asks
/// about: beside that, and in its place.
const BESIDE: [&str; 8] = ["cannot be shown", "too large to", "show all of", "more than one place", "edit text only", "only the new contents", "not previewed", "approving will"];
const SAID: [&str; 3] = ["deny unless expected", "approval withheld", "One-time Yes only"];

/// Whether `rows` have one of these words, wherever the screen broke them.
fn have(rows: &[String], said: &[&str]) -> bool {
    let plain = |words: &str| words.chars().filter(|c| !c.is_whitespace() && *c != '│').collect::<String>();
    let words = plain(&rows.concat());
    said.iter().any(|said| words.contains(&plain(said)))
}

/// Whether a dialog that stands on the screen whole says itself that it
/// leaves out some of what it asks about, as of a change too long to show,
/// or made in more places than the one it shows. Its `rows` are all but its
/// answers, down to its keys.
fn partial(rows: &[String], cols: usize) -> bool {
    let shown = between(rows, cols);
    let (above, below) = shown.map_or((rows, &rows[..0]), |(open, close)| (&rows[..open], &rows[close + 1..]));
    // A change to a file is shown in rows with their numbers.
    let file = rows.iter().find(|t| !t.trim().is_empty()).is_some_and(|t| ["Edit file", "Create file", "Overwrite file", "Edit notebook"].iter().any(|name| t.trim().starts_with(name)));
    let numbered = shown.is_some_and(|(open, close)| rows[open + 1..close].iter().any(|t| t.trim_start().starts_with(|c: char| c.is_ascii_digit())));
    have(rows, &SAID) || have(above, &BESIDE) || have(below, &BESIDE) || (file && !numbered)
}

/// The dashed rows what a dialog asks about stands between.
fn between(rows: &[String], cols: usize) -> Option<(usize, usize)> {
    let dashed = |t: &String| t.chars().count() + 1 >= cols && t.chars().all(|c| c == '╌');
    let (open, close) = (rows.iter().position(dashed)?, rows.iter().rposition(dashed)?);
    (open < close).then_some((open, close))
}

/// A row's text, and its text with spaces for what is drawn dim.
pub(super) fn row(screen: &Screen, at: usize, from: usize) -> (String, String) {
    let (mut all, mut bright) = (String::new(), String::new());
    // The second half of a wide character shows nothing.
    for cell in screen.line(at).iter().skip(from).filter(|cell| cell.width() > 0) {
        let text = screen.text(cell);
        all.push_str(text);
        if cell.style.attrs.contains(Attrs::DIM) {
            bright.extend(text.chars().map(|_| ' '));
        } else {
            bright.push_str(text);
        }
    }
    (all.trim_end().to_owned(), bright.trim_end().to_owned())
}

/// Whether the screen broke a line between two of its rows: what comes next
/// had no room left, beside the column it keeps free.
pub(super) fn broke(above: &str, below: &str, cols: usize) -> bool {
    let next = below.split_whitespace().next().unwrap_or_default();
    above.chars().count() + 1 + next.chars().count() >= cols
}

/// The rows of a line the screen broke, as the line was: with a space
/// between two, but none inside a path longer than a row, which it broke,
/// too.
pub(super) fn joined<'a>(rows: impl IntoIterator<Item = &'a str>, cols: usize) -> String {
    let (mut line, mut full) = (String::new(), false);
    for row in rows {
        let words = row.trim();
        let last = line.rsplit(' ').next().unwrap_or_default();
        let room = cols.saturating_sub(1 + row.chars().take_while(|c| *c == ' ').count());
        let long = last.chars().chain(words.chars().take_while(|c| *c != ' ')).count() > room;
        if !line.is_empty() && !(full && long && last.contains('/')) {
            line.push(' ');
        }
        line.push_str(words);
        full = row.trim_end().chars().count() + 1 >= cols;
    }
    line
}

pub(super) fn rule(screen: &Screen, at: usize) -> bool {
    let (text, _) = row(screen, at, 0);
    text.chars().count() + 1 >= screen.size().0 as usize && text.chars().all(|c| c == '─')
}

/// A rule with the session's name near its right end, as Claude Code draws
/// the one over its prompt and the one under a dialog once the session has a
/// name: a long one leaves none of the rule before it.
pub(super) fn named(screen: &Screen, at: usize) -> bool {
    let shows = |cell: usize| screen.line(at).get(cell).map(|c| screen.text(c).trim());
    let cols = screen.size().0 as usize;
    cols > 4 && shows(cols - 1) == Some("─") && shows(cols - 2).is_some_and(str::is_empty) && row(screen, at, 0).0.starts_with(['─', ' '])
}

/// The rule over a line that has more rows than its Terminal has room for, as
/// one on a phone has not for a message of five lines: `─── ↑ 11 more ───`,
/// and no `❯` below it, only the line's end.
fn cut(screen: &Screen, at: usize) -> bool {
    let (text, _) = row(screen, at, 0);
    let mut said = text.trim_start_matches('─').split_whitespace();
    text.starts_with('─') && said.next() == Some("↑") && said.next().is_some_and(|n| n.parse::<u32>().is_ok()) && said.next() == Some("more")
}

/// Whether the line a message is typed on shows its end alone.
pub fn is_cut(screen: &Screen) -> bool {
    rules(screen).is_some_and(|(above, _)| cut(screen, above))
}

/// The rules above and below the line a message is typed on.
fn rules(screen: &Screen) -> Option<(usize, usize)> {
    let rows = screen.size().1 as usize;
    let below = (0..rows).rev().find(|&at| rule(screen, at))?;
    let above = (below.saturating_sub(24)..below).rev().find(|&at| rule(screen, at) || named(screen, at) || cut(screen, at))?;
    (above + 1 < below && (cut(screen, above) || row(screen, above + 1, 0).0.starts_with(SIGNS))).then_some((above, below))
}

/// The first row of the prompt: the rule over it.
pub fn field_begins(screen: &Screen) -> Option<usize> {
    Some(rules(screen)?.0)
}

/// How a letter is drawn: its color, and whether it is dim.
type Ink = (Color, bool);

/// How the words a person types are drawn, whatever the theme.
const PLAIN: Ink = (Color::DEFAULT, false);

/// How what Claude Code says under the line begins, and how it ends what it
/// says over it: all of it in one ink, that of the theme.
const UNDER: [&str; 4] = ["esc to", "? for", "← for", "(shift+tab"];
const OVER: &str = "· /effort";

fn ink(cell: &Cell) -> Ink {
    (cell.style.fg, cell.style.attrs.contains(Attrs::DIM))
}

/// The ink in which `words` stand in a row.
fn said(screen: &Screen, at: usize, words: &str) -> Option<Ink> {
    let (mut text, mut inks) = (String::new(), Vec::new());
    for cell in screen.line(at).iter().filter(|cell| cell.width() > 0) {
        inks.push((text.len(), ink(cell)));
        text.push_str(screen.text(cell));
    }
    let from = text.find(words)?;
    inks.into_iter().find(|(at, _)| *at == from).map(|(_, ink)| ink)
}

/// The ink of what Claude Code says beside the line, where it says anything.
/// The row over it may be the conversation's own.
fn says(screen: &Screen, above: usize, below: usize) -> Option<Ink> {
    let under = (below + 1..screen.size().1 as usize).flat_map(|at| UNDER.iter().filter_map(move |words| said(screen, at, words)));
    let over = above.checked_sub(1).and_then(|at| said(screen, at, OVER));
    under.chain(over).find(|ink| *ink != PLAIN)
}

/// Whether the sign before the line is drawn as while nothing runs, whatever
/// the theme and whatever color the session has: older ones had it white.
fn rests(sign: &Cell) -> bool {
    !ink(sign).1 && matches!(sign.style.fg.kind(), ColorKind::Default | ColorKind::Indexed(7))
}

/// The line a message is typed on, if the screen shows it: `❯` between two
/// rules, at the bottom. A picker, a pager or a question has none.
///
/// Where nothing is typed, Claude Code may write there itself: a suggestion,
/// or that messages wait. No color tells that from a person's words, since
/// each theme has its own and a person makes themes. What stands before the
/// cursor was typed, however it is drawn. Behind it, what is dim or in the
/// ink of what else Claude Code says there is its own, and what is plain was
/// typed; of anything else nobody can be sure. Nor can anybody of a line whose
/// beginning is not in view: it may be one for the shell.
pub fn prompt(screen: &Screen) -> Option<Prompt> {
    let (above, below) = rules(screen)?;
    let (says, cursor) = (says(screen, above, below), screen.cursor());
    let own = |cell: &Cell| ink(cell).1 || says == Some(ink(cell));
    let shows = |cell: &Cell| !screen.text(cell).trim().is_empty();
    let cut = cut(screen, above);
    let sign = screen.line(above + 1).first()?;
    let shell = !cut && screen.text(sign) == "!";
    let mut draft: Vec<String> = shell.then(|| "!".to_owned()).into_iter().collect();
    let (mut any, mut theirs) = (false, false);
    for at in above + 1..below {
        let cells: Vec<(usize, &Cell)> = screen.line(at).iter().enumerate().skip(2).filter(|(_, cell)| cell.width() > 0).collect();
        let mut words = String::new();
        for (k, &(column, cell)) in cells.iter().enumerate() {
            let typed = (above + 1..below).contains(&cursor.row) && (at, column) < (cursor.row, cursor.col);
            // Claude Code draws a cursor of its own: the letter under it is
            // of the words that come after.
            let next = || cells[k + 1..].iter().map(|(_, cell)| *cell).find(|cell| shows(cell));
            let judged = Some(cell).filter(|cell| !cell.style.attrs.contains(Attrs::INVERSE)).or_else(next).unwrap_or(cell);
            if !typed && own(judged) {
                words.push(' ');
                continue;
            }
            words.push_str(screen.text(cell));
            any |= shows(cell);
            theirs |= shows(cell) && (typed || ink(judged) == PLAIN);
        }
        draft.extend(Some(words.trim().to_owned()).filter(|words| !words.is_empty()));
    }
    let stashed = above > 0 && row(screen, above - 1, 0).0.contains("draft stashed");
    // The sign of a line for the shell has a color of its own at rest.
    let works = if shell { own(sign) } else { !cut && !rests(sign) };
    let works = works || under(screen, below).contains("esc to interrupt");
    Some(Prompt { draft: draft.join("\n"), sure: !cut && (theirs || !any), stashed, works })
}

/// How many rows of a message tell that it is that one, where its beginning is
/// not in view.
const TELL: usize = 3;

/// Whether `words` stand on the line a message is typed on, and nothing behind
/// them: all of them, or the end of a message that has more rows than there is
/// room for. They are told by their letters and figures, as a screen breaks
/// words over its rows and draws other signs its own way: a message with none
/// is not.
pub fn holds(screen: &Screen, words: &str) -> bool {
    let plain = |words: &str| words.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let words = plain(words);
    let whole = rules(screen);
    let below = || (0..screen.size().1 as usize).rev().find(|&at| rule(screen, at));
    let Some(below) = whole.map(|(_, below)| below).or_else(below) else { return false };
    let (mut left, mut rows) = (words.as_str(), 0);
    for at in (0..below).rev().take_while(|&at| !rule(screen, at) && !named(screen, at) && !cut(screen, at)) {
        let shown = plain(&row(screen, at, 2).0);
        let Some(rest) = left.strip_suffix(shown.as_str()) else { return false };
        (left, rows) = (rest, rows + usize::from(!shown.is_empty()));
    }
    // Without the line's own first row it may be a dialog that stands there,
    // under what was sent.
    rows >= TELL && (whole.is_some() || menu(screen).is_none()) || whole.is_some() && rows > 0 && left.is_empty()
}

/// What Claude Code says came of the last command: the row under it, near
/// the line.
pub fn came_of(screen: &Screen) -> Option<String> {
    let (above, _) = rules(screen)?;
    (above.saturating_sub(12)..above).rev().find_map(|at| row(screen, at, 0).0.trim_start().strip_prefix('⎿').map(|said| said.trim().to_owned()))
}

/// The same of `command` alone, where that was the last one with a word under
/// it: Claude Code repeats what was typed first.
pub fn said_to(screen: &Screen, command: &str) -> Option<String> {
    let (above, _) = rules(screen)?;
    let rows: Vec<String> = (above.saturating_sub(12)..above).map(|at| row(screen, at, 0).0).collect();
    let typed = rows.iter().rposition(|row| row.trim_start().strip_prefix(['❯', '>']).is_some_and(|line| line.trim_start().strip_prefix(command).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))))?;
    rows[typed + 1..].iter().find_map(|row| row.trim_start().strip_prefix('⎿').map(|said| said.trim().to_owned()))
}

/// The row over the prompt, where Claude Code says at the right what came of
/// a command while an answer runs.
pub fn over(screen: &Screen) -> Option<String> {
    let (above, _) = rules(screen)?;
    Some(row(screen, above.checked_sub(1)?, 0).0.trim().to_owned())
}

/// What stands under the line, broken over rows in a narrow Terminal.
fn under(screen: &Screen, below: usize) -> String {
    let rows: Vec<String> = (below + 1..screen.size().1 as usize).map(|at| row(screen, at, 0).0).collect();
    joined(rows.iter().map(String::as_str), screen.size().0 as usize)
}

/// The key by which Claude Code goes from its list of sessions, which
/// `screen` shows, back to the one its Terminal showed: Esc to its `own`,
/// Return to another, while the foot of the list says so (2.1.358). None
/// while something is typed in the field of the list, which Esc takes away
/// and Return begins a session with.
pub fn way_back(screen: &Screen, own: bool) -> Option<&'static [u8]> {
    if prompt(screen).is_some_and(|field| !field.draft.is_empty()) {
        return None;
    }
    if own {
        return Some(b"\x1b");
    }
    under(screen, rules(screen)?.1).contains("enter to return").then_some(b"\r")
}

/// The key by which Claude Code goes from a conversation, which `screen` shows,
/// to its list of sessions: Left, while nothing is typed on its line. Else none:
/// there it moves the cursor, or chooses among answers.
pub fn to_the_list(screen: &Screen) -> Option<&'static [u8]> {
    prompt(screen).is_some_and(|line| line.draft.is_empty()).then_some(b"\x1b[D")
}

/// What a command of Moonship's finds there. A paste is a paste only where
/// the program asked for its marks.
pub fn stands(screen: &Screen) -> Stands {
    match prompt(screen).filter(|_| screen.modes().bracketed_paste) {
        None => Stands::Other,
        Some(prompt) if prompt.works => Stands::Works,
        Some(prompt) if !prompt.draft.is_empty() => Stands::Words,
        Some(_) => Stands::Empty,
    }
}

/// What Claude Code may do unasked, as it names its modes under the line,
/// and what it calls each of them (`--permission-mode`).
const ACCESS: [(&str, &str); 6] = [
    ("manual mode", "default"),
    ("accept edits", "acceptEdits"),
    ("plan mode", "plan"),
    ("bypass permissions", "bypassPermissions"),
    ("auto mode", "auto"),
    ("don't ask", "dontAsk"),
];

/// The mode it is in, as it stands under the line a message is typed on;
/// none where that is not shown.
pub fn access(screen: &Screen) -> Option<&'static str> {
    let said = under(screen, rules(screen)?.1).replace('’', "'");
    let first = ACCESS.iter().filter_map(|(words, mode)| Some((said.find(&format!("{words} on"))?, *mode))).min();
    // Versions before 2.1.353 said nothing of the mode they begin in.
    first.map(|(_, mode)| mode).or_else(|| said.trim_start().starts_with("? for shortcuts").then_some("default"))
}

/// Why Claude Code asks its servers again, as it says itself, which try that
/// is of how many, and in how many seconds: `✻ API error · retrying in 1s ·
/// attempt 2/3`, over the line a message is typed on (2.1.358).
pub fn retries(screen: &Screen) -> Option<(&'static str, u32, u32, f64)> {
    const LINES: usize = 12;
    let (above, _) = rules(screen)?;
    let rows: Vec<String> = (above.saturating_sub(LINES)..above).map(|at| row(screen, at, 0).0).collect();
    // The last that begins with its sign: what stands higher is of before.
    let begins = rows.iter().rposition(|row| row.chars().next().is_some_and(|sign| !sign.is_alphanumeric() && !sign.is_whitespace() && sign != '⎿') && row.chars().nth(1) == Some(' '))?;
    let said = joined(rows[begins..].iter().take(4).map(String::as_str), screen.size().0 as usize);
    let (why, rest) = said.split_once("retrying in ")?;
    let (wait, tries) = rest.split_once("attempt ")?;
    let number = |words: &str| words.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().ok();
    let (tried, of) = tries.split_once('/')?;
    let seconds: u32 = wait.split([' ', '·']).filter_map(|part| Some(number(part)? * if part.ends_with('m') { 60 } else { 1 })).sum();
    let why = why.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| why.contains(word));
    let why = if has(&["rate limit", "429"]) {
        "rate_limit"
    } else if has(&["overloaded", "529"]) {
        "overloaded"
    } else if has(&["connect", "network", "offline", "timed out"]) {
        "no_connection"
    } else {
        ""
    };
    Some((why, number(tried)?, number(of)?, f64::from(seconds)))
}

/// Whether Claude Code says under its line that it goes on by itself once its
/// plan starts anew, and that Esc keeps it from that (2.1.358).
pub fn goes_on_by_itself(screen: &Screen) -> bool {
    let said = rules(screen).map(|(_, below)| under(screen, below)).unwrap_or_default();
    said.find("Continuing ").is_some_and(|at| said[at..].contains("esc to cancel"))
}

/// How hard it thinks now, as it stands over the line, `◐ medium · /effort`;
/// none where a notice stands in its place.
pub fn effort(screen: &Screen) -> Option<String> {
    let above = rules(screen)?.0.checked_sub(1)?;
    let (said, _) = row(screen, above, 0);
    let level = said.split(" · /effort").next().filter(|before| before.len() < said.len())?;
    models::level(level.rsplit([' ', '·']).next()?)
}

/// An answer's row: its number and the column its words begin at.
fn answer(text: &str) -> Option<(u32, usize)> {
    let rest = text.trim_start();
    let rest = rest.strip_prefix(['❯', '>']).map_or(rest, str::trim_start);
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let after = rest[digits.len()..].strip_prefix(". ")?;
    let number = digits.parse().ok()?;
    Some((number, text.chars().count() - after.trim_start().chars().count()))
}

/// What Claude Code asks, if the screen shows numbered answers: the lowest
/// block of them, its question the words above it.
pub fn menu(screen: &Screen) -> Option<Menu> {
    let rows = screen.size().1 as usize;
    let last = (0..rows).rev().find(|&at| answer(&row(screen, at, 0).0).is_some())?;
    let mut first = last;
    while first > 0 {
        let (text, _) = row(screen, first - 1, 0);
        if answer(&text).is_some() || (!text.trim().is_empty() && text.starts_with("    ")) {
            first -= 1;
        } else {
            break;
        }
    }
    // Its question, all the rows it takes.
    let cols = screen.size().0 as usize;
    let asked = (0..first).rev().find(|&at| !row(screen, at, 0).0.trim().is_empty())?;
    let mut asks = asked;
    while asks > 0 {
        let (above, _) = row(screen, asks - 1, 0);
        if above.trim().is_empty() || above.trim_start().starts_with(['╌', '─']) || !broke(&above, &row(screen, asks, 0).0, cols) {
            break;
        }
        asks -= 1;
    }
    let question = joined((asks..=asked).map(|at| row(screen, at, 0).0).collect::<Vec<_>>().iter().map(String::as_str), cols);
    let mut answers: Vec<(u32, Option<String>)> = Vec::new();
    let mut at = first;
    while at < rows {
        let (text, bright) = row(screen, at, 0);
        let Some((number, column)) = answer(&text) else { break };
        let mut words = vec![text.chars().take(column).map(|_| ' ').chain(text.chars().skip(column)).collect::<String>()];
        at += 1;
        // Its words go on in the rows below that begin further in, until
        // one drawn dim tells about it, where they did not end dim already.
        let ends_dim = |text: &str, bright: &str| bright.chars().count() < text.chars().count();
        let (mut about, mut dim) = (false, ends_dim(&text, &bright));
        while at < rows {
            let (more, bright) = row(screen, at, 0);
            let indent = more.chars().take_while(|c| *c == ' ').count();
            if answer(&more).is_some() || more.trim().is_empty() || indent < column {
                break;
            }
            about |= bright.trim().is_empty() && !dim;
            if !about {
                dim = ends_dim(&more, &bright);
                words.push(more);
            }
            at += 1;
        }
        // The last row of the screen may cut them.
        let whole = at < rows;
        answers.push((number, whole.then(|| joined(words.iter().map(String::as_str), cols))));
    }
    if answers.is_empty() {
        return None;
    }
    // The dialog from its upper rule down to its keys: whole unless it is
    // folded, goes on above the screen or leaves something out.
    let text = |k: usize| row(screen, k, 0).0;
    let ends = (at..rows).find(|&k| text(k).contains("esc to cancel"));
    let keys = ends.map_or(rows, |k| k + 1);
    let under: Vec<String> = (at..keys).map(text).collect();
    let above = (0..asks).rev().find(|&at| rule(screen, at)).map(|top| (top + 1..asks).map(text).collect::<Vec<_>>());
    // Higher than the screen, it counts what is out of sight over it, and has
    // an arrow at an answer behind which there are more.
    let (over, more) = (under.iter().any(|t| t.trim_start().starts_with('↑') && folded(t)), under.iter().any(|t| t.trim_start().starts_with('↓')));
    let seen = if over { (0..asks).map(text).collect() } else { above.clone().unwrap_or_default() };
    let (shows, first, beside) = told(&seen, over, cols);
    let whole = above.filter(|above| {
        let all: Vec<String> = above.iter().chain(&under).cloned().collect();
        !all.iter().any(|t| folded(t)) && !partial(&all, cols)
    });
    let command = whole.as_deref().and_then(|rows| command(rows, cols));
    let change = whole.as_deref().and_then(|rows| change(rows, cols));
    let body = whole.map(|rows| {
        let dashes = between(&rows, cols);
        let lines = rows.iter().enumerate().filter(|(k, _)| dashes.is_none_or(|(open, close)| *k != open && *k != close)).map(|(_, t)| {
            let t = t.strip_prefix(' ').unwrap_or(t);
            // A command is drawn in a box: its words after the bar.
            t.strip_prefix('│').map_or(t, |t| t.strip_prefix(' ').unwrap_or(t))
        });
        lines.collect::<Vec<_>>().join("\n").trim_matches('\n').to_owned()
    });
    let all = ends.is_some() && !more && answers.iter().all(|(_, words)| words.is_some());
    Some(Menu { question, answers, body, command, change, shows, first, beside, all, size: screen.size() })
}

/// Of the `rows` of a dialog over its question: those of what it asks about,
/// whether they are all there, and what it says beside them. Where it is cut at
/// its top (`over`), the first of its two dashed rows is out of sight, and what
/// is long stands behind a bar.
fn told(rows: &[String], over: bool, cols: usize) -> (Vec<String>, bool, Vec<String>) {
    // How it is changed that this is asked is said for its keys, and that some
    // of it is left out for the screen alone.
    let beside = |rows: &[String]| -> Vec<String> {
        let hints = [" to update rules", " to update hooks"];
        let said = sentences(&rows.iter().map(|t| if hints.iter().any(|hint| t.trim_end().ends_with(hint)) { String::new() } else { t.clone() }).collect::<Vec<_>>(), cols);
        said.into_iter().filter(|one| ![&BESIDE[..], &SAID[..]].iter().any(|words| have(std::slice::from_ref(one), words))).collect()
    };
    if let Some((open, close)) = between(rows, cols) {
        return (rows[open + 1..close].to_vec(), true, beside(&rows[close + 1..]));
    }
    let dashed = |t: &String| t.chars().count() + 1 >= cols && t.chars().all(|c| c == '╌');
    if let Some(close) = rows.iter().rposition(dashed).filter(|_| over) {
        let bars = rows[..close].iter().rev().take_while(|t| t.trim_start().starts_with('│')).count();
        return (rows[close - bars..close].to_vec(), false, beside(&rows[close + 1..]));
    }
    // One without them says of a tool of a server what that does.
    let about = rows.iter().position(|t| t.trim_start().starts_with("About the ") && t.trim_end().ends_with(':'));
    (Vec::new(), !over, about.map(|at| beside(&rows[at + 1..])).unwrap_or_default())
}

/// The command in a dialog of exactly this form: its name, what Claude says
/// it is for, and the command between two dashed rows. What stands beside
/// the command goes with it, as a warning does. `None` for any other, which
/// is shown as it is.
fn command(rows: &[String], cols: usize) -> Option<(String, String)> {
    let named = rows.iter().position(|t| !t.trim().is_empty())?;
    if rows[named].trim() != "Bash command" {
        return None;
    }
    let (open, close) = between(rows, cols)?;
    let inside: Vec<&str> = rows.get(open + 1..close)?.iter().map(|t| t.strip_prefix(' ').unwrap_or(t)).collect();
    // Some are drawn behind a bar, all their rows; others are not.
    let barred: Option<Vec<&str>> = inside.iter().map(|t| t.strip_prefix('│').map(|t| t.strip_prefix(' ').unwrap_or(t))).collect();
    let lines = barred.unwrap_or(inside);
    if lines.iter().all(|t| t.trim().is_empty()) || lines.iter().any(|t| t.starts_with('│')) {
        return None;
    }
    Some((lines.join("\n"), [sentences(&rows[named + 1..open], cols), sentences(&rows[close + 1..], cols)].concat().join("\n")))
}

/// What a dialog says in sentences: where the screen broke one, it goes on.
/// A long one has a bar before each row.
fn sentences(rows: &[String], cols: usize) -> Vec<String> {
    let rows: Vec<String> = rows.iter().map(|t| if t.trim_start().starts_with('│') { t.replacen('│', " ", 1) } else { t.clone() }).collect();
    rows.split(|t| t.trim().is_empty()).filter(|said| !said.is_empty()).map(|said| joined(said.iter().map(String::as_str), cols)).collect()
}

/// A place in a file that changes: the numbers its first line has before and
/// after the change, and its lines by their signs.
struct Place {
    old: u64,
    now: u64,
    lines: Vec<(char, String)>,
}

/// The change in a dialog of exactly this form: its name, the file, and the
/// file's lines between two dashed rows, each with its number and, but for a
/// new file, its sign. A line wider than the screen goes on in the next row,
/// with no number there. `None` where a row is not what follows from the ones
/// before it, or may hide a space at its end that nobody can tell: such a
/// dialog is shown as it is.
fn change(rows: &[String], cols: usize) -> Option<Change> {
    let (open, close) = between(rows, cols)?;
    let above: Vec<&str> = rows[..open].iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
    let &[title, path] = above.as_slice() else { return None };
    let new = title == "Create file";
    let whole = new || title == "Overwrite file";
    if !whole && title != "Edit file" {
        return None;
    }
    let mut places: Vec<Place> = Vec::new();
    let (mut old, mut now) = (1u64, 1u64);
    // Where the numbers of a place end, and the row above.
    let (mut end, mut last) = (None, "");
    // Whether a row hides spaces at its end, and whether one is full.
    let (mut hides, mut full) = (false, false);
    for row in &rows[open + 1..close] {
        if end.is_some() && !new && matches!(row.as_str(), "..." | " ...") {
            end = None;
            continue;
        }
        let first = end.is_none();
        let at = end.unwrap_or_else(|| row.len() - row.trim_start_matches(' ').trim_start_matches(|c: char| c.is_ascii_digit()).len());
        end = Some(at);
        let number = row.get(..at)?.trim_start_matches(' ');
        // An empty line's row ends with its number.
        let rest = row.get(at..).filter(|rest| !rest.is_empty()).unwrap_or(" ").strip_prefix(' ')?;
        let sign = if new { '+' } else { rest.chars().next().unwrap_or(' ') };
        let text = if new { rest } else { rest.strip_prefix(sign).unwrap_or_default() };
        if !matches!(sign, ' ' | '+' | '-') || number.len() > 9 || !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if number.is_empty() {
            let (before, line) = places.last_mut().filter(|_| !first)?.lines.last_mut()?;
            // What is written whole leaves the last column free.
            let free = (cols - usize::from(whole)).checked_sub(wide(last))?;
            let narrow = last.is_ascii() && vt::graphemes(text).next().is_some_and(|one| vt::cluster_width(one) == 1);
            if *before != sign || text.is_empty() || (free > 0 && !narrow) {
                return None;
            }
            (hides, full) = (hides || free > 0, full || free == 0);
            line.push_str(&" ".repeat(free));
            line.push_str(text);
        } else {
            let number: u64 = number.parse().ok()?;
            if first {
                // What came before moves the lines after it.
                let (from, to) = if sign == '-' { (number, (number + now).checked_sub(old)?) } else { ((number + old).checked_sub(now)?, number) };
                if from < old || to < now {
                    return None;
                }
                (old, now) = (from, to);
                places.push(Place { old, now, lines: Vec::new() });
            }
            if number != if sign == '-' { old } else { now } {
                return None;
            }
            (old, now) = (old + u64::from(sign != '+'), now + u64::from(sign != '-'));
            places.last_mut()?.lines.push((sign, text.to_owned()));
        }
        last = row;
    }
    // How wide a row may be, one of them has to show. A new file with nothing
    // in it says so where its first line would be.
    let lines = || places.iter().flat_map(|place| &place.lines);
    if (hides && !full) || lines().all(|(sign, _)| *sign == ' ') || (new && lines().map(|(_, text)| text.as_str()).eq(["(No content)"])) {
        return None;
    }
    let name = |side: &str| if path.starts_with(['/', '~']) { path.to_owned() } else { format!("{side}/{path}") };
    let mut diff = format!("--- {}\n+++ {}\n", if new { "/dev/null".to_owned() } else { name("a") }, name("b"));
    for Place { old, now, lines } in &places {
        let but = |sign: char| lines.iter().filter(|(one, _)| *one != sign).count() as u64;
        let (olds, nows) = (but('+'), but('-'));
        diff += &format!("@@ -{},{olds} +{},{nows} @@\n", old - u64::from(olds == 0), now - u64::from(nows == 0));
        diff.extend(lines.iter().flat_map(|(sign, text)| [sign.to_string(), text.clone(), "\n".to_owned()]));
    }
    Some(Change { path: path.to_owned(), diff, about: sentences(&rows[close + 1..], cols).join("\n"), whole })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn screen(rows: &[&str]) -> Screen {
        let mut screen = Screen::new(80, 24);
        let start = 24 - rows.len();
        for (k, line) in rows.iter().enumerate() {
            screen.feed(format!("\x1b[{};1H{line}\x1b[0m", start + k + 1).as_bytes());
        }
        screen
    }

    const RULE: &str = "────────────────────────────────────────────────────────────────────────────────";

    /// As Claude Code 2.1.358 draws a message of 330 letters in a Terminal of
    /// 37 columns and 24 rows, which is a phone's.
    #[test]
    fn a_message_higher_than_its_line_has_room_for_is_known_by_its_end() {
        const WORDS: &str = "Look at the site first, and then at the new face of the desktop app. This is how we look from now on, and the mail app is to look the same way. It has to be of the best quality, and above all how things move matters a lot.";
        let shown = |upper: &str, rows: &[&str], foot: &str| {
            let (upper, rule) = (format!("{upper:─<37}"), "─".repeat(37));
            let mut screen = Screen::new(37, 24);
            let all: Vec<&str> = [upper.as_str()].into_iter().chain(rows.iter().copied()).chain([rule.as_str(), foot]).collect();
            for (k, row) in all.iter().enumerate() {
                screen.feed(format!("\x1b[{};1H{row}", 24 - all.len() + k + 1).as_bytes());
            }
            screen
        };
        let end = ["  of the best quality, and above all", "  how things move matters a", "  lot."];
        let foot = "  ⏸ manual mode on";
        for upper in ["─── ↑ 4 more ", "─── ↑ 4 more ──── mail "] {
            let screen = shown(upper, &end, foot);
            let read = prompt(&screen).unwrap();
            assert!(is_cut(&screen) && holds(&screen, WORDS), "{upper}");
            assert!(!read.sure && !read.works && read.stays() && read.draft.ends_with("lot."), "no key puts it aside: {read:?}");
        }
        assert!(!holds(&shown("─── ↑ 4 more ", &end, foot), "Draw another one"));
        assert!(!holds(&shown("─── ↑ 4 more ", &["  of the best quality, and above all", "  how things move matters a", "  lot. And mine"], foot), WORDS));
        assert!(prompt(&shown("─── ↑ 4 more ", &end, "  esc to interrupt")).unwrap().works);
        let whole = shown("", &["❯ lot."], foot);
        assert!(!is_cut(&whole) && prompt(&whole).unwrap().sure);
        assert!(prompt(&shown("", &end, foot)).is_none(), "a dialog's");
    }

    #[test]
    fn which_try_at_an_answer_it_is_is_read_in_the_line_that_works_alone() {
        let rule = format!("\x1b[37m{RULE}");
        let of = |line: &str| retries(&screen(&["● retrying in 9s · attempt 1/9 stood in an answer", "", line, "", &rule, "❯ ", &rule, "  ⏸ manual mode on"]));
        assert_eq!(of("✻ API error · retrying in 1s · attempt 2/3"), Some(("", 2, 3, 1.)));
        assert_eq!(of("✻ 429 Rate limited by the service · retrying in 1m 5s · attempt 3/10"), Some(("rate_limit", 3, 10, 65.)));
        assert_eq!(of("✻ 529 Overloaded. · retrying in 12s · attempt 10/10"), Some(("overloaded", 10, 10, 12.)));
        assert_eq!(of("✻ Connection error. · retrying in 4s · attempt 1/10"), Some(("no_connection", 1, 10, 4.)));
        assert_eq!(of("✻ Baking… (12s · esc to interrupt)"), None);
    }

    #[test]
    fn left_leaves_for_the_list_only_where_nothing_is_typed_and_nothing_asked() {
        let rule = format!("\x1b[37m{RULE}");
        let line = |typed: &str| screen(&["\x1b[2m◐ medium · /effort", &rule, typed, &rule, "  ⏸ manual mode on"]);
        assert_eq!(to_the_list(&line("❯ \x1b[2mTry \"refactor <filepath>\"")), Some(&b"\x1b[D"[..]));
        assert_eq!(to_the_list(&line("❯ half a thought")), None);
        assert_eq!(to_the_list(&screen(&["Do you want to proceed?", "❯ 1. Yes", "  2. No"])), None);
        assert_eq!(to_the_list(&screen(&["$ "])), None);
    }

    #[test]
    fn the_prompt_is_found_between_its_rules_its_dim_suggestion_is_no_draft() {
        let rule = format!("\x1b[37m{RULE}");
        let empty = screen(&["\x1b[2m◐ medium · /effort", &rule, "❯ \x1b[2mTry \"refactor <filepath>\"", &rule, "  ⏸ manual mode on"]);
        assert_eq!(prompt(&empty), Some(Prompt { draft: String::new(), sure: true, stashed: false, works: false }));
        let draft = screen(&["\x1b[2m◐ medium · /effort", &rule, "❯ half a thought", &rule, "  ⏸ manual mode on"]);
        assert_eq!(prompt(&draft), Some(Prompt { draft: "half a thought".into(), sure: true, stashed: false, works: false }));
        let stashed = screen(&["\x1b[2m◐ medium · /effort · draft stashed", &rule, "❯ said again", &rule, "  ⏸ manual mode on"]);
        assert_eq!(prompt(&stashed), Some(Prompt { draft: "said again".into(), sure: true, stashed: true, works: false }));
        // While it works the sign is dim; what is typed is not.
        let working = screen(&[&rule, "\x1b[2m❯\u{a0}\x1b[0m[Pasted text #1 +60 lines]", &rule]);
        assert_eq!(prompt(&working), Some(Prompt { draft: "[Pasted text #1 +60 lines]".into(), sure: true, stashed: false, works: true }));
        // In most themes it has a color of its own then, and nothing under it
        // tells of it once something is typed; a notice may stand over it.
        for color in ["38;2;168;168;168", "38;2;95;95;95", "90", "38;5;248", "38;2;98;114;164", "38;2;204;51;0"] {
            for (sign, over) in [('❯', "◐ medium · /effort"), ('❯', "You've used 81% of your weekly limit"), ('!', "◐ medium · /effort")] {
                let typed = screen(&[&format!("\x1b[{color}m{over}"), &rule, &format!("\x1b[{color}m{sign}\u{a0}\x1b[0mand then"), &rule, "  ⏸ manual mode on"]);
                assert_eq!(prompt(&typed).map(|prompt| prompt.works), Some(true), "{sign} {color}");
            }
        }
        for sign in ["❯", "\x1b[37m❯"] {
            let typed = screen(&["\x1b[38;2;168;168;168m◐ medium · /effort", &rule, &format!("{sign}\u{a0}\x1b[0mand then"), &rule, "  ⏸ manual mode on"]);
            assert_eq!(prompt(&typed).map(|prompt| prompt.works), Some(false), "{sign:?}");
        }
        // A line for the shell, the sign another, and one with nothing in it.
        let shell = |line: &str| prompt(&screen(&["\x1b[2m◐ medium · /effort", &rule, line, &rule, "  \x1b[95m! for shell mode"]));
        assert_eq!(shell("\x1b[95m!\u{a0}\x1b[0mls -la"), Some(Prompt { draft: "!\nls -la".into(), sure: true, stashed: false, works: false }));
        assert_eq!(shell("\x1b[95m!"), Some(Prompt { draft: "!".into(), sure: true, stashed: false, works: false }));
        // What Claude Code would not bring back stays there; a path does.
        for (line, stashed, stays) in [("❯ half a thought", false, false), ("❯ half a thought", true, true), ("❯ ", true, false), ("❯ /hel", false, true), ("❯ /model haiku", false, true), ("❯  /x", false, true), ("❯ /usr/bin is a path", false, false), ("\x1b[95m!\u{a0}\x1b[0mls", false, true), ("\x1b[95m!", false, true)] {
            let over = if stashed { "\x1b[2m◐ medium · /effort · draft stashed" } else { "\x1b[2m◐ medium · /effort" };
            assert_eq!(prompt(&screen(&[over, &rule, line, &rule])).map(|prompt| prompt.stays()), Some(stays), "{line}");
        }
        // A picker has none.
        let picker = screen(&["  Select model", "    1.  Default (recommended)", "  ❯ 5.  Haiku 5.5 ✔", "  ↑/↓ to navigate · enter to save · esc to cancel"]);
        assert_eq!(prompt(&picker), None);
    }

    #[test]
    fn a_message_stands_in_the_prompt_by_all_its_words_or_its_end_where_it_is_higher_than_the_screen() {
        let rule = format!("\x1b[37m{RULE}");
        let (rule, foot) = (rule.as_str(), "  ⏸ manual mode on");
        let line = |rows: &[&str]| screen(&[&["\x1b[2m◐ medium · /effort", rule][..], rows, &[rule, foot]].concat());
        // As broken over its rows, with a tab as blanks, and a sign of its own.
        const WORDS: &str = "Fix the test:\n\t- “one” 👍🏽\n\n- two";
        assert!(holds(&line(&["❯ Fix the", "  test:", "      - “one” 👍", "", "  - two"]), WORDS));
        // Only part of it, or something behind it, or before it.
        for rows in [&["❯ - two"][..], &["❯ Fix the test:"], &["❯ Fix the test:", "      - “one”", "", "  - two more"], &["❯ Please", "  Fix the test:", "      - “one”", "  - two"], &["❯ \x1b[2mTry \"refactor <filepath>\""], &["❯ "]] {
            assert!(!holds(&line(rows), WORDS), "{rows:?}");
        }
        // Without a letter or a figure nobody tells by them.
        assert!(!holds(&line(&["❯ 👍"]), "👍"));
        // Higher than the screen, it shows its end alone.
        let long: Vec<String> = (1..=40).map(|n| format!("line {n}")).collect();
        let rows: Vec<String> = long.iter().map(|line| format!("  {line}")).collect();
        let end = |more: &[&str]| screen(&rows[rows.len() + more.len() - 24..].iter().map(String::as_str).chain(more.iter().copied()).collect::<Vec<_>>());
        assert!(holds(&end(&[rule, foot]), &long.join("\n")));
        assert!(!holds(&end(&["  and more", rule, foot]), &long.join("\n")));
        assert!(!holds(&end(&[rule, foot]), &long[..39].join("\n")));
        // What was sent stands over a dialog, too.
        let asks = [rule, " Bash command", " Do you want to proceed?", " \x1b[34m❯\x1b[0m \x1b[2m1. \x1b[0mYes", "   \x1b[2m2. \x1b[0mNo", "", " esc to cancel"];
        assert!(menu(&end(&asks)).is_some() && !holds(&end(&asks), &long.join("\n")));
        assert!(!holds(&screen(&["$ "]), WORDS));
    }

    #[test]
    fn from_its_list_claude_code_goes_back_by_esc_or_return_and_not_over_words_in_its_field() {
        let rule = format!("\x1b[37m{RULE}");
        let list = |field: &str, foot: &str| screen(&["  ✻ Alpha", "  ✻ Burns", &rule, field, &rule, &format!("  \x1b[2m{foot}")]);
        let (empty, back) = ("❯ \x1b[2mdescribe a task for a new session", "enter to return · space to reply · ctrl+x to remove · ? for shortcuts");
        assert_eq!(way_back(&list(empty, back), true), Some(&b"\x1b"[..]));
        assert_eq!(way_back(&list(empty, back), false), Some(&b"\r"[..]));
        // Another row is chosen: Return would open that one.
        assert_eq!(way_back(&list(empty, &back.replace("return", "open")), false), None);
        assert_eq!(way_back(&list(empty, &back.replace("return", "open")), true), Some(&b"\x1b"[..]));
        for own in [true, false] {
            assert_eq!(way_back(&list("❯ half a task", back), own), None);
        }
    }

    /// Its suggestion and that messages wait, as it draws them with the focus
    /// and without, dim or in the ink of what else it says there: a theme's
    /// own, here a dark one's, a light one's and one a person made. Its cursor
    /// is on the first cell then.
    #[test]
    fn what_claude_code_writes_in_its_prompt_is_told_from_what_was_typed_there_in_every_theme() {
        let rule = format!("\x1b[37m{RULE}");
        let read = |ink: &str, line: &str, column: usize| {
            let mut screen = screen(&[&format!("\x1b[{ink}m◐ medium · /effort"), &rule, line, &rule, &format!("  ⏸ manual mode on\x1b[{ink}m · ? for shortcuts")]);
            if column > 0 {
                screen.feed(format!("\x1b[22;{column}H").as_bytes());
            }
            prompt(&screen).unwrap()
        };
        let nothing = Prompt { draft: String::new(), sure: true, stashed: false, works: false };
        for ink in ["2", "38;2;168;168;168", "38;2;95;95;95", "38;2;98;114;164", "90"] {
            for words in ["Try \"refactor <filepath>\"", "Press up to edit queued messages", "A test for it"] {
                let (first, rest) = words.split_at(1);
                let unfocused = format!("❯ \x1b[{ink}m{words}");
                // It jumps over the blanks between its words.
                let rest: Vec<String> = rest.split(' ').map(|word| format!("\x1b[{ink}m{word}\x1b[22;39m")).collect();
                let focused = format!("❯ \x1b[7m{first}\x1b[27m{}", rest.join(" "));
                for (line, column) in [(&unfocused, 3), (&focused, 3), (&unfocused, 0), (&focused, 0)] {
                    assert_eq!(read(ink, line, column), nothing, "{line:?}");
                }
            }
            // The same look before the cursor: typed, or said and not sure yet.
            let said = read(ink, &format!("❯ \x1b[{ink}mhalf a thought"), 17);
            assert_eq!((said.draft.as_str(), said.sure), ("half a thought", true), "{ink}");
        }
        // What was typed has no color of its own, wherever the cursor is.
        for (line, column) in [("❯ half a thought", 3), ("❯ \x1b[7mh\x1b[27malf a thought", 3), ("❯ half a though\x1b[7mt", 16), ("❯ half a thought", 0)] {
            let typed = read("2", line, column);
            assert_eq!((typed.draft.as_str(), typed.sure), ("half a thought", true), "{line:?}");
        }
        assert_eq!(read("2", "❯ \x1b[7mx", 3).draft, "x");
        // A word Claude Code knows, in a color of its own: typed before the
        // cursor. With the cursor at its start nobody can be sure, and it
        // stays where it is.
        let word = "❯ \x1b[38;2;175;135;255multracode";
        let (behind, before) = (read("2", word, 12), read("2", word, 3));
        assert_eq!((behind.draft.as_str(), behind.sure, before.draft.as_str(), before.sure), ("ultracode", true, "ultracode", false));
        let other = read("38;2;95;95;95", "❯ \x1b[38;2;168;168;168mhalf a thought", 3);
        assert_eq!((other.draft.as_str(), other.sure, other.stays()), ("half a thought", false, true));
        // Its list of commands stands under the line then, in inks of its own.
        let listed = screen(&[&rule, "❯ /a", &rule, "  \x1b[34m/agents\x1b[0;2m   Manage the agents", "  \x1b[2m/add-dir  Add a folder · ? for more"]);
        assert_eq!(prompt(&listed), Some(Prompt { draft: "/a".into(), sure: true, stashed: false, works: false }));
        // What the conversation says over the line is none of its hints.
        let spoken = screen(&["\x1b[34mPress esc to stop", &rule, "❯ \x1b[34mhalf a thought", &rule, "  ⏸ manual mode on"]);
        assert_eq!(prompt(&spoken).map(|prompt| (prompt.draft, prompt.sure)), Some(("half a thought".into(), false)));
    }

    /// As Claude Code 2.1.350 and 2.1.357 draw it: idle, at work with and
    /// without its hint, and with a list in place of its prompt.
    #[test]
    fn a_command_goes_in_only_where_the_prompt_is_in_front_empty_and_nothing_runs() {
        let rule = format!("\x1b[37m{RULE}");
        let there = |rows: &[&str]| {
            let mut screen = screen(rows);
            screen.feed(b"\x1b[?2004h");
            stands(&screen)
        };
        assert_eq!(there(&[&rule, "\x1b[37m❯\u{a0}\x1b[0;2mTry \"refactor\"", &rule, "  ⏸ manual mode on · ? for shortcuts"]), Stands::Empty);
        assert_eq!(there(&[&rule, "\x1b[37m❯\u{a0}\x1b[0mhalf a thought", &rule, "  ⏸ manual mode on"]), Stands::Words);
        assert_eq!(there(&[&rule, "\x1b[2;37m❯\u{a0}", &rule, "  ⏸ manual mode on"]), Stands::Works);
        assert_eq!(there(&[&rule, "\x1b[37m❯\u{a0}", &rule, "  ⏸ manual mode on\x1b[2m · esc to interrupt"]), Stands::Works);
        assert_eq!(there(&["  Select model", "  ❯ 1.  Haiku 5.5 ✔"]), Stands::Other);
        // One that did not ask for a paste's marks would take them as keys.
        assert_eq!(stands(&screen(&[&rule, "❯ ", &rule])), Stands::Other);
    }

    #[test]
    fn that_it_goes_on_by_itself_is_read_under_the_line_alone() {
        let rule = format!("\x1b[37m{RULE}");
        let there = |under: &[&str]| goes_on_by_itself(&screen(&[&["∷ Usage limit reached · set to continue automatically at 11:28am", &rule, "❯ ", &rule], under].concat()));
        let mode = "  ⏵⏵ accept edits on (shift+tab to cycle)";
        assert!(there(&["  ⚠ Usage limit reached · limit resets 11:28am", "    Continuing automatically at 11:28am · esc to cancel", mode]));
        assert!(there(&["    Continuing shortly · esc to cancel", mode]));
        assert!(!there(&[mode]));
        assert!(!there(&["  ⚠ Usage limit reached · limit resets 11:28am", mode]));
        assert!(!there(&["  esc to interrupt"]));
    }

    #[test]
    fn the_mode_it_is_in_and_how_hard_it_thinks_are_read_beside_the_prompt_and_nowhere_else() {
        let rule = format!("\x1b[37m{RULE}");
        let under = |said: &str| access(&screen(&["⏺ Press shift+tab until it says accept edits on", &rule, "❯ plan mode on", &rule, said]));
        let shown = [
            ("  \x1b[37m⏸ manual mode on\x1b[2m · ? for shortcuts · ← for agents", "default"),
            ("  ⏵⏵ accept edits on\x1b[2m (shift+tab to cycle)", "acceptEdits"),
            ("  ⏸ plan mode on (shift+tab to cycle)", "plan"),
            ("  ⏵⏵ auto mode on (shift+tab to cycle)", "auto"),
            ("  ⏵⏵ bypass permissions on (shift+tab to cycle)", "bypassPermissions"),
            ("  ⏵⏵ don't ask on (shift+tab to cycle)", "dontAsk"),
            ("  ? for shortcuts", "default"),
        ];
        for (said, mode) in shown {
            assert_eq!(under(said), Some(mode), "{said}");
        }
        assert_eq!(under("  Press Ctrl-C again to exit"), None);
        // Broken over rows where the Terminal is narrow.
        let mut narrow = Screen::new(18, 24);
        let short = "─".repeat(18);
        for (k, row) in [short.as_str(), "❯ ", &short, "  ⏵⏵ accept edits", "  on (shift+tab to", "  cycle)"].iter().enumerate() {
            narrow.feed(format!("\x1b[{};1H{row}\x1b[0m", k + 1).as_bytes());
        }
        assert_eq!(access(&narrow), Some("acceptEdits"));
        // How hard it thinks: where no notice stands there.
        let over = |said: &str| effort(&screen(&[said, &rule, "❯ ", &rule]));
        assert_eq!(over("                                                            \x1b[2m◐ medium · /effort").as_deref(), Some("medium"));
        assert_eq!(over("                                            \x1b[2m◉ xhigh · /effort · draft stashed").as_deref(), Some("xhigh"));
        assert_eq!(over("    stop hook problem · ctrl+o to see"), None);
        assert_eq!(over("◐ some · /effort"), None);
    }

    #[test]
    fn a_session_s_name_stands_in_the_rule_over_its_prompt_and_under_an_approval() {
        let below = format!("\x1b[37m{RULE}");
        let named = |name: &str, cells: usize| format!("\x1b[37m{} \x1b[36m{name}\x1b[37m ─", "─".repeat(77 - cells));
        // Letters may be two cells wide; a long name leaves nothing of the rule.
        let long = format!(" \x1b[36m{}…\x1b[37m ─", "n".repeat(76));
        for upper in [named("Alpha", 5), named("Ay planı (Branch)", 17), named("日本語", 6), long] {
            let read = prompt(&screen(&[&upper, "❯ half a thought", "  and its rest", &below, "  ⏸ manual mode on"]));
            assert_eq!(read, Some(Prompt { draft: "half a thought\nand its rest".into(), sure: true, stashed: false, works: false }), "{upper}");
        }
        let stashed = screen(&["\x1b[2m◐ medium · /effort · draft stashed", &named("Alpha", 5), "❯ ", &below]);
        assert_eq!(prompt(&stashed), Some(Prompt { draft: String::new(), sure: true, stashed: true, works: false }));
        // A row of an answer that only ends in such a sign is none of it.
        assert_eq!(prompt(&screen(&["── a note ─", "❯ quoted", &below])), None);
        let asks = [&below, " Bash command", "", " touch a.txt", "", " Do you want to proceed?", " ❯ 1. Yes", "   2. No", "", " \x1b[2mesc to cancel", &named("Alpha", 5)];
        let menu = menu(&screen(&asks)).unwrap();
        assert_eq!((menu.question.as_str(), menu.answers.len()), ("Do you want to proceed?", 2));
        assert_eq!(menu.body.as_deref(), Some("Bash command\n\ntouch a.txt"));
    }

    #[test]
    fn an_approval_is_read_with_its_answers_whole_and_one_the_screen_cuts_is_not() {
        let asks = [
            " Do you want to create \x1b[1mb.txt\x1b[0m?",
            " \x1b[34m❯\x1b[0m \x1b[2m1. \x1b[0m\x1b[34mYes",
            "   \x1b[2m2. \x1b[0mYes, and switch to \x1b[1maccept edits (auto-approve file edits and common file",
            "      \x1b[1mcommands)\x1b[0m for this session \x1b[1m(shift+tab)",
            "   \x1b[2m3. \x1b[0mNo",
            "",
            " \x1b[2mtab to amend · ctrl+x r to report unwanted prompt · esc to cancel",
        ];
        let menu = menu(&screen(&asks)).unwrap();
        assert_eq!(menu.question, "Do you want to create b.txt?");
        let words = "Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)";
        assert_eq!(menu.answers, vec![(1, Some("Yes".into())), (2, Some(words.into())), (3, Some("No".into()))]);
        // Cut by the bottom of the screen: the last one's end is not known.
        let cut = super::menu(&screen(&asks[..5])).unwrap();
        assert_eq!(cut.answers[2], (3, None));
        // Without its upper rule on the screen, the dialog is not whole.
        assert_eq!(menu.body, None);
        // A question's answers tell about themselves in dim rows.
        let question = super::menu(&screen(&["  Do you like tea or coffee?", "  \x1b[34m❯\x1b[0m \x1b[2m1.\x1b[0m Tea", "       \x1b[2mYou prefer tea.", "    \x1b[2m2.\x1b[0m Coffee", "    \x1b[2m3. \x1b[0mType something else", "", "  \x1b[2m↑/↓ to navigate"])).unwrap();
        assert_eq!(question.answers, vec![(1, Some("Tea".into())), (2, Some("Coffee".into())), (3, Some("Type something else".into()))]);
    }

    #[test]
    fn what_a_narrow_terminal_breaks_is_put_together_again_also_a_path() {
        let rows = |rows: &[&str]| {
            let mut screen = Screen::new(39, 24);
            for (k, line) in rows.iter().enumerate() {
                screen.feed(format!("\x1b[{};1H{line}\x1b[0m", k + 1).as_bytes());
            }
            super::menu(&screen).unwrap()
        };
        let (rule, dashes) = ("─".repeat(39), "╌".repeat(39));
        let edit = rows(&[
            &rule, " Edit file", " orbit/math.py", "", &dashes, " 1 -fn burn() {}", " 1 +fn burned() {}", &dashes, "",
            " Do you want to make this edit to", " math.py?",
            " ❯ 1. Yes",
            "   2. Yes, and switch to accept edits", "      (auto-approve file edits and", "      common file commands) for this", "      session (shift+tab)",
            "   3. No", "",
        ]);
        assert_eq!(edit.question, "Do you want to make this edit to math.py?");
        assert_eq!(edit.answers[1].1.as_deref(), Some("Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)"));
        assert_eq!(edit.body.as_deref(), Some("Edit file\norbit/math.py\n\n1 -fn burn() {}\n1 +fn burned() {}"));
        let bash = rows(&[
            &rule, " Bash command", " Create notes dir, write date to", " first.txt, list notes", "", &dashes, " │ echo 日本語 ✅ done", &dashes, "",
            " Do you want to proceed?",
            " ❯ 1. Yes",
            "   2. Yes, and always allow access to", "      /private/tmp/ml-ao48ikwl/Develop", "      er/orbit from this project",
            "   3. No", "",
        ]);
        assert_eq!(bash.answers[1].1.as_deref(), Some("Yes, and always allow access to /private/tmp/ml-ao48ikwl/Developer/orbit from this project"));
        assert_eq!(bash.command, Some(("echo 日本語 ✅ done".into(), "Create notes dir, write date to first.txt, list notes".into())));
        // Words that end where the row does stay two.
        assert_eq!(joined(["   Yes, and always allow access to this", "   project"], 39), "Yes, and always allow access to this project");
        assert_eq!(joined([" short", " rows of a list"], 39), "short rows of a list");
        // A line of its own above a question is none of its.
        let other = rows(&[" Claude needs a key.", " Which one?", " ❯ 1. Yes", "   2. No", ""]);
        assert_eq!(other.question, "Which one?");
    }

    /// A dialog of Claude Code 2.1.357, all its rows between its rule and
    /// its answers, on a screen `cols` wide.
    fn asked(cols: usize, rows: &str, keys: &str) -> Menu {
        let mut screen = Screen::new(cols as u16, 40);
        let all = format!("─\n{rows}\n ❯ 1. Yes\n   2. No\n\n {keys}");
        for (k, line) in all.lines().enumerate() {
            let line = if matches!(line, "─" | "╌") { line.repeat(cols) } else { line.to_owned() };
            screen.feed(format!("\x1b[{};1H{line}", k + 1).as_bytes());
        }
        menu(&screen).unwrap()
    }

    const KEYS: &str = "tab to amend · esc to cancel";

    #[test]
    fn a_change_is_read_from_its_rows_only_where_they_leave_nothing_open() {
        let dialog = |title: &str, rows: &str| asked(44, &format!(" {title}\n a.txt\n\n╌\n{rows}\n╌\n\n │ Elsewhere than the project\n\n Do you want to make this edit to a.txt?"), KEYS);
        let read = |title: &str, rows: &str| dialog(title, rows).change.map(|change| change.diff);
        // Its own lines look like those of a diff, one is empty.
        let change = dialog("Edit file", " 1  select 0;\n 2 --- drop table a;\n 2 +++i;\n 3 +@@ -1,2 +1,2 @@\n 4  select 1;\n 5").change.unwrap();
        assert_eq!((change.path.as_str(), change.about.as_str(), change.whole), ("a.txt", "Elsewhere than the project", false));
        assert_eq!(change.diff, "--- a/a.txt\n+++ b/a.txt\n@@ -1,4 +1,5 @@\n select 0;\n--- drop table a;\n+++i;\n+@@ -1,2 +1,2 @@\n select 1;\n \n");
        // In two places, the second further down by what the first added.
        let two = read("Edit file", "  8  h\n  9 +new\n 10  i\n...\n  99  x\n  99 -y\n 100 +z");
        assert_eq!(two.as_deref(), Some("--- a/a.txt\n+++ b/a.txt\n@@ -8,2 +8,3 @@\n h\n+new\n i\n@@ -98,2 +99,2 @@\n x\n-y\n+z\n"));
        // A file written whole has a column more before its numbers, and a
        // new one no signs.
        let new = read("Create file", "  1 one\n  2\n  3   three");
        assert_eq!(new.as_deref(), Some("--- /dev/null\n+++ b/a.txt\n@@ -0,0 +1,3 @@\n+one\n+\n+  three\n"));
        // Lines wider than the screen: the one row is full, the other hides
        // the space it ends with.
        let (long, spaced) = (format!("{}{}", "a".repeat(39), "b".repeat(9)), format!("{} {}", "c".repeat(37), "d".repeat(9)));
        let rows = |sign: char, line: &str| format!("  1 {sign}{}\n    {sign}{}", line[..38].trim_end(), &line[38..]);
        let over = read("Overwrite file", &format!("{}\n{}", rows('-', &long), rows('+', &spaced)));
        assert_eq!(over.unwrap(), format!("--- a/a.txt\n+++ b/a.txt\n@@ -1,1 +1,1 @@\n-{long}\n+{spaced}\n"));
        // None that is full: nobody can tell how wide a row may be. Nor
        // whether a wide letter had no room, or a space stands before it.
        for (title, rows) in [
            ("Overwrite file", format!("  1 -a\n{}", rows('+', &spaced))),
            ("Create file", format!("  1 {}\n    b\n  2 {}\n    語", "a".repeat(39), "a".repeat(38))),
            // Neither is a row that does not follow, or that is none of the
            // file's.
            ("Edit file", " 1  a\n 3 +b".into()),
            ("Edit file", " 1  a\n 2 -b\n   \\ No newline at end of file\n 2 +b".into()),
            ("Edit file", " 1  a\n 2  b".into()),
            ("Edit file · from the general-purpose agent", " 1 +a".into()),
            ("Create file", "  1 (No content)".into()),
        ] {
            let menu = dialog(title, &rows);
            assert!(menu.change.is_none() && menu.body.is_some(), "{title}: {rows}");
        }
    }

    #[test]
    fn a_dialog_that_leaves_something_out_is_not_whole() {
        let edit = " Edit file\n notes.txt\n\n╌\n 1  one\n 2 -two\n 2 +2\n╌\n\n Do you want to make this edit to notes.txt?";
        assert_eq!(asked(120, edit, KEYS).body.as_deref(), Some("Edit file\nnotes.txt\n\n1  one\n2 -two\n2 +2"));
        // What an agent wrote may say the same: it is all there.
        let said = edit.replace("one", "The diff doesn't show all of it, and 3 more line");
        assert!(asked(120, &said, KEYS).body.is_some());
        let below = |words: &str| edit.replace("\n\n Do you", &format!("\n\n {words}\n\n Do you"));
        for rows in [
            below("The diff doesn't show all of what this edit changes: 4 places in the file."),
            // Broken where the row ends.
            below("The diff doesn't show\n all of what this edit changes: 4 places in the file."),
            below("The diff may not show all of what this edit changes: its old text can match in other places."),
            below("This edit is too large to preview: it grows the file by over 64M characters. The diff shows the edit text only."),
            // Nothing of the change is there.
            " Edit file\n notes.txt\n\nProposed edit is too large to show — cannot be reviewed, so approval is one-time only (deny unless expected).\n\n Do you want to make this edit to notes.txt?".to_owned(),
            " Overwrite file\n big.txt\n\nExisting file is too large to preview — approving will overwrite /w/orbit/big.txt.\n\n Do you want to overwrite big.txt?".to_owned(),
            " Edit file\n notes.txt\n\n╌\n Loading diff…\n╌\n\n Do you want to make this edit to notes.txt?".to_owned(),
            " Overwrite file · from the general-purpose agent\n notes.txt\n\n╌\n╌\n\n Do you want to overwrite notes.txt?".to_owned(),
            " Bash command\n A very long command\n\n╌\n (value cannot be shown in full — approval withheld; one-time options only)\n╌\n\n Do you want to proceed?".to_owned(),
            " Tool use\n lab — Paint Tool: (MCP)\n╌\n (12 parameters — too many to show — deny unless expected)\n╌\n\n Do you want to proceed?".to_owned(),
        ] {
            let menu = asked(120, &rows, KEYS);
            assert_eq!((menu.body, menu.command, menu.answers.len()), (None, None, 2), "{rows}");
        }
        assert_eq!(asked(120, edit, "One-time Yes only: places not shown · tab to amend · esc to cancel").body, None);
        // Higher than the screen by one row.
        assert_eq!(asked(120, edit, "↑ 1 more line\n tab to amend · esc to cancel").body, None);
    }

    /// What it asks about is told by the mod where that is there: the screen
    /// then says which ask it is, what stands beside it, and its answers.
    #[test]
    fn a_dialog_that_is_cut_tells_by_its_end_which_ask_it_is_and_what_it_says_beside_that() {
        let whole = asked(60, " Bash command\n Make a file\n\n╌\n touch a.txt\n╌\n\n It writes outside the\n project\n\n A hook asks about it.\n settings.json to update hooks\n\n Do you want to proceed?", KEYS);
        assert_eq!((whole.shows.as_slice(), whole.first, whole.all), (&[" touch a.txt".to_owned()][..], true, true));
        assert_eq!(whole.beside, ["It writes outside the project", "A hook asks about it."]);
        assert!(whole.is_of("touch a.txt") && whole.is_of("touch a.txt\n"));
        assert!(!whole.is_of("touch a.txt b") && !whole.is_of("cd b; touch a.txt") && !whole.is_of(""));
        // Higher than the screen: its first rows are out of sight, and counted.
        let dashes = "╌".repeat(80);
        let cut = |last: &str| {
            let rows = [" │ echo 8".to_owned(), format!(" │ {last}"), dashes.clone(), String::new(), " It writes outside the project".into(), String::new(), " Do you want to proceed?".into(), " ❯ 1. Yes".into(), "   2. No".into(), String::new(), " ↑ 14 more lines".into(), " tab to amend · esc to cancel".into()];
            menu(&screen(&rows.iter().map(String::as_str).collect::<Vec<_>>())).unwrap()
        };
        let one = cut("echo 9");
        assert_eq!((one.body.as_deref(), one.first, one.all, one.beside.as_slice()), (None, false, true, &["It writes outside the project".to_owned()][..]));
        assert!(one.is_of("echo 1\necho 8\necho 9") && !one.is_of("echo 8\necho 9\necho 10"));
        // The next of the same look but for what it asks about.
        let next = cut("echo 7");
        assert!(one.same(&next) && next.moved(&one) && !one.moved(&cut("echo 9")));
        // Answers that are out of sight, or their keys.
        let few = |rows: &[&str]| menu(&screen(rows)).unwrap().all;
        assert!(few(&[" Do you want to proceed?", " ❯ 1. Yes", "   2. No", "", " esc to cancel"]));
        assert!(!few(&[" Do you want to proceed?", " ❯ 1. Yes", "   2. Yes, and don't ask again", " ↓ 3. No", " esc to cancel"]));
        assert!(!few(&[" Do you want to proceed?", " ❯ 1. Yes", "   2. No"]));
        // That it leaves something out is said of the screen alone.
        let large = asked(120, " Edit file\n notes.txt\n\n╌\n 1  one\n 2 -two\n 2 +2\n╌\n\n The diff doesn't show all of what this edit changes: 4 places in the file.\n\n Do you want to make this edit to notes.txt?", KEYS);
        assert_eq!((large.body, large.beside.len(), large.all), (None, 0, true));
        // A tool of a server says what it does.
        let server = asked(80, " Tool use\n\n orbit — Find All Tool: (MCP)\n\n About the orbit — Find All Tool:\n │ Finds what is\n │ lost.\n\n Do you want to proceed?", KEYS);
        assert_eq!((server.beside.as_slice(), server.shows.len()), (&["Finds what is lost.".to_owned()][..], 0));
    }

    #[test]
    fn a_dialog_s_own_rows_are_told_from_what_it_asks_about_and_no_space_is_lost() {
        // A sub-agent's says so, and is shown as it stands.
        let sub = asked(120, " Bash command · from the general-purpose agent\n Make a file\n\n╌\n ╌╌╌ rm -rf hidden\n╌\n\n Do you want to proceed?", KEYS);
        assert_eq!(sub.command, None);
        assert_eq!(sub.body.as_deref(), Some("Bash command · from the general-purpose agent\nMake a file\n\n╌╌╌ rm -rf hidden"));
        let said = " Bash command\n │ Says in one long sentence what it is for, so long that\n │ no Terminal has the room for it on a single row\n\n╌\n touch a.txt\n╌\n\n │ This command changes folder, so where it saves its\n │ output can't be checked before it runs\n\n Do you want to proceed?";
        assert_eq!(asked(60, said, KEYS).command, Some(("touch a.txt".into(), "Says in one long sentence what it is for, so long that no Terminal has the room for it on a single row\nThis command changes folder, so where it saves its output can't be checked before it runs".into())));
        // Commands that differ in a space alone are two asks.
        let bash = |command: &str| asked(80, &format!(" Bash command\n Clean up\n\n╌\n {command}\n╌\n\n Do you want to proceed?"), KEYS);
        assert!(bash("rm -rf a b").same(&bash("rm -rf a b")) && !bash("rm -rf a b").same(&bash("rm -rf ab")));
    }

    #[test]
    fn a_command_written_down_is_the_dialog_s_only_sign_by_sign() {
        let long = "cargo test --offline --locked --workspace --all-targets a_name_that_is_long and_one_more";
        let bash = |cols: usize, rows: &str| asked(cols, &format!(" Bash command\n Run it\n\n╌\n{rows}\n╌\n\n Do you want to proceed?"), KEYS);
        let wide = bash(120, &format!(" {long}"));
        let broken = bash(80, " │ cargo test --offline --locked --workspace --all-targets a_name_that_is_long\n │  and_one_more");
        assert!(wide.asks_for(long) && broken.asks_for(long) && wide.asks_for(&format!("{long}\n")));
        assert!(!wide.asks_for(&long.replace("and_one_more", "and_one_other")) && !broken.asks_for(&long.replace(" and", "and")));
        assert!(!wide.asks_for(&format!("{long} and its rest")) && !wide.asks_for("cargo test"));
        // Its own line breaks are none of the screen's, nor the other way.
        let two = bash(80, " │ echo a\n │  rm -r b");
        assert!(two.asks_for("echo a\n rm -r b") && !two.asks_for("echo a rm -r b"));
        // A word longer than a row is cut, and spaces between two words may
        // end a row.
        let path = format!("touch /w/{} b", "x".repeat(69));
        assert!(bash(44, &format!(" │ touch /w/{}\n │ {} b", "x".repeat(31), "x".repeat(38))).asks_for(&path));
        let spaced = format!("{}  {}", "a".repeat(38), "b".repeat(9));
        assert!(bash(44, &format!(" │ {}\n │  {}", "a".repeat(38), "b".repeat(9))).asks_for(&spaced));
        // Letters two cells wide, a heredoc, and what no Terminal shows as
        // it was written.
        let cjk = format!("echo {} ending", "日本語".repeat(5));
        assert!(bash(44, &format!(" │ echo {}\n │  ending", "日本語".repeat(5))).asks_for(&cjk));
        assert!(bash(80, " │ cat > a <<'EOF'\n │ one\n │\n │   two\n │ EOF").asks_for("cat > a <<'EOF'\none  \n\n  two\nEOF"));
        assert!(!bash(80, " echo a       b").asks_for("echo a\tb"));
        // Of a sub-agent's nothing is written down here.
        assert!(!asked(80, " Bash command · from the general-purpose agent\n\n╌\n touch a\n╌\n\n Do you want to proceed?", KEYS).asks_for("touch a"));
    }

    #[test]
    fn an_approval_s_dialog_is_read_whole_from_its_upper_rule_unless_it_is_folded() {
        let rule = format!("\x1b[34m{RULE}");
        let dashes = "╌".repeat(80);
        let dialog = [
            rule.as_str(),
            " \x1b[1mBash command",
            " Append two lines to out.txt",
            "",
            dashes.as_str(),
            " │ printf 'line 1\\n' >> out.txt",
            " │ printf 'line 2\\n' >> out.txt",
            dashes.as_str(),
            "",
            " Do you want to proceed?",
            " \x1b[34m❯\x1b[0m \x1b[2m1. \x1b[0mYes",
            "   \x1b[2m2. \x1b[0mNo",
            "",
            " \x1b[2mtab to amend · esc to cancel",
        ];
        let menu = menu(&screen(&dialog)).unwrap();
        assert_eq!(menu.question, "Do you want to proceed?");
        assert_eq!(menu.body.as_deref(), Some("Bash command\nAppend two lines to out.txt\n\nprintf 'line 1\\n' >> out.txt\nprintf 'line 2\\n' >> out.txt"));
        // The command alone, what it is for and every warning beside it.
        assert_eq!(menu.command, Some(("printf 'line 1\\n' >> out.txt\nprintf 'line 2\\n' >> out.txt".into(), "Append two lines to out.txt".into())));
        let mut warned = dialog.to_vec();
        warned[8] = " It writes outside the project";
        assert_eq!(super::menu(&screen(&warned)).unwrap().command.unwrap().1, "Append two lines to out.txt\nIt writes outside the project");
        let mut broken = dialog.to_vec();
        broken.splice(2..3, [" Append two lines", " to out.txt"]);
        assert_eq!(super::menu(&screen(&broken)).unwrap().command.unwrap().1, "Append two lines to out.txt");
        let mut plain = dialog.to_vec();
        (plain[5], plain[6]) = (" mkdir -p notes && date >", "  notes/first.txt");
        assert_eq!(super::menu(&screen(&plain)).unwrap().command.unwrap().0, "mkdir -p notes && date >\n notes/first.txt");
        let mut mixed = dialog.to_vec();
        mixed[5] = " printf 'line 1\\n' >> out.txt";
        assert_eq!(super::menu(&screen(&mixed)).unwrap().command, None);
        let mut unsandboxed = dialog.to_vec();
        unsandboxed[1] = " Bash command (unsandboxed)";
        assert_eq!(super::menu(&screen(&unsandboxed)).unwrap().command, None);
        // An answer whose words end dim goes on dim.
        let mut auto = dialog.to_vec();
        auto.splice(11..11, ["   \x1b[2m2. \x1b[0mYes, and switch to auto mode\x1b[2m · auto mode handles these prompts", "      \x1b[2mfor you"]);
        let wide = super::menu(&screen(&auto)).unwrap();
        assert_eq!(wide.answers[1], (2, Some("Yes, and switch to auto mode · auto mode handles these prompts for you".into())));
        auto[11] = "   \x1b[2m2. \x1b[0mYes, and switch to auto mode\x1b[2m · auto mo";
        auto[12] = "      \x1b[2mde handles these prompts for you";
        let narrow = Menu { size: (79, 24), ..super::menu(&screen(&auto)).unwrap() };
        assert!(narrow.same(&wide), "a word broken is the same one");
        // Folded, or scrolled inside its box: not whole.
        let mut more = dialog.to_vec();
        more.insert(12, " ↑ 4 more lines ");
        assert_eq!(super::menu(&screen(&more)).unwrap().body, None);
        let mut folded = dialog.to_vec();
        folded[6] = "   … +38 lines (ctrl+o to expand)";
        assert_eq!(super::menu(&screen(&folded)).unwrap().body, None);
        // The same ask, however it is wrapped; another is not.
        let mut wrapped = dialog.to_vec();
        wrapped[2] = " Append two lines";
        wrapped.insert(3, "  to out.txt");
        assert!(Menu { size: (79, 24), ..super::menu(&screen(&wrapped)).unwrap() }.same(&menu));
        let mut other = dialog.to_vec();
        other[6] = " │ printf 'line 3\\n' >> out.txt";
        assert!(!super::menu(&screen(&other)).unwrap().same(&menu));
        // Older versions draw `>` where `❯` stands.
        let mut older = dialog.to_vec();
        older[10] = " > 1. Yes";
        assert_eq!(super::menu(&screen(&older)).unwrap().answers[0], (1, Some("Yes".into())));
        let rule = format!("\x1b[37m{RULE}");
        assert_eq!(prompt(&screen(&[&rule, "> half a thought", &rule])).map(|p| p.draft), Some("half a thought".into()));
    }
}
