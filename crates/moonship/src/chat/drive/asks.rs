//! The dialogs Claude Code asks its own questions with in a Terminal, read
//! off its screen as Claude Code 2.1.351 draws them: a question with its
//! choices, one of several at a time, and what was answered before it goes.
//! Read only where the screen shows one whole: anything else is none.
use super::prompt::{broke, joined, row, rule};
use vt::{Attrs, Cell, Color, Screen};

/// What the Terminal asks with one of these dialogs.
#[derive(Debug, Clone, PartialEq)]
pub enum Asks {
    Question(Question),
    /// The last of several: what was answered, a line each, `1` to send it.
    Review(Vec<String>),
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
    /// the Terminal's width wraps it.
    pub fn same(&self, other: &Asks) -> bool {
        let plain = |words: &str| words.split_whitespace().collect::<String>();
        match (self, other) {
            (Asks::Question(one), Asks::Question(two)) => {
                let told = |q: &Question| (q.heads.clone(), q.at, plain(&q.title), q.choices.iter().map(|c| plain(&c.name)).collect::<Vec<_>>());
                told(one) == told(two)
            }
            (Asks::Review(_), Asks::Review(_)) => true,
            _ => false,
        }
    }
}

/// A row's cells that show something, each with its column.
fn cells(screen: &Screen, at: usize) -> Vec<(usize, &Cell)> {
    screen.line(at).iter().enumerate().filter(|(_, cell)| cell.width() > 0 && !screen.text(cell).trim().is_empty()).collect()
}

