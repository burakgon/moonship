//! What Moonship types into Claude Code's own program where nothing else has
//! it do a thing: a command, a choice in its list of models, the key that
//! goes on to the next mode. Each is an [`Errand`]: with the Terminal's gate
//! shut, one key at a time, each once the screen shows what the one before
//! it did. What the screen shows and is not known gets Esc, and nothing is
//! chosen.
//!
//! A model or a level typed as a command (`/model NAME`) would become the
//! person's default for every new conversation. In the list one key takes
//! both for the conversation that is open alone.
use super::pasted;
use crate::chat::drive::alone::{Errand, Next, Stands};
use crate::chat::drive::{closed, open};
use crate::chat::drive::prompt::models::{self, LEVELS, List};
use crate::chat::drive::prompt::{self, prompt};
use crate::chat::js::J;
use vt::Screen;

/// How many looks at the screen, 20 ms apart, a key has to show there.
const LOOKS: u32 = 25;
/// How many a line has, on a busy computer.
const DRAWS: u32 = 50;
/// From how many letters on the end of a line is taken for it.
const LONG: usize = 24;
/// How many the list has to come up.
const OPENS: u32 = 60;
/// The most keys that go to a row or a level: a list longer than that is
/// not gone through.
const KEYS: u32 = 40;
/// The longest line a command takes: Claude Code makes a longer paste a mark
/// of its own (`[Pasted text #1]`), and that is no command.
pub(super) const LINE: usize = 600;

const ESC: &[u8] = b"\x1b";
const RETURN: &[u8] = b"\r";
const SHIFT_TAB: &[u8] = b"\x1b[Z";
pub(super) const UP: &[u8] = b"\x1b[A";
const DOWN: &[u8] = b"\x1b[B";
const RIGHT: &[u8] = b"\x1b[C";
const LEFT: &[u8] = b"\x1b[D";

/// A line on its way into the prompt. Words that stand there are put aside
/// first: Claude Code brings them back by itself once the command is over.
///
/// Its Return goes in once the line stands there alone. A busy computer shows
/// what a person typed right before the gate was shut later than the look that
/// found nothing: the line went in behind it, and both would be sent as one
/// message. It is taken out again then, and their words stay as they were.
#[derive(Debug)]
struct Line {
    line: String,
    at: At,
    looks: u32,
    /// Whether it goes in while an answer runs, too: only where nothing of
    /// Claude Code's comes up meanwhile that its Return would answer.
    works: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum At {
    /// Nothing went in yet.
    Looks,
    /// What stood there is being put aside.
    Aside,
    /// The line went in, and is to show.
    Shows,
    /// It is taken out again, from behind a person's words.
    Out,
    In,
}

impl Line {
    fn new(line: String) -> Line {
        Line { line, at: At::Looks, looks: 0, works: false }
    }

    /// What goes in next; none once the line is in.
    fn next(&mut self, screen: &Screen) -> Option<Next> {
        self.looks += 1;
        let stands = match prompt::stands(screen) {
            Stands::Works if self.works && self.at == At::Looks => match prompt(screen) {
                Some(prompt) if prompt.draft.is_empty() => Stands::Empty,
                // Claude Code brings them back only as a message goes.
                _ => return Some(Next::Never(open::unsent())),
            },
            stands => stands,
        };
        Some(match (self.at, stands) {
            (At::In, _) => return None,
            (At::Out, _) => Next::Never(open::unsent()),
            (At::Shows, _) => self.shown(screen),
            (_, Stands::Empty) => self.types(),
            (At::Looks, Stands::Words) if prompt(screen).is_some_and(|prompt| prompt.stays()) => Next::Never(open::unsent()),
            (At::Looks, Stands::Words) => {
                (self.at, self.looks) = (At::Aside, 0);
                Next::Type(b"\x13".to_vec())
            }
            (At::Looks, stands) => Next::Later(stands.refusal().unwrap_or_else(open::asks)),
            (At::Aside, _) if self.looks < LOOKS => Next::Wait,
            (At::Aside, _) => Next::Never(open::unsent()),
        })
    }

    fn types(&mut self) -> Next {
        (self.at, self.looks) = (At::Shows, 0);
        Next::Type(format!("\x1b[200~{}\x1b[201~", self.line).into_bytes())
    }

