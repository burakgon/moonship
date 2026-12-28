//! What works in the background ends with the agent's program (0.51): how a
//! note names it. It is made where the program of a chat of our own is seen to
//! end (`talk/lost.rs`), and read in the record of a conversation that goes on
//! in its Terminal (`drive/transcript/lost.rs`).

use super::js::J;

/// What the note is of.
pub const OF: &str = "lost";
/// The most names in it, and letters in one.
const NAMES: usize = 4;
const NAME: usize = 60;

/// The names of `items`, what their agent said of a command before the
/// command itself, and how many more there are.
pub fn names(items: &[J]) -> (String, usize) {
    let name = |item: &J| {
        let said = item.str("about").or(item.str("what")).or(item.str("title")).unwrap_or_default();
        let line = said.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.chars().count() <= NAME { line } else { format!("{}…", line.chars().take(NAME - 1).collect::<String>().trim_end()) }
    };
    let names: Vec<String> = items.iter().take(NAMES).map(name).collect();
    (names.join(", "), items.len().saturating_sub(NAMES))
}

/// The note of `items`, which `agent` had at work as its program ended, the
/// agents that worked for it first; `before` is what else there is to say.
pub fn note(id: &str, before: &str, agent: &str, mut items: Vec<J>) -> J {
    items.sort_by_key(|item| item.str("verb") != Some("agent"));
    let (names, more) = names(&items);
    let said = format!("What {agent} had at work in the background ended with it: {names}.");
    let more = if more > 0 { format!("{more} more ended too.") } else { String::new() };
    let steps = items.iter().filter_map(|item| item.str("id")).map(J::from).collect();
    let text = [before, &said, &more].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    J::obj().with("id", id).with("kind", "note").with("tone", "warn").with("of", OF).with("text", text).with("lost", J::Arr(steps))
}
