//! Only the command hook sees raw JSON. Discard text, paths, tools that
//! cannot ask a question, and arbitrary prompts before contacting the Core.
use super::{Change, Event, Key, MAX_ITEMS};
use crate::json::{self, Kind, Value};
use crate::{resume, sys};

const TOOL: &str = "request_user_input_async";
const OPEN: &str = "<send_user_message_question_reply>";
const CLOSE: &str = "</send_user_message_question_reply>";

fn string<'a>(event: &'a Value, key: &str) -> Option<&'a str> {
    event.get(key)?.as_str()
}

fn array(value: &Value) -> Option<&[Value]> {
    match &value.kind {
        Kind::Array(items) => Some(items),
        _ => None,
    }
}

fn item(call: &str, index: usize) -> Option<Key> {
    if call.is_empty()
        || call.len() > 256
        || call.chars().any(char::is_control)
        || index >= MAX_ITEMS
    {
        return None;
    }
    Some(sys::sha256(format!("{call}\0{index}").as_bytes()))
}

pub(super) fn read(event: &Value) -> Option<Event> {
    // A subagent hook can name its parent's session.
    if event
        .get("agent_id")
        .is_some_and(|v| !matches!(v.kind, Kind::Null))
    {
        return None;
    }
    let id = string(event, "session_id")?;
    if !resume::uuid(id) {
        return None;
    }
    let change = match string(event, "hook_event_name")? {
        "PostToolUse" if string(event, "tool_name")? == TOOL => {
            let response = event.get("tool_response")?;
            let accepted = if let Some(s) = response.as_str() {
                let v = json::parse(s)?;
                let ok = v.get("accepted")?;
                &s[ok.start..ok.end] == "true"
            } else {
                false
            };
            if !accepted {
                return None;
            }
            let questions = array(event.get("tool_input")?.get("questions")?)?;
            if !(1..=MAX_ITEMS).contains(&questions.len()) {
                return None;
            }
            let call = string(event, "tool_use_id")?;
            let mut ids = Vec::new();
            for (index, q) in questions.iter().enumerate() {
                if string(q, "title")?.trim().is_empty() {
                    return None;
                }
                ids.push(item(call, index)?);
            }
            Change::Opened(ids)
        }
        "UserPromptSubmit" => Change::Submitted(replies(string(event, "prompt")?)?),
        "Stop" | "Interrupt" => Change::End,
        _ => return None,
    };
    Some(Event {
        provider: super::Provider::Codex,
        thread: sys::sha256(id.as_bytes()),
        change,
        says: None,
    })
}

/// Claude's AskUserQuestion is synchronous. A failed call, denial or
/// completed tool closes that call, never another outstanding form.
pub(super) fn claude(event: &Value) -> Option<Event> {
    if event
        .get("agent_id")
        .is_some_and(|v| !matches!(v.kind, Kind::Null))
    {
        return None;
    }
    let id = string(event, "session_id")?;
    if !resume::uuid(id) {
        return None;
    }
    let name = string(event, "hook_event_name")?;
    let change = if matches!(name, "Stop" | "SessionEnd") {
        Change::End
    } else {
        if string(event, "tool_name")? != "AskUserQuestion" {
            return None;
        }
        let call = string(event, "tool_use_id")?;
        match name {
            "PreToolUse" => {
                let input = event.get("tool_input")?;
                if input.get("answers").is_some() {
                    return None;
                }
                let qs = array(input.get("questions")?)?;
                if !(1..=4).contains(&qs.len()) {
                    return None;
                }
                let mut items = Vec::new();
                for (i, q) in qs.iter().enumerate() {
                    if string(q, "question")?.trim().is_empty() {
                        return None;
                    }
                    items.push(item(call, i)?);
                }
                Change::Opened(items)
            }
            "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" => {
                Change::Submitted((0..4).map(|n| item(call, n)).collect::<Option<Vec<_>>>()?)
            }
            _ => return None,
        }
    };
    Some(Event {
        provider: super::Provider::Claude,
        thread: sys::sha256(id.as_bytes()),
        change,
        says: None,
    })
}

