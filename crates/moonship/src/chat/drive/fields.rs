//! Whether words stand unsent in the field of an agent's own program, read off
//! its screen: what one that goes to sleep would lose. Whether an answer runs,
//! of a program that tells nobody. And what it says beside its field of how it
//! works, where it does not keep that with its conversation: what it is told
//! as it wakes.
//!
//! Antigravity's as 1.6.4 draws it, OpenCode's as 2.6.7 does. The others' are
//! read where their chats type.
use super::prompt::{self, row, rule};
use super::{codex, pi};
use crate::agents::Agent;
use vt::Screen;

/// Whether something is typed, or put aside, and not sent. None where the
/// field is not there, as while a list or a question stands in its place, or
/// nobody can be sure whose words stand in it.
pub fn typed(screen: &Screen, agent: Agent) -> Option<bool> {
    match agent {
        Agent::Claude => {
            let prompt = prompt::prompt(screen)?;
            let any = prompt.stashed || !prompt.draft.is_empty();
            (prompt.sure || prompt.stashed).then_some(any)
        }
        Agent::Codex => codex::joined::field_typed(screen),
        Agent::Pi => pi::follow::field_typed(screen),
        Agent::Antigravity => antigravity(screen),
        Agent::OpenCode => opencode(screen).map(|(typed, _)| typed),
        Agent::Acp(_) => None,
    }
}

/// The words that stand unsent there, each row of the screen on a line of its
/// own: enough to know them by. Empty where there are none, or where nobody can
/// tell.
pub fn words(screen: &Screen, agent: Agent) -> String {
    if typed(screen, agent) != Some(true) {
        return String::new();
    }
    let rows = |rows: std::ops::Range<usize>, from: usize| rows.map(|at| row(screen, at, from).0.trim().to_owned()).filter(|row| !row.is_empty()).collect::<Vec<_>>().join("\n");
    match agent {
        Agent::Claude => prompt::prompt(screen).map(|prompt| prompt.draft).unwrap_or_default(),
        Agent::Codex => codex::joined::field_words(screen),
        Agent::Pi => pi::follow::editor(screen).map(|draft| draft.trim().to_owned()).unwrap_or_default(),
        Agent::Antigravity => ruled(screen).map(|(above, below)| rows(above + 1..below, 1)).unwrap_or_default(),
        Agent::OpenCode => framed(screen).map(|frame| rows(frame.top..frame.foot.saturating_sub(2), frame.left + 1)).unwrap_or_default(),
        Agent::Acp(_) => String::new(),
    }
}

/// Whether the field itself is there, and not a list or a question in its
/// place. Nothing is known of the field of an agent that speaks ACP: it is
/// taken to be there.
pub fn stands(screen: &Screen, agent: Agent) -> bool {
    match agent {
        Agent::Claude => prompt::prompt(screen).is_some(),
        Agent::Acp(_) => true,
        _ => typed(screen, agent).is_some(),
    }
}

/// The first row of the field on the screen that `agent` left behind: what it
/// draws below that is of the field, too. None where it left none.
pub fn begins(screen: &Screen, agent: Agent) -> Option<usize> {
    match agent {
        Agent::Claude => prompt::field_begins(screen),
        Agent::Codex => codex::joined::field_begins(screen),
        Agent::Pi => pi::follow::field_begins(screen),
        Agent::Antigravity => ruled(screen).map(|(above, _)| above),
        Agent::OpenCode => framed(screen).map(|frame| frame.top),
        Agent::Acp(_) => None,
    }
}

