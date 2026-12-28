//! What a Claude Code of a Terminal had at work in the background as its
//! program ended. The next one to open the conversation says of each, before
//! anybody speaks, that it had not ended (2.1.358): that is one note, which
//! names them all, and no turn of Claude's.

use super::{Transcript, tag};
use crate::chat::{js::J, lost};

/// Whether a notice says so.
pub fn unfinished(words: &str) -> bool {
    tag(words, "summary").is_some_and(|summary| summary.trim_end().ends_with("didn't finish before the previous session ended"))
}

impl Transcript {
    /// All that went on in the background went with its program.
    pub fn loses(&mut self) {
        let mut works: Vec<(f64, String, J)> = self.steps.iter().filter(|(_, open)| open.behind).map(|(id, open)| (open.began, id.clone(), open.item.clone())).collect();
        works.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        self.outlived(f64::INFINITY);
        let Some((_, first, _)) = works.first() else { return };
        let id = format!("lost-{first}");
        self.set(lost::note(&id, "", "Claude Code", works.into_iter().map(|(_, _, item)| item).collect()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::drive::Event;

    /// As Claude Code 2.1.358 wrote it down in the real lab: killed with a
    /// sub-agent and a command at work, and resumed.
    #[test]
    fn what_ended_with_claude_code_is_one_note_and_no_turn_of_its_own() {
        let mut reader = Transcript::new("/tmp/orbit");
        let notice = |id: &str, tool: &str, summary: &str| format!(r"<task-notification>\n<task-id>{id}</task-id>\n{tool}<status>stopped</status>\n<summary>{summary} didn't finish before the previous session ended</summary>\n<note>No completion record was found for it in the previous session.</note>\n</task-notification>");
        let agent = notice("a1", "", r#"Background agent \"Survey the parser\""#);
        let command = notice("b1", r"<tool-use-id>t2</tool-use-id>\n", "Background shell command");
        let says = |second: u32, notice: &str| [
            format!(r#"{{"type":"queue-operation","operation":"enqueue","timestamp":"2026-12-16T23:15:{second}.000Z","content":"{notice}"}}"#),
            format!(r#"{{"type":"queue-operation","operation":"dequeue","timestamp":"2026-12-16T23:15:{second}.001Z"}}"#),
            format!(r#"{{"type":"user","uuid":"n{second}","timestamp":"2026-12-16T23:15:{second}.002Z","origin":{{"kind":"task-notification"}},"message":{{"role":"user","content":"{notice}"}}}}"#),
        ];
        let calls = |uuid: &str, id: &str, name: &str, input: &str, result: &str| [
            format!(r#"{{"type":"assistant","uuid":"{uuid}","timestamp":"2026-12-16T23:13:12.000Z","message":{{"id":"m-{uuid}","content":[{{"type":"tool_use","id":"{id}","name":"{name}","input":{input}}}],"stop_reason":"tool_use"}}}}"#),
            format!(r#"{{"type":"user","uuid":"r-{uuid}","timestamp":"2026-12-16T23:13:13.000Z","message":{{"role":"user","content":[{{"tool_use_id":"{id}","type":"tool_result","content":"Launched."}}]}},"toolUseResult":{result}}}"#),
        ];
        let mut lines = vec![r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.000Z","message":{"role":"user","content":"Go"}}"#.to_owned()];
        lines.extend(calls("a1", "t1", "Agent", r#"{"description":"Survey the parser"}"#, r#"{"isAsync":true,"agentId":"a1"}"#));
        lines.extend(calls("a2", "t2", "Bash", r#"{"command":"npm run dev","run_in_background":true}"#, r#"{"stdout":"","backgroundTaskId":"b1"}"#));
        lines.push(r#"{"type":"assistant","uuid":"a3","timestamp":"2026-12-16T23:13:14.000Z","message":{"id":"m3","content":[{"type":"text","text":"Both are under way."}],"stop_reason":"end_turn"}}"#.to_owned());
        lines.extend(says(20, &agent));
        lines.extend(says(21, &command));
        lines.iter().for_each(|line| reader.line(line.as_bytes()));
        let mut ended = super::super::Ended::default();
        ended.take(reader.take());
        let items = ended.items();
        let kinds: Vec<&str> = items.iter().filter_map(|item| item.str("kind")).collect();
        assert_eq!(kinds, ["user", "turn", "step", "step", "text", "note"], "{items:#?}");
        let states: Vec<&str> = items.iter().filter(|item| item.str("kind") == Some("step")).filter_map(|item| item.str("state")).collect();
        assert_eq!(states, ["stopped", "stopped"]);
        let note = items.last().unwrap();
        assert_eq!((note.str("id"), note.str("of"), note.str("text")), (Some("lost-t1"), Some("lost"), Some("What Claude Code had at work in the background ended with it: Survey the parser, npm run dev.")));
        assert_eq!(note.arr("lost").iter().filter_map(J::as_str).collect::<Vec<_>>(), ["t1", "t2"]);
        // One that ended before is not lost, nor told twice.
        reader.line(says(22, &command)[2].as_bytes());
        assert!(!reader.take().iter().any(|event| matches!(event, Event::Set(item) if item.str("kind") != Some("step"))));
    }
}
