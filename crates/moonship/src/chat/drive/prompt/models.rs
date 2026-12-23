//! Claude Code's list of models (`/model`), read off its screen as 2.1.357
//! draws it: a row for each, with the one in force ticked, and under them
//! how hard the one the cursor is on thinks. One key takes both for this
//! conversation alone; Return would make them the person's default.
use super::{answer, joined, prompt, row};
use vt::Screen;

/// What the list shows.
#[derive(Debug, Clone, PartialEq)]
pub struct List {
    /// The rows it shows, by the names on them: a long list shows a part.
    pub names: Vec<String>,
    /// The row the cursor is on.
    pub at: usize,
    /// How hard that model thinks, where the list changes it.
    pub effort: Option<String>,
    /// The key that takes them for this conversation alone.
    pub once: Option<char>,
}

/// How hard a model thinks, by the word Claude Code draws, as it takes it
/// (`--effort`): none for a word that is no level.
pub fn level(word: &str) -> Option<String> {
    let word: String = word.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    let word = if word == "extrahigh" { "xhigh" } else { &word };
    LEVELS.contains(&word).then(|| word.to_owned())
}

/// The levels, in their order: Right goes on to the next.
pub const LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// The list, if the screen shows it whole: its title over the rows, and
/// what its keys do under them.
pub fn list(screen: &Screen) -> Option<List> {
    let (cols, rows) = (screen.size().0 as usize, screen.size().1 as usize);
    let title = (0..rows).rev().find(|&at| row(screen, at, 0).0.trim() == "Select model")?;
    if prompt(screen).is_some() {
        return None;
    }
    // What the keys do: the last words of all.
    let last = (title + 1..rows).rev().find(|&at| !row(screen, at, 0).0.trim().is_empty())?;
    let keys = (title + 1..=last).rev().take_while(|&at| !row(screen, at, 0).0.trim().is_empty()).last()?;
    let said = |from: usize, to: usize| joined((from..=to).map(|at| row(screen, at, 0).0).collect::<Vec<_>>().iter().map(String::as_str), cols);
    let does = said(keys, last);
    if !does.contains("esc to cancel") {
        return None;
    }
    let once = does.split(" to use this session only").next().filter(|before| before.len() < does.len()).and_then(|before| before.rsplit(' ').next()).and_then(|key| {
        let mut key = key.chars();
        key.next().filter(|_| key.next().is_none())
    });
    // The row above, and the column its name begins at.
    let (mut names, mut cursor, mut under): (Vec<String>, Option<usize>, Option<(usize, usize)>) = (Vec::new(), None, None);
    for at in title + 1..keys {
        let text = row(screen, at, 0).0;
        let bare = text.trim_start();
        let more = bare.trim_start_matches(['❯', ' ']).strip_prefix('▸').map(|name| text.chars().count() - name.trim_start().chars().count());
        if let Some(column) = answer(&text).map(|(_, column)| column).or(more) {
            if bare.starts_with('❯') {
                cursor = Some(names.len());
            }
            names.push(name(&text, column));
            under = Some((at, column));
        } else if let Some((_, column)) = under.filter(|(above, _)| above + 1 == at && !bare.is_empty()) {
            // A name the Terminal has no room for goes on in the next row.
            let more = name(&text, column);
            if let Some(name) = names.last_mut().filter(|_| !more.is_empty()) {
                *name = format!("{name} {more}");
            }
            under = Some((at, column));
        }
    }
    let about = said(under?.0 + 1, keys - 1);
    let effort = about.split(" effort").next().filter(|_| about.contains("to adjust")).and_then(|before| {
        // The word comes after its sign, and may be two. What the model
        // costs may stand before that.
        before.rsplit(|c: char| !c.is_alphanumeric() && c != ' ').next().and_then(level)
    });
    Some(List { names, at: cursor?, effort, once })
}

/// What stands of a name in the row `text`, whose names begin at `column`.
/// What is said about the model comes two columns after it or more: dim in
/// some themes, and in others gray.
fn name(text: &str, column: usize) -> String {
    let from: String = text.chars().skip(column).collect();
    from.split("  ").next().unwrap_or_default().trim_end_matches(['✔', ' ']).to_owned()
}