/// The row of the answer that is chosen by now in a list on the `screen`,
/// which its program asks the person to choose from: a numbered one with a
/// sign before it, the one before or after it in the same column, or in Pi's,
/// which has no numbers, its arrow beside a row without one.
pub fn chosen(screen: &Screen, agent: Option<Agent>) -> Option<usize> {
    let rows = screen.rows();
    let numbered = |text: &str| {
        let inner = text.trim_start_matches([' ', '│', '┃']);
        let rest = inner.trim_start_matches(['❯', '›', '>']).trim_start();
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        let number: u32 = rest[..digits].parse().ok()?;
        rest[digits..].starts_with(". ").then(|| (number, text.chars().count() - rest.chars().count(), inner.starts_with(['❯', '›', '>'])))
    };
    // What an answer says further stands under it, further in.
    let next = |at: usize, column: usize, on: bool| {
        let further = |row: &&String| row.trim().is_empty() || row.chars().take(column + 1).all(char::is_whitespace);
        if on { rows[at + 1..].iter().find(|row| !further(row)) } else { rows[..at].iter().rev().find(|row| !further(row)) }
    };
    (0..rows.len()).rev().find(|&at| {
        if let Some((number, column, true)) = numbered(&rows[at]) {
            return [(true, number + 1), (false, number.saturating_sub(1))]
                .iter()
                .any(|&(on, beside)| next(at, column, on).and_then(|row| numbered(row)).is_some_and(|(n, c, sign)| (n, c, sign) == (beside, column, false)));
        }
        let Some(after) = (agent == Some(Agent::Pi)).then(|| rows[at].strip_prefix("→ ")).flatten() else { return false };
        let answer = |row: Option<&String>| row.is_some_and(|row| row.starts_with("  ") && !row[2..].starts_with(' ') && !row[2..].is_empty());
        !after.starts_with(' ') && !after.is_empty() && (answer(rows.get(at + 1)) || answer(at.checked_sub(1).and_then(|at| rows.get(at))))
    })
}

/// Whether an answer runs, as far as the screen shows it: of an old program,
/// or one that something keeps from telling its Status.
pub fn busy(screen: &Screen, agent: Agent) -> bool {
    let rows: Vec<String> = (0..screen.size().1 as usize).map(|at| row(screen, at, 0).0.trim().to_owned()).collect();
    // How it is stopped, which a narrow Terminal breaks over two rows.
    let stops = |keys: &str| rows.join(" ").contains(keys);
    // What turns before `Working...`, in a row of its own or in Pi's rule.
    let turns = || rows.iter().any(|row| row.trim_start_matches(['─', ' ']).starts_with(|sign| ('\u{2801}'..='\u{28ff}').contains(&sign)));
    match agent {
        Agent::Claude => stops("esc to interrupt") || prompt::prompt(screen).is_some_and(|prompt| prompt.works),
        Agent::Antigravity => turns() || antigravity(screen).is_some() && stops("esc to cancel"),
        Agent::Codex | Agent::Pi | Agent::OpenCode | Agent::Acp(_) => turns() || stops("esc to interrupt"),
    }
}

/// How an agent works now, as far as its screen tells.
#[derive(Debug, Default, PartialEq)]
pub struct Works {
    /// The words that have it work so, of what it forgets with its program.
    pub words: Vec<String>,
    /// Whether what it may do unasked is told: by one of them, or none where
    /// it asks.
    pub rights: bool,
}

/// The same of `agent`, off its `screen`: Claude Code's effort and mode, all of
/// Antigravity's, and whether OpenCode asks.
pub fn works(screen: &Screen, agent: Agent) -> Works {
    let word = |name: &str, value: Option<String>| value.map(|value| [name.to_owned(), value]).into_iter().flatten();
    match agent {
        Agent::Claude => {
            let mode = prompt::access(screen).map(str::to_owned);
            Works { rights: mode.is_some(), words: word("--effort", prompt::effort(screen)).chain(word("--permission-mode", mode)).collect() }
        }
        Agent::Antigravity => {
            let words = beside(screen);
            Works { rights: !words.is_empty(), words }
        }
        // `Build auto · Neon Lab`: its agent, and that it asks nothing.
        Agent::OpenCode => opencode(screen).map_or_else(Works::default, |(_, line)| {
            let auto = line.split(" · ").next().is_some_and(|agent| agent.ends_with(" auto"));
            Works { rights: true, words: auto.then(|| "--auto".to_owned()).into_iter().collect() }
        }),
        _ => Works::default(),
    }
}

/// The rows of `text` from `at` on, as they are drawn there.
fn shows(screen: &Screen, at: usize, from: usize) -> bool {
    !row(screen, at, from).0.trim().is_empty()
}

