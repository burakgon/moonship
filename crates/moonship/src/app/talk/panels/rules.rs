//! Permissions (`/permissions`): the rules of what the agent may do
//! unasked, asks about first, or may never do, from each of its settings
//! files, with the folders it may also work in; each taken out with
//! Remove, unless the person's organization set it. What "Always Allow"
//! on a question adds shows here.

use super::super::panel::Do;
use super::sheet::{Kind, Line, Row, Tone, button};
use super::look;
use crate::chat::js::J;

pub struct Rules {
    agent: String,
    told: Option<J>,
    /// What the conversation may do now, in its words.
    mode: Option<String>,
}

impl Rules {
    pub fn new(agent: &str, state: &J) -> Rules {
        let mut rules = Rules { agent: agent.to_owned(), told: None, mode: None };
        rules.state(state);
        rules
    }
}

const LISTS: [(&str, &str); 5] = [
    ("allow", "Allowed without asking"),
    ("ask", "Asked first"),
    ("deny", "Never allowed"),
    ("folder", "Other folders it may work in"),
    ("unread", "Settings that could not be read"),
];

impl Kind for Rules {
    fn title(&self) -> String {
        "Allowed Commands".into()
    }

    fn look(&self) -> Option<J> {
        Some(look("rules"))
    }

    fn told(&self) -> bool {
        self.told.is_some()
    }

    fn took(&mut self, answer: &J) {
        if answer.get("rules").is_some() {
            self.told = Some(answer.clone());
        }
    }

    fn state(&mut self, state: &J) {
        let mode = state.arr("options").iter().find(|o| o.str("id") == Some("mode"));
        self.mode = mode.and_then(|m| {
            let value = m.str("value")?;
            m.arr("choices").iter().find(|c| c.str("id") == Some(value)).map(|c| format!("{}: {}", crate::app::talk::access::named(c.str("name").unwrap_or(value)), c.str("about").unwrap_or_default()))
        });
    }

    fn lines(&self) -> Vec<Line> {
        let Some(told) = &self.told else { return vec![] };
        let mut lines = vec![];
        if let Some(mode) = &self.mode {
            lines.push(Line::Say(format!("Now {}. Shift-Tab in the field changes it.", mode.trim_end_matches(": ")), Tone::Plain, vec![]));
        }
        let rules = told.arr("rules");
        if rules.is_empty() {
            let words = if self.agent == "codex" {
                "No rules yet. When you allow a command for good on a question of Codex's, its rule shows here."
            } else {
                "No rules yet. When you choose Always Allow on a question, its rule shows here."
            };
            lines.push(Line::Say(words.into(), Tone::Quiet, vec![]));
            return lines;
        }
        for (list, heading) in LISTS {
            let of: Vec<&J> = rules.iter().filter(|r| r.str("list") == Some(list)).collect();
            if of.is_empty() {
                continue;
            }
            let heading = if list == "unread" && self.agent == "codex" { "Rules that could not be read" } else { heading };
            lines.push(Line::Heading(heading.into()));
            for rule in of {
                let fixed = rule.flag("fixed");
                let title = match rule.str("rule").unwrap_or_default() {
                    "" => rule.str("shown").unwrap_or_default().to_owned(),
                    words => words.to_owned(),
                };
                let why = rule.str("why").unwrap_or("Not strict JSON");
                let written = !rule.str("rule").unwrap_or_default().is_empty();
                let note = if list == "unread" && !written { why.to_owned() } else if list == "unread" { format!("{why} · {}", rule.str("shown").unwrap_or_default()) } else { format!("{} · {}", rule.str("where").unwrap_or_default(), rule.str("shown").unwrap_or_default()) };
                // The act names the rule, never its place: the list may
                // change before it is done.
                let named = J::obj().with("file", rule.str("file").unwrap_or_default()).with("list", list).with("rule", rule.str("rule").unwrap_or_default());
                let buttons = if fixed { vec![] } else { vec![button("Remove", format!("remove:{}", named.text()))] };
                let value = if fixed && list != "unread" { "Set by your organization".to_owned() } else { String::new() };
                lines.push(Line::Row(Row { dot: Some(match list {
                    "allow" => Tone::Good,
                    "deny" | "unread" => Tone::Bad,
                    "ask" => Tone::Warn,
                    _ => Tone::Quiet,
                }), title, code: written, note, value, buttons, ..Row::default() }));
            }
        }
        lines
    }

    fn act(&mut self, act: &str, _typed: &str) -> Vec<Do> {
        let Some(rule) = act.strip_prefix("remove:").and_then(J::parse) else { return vec![] };
        let ask = J::obj().with("do", "forget").with("file", rule.str("file").unwrap_or_default()).with("list", rule.str("list").unwrap_or_default()).with("rule", rule.str("rule").unwrap_or_default());
        vec![Do::Ask(ask)]
    }

    fn done(&mut self, request: &J, answer: &J) -> Option<String> {
        self.took(answer);
        let file = request.str("file").unwrap_or_default();
        let name = std::path::Path::new(file).file_name().and_then(|n| n.to_str()).unwrap_or(file);
        let rule = request.str("rule").unwrap_or_default();
        Some(match request.str("list") {
            Some("allow") => format!("{rule} is taken out of {name}: it asks first again from its next step."),
            Some("deny") => format!("{rule} is taken out of {name}: it is no longer refused."),
            Some("folder") => format!("{rule} is taken out of {name}: it works there no more."),
            _ => format!("{rule} is taken out of {name}."),
        })
    }
}