/// Whether Claude Code asks once more before it takes what was chosen: Yes
/// is what Return answers.
pub fn asks_again(screen: &Screen) -> bool {
    let title = |at: usize| row(screen, at, 0).0;
    prompt(screen).is_none() && (0..screen.size().1 as usize).any(|at| ["Switch model?", "Change effort level?"].iter().any(|asks| title(at).trim_start().starts_with(asks)))
}

/// Whether the last `/model` over the prompt ended with nothing chosen.
pub fn kept(screen: &Screen) -> bool {
    let rows: Vec<String> = (0..screen.size().1 as usize).map(|at| row(screen, at, 0).0).collect();
    rows.iter().rposition(|row| row.trim_end() == "❯ /model").is_some_and(|at| rows[at + 1..].iter().find(|row| !row.trim().is_empty()).is_some_and(|row| row.contains("Kept model as")))
}

#[cfg(test)]
mod tests {
    use super::super::tests::screen;
    use super::*;

    /// As Claude Code 2.1.350 drew it in 80 columns, its colours with it.
    const LIST: [&str; 14] = [
        "▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔ \x1b[2mstop hook problem · ctrl+o to see\x1b[0m ▔",
        "  \x1b[1mSelect model",
        "  \x1b[2;37mYour pick is the default for new sessions. For other models, use --model.",
        "",
        "    \x1b[2;37m1.  \x1b[0mDefault (recommended)  \x1b[2;37mOpus 5.5 · For complex work and everyday tasks",
        "    \x1b[2;37m2.  \x1b[0mOpus 5.5               \x1b[2;37mFor complex work and everyday tasks",
        "    \x1b[2;37m3.  \x1b[0;91mFable 5.2\x1b[0m              \x1b[2;37mFor your toughest challenges",
        "    \x1b[2;37m4.  \x1b[0mSonnet 5.5             \x1b[2;37mMost efficient for simpler tasks",
        "  \x1b[94m❯\x1b[0m \x1b[2;37m5.  \x1b[0;92mHaiku 5.5 ✔\x1b[0m            \x1b[2;37mFastest for quick answers",
        "    \x1b[2;37m▸   \x1b[0mMore models\x1b[2;37m ",
        "",
        "  \x1b[91m◐\x1b[0;2;37m Medium effort (default) ←/→ to adjust",
        "",
        "  \x1b[2;37m↑/↓ to navigate · s to use this session only · enter to save · esc to cancel",
    ];

    #[test]
    fn the_list_of_models_is_read_by_its_names_its_cursor_and_the_key_for_this_conversation_alone() {
        let names = ["Default (recommended)", "Opus 5.5", "Fable 5.2", "Sonnet 5.5", "Haiku 5.5", "More models"].map(str::to_owned).to_vec();
        let whole = List { names: names.clone(), at: 4, effort: Some("medium".into()), once: Some('s') };
        assert_eq!(list(&screen(&LIST)), Some(whole.clone()));
        // A model that takes no level, and one whose word is two.
        let with = |at: usize, line: &str| {
            let mut rows = LIST.to_vec();
            rows[at] = line;
            list(&screen(&rows))
        };
        assert_eq!(with(11, "  \x1b[2mEffort not supported for Haiku 5.5"), Some(List { effort: None, ..whole.clone() }));
        assert_eq!(with(11, "  ◉ Extra high effort ←/→ to adjust").unwrap().effort.as_deref(), Some("xhigh"));
        // Another key, one of two, none: a version of before.
        assert_eq!(with(13, "  ↑/↓ to navigate · t to use this session only · enter to save · esc to cancel").unwrap().once, Some('t'));
        assert_eq!(with(13, "  ctrl+t to use this session only · enter to save · esc to cancel").unwrap().once, None);
        assert_eq!(with(13, "  ↑/↓ to navigate · enter to save · esc to cancel").unwrap().once, None);
        // Still being drawn, or another list.
        assert_eq!(list(&screen(&LIST[..11])), None);
        assert_eq!(with(1, "  Select output style"), None);
        assert_eq!(with(8, "    5.  Haiku 5.5 ✔            Fastest for quick answers"), None);
    }