/// Antigravity's stands between two rules across the screen, `>` before its
/// first row, or `!` where that goes to the shell. A list of its tasks may
/// stand under it, closed by one more rule. Empty, it may show words of
/// Antigravity's own, and only then a hint stands at the foot.
fn antigravity(screen: &Screen) -> Option<bool> {
    let (above, below) = ruled(screen)?;
    let hint = (below + 1..screen.size().1 as usize).any(|at| row(screen, at, 0).0.starts_with("? for shortcuts"));
    let first = above + 1;
    Some(!hint && (shows(screen, first, 1) || (first + 1..below).any(|at| shows(screen, at, 0))))
}

/// Where those two rules stand.
fn ruled(screen: &Screen) -> Option<(usize, usize)> {
    let rules: Vec<usize> = (0..screen.size().1 as usize).filter(|&at| rule(screen, at)).collect();
    let around = rules.windows(2).rev().find(|two| two[0] + 1 < two[1] && row(screen, two[0] + 1, 0).0.starts_with(['>', '!']))?;
    Some((around[0], around[1]))
}

/// How it calls its modes, but the usual one, of which it says nothing.
const MODES: [&str; 3] = ["accept-edits", "auto", "plan"];

/// What Antigravity says at the right of its last row: `plan · Gemini 4 Carbon
/// · low`, and more behind it while it has tasks. A narrow Terminal may have
/// no room for it.
fn beside(screen: &Screen) -> Vec<String> {
    let (cols, rows) = (screen.size().0 as usize, screen.size().1 as usize);
    let last = (0..rows).rev().map(|at| row(screen, at, 0).0).find(|text| !text.is_empty()).unwrap_or_default();
    // At the right, and not what it says at the left.
    let Some(said) = last.rsplit("  ").next().map(str::trim).filter(|said| last.chars().count() + 1 >= cols && said.len() < last.len()) else { return Vec::new() };
    let mut parts = said.split(" · ").peekable();
    let mode = parts.next_if(|part| MODES.contains(part));
    let model = parts.next().filter(|model| model.starts_with(char::is_alphabetic));
    let effort = parts.next().and_then(|effort| match effort {
        "xhigh" => Some("XHigh".to_owned()),
        effort if prompt::models::LEVELS.contains(&effort) => Some(effort[..1].to_uppercase() + &effort[1..]),
        _ => None,
    });
    // One without levels is named by itself alone.
    let model = model.map(|model| effort.map_or_else(|| model.to_owned(), |effort| format!("{model} ({effort})")));
    let words = |name: &str, value: Option<String>| value.map(|value| vec![name.to_owned(), value]).unwrap_or_default();
    [words("--model", model), words("--mode", mode.map(str::to_owned))].concat()
}

/// OpenCode's has a bar at the left of every row, and ends in one across:
/// an empty row, the words, an empty row, and which agent and model has them,
/// which is told beside whether there are any. Something of its own may stand
/// at the right of it.
fn opencode(screen: &Screen) -> Option<(bool, String)> {
    let frame = framed(screen)?;
    let text = |at: usize| -> String { screen.line(at).iter().skip(frame.left + 1).take(frame.wide).map(|cell| screen.text(cell)).collect::<String>().trim().to_owned() };
    // Its last two are not the person's.
    let words: Vec<usize> = (frame.top..frame.foot.saturating_sub(2)).filter(|&at| !text(at).is_empty()).collect();
    Some((words.first().is_some_and(|&first| !text(first).starts_with(ASKS)), text(frame.foot - 1)))
}

/// Where it stands: from which row to that of the bar across, and how wide
/// that is behind the one at the left.
struct Frame {
    top: usize,
    foot: usize,
    left: usize,
    wide: usize,
}

fn framed(screen: &Screen) -> Option<Frame> {
    let cells = |at: usize| screen.line(at).iter().map(|cell| screen.text(cell)).collect::<Vec<_>>();
    let (foot, left, wide) = (0..screen.size().1 as usize).rev().find_map(|at| {
        let cells = cells(at);
        let left = cells.iter().position(|cell| *cell == "╹")?;
        let wide = cells[left + 1..].iter().take_while(|cell| **cell == "▀").count();
        (wide >= 8).then_some((at, left, wide))
    })?;
    let barred = (0..foot).rev().take_while(|&at| cells(at).get(left) == Some(&"┃")).count();
    (barred >= 4).then_some(Frame { top: foot - barred, foot, left, wide })
}

