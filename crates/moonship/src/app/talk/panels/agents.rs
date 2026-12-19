//! Sub-agents (`/agents`): those at work now, as the chip on the line above
//! the field counts them (0.30); then their types, those Claude Code may
//! hand work to here, the project's, the person's and its own, each with
//! what it is for and its model; opened to change, named in the field to
//! use, and a new one made in the project from a beginning to fill in.

use super::super::panel::Do;
use super::super::chips::Fill;
use super::sheet::{Kind, Line, Row, Tone, button};
use super::{Place, look};
use crate::app::icons::Icon;
use crate::chat::js::J;

pub struct Agents {
    place: Place,
    told: Option<J>,
    /// Those at work as it opened: what each does.
    working: Vec<String>,
}

impl Agents {
    pub fn new(place: Place, working: Vec<String>) -> Agents {
        Agents { place, told: None, working }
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

    fn keys(&self) -> &'static str {
        "↩ opens it"
    }

    fn lines(&self) -> Vec<Line> {
        let Some(told) = &self.told else { return vec![] };
        let all = told.arr("agents");
        let mut lines = vec![];
        if !self.working.is_empty() {
            lines.push(Line::Heading("Working now".into()));
            for what in &self.working {
                lines.push(Line::Row(Row { icon: Some(Icon::Agent), dot: Some(Tone::Working), title: what.clone(), ..Row::default() }));
            }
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
        let folder = told.str("folder").unwrap_or(".claude/agents");
        let shown = folder.strip_prefix(&format!("{}/", self.place.folder)).unwrap_or(folder);
        lines.push(Line::Say(format!("A new one is a file in {shown}: its name, when to use it, its tools, then what it is."), Tone::Quiet, vec![button("New Sub-agent", "new")]));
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
