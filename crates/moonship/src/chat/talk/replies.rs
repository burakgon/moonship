//! Which of an agent's words stay in sight once their turn is folded, beside
//! the last of them: the answer itself, where the last words only sign off
//! after it ("Watching the build."), and what a person answered, or wrote,
//! right under.
//!
//! Ported in part from T3 Code (MIT): `packages/shared/src/turnFoldReplies.ts`
//! and, for words that only say what comes next,
//! `packages/shared/src/orchestrationV2Timeline.ts`.

/// The most letters of a sign-off, and of words that only say what comes
/// next.
const SHORT: usize = 260;
const NEXT: usize = 320;
/// From how many letters on words are an answer rather than a word between two
/// steps, and from how many on they are one that a sign-off may follow.
const SAYS: usize = 120;
const ANSWERS: usize = 180;
/// From how many letters on an answer stays in sight also where one more step
/// was done between it and the sign-off: a line put into the notes.
const LONG: usize = 400;
/// How many steps an agent takes to wait or tidy up after it has answered.
const TIDIED: usize = 4;

/// What decides it of a text, so that it has not to be read again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Words {
    /// How many letters it has.
    pub letters: usize,
    /// A few words with no heading, code, table or list.
    pub short: bool,
    /// It only says what comes next: "Let me look at the tests:".
    pub next: bool,
}

impl Words {
    pub fn of(text: &str) -> Words {
        let text = text.trim();
        let letters = text.chars().count();
        if letters >= NEXT {
            return Words { letters, short: false, next: false };
        }
        let rich = text.lines().any(rich);
        let rows = text.lines().filter(|line| in_a_list(line)).count();
        let next = !rich && rows == 0 && !text.contains("\n\n") && (text.ends_with(':') || says_what_comes_next(text));
        Words { letters, short: letters <= SHORT && !rich && rows < 2, next }
    }

    /// Whether it is long enough to be an answer.
    fn says_something(self) -> bool {
        self.letters >= SAYS && !self.next
    }
}

/// A heading, the fence of a block of code or a row of a table.
fn rich(line: &str) -> bool {
    let heads = line.trim_start_matches('#');
    let heading = (1..=6).contains(&(line.len() - heads.len())) && heads.starts_with(char::is_whitespace) && !heads.trim().is_empty();
    heading || line.starts_with("```") || line.len() > 2 && line.starts_with('|') && line.trim_end().ends_with('|')
}

/// A row of a list: `- one`, `2. two`.
fn in_a_list(line: &str) -> bool {
    let line = line.trim_start();
    let rest = line.strip_prefix(['-', '*', '+']).or_else(|| {
        let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
        digits.strip_prefix('.').filter(|_| digits.len() < line.len())
    });
    rest.is_some_and(|rest| rest.starts_with(char::is_whitespace) && !rest.trim().is_empty())
}

/// What an agent is about to do, and is doing.
const DOES: [&str; 36] = [
    "check", "read", "look", "inspect", "run", "search", "edit", "update", "fix", "test", "verify", "start", "open", "create", "write", "build", "investigate", "fetch", "pull", "push", "commit", "wait", "watch", "review", "compare", "trace", "find", "grep", "scan", "query", "continue", "proceed", "try",
    "clean", "kill", "stop",
];
const DOING: [&str; 36] = [
    "checking", "reading", "looking", "inspecting", "running", "searching", "editing", "updating", "fixing", "testing", "verifying", "starting", "opening", "creating", "writing", "building", "investigating", "fetching", "pulling", "pushing", "committing", "waiting", "watching", "reviewing", "comparing",
    "tracing", "finding", "grepping", "scanning", "querying", "continuing", "proceeding", "trying", "cleaning", "killing", "stopping",
];
/// "Let me" begins an answer too: "Let me be clear: …", "Let me know …".
const TELLS: [&str; 16] = [
    "know", "be clear", "be honest", "be direct", "be upfront", "be explicit", "summarise", "summarize", "explain", "clarify", "recap", "answer", "restate", "reiterate", "take a moment to", "take a second to",
];

/// Whether words begin as those between two steps do: "Let me check", "I'm
/// running". Of English alone; a text in another language counts as an answer
/// where it is as long as one.
fn says_what_comes_next(text: &str) -> bool {
    let begins: String = text.chars().take(80).map(|c| if c == '’' { '\'' } else { c.to_ascii_lowercase() }).collect();
    /// What follows `word` in `text`, where that ends there.
    fn after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
        text.strip_prefix(word).filter(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
    }
    let begins = after(&begins, "now").map_or(begins.as_str(), str::trim_start);
    if let Some(rest) = after(begins, "let me") {
        let mut rest = rest.trim_start();
        for word in ["just", "briefly"] {
            rest = after(rest, word).map_or(rest, str::trim_start);
        }
        for word in ["take a moment to", "take a second to"] {
            rest = after(rest, word).map_or(rest, str::trim_start);
        }
        return !TELLS.iter().any(|word| after(rest, word).is_some());
    }
    let Some(rest) = begins.strip_prefix('i') else { return false };
    let is = |short: &str, long: &str| after(rest, short).or_else(|| after(rest, long)).map(str::trim_start);
    let begun = |rest: &str, between: &[&str], words: &[&str]| {
        let rest = between.iter().find_map(|word| after(rest, word)).map_or(rest, str::trim_start);
        words.iter().any(|word| after(rest, word).is_some())
    };
    let am = is("'m", " am");
    am.or_else(|| is("'ll", " will")).is_some_and(|rest| begun(rest, &["now", "going to"], &DOES)) || am.is_some_and(|rest| begun(rest, &["now", "still", "currently"], &DOING))
}