/// What it says in an empty one before the first message.
const ASKS: &str = "Ask anything… \"";

#[cfg(test)]
mod tests {
    use super::*;

    /// A screen as an agent's own program left it, kept as one that watches
    /// is given it.
    fn kept(name: &str) -> Screen {
        let bytes = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/chat/fields").join(name)).unwrap();
        let cols = name.rsplit('-').next().and_then(|cols| cols.parse().ok()).unwrap();
        let mut screen = Screen::new(cols, if cols > 120 { 50 } else { 40 });
        screen.feed(&bytes);
        screen
    }

    /// A list to choose from is told from everything else a program may show
    /// in the place of its field.
    #[test]
    fn a_list_to_choose_from_is_told_from_what_only_looks_like_one() {
        let on = |rows: &str, agent: Agent| {
            let mut screen = Screen::new(80, 24);
            screen.feed(rows.replace('\n', "\r\n").as_bytes());
            chosen(&screen, Some(agent))
        };
        for (rows, agent, at) in [
            ("Resume?\n\n❯ 1. Resume from summary (recommended)\n  2. Resume full session as-is", Agent::Claude, Some(2)),
            ("Which?\n  1. The first\n     as it was\n❯ 2. The second\n     anew\n  3. Neither", Agent::Claude, Some(3)),
            ("│ Do you want to go on?\n│ ❯ 1. Yes\n│   2. No", Agent::Claude, Some(1)),
            ("Implement this plan?\n\n› 1. Yes, implement this plan\n  2. No, stay in Plan mode", Agent::Codex, Some(2)),
            (" Allow bash?\n\n→ Yes\n  No", Agent::Pi, Some(2)),
            ("direnv: loading ~/Orbit/.envrc", Agent::Claude, None),
            ("→ Using node 24\n  as .nvmrc says", Agent::Claude, None),
            // What was written before, and a list in an answer.
            ("❯ Fix the build\n\n● Done.", Agent::Claude, None),
            ("› Two things\n\n  1. The first\n  2. The second", Agent::Codex, None),
            ("❯ 1. Only this", Agent::Claude, None),
        ] {
            assert_eq!(on(rows, agent), at, "{rows}");
        }
        assert!(chosen(&kept("agy-asks-120"), Some(Agent::Antigravity)).is_some());
        for name in ["agy-empty-120", "agy-typed-120", "claude-worked-120", "claude-works-120", "codex-worked-120", "opencode-rests-120", "pi-worked-120"] {
            assert_eq!(chosen(&kept(name), None), None, "{name}");
        }
    }

    #[test]
    fn what_is_typed_to_antigravity_is_told_from_its_own_words() {
        for (name, typed) in [
            ("agy-empty-120", Some(false)),
            ("agy-typed-120", Some(true)),
            ("agy-typed-44", Some(true)),
            ("agy-two-lines-120", Some(true)),
            ("agy-shell-120", Some(true)),
            ("agy-command-120", Some(true)),
            ("agy-accept-120", Some(false)),
            ("agy-accept-44", Some(false)),
            ("agy-accept-typed-120", Some(true)),
            ("agy-task-120", Some(false)),
            ("agy-task-typed-120", Some(true)),
            ("agy-light-accept-120", Some(false)),
            ("agy-dark-typed-120", Some(true)),
            ("agy-asks-120", None),
        ] {
            assert_eq!(super::typed(&kept(name), Agent::Antigravity), typed, "{name}");
        }
    }

    /// What is told of them is what was typed, and nothing of the program's own.
    #[test]
    fn the_words_that_stand_unsent_are_told_of_each_of_them() {
        for (agent, name) in [
            (Agent::Claude, "claude-worked-typed-44"),
            (Agent::Codex, "codex-worked-typed-44"),
            (Agent::Pi, "pi-worked-typed-44"),
            (Agent::Antigravity, "agy-typed-44"),
            (Agent::OpenCode, "opencode-typed-44"),
        ] {
            let words = super::words(&kept(name), agent);
            assert!(!words.is_empty() && !words.contains(['─', '┃', '›', '❯']), "{name}: {words}");
        }
        for (agent, name) in [(Agent::Claude, "claude-worked-120"), (Agent::Codex, "codex-worked-120"), (Agent::Pi, "pi-worked-120"), (Agent::Antigravity, "agy-empty-120"), (Agent::OpenCode, "opencode-rests-120")] {
            assert_eq!(super::words(&kept(name), agent), "", "{name}");
        }
    }

