//! What an agent is told of a conversation it was not in: another one that
//! continues it (0.29), or the one it began from, of what was said in a copy of
//! it since (0.52). A short one goes whole; of a long one the first message and
//! the last turns whole, each turn between them in a line. With each turn go
//! the files it changed, how its tests and checks ended and what the person
//! decided in it, and with the last, where it was cut off, what it had done
//! until then. It goes with the person's first message to the new agent, before
//! their words, which are never cut.

use super::js::J;
use super::ran;
use super::whole::Whole;
use std::collections::HashMap;

/// The most a brief holds, in bytes: about 12,000 tokens.
pub const MOST: usize = 48 << 10;
/// How many of the last turns go whole, at least.
const LAST: usize = 4;
/// The most of one message or answer that goes whole.
const ONE: usize = 12 << 10;
/// The most of a line for a turn between.
const LINE: usize = 240;
/// How many of the last steps of a turn that was cut off are told, and of the
/// files that one changed.
const STEPS: usize = 40;
const NAMED: usize = 12;
/// The most of its last answer that is told beside a brief.
const LAST_WORDS: usize = 4 << 10;

/// One part of what was said: a message of the person's, what the agent
/// answered to it and what it did.
#[derive(Default)]
struct Said {
    asked: String,
    /// What the person chose, allowed or refused with words of their own.
    decided: Vec<String>,
    answered: String,
    /// Where in that the words begin that stand behind all steps before them.
    last: usize,
    /// A step came behind those.
    stepped: bool,
    /// What was done, a line each.
    steps: Vec<String>,
    /// The turn it is a part of: one that was written into was answered in the
    /// same.
    turn: Option<String>,
}

/// What is known of a turn once it ended.
#[derive(Default)]
struct Turn {
    files: u64,
    named: Vec<String>,
    /// How its tests and checks ended.
    ran: Option<String>,
    /// How it was cut off, if it was.
    cut: Option<&'static str>,
}

/// The conversation a brief is of: what its agent is called, the folder it
/// works in, and by what the agent and Moonship know it (`chat read`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Of<'a> {
    pub name: &'a str,
    pub folder: &'a str,
    pub agent: &'a str,
    pub session: &'a str,
}

/// The brief of the conversation in `items` for another agent that goes on with
/// it in the same folder.
pub fn brief(of: &Of, items: &[J]) -> String {
    after(taking_over(of), of, items)
}

fn taking_over(Of { name, folder, .. }: &Of) -> String {
    format!(
        "You are taking over a conversation the person had with {name} in this folder ({folder}). What was said is below; the files are as {name} left them, and Git shows what changed. Go on from there with the person's message at the end.\n"
    )
}

/// As `{"do":"brief"}` is answered: the brief of all of a conversation, or of
/// what was said in one `since` it began as a copy of another, with how many
/// messages of the person's it tells of, what that conversation is called and,
/// where it works in a folder of its own, on which branch.
pub fn told(whole: &Whole, since: bool) -> Result<J, String> {
    const NOTHING: &str = "Nothing was said in it yet.";
    let (session, called) = (whole.says("session"), whole.called());
    let of = Of { name: Some(whole.says("name")).filter(|name| !name.is_empty()).unwrap_or("the agent"), folder: whole.says("folder"), agent: whole.says("agent"), session };
    let from = whole.head.get("from").filter(|from| matches!(from, J::Obj(_)));
    let (text, turns) = if since {
        let from = from.ok_or("This conversation did not begin from another one.")?;
        self::since(&of, called.as_deref().unwrap_or("a conversation of its own"), from, &whole.items).ok_or(NOTHING)?
    } else {
        let (all, turns) = parts(&whole.items);
        if all.is_empty() {
            return Err(NOTHING.into());
        }
        (told_of(taking_over(&of), &of, &all, &turns, whole.begins()), messages(&all))
    };
    let mut told = J::obj().with("text", text).with("turns", turns).with("name", called.unwrap_or_else(|| format!("A conversation with {}", of.name)));
    if let Some(branch) = from.and_then(|from| from.str("branch")) {
        told.set("branch", branch);
    }
    told.set("last", last(&whole.items));
    Ok(told)
}

