//! Sub-agents (`/agents`): those at work now, as the chip on the line above
//! the field counts them (0.30), or that the agent does not say which are;
//! then their types, those the agent may hand work to here, the project's,
//! the person's and its own, each with what it is for and its model; opened
//! to change, named in the field to use, and a new one made in the project
//! from a beginning to fill in, where it is known where one goes.

use super::super::model::Conversation;
use super::super::panel::Do;
use super::super::chips::Fill;
use super::sheet::{Kind, Line, Row, Tone, button};
use super::{Place, look};
use crate::app::icons::Icon;
use crate::chat::js::J;

pub struct Agents {
    /// The agent by its name.
    agent: String,
    place: Place,
    told: Option<J>,
    /// Those at work now: what each was begun for, and what it does.
    working: Vec<(String, String)>,
}

impl Agents {
    pub fn new(agent: &str, place: Place) -> Agents {
        Agents { agent: agent.to_owned(), place, told: None, working: vec![] }
    }
}

fn kind_words(kind: &str) -> &'static str {
    match kind {
        "project" => "This project",
        "user" => "Yours",
        _ => "Built in",
    }
}

impl Kind for Agents {
    fn title(&self) -> String {
        "Sub-agents".into()
    }

    fn look(&self) -> Option<J> {
        Some(look("agents"))
    }

    fn told(&self) -> bool {
        self.told.is_some()
    }

    fn took(&mut self, answer: &J) {
        if answer.get("agents").is_some() {
            self.told = Some(answer.clone());
        }
    }

    fn follows(&mut self, conv: &Conversation) {
        self.working = crate::app::talk::reading::works(conv).into_iter().filter(|work| work.agent).map(|work| (work.title, work.under)).collect();
    }

    fn lines(&self) -> Vec<Line> {
        let Some(told) = &self.told else { return vec![] };
        let all = told.arr("agents");
        let mut lines = vec![];
        if !self.working.is_empty() {
            lines.push(Line::Heading("Working now".into()));
            for (what, does) in &self.working {
                lines.push(Line::Row(Row { icon: Some(Icon::Agent), dot: Some(Tone::Working), title: what.clone(), under: does.clone(), ..Row::default() }));
            }
        } else if told.flag("untold") {
            lines.push(Line::Say(format!("{} does not say which sub-agents work now.", self.agent), Tone::Quiet, vec![]));
        }
        lines.push(Line::Heading("Types".into()));
        if all.is_empty() {
            lines.push(Line::Say("No sub-agent types are set up for this folder yet.".into(), Tone::Plain, vec![]));
        }
        let mut last = "";
        for agent in all {
            let Some(name) = agent.str("name") else { continue };
            let kind = agent.str("kind").unwrap_or_default();
            if kind_words(kind) != last {
                last = kind_words(kind);
                lines.push(Line::Row(Row { title: last.into(), note: String::new(), ..Row::default() }));
            }
            // A link out of its folder shows as one, and is not opened.
            let link = super::link_words(agent);
            let path = agent.str("path").filter(|p| link.is_none() && self.place.opens(p));
            let mut buttons = vec![button("Use", format!("use:{name}"))];
            if let Some(path) = path {
                buttons.insert(0, button("Open", format!("open:{path}")));
            }
            let mut under = agent.str("about").unwrap_or_default().to_owned();
            if let Some(tools) = agent.str("tools") {
                under = if under.is_empty() { format!("Tools: {tools}") } else { format!("{under} · Tools: {tools}") };
            }
            lines.push(Line::Row(Row { icon: Some(Icon::Agent), title: name.to_owned(), note: link.map_or_else(|| agent.str("shown").unwrap_or_default().to_owned(), |link| format!("{} · {link}", agent.str("shown").unwrap_or_default())), under, value: agent.str("model").unwrap_or_default().to_owned(), buttons, press: path.map(|p| format!("open:{p}")), ..Row::default() }));
        }
        if told.get("new") != Some(&J::Bool(false)) {
            let folder = told.str("folder").unwrap_or(".claude/agents");
            let shown = folder.strip_prefix(&format!("{}/", self.place.folder)).unwrap_or(folder);
            lines.push(Line::Say(format!("A new one is a file in {shown}: its name, when to use it, its tools, then what it is."), Tone::Quiet, vec![button("New Sub-agent", "new")]));
        } else if let Some(why) = told.str("why") {
            lines.push(Line::Say(why.to_owned(), Tone::Quiet, vec![]));
        }
        lines
    }