    /// As 2.1.357 draws it in the theme most people have, for an account that
    /// pays by use: what is said about a model is gray and not dim, begins
    /// with the model's name, and goes on in the next row.
    #[test]
    fn what_is_said_about_a_model_is_no_part_of_its_name_whatever_its_colour() {
        let gray = "\x1b[38;2;168;168;168m";
        let row = |sign: &str, n: u32, name: &str, about: &str| format!("  {sign} {gray}{n}. \x1b[39m{name:<25}\x1b[38;2;215;119;87m{about}{gray} · $4/$20 per Mtok");
        let more = format!("                                {gray}($0.50/$2.50 for prompts over 100k)");
        let foot = [format!("  \x1b[38;2;215;119;87m◐{gray} Medium effort (default) ←/→ to adjust"), format!("  {gray}↑/↓ to navigate · s to use this session only · enter to save · esc to cancel")];
        let rows = [row(" ", 1, "Default (recommended) ✔", "Use the default model"), more.clone(), row(" ", 2, "Opus", "Opus 5.6"), row("❯", 3, "Haiku", "Haiku 5.5"), more];
        let mut all = vec!["  Select model", ""];
        all.extend(rows.iter().map(String::as_str));
        all.extend(["", foot[0].as_str(), "", foot[1].as_str()]);
        let read = List { names: ["Default (recommended)", "Opus", "Haiku"].map(str::to_owned).to_vec(), at: 2, effort: Some("medium".into()), once: Some('s') };
        assert_eq!(list(&screen(&all)), Some(read.clone()));
        // With no room beside the names the price stands under them all.
        let costs = format!("  {gray}$0.10/$0.50 per Mtok");
        let narrow = ["  Select model", "", "    1. Default           ✔  Use the default", "       (recommended)        model", "    2. Opus                 Opus 5.6", "  ❯ 3. Haiku                Haiku 5.5", "", &costs, "", &foot[0], "", &foot[1]];
        assert_eq!(list(&screen(&narrow)), Some(read));
    }

    #[test]
    fn a_narrow_terminal_breaks_the_list_and_it_reads_the_same() {
        let mut narrow = Screen::new(40, 30);
        let rows = [
            "  Select model", "  \x1b[2mYour pick is the default for new", "  \x1b[2msessions.", "",
            "  ❯ \x1b[2m1.  \x1b[0mDefault          \x1b[2mOpus 5.5 · For", "        (recommended) ✔  \x1b[2mcomplex work",
            "    \x1b[2m2.  \x1b[0mFable 5.2        \x1b[2mFor your", "                         \x1b[2mtoughest", "",
            "  ◐ \x1b[2mMedium effort (default) ←/→ to", "  \x1b[2madjust", "",
            "  \x1b[2m↑/↓ to navigate · s to use this", "  \x1b[2msession only · enter to save · esc to", "  \x1b[2mcancel",
        ];
        for (k, line) in rows.iter().enumerate() {
            narrow.feed(format!("\x1b[{};1H{line}\x1b[0m", k + 1).as_bytes());
        }
        assert_eq!(list(&narrow), Some(List { names: vec!["Default (recommended)".into(), "Fable 5.2".into()], at: 0, effort: Some("medium".into()), once: Some('s') }));
    }

    #[test]
    fn a_second_question_and_a_list_left_with_nothing_chosen_are_known() {
        let rule = "─".repeat(80);
        assert!(asks_again(&screen(&["  Switch model?", "  Your next message will be read whole again.", "  ❯ 1. Yes", "    2. No"])));
        assert!(!asks_again(&screen(&LIST)) && !asks_again(&screen(&["⏺ Switch model? you asked.", &rule, "❯ ", &rule])));
        let after = |said: &str| kept(&screen(&["❯ /model", "  ⎿  Set model to Opus 5.5", "", "❯ /model", said, "", &rule, "❯ ", &rule]));
        assert!(after("  ⎿  Kept model as Haiku 5.5") && !after("  ⎿  Set model to Haiku 5.5"));
    }
}