/// What came of a conversation, for a person who holds it against others
/// (0.53): its last answer, and how the tests and checks ended that ran last,
/// with whether they are good. An answer is what was said behind the last
/// step: “I look at it.” in front of one is none, unless the turn ended with
/// nothing said after it.
fn last(items: &[J]) -> J {
    let (all, _) = parts(items);
    let ended = |turn: &Option<String>| items.iter().any(|item| item.str("kind") == Some("turn") && item.str("id") == turn.as_deref() && item.str("end") == Some("done"));
    let answer = all.iter().rev().filter(|said| !said.stepped || ended(&said.turn)).map(|said| said.answered[said.last..].trim()).find(|answer| !answer.is_empty()).unwrap_or_default();
    let ran = items.iter().rev().filter(|item| item.str("kind") == Some("turn") && item.get("in").is_none()).filter_map(|turn| turn.get("ran")).find(|ran| outcome(ran).is_some());
    let mut told = J::obj().with("answer", cut(answer, LAST_WORDS));
    if let Some(ran) = ran {
        told.set("ran", ran::words(ran).unwrap_or_default());
        told.set("well", ran.str("line") == Some("passed"));
    }
    told
}

/// The brief of the conversation in `items` with the same agent, where it goes
/// on in folder `to` and was in `from`: one that cannot take its conversation
/// there begins there with this.
pub fn moved(name: &str, from: &str, to: &str, items: &[J]) -> String {
    let first = format!(
        "You go on with a conversation the person had with {name} in another folder. It was in {from}; from now on it is in {to}, where you are. What was said is below. What was made before is where it was: a path below is one in {from} unless it says otherwise. Go on from there with the person's message at the end.\n"
    );
    after(first, &Of { name, folder: from, ..Of::default() }, items)
}

/// What was said in the copy in `items` since it began, for the agent of the
/// conversation that it began from, and how many messages of the person's that
/// is: nothing of one in which nothing was said yet. `called` is its name and
/// `from` what its head says of where it comes from.
pub fn since(of: &Of, called: &str, from: &J, items: &[J]) -> Option<(String, usize)> {
    let began = items.iter().rposition(|item| item.str("id").is_some_and(super::kin::began_at))?;
    let (above, below) = (&items[..began], &items[began + 1..]);
    let (all, turns) = parts(below);
    if all.is_empty() {
        return None;
    }
    // Where in the conversation that was: behind an answer it has as well.
    let answer = above.iter().rfind(|item| item.str("kind") == Some("text") && item.get("in").is_none()).and_then(|item| item.str("text")).map(super::show::sentence).filter(|text| !text.is_empty());
    let place = answer.map(|text| format!(", after the answer that says “{}”", cut(&text, 120))).unwrap_or_default();
    let mut out = match from.str("as") {
        Some("side") => format!("The person asked a side question about this conversation{place}, in a conversation of its own. What was said there, which nobody said here:\n"),
        Some("continue") => format!("The person went on with this conversation with {}{place}, in a conversation of its own, “{called}”. What was said there, which nobody said here:\n", of.name),
        _ => format!("The person went on in a copy of this conversation{place}, “{called}”. What was said there, which nobody said here:\n"),
    };
    if let Some(branch) = from.str("branch") {
        out.push_str(&format!("\nIt works in a folder of its own, {}, on branch {branch}: the files it changed are there and not here.\n", of.folder));
    }
    Some((told_of(out, of, &all, &turns, false), messages(&all)))
}

/// What was said in `items` while the agent that is told it was away from the
/// conversation: another one answered there.
pub fn meanwhile(of: &Of, items: &[J]) -> String {
    let (all, turns) = parts(items);
    let first = format!(
        "You take up this conversation again. The person went on in it with {} since your last answer, in the same folder ({}). What was said meanwhile, which you have not heard, is below; the files are as they were left, and Git shows what changed. Go on from there with the person's message at the end.\n",
        of.name, of.folder
    );
    told_of(first, of, &all, &turns, false)
}

/// How many messages of the person's are among them.
fn messages(all: &[Said]) -> usize {
    all.iter().filter(|said| !said.asked.trim().is_empty()).count()
}

/// What was said in `items`, behind the words that say what it is.
fn after(out: String, of: &Of, items: &[J]) -> String {
    let (all, turns) = parts(items);
    told_of(out, of, &all, &turns, true)
}

