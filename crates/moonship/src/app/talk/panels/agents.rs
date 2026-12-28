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
use crate::app::talk::reading::{End, Work};
use crate::chat::js::J;

pub struct Agents {
    /// The agent by its name.
    agent: String,
    place: Place,
    told: Option<J>,
    /// Those at work now: what each was begun for, and what it does.
    working: Vec<(String, String)>,
    /// Those it began in tabs of their own (0.53).
    tabs: Vec<Work>,
    /// All the conversation had, by their steps, the newest first, as its
    /// program told them (0.53); and those of them that ended since, or that it
    /// does not list, as the chat has them.
    had: Vec<J>,
    ended: Vec<J>,
}

/// How many of those that ended show.
const ENDED: usize = 60;

/// How one that ended ended: none of one at work.
fn ended(step: &J) -> Option<(&'static str, Tone)> {
    Some(match step.str("state")? {
        "done" => ("Done", Tone::Good),
        "failed" => ("Failed", Tone::Bad),
        "stopped" => ("Stopped", Tone::Quiet),
        _ => return None,
    })
}

impl Agents {
    pub fn new(agent: &str, place: Place) -> Agents {
        Agents { agent: agent.to_owned(), place, told: None, working: vec![], tabs: vec![], had: vec![], ended: vec![] }
    }
}

fn kind_words(kind: &str) -> &'static str {
    match kind {
        "project" => "This project",
        "user" => "Yours",
        _ => "Built in",
    }
}