fn replies(prompt: &str) -> Option<Vec<Key>> {
    let mut text = prompt.trim();
    if text.starts_with("# Context from my IDE setup:\n") {
        text = text.rsplit_once("\n## My request for Codex:\n")?.1.trim();
    }
    let data = json::parse(text.strip_prefix(OPEN)?.strip_suffix(CLOSE)?)?;
    let replies = array(&data).unwrap_or_else(|| std::slice::from_ref(&data));
    if !(1..=MAX_ITEMS).contains(&replies.len()) {
        return None;
    }
    let mut ids = Vec::new();
    for reply in replies {
        string(reply, "question")?;
        string(reply, "answer")?;
        let raw = string(reply, "questionItemId")?;
        let triple = json::parse(raw)?;
        let [name, call, index] = array(&triple)? else {
            return None;
        };
        if name.as_str()? != TOOL || !matches!(index.kind, Kind::Number) {
            return None;
        }
        ids.push(item(
            call.as_str()?,
            raw[index.start..index.end].parse().ok()?,
        )?);
    }
    Some(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const SESSION: &str = "01a27459-0dec-70c2-81ec-e826ed50cccc";

    fn event(fields: &str) -> Option<Event> {
        read(&json::parse(&format!(r#"{{"session_id":"{SESSION}",{fields}}}"#)).unwrap())
    }

    #[test]
    fn accepted_means_open_and_only_a_complete_matching_envelope_identifies_a_reply() {
        let open = r#""hook_event_name":"PostToolUse","tool_name":"request_user_input_async","tool_use_id":"id_1","tool_input":{"questions":[{"title":"Private?"},{"title":"Also private?"}]},"tool_response":"{\"accepted\":true}""#;
        let first = item("id_1", 0).unwrap();
        let second = item("id_1", 1).unwrap();
        let asked = event(open).unwrap();
        assert_eq!(asked.change, Change::Opened(vec![first, second]));
        assert!(!format!("{asked:?}").contains("Private"));
        assert!(event(&open.replace("true", "false")).is_none());
        assert!(event(&open.replace("true", "null")).is_none());
        assert!(event(&open.replace(TOOL, "other")).is_none());
        assert!(event(&format!(r#"{open},"agent_id":"child""#)).is_none());
        let object = r#"{"questionItemId":"[\"request_user_input_async\",\"id_1\",1]","question":"Also private?","answer":"No"}"#;
        let valid = format!("{OPEN}\n[{object}]\n{CLOSE}");
        assert_eq!(replies(&valid), Some(vec![second]));
        assert_eq!(
            replies(&format!("{OPEN}{object}{CLOSE}")),
            Some(vec![second])
        );
        assert_eq!(
            replies(&format!(
                "# Context from my IDE setup:\nfoo\n## My request for Codex:\n{valid}"
            )),
            Some(vec![second])
        );
        for s in [
            format!("Quote {valid}"),
            format!("{valid} trailing"),
            valid.replace(",1]", ",-1]"),
            valid.replace("answer", "draft"),
            valid.replace(TOOL, "other"),
            format!("{OPEN}[{object},null]{CLOSE}"),
        ] {
            assert!(replies(&s).is_none());
        }
        let prompt = format!(
            r#""hook_event_name":"UserPromptSubmit","prompt":{}"#,
            json::quoted(&valid)
        );
        let sent = event(&prompt).unwrap();
        assert_eq!(sent.change, Change::Submitted(vec![second]));
        assert_eq!(asked.thread, sent.thread);
        assert!(event(&prompt.replace("UserPromptSubmit", "Notification")).is_none());
    }

    #[test]
    fn claude_closes_only_the_matching_question_tool_and_does_not_conflate_permissions() {
        let raw = format!(
            r#"{{"session_id":"{SESSION}","hook_event_name":"PreToolUse","tool_name":"AskUserQuestion","tool_use_id":"call-9","tool_input":{{"questions":[{{"question":"Choose?"}},{{"question":"And?"}}]}}}}"#
        );
        let parse = |s: &str| claude(&json::parse(s).unwrap());
        let asked = parse(&raw).unwrap();
        assert_eq!(
            asked.change,
            Change::Opened(vec![item("call-9", 0).unwrap(), item("call-9", 1).unwrap()])
        );
        for tool in ["ExitPlanMode", "mcp__mail__AskUserQuestion", "Bash"] {
            assert!(parse(&raw.replace("AskUserQuestion", tool)).is_none());
        }
        for name in ["PostToolUse", "PostToolUseFailure", "PermissionDenied"] {
            let event = parse(&raw.replace("PreToolUse", name)).unwrap();
            assert_eq!(event.thread, asked.thread);
            assert!(
                matches!(event.change,Change::Submitted(ids) if ids.contains(&item("call-9",1).unwrap()))
            );
        }
        assert!(parse(&raw.replace("\"questions\"", "\"answers\":{},\"questions\"")).is_none());
        assert!(parse(&raw.replace("PreToolUse", "PermissionRequest")).is_none());
    }

    #[test]
    fn neither_commands_nor_text_can_open_questions() {
        for s in [
            r#""hook_event_name":"UserPromptSubmit","prompt":"Approve?""#,
            r#""hook_event_name":"PreToolUse","tool_name":"request_user_input_async""#,
            r#""hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"questions":[{}]},"tool_response":"{\"accepted\":true}""#,
        ] {
            assert!(event(s).is_none());
        }
        for end in ["Interrupt", "Stop"] {
            assert_eq!(
                event(&format!(r#""hook_event_name":"{end}""#))
                    .unwrap()
                    .change,
                Change::End
            );
        }
    }
}