/// `all`, behind `out`: whole where that is not long, else the first and the
/// last of it whole. `first` is whether what was asked first is what all the
/// rest is about.
fn told_of(mut out: String, of: &Of, all: &[Said], turns: &HashMap<String, Turn>, first: bool) -> String {
    if all.is_empty() {
        return out;
    }
    // What is known of a turn stands under the last that was said in it.
    let facts = |at: usize| all[at].turn.as_ref().filter(|turn| !all[at + 1..].iter().any(|later| later.turn.as_ref() == Some(turn))).and_then(|turn| turns.get(turn));
    let whole = |at: usize| all[at].whole(of.name, facts(at), at + 1 == all.len());
    let texts: Vec<String> = (0..all.len()).rev().map(whole).scan(out.len(), |size, text| {
        *size += text.len() + 1;
        (*size <= MOST * 3 / 4).then_some(text)
    }).collect();
    if texts.len() == all.len() {
        out.push_str("\n## What was said\n\n");
        for text in texts.into_iter().rev() {
            out.push_str(&text);
            out.push('\n');
        }
        return out;
    }
    let mut from = 0;
    if first {
        out.push_str("\n## The first message\n\n");
        out.push_str(&cut(&all[0].asked, ONE));
        out.push('\n');
        from = 1;
    }
    // The last whole: four of them, or as many as leave room for a line of
    // each before.
    let (mut last, mut size) = (Vec::new(), out.len());
    for at in (from..all.len()).rev() {
        let text = whole(at);
        let most = if last.len() < LAST { MOST * 3 / 4 } else { MOST / 2 };
        if size + text.len() > most && !last.is_empty() {
            break;
        }
        size += text.len();
        last.push(text);
    }
    let between = from..all.len() - last.len();
    if !between.is_empty() {
        out.push_str("\n## Between, in short\n\n");
        for at in between.clone() {
            let line = all[at].line(of.name, facts(at));
            if out.len() + line.len() + size > MOST - 1024 {
                out.push_str(&format!("- And {} more.\n", between.end - at));
                break;
            }
            out.push_str(&line);
        }
    }
    out.push_str("\n## The last turns, whole\n\n");
    for text in last.into_iter().rev() {
        out.push_str(&text);
        out.push('\n');
    }
    // What is left out can be looked up.
    if !of.session.is_empty() {
        out = cut(&out, MOST - 512);
        out.push_str(&format!("\n(This is not all of it. `moonship chat read --all {}:{}` prints the whole conversation, with every step.)\n", of.agent, of.session));
    }
    within(out)
}

impl Said {
    /// All of it: what was asked, decided, answered and done.
    fn whole(&self, name: &str, turn: Option<&Turn>, last: bool) -> String {
        let mut text = if self.asked.trim().is_empty() { String::new() } else { format!("The person:\n\n{}\n", cut(&self.asked, ONE)) };
        if !self.decided.is_empty() {
            text.push_str(&format!("\nWhat the person decided:\n\n{}\n", self.decided.join("\n")));
        }
        if !self.answered.is_empty() {
            text.push_str(&format!("\n{name}:\n\n{}\n", cut(&self.answered, ONE)));
        }
        let Some(turn) = turn else { return text };
        if let Some(cut) = turn.cut.filter(|_| last) {
            text.push_str(&format!("\n({cut}"));
            if self.steps.is_empty() {
                text.push_str(" It had done nothing yet.)\n");
            } else {
                text.push_str(" What it had done by then:\n");
                let left = self.steps.len().saturating_sub(STEPS);
                if left > 0 {
                    text.push_str(&format!("- {left} more before these\n"));
                }
                self.steps[left..].iter().for_each(|step| text.push_str(&format!("- {step}\n")));
                text.push_str(")\n");
            }
        }
        if let Some(outcome) = turn.outcome() {
            text.push_str(&format!("\n({outcome})\n"));
        }
        text
    }