/// What stands between an agent's words, as far as it decides which of them
/// stay. A thought stands between none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Met {
    Words(Words),
    /// A message the person sent into the turn, where it was read.
    Message,
    /// The agent went on by itself, with a turn that belongs to the same.
    Woke,
    /// The step of a question to the person, and that they answered it.
    Asks,
    Answered,
    /// They were asked something else: to allow a command, to start on a plan.
    Pause,
    /// A step an agent takes to wait, or to tidy up.
    Tidies,
    /// One of a sub-agent, and any other.
    Agent,
    Works,
}

/// The place of the words before `at`, over what `past` lets by; none where
/// something else stands between.
fn before(all: &[Met], at: usize, mut past: impl FnMut(Met) -> bool) -> Option<(usize, Words)> {
    for (place, met) in all[..at].iter().enumerate().rev() {
        if past(*met) {
            continue;
        }
        return if let Met::Words(words) = met { Some((place, *words)) } else { None };
    }
    None
}

/// The answer that the few words at `at` only sign off.
fn signed_off(all: &[Met], at: usize) -> Option<usize> {
    let Met::Words(note) = all[at] else { return None };
    if !note.short {
        return None;
    }
    let (mut tidied, mut worked) = (0, 0);
    let (place, answer) = before(all, at, |met| match met {
        Met::Woke => true,
        Met::Words(words) => words.letters < ANSWERS,
        Met::Tidies => {
            tidied += 1;
            tidied <= TIDIED
        }
        Met::Agent | Met::Works | Met::Asks => {
            worked += 1;
            worked <= 1
        }
        Met::Message | Met::Answered | Met::Pause => false,
    })?;
    // One and a half times as long as what follows it.
    let longer = answer.letters * 2 >= note.letters * 3;
    (longer && !answer.next && (worked == 0 || answer.letters >= LONG)).then_some(place)
}

