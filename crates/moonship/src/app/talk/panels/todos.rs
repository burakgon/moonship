//! To-dos (⌃T, `/todos`): the list the agent keeps of what it does in
//! this conversation, the last it wrote, each step done, under way or to
//! come.

use super::super::panel::Do;
use super::super::view::Talk;
use super::sheet::{Kind, Line, Row, Tone};
use crate::app::icons::Icon;
use crate::chat::js::J;

pub struct Todos {
    steps: Vec<(String, String)>,
}

impl Todos {
    pub fn new(talk: &Talk) -> Todos {
        let plan = talk.conv.items.iter().rev().find(|i| i.kind == "plan");
        let steps = plan.map(|p| p.j.arr("steps").iter().map(|s| (s.str("text").unwrap_or_default().to_owned(), s.str("state").unwrap_or_default().to_owned())).collect()).unwrap_or_default();
        Todos { steps }
    }
}

impl Kind for Todos {
    fn title(&self) -> String {
        let done = self.steps.iter().filter(|(_, s)| s == "done").count();
        if self.steps.is_empty() { "To-dos".into() } else { format!("To-dos · {done} of {} done", self.steps.len()) }
    }

    fn look(&self) -> Option<J> {
        None
    }

    fn told(&self) -> bool {
        true
    }

    fn took(&mut self, _answer: &J) {}

    fn keys(&self) -> &'static str {
        "⌃T puts it away"
    }

    fn lines(&self) -> Vec<Line> {
        if self.steps.is_empty() {
            return vec![Line::Say("No to-dos in this conversation yet: they show here once the agent makes a list of what it does.".into(), Tone::Quiet, vec![])];
        }
        self.steps
            .iter()
            .map(|(text, state)| {
                let (icon, dot, note) = match state.as_str() {
                    "done" => (Some(Icon::Check), Some(Tone::Good), ""),
                    "doing" => (None, Some(Tone::Working), "Under way"),
                    _ => (None, Some(Tone::Quiet), ""),
                };
                Line::Row(Row { icon, dot, title: text.clone(), note: note.into(), ..Row::default() })
            })
            .collect()
    }

    fn act(&mut self, _act: &str, _typed: &str) -> Vec<Do> {
        vec![]
    }
}
