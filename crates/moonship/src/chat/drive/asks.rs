//! The dialogs Claude Code asks its own questions with in a Terminal, read
//! off its screen as Claude Code 2.1.351 draws them: a question with its
//! choices, one of several at a time, what was answered before it goes, and
//! a plan to start on. Read only where the screen shows all there is to
//! choose: anything else is none.
use super::prompt::{self, broke, joined, named, row, rule};
use vt::{Attrs, Cell, Color, Screen};

/// What the Terminal asks with one of these dialogs.
#[derive(Debug, Clone, PartialEq)]
pub enum Asks {
    Question(Question),
    /// The last of several: what was answered, a line each, `1` to send it.
    Review(Vec<String>),
    /// Whether to start on a plan, with the row for what to change in it;
    /// and the rows of the plan the screen shows.
    Plan(Question, Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Question {
    /// The name of each question asked at once; none for one alone.
    pub heads: Vec<String>,
    /// Which of them the screen shows.
    pub at: usize,
    pub title: String,
    /// Numbered from 1, as the screen has them.
    pub choices: Vec<Choice>,
    /// The row after them, for words of one's own: those typed there.
    pub own: Choice,
    /// Several may be chosen: each has a box, and a row below goes on.
    pub many: bool,
    /// The number the cursor is on; none on the row that goes on.
    pub cursor: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Choice {
    pub name: String,
    pub about: String,
    /// Its box is ticked.
    pub on: bool,
}

impl Asks {
    /// The same ask, whatever was ticked or typed in it since and however
    /// the Terminal's width wraps it. Of a plan only its answers are: how
    /// much of it is in sight is the screen's matter.
    pub fn same(&self, other: &Asks) -> bool {
        let plain = |words: &str| words.split_whitespace().collect::<String>();
        match (self, other) {
            (Asks::Question(one), Asks::Question(two)) => {
                let told = |q: &Question| (q.heads.clone(), q.at, plain(&q.title), q.choices.iter().map(|c| plain(&c.name)).collect::<Vec<_>>());
                told(one) == told(two)
            }
            (Asks::Plan(one, _), Asks::Plan(two, _)) => one.choices.iter().map(|c| &c.name).eq(two.choices.iter().map(|c| &c.name)),
            (Asks::Review(one), Asks::Review(two)) => plain(&one.concat()) == plain(&two.concat()),
            _ => false,
        }
    }

    /// The rows to choose from, where one is for words of one's own.
    pub fn question(&self) -> Option<&Question> {
        match self {
            Asks::Question(question) | Asks::Plan(question, _) => Some(question),
            Asks::Review(_) => None,
        }
    }
}

/// A row's cells that show something, each with its column.
fn cells(screen: &Screen, at: usize) -> Vec<(usize, &Cell)> {
    screen.line(at).iter().enumerate().filter(|(_, cell)| cell.width() > 0 && !screen.text(cell).trim().is_empty()).collect()
}

/// A numbered row of a dialog.
#[derive(Debug, Clone, Copy)]
struct Numbered {
    at: usize,
    number: usize,
    /// Where the number stands, and the color it is drawn in.
    column: usize,
    color: Color,
    /// Where its words begin.
    words: usize,
}

/// The number is drawn quietly, which tells it from one in what a person or
/// Claude wrote.
fn numbered(screen: &Screen, at: usize) -> Option<Numbered> {
    let shown = cells(screen, at);
    let rest = if shown.first().is_some_and(|(_, c)| matches!(screen.text(c), "❯" | ">")) { &shown[1..] } else { &shown[..] };
    let digits = rest.iter().take_while(|(_, c)| screen.text(c).bytes().all(|b| b.is_ascii_digit())).count();
    let (column, first) = *rest.first()?;
    let quiet = first.style.attrs.contains(Attrs::DIM) || first.style.fg != Color::DEFAULT;
    if digits == 0 || !quiet || screen.text(rest.get(digits)?.1) != "." {
        return None;
    }
    let number = rest[..digits].iter().map(|(_, c)| screen.text(c)).collect::<String>().parse().ok()?;
    Some(Numbered { at, number, column, color: first.style.fg, words: rest.get(digits + 1)?.0 })
}

/// The rows to choose from above row `to`: one column of numbers from 1 on.
fn listed(screen: &Screen, to: usize) -> Option<Vec<Numbered>> {
    let mut found: Vec<Numbered> = Vec::new();
    for at in (0..to).rev() {
        // What is said about one may have numbers of its own.
        if let Some(row) = numbered(screen, at).filter(|row| found.last().is_none_or(|below| row.column == below.column && row.number + 1 == below.number)) {
            found.push(row);
            if row.number == 1 {
                found.reverse();
                return Some(found);
            }
        }
    }
    None
}

/// The lines some rows of the screen were before it broke them. The dialog
/// keeps two columns free at its right.
fn lines(rows: &[String], cols: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut from = 0;
    for at in 1..=rows.len() {
        if at == rows.len() || !broke(&rows[at - 1], &rows[at], cols.saturating_sub(2)) {
            lines.push(joined(rows[from..at].iter().map(String::as_str), cols.saturating_sub(1)));
            from = at;
        }
    }
    lines.join("\n").trim().to_owned()
}

/// Where the keys stand that a dialog takes: the last thing on the screen,
/// but for the name of a session that has one, drawn quietly, in more than a
/// row where that is narrow.
fn keys(screen: &Screen) -> Option<usize> {
    let last = (0..screen.size().1 as usize).rev().find(|&at| !cells(screen, at).is_empty() && !named(screen, at))?;
    let first = (0..last).rev().find(|&at| cells(screen, at).is_empty())? + 1;
    let quiet = |cell: &Cell| cell.style.attrs.contains(Attrs::DIM) || cell.style.fg != Color::DEFAULT;
    let said: Vec<String> = (first..=last).flat_map(|at| row(screen, at, 0).0.split_whitespace().map(str::to_owned).collect::<Vec<_>>()).collect();
    (said.join(" ").ends_with("esc to cancel") && cells(screen, last).iter().all(|(_, cell)| quiet(cell))).then_some(first)
}

/// Whether a dialog stands there, whole or not.
pub fn stands(screen: &Screen) -> bool {
    keys(screen).is_some()
}

/// Whether the dialog that stands there in part may be `asked`: what there
/// is of its title and of what it has to choose from is.
pub fn may_be(screen: &Screen, asked: &Asks) -> bool {
    let Some(keys) = keys(screen) else { return false };
    if let Asks::Question(question) = asked
        && let Some(first) = listed(screen, keys).map(|found| found[0].at)
    {
        // The names of the questions stand over the title, where the top of
        // the dialog is in sight.
        let empty = |at: usize| cells(screen, at).is_empty();
        let top = (0..first).rev().find(|&at| rule(screen, at)).map_or(0, |at| (at..first).find(|&at| empty(at)).unwrap_or(at + 1));
        let plain = |words: &str| words.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let said: String = (top..first).map(|at| row(screen, at, 0).0).filter(|t| !part(t)).collect();
        if !plain(&question.title).ends_with(&plain(&said)) {
            return false;
        }
    }
    let names: Vec<&str> = match asked {
        Asks::Question(question) | Asks::Plan(question, _) => question.choices.iter().map(|c| c.name.as_str()).collect(),
        Asks::Review(_) => vec!["Submit answers", "Cancel"],
    };
    let squash = |words: &str| words.split_whitespace().collect::<String>();
    // What is said about one may have numbers of its own, further in.
    let rows: Vec<Numbered> = (0..keys).filter_map(|at| numbered(screen, at)).collect();
    let column = rows.iter().map(|row| row.column).min();
    rows.iter().filter(|row| Some(row.column) == column).all(|one| {
        let said = squash(&row(screen, one.at, one.words).0);
        let said = said.strip_prefix("[✔]").or_else(|| said.strip_prefix("[]")).unwrap_or(&said);
        // The one after the last is for words of one's own.
        names.get(one.number.wrapping_sub(1)).map_or(one.number == names.len() + 1, |name| squash(name).starts_with(said))
    })
}

/// What Claude Code asks in one of its dialogs, if the screen shows all of
/// it: from a rule, over its name and the names of the questions, to the
/// keys it takes.
pub fn asks(screen: &Screen) -> Option<Asks> {
    let cols = screen.size().0 as usize;
    let text = |at: usize| row(screen, at, 0).0;
    let empty = |at: usize| text(at).trim().is_empty();
    let keys = keys(screen)?;
    if let Some(plan) = plan(screen, keys) {
        return Some(plan);
    }
    let top = (0..keys).rev().find(|&at| rule(screen, at))?;
    let title = (top + 1..keys).find(|&at| empty(at))? + 1;
    // Part of it is above or below, or beside: not whole.
    if (top + 1..keys).map(text).any(|t| part(&t) || boxed(&t)) {
        return None;
    }
    let (heads, at) = heads(screen, top + 1..title - 1)?;
    let found = listed(screen, keys)?;
    let first = found[0].at;
    if first < title {
        return None;
    }
    // Before they go: the names of the questions, with what was answered.
    if at == heads.len() && !heads.is_empty() {
        let said: Vec<String> = (title..first).map(text).filter(|t| !t.trim().is_empty()).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        return (text(first).ends_with("Submit answers")).then_some(Asks::Review(said));
    }
    // One of more than a row has a bar before each.
    let asked: Vec<String> = (title..first).map(text).map(|t| t.strip_prefix("  │").map_or(t.clone(), |t| format!("   {t}"))).collect();
    let question = Question { heads, at, title: lines(&asked, cols), ..read(screen, &found, keys)? };
    (!question.title.is_empty()).then_some(Asks::Question(question))
}

/// What stands over the keys of a dialog higher than the screen, without its
/// blanks: the end of the words typed in its last row, or all of them where
/// the number of that row is in sight, and none of what it says itself.
pub fn end_in_sight(screen: &Screen) -> String {
    let Some(keys) = keys(screen) else { return String::new() };
    let top = (0..keys).rev().find(|&at| rule(screen, at)).map_or(0, |at| at + 1);
    let from = (top..keys).rev().find_map(|at| numbered(screen, at));
    let (first, column) = from.map_or((top, 0), |row| (row.at, row.words));
    let quiet = |c: &Cell| c.style.attrs.contains(Attrs::DIM) || c.style.fg != Color::DEFAULT;
    let mut said = String::new();
    for at in first..keys {
        let shown: Vec<&Cell> = cells(screen, at).into_iter().filter(|(k, _)| at > first || *k >= column).map(|(_, cell)| cell).collect();
        if !shown.iter().all(|cell| quiet(cell)) && !part(&row(screen, at, 0).0) {
            said.extend(shown.iter().map(|cell| screen.text(cell)));
        }
    }
    said.retain(|c| !c.is_whitespace());
    said
}

/// A row that tells the dialog goes on past what the screen shows.
fn part(text: &str) -> bool {
    text.contains("more lines") || text.trim_start().starts_with(['↑', '↓']) && text.trim_end().ends_with("more")
}

fn boxed(text: &str) -> bool {
    text.chars().any(|c| ('─'..='╿').contains(&c) && c != '│') || text.matches('│').count() > 1
}

/// A plan to start on: what it asks over its answers, the plan above.
fn plan(screen: &Screen, keys: usize) -> Option<Asks> {
    let text = |at: usize| row(screen, at, 0).0;
    let found = listed(screen, keys)?;
    let first = found[0].at;
    let asked = (0..first).rev().find(|&at| !text(at).trim().is_empty())?;
    if text(asked).trim() != "Would you like to proceed?" || (first..keys).map(text).any(|t| part(&t)) {
        return None;
    }
    let question = read(screen, &found, keys)?;
    let last = found.last().map(|row| row.at)?;
    // Its last row is for words, and says so quietly even under them.
    if question.many || question.own.about.is_empty() || last == first {
        return None;
    }
    let from = (0..asked).rev().find(|&at| text(at).trim() == "Here is Claude's plan:").map_or(0, |at| at + 1);
    let shown = (from..asked).map(text).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty() && !part(t) && !t.chars().all(|c| ('─'..='╿').contains(&c) || c == '▔')).collect();
    Some(Asks::Plan(question, shown))
}

/// What the numbered rows say, the last of them the one for words of one's
/// own, and which of them the cursor is on.
fn read(screen: &Screen, found: &[Numbered], keys: usize) -> Option<Question> {
    let cols = screen.size().0 as usize;
    let text = |at: usize| row(screen, at, 0).0;
    let empty = |at: usize| text(at).trim().is_empty();
    // The row for one's own words has a box where the others have: a name
    // may begin as one does.
    let ticked = |row: &Numbered| {
        let at = |cell: usize| screen.line(row.at).get(cell).map(|c| screen.text(c)).unwrap_or_default();
        (at(row.words) == "[" && at(row.words + 2) == "]").then(|| !at(row.words + 1).trim().is_empty())
    };
    let many = found.last().and_then(ticked).is_some();
    let mut question = Question { many, ..Question::default() };
    for (k, row) in found.iter().enumerate() {
        let until = found.get(k + 1).map_or(keys, |next| next.at);
        if text(row.at).trim_start().starts_with(['❯', '>']) {
            question.cursor = Some(row.number);
        }
        let (on, words) = if many { (ticked(row)?, row.words + 4) } else { (false, row.words) };
        let (mut name, mut about) = (Vec::new(), Vec::new());
        // Words of one's own may have empty lines: they go on to the last
        // row that stands under them.
        let under = |at: &usize| cells(screen, *at).first().is_some_and(|(column, _)| *column >= words);
        let last = (row.at..until).rev().find(under).filter(|_| k + 1 == found.len()).unwrap_or(row.at);
        for at in (row.at..until).take_while(|&at| at <= last || !empty(at)) {
            let shown: Vec<(usize, &Cell)> = cells(screen, at).into_iter().filter(|(column, _)| at > row.at || *column >= words).collect();
            if at > row.at && shown.first().is_some_and(|(column, _)| *column < words) {
                break;
            }
            let quiet = |c: &Cell| c.style.attrs.contains(Attrs::DIM) || (c.style.fg == row.color && row.color != Color::DEFAULT);
            let said = " ".repeat(words) + &prompt::row(screen, at, words).0;
            if !(shown.is_empty() && at > row.at) && shown.iter().all(|(_, c)| quiet(c)) { about.push(said) } else { name.push(said) }
        }
        // A line end in what is said about one is drawn as a sign for what
        // cannot be.
        question.choices.push(Choice { name: lines(&name, cols), about: lines(&about, cols).replace('\u{fffd}', "\n"), on });
    }
    question.own = question.choices.pop()?;
    let goes = many.then(|| (found.last().map_or(0, |row| row.at)..keys).rev().find(|&at| !empty(at)).map(text)).flatten();
    let goes = goes.is_none_or(|t| matches!(t.trim_start_matches(['❯', '>', ' ']), "Next" | "Submit"));
    (goes && !question.choices.is_empty() && question.choices.iter().all(|c| !c.name.is_empty())).then_some(question)
}

/// The names over a question: `Ask · Name` of one alone, or of several the
/// name of each, with a tick once answered, and `Submit`; the one shown is
/// drawn inverse.
fn heads(screen: &Screen, rows: std::ops::Range<usize>) -> Option<(Vec<String>, usize)> {
    let (mut names, mut at) = (Vec::new(), None);
    for line in rows {
        let mut last = None;
        for (column, cell) in cells(screen, line) {
            let text = screen.text(cell);
            match last {
                Some(before) if column - before <= 2 => {
                    let name: &mut String = names.last_mut()?;
                    if column - before == 2 {
                        name.push(' ');
                    }
                    name.push_str(text);
                }
                _ => {
                    if cell.style.attrs.contains(Attrs::INVERSE) || cell.style.bg != Color::DEFAULT {
                        at = Some(names.len());
                    }
                    names.push(text.to_owned());
                }
            }
            last = Some(column + cell.width() - 1);
        }
    }
    if names.first()?.split(' ').next() != Some("Ask") {
        return None;
    }
    if names.len() == 1 {
        return Some((Vec::new(), 0));
    }
    names.remove(0);
    let heads: Vec<String> = names.iter().map(|n| n.trim_end_matches(['✔', ' ']).to_owned()).collect();
    (heads.last().map(String::as_str) == Some("Submit")).then(|| (heads[..heads.len() - 1].to_vec(), at.map_or(0, |at| at - 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: &str = "  \x1b[2;37m↑/↓ to navigate · enter to select · esc to cancel";
    /// The standard theme draws in gray what others draw dim.
    const GRAY: &str = "\x1b[38;2;168;168;168m";

    /// A dialog at the bottom of a screen, under its rule.
    fn screen(cols: u16, rows: &[&str]) -> Screen {
        let mut screen = Screen::new(cols, 30);
        let top = 30 - rows.len();
        screen.feed(format!("\x1b[{top};1H{}", "─".repeat(cols as usize)).as_bytes());
        for (k, line) in rows.iter().enumerate() {
            screen.feed(format!("\x1b[{};1H{line}\x1b[0m", top + k + 1).as_bytes());
        }
        screen
    }

    fn question(screen: &Screen) -> Question {
        match asks(screen) {
            Some(Asks::Question(question)) => question,
            other => panic!("no question: {other:?}"),
        }
    }

    fn named(question: &Question) -> Vec<(&str, &str, bool)> {
        question.choices.iter().map(|c| (c.name.as_str(), c.about.as_str(), c.on)).collect()
    }

    #[test]
    fn a_question_is_read_with_its_choices_and_what_is_typed_in_the_row_for_one_s_own_words() {
        let mut rows = vec![
            "  \x1b[1mAsk\x1b[0;2;37m · \x1b[0mDatabase",
            "",
            "  Which database should the project use?",
            "  \x1b[94m❯\x1b[0m \x1b[2;37m1.\x1b[0m \x1b[94mSQLite (Recommended)",
            "       \x1b[2;37mOne file, nothing to run.",
            "    \x1b[2;37m2.\x1b[0m PostgreSQL",
            "       \x1b[2;37mA server.",
            "    \x1b[2;37m3. \x1b[22mType something else",
            "",
            KEYS,
        ];
        let first = question(&screen(80, &rows));
        assert_eq!((first.heads.len(), first.title.as_str(), first.many, first.cursor), (0, "Which database should the project use?", false, Some(1)));
        assert_eq!(named(&first), [("SQLite (Recommended)", "One file, nothing to run.", false), ("PostgreSQL", "A server.", false)]);
        assert_eq!(first.own.name, "");
        // The cursor in that row, then words typed there: the same question.
        rows[3] = "    \x1b[2;37m1.\x1b[0m SQLite (Recommended)";
        rows[7] = "  \x1b[94m❯\x1b[0m \x1b[2;37m3. \x1b[0;2mType something else";
        let empty = question(&screen(80, &rows));
        assert_eq!((empty.cursor, empty.own.name.as_str()), (Some(3), ""));
        rows.splice(7..8, ["  \x1b[94m❯\x1b[0m \x1b[2;37m3.\x1b[0m DuckDB, as", "       2. it is one file"]);
        let typed = question(&screen(80, &rows));
        assert_eq!(typed.own.name, "DuckDB, as\n2. it is one file");
        assert!(Asks::Question(first.clone()).same(&Asks::Question(typed)) && Asks::Question(first).same(&Asks::Question(empty)));
        // One that a person sees above the prompt is none.
        let mut shown = rows.clone();
        shown.extend(["", "❯ "]);
        let above = screen(80, &shown);
        assert!(asks(&above).is_none() && !stands(&above));
        // A session that has a name shows it under what it asks: in a rule,
        // or with nothing left of the rule where it is long.
        for name in [format!("\x1b[37m{} \x1b[36m日本語\x1b[37m ─", "─".repeat(71)), format!(" \x1b[36m{}…\x1b[37m ─", "n".repeat(76))] {
            let mut named = rows.clone();
            named.push(&name);
            assert_eq!(question(&screen(80, &named)), question(&screen(80, &rows)), "{name}");
        }
    }

    #[test]
    fn several_choices_have_boxes_and_one_of_several_questions_its_place_in_any_theme_and_width() {
        let names = "  \x1b[1mAsk\x1b[0m  Database ✔  \x1b[1;7m Checks \x1b[0m  Release   Submit";
        let one = format!("  \x1b[38;2;177;185;249m❯\x1b[39m {GRAY}1.\x1b[39m [✔] \x1b[38;2;177;185;249mUnit tests");
        let (seconds, two, nine) = (format!("           {GRAY}About 4 seconds."), format!("    {GRAY}2.\x1b[39m [ ] Clippy"), format!("           {GRAY}About 9 seconds."));
        let own = format!("    {GRAY}3. \x1b[39m[ ] {GRAY}Type something else");
        let keys = format!("  {GRAY}↑/↓ to navigate · ←/→ to switch · space to toggle · esc to cancel");
        let mut rows = vec![names, "", "  Which checks should run before a commit?", &one, &seconds, &two, &nine, &own, "       \x1b[1mNext", "", &keys];
        let wide = question(&screen(80, &rows));
        assert_eq!((wide.heads.join(" "), wide.at, wide.many, wide.cursor), ("Database Checks Release".into(), 1, true, Some(1)));
        assert_eq!(named(&wide), [("Unit tests", "About 4 seconds.", true), ("Clippy", "About 9 seconds.", false)]);
        // Narrow, and everything in it drawn dim: the same.
        let narrow = question(&screen(
            40,
            &[
                "  \x1b[1mAsk\x1b[0m  Database ✔  \x1b[1;7m Checks ✔ \x1b[0m",
                "   Release   Submit",
                "",
                "  \x1b[2m│\x1b[0m Which checks should run before a",
                "  \x1b[2m│\x1b[0m commit?",
                "    \x1b[2;37m1.\x1b[0m \x1b[92m[✔]\x1b[0m Unit tests",
                "           \x1b[37mAbout 4 seconds.",
                "    \x1b[2;37m2.\x1b[0m [ ] Clippy",
                "           \x1b[37mAbout 9 seconds.",
                "    \x1b[2;37m3. \x1b[0;92m[✔] \x1b[0mlint",
                "  \x1b[94m❯\x1b[0m    \x1b[1mNext",
                "",
                "  \x1b[2;37menter to confirm · ctrl+g to edit in",
                "  \x1b[2;37mVim · esc to cancel",
            ],
        ));
        assert_eq!((narrow.cursor, narrow.own.name.as_str(), narrow.own.on), (None, "lint", true));
        assert!(Asks::Question(wide.clone()).same(&Asks::Question(narrow)));
        // The same choices asked by another of them are another question.
        assert!(!Asks::Question(wide.clone()).same(&Asks::Question(Question { at: 2, ..wide.clone() })));
        // Shown in part, it is not read; but it stands there.
        rows[6] = "    \x1b[2;37m↓ 1 more";
        let part = screen(80, &rows);
        assert!(asks(&part).is_none() && stands(&part));
        let long = screen(80, &["  a commit?", &one, &two, &own, "", "\x1b[93m ↑ 8 more lines", &keys]);
        assert!(asks(&long).is_none() && stands(&long));
        // It may be the one that has these choices, and is no other.
        let wide = Asks::Question(wide);
        assert!(may_be(&part, &wide) && may_be(&long, &wide) && !may_be(&long, &Asks::Review(Vec::new())));
        let other = match &wide {
            Asks::Question(q) => Asks::Question(Question { choices: q.choices.iter().cloned().rev().collect(), ..q.clone() }),
            _ => unreachable!(),
        };
        assert!(!may_be(&long, &other));
        // Nor one with the same choices that asks another thing.
        let other = match &wide {
            Asks::Question(q) => Asks::Question(Question { title: "Which cache?".into(), ..q.clone() }),
            _ => unreachable!(),
        };
        assert!(!may_be(&long, &other) && !may_be(&part, &other));
    }

    #[test]
    fn words_come_back_as_they_were_written_however_a_screen_breaks_them() {
        let read = question(&screen(
            57,
            &[
                "  \x1b[1mAsk\x1b[0;2;37m · \x1b[0mOrder",
                "",
                "  \x1b[2m│\x1b[0m Two things are open, and each of them takes about a",
                "  \x1b[2m│\x1b[0m day:",
                "  \x1b[2m│\x1b[0m 1. speed",
                "  \x1b[2m│\x1b[0m 2. cost",
                "  \x1b[94m❯\x1b[0m \x1b[2;37m1.\x1b[0m \x1b[94mSpeed",
                "       \x1b[2;37m1. Measure.\u{fffd}2. Then change /Users/someone/Develo",
                "       \x1b[2;37mper/orbit/crates/engine/src/burn.rs and nothing",
                "       \x1b[2;37melse.",
                "    \x1b[2;37m2.\x1b[0m [A] Both",
                "       \x1b[2;37m│ a bar, [x] a box and ❯ a sign",
                "    \x1b[2;37m3. \x1b[22mType something else",
                "",
                KEYS,
            ],
        ));
        assert_eq!(read.title, "Two things are open, and each of them takes about a day:\n1. speed\n2. cost");
        assert_eq!(named(&read), [("Speed", "1. Measure.\n2. Then change /Users/someone/Developer/orbit/crates/engine/src/burn.rs and nothing else.", false), ("[A] Both", "│ a bar, [x] a box and ❯ a sign", false)]);
    }

    #[test]
    fn a_plan_is_asked_about_under_the_rows_of_it_that_fit_also_where_the_last_row_is_broken() {
        let rows = [
            "\x1b[94m▔▔▔▔▔▔▔▔",
            "   \x1b[94;1mReady to code?",
            "   \x1b[2;37mHere is Claude's plan:",
            "",
            "  ╌╌╌╌╌╌╌╌╌╌╌╌",
            "   Plan: add CHANGELOG.md",
            "",
            "   1. Create it in the folder, with a line that",
            "      says so.                                ↓",
            "  ────────────────────────────",
            "   Would you like to proceed?",
            "",
            "   \x1b[94m❯\x1b[39m \x1b[2;37m1. \x1b[22;94mYes, and use auto mode",
            "     \x1b[2;37m2. \x1b[0mYes, manually approve edits",
            "     \x1b[2;37m3. \x1b[22mTell Claude what to change",
            "        \x1b[2;37mshift+tab to approve with this feedback",
            "",
            "   \x1b[2;37mctrl+g to edit in Vim · …8ed7c617.md · esc to",
            "   \x1b[2;37mcancel",
        ];
        let Some(Asks::Plan(first, shown)) = asks(&screen(52, &rows)) else { panic!("no plan") };
        assert_eq!(named(&first), [("Yes, and use auto mode", "", false), ("Yes, manually approve edits", "", false)]);
        assert_eq!((first.cursor, first.own.name.as_str()), (Some(1), ""));
        assert_eq!(shown, ["Plan: add CHANGELOG.md", "1. Create it in the folder, with a line that", "says so.                                ↓"]);
        // What to change, typed there over two rows.
        let mut typed = rows.to_vec();
        typed[12] = "     \x1b[2;37m1. \x1b[0mYes, and use auto mode";
        typed.splice(14..15, ["   \x1b[94m❯\x1b[39m \x1b[2;37m3. \x1b[0mLeave out 1.", "        and keep the rest."]);
        let Some(Asks::Plan(changed, _)) = asks(&screen(52, &typed)) else { panic!("no plan") };
        assert_eq!((changed.cursor, changed.own.name.as_str()), (Some(3), "Leave out 1.\nand keep the rest."));
        assert!(Asks::Plan(first.clone(), shown.clone()).same(&Asks::Plan(changed, Vec::new())));
        // With an empty line among them, and numbers and signs of their own.
        let notes = ["   \x1b[94m❯\x1b[39m \x1b[2;37m3. \x1b[0mMy notes on your plan.", "", "        1. Line 7", "        > 1. Create it in the folder, with a line", "        that says so.", "        In docs."];
        let mut noted = typed.clone();
        noted.splice(14..16, notes);
        let Some(Asks::Plan(told, _)) = asks(&screen(52, &noted)) else { panic!("no plan") };
        assert_eq!(told.own.name, "My notes on your plan.\n\n1. Line 7\n> 1. Create it in the folder, with a line that says so.\nIn docs.");
        assert_eq!((told.cursor, told.choices.len(), told.own.about.as_str()), (Some(3), 2, "shift+tab to approve with this feedback"));
        // Of words longer than the screen the end is in sight, over a row
        // that says how much is above.
        let mut long = noted[17..20].to_vec();
        long.extend([" \x1b[93m↑ 24 more lines", "", rows[17], rows[18]]);
        let cut = screen(52, &long);
        assert!(asks(&cut).is_none() && stands(&cut) && may_be(&cut, &Asks::Plan(first.clone(), Vec::new())));
        assert_eq!((end_in_sight(&cut).as_str(), end_in_sight(&screen(52, &rows)).as_str()), (">1.Createitinthefolder,withalinethatsaysso.Indocs.", ""));
        assert!(end_in_sight(&screen(52, &noted[14..])).starts_with("Mynotesonyourplan.1.Line7>1.Create"));
        // The same in a session that has a name.
        let name = format!("\x1b[37m{} \x1b[36mAlpha\x1b[37m ─", "─".repeat(44));
        let mut named = rows.to_vec();
        named.push(&name);
        assert_eq!(asks(&screen(52, &named)), Some(Asks::Plan(first, shown)));
    }

    #[test]
    fn what_was_answered_is_read_before_it_goes() {
        let rows = [
            "  \x1b[1mAsk\x1b[0m  Database ✔   Checks  \x1b[1;7m Submit ",
            "",
            "  \x1b[1mDatabase:\x1b[0m  PostgreSQL",
            "  \x1b[1mChecks:\x1b[0m    \x1b[2;37mNot answered",
            "",
            "  \x1b[94m❯\x1b[0m \x1b[2;37m1. \x1b[22;94mSubmit answers",
            "    \x1b[2;37m2. \x1b[0mCancel",
            "",
            KEYS,
        ];
        let review = asks(&screen(80, &rows)).unwrap();
        assert_eq!(review, Asks::Review(vec!["Database: PostgreSQL".into(), "Checks: Not answered".into()]));
        // With other answers it is another, however wide the screen is.
        assert!(review.same(&Asks::Review(vec!["Database:".into(), "PostgreSQL".into(), "Checks: Not answered".into()])));
        assert!(!review.same(&Asks::Review(vec!["Database: SQLite".into(), "Checks: Not answered".into()])));
    }
}
