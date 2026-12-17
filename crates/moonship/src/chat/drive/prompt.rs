//! What Claude Code's own program shows in a Terminal, read off its screen
//! as Claude Code 2.1.350 draws it: the line a message is typed on, between
//! two rules, and the numbered answers of what it asks.
use vt::{Attrs, Screen};

/// The line a message is typed on.
#[derive(Debug, PartialEq)]
pub struct Prompt {
    /// What is typed there; empty when it shows only its dim suggestion.
    pub draft: String,
    /// Words typed earlier are put aside already (Ctrl+S).
    pub stashed: bool,
}

/// What Claude Code asks, with its numbered answers.
#[derive(Debug, PartialEq, Clone)]
pub struct Menu {
    pub question: String,
    /// Each answer's number and words; `None` where they may go on past
    /// what the screen shows.
    pub answers: Vec<(u32, Option<String>)>,
    /// What the dialog shows above its question, from its upper rule, with
    /// its line breaks: `None` unless the screen shows all of it.
    pub body: Option<String>,
    /// The command of a dialog that asks for one alone, and what else the
    /// dialog says about it.
    pub command: Option<(String, String)>,
}

impl Menu {
    /// The same ask, however the Terminal's width wraps it.
    pub fn same(&self, other: &Menu) -> bool {
        // A word longer than a row is broken, too.
        let plain = |words: &str| words.split_whitespace().collect::<String>();
        let told = |menu: &Menu| (plain(&menu.question), menu.answers.iter().map(|(n, words)| (*n, words.as_deref().map(plain))).collect::<Vec<_>>(), menu.body.as_deref().map(plain));
        told(self) == told(other)
    }
}

