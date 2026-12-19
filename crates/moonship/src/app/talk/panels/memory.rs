//! Memory Files (`/memory`): the files of instructions the agent reads
//! for this folder, in the order it reads them, each opened in Files or as
//! this computer opens it; and a line added to one, as Claude Code's `#`
//! once did and its `/memory` does.

use super::super::panel::Do;
use super::sheet::{Kind, Line, Row, Tone};
use super::{Place, look};
use crate::app::icons::Icon;
use crate::chat::js::J;

pub struct Memory {
    agent: String,
    place: Place,
    told: Option<J>,
    /// The file a line goes to, by its place among the targets.
    to: usize,
}

impl Memory {
    pub fn new(agent: &str, place: Place) -> Memory {
        Memory { agent: agent.to_owned(), place, told: None, to: 0 }
    }
}

impl Kind for Memory {
    fn title(&self) -> String {
        "Memory Files".into()
    }

    fn look(&self) -> Option<J> {
        Some(look("memory"))
    }

    fn told(&self) -> bool {
        self.told.is_some()
    }

    fn took(&mut self, answer: &J) {
        if answer.get("files").is_some() {
            self.told = Some(answer.clone());
            let targets = answer.arr("targets").len();
            if self.to >= targets {
                self.to = 0;
            }
        }
    }

    fn keys(&self) -> &'static str {
        "↩ opens it"
    }

    fn lines(&self) -> Vec<Line> {
        let Some(told) = &self.told else { return vec![] };
        let mut lines = vec![Line::Heading(format!("Read by {}, in this order", self.agent))];
        for file in told.arr("files") {
            let Some(path) = file.str("path") else { continue };
            let there = file.flag("there");
            let value = match (there, file.num("lines")) {
                (false, _) => "Not made yet".to_owned(),
                (true, Some(1.)) => "1 line".to_owned(),
                (true, Some(n)) => format!("{n:.0} lines"),
                (true, None) => String::new(),
            };
            // A link out of its folder shows as one, and a press leaves it.
            let link = super::link_words(file);
            let opens = there && link.is_none() && self.place.opens(path);
            let about = file.str("about").unwrap_or_default();
            let note = link.map_or_else(|| about.to_owned(), |link| format!("{about} · {link}"));
            lines.push(Line::Row(Row { icon: Some(Icon::File), dot: (!there).then_some(Tone::Quiet), title: file.str("shown").unwrap_or(path).to_owned(), code: true, note, value, press: opens.then(|| format!("open:{path}")), ..Row::default() }));
        }
        let targets = told.arr("targets");
        if !targets.is_empty() {
            lines.push(Line::Heading("Add a line it remembers".into()));
            let choices = targets.iter().enumerate().map(|(n, t)| (t.str("name").unwrap_or_default().to_owned(), format!("to:{n}"), n == self.to)).collect();
            lines.push(Line::Choices("In".into(), choices));
            if let Some(shown) = targets.get(self.to).and_then(|t| t.str("shown")) {
                lines.push(Line::Say(format!("It goes at the end of {shown}, as a point of a list."), Tone::Quiet, vec![]));
            }
            lines.push(Line::Field("What it should remember, as: Run the tests before a commit".into(), "Add".into()));
        }
        lines
    }

    fn act(&mut self, act: &str, typed: &str) -> Vec<Do> {
        match act.split_once(':') {
            Some(("open", path)) => vec![self.place.open(path)],
            Some(("to", n)) => {
                self.to = n.parse().unwrap_or(0);
                vec![]
            }
            _ if act == "field" => {
                let Some(path) = self.told.as_ref().and_then(|t| t.arr("targets").get(self.to)).and_then(|t| t.str("path")).map(str::to_owned) else { return vec![] };
                if typed.is_empty() {
                    return vec![];
                }
                vec![Do::Ask(J::obj().with("do", "remember").with("file", path).with("text", typed))]
            }
            _ => vec![],
        }
    }

    fn done(&mut self, request: &J, answer: &J) -> Option<String> {
        self.took(answer);
        let file = request.str("file").unwrap_or_default();
        let shown = self.told.as_ref().and_then(|t| t.arr("files").iter().chain(t.arr("targets")).find(|f| f.str("path") == Some(file)).and_then(|f| f.str("shown")).map(str::to_owned)).unwrap_or_else(|| file.to_owned());
        Some(format!("Added to {shown}. {} reads it from its next message.", self.agent))
    }
}
