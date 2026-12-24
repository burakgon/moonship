//! What an agent tells of its conversation where it does not tell all:
//! how full it is and not what fills it, so that its Context panel holds
//! the total alone; its MCP servers, and not how each stands; and which
//! agents have types of sub-agents to list.

use super::holds::{servers, types};
use super::js::J;

/// In a driver's state, for this program alone: a turn ended well and the
/// agent told no total in it, so that it is not known to tell one.
pub const SILENT: &str = "silent";

/// Whether Moonship knows that `agent` tells how full its conversation is
/// by itself, in a chat, or followed in its Terminal (`follows`): then the
/// panel is there before the first message, and says that nothing was told
/// yet. Any other has it once it told.
fn tells(agent: &str, follows: bool) -> bool {
    match agent {
        "codex" => true,
        "pi" => !follows,
        "antigravity" => follows,
        "opencode" | "gemini" | "qwen" | "kimi" => true,
        _ => false,
    }
}

/// Whether `word` is in what a chat `can`.
fn says(can: &[J], word: &str) -> bool {
    can.iter().any(|can| can.as_str() == Some(word))
}

/// Whether the chat of `head` has a Context panel of the total alone, by
/// what its driver `told`: not where the agent tells what fills it. A
/// driver that knows of its agent that it tells the total says `room`
/// itself: that holds also while none is told, as after a Compact.
fn has_room(head: &J, told: &J) -> bool {
    let can = told.arr("can");
    !says(can, "context") && (says(can, "room") || told.get("context").is_some() || !told.flag(SILENT) && tells(head.str("agent").unwrap_or_default(), told.flag("follows")))
}

/// Adds to what a chat `can` the panels that hang on what its agent tells:
/// `room`, the total alone, `servers`, its MCP servers without the state of
/// any (one that tells it says `mcp`), and `agents`, its types of sub-agents.
pub fn offer(head: &J, told: &J, can: &mut Vec<J>) {
    let agent = head.str("agent").unwrap_or_default();
    if has_room(head, told) && !says(can, "room") {
        can.push(J::from("room"));
    }
    if servers::untold(agent, told.flag("follows")) && !says(can, "mcp") {
        can.push(J::from("servers"));
    }
    if types::has(agent) {
        can.push(J::from("agents"));
    }
}

/// The answer to `request` where it asks how full a conversation is whose
/// agent tells the total alone: as it was told last, without asking the
/// agent, so that a Terminal it went on in is not asked for either. The
/// tokens and cost of the whole conversation go with it.
pub fn total(head: &J, told: &J, request: &J) -> Option<J> {
    if (request.str("do"), request.str("at")) != (Some("look"), Some("context")) || !has_room(head, told) {
        return None;
    }
    let mut answer = match told.get("context") {
        Some(J::Obj(members)) => J::Obj(members.clone()),
        _ => J::obj(),
    };
    if let Some(usage) = told.get("usage") {
        answer.set("usage", usage.clone());
    }
    Some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn can(agent: &str, told: &str) -> Vec<String> {
        let told = J::parse(told).unwrap();
        let mut can = told.arr("can").to_vec();
        offer(&J::obj().with("agent", agent), &told, &mut can);
        can.iter().filter_map(J::as_str).map(str::to_owned).collect()
    }

    #[test]
    fn the_total_alone_is_offered_where_the_agent_tells_it_and_never_beside_its_kinds() {
        // From the start, where it is known to tell it.
        for (agent, there) in [("codex", true), ("pi", true), ("opencode", true), ("gemini", true), ("qwen", true), ("kimi", true), ("claude", false), ("droid", false), ("auggie", false), ("cline", false), ("antigravity", false)] {
            assert_eq!(can(agent, "{}").contains(&"room".to_owned()), there, "{agent}");
            // Whoever told one has it.
            assert!(can(agent, r#"{"context":{"used":1,"of":2},"silent":true}"#).contains(&"room".to_owned()), "{agent}");
            assert!(!can(agent, r#"{"can":["context"],"context":{"used":1,"of":2}}"#).contains(&"room".to_owned()), "{agent}");
        }
        // One that ended a turn without it has it no longer.
        assert!(!can("kimi", r#"{"silent":true}"#).contains(&"room".to_owned()));
        // In their Terminals it is Antigravity that tells it, and Pi where
        // its driver says so: once, whether a total is told now or not.
        assert_eq!((can("antigravity", r#"{"follows":true}"#).len(), can("pi", r#"{"follows":true}"#).len()), (3, 1));
        for told in ["", r#","context":{"used":1,"of":2}"#] {
            assert_eq!(can("pi", &format!(r#"{{"follows":true,"can":["room","compact"]{told}}}"#)), ["room", "compact", "servers"]);
        }
        // Those without sub-agents of their own offer none.
        for (agent, there) in [("codex", true), ("claude", true), ("antigravity", true), ("droid", true), ("pi", false), ("cline", false)] {
            assert_eq!(can(agent, "{}").contains(&"agents".to_owned()), there, "{agent}");
        }
    }

    #[test]
    fn the_total_is_answered_as_it_was_told_and_no_kind_is_made_up() {
        let head = J::obj().with("agent", "codex");
        let look = J::parse(r#"{"key":"k","do":"look","at":"context"}"#).unwrap();
        let told = J::parse(r#"{"context":{"used":48000,"of":272000},"usage":{"input":31000,"output":5000}}"#).unwrap();
        assert_eq!(total(&head, &told, &look).unwrap().text(), r#"{"used":48000,"of":272000,"usage":{"input":31000,"output":5000}}"#);
        assert_eq!(total(&head, &J::obj(), &look).unwrap().text(), "{}");
        // Pi in a Terminal knows no total right after a Compact, and is not
        // refused for that where its driver says that it tells one.
        let pi = J::obj().with("agent", "pi");
        assert_eq!(total(&pi, &J::parse(r#"{"follows":true,"can":["room"]}"#).unwrap(), &look).unwrap().text(), "{}");
        assert!(total(&pi, &J::parse(r#"{"follows":true,"can":["compact"]}"#).unwrap(), &look).is_none());
        // What another asks, and of an agent that tells its kinds, is not this one's to answer.
        assert!(total(&head, &told, &J::parse(r#"{"do":"look","at":"mcp"}"#).unwrap()).is_none());
        assert!(total(&J::obj().with("agent", "claude"), &J::parse(r#"{"can":["context"],"context":{"used":1,"of":2}}"#).unwrap(), &look).is_none());
    }
}
