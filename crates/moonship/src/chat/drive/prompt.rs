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
}

/// A row's text, and its text without what is drawn dim.
fn row(screen: &Screen, at: usize, from: usize) -> (String, String) {
    let (mut all, mut bright) = (String::new(), String::new());
    for cell in screen.line(at).iter().skip(from) {
        let text = screen.text(cell);
        let text = if text.is_empty() { " " } else { text };
        all.push_str(text);
        bright.push_str(if cell.style.attrs.contains(Attrs::DIM) { " " } else { text });
    }
    (all.trim_end().to_owned(), bright.trim_end().to_owned())
}

fn rule(screen: &Screen, at: usize) -> bool {
    let (text, _) = row(screen, at, 0);
    text.chars().count() + 1 >= screen.size().0 as usize && text.chars().all(|c| c == '─')
}

/// The line a message is typed on, if the screen shows it: `❯` between two
/// rules, at the bottom. A picker, a pager or a question has none.
pub fn prompt(screen: &Screen) -> Option<Prompt> {
    let rows = screen.size().1 as usize;
    let below = (0..rows).rev().find(|&at| rule(screen, at))?;
    let above = (below.saturating_sub(24)..below).rev().find(|&at| rule(screen, at))?;
    if above + 1 >= below || !row(screen, above + 1, 0).0.starts_with('❯') {
        return None;
    }
    let draft: Vec<String> = (above + 1..below).map(|at| row(screen, at, 2).1.trim().to_owned()).filter(|t| !t.is_empty()).collect();
    let stashed = above > 0 && row(screen, above - 1, 0).0.contains("draft stashed");
    Some(Prompt { draft: draft.join("\n"), stashed })
}

/// An answer's row: its number and the column its words begin at.
fn answer(text: &str) -> Option<(u32, usize)> {
    let rest = text.trim_start();
    let rest = rest.strip_prefix('❯').map_or(rest, str::trim_start);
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
    let question = (0..first).rev().map(|at| row(screen, at, 0).0).find(|t| !t.trim().is_empty())?.trim().to_owned();
    let mut answers: Vec<(u32, Option<String>)> = Vec::new();
    let mut at = first;
    while at < rows {
        let (text, _) = row(screen, at, 0);
        let Some((number, column)) = answer(&text) else { break };
        let mut words = text.chars().skip(column).collect::<String>().trim().to_owned();
        at += 1;
        // Its words go on in the rows below that begin further in, until
        // one drawn dim tells about it.
        let mut about = false;
        while at < rows {
            let (more, bright) = row(screen, at, 0);
            let indent = more.chars().take_while(|c| *c == ' ').count();
            if answer(&more).is_some() || more.trim().is_empty() || indent < column {
                break;
            }
            about |= bright.trim().is_empty();
            if !about {
                words = format!("{words} {}", more.trim());
            }
            at += 1;
        }
        // The last row of the screen may cut them.
        let whole = at < rows;
        answers.push((number, whole.then_some(words)));
    }
    (!answers.is_empty()).then_some(Menu { question, answers })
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
        // A question's answers tell about themselves in dim rows.
        let question = super::menu(&screen(&["  Do you like tea or coffee?", "  \x1b[34m❯\x1b[0m \x1b[2m1.\x1b[0m Tea", "       \x1b[2mYou prefer tea.", "    \x1b[2m2.\x1b[0m Coffee", "    \x1b[2m3. \x1b[0mType something else", "", "  \x1b[2m↑/↓ to navigate"])).unwrap();
        assert_eq!(question.answers, vec![(1, Some("Tea".into())), (2, Some("Coffee".into())), (3, Some("Type something else".into()))]);
    }
}
