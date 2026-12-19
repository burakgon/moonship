//! Context (`/context`): what fills the conversation's room, as Claude Code
//! tells it, by kind (its instructions, tools, MCP tools, memory files,
//! messages), how much is free, where it compacts by itself, and Compact.

use super::super::panel::Do;
use super::sheet::{Kind, Line, Row, Tone, button};
use super::{Place, look, tokens};
use crate::chat::js::J;

/// The theme's colours for the kinds, in turn: blue, magenta, cyan, green,
/// yellow, red, then their bright forms.
const INKS: [usize; 10] = [4, 5, 6, 2, 3, 1, 12, 13, 14, 10];

pub struct Context {
    told: Option<J>,
    compacts: bool,
    place: Place,
}

impl Context {
    pub fn new(compacts: bool, place: Place) -> Context {
        Context { told: None, compacts, place }
    }
}

impl Kind for Context {
    fn title(&self) -> String {
        "Context".into()
    }

    fn look(&self) -> Option<J> {
        Some(look("context"))
    }

    fn told(&self) -> bool {
        self.told.is_some()
    }

    fn took(&mut self, answer: &J) {
        self.told = Some(answer.clone());
    }

    fn state(&mut self, state: &J) {
        self.compacts = state.arr("can").iter().any(|c| c.as_str() == Some("compact"));
    }

    fn lines(&self) -> Vec<Line> {
        let Some(told) = &self.told else { return vec![] };
        let used = told.num("used").unwrap_or(0.);
        let of = told.num("of").unwrap_or(0.);
        let mut lines = vec![];
        if of <= 0. {
            lines.push(Line::Say("Claude Code has not said how much this conversation holds yet: send a message first.".into(), Tone::Plain, vec![]));
            return lines;
        }
        // The kinds that take room now; those loaded when used come after.
        let mut kinds: Vec<J> = told.arr("kinds").iter().filter(|k| k.num("tokens").is_some_and(|n| n > 0.) && !k.str("name").is_some_and(|n| n.eq_ignore_ascii_case("free space"))).cloned().collect();
        // What the kinds told leave of what is used is the conversation's
        // own messages, where no row of them was told.
        let counted: f64 = kinds.iter().filter(|k| !k.flag("later")).filter_map(|k| k.num("tokens")).sum();
        let rest = used - counted;
        if !kinds.iter().any(|k| k.str("name").is_some_and(|n| n.eq_ignore_ascii_case("messages"))) && rest >= of * 0.005 {
            let at = kinds.iter().position(|k| k.flag("later")).unwrap_or(kinds.len());
            kinds.insert(at, J::obj().with("name", "Messages").with("tokens", rest));
        }
        let parts: Vec<(f64, usize)> = kinds.iter().filter(|k| !k.flag("later")).enumerate().map(|(n, k)| (k.num("tokens").unwrap_or(0.) / of, INKS[n % INKS.len()])).collect();
        let share = (used / of * 100.).round();
        let left = format!("{} of {} used · {share:.0}%", tokens(used), tokens(of));
        let right = told.num("compacts").map(|at| format!("Compacts by itself at {}", tokens(at))).unwrap_or_default();
        lines.push(Line::Meter(parts, left, right));
        let mut n = 0;
        for kind in &kinds {
            let tokens_of = kind.num("tokens").unwrap_or(0.);
            let later = kind.flag("later");
            let ink = (!later).then(|| {
                n += 1;
                INKS[(n - 1) % INKS.len()]
            });
            let note = if later { "Loaded when it is used" } else { "" };
            lines.push(Line::Row(Row { swatch: ink, dot: later.then_some(Tone::Quiet), title: kind.str("name").unwrap_or_default().to_owned(), note: note.into(), value: format!("{} · {:.0}%", tokens(tokens_of), tokens_of / of * 100.), ..Row::default() }));
        }
        let free = (of - used).max(0.);
        lines.push(Line::Row(Row { dot: Some(Tone::Quiet), title: "Free".into(), value: format!("{} · {:.0}%", tokens(free), free / of * 100.), ..Row::default() }));
        let files = told.arr("files");
        if !files.is_empty() {
            lines.push(Line::Heading("Instructions in it".into()));
            for file in files {
                let Some(path) = file.str("path") else { continue };
                let shown = file.str("shown").or_else(|| path.strip_prefix(&format!("{}/", self.place.folder))).unwrap_or(path).to_owned();
                let link = super::link_words(file);
                let opens = link.is_none() && self.place.opens(path);
                lines.push(Line::Row(Row { title: shown, code: true, note: link.unwrap_or_default(), value: tokens(file.num("tokens").unwrap_or(0.)), press: opens.then(|| format!("open:{path}")), ..Row::default() }));
            }
        }
        if self.compacts {
            lines.push(Line::Say("Compact sums the conversation up, to free its room for what comes.".into(), Tone::Quiet, vec![button("Compact", "compact")]));
        }
        lines
    }

    fn act(&mut self, act: &str, _typed: &str) -> Vec<Do> {
        match act.split_once(':') {
            Some(("open", path)) => vec![self.place.open(path)],
            _ if act == "compact" => vec![Do::Ask(J::obj().with("do", "compact")), Do::Close],
            _ => vec![],
        }
    }
}