/// A numbered row: its number, the number's column, the color it is drawn
/// in and the column its words begin at. The number is drawn quietly, which
/// tells it from one in what a person or Claude wrote.
fn numbered(screen: &Screen, at: usize) -> Option<(usize, usize, Color, usize)> {
    let shown = cells(screen, at);
    let rest = if shown.first().is_some_and(|(_, c)| matches!(screen.text(c), "❯" | ">")) { &shown[1..] } else { &shown[..] };
    let digits = rest.iter().take_while(|(_, c)| screen.text(c).bytes().all(|b| b.is_ascii_digit())).count();
    let (column, first) = *rest.first()?;
    let quiet = first.style.attrs.contains(Attrs::DIM) || first.style.fg != Color::DEFAULT;
    if digits == 0 || !quiet || screen.text(rest.get(digits)?.1) != "." {
        return None;
    }
    let number = rest[..digits].iter().map(|(_, c)| screen.text(c)).collect::<String>().parse().ok()?;
    Some((number, column, first.style.fg, rest.get(digits + 1)?.0))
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

/// The keys a dialog takes: the last row that shows anything, drawn quietly.
fn keys(screen: &Screen) -> Option<usize> {
    let last = (0..screen.size().1 as usize).rev().find(|&at| !cells(screen, at).is_empty())?;
    let quiet = |cell: &Cell| cell.style.attrs.contains(Attrs::DIM) || cell.style.fg != Color::DEFAULT;
    (row(screen, last, 0).0.contains("esc to cancel") && cells(screen, last).iter().all(|(_, cell)| quiet(cell))).then_some(last)
}

/// Whether a dialog stands there, whole or not.
pub fn stands(screen: &Screen) -> bool {
    keys(screen).is_some()
}

/// What Claude Code asks in one of its dialogs, if the screen shows all of
/// it: from a rule, over its name and the names of the questions, to the
/// keys it takes.
pub fn asks(screen: &Screen) -> Option<Asks> {
    let cols = screen.size().0 as usize;
    let text = |at: usize| row(screen, at, 0).0;
    let empty = |at: usize| text(at).trim().is_empty();
    let last = keys(screen)?;
    let keys = (0..last).rev().find(|&at| empty(at))? + 1;
    let top = (0..keys).rev().find(|&at| rule(screen, at))?;
    let title = (top + 1..keys).find(|&at| empty(at))? + 1;
    // Part of it is above or below, or beside: not whole.
    let boxed = |t: &str| t.chars().any(|c| ('─'..='╿').contains(&c) && c != '│') || t.matches('│').count() > 1;
    if (top + 1..keys).map(text).any(|t| t.contains("more lines") || t.trim_start().starts_with(['↑', '↓']) && t.trim_end().ends_with("more") || boxed(&t)) {
        return None;
    }
    let (heads, at) = heads(screen, top + 1..title - 1)?;
    let mut found: Vec<(usize, (usize, usize, Color, usize))> = (title..keys).filter_map(|at| Some((at, numbered(screen, at)?))).collect();
    let column = found.iter().map(|(_, row)| row.1).min()?;
    found.retain(|(_, row)| row.1 == column);
    if found.iter().enumerate().any(|(k, (_, row))| row.0 != k + 1) {
        return None;
    }
    let first = found[0].0;
    // Before they go: the names of the questions, with what was answered.
    if at == heads.len() && !heads.is_empty() {
        let said: Vec<String> = (title..first).map(text).filter(|t| !t.trim().is_empty()).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        return (text(first).ends_with("Submit answers")).then_some(Asks::Review(said));
    }
    // One of more than a row has a bar before each.
    let asked: Vec<String> = (title..first).map(text).map(|t| t.strip_prefix("  │").map_or(t.clone(), |t| format!("   {t}"))).collect();
    // The row for one's own words has a box where the others have: a name
    // may begin as one does.
    let boxes = |&(row, (_, _, _, words)): &(usize, (usize, usize, Color, usize))| {
        let at = |cell: usize| screen.line(row).get(cell).map(|c| screen.text(c)).unwrap_or_default();
        (at(words) == "[" && at(words + 2) == "]").then(|| !at(words + 1).trim().is_empty())
    };
    let many = found.last().and_then(boxes).is_some();
    let mut question = Question { heads, at, title: lines(&asked, cols), many, ..Question::default() };
    for (k, found_at) in found.iter().enumerate() {
        let &(begins, (number, _, color, words)) = found_at;
        let until = found.get(k + 1).map_or(keys, |next| next.0);
        if text(begins).trim_start().starts_with(['❯', '>']) {
            question.cursor = Some(number);
        }
        let ticked = if many { Some(boxes(found_at)?) } else { None };
        let words = if many { words + 4 } else { words };
        let mut choice = Choice { on: ticked == Some(true), ..Choice::default() };
        let (mut name, mut about) = (Vec::new(), Vec::new());
        for at in (begins..until).take_while(|&at| at == begins || !empty(at)) {
            let shown: Vec<(usize, &Cell)> = cells(screen, at).into_iter().filter(|(column, _)| at > begins || *column >= words).collect();
            if at > begins && shown.first().is_some_and(|(column, _)| *column < words) {
                break;
            }
            let quiet = |c: &Cell| c.style.attrs.contains(Attrs::DIM) || (c.style.fg == color && color != Color::DEFAULT);
            let said = " ".repeat(words) + &row(screen, at, words).0;
            if shown.iter().all(|(_, c)| quiet(c)) { about.push(said) } else { name.push(said) }
        }
        choice.name = lines(&name, cols);
        // A line end in it is drawn as a sign for what can't be.
        choice.about = lines(&about, cols).replace('\u{fffd}', "\n");
        question.choices.push(choice);
    }
    question.own = question.choices.pop()?;
    let goes = many.then(|| (found.last().map_or(first, |f| f.0)..keys).rev().find(|&at| !empty(at)).map(text)).flatten();
    if question.title.is_empty() || question.choices.is_empty() || question.choices.iter().any(|c| c.name.is_empty()) || goes.is_some_and(|t| !matches!(t.trim_start_matches(['❯', '>', ' ']), "Next" | "Submit")) {
        return None;
    }
    Some(Asks::Question(question))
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
        rows.extend(["", "❯ "]);
        let above = screen(80, &rows);
        assert!(asks(&above).is_none() && !stands(&above));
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
        assert!(!Asks::Question(wide.clone()).same(&Asks::Question(Question { at: 2, ..wide })));
        // Shown in part, it is not read; but it stands there.
        rows[6] = "    \x1b[2;37m↓ 1 more";
        let part = screen(80, &rows);
        assert!(asks(&part).is_none() && stands(&part));
        let long = screen(80, &["  about a day: which database?", &one, &two, &own, "", "\x1b[93m ↑ 8 more lines", &keys]);
        assert!(asks(&long).is_none() && stands(&long));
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
        assert_eq!(asks(&screen(80, &rows)), Some(Asks::Review(vec!["Database: PostgreSQL".into(), "Checks: Not answered".into()])));
    }
}