    /// The same in a line.
    fn line(&self, name: &str, turn: Option<&Turn>) -> String {
        let mut line = if self.asked.trim().is_empty() { "-".to_owned() } else { format!("- The person: {}", sentence(&self.asked, LINE)) };
        if !self.answered.is_empty() {
            line.push_str(&format!(" {name}: {}", sentence(&self.answered, LINE)));
        }
        let ran = turn.and_then(|turn| turn.ran.clone());
        let files = turn.map_or(0, |turn| turn.files);
        let done = match (files, self.steps.len()) {
            (0, 0) => None,
            (0, steps) => Some(ran::many(steps as u64, "step")),
            (files, _) => Some(format!("changed {}", ran::many(files, "file"))),
        };
        let facts: Vec<String> = done.into_iter().chain(ran).collect();
        if !facts.is_empty() {
            line.push_str(&format!(" ({})", facts.join("; ")));
        }
        line.push('\n');
        line
    }
}

impl Turn {
    fn of(item: &J) -> Turn {
        // One that still goes on as this is told is no whole answer either.
        let cut = match item.str("end") {
            Some("done") => None,
            Some("stopped") => Some("The person stopped this turn."),
            Some("failed") => Some("This turn failed before it was done."),
            _ => Some("This turn did not come to its end."),
        };
        Turn { files: super::several::sums(item)[0].unwrap_or_default(), named: super::several::files_named(item), ran: item.get("ran").and_then(outcome), cut }
    }

    /// The files it changed, and how what it ran ended.
    fn outcome(&self) -> Option<String> {
        let named = &self.named[..self.named.len().min(NAMED)];
        let more = self.files.saturating_sub(named.len() as u64);
        let changed = match (self.files, named) {
            (0, _) => None,
            (files, []) => Some(format!("It changed {}.", ran::many(files, "file"))),
            (_, named) => Some(format!("It changed {}{}.", named.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() })),
        };
        let all: Vec<String> = changed.into_iter().chain(self.ran.as_ref().map(|ran| format!("{ran}."))).collect();
        (!all.is_empty()).then(|| all.join(" "))
    }
}

/// How the tests and checks of a turn ended, with the command that says so:
/// nothing where none ran, as how many others did is no outcome.
fn outcome(ran: &J) -> Option<String> {
    let words = ran::words(ran).filter(|_| !matches!(ran.str("line"), Some("commands" | "pictures" | "answers")))?;
    let run = ran.arr("runs").first().and_then(|run| run.str("what")).filter(|what| !what.is_empty());
    Some(run.map_or_else(|| words.clone(), |run| format!("{words} (`{}`)", cut(run, LINE))))
}

/// What was said in `items`, in order: each part begins with a message of the
/// person's; and what is known of each turn. What a sub-agent said and did is
/// told by its agent.
fn parts(items: &[J]) -> (Vec<Said>, HashMap<String, Turn>) {
    let mut all: Vec<Said> = Vec::new();
    let mut turns: HashMap<String, Turn> = HashMap::new();
    // Which turn had begun as each part was written.
    let mut running: Option<String> = None;
    for item in items.iter().filter(|item| item.get("in").is_none()) {
        let kind = item.str("kind").unwrap_or_default();
        if kind == "user" {
            // What waits, or did not go, was not said to it. One that was sent
            // into a turn names that.
            if !matches!(item.str("state"), Some("waiting" | "failed")) {
                all.push(Said { asked: asked(item), turn: item.str("turn").map(str::to_owned), ..Said::default() });
            }
            continue;
        }
        if kind == "turn" {
            let Some(id) = item.str("id") else { continue };
            turns.insert(id.to_owned(), Turn::of(item));
            running = Some(id.to_owned());
            // One the agent began by itself is answered under no message.
            if all.last().is_none_or(|said| said.turn.is_some()) {
                all.push(Said::default());
            }
            if let Some(said) = all.last_mut() {
                said.turn = Some(id.to_owned());
            }
            continue;
        }
        let Some(turn) = item.str("turn") else { continue };
        // A message written into the turn is answered from there on.
        let within = |said: &Said| said.turn.as_deref() == Some(turn) || said.turn.is_none() && running.as_deref() == Some(turn);
        let Some(said) = all.iter_mut().rev().find(|said| within(said)) else { continue };
        said.turn.get_or_insert_with(|| turn.to_owned());
        said.stepped |= kind == "step";
        match kind {
            "text" => {
                if std::mem::take(&mut said.stepped) {
                    said.last = said.answered.len();
                }
                if !said.answered.is_empty() {
                    said.answered.push_str("\n\n");
                }
                said.answered.push_str(&super::visuals::line::without(item.str("text").unwrap_or_default()));
            }
            "step" if item.str("state") != Some("doing") || item.flag("background") => said.steps.push(step(item)),
            "ask" => said.decided.extend(decided(item)),
            _ => {}
        }
    }
    all.retain(|said| !said.asked.trim().is_empty() || !said.answered.trim().is_empty());
    // One that was written into, and cut off, had done what it did before that
    // as well.
    if let Some((last, before)) = all.split_last_mut()
        && let Some(turn) = last.turn.clone().filter(|turn| turns.get(turn).is_some_and(|turn| turn.cut.is_some()))
    {
        let mut steps: Vec<String> = before.iter().filter(|said| said.turn.as_ref() == Some(&turn)).flat_map(|said| said.steps.iter().cloned()).collect();
        steps.append(&mut last.steps);
        last.steps = steps;
    }
    (all, turns)
}