/// A row that tells the dialog shows only part of what it holds.
fn folded(text: &str) -> bool {
    text.contains("more lines") || text.contains("ctrl+o to expand") || (text.contains("… +") && text.contains(" lines"))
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

/// The line a message is typed on, if the screen shows it: `❯` between two
/// rules, at the bottom. A picker, a pager or a question has none.
pub fn prompt(screen: &Screen) -> Option<Prompt> {
    let rows = screen.size().1 as usize;
    let below = (0..rows).rev().find(|&at| rule(screen, at))?;
    let above = (below.saturating_sub(24)..below).rev().find(|&at| rule(screen, at) || named(screen, at))?;
    // Older versions draw `>` where `❯` stands.
    if above + 1 >= below || !row(screen, above + 1, 0).0.starts_with(['❯', '>']) {
        return None;
    }
    let draft: Vec<String> = (above + 1..below).map(|at| row(screen, at, 2).1.trim().to_owned()).filter(|t| !t.is_empty()).collect();
    let stashed = above > 0 && row(screen, above - 1, 0).0.contains("draft stashed");
    Some(Prompt { draft: draft.join("\n"), stashed })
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
    // The dialog from its upper rule down: whole unless it is folded or
    // goes on above the screen.
    let top = (0..asks).rev().find(|&at| rule(screen, at));
    let after = (at..rows).take_while(|&k| !row(screen, k, 0).0.contains("esc to cancel")).any(|k| folded(&row(screen, k, 0).0));
    let whole = top.filter(|&top| !after && !(top + 1..asks).any(|k| folded(&row(screen, k, 0).0)));
    let command = whole.and_then(|top| command(&(top + 1..asks).map(|k| row(screen, k, 0).0).collect::<Vec<_>>(), cols));
    let body = whole.map(|top| {
        let lines: Vec<String> = (top + 1..asks)
            .map(|k| row(screen, k, 0).0)
            .filter(|t| !t.trim_start().starts_with('╌'))
            .map(|t| {
                let t = t.strip_prefix(' ').unwrap_or(&t).to_owned();
                // A command is drawn in a box: its words after the bar.
                t.strip_prefix("│ ").map_or(t.clone(), str::to_owned)
            })
            .collect();
        lines.join("\n").trim_matches('\n').to_owned()
    });
    Some(Menu { question, answers, body, command })
}

/// The command in a dialog of exactly this form: its name, what Claude says
/// it is for, and the command between two dashed rows. What stands beside
/// the command goes with it, as a warning does. `None` for any other, which
/// is shown as it is.
fn command(rows: &[String], cols: usize) -> Option<(String, String)> {
    let dashes = |t: &String| t.trim_start().starts_with('╌');
    let named = rows.iter().position(|t| !t.trim().is_empty())?;
    if rows[named].trim() != "Bash command" {
        return None;
    }
    let open = rows.iter().position(dashes)?;
    let close = rows.iter().rposition(dashes)?;
    let inside: Vec<&str> = rows.get(open + 1..close)?.iter().map(|t| t.strip_prefix(' ').unwrap_or(t)).collect();
    // Some are drawn behind a bar, all their rows; others are not.
    let barred: Option<Vec<&str>> = inside.iter().map(|t| t.strip_prefix('│').map(|t| t.strip_prefix(' ').unwrap_or(t))).collect();
    let lines = barred.unwrap_or(inside);
    if lines.iter().all(|t| t.trim().is_empty()) || lines.iter().any(|t| t.starts_with('│')) {
        return None;
    }
    // Said in sentences: where the screen broke one, it goes on.
    let about: Vec<String> = [&rows[named + 1..open], &rows[close + 1..]]
        .iter()
        .flat_map(|said| said.split(|t| t.trim().is_empty()))
        .filter(|said| !said.is_empty())
        .map(|said| joined(said.iter().map(String::as_str), cols))
        .collect();
    Some((lines.join("\n"), about.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(rows: &[&str]) -> Screen {
        let mut screen = Screen::new(80, 24);
        let start = 24 - rows.len();
        for (k, line) in rows.iter().enumerate() {
            screen.feed(format!("\x1b[{};1H{line}\x1b[0m", start + k + 1).as_bytes());
        }
        screen
    }

    const RULE: &str = "────────────────────────────────────────────────────────────────────────────────";

    #[test]
    fn the_prompt_is_found_between_its_rules_its_dim_suggestion_is_no_draft() {
        let rule = format!("\x1b[37m{RULE}");
        let empty = screen(&["\x1b[2m◐ medium · /effort", &rule, "❯ \x1b[2mTry \"refactor <filepath>\"", &rule, "  ⏸ manual mode on"]);
        assert_eq!(prompt(&empty), Some(Prompt { draft: String::new(), stashed: false }));
        let draft = screen(&["\x1b[2m◐ medium · /effort", &rule, "❯ half a thought", &rule, "  ⏸ manual mode on"]);
        assert_eq!(prompt(&draft), Some(Prompt { draft: "half a thought".into(), stashed: false }));
        let stashed = screen(&["\x1b[2m◐ medium · /effort · draft stashed", &rule, "❯ said again", &rule, "  ⏸ manual mode on"]);
        assert_eq!(prompt(&stashed), Some(Prompt { draft: "said again".into(), stashed: true }));
        // While it works the sign is dim; what is typed is not.
        let working = screen(&[&rule, "\x1b[2m❯\u{a0}\x1b[0m[Pasted text #1 +60 lines]", &rule]);
        assert_eq!(prompt(&working).map(|p| p.draft), Some("[Pasted text #1 +60 lines]".into()));
        // A picker has none.
        let picker = screen(&["  Select model", "    1.  Default (recommended)", "  ❯ 5.  Haiku 5.5 ✔", "  ↑/↓ to navigate · enter to save · esc to cancel"]);
        assert_eq!(prompt(&picker), None);
    }

    #[test]
    fn a_session_s_name_stands_in_the_rule_over_its_prompt_and_under_an_approval() {
        let below = format!("\x1b[37m{RULE}");
        let named = |name: &str, cells: usize| format!("\x1b[37m{} \x1b[36m{name}\x1b[37m ─", "─".repeat(77 - cells));
        // Letters may be two cells wide; a long name leaves nothing of the rule.
        let long = format!(" \x1b[36m{}…\x1b[37m ─", "n".repeat(76));
        for upper in [named("Alpha", 5), named("Ay planı (Branch)", 17), named("日本語", 6), long] {
            let read = prompt(&screen(&[&upper, "❯ half a thought", "  and its rest", &below, "  ⏸ manual mode on"]));
            assert_eq!(read, Some(Prompt { draft: "half a thought\nand its rest".into(), stashed: false }), "{upper}");
        }
        let stashed = screen(&["\x1b[2m◐ medium · /effort · draft stashed", &named("Alpha", 5), "❯ ", &below]);
        assert_eq!(prompt(&stashed), Some(Prompt { draft: String::new(), stashed: true }));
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
        assert!(super::menu(&screen(&auto)).unwrap().same(&wide), "a word broken is the same one");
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
        assert!(super::menu(&screen(&wrapped)).unwrap().same(&menu));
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