    /// Also on the screen as it lies once the program is gone, with the cursor
    /// under all of it. A question of its own has none.
    #[test]
    fn where_the_field_begins_that_an_agent_left_is_known() {
        for (agent, names, first) in [
            (Agent::Claude, &["claude-worked-120", "claude-worked-typed-44"][..], '─'),
            (Agent::Codex, &["codex-worked-120", "codex-worked-typed-44"], '─'),
            (Agent::Pi, &["pi-worked-120", "pi-worked-typed-44"], '─'),
            (Agent::Antigravity, &["agy-empty-120", "agy-typed-44", "agy-task-120"], '─'),
            (Agent::OpenCode, &["opencode-rests-120", "opencode-rests-44", "opencode-typed-44"], '┃'),
        ] {
            for name in names {
                let mut screen = kept(name);
                let at = begins(&screen, agent).unwrap_or_else(|| panic!("{name}"));
                screen.lay_down();
                assert_eq!(begins(&screen, agent), Some(at), "{name}");
                assert!(row(&screen, at, 0).0.trim_start().starts_with(first), "{name}: {}", screen.rows().join("\n"));
                assert!(at > 0 && !row(&screen, at - 1, 0).0.trim_start().starts_with(first), "{name}: {}", screen.rows().join("\n"));
            }
        }
        assert_eq!(begins(&kept("agy-asks-120"), Agent::Antigravity), None);
    }

    /// Each as it draws while an answer runs and once that is over, in a wide
    /// Terminal and a narrow one: words typed meanwhile take the hint away that
    /// tells it, in some.
    #[test]
    fn an_answer_that_runs_is_read_off_the_screen_of_each_of_them() {
        for (agent, name) in [(Agent::Claude, "claude"), (Agent::Codex, "codex"), (Agent::Pi, "pi"), (Agent::Antigravity, "agy")] {
            for (now, typed) in [("works-120", false), ("works-44", false), ("works-typed-44", true)] {
                let screen = kept(&format!("{name}-{now}"));
                assert_eq!((busy(&screen, agent), super::typed(&screen, agent)), (true, Some(typed)), "{name}-{now}");
            }
        }
        assert!(busy(&kept("claude-works-typed-120"), Agent::Claude));
        for (agent, name, typed) in [
            (Agent::Claude, "claude-worked-120", false),
            (Agent::Claude, "claude-worked-typed-44", true),
            (Agent::Codex, "codex-worked-120", false),
            (Agent::Codex, "codex-worked-typed-44", true),
            (Agent::Pi, "pi-worked-120", false),
            (Agent::Pi, "pi-worked-typed-44", true),
            (Agent::Antigravity, "agy-empty-120", false),
            (Agent::Antigravity, "agy-typed-44", true),
            (Agent::Antigravity, "agy-task-120", false),
        ] {
            let screen = kept(name);
            assert_eq!((busy(&screen, agent), super::typed(&screen, agent)), (false, Some(typed)), "{name}");
        }
    }

    #[test]
    fn how_antigravity_works_now_is_read_beside_its_field() {
        let words = |name: &str| works(&kept(name), Agent::Antigravity).words.join(" ");
        assert_eq!(words("agy-empty-120"), "--model Gemini 4 Neon (XHigh)");
        assert_eq!(words("agy-accept-120"), "--model Gemini 4 Neon (XHigh) --mode accept-edits");
        assert_eq!(words("agy-typed-44"), "--model Gemini 4 Neon (XHigh) --mode accept-edits");
        assert_eq!(words("agy-task-typed-120"), "--model Gemini 4 Neon (XHigh)");
        assert_eq!(words("agy-asks-120"), "--model Gemini 4 Neon (XHigh)");
        // No room for it: nothing is said that is not known.
        assert_eq!(works(&kept("agy-accept-44"), Agent::Antigravity), Works::default());
        assert!(works(&kept("agy-empty-120"), Agent::Antigravity).rights);
    }