/// The places of the words that stay in sight, in their order: the last, the
/// answer it signs off, what the person answered or wrote right under, what
/// was said first to a message of theirs, and an answer after which the agent
/// went on by itself.
pub fn stay(all: &[Met]) -> Vec<usize> {
    let mut stay = Vec::new();
    // What was said into the turn is answered by the words that come next.
    let mut asked = false;
    for (at, met) in all.iter().enumerate() {
        match met {
            Met::Words(words) if asked && !words.next => {
                stay.push(at);
                asked = false;
            }
            Met::Answered => stay.extend(before(all, at, |met| met == Met::Asks).map(|(place, _)| place)),
            Met::Message => {
                asked = true;
                let mut paused = false;
                let said = before(all, at, |met| {
                    let pause = matches!(met, Met::Asks | Met::Answered | Met::Pause);
                    paused |= pause;
                    pause
                });
                stay.extend(said.filter(|(_, words)| paused || words.says_something()).map(|(place, _)| place));
            }
            Met::Woke => stay.extend(before(all, at, |met| met == Met::Agent).filter(|(_, words)| words.says_something()).map(|(place, _)| place)),
            _ => {}
        }
    }
    if let Some(last) = all.iter().rposition(|met| matches!(met, Met::Words(_))) {
        stay.push(last);
        stay.extend(signed_off(all, last));
    }
    stay.sort_unstable();
    stay.dedup();
    stay
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOSED: &str = "Closed #25391, #24213, and #16016 as fixed, plus #16252 since it no longer occurs, each with a reason comment; #25623 was already closed, and #25632 is now updated with main merged in at 0a511f7.";

    fn says(text: &str) -> Met {
        Met::Words(Words::of(text))
    }

    /// Which of `all` stay beside the last words, which are "Watching #25632.".
    fn beside(all: &[Met]) -> Vec<usize> {
        let mut all = all.to_vec();
        all.push(says("Watching #25632."));
        let mut stays = stay(&all);
        assert_eq!(stays.pop(), Some(all.len() - 1), "the last words stay");
        stays
    }

    #[test]
    fn what_an_answered_question_was_asked_after_stays() {
        let all = [says("Checking the codebase."), Met::Works, says("The pin icon is just the hover button on the highlighted row."), Met::Asks, Met::Answered, Met::Works, says("Round 2 is running.")];
        assert_eq!(stay(&all), [2, 6]);
    }

    #[test]
    fn an_answer_stays_where_the_last_words_only_sign_it_off() {
        let watch = Met::Tidies;
        assert_eq!(beside(&[says(CLOSED), watch]), [0]);
        assert_eq!(beside(&[says(CLOSED)]), [0]);
        assert_eq!(beside(&[says(CLOSED), watch, says("The watch is on.")]), [0]);
        assert_eq!(beside(&[says(&format!("Let me know if you want changes. {CLOSED}")), watch]), [0]);
        assert_eq!(beside(&[says(&format!("Now I'm confident the fix is right. {CLOSED}")), watch]), [0]);
        // A long one in parts is an answer also where it begins as a word
        // between two steps does.
        assert_eq!(beside(&[says(&format!("I'm reviewing the diff. Findings:\n\n- **Finding 1:** {CLOSED}\n- **Finding 2:** {CLOSED}")), watch]), [0]);
        // Five of them are more than tidying up.
        assert_eq!(beside(&[says(CLOSED), watch, watch, watch, watch]), [0]);
        assert_eq!(beside(&[says(CLOSED), watch, watch, watch, watch, watch]), [0_usize; 0]);
        // Nor does it stay before words that say as much.
        assert_eq!(stay(&[says(CLOSED), watch, says(CLOSED)]), [2]);
    }

    #[test]
    fn a_long_answer_stays_also_before_one_more_step() {
        let long = says(&format!("## Findings\n\n- {CLOSED}\n- {CLOSED}"));
        assert_eq!(beside(&[long, Met::Works]), [0]);
        assert_eq!(beside(&[says(&"x".repeat(400)), Met::Works]), [0]);
        assert_eq!(beside(&[long, Met::Works, Met::Works]), [0_usize; 0]);
        assert_eq!(beside(&[says(CLOSED), Met::Works]), [0_usize; 0]);
    }

    #[test]
    fn what_a_person_wrote_right_under_stays_and_what_they_were_told_first() {
        let (note, answer) = (says("Now the tests."), says(CLOSED));
        // A word between two steps is none they wrote under for what it says.
        assert_eq!(stay(&[note, Met::Message, Met::Works, says("Done.")]), [3]);
        assert_eq!(stay(&[answer, Met::Message, Met::Works, says("Done.")]), [0, 3]);
        // They were asked something, and wrote instead.
        assert_eq!(stay(&[note, Met::Asks, Met::Pause, Met::Message, Met::Works, says("Done.")]), [0, 5]);
        // The first words after theirs answer them, however short; not those
        // that only say what comes next.
        assert_eq!(stay(&[Met::Works, Met::Message, says("Yes, both."), Met::Works, says("On the way."), Met::Works, says("Done.")]), [2, 6]);
        assert_eq!(stay(&[Met::Works, Met::Message, says("Let me check both."), Met::Works, says("Yes, both."), Met::Works, says("Done.")]), [4, 6]);
        assert_eq!(stay(&[Met::Works, Met::Message, says("İkisine de bakıyorum:"), Met::Works, says("Evet, ikisi de."), Met::Works, says("Bitti.")]), [4, 6]);
    }

    #[test]
    fn of_words_before_the_agent_went_on_by_itself_an_answer_stays() {
        assert_eq!(stay(&[Met::Agent, says("Waiting for the reports."), Met::Woke, says("One is here."), Met::Woke, says("All three agree.")]), [5]);
        assert_eq!(stay(&[says(CLOSED), Met::Agent, Met::Woke, says("One is here."), Met::Woke, says("All three agree.")]), [0, 5]);
        assert_eq!(stay(&[]), [0_usize; 0]);
        assert_eq!(stay(&[Met::Works, Met::Message]), [0_usize; 0]);
    }

    #[test]
    fn words_that_only_say_what_comes_next_are_known() {
        for text in ["Let me check the tests.", "Now let me look at it", "I'll run them again", "I’m going to fix the parser", "I am still waiting for the build", "I'm now reading the log", "Now I'll stop the server.", "Şimdi testleri çalıştırıyorum:"] {
            assert!(Words::of(text).next, "{text}");
        }
        for text in ["Let me know what you think.", "Let me be clear: it fails.", "Let me briefly summarize", "Let me take a moment to explain", "I'm confident it works", "I checked it", "I'll be brief", "In short, it runs.", "Letme", "I'm testy"] {
            assert!(!Words::of(text).next, "{text}");
        }
        for text in ["## Done", "```\nx\n```", "| a | b |", "- one\n- two", "1. one\n2. two"] {
            assert!(!Words::of(text).short && !Words::of(text).next, "{text}");
        }
        assert!(Words::of("- one").short && Words::of("#1 is done").short && Words::of("Yes.").short);
    }
}