impl Agents {
    /// Those that ended, the newest first, each once: as the chat has it now,
    /// else as it was told.
    fn over(&self) -> Vec<(&J, (&'static str, Tone))> {
        let known = |id: Option<&str>| self.ended.iter().find(|step| step.str("id") == id);
        let mut all: Vec<&J> = self.had.iter().map(|step| known(step.str("id")).unwrap_or(step)).collect();
        let since: Vec<&J> = self.ended.iter().filter(|step| !self.had.iter().any(|had| had.str("id") == step.str("id"))).collect();
        all.splice(0..0, since);
        all.into_iter().filter_map(|step| Some((step, ended(step)?))).collect()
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

    fn also(&self) -> Option<J> {
        Some(J::obj().with("do", "agents"))
    }

    fn also_took(&mut self, answer: &J) {
        self.had = answer.arr("agents").to_vec();
    }

    fn said(&self) -> Option<String> {
        let ended = self.over();
        let count = |word: &str| ended.iter().filter(|(_, (how, _))| *how == word).count();
        let said: Vec<String> = [(self.working.len(), "working"), (count("Done"), "done"), (count("Failed"), "failed"), (count("Stopped"), "stopped")].into_iter().filter(|(n, _)| *n > 0).map(|(n, word)| format!("{n} {word}")).collect();
        (!said.is_empty()).then(|| said.join(" · "))
    }

    fn took(&mut self, answer: &J) {
        if answer.get("agents").is_some() {
            self.told = Some(answer.clone());
        }
    }

    fn follows(&mut self, conv: &Conversation) {
        self.working = crate::app::talk::reading::works(conv).into_iter().filter(|work| work.agent).map(|work| (work.title, work.under)).collect();
        self.tabs = crate::app::talk::reading::tabs(conv);
        self.ended = conv.items.iter().rev().filter(|item| item.kind == "step" && item.str("verb") == "agent" && ended(&item.j).is_some()).take(ENDED).map(|item| item.j.clone()).collect();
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
        if !self.tabs.is_empty() {
            lines.push(Line::Heading("In tabs of their own".into()));
        }
        for tab in &self.tabs {
            let (word, tone) = match tab.ended {
                None if tab.asks => ("Asks you", Tone::Warn),
                None => ("Working", Tone::Working),
                Some((End::Done, _)) => ("Done", Tone::Good),
                Some((End::Failed, _)) => ("Failed", Tone::Bad),
                Some((End::Stopped, _)) => ("Stopped", Tone::Quiet),
            };
            lines.push(Line::Row(Row { dot: Some(tone), title: tab.title.clone(), under: tab.under.clone(), value: word.into(), press: tab.tab.map(|id| format!("tab:{id}")), ..Row::default() }));
        }
        let over = self.over();
        if !over.is_empty() {
            lines.push(Line::Heading("Ended".into()));
        }
        for (step, (how, tone)) in over.iter().take(ENDED) {
            let task = step.str("what").unwrap_or_default().lines().next().unwrap_or_default();
            let title = if task.is_empty() { "Sub-agent" } else { task };
            let of = step.get("agent");
            let word = |key: &str| of.and_then(|agent| agent.str(key)).filter(|word| !word.is_empty());
            let took = step.num("ms").filter(|ms| *ms >= 1000.).map(crate::app::talk::feed::took);
            let value: Vec<String> = word("model").map(str::to_owned).into_iter().chain(took).collect();
            let press = of.is_some_and(|agent| agent.flag("opens")).then(|| step.str("id")).flatten().map(|id| format!("over:{id}"));
            let under = step.str("came").filter(|came| !came.trim().is_empty()).unwrap_or(how).to_owned();
            lines.push(Line::Row(Row { dot: Some(*tone), title: title.to_owned(), note: word("type").unwrap_or_default().to_owned(), under, value: value.join(" · "), press, inner: step.str("in").is_some(), ..Row::default() }));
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
            // Its own conversation, beside the chat.
            Some(("over", id)) => {
                let step = self.over().into_iter().find(|(step, _)| step.str("id") == Some(id)).map(|(step, _)| step.clone());
                step.map(|step| Do::Then(Box::new(move |talk: &mut crate::app::talk::view::Talk| talk.open_side_of(step)))).into_iter().chain([Do::Close]).collect()
            }
            Some(("tab", id)) => {
                let id = id.parse().ok();
                let go = move |talk: &mut crate::app::talk::view::Talk| talk.wants.extend(id.map(crate::app::talk::Want::Visit));
                vec![Do::Then(Box::new(go)), Do::Close]
            }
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
    fn those_at_work_stand_among_the_ended_of_an_open_list_as_they_end() {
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
        assert!(working(&agents) && !agents.lines().iter().any(|line| matches!(line, Line::Heading(words) if words == "Working now")));
    }

    /// Those that ended stay in the list, also the ones that are not in the
    /// part of the conversation which is held here, each once.
    #[test]
    fn those_that_ended_are_listed_with_what_came_of_them_and_how_many_there_were() {
        let mut agents = Agents::new("Claude Code", Place::default());
        agents.took(&J::obj().with("agents", J::Arr(vec![])));
        let mut conv = Conversation::default();
        conv.apply(&J::parse(r#"{"n":1,"set":[{"id":"b","kind":"step","verb":"agent","what":"Mend the reader","state":"done","ms":61000,"came":"It reads.","agent":{"type":"Explore","model":"Haiku 5.5","opens":true}},{"id":"c","kind":"step","verb":"agent","what":"Look at the list","state":"doing"}]}"#).unwrap());
        agents.follows(&conv);
        agents.also_took(&J::parse(r#"{"agents":[{"id":"b","kind":"step","verb":"agent","what":"Mend the reader","state":"doing"},{"id":"a","kind":"step","verb":"agent","what":"Survey the tests","state":"failed"}]}"#).unwrap());
        let rows: Vec<[String; 3]> = agents.lines().iter().filter_map(|line| if let Line::Row(row) = line { Some([row.title.clone(), row.under.clone(), row.value.clone()]) } else { None }).collect();
        assert_eq!(rows, [["Look at the list", "", ""], ["Mend the reader", "It reads.", "Haiku 5.5 · 1 m 1 s"], ["Survey the tests", "Failed", ""]]);
        assert_eq!(agents.said().as_deref(), Some("1 working · 1 done · 1 failed"));
        assert_eq!(agents.act("over:b", "").len(), 2);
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