    #[test]
    fn what_claude_code_and_opencode_may_do_is_read_beside_their_fields() {
        let of = |agent, rows: &[&str]| {
            let mut screen = Screen::new(40, 12);
            screen.feed(rows.join("\r\n").as_bytes());
            works(&screen, agent)
        };
        let is = |words: &str| Works { words: words.split_whitespace().map(str::to_owned).collect(), rights: true };
        let rule = "─".repeat(40);
        let claude = |foot: &str| of(Agent::Claude, &["● Done", "                   ◐ low · /effort", &rule, "❯ ", &rule, foot]);
        assert_eq!(claude("  ⏸ plan mode on (shift+tab to cycle)"), is("--effort low --permission-mode plan"));
        assert_eq!(claude("  ⏵⏵ bypass permissions on · ← for ag…"), is("--effort low --permission-mode bypassPermissions"));
        // A narrower one than it has words for.
        assert_eq!(claude("  ⏵⏵ bypass      ·"), Works { rights: false, ..is("--effort low") });
        let opencode = |line: &str| of(Agent::OpenCode, &["┃", "┃", "┃", &format!("┃  {line}"), "╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀"]);
        assert_eq!((opencode("Build auto · Neon Lab"), opencode("Build · Neon Lab")), (is("--auto"), is("")));
        assert_eq!(of(Agent::OpenCode, &["Bye"]), Works::default());
        assert_eq!(works(&kept("opencode-rests-44"), Agent::OpenCode), is(""));
    }

    #[test]
    fn what_is_typed_to_opencode_is_read_as_wide_as_its_field() {
        for (name, typed) in [
            ("opencode-home-empty-120", Some(false)),
            ("opencode-home-typed-120", Some(true)),
            ("opencode-rests-120", Some(false)),
            ("opencode-rests-44", Some(false)),
            ("opencode-rests-180", Some(false)),
            ("opencode-typed-120", Some(true)),
            ("opencode-typed-44", Some(true)),
            ("opencode-two-lines-120", Some(true)),
            ("opencode-pasted-120", Some(true)),
            ("opencode-command-120", Some(true)),
            ("opencode-shell-120", Some(false)),
            ("opencode-plan-120", Some(false)),
        ] {
            assert_eq!(super::typed(&kept(name), Agent::OpenCode), typed, "{name}");
        }
        assert_eq!(super::typed(&kept("agy-empty-120"), Agent::OpenCode), None);
    }

    #[test]
    fn a_field_that_is_not_there_is_no_empty_one() {
        let screen = |rows: &[&str]| {
            let mut screen = Screen::new(40, 12);
            screen.feed(rows.join("\r\n").as_bytes());
            screen
        };
        let rule = "─".repeat(40);
        let codex = |last: &str| super::typed(&screen(&["• Done", "", last]), Agent::Codex);
        assert_eq!((codex("› half a word"), codex("› \x1b[2mAsk Codex\x1b[22m\x1b[3G"), codex("Select a model")), (Some(true), Some(false), None));
        let pi = |rows: &[&str]| super::typed(&screen(&[&[rule.as_str()], rows, &[rule.as_str()]].concat()), Agent::Pi);
        // A list of Pi's own begins with an empty row; so may a person's words.
        assert_eq!((pi(&["fix it"]), pi(&[""]), pi(&["", "one"])), (Some(true), Some(false), None));
        assert_eq!(super::typed(&screen(&["Bye"]), Agent::Pi), None);
        let claude = |line: &str| super::typed(&screen(&["● Done", "", &rule, line, &rule, "  ? for shortcuts"]), Agent::Claude);
        assert_eq!((claude("❯ fix it"), claude("❯ ")), (Some(true), Some(false)));
        assert_eq!(super::typed(&screen(&["Select model", "❯ 1. Opus"]), Agent::Claude), None);
        assert!(crate::agents::OFFERED.into_iter().filter(|agent| agent.extra()).all(|agent| super::typed(&screen(&["> x"]), agent).is_none()));
    }
}
