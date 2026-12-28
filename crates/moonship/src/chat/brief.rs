//! What another agent is told of a conversation it continues (0.29): the
//! first message whole, the last turns whole, each turn between them in a
//! line, and what files each changed. It goes with the person's first
//! message to the new agent, before their words, which are never cut.

use super::js::J;

/// The most a brief holds, in bytes: about 12,000 tokens.
pub const MOST: usize = 48 << 10;
/// How many of the last turns go whole.
const LAST: usize = 4;
/// The most of one message or answer that goes whole.
const ONE: usize = 12 << 10;
/// The most of a line for a turn between.
const LINE: usize = 240;

/// One turn: what the person said, what the agent answered, what it did.
#[derive(Default)]
struct Said {
    asked: String,
    answered: String,
    steps: usize,
    files: u64,
}

/// The brief of the conversation in `items` with the agent named `name`,
/// in `folder`.
pub fn brief(name: &str, folder: &str, items: &[J]) -> String {
    let first = format!(
        "You are taking over a conversation the person had with {name} in this folder ({folder}). What was said is below; the files are as {name} left them, and Git shows what changed. Go on from there with the person's message at the end.\n"
    );
    after(first, name, items)
}

/// The brief of the conversation in `items` with the same agent, where it goes
/// on in folder `to` and was in `from`: one that cannot take its conversation
/// there begins there with this.
pub fn moved(name: &str, from: &str, to: &str, items: &[J]) -> String {
    let first = format!(
        "You go on with a conversation the person had with {name} in another folder. It was in {from}; from now on it is in {to}, where you are. What was said is below. What was made before is where it was: a path below is one in {from} unless it says otherwise. Go on from there with the person's message at the end.\n"
    );
    after(first, name, items)
}

/// What was said in `items`, behind the words that say what it is.
fn after(mut out: String, name: &str, items: &[J]) -> String {
    let turns = turns(items);
    let Some((first, rest)) = turns.split_first() else { return out };
    out.push_str("\n## The first message\n\n");
    out.push_str(&cut(&first.asked, ONE));
    out.push('\n');
    if !first.answered.is_empty() && rest.is_empty() {
        out.push_str(&format!("\n{name} answered:\n\n{}\n", cut(&first.answered, ONE)));
    }
    if rest.is_empty() {
        return within(out);
    }
    // The last turns whole, as many as fit; the rest in a line each.
    let mut whole: Vec<String> = Vec::new();
    let mut size = out.len();
    for said in rest.iter().rev().take(LAST) {
        let mut text = format!("The person:\n\n{}\n", cut(&said.asked, ONE));
        if !said.answered.is_empty() {
            text.push_str(&format!("\n{name}:\n\n{}\n", cut(&said.answered, ONE)));
        }
        if said.files > 0 {
            text.push_str(&format!("\n(It changed {}.)\n", count(said.files, "file")));
        }
        if size + text.len() > MOST * 3 / 4 && !whole.is_empty() {
            break;
        }
        size += text.len();
        whole.push(text);
    }
    let between = &rest[..rest.len() - whole.len()];
    if !between.is_empty() {
        out.push_str("\n## Between, in short\n\n");
        for (n, said) in between.iter().enumerate() {
            let mut line = format!("- The person: {}", sentence(&said.asked, LINE));
            if !said.answered.is_empty() {
                line.push_str(&format!(" {name}: {}", sentence(&said.answered, LINE)));
            }
            if said.files > 0 {
                line.push_str(&format!(" (changed {})", count(said.files, "file")));
            } else if said.steps > 0 {
                line.push_str(&format!(" ({})", count(said.steps as u64, "step")));
            }
            line.push('\n');
            if out.len() + line.len() + size > MOST {
                out.push_str(&format!("- And {} more turns.\n", between.len() - n));
                break;
            }
            out.push_str(&line);
        }
    }
    out.push_str("\n## The last turns, whole\n\n");
    for text in whole.into_iter().rev() {
        out.push_str(&text);
        out.push('\n');
    }
    within(out)
}

/// The turns of `items`, in order: each begins with a message of the
/// person's that began a turn.
fn turns(items: &[J]) -> Vec<Said> {
    let mut all: Vec<Said> = Vec::new();
    let mut by_turn: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for item in items {
        match (item.str("kind"), item.str("turn")) {
            (Some("user"), None) => all.push(Said { asked: item.str("text").unwrap_or_default().to_owned(), ..Said::default() }),
            (Some("turn"), _) => {
                let at = all.len().checked_sub(1);
                if let (Some(id), Some(at)) = (item.str("id"), at) {
                    by_turn.insert(id, at);
                    all[at].files = super::several::sums(item)[0].unwrap_or_default();
                }
            }
            (Some(kind), Some(turn)) => {
                let Some(said) = by_turn.get(turn).and_then(|&at| all.get_mut(at)) else { continue };
                match kind {
                    "text" => {
                        if !said.answered.is_empty() {
                            said.answered.push_str("\n\n");
                        }
                        said.answered.push_str(&super::visuals::line::without(item.str("text").unwrap_or_default()));
                    }
                    "step" => said.steps += 1,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    all.retain(|said| !said.asked.trim().is_empty() || !said.answered.trim().is_empty());
    all
}

fn count(n: u64, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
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
    if text.len() <= MOST { text } else { cut(&text, MOST) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(json: &str) -> J {
        J::parse(json).unwrap()
    }

    #[test]
    fn a_page_drawn_into_an_answer_is_no_word_of_it() {
        let drew = |n: usize| item(&format!(r#"{{"id":"a{n}","kind":"text","turn":"t{n}","text":"Answer {n}:\n\n::moonship-visual{{file=\"a.html\" title=\"Latency\"}}\n\nThe north is slowest."}}"#));
        let asked = |n: usize| item(&format!(r#"{{"id":"u{n}","kind":"user","text":"Question {n}."}}"#));
        let items: Vec<J> = (0..5).flat_map(|n| [asked(n), item(&format!(r#"{{"id":"t{n}","kind":"turn"}}"#)), drew(n)]).collect();
        let brief = brief("Claude Code", "/work", &items);
        assert!(!brief.contains("moonship-visual") && brief.contains("Answer 4:\n\nThe north is slowest."), "{brief}");
    }

    #[test]
    fn a_long_conversation_goes_whole_at_its_ends_and_in_lines_between_within_the_budget() {
        let mut items = Vec::new();
        for n in 0..40 {
            items.push(item(&format!(r#"{{"id":"u{n}","kind":"user","text":"Question {n}. More words here."}}"#)));
            items.push(item(&format!(r#"{{"id":"t{n}","kind":"turn","files":{}}}"#, n % 3)));
            let long = "x".repeat(if n == 39 { 20_000 } else { 50 });
            items.push(item(&format!(r#"{{"id":"a{n}","kind":"text","turn":"t{n}","text":"Answer {n}. {long}"}}"#)));
        }
        let brief = brief("Claude Code", "/work", &items);
        assert!(brief.len() <= MOST);
        assert!(brief.contains("## The first message\n\nQuestion 0. More words here."));
        // Between, a line each; the last whole, and a long answer cut.
        assert!(brief.contains("- The person: Question 5. Claude Code: Answer 5. (changed 2 files)"));
        assert!(brief.contains("The person:\n\nQuestion 39. More words here."));
        assert!(brief.contains('…'));
        assert!(!brief.contains("- The person: Question 39."));
    }
}