/// The words of a message, with the files that went along by their paths: they
/// are on this computer still.
fn asked(item: &J) -> String {
    let mut text = item.str("text").unwrap_or_default().trim().to_owned();
    for path in item.arr("files").iter().filter_map(|file| file.str("path")).filter(|path| !path.is_empty()) {
        text.push_str(&format!("{}[Attached file: {path}]", if text.is_empty() { "" } else { "\n\n" }));
    }
    text
}

/// A step in a line: "Ran cargo test (exit 101)".
pub(super) fn step(item: &J) -> String {
    let what = item.str("what").unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    let line = format!("{} {}", item.str("title").unwrap_or("Step"), cut(&what, LINE));
    format!("{}{}", line.trim(), facts(item))
}

/// How a step went, behind its line: " (+3 −1)", " (exit 101)".
pub(super) fn facts(item: &J) -> String {
    let exit = item.num("exit").filter(|exit| *exit != 0.0).map(|exit| format!("exit {exit}"));
    let changed = item.num("add").zip(item.num("del")).map(|(add, del)| format!("+{add} −{del}"));
    let how = match item.str("state") {
        Some("failed") if exit.is_none() => Some("failed".to_owned()),
        Some("stopped") => Some("stopped".to_owned()),
        Some("refused") => Some("not allowed".to_owned()),
        Some("doing") => Some("still going on".to_owned()),
        _ => None,
    };
    let all: Vec<String> = changed.into_iter().chain(exit).chain(how).collect();
    if all.is_empty() { String::new() } else { format!(" ({})", all.join(", ")) }
}

/// What the person said to a question of the agent's, a line for each, and with
/// words of their own to whatever else it asked: a yes or a no alone says
/// nothing that the steps do not.
pub(super) fn decided(item: &J) -> Vec<String> {
    let Some(answer) = item.get("answer").filter(|_| item.str("state") == Some("answered")) else { return Vec::new() };
    let one_line = |text: &str| cut(&text.split_whitespace().collect::<Vec<_>>().join(" "), LINE * 4);
    let questions = item.arr("questions").iter().filter_map(|question| {
        let id = question.str("id")?;
        let name = |choice: &J| {
            let choice = choice.as_str()?;
            Some(question.arr("choices").iter().find(|one| one.str("id") == Some(choice)).and_then(|one| one.str("name")).unwrap_or(choice).to_owned())
        };
        let chosen: Vec<String> = answer.get("answers").map(|answers| answers.arr(id)).unwrap_or_default().iter().filter_map(name).collect();
        let note = answer.get("notes").and_then(|notes| notes.str(id)).filter(|note| !note.trim().is_empty());
        if chosen.is_empty() && note.is_none() {
            return None;
        }
        let note = note.map(|note| if chosen.is_empty() { one_line(note) } else { format!(" ({})", one_line(note)) }).unwrap_or_default();
        Some(format!("- {} {}{note}", one_line(question.str("title").unwrap_or_default()), chosen.iter().map(|chosen| one_line(chosen)).collect::<Vec<_>>().join(", ")))
    });
    let words = answer.str("words").filter(|words| !words.trim().is_empty()).map(|words| format!("- {} {}", one_line(&super::show::asked(item)), one_line(words)));
    questions.chain(words).collect()
}

/// The first sentence of `text`, at most `most` bytes, on one line.
fn sentence(text: &str, most: usize) -> String {
    let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = line.find(". ").map_or(line.len(), |at| at + 1);
    cut(&line[..end], most)
}