    /// Return, once the line shows. A long one may show its end alone, or a
    /// mark in its place; a few letters like its end are a person's.
    fn shown(&mut self, screen: &Screen) -> Next {
        let plain = |text: &str| text.split_whitespace().collect::<String>();
        let there = prompt(screen).map(|prompt| plain(&prompt.draft));
        let line = plain(&self.line);
        let its = |there: &str| there == line || there.len() >= LONG && line.ends_with(there) || there.starts_with("[Pastedtext#");
        match there {
            Some(there) if its(&there) => {}
            // Behind words, or a `!`, that came before it.
            Some(there) if there.ends_with(&line) => {
                self.at = At::Out;
                return Next::Type(vec![0x7f; self.line.chars().count()]);
            }
            _ if self.looks < DRAWS => return Next::Wait,
            // Nothing of it shows, and nothing else does.
            Some(there) if there.is_empty() => {}
            _ => return Next::Never(open::asks()),
        }
        self.at = At::In;
        Next::Sends
    }
}

/// The first of `names`, by which Claude Code has one and the same command,
/// that none of the person's `own` commands and skills goes by: it runs
/// theirs in place of the one it came with.
pub(super) fn free(names: &[&'static str], own: &[J]) -> Option<&'static str> {
    names.iter().copied().find(|name| !own.iter().any(|one| [one.str("name"), one.str("also")].contains(&Some(name))))
}

/// A command whose sign comes from elsewhere: another conversation is open.
#[derive(Debug)]
pub(super) struct Command(Line);

impl Command {
    /// Opens the conversation `session`: none where all it goes by is taken.
    pub(super) fn resume(session: &str, own: &[J]) -> Option<Command> {
        free(&["/resume", "/continue"], own).map(|name| Command(Line::new(format!("{name} {session}"))))
    }

    /// Begins a new one.
    pub(super) fn clear(own: &[J]) -> Option<Command> {
        free(&["/clear", "/new", "/reset"], own).map(|name| Command(Line::new(name.to_owned())))
    }
}

impl Errand for Command {
    fn next(&mut self, screen: &Screen) -> Next {
        self.0.next(screen).unwrap_or(Next::Wait)
    }
}

/// `/compact`, with what the summary should keep: done once Claude Code took
/// the line, and is at it or said why it is not. Words that stand in the
/// prompt are not put aside for it: Claude Code brings them back only once it
/// is over, and one who types on meanwhile has a message in two.
#[derive(Debug)]
pub(super) struct Compact(Line);

impl Compact {
    /// None where what to keep is longer than a line it takes.
    pub(super) fn new(words: &str) -> Option<Compact> {
        let words = pasted(words).split_whitespace().collect::<Vec<_>>().join(" ");
        let line = closed(format!("/compact {words}").trim_end());
        (line.chars().count() <= LINE).then(|| Compact(Line::new(line)))
    }
}

impl Errand for Compact {
    fn next(&mut self, screen: &Screen) -> Next {
        if self.0.at == At::Looks && prompt::stands(screen) == Stands::Words {
            return Next::Never(open::unsent());
        }
        if let Some(next) = self.0.next(screen) {
            // Looks from here on are of what came of it.
            if self.0.at == At::In {
                self.0.looks = 0;
            }
            return next;
        }
        let here = prompt(screen).filter(|prompt| !prompt.draft.starts_with("/compact"));
        match here {
            Some(prompt) if prompt.works => Next::Done,
            // It is not at it. That there is too little to sum up it says
            // there alone.
            Some(_) if self.0.looks >= LOOKS / 2 => match prompt::came_of(screen).filter(|said| said.contains("Not enough messages")) {
                Some(said) => Next::Never(format!("It could not compact the conversation: {said}").into()),
                None => Next::Done,
            },
            _ => Next::Wait,
        }
    }
}

/// `/rename`, with the name: Claude Code takes it at once, also while an
/// answer runs, and says so under the line, or at the prompt's side then.
#[derive(Debug)]
pub(super) struct Rename {
    line: Line,
    name: String,
}

/// How it says that the conversation has its name.
const NAMED: &str = "Session renamed to: ";

impl Rename {
    /// None where a line cannot hold the name.
    pub(super) fn new(name: &str) -> Option<Rename> {
        let line = format!("/rename {name}");
        (closed(&line) == line && line.chars().count() <= LINE).then(|| Rename { line: Line::new(line), name: name.to_owned() })
    }
}

impl Errand for Rename {
    fn next(&mut self, screen: &Screen) -> Next {
        if self.line.at == At::Looks && prompt::stands(screen) == Stands::Works {
            let empty = prompt(screen).is_some_and(|prompt| prompt.draft.is_empty());
            return if empty { self.line.types() } else { Next::Later(open::unsent()) };
        }
        if let Some(next) = self.line.next(screen) {
            return next;
        }
        let under = prompt::said_to(screen, &self.line.line).is_some_and(|said| said.starts_with(NAMED));
        let over = || prompt::over(screen).is_some_and(|said| said.contains(&format!("{NAMED}{}", self.name)));
        if under || over() { Next::Done } else { Next::Wait }
    }
}

/// `/cd`, at an empty prompt alone: words that stand there are in the way.
/// Done once Claude Code says that it goes on there.
#[derive(Debug)]
pub(super) struct There {
    line: Line,
    folder: String,
}

impl There {
    /// None where a line cannot name `folder`.
    pub(super) fn new(folder: &str) -> Option<There> {
        let line = format!("/cd {folder}");
        let plain = !folder.ends_with(['\\', ' ']) && !folder.contains(char::is_control) && line.chars().count() <= LINE;
        plain.then(|| There { line: Line::new(line), folder: folder.to_owned() })
    }
}

impl Errand for There {
    fn next(&mut self, screen: &Screen) -> Next {
        if self.line.at == At::Looks && prompt::stands(screen) == Stands::Words {
            return Next::Never(open::unsent());
        }
        self.line.next(screen).unwrap_or_else(|| if says_there(screen, &self.folder) { Next::Done } else { Next::Wait })
    }
}

/// Whether Claude Code says under its last command that it moved to `folder`,
/// which it may write from the home folder on, or its end alone.
pub(super) fn says_there(screen: &Screen, folder: &str) -> bool {
    let name = folder.rsplit('/').next().unwrap_or_default();
    let home = || std::env::var("HOME").is_ok_and(|home| crate::chat::drive::same_folder(&home, folder));
    prompt::said_to(screen, "/cd").and_then(|said| said.strip_prefix("Moved to ").map(str::to_owned)).is_some_and(|to| to.contains(name) || to.starts_with('~') && !to.contains('/') && home())
}

/// What is asked of the program without a key: once nobody types, nothing
/// runs and no list is open. What stands in the prompt stays there.
#[derive(Debug, Default)]
pub(super) struct Asked(bool);

impl Errand for Asked {
    fn next(&mut self, screen: &Screen) -> Next {
        match prompt::stands(screen) {
            _ if self.0 => Next::Wait,
            Stands::Empty | Stands::Words => {
                self.0 = true;
                Next::Act
            }
            stands => Next::Later(stands.refusal().unwrap_or_else(open::asks)),
        }
    }
}

/// What is chosen in the list of models.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Pick {
    /// The model, by the name on its row.
    Model(String),
    /// How hard the model in force thinks.
    Effort(String),
}

/// A choice in the list of models, for this conversation alone.
#[derive(Debug)]
pub(super) struct Choice {
    line: Line,
    pick: Pick,
    step: Chooses,
    /// How often the screen was looked at since the last key, how many keys
    /// went, and the list as the last of them found it.
    looks: u32,
    keys: u32,
    was: Option<List>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Chooses {
    Opens,
    Moves,
    /// Taken: the list goes, or Claude Code asks once more.
    Takes,
    Sure,
    /// Esc went: nothing is chosen.
    Leaves,
}

impl Choice {
    pub(super) fn new(pick: Pick) -> Choice {
        Choice { line: Line::new("/model".to_owned()), pick, step: Chooses::Opens, looks: 0, keys: 0, was: None }
    }

    /// While an answer runs, too, where what Claude Code would ask meanwhile
    /// is `held` back.
    pub(super) fn held(mut self, held: bool) -> Choice {
        self.line.works = held;
        self
    }

    /// Out of what nobody knows: with Esc, which in the middle of an answer
    /// might stop that.
    fn leaves(&mut self) -> Next {
        if self.line.works { Next::Never(open::choose_there()) } else { self.press(ESC, Chooses::Leaves) }
    }

    fn press(&mut self, key: &[u8], step: Chooses) -> Next {
        (self.step, self.looks) = (step, 0);
        Next::Type(key.to_vec())
    }

    /// The next key in the list as it is: to its row or its level, and then
    /// the one that takes it.
    fn goes_on(&mut self, list: List) -> Next {
        if self.was.as_ref() == Some(&list) {
            // The last key does not show yet.
            return if self.looks < LOOKS { Next::Wait } else { self.press(ESC, Chooses::Leaves) };
        }
        let key = match &self.pick {
            Pick::Model(name) => match list.names.iter().position(|shown| plain(shown) == plain(name)) {
                Some(to) if to == list.at => None,
                Some(to) if to < list.at => Some(UP),
                // A long list shows a part of it.
                _ => Some(DOWN),
            },
            Pick::Effort(level) => {
                let place = |level: &str| LEVELS.iter().position(|one| *one == level);
                match (list.effort.as_deref().and_then(place), place(level)) {
                    (Some(now), Some(to)) if now == to => None,
                    (Some(now), Some(to)) => Some(if to < now { LEFT } else { RIGHT }),
                    _ => return self.press(ESC, Chooses::Leaves),
                }
            }
        };
        match (key, list.once) {
            (Some(key), _) if self.keys < KEYS => {
                self.keys += 1;
                self.was = Some(list);
                self.press(key, Chooses::Moves)
            }
            (None, Some(once)) => self.press(once.to_string().as_bytes(), Chooses::Takes),
            _ => self.press(ESC, Chooses::Leaves),
        }
    }
}

impl Errand for Choice {
    fn next(&mut self, screen: &Screen) -> Next {
        if let Some(next) = self.line.next(screen) {
            return next;
        }
        self.looks += 1;
        let back = prompt(screen).is_some();
        match self.step {
            Chooses::Opens | Chooses::Moves => match models::list(screen) {
                Some(list) => self.goes_on(list),
                None if self.looks < if self.step == Chooses::Opens { OPENS } else { LOOKS } => Next::Wait,
                // It never came, and the prompt has nothing to leave.
                None if back => Next::Never(open::choose_there()),
                None => self.leaves(),
            },
            Chooses::Takes | Chooses::Sure if back => {
                if models::kept(screen) {
                    Next::Never(open::choose_there())
                } else {
                    Next::Done
                }
            }
            Chooses::Takes if models::asks_again(screen) => self.press(RETURN, Chooses::Sure),
            Chooses::Takes | Chooses::Sure if self.looks < LOOKS => Next::Wait,
            Chooses::Takes | Chooses::Sure => self.leaves(),
            Chooses::Leaves if back || self.looks >= LOOKS => Next::Never(open::choose_there()),
            Chooses::Leaves => Next::Wait,
        }
    }
}

/// A name without what a screen or a list changes of it.
fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// On to a mode: Shift+Tab goes from one to the next, round and round, and
/// each stands under the prompt. Words in the prompt stay where they are.
/// Never while Claude Code asks: the same key allows what it asks for, for
/// the rest of the conversation.
#[derive(Debug)]
pub(super) struct Round {
    to: String,
    seen: Vec<&'static str>,
    looks: u32,
    leaves: bool,
    /// As [`Line::works`].
    works: bool,
}

impl Round {
    /// To the mode Claude Code calls `to`.
    pub(super) fn new(to: &str) -> Round {
        Round { to: to.to_owned(), seen: Vec::new(), looks: 0, leaves: false, works: false }
    }

    /// As [`Choice::held`].
    pub(super) fn held(self, held: bool) -> Round {
        Round { works: held, ..self }
    }
}

impl Errand for Round {
    fn next(&mut self, screen: &Screen) -> Next {
        self.looks += 1;
        let never = || Next::Never(open::choose_there());
        if self.leaves {
            return if prompt(screen).is_some() || self.looks >= LOOKS { never() } else { Next::Wait };
        }
        if self.seen.is_empty()
            && let stands @ (Stands::Works | Stands::Other) = prompt::stands(screen)
            && !(self.works && stands == Stands::Works)
        {
            return Next::Later(stands.refusal().unwrap_or_else(open::asks));
        }
        match prompt::access(screen) {
            Some(now) if now == self.to => Next::Done,
            Some(now) if !self.seen.contains(&now) => {
                self.seen.push(now);
                self.looks = 0;
                Next::Type(SHIFT_TAB.to_vec())
            }
            // The last key does not show yet.
            now if self.looks < LOOKS && now == self.seen.last().copied().filter(|_| now.is_some()) => Next::Wait,
            // Once round, and it was not among them.
            Some(_) => never(),
            None if self.seen.is_empty() => never(),
            None if self.looks < LOOKS => Next::Wait,
            None if self.works || prompt(screen).is_some() => never(),
            // It asks something first, as before the first time in Auto.
            None => {
                (self.leaves, self.looks) = (true, 0);
                Next::Type(ESC.to_vec())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::drive::open::Refusal;

    const RULE: &str = "────────────────────────────────────────────────────────────────────────────────";

    fn screen(rows: &[&str]) -> Screen {
        let mut screen = Screen::new(80, 24);
        screen.feed(b"\x1b[?2004h");
        for (k, row) in rows.iter().enumerate() {
            screen.feed(format!("\x1b[{};1H{row}\x1b[0m", 24 - rows.len() + k + 1).as_bytes());
        }
        screen
    }

    /// The prompt with `draft` in it, and `under` below.
    fn there(draft: &str, under: &str) -> Screen {
        screen(&[RULE, &format!("❯ {draft}"), RULE, under])
    }

    fn quiet() -> Screen {
        there("", "  ⏸ manual mode on")
    }

    /// `line` goes in, and its Return once it shows.
    fn goes_in(errand: &mut dyn Errand, line: &str) {
        assert_eq!(keys(errand.next(&quiet())), format!("\x1b[200~{line}\x1b[201~"));
        assert_eq!(errand.next(&quiet()), Next::Wait, "it does not show yet");
        assert_eq!(keys(errand.next(&there(line, "  ⏸ manual mode on"))), "\r");
    }

    fn keys(next: Next) -> String {
        match next {
            Next::Type(bytes) => String::from_utf8(bytes).unwrap(),
            Next::Sends => "\r".to_owned(),
            other => panic!("not typed: {other:?}"),
        }
    }

    /// The list with the cursor at row `at`, thinking `effort`.
    fn models(at: usize, effort: &str) -> Screen {
        let name = |k: usize, name: &str| format!("  {} \x1b[2m{}.  \x1b[0m{name:<22}\x1b[2mAbout it", if k == at { '❯' } else { ' ' }, k + 1);
        let rows = ["Default (recommended)", "Opus 5.5", "Fable 5.2", "Haiku 5.5 ✔"].iter().enumerate().map(|(k, n)| name(k, n)).collect::<Vec<_>>();
        let effort = format!("  ◐\x1b[2m {effort} effort ←/→ to adjust");
        let mut all = vec!["  Select model", ""];
        all.extend(rows.iter().map(String::as_str));
        all.extend(["", &effort, "", "  \x1b[2m↑/↓ to navigate · s to use this session only · enter to save · esc to cancel"]);
        screen(&all)
    }

    /// `next` for as many looks as a key has, but one: it waits.
    fn waits(errand: &mut dyn Errand, screen: &Screen, looks: u32) {
        for look in 0..looks {
            assert_eq!(errand.next(screen), Next::Wait, "look {look}");
        }
    }

    #[test]
    fn a_command_goes_in_with_its_return_once_it_shows_and_words_that_stand_there_are_put_aside_first() {
        let mut command = Command::resume("a-1", &[]).unwrap();
        assert_eq!(command.next(&there("", "  esc to interrupt")), Next::Later(open::works()));
        assert_eq!(command.next(&screen(&["  Select model"])), Next::Later(open::asks()));
        goes_in(&mut command, "/resume a-1");
        waits(&mut command, &quiet(), 200);
        // Words: Ctrl+S, and the command once they are gone.
        let (mut command, words) = (Command::clear(&[]).unwrap(), there("half a thought", "  ⏸ manual mode on"));
        assert_eq!(keys(command.next(&words)), "\x13");
        waits(&mut command, &words, 3);
        goes_in(&mut command, "/clear");
        // They stay: no command goes among them.
        let mut command = Command::clear(&[]).unwrap();
        command.next(&words);
        waits(&mut command, &words, LOOKS - 1);
        assert_eq!(command.next(&words), Next::Never(open::unsent()));
        // Nor does a key, where they may be typed or Claude Code's own.
        let mut unsure = there("\x1b[34mhalf a thought", "  ⏸ manual mode on");
        unsure.feed(b"\x1b[23;3H");
        assert_eq!(Command::clear(&[]).unwrap().next(&unsure), Next::Never(open::unsent()));
        // Others are put aside already: they would be lost.
        let two = screen(&["\x1b[2m◐ medium · /effort · draft stashed", RULE, "❯ half a thought", RULE]);
        assert_eq!(Command::clear(&[]).unwrap().next(&two), Next::Never(open::unsent()));
    }

    /// Nobody waits for an answer to end to name its conversation; words that
    /// stand in the prompt meanwhile cannot be put aside.
    #[test]
    fn a_name_goes_in_also_while_an_answer_runs_and_is_there_once_claude_code_says_so() {
        let mut rename = Rename::new("Mend the parser").unwrap();
        goes_in(&mut rename, "/rename Mend the parser");
        waits(&mut rename, &quiet(), 3);
        let said = screen(&["❯ /rename Mend the parser", "  ⎿  Session renamed to: Mend the parser", RULE, "❯ ", RULE, "  ⏸ manual mode on"]);
        assert_eq!(rename.next(&said), Next::Done);
        let works = |over: &str, draft: &str| screen(&[over, RULE, &format!("❯ {draft}"), RULE, "  ⏸ manual mode on · esc to interrupt"]);
        let mut rename = Rename::new("Ünlü “ad” — şöyle").unwrap();
        assert_eq!(rename.next(&works("", "half a thought")), Next::Later(open::unsent()));
        assert_eq!(keys(rename.next(&works("", ""))), "\x1b[200~/rename Ünlü “ad” — şöyle\x1b[201~");
        assert_eq!(keys(rename.next(&works("", "/rename Ünlü “ad” — şöyle"))), "\r");
        assert_eq!(rename.next(&works("        Session renamed to: Mend the parser", "")), Next::Wait);
        assert_eq!(rename.next(&works("        Session renamed to: Ünlü “ad” — şöyle", "")), Next::Done);
        assert!(Rename::new(&"a".repeat(LINE)).is_none(), "Claude Code makes a mark of a longer line");
    }

    #[test]
    fn a_command_goes_by_another_name_where_a_person_has_one_of_the_first() {
        let own = |names: &[&str]| names.iter().map(|name| J::obj().with("name", *name)).collect::<Vec<_>>();
        let line = |command: Option<Command>| command.map(|mut command| keys(command.next(&quiet())).replace("\x1b[200~", "").replace("\x1b[201~", ""));
        for (names, resume, clear) in [
            (&["/resume-work", "/review"][..], Some("/resume a-1"), Some("/clear")),
            (&["/resume", "/clear"], Some("/continue a-1"), Some("/new")),
            (&["/new", "/clear", "/continue"], Some("/resume a-1"), Some("/reset")),
            (&["/continue", "/resume", "/reset", "/new", "/clear"], None, None),
        ] {
            assert_eq!(line(Command::resume("a-1", &own(names))).as_deref(), resume, "{names:?}");
            assert_eq!(line(Command::clear(&own(names))).as_deref(), clear, "{names:?}");
        }
        let skill = [J::obj().with("name", "/cv-writer").with("also", "/resume")];
        assert_eq!(line(Command::resume("a-1", &skill)).as_deref(), Some("/continue a-1"));
    }

    /// What a person typed right before shows only after the command went in:
    /// it is taken out from behind their words, which stay, and never sent.
    #[test]
    fn a_command_that_went_in_behind_a_persons_words_is_taken_out_and_never_sent() {
        for (theirs, line) in [("half a thought", "/resume a-1"), ("! ls", "/resume a-1"), ("/clear", "/clear")] {
            let mut command = Command(Line::new(line.to_owned()));
            assert_eq!(keys(command.next(&quiet())), format!("\x1b[200~{line}\x1b[201~"));
            assert_eq!(keys(command.next(&there(&format!("{theirs}{line}"), "  ⏸ manual mode on"))), "\x7f".repeat(line.len()));
            assert_eq!(command.next(&there(theirs, "  ⏸ manual mode on")), Next::Never(open::unsent()));
        }
        // Their letter alone shows first, and is how the command ends.
        let mut command = Command::clear(&[]).unwrap();
        command.next(&quiet());
        assert_eq!(command.next(&there("r", "  ⏸ manual mode on")), Next::Wait);
        assert_eq!(keys(command.next(&there("r/clear", "  ⏸ manual mode on"))), "\x7f".repeat(6));
        // A long line shows its end alone where the screen is small, or a
        // mark in its place.
        for shows in ["what we decided on, and the names", "[Pasted text #1]"] {
            let mut compact = Compact::new("keep the plan, what we decided on, and the names").unwrap();
            compact.next(&quiet());
            assert_eq!(keys(compact.next(&there(shows, "  ⏸ manual mode on"))), "\r", "{shows}");
        }
        // Something else came up: Return would choose there.
        let list = screen(&["  Rewind", "  ❯ 1. Before the last message"]);
        let mut command = Command::clear(&[]).unwrap();
        command.next(&quiet());
        waits(&mut command, &list, DRAWS - 1);
        assert_eq!(command.next(&list), Next::Never(open::asks()));
        // It shows nothing of it: as it was before.
        let mut command = Command::clear(&[]).unwrap();
        command.next(&quiet());
        waits(&mut command, &quiet(), DRAWS - 1);
        assert_eq!(keys(command.next(&quiet())), "\r");
    }

    #[test]
    fn a_compacting_is_begun_once_the_prompt_let_the_command_go() {
        let mut compact = Compact::new("the plan,\nand\tthe names").unwrap();
        goes_in(&mut compact, "/compact the plan, and the names");
        // Not drawn yet, still in the prompt, then at it.
        assert_eq!(compact.next(&quiet()), Next::Wait);
        assert_eq!(compact.next(&there("/compact the plan, and the names", "  ⏸ manual mode on")), Next::Wait);
        assert_eq!(compact.next(&there("", "  ⏸ manual mode on · esc to interrupt")), Next::Done);
        // It said at once why there is nothing to do: the prompt is back.
        let mut compact = Compact::new(" ").unwrap();
        goes_in(&mut compact, "/compact");
        waits(&mut compact, &quiet(), LOOKS / 2 - 1);
        assert_eq!(compact.next(&quiet()), Next::Done);
        let little = screen(&["❯ /compact", "  ⎿  Not enough messages to compact.", "", RULE, "❯ ", RULE, "  ⏸ manual mode on"]);
        let mut compact = Compact::new("").unwrap();
        goes_in(&mut compact, "/compact");
        waits(&mut compact, &little, LOOKS / 2 - 1);
        assert_eq!(compact.next(&little), Next::Never("It could not compact the conversation: Not enough messages to compact.".into()));
        // A long line becomes a mark there, and no command.
        assert!(Compact::new(&"word ".repeat(200)).is_none());
    }

    #[test]
    fn what_is_asked_without_a_key_waits_for_the_same_and_leaves_words_where_they_are() {
        let mut asked = Asked::default();
        assert_eq!(asked.next(&there("", "  esc to interrupt")), Next::Later(open::works()));
        assert_eq!((asked.next(&there("half a thought", "  ⏸ manual mode on")), asked.next(&quiet())), (Next::Act, Next::Wait));
    }

    #[test]
    fn a_model_is_gone_to_a_row_at_a_time_and_taken_for_this_conversation_alone() {
        let mut choice = Choice::new(Pick::Model("Opus 5.5".into()));
        goes_in(&mut choice, "/model");
        assert_eq!(choice.next(&quiet()), Next::Wait);
        assert_eq!(keys(choice.next(&models(3, "Medium"))), "\x1b[A");
        // The key before does not show yet: no second one.
        assert_eq!(choice.next(&models(3, "Medium")), Next::Wait);
        assert_eq!(keys(choice.next(&models(2, "Medium"))), "\x1b[A");
        assert_eq!(keys(choice.next(&models(1, "Medium"))), "s");
        assert_eq!(choice.next(&models(1, "Medium")), Next::Wait);
        // It asks once more, and is told yes.
        assert_eq!(keys(choice.next(&screen(&["  Switch model?", "  ❯ 1. Yes", "    2. No"]))), "\r");
        assert_eq!(choice.next(&screen(&["  Switch model?", "  ❯ 1. Yes", "    2. No"])), Next::Wait);
        assert_eq!(choice.next(&screen(&["❯ /model", "  ⎿  Set model to Opus 5.5", RULE, "❯ ", RULE])), Next::Done);
    }

    #[test]
    fn a_level_is_gone_to_in_the_same_list_and_the_model_stays() {
        let mut choice = Choice::new(Pick::Effort("xhigh".into()));
        goes_in(&mut choice, "/model");
        assert_eq!(keys(choice.next(&models(3, "Medium"))), "\x1b[C");
        assert_eq!(keys(choice.next(&models(3, "High"))), "\x1b[C");
        assert_eq!(keys(choice.next(&models(3, "xHigh"))), "s");
        assert_eq!(choice.next(&quiet()), Next::Done);
        let mut choice = Choice::new(Pick::Effort("low".into()));
        goes_in(&mut choice, "/model");
        assert_eq!(keys(choice.next(&models(3, "Medium"))), "\x1b[D");
    }

    /// Esc, and nothing chosen: for a list without that model, one whose key
    /// is not known, a level it does not have, a key that does nothing and a
    /// screen nobody knows.
    #[test]
    fn what_the_list_does_not_have_or_nobody_knows_is_left_with_esc() {
        let leaves = |choice: &mut Choice, screen: &Screen| {
            assert_eq!(keys(choice.next(screen)), "\x1b");
            assert_eq!(choice.next(screen), Next::Wait);
            assert_eq!(choice.next(&quiet()), Next::Never(open::choose_there()));
        };
        let begun = |pick: Pick| {
            let mut choice = Choice::new(pick);
            goes_in(&mut choice, "/model");
            choice
        };
        let mut nowhere = begun(Pick::Model("Opus 9".into()));
        for key in 0..KEYS {
            assert_eq!(keys(nowhere.next(&models(key as usize % 4, "Medium"))), "\x1b[B");
        }
        leaves(&mut nowhere, &models(0, "High"));
        let without = |line: &str| screen(&["  Select model", "", "  ❯ \x1b[2m1.  \x1b[0mHaiku 5.5 ✔", "", line]);
        leaves(&mut begun(Pick::Model("Haiku 5.5".into())), &without("  enter to save · esc to cancel"));
        leaves(&mut begun(Pick::Effort("high".into())), &without("  s to use this session only · enter to save · esc to cancel"));
        let mut stuck = begun(Pick::Effort("max".into()));
        stuck.next(&models(3, "High"));
        waits(&mut stuck, &models(3, "High"), LOOKS - 1);
        leaves(&mut stuck, &models(3, "High"));
        let (mut unknown, strange) = (begun(Pick::Model("Opus 5.5".into())), screen(&["  Sign in again to choose a model"]));
        waits(&mut unknown, &strange, OPENS - 1);
        leaves(&mut unknown, &strange);
        // It never came: nothing to leave.
        let mut never = begun(Pick::Model("Opus 5.5".into()));
        waits(&mut never, &quiet(), OPENS - 1);
        assert_eq!(never.next(&quiet()), Next::Never(open::choose_there()));
        // Left with nothing taken, as one a key of the person's closed.
        let mut kept = begun(Pick::Model("Haiku 5.5".into()));
        assert_eq!(keys(kept.next(&models(3, "Medium"))), "s");
        assert_eq!(kept.next(&screen(&["❯ /model", "  ⎿  Kept model as Haiku 5.5", RULE, "❯ ", RULE])), Next::Never(open::choose_there()));
    }

    #[test]
    fn a_mode_is_gone_to_by_shift_tab_and_what_stands_under_the_prompt_tells_which_it_is() {
        let shows = |mode: &str| there("half a thought", &format!("  {mode} on (shift+tab to cycle)"));
        let mut round = Round::new("plan");
        assert_eq!(keys(round.next(&shows("⏸ manual mode"))), "\x1b[Z");
        assert_eq!(round.next(&shows("⏸ manual mode")), Next::Wait);
        assert_eq!(keys(round.next(&shows("⏵⏵ accept edits"))), "\x1b[Z");
        assert_eq!(round.next(&shows("⏸ plan mode")), Next::Done);
        // It is in it already.
        assert_eq!(Round::new("plan").next(&shows("⏸ plan mode")), Next::Done);
        // Once round without it: where it began, and nothing chosen.
        let mut round = Round::new("bypassPermissions");
        for mode in ["⏸ manual mode", "⏵⏵ accept edits", "⏸ plan mode", "⏵⏵ auto mode"] {
            assert_eq!(keys(round.next(&shows(mode))), "\x1b[Z", "{mode}");
        }
        assert_eq!(round.next(&shows("⏸ manual mode")), Next::Never(open::choose_there()));
        // It asks something first: Esc, and never the key again.
        let mut round = Round::new("auto");
        round.next(&shows("⏸ plan mode"));
        let asks = screen(&["  Use auto mode?", "  ❯ 1. Yes", "    2. No"]);
        waits(&mut round, &asks, LOOKS - 1);
        assert_eq!(keys(round.next(&asks)), "\x1b");
        assert_eq!(round.next(&shows("⏸ plan mode")), Next::Never(open::choose_there()));
    }

    /// There the same key allows what is asked for the rest of the
    /// conversation.
    #[test]
    fn shift_tab_is_never_pressed_while_claude_code_asks_or_works() {
        let later = |screen: &Screen| match Round::new("plan").next(screen) {
            Next::Later(Refusal { why, .. }) => why,
            other => panic!("{other:?}"),
        };
        assert_eq!(later(&screen(&[RULE, " Bash command", " Do you want to proceed?", " ❯ 1. Yes", "   2. No", " esc to cancel"])), open::asks().why);
        assert_eq!(later(&there("", "  ⏸ manual mode on · esc to interrupt")), open::works().why);
    }

    /// Where nothing comes up meanwhile that a key would answer. What does all
    /// the same gets no key, and no Esc, which would say no there.
    #[test]
    fn a_choice_goes_in_while_an_answer_runs_only_where_what_would_be_asked_is_held_back() {
        let works = |draft: &str, mode: &str| there(draft, &format!("  {mode} on · esc to interrupt"));
        let begun = |pick: Pick| {
            let mut choice = Choice::new(pick).held(true);
            assert_eq!(keys(choice.next(&works("", "⏸ manual mode"))), "\x1b[200~/model\x1b[201~");
            assert_eq!(keys(choice.next(&works("/model", "⏸ manual mode"))), "\r");
            choice
        };
        let mut choice = begun(Pick::Model("Fable 5.2".into()));
        assert_eq!(keys(choice.next(&models(3, "Medium"))), "\x1b[A");
        assert_eq!(keys(choice.next(&models(2, "Medium"))), "s");
        assert_eq!(choice.next(&works("", "⏸ manual mode")), Next::Done);
        assert_eq!(Choice::new(Pick::Effort("low".into())).next(&works("", "⏸ manual mode")), Next::Later(open::works()));
        assert_eq!(Choice::new(Pick::Effort("low".into())).held(true).next(&works("half a thought", "⏸ manual mode")), Next::Never(open::unsent()));
        let leave = screen(&[RULE, " Network request outside of sandbox", " Do you want to allow this connection?", " ❯ 1. Yes", "   2. No", " esc to cancel"]);
        let mut choice = begun(Pick::Effort("low".into()));
        waits(&mut choice, &leave, OPENS - 1);
        assert_eq!(choice.next(&leave), Next::Never(open::choose_there()));
        let mut round = Round::new("plan").held(true);
        assert_eq!(keys(round.next(&works("half a thought", "⏸ manual mode"))), "\x1b[Z");
        assert_eq!(keys(round.next(&works("half a thought", "⏵⏵ accept edits"))), "\x1b[Z");
        assert_eq!(round.next(&works("half a thought", "⏸ plan mode")), Next::Done);
        let mut round = Round::new("plan").held(true);
        round.next(&works("", "⏸ manual mode"));
        waits(&mut round, &leave, LOOKS - 1);
        assert_eq!(round.next(&leave), Next::Never(open::choose_there()));
        assert_eq!(Round::new("plan").held(true).next(&leave), Next::Later(open::asks()));
    }
}
