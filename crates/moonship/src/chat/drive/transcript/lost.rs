//! What a Claude Code of a Terminal had at work in the background as its
//! program ended. The next one to open the conversation says of each, before
//! anybody speaks, that it had not ended (2.1.358): that is one note, which
//! names them all, and no turn of Claude's.

use super::{Transcript, tag};
use crate::chat::{js::J, lost};

/// Something that worked in the background: when it began, its step, and that
/// as it was told.
pub(super) type Work = (f64, String, J);

/// Whether a notice says so: of one by what it is, and of several commands at
/// once by how many they are, with Claude's names for them behind.
pub fn unfinished(words: &str) -> bool {
    const SAYS: &str = "didn't finish before the previous session ended";
    tag(words, "summary").and_then(|summary| summary.trim_end().rsplit_once(SAYS)).is_some_and(|(_, names)| names.is_empty() || names.starts_with('.'))
}

/// Claude's names for what a notice is of: of several commands it has each.
fn tasks(words: &str) -> impl Iterator<Item = &str> {
    words.split("<task-id>").skip(1).filter_map(|rest| rest.split_once("</task-id>")).map(|(task, _)| task.trim())
}

impl Transcript {
    /// All that went on in the background went with its program, and so did
    /// what `words` name, the notice of the next one: a Claude Code that is
    /// told to end stops its commands itself, and says that of each as it does.
    pub fn loses(&mut self, words: &str) {
        let mut works: Vec<Work> = self.steps.iter().filter(|(_, open)| open.behind).map(|(id, open)| (open.began, id.clone(), open.item.clone())).collect();
        self.outlived(f64::INFINITY);
        works.extend(tasks(words).filter_map(|task| self.stopped.remove(task)));
        if works.is_empty() {
            return;
        }
        works.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        // Of each agent there is a notice of its own, and one of the commands.
        let (id, mut all) = self.losing.take().unwrap_or_else(|| (format!("lost-{}", works[0].1), Vec::new()));
        all.extend(works);
        self.set(lost::note(&id, "", "Claude Code", all.iter().map(|(_, _, item)| item.clone()).collect()));
        self.losing = Some((id, all));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::drive::Event;

    /// As Claude Code 2.1.358 wrote it down in the real lab: killed with a
    /// sub-agent and a command at work, and resumed. Told to end, it stops the
    /// command itself first, and says so.
    #[test]
    fn what_ended_with_claude_code_is_one_note_and_no_turn_of_its_own() {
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
        let stopped = says(15, r#"<task-notification>\n<task-id>b1</task-id>\n<tool-use-id>t2</tool-use-id>\n<status>killed</status>\n<summary>Background command \"npm run dev\" was stopped</summary>\n</task-notification>"#)[0].clone();
        for (end, first, then) in [(None, &agent, &command), (Some(&stopped), &agent, &command), (Some(&stopped), &command, &agent)] {
            let mut reader = Transcript::new("/tmp/orbit");
            let back = says(20, first).into_iter().chain(says(21, then));
            lines.iter().cloned().chain(end.cloned()).chain(back).for_each(|line| reader.line(line.as_bytes()));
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

    /// As Claude Code 2.1.358 wrote it down once its computer had restarted, in
    /// this order: two commands in the background are one notice, and with that
    /// it writes what it made of the turn that was cut off. One that was told to
    /// end said of each command before that it was stopped.
    #[test]
    fn what_claude_code_writes_as_it_comes_back_is_no_work_of_its_own_and_begins_no_turn() {
        let runs = |id: &str, command: &str, second: u32, result: &str| {
            let mut lines = vec![format!(r#"{{"type":"assistant","uuid":"a-{id}","timestamp":"2026-12-16T23:13:{second}.000Z","message":{{"id":"m-{id}","content":[{{"type":"tool_use","id":"{id}","name":"Bash","input":{{"command":"{command}"}}}}],"stop_reason":"tool_use"}}}}"#)];
            if !result.is_empty() {
                lines.push(format!(r#"{{"type":"user","uuid":"r-{id}","timestamp":"2026-12-16T23:13:{second}.500Z","message":{{"role":"user","content":[{{"tool_use_id":"{id}","type":"tool_result","content":"It runs."}}]}},"toolUseResult":{{"stdout":"","backgroundTaskId":"{result}"}}}}"#));
            }
            lines
        };
        let notice = r"<task-notification>\n<task-id>b1</task-id>\n<task-id>b2</task-id>\n<task-id>__orphan_summary__:shell</task-id>\n<status>stopped</status>\n<summary>2 background shell command tasks didn't finish before the previous session ended. Task ids: b1, b2.</summary>\n<note>No completion record was found for them in the previous session.</note>\n</task-notification>";
        let unknown = "[Tool call interrupted: the session ended before this call's result was recorded, so its outcome is unknown. Check whether it took effect before relying on it or running it again.]";
        let stopped = |id: &str, by: &str| {
            let notice = format!(r#"<task-notification>\n<task-id>{id}</task-id>\n<status>killed</status>\n<summary>Background command \"Serve it\" was stopped{by}</summary>\n</task-notification>"#);
            format!(r#"{{"type":"queue-operation","operation":"enqueue","timestamp":"2026-12-16T23:13:25.000Z","content":"{notice}"}}"#)
        };
        let told = |rests: bool, stops: bool| {
            let mut lines = vec![r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.000Z","message":{"role":"user","content":"Go"}}"#.to_owned()];
            lines.extend(runs("t1", "npm run dev", 12, "b1"));
            lines.extend(runs("t2", "npm run watch", 13, "b2"));
            // This one its person stopped: Claude Code names it no more.
            lines.extend(runs("t0", "npm run docs", 14, "b0"));
            lines.push(stopped("b0", " by the user"));
            lines.extend(if rests {
                vec![r#"{"type":"assistant","uuid":"a-end","timestamp":"2026-12-16T23:13:20.000Z","message":{"id":"m-end","content":[{"type":"text","text":"Both run."}],"stop_reason":"end_turn"}}"#.to_owned()]
            } else {
                runs("t3", "make test", 20, "")
            });
            if stops {
                lines.extend(["b1", "b2"].map(|id| stopped(id, "")));
            }
            lines.push(format!(r#"{{"type":"queue-operation","operation":"enqueue","timestamp":"2026-12-17T07:30:01.900Z","content":"{notice}"}}"#));
            lines.push(r#"{"type":"queue-operation","operation":"dequeue","timestamp":"2026-12-17T07:30:01.913Z"}"#.to_owned());
            if !rests {
                lines.push(format!(r#"{{"type":"user","uuid":"r-t3","timestamp":"2026-12-17T07:30:01.810Z","message":{{"role":"user","content":[{{"type":"tool_result","content":"{unknown}","is_error":true,"tool_use_id":"t3"}}]}},"toolUseResult":"{unknown}","toolDenialKind":"interrupted","toolCallEnded":"end_unknown"}}"#));
                lines.push(r#"{"type":"assistant","uuid":"a-none","timestamp":"2026-12-17T07:30:01.810Z","message":{"id":"m-none","model":"<synthetic>","role":"assistant","stop_reason":"stop_sequence","content":[{"type":"text","text":"No response requested."}]},"isApiErrorMessage":false,"madeBy":"other"}"#.to_owned());
            }
            lines.push(format!(r#"{{"type":"user","uuid":"n1","timestamp":"2026-12-17T07:30:01.932Z","message":{{"role":"user","content":"{notice}"}},"origin":{{"kind":"task-notification"}},"promptSource":"system","queueTranscriptOnly":true}}"#));
            super::super::items(&mut Transcript::new("/tmp/orbit"), None, lines.into_iter().map(String::into_bytes))
        };
        let lost = "What Claude Code had at work in the background ended with it: npm run dev, npm run watch.";
        for (rests, stops, last, end) in [(false, false, "step", "unknown"), (false, true, "step", "unknown"), (true, false, "text", "done"), (true, true, "text", "done")] {
            let items = told(rests, stops);
            assert_eq!(items.iter().filter_map(|item| item.str("kind")).collect::<Vec<_>>(), ["user", "turn", "step", "step", "step", last, "note"], "{items:#?}");
            assert_eq!((items[1].str("end"), items[1].num("ms")), (Some(end), Some(9_000.0)), "{:?}", items[1]);
            assert_eq!((items.last().unwrap().str("of"), items.last().unwrap().str("text")), (Some("lost"), Some(lost)));
            // Nobody refused the command that ran then, and how long it did is
            // not known.
            let test = items.iter().find(|item| item.str("id") == Some("t3"));
            assert_eq!(test.map(|step| (step.str("title"), step.str("state"), step.num("ms"), step.str("out"))), (!rests).then_some((Some("Ran"), Some("stopped"), None, None)));
        }
        // One of a single command has no names behind, and what an agent is
        // called may be anything.
        for (summary, is) in [
            ("Background shell command didn't finish before the previous session ended", true),
            (r#"Background agent "It didn't finish before the previous session ended" completed"#, false),
            (r#"Background agent "Survey the parser" finished before the previous session ended, but its result was never reported"#, false),
        ] {
            assert_eq!(unfinished(&format!("<task-notification>\n<summary>{summary}</summary>\n</task-notification>")), is, "{summary}");
        }
    }
}