/// `text` up to `most` bytes, cut at a character and marked where it was.
fn cut(text: &str, most: usize) -> String {
    let text = text.trim();
    if text.len() <= most {
        return text.to_owned();
    }
    let mut end = most;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// The whole brief, never more than `MOST`.
fn within(text: String) -> String {
    if text.len() <= MOST { text } else { cut(&text, MOST - 4) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: Of = Of { name: "Claude Code", folder: "/work", agent: "claude", session: "" };

    fn item(json: &str) -> J {
        J::parse(json).unwrap()
    }

    #[test]
    fn a_page_drawn_into_an_answer_is_no_word_of_it() {
        let drew = |n: usize| item(&format!(r#"{{"id":"a{n}","kind":"text","turn":"t{n}","text":"Answer {n}:\n\n::moonship-visual{{file=\"a.html\" title=\"Latency\"}}\n\nThe north is slowest."}}"#));
        let asked = |n: usize| item(&format!(r#"{{"id":"u{n}","kind":"user","text":"Question {n}."}}"#));
        let items: Vec<J> = (0..5).flat_map(|n| [asked(n), item(&format!(r#"{{"id":"t{n}","kind":"turn"}}"#)), drew(n)]).collect();
        let brief = brief(&CLAUDE, &items);
        assert!(!brief.contains("moonship-visual") && brief.contains("Answer 4:\n\nThe north is slowest."), "{brief}");
    }

    #[test]
    fn a_long_conversation_goes_whole_at_its_ends_and_in_lines_between_within_the_budget() {
        let mut items = Vec::new();
        for n in 0..40 {
            items.push(item(&format!(r#"{{"id":"u{n}","kind":"user","text":"Question {n}. More words here."}}"#)));
            items.push(item(&format!(r#"{{"id":"t{n}","kind":"turn","files":{}}}"#, n % 3)));
            let long = "x".repeat(if n == 39 { 20_000 } else { 2_000 });
            items.push(item(&format!(r#"{{"id":"a{n}","kind":"text","turn":"t{n}","text":"Answer {n}. {long}"}}"#)));
        }
        let brief = brief(&Of { session: "s1", ..CLAUDE }, &items);
        assert!(brief.len() <= MOST);
        assert!(brief.contains("## The first message\n\nQuestion 0. More words here."));
        // Between, a line each; the last whole, and a long answer cut.
        assert!(brief.contains("- The person: Question 5. Claude Code: Answer 5. (changed 2 files)"));
        assert!(brief.contains("The person:\n\nQuestion 39. More words here."));
        assert!(brief.contains('…'));
        assert!(!brief.contains("- The person: Question 39."));
        // What is left out can be read.
        assert!(brief.contains("`moonship chat read --all claude:s1` prints the whole conversation"), "{brief}");
    }

    #[test]
    fn a_short_one_goes_whole_with_what_was_decided_in_it_and_how_it_ended() {
        let items = [
            r#"{"id":"u1","kind":"user","text":"The parser drops the last line.","files":[{"name":"log.txt","path":"/up/1/log.txt"}],"state":"sent"}"#,
            r#"{"id":"t1","kind":"turn","end":"done","files":14,"named":[{"path":"src/parse.rs"},{"path":"src/lex.rs"}],"ran":{"line":"failed","about":"tests","n":2,"of":14,"runs":[{"what":"cargo test"}]}}"#,
            r#"{"id":"a1","kind":"text","turn":"t1","text":"I look."}"#,
            r#"{"id":"k1","kind":"ask","turn":"t1","of":"choose","title":"Which one?","questions":[{"id":"q1","title":"Which one?","choices":[{"id":"a","name":"The lexer"},{"id":"b","name":"The parser"}]}],"state":"answered","answer":{"by":"Ada","answers":{"q1":["b"]},"notes":{"q1":"it is\nsmaller"}}}"#,
            r#"{"id":"k2","kind":"ask","turn":"t1","of":"allow","title":"Run this command?","code":"git push","state":"answered","answer":{"by":"Ada","choice":"deny","words":"Not on this branch"}}"#,
            r#"{"id":"k3","kind":"ask","turn":"t1","of":"allow","title":"Run this command?","code":"cargo test","state":"answered","answer":{"by":"Ada","choice":"allow"}}"#,
            r#"{"id":"u2","kind":"user","turn":"t1","text":"And the lexer?","state":"sent"}"#,
            r#"{"id":"s1","kind":"step","turn":"t1","title":"Ran","what":"cargo test","exit":101,"state":"failed"}"#,
            r#"{"id":"s2","kind":"step","turn":"t1","in":"s1","title":"Read","what":"a.rs","state":"done"}"#,
            r#"{"id":"a2","kind":"text","turn":"t1","text":"Both keep it now."}"#,
            r#"{"id":"u3","kind":"user","text":"Not yet","state":"waiting"}"#,
            r#"{"id":"u4","kind":"user","text":"Nor this","state":"failed"}"#,
        ];
        let brief = brief(&CLAUDE, &items.map(item));
        let (first, rest) = brief.split_once("\n## What was said\n\n").unwrap();
        assert!(first.starts_with("You are taking over a conversation the person had with Claude Code in this folder (/work)."));
        assert_eq!(
            rest,
            "The person:\n\nThe parser drops the last line.\n\n[Attached file: /up/1/log.txt]\n\nWhat the person decided:\n\n- Which one? The parser (it is smaller)\n- Run git push? Not on this branch\n\nClaude Code:\n\nI look.\n\n\
             The person:\n\nAnd the lexer?\n\nClaude Code:\n\nBoth keep it now.\n\n(It changed src/parse.rs, src/lex.rs and 12 more. 2 of 14 tests failed (`cargo test`).)\n\n"
        );
    }

    #[test]
    fn one_that_was_cut_off_says_what_it_had_done_until_then() {
        let step = |n: usize| item(&format!(r#"{{"id":"s{n}","kind":"step","turn":"t1","title":"Read","what":"src/{n}.rs","state":"done"}}"#));
        let mut items = vec![
            item(r#"{"id":"u1","kind":"user","text":"Mend the parser"}"#),
            item(r#"{"id":"t1","kind":"turn","end":"stopped"}"#),
            item(r#"{"id":"s0","kind":"step","turn":"t1","title":"Edited","what":"src/parse.rs","add":3,"del":1,"state":"done"}"#),
            // Written into it: what was done before that was done as well.
            item(r#"{"id":"u2","kind":"user","turn":"t1","text":"And the lexer"}"#),
            step(1),
            item(r#"{"id":"s9","kind":"step","turn":"t1","title":"Running","what":"cargo test","state":"doing"}"#),
        ];
        let told = brief(&CLAUDE, &items);
        assert!(told.ends_with("The person:\n\nAnd the lexer\n\n(The person stopped this turn. What it had done by then:\n- Edited src/parse.rs (+3 −1)\n- Read src/1.rs\n)\n\n"), "{told}");
        // Of many the last.
        items.extend((2..60).map(step));
        let told = brief(&CLAUDE, &items);
        assert!(told.contains("by then:\n- 20 more before these\n- Read src/20.rs\n") && told.contains("- Read src/59.rs\n)\n"), "{told}");
        let none = brief(&CLAUDE, &[item(r#"{"id":"u1","kind":"user","text":"Go"}"#), item(r#"{"id":"t1","kind":"turn","end":"failed"}"#)]);
        assert!(none.ends_with("The person:\n\nGo\n\n(This turn failed before it was done. It had done nothing yet.)\n\n"), "{none}");
    }

    #[test]
    fn a_copy_tells_the_one_it_is_of_what_was_said_in_it_since() {
        let whole = |head: &str, since: &[&str]| {
            let above = [r#"{"id":"u1","kind":"user","text":"The parser drops the last line."}"#, r#"{"id":"t1","kind":"turn","end":"done"}"#, r#"{"id":"a1","kind":"text","turn":"t1","text":"It keeps it now. Shall I go on?"}"#, r#"{"id":"from-i9","kind":"note","text":"Forked"}"#];
            Whole { head: item(head), items: above.iter().chain(since).map(|line| item(line)).collect(), ..Whole::default() }
        };
        let said = [r#"{"id":"u2","kind":"user","text":"Try the other way"}"#, r#"{"id":"t2","kind":"turn","end":"done"}"#, r#"{"id":"a2","kind":"text","turn":"t2","text":"That is slower."}"#];
        let fork = r#"{"agent":"claude","name":"Claude Code","folder":"/work/fork-1","session":"s2","title":"The other way","from":{"chat":"a","at":"i9","as":"fork","branch":"ms/fork-1"}}"#;
        let answer = told(&whole(fork, &said), true).unwrap();
        assert_eq!((answer.num("turns"), answer.str("name"), answer.str("branch")), (Some(1.0), Some("The other way"), Some("ms/fork-1")));
        assert_eq!(
            answer.str("text").unwrap(),
            "The person went on in a copy of this conversation, after the answer that says “It keeps it now.”, “The other way”. What was said there, which nobody said here:\n\n\
             It works in a folder of its own, /work/fork-1, on branch ms/fork-1: the files it changed are there and not here.\n\n\
             ## What was said\n\nThe person:\n\nTry the other way\n\nClaude Code:\n\nThat is slower.\n\n"
        );
        let of = |how: &str| fork.replace(r#""as":"fork","branch":"ms/fork-1""#, &format!(r#""as":"{how}""#));
        assert!(told(&whole(&of("side"), &said), true).unwrap().str("text").unwrap().starts_with("The person asked a side question about this conversation, after the answer"));
        assert!(told(&whole(&of("continue"), &said), true).unwrap().str("text").unwrap().starts_with("The person went on with this conversation with Claude Code, after the answer"));
        // All of it is what another agent goes on from.
        let all = told(&whole(fork, &said), false).unwrap();
        assert!(all.num("turns") == Some(2.0) && all.str("text").unwrap().contains("The person:\n\nThe parser drops the last line.\n"), "{all:?}");
        assert_eq!(all.get("last"), Some(&item(r#"{"answer":"That is slower."}"#)));
        // Nothing was said in it, and one that is no copy.
        assert_eq!(told(&whole(fork, &[]), true), Err("Nothing was said in it yet.".to_owned()));
        assert_eq!(told(&whole(r#"{"agent":"claude"}"#, &said), true), Err("This conversation did not begin from another one.".to_owned()));
    }

    #[test]
    fn beside_a_brief_stands_what_was_said_last_and_how_the_last_tests_ended() {
        let told = |lines: &[&str]| last(&lines.iter().map(|line| item(line)).collect::<Vec<_>>());
        let mut lines = vec![
            r#"{"id":"u1","kind":"user","text":"Mend it"}"#,
            r#"{"id":"t1","kind":"turn","end":"done","ran":{"line":"failed","about":"tests","n":2,"of":14}}"#,
            r#"{"id":"a1","kind":"text","turn":"t1","text":"Two still fail."}"#,
        ];
        assert_eq!(told(&lines), item(r#"{"answer":"Two still fail.","ran":"2 of 14 tests failed","well":false}"#));
        lines.extend([
            r#"{"id":"u2","kind":"user","text":"Go on"}"#,
            r#"{"id":"t2","kind":"turn","end":"done","ran":{"line":"passed","about":"tests","n":14}}"#,
            r#"{"id":"a2","kind":"text","turn":"t2","text":"All pass."}"#,
            // Commands that are no tests say nothing of them, and what is
            // answered now has no words yet.
            r#"{"id":"u3","kind":"user","text":"Commit it"}"#,
            r#"{"id":"t3","kind":"turn","ran":{"line":"commands","n":1}}"#,
        ]);
        assert_eq!(told(&lines), item(r#"{"answer":"All pass.","ran":"14 tests passed","well":true}"#));
        // What stands in front of a step is no answer while it works on.
        lines.extend([r#"{"id":"a3","kind":"text","turn":"t3","text":"I look."}"#, r#"{"id":"s3","kind":"step","turn":"t3","verb":"read","title":"notes.md","state":"done"}"#]);
        assert_eq!(told(&lines).str("answer"), Some("All pass."));
        lines.extend([r#"{"id":"a4","kind":"text","turn":"t3","text":"It is in."}"#, r#"{"id":"a5","kind":"text","turn":"t3","text":"Push it next."}"#]);
        assert_eq!(told(&lines).str("answer"), Some("It is in.\n\nPush it next."));
        assert_eq!(told(&[]), item(r#"{"answer":""}"#));
    }
}