    fn act(&mut self, act: &str, _typed: &str) -> Vec<Do> {
        match act.split_once(':') {
            Some(("open", path)) => vec![self.place.open(path), Do::Close],
            Some(("use", name)) => {
                let text = format!("Use the {name} sub-agent to ");
                vec![Do::Then(Box::new(move |talk| talk.fill(&Fill { text, ..Fill::default() }))), Do::Close]
            }
            _ if act == "new" => vec![Do::Ask(J::obj().with("do", "new-agent"))],
            _ => vec![],
        }
    }

    fn done(&mut self, _request: &J, answer: &J) -> Option<String> {
        self.took(answer);
        let made = answer.get("made")?;
        Some(format!("Made {}: press Open beside it to say what it does.", made.str("name").unwrap_or("a new sub-agent")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_at_work_go_from_an_open_list_as_they_end() {
        let mut agents = Agents::new("Codex", Place::default());
        agents.took(&J::obj().with("agents", J::Arr(vec![])));
        let mut conv = Conversation::default();
        let told = |conv: &mut Conversation, n: u32, state: &str| {
            conv.apply(&J::parse(&format!(r#"{{"n":{n},"set":[{{"id":"a","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"Survey the tests","state":"{state}"}}]}}"#)).unwrap());
        };
        let working = |agents: &Agents| agents.lines().iter().any(|line| matches!(line, Line::Row(row) if row.title == "Survey the tests"));
        told(&mut conv, 1, "doing");
        agents.follows(&conv);
        assert!(working(&agents));
        told(&mut conv, 2, "done");
        agents.follows(&conv);
        assert!(!working(&agents) && !agents.lines().iter().any(|line| matches!(line, Line::Heading(words) if words == "Working now")));
    }

    #[test]
    fn what_the_agent_does_not_say_and_what_is_not_known_is_said_and_not_made_up() {
        let mut agents = Agents::new("OpenCode", Place { folder: "/orbit".into(), ..Place::default() });
        let words = |agents: &Agents| -> Vec<String> {
            let words = |line: &Line| match line {
                Line::Heading(words) => words.clone(),
                Line::Say(words, _, buttons) => format!("{words}{}", buttons.iter().map(|b| format!(" [{}]", b.label)).collect::<String>()),
                Line::Row(row) => row.title.clone(),
                _ => String::new(),
            };
            agents.lines().iter().map(words).collect()
        };
        let none = "No sub-agent types are set up for this folder yet.";
        agents.took(&J::parse(r#"{"agents":[],"folder":"/orbit/.opencode/agents","untold":true}"#).unwrap());
        assert_eq!(words(&agents), ["OpenCode does not say which sub-agents work now.", "Types", none, "A new one is a file in .opencode/agents: its name, when to use it, its tools, then what it is. [New Sub-agent]"]);
        // One that is seen at work is no longer a thing it does not say.
        let mut conv = Conversation::default();
        conv.apply(&J::parse(r#"{"n":1,"set":[{"id":"a","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"Survey the tests","state":"doing"}]}"#).unwrap());
        agents.follows(&conv);
        assert_eq!(words(&agents)[..3], ["Working now", "Survey the tests", "Types"]);
        // Where it is not known where a new one goes, none is offered.
        let mut agents = Agents::new("Antigravity", Place::default());
        agents.took(&J::parse(r#"{"agents":[],"folder":"/orbit/.agents/agents","new":false}"#).unwrap());
        assert_eq!(words(&agents), ["Types", none]);
        // Nor where none is made: why is said in its place.
        agents.took(&J::parse(r#"{"agents":[],"folder":"/orbit/.agents/agents","new":false,"why":"No new sub-agent is made here."}"#).unwrap());
        assert_eq!(words(&agents), ["Types", none, "No new sub-agent is made here."]);
    }
}
