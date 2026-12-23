//! Context (`/context`): what fills the conversation's room, by kind (its
//! instructions, tools, MCP tools, memory files, messages) where the agent
//! tells the kinds, as Claude Code does; else how full it is, and that the
//! agent does not say what fills it. How much is free, where it compacts by
//! itself, and Compact.

use super::super::panel::Do;
use super::super::reading::spent;
use super::sheet::{Kind, Line, Row, Tone, button};
use super::{Place, look, tokens};
use crate::chat::js::J;

/// The theme's colours for the kinds, in turn: blue, magenta, cyan, green,
/// yellow, red, then their bright forms.
const INKS: [usize; 10] = [4, 5, 6, 2, 3, 1, 12, 13, 14, 10];

pub struct Context {
    /// The agent by its name.
    agent: String,
    told: Option<J>,
    /// Of an agent that tells the total alone: the total, its tokens and
    /// cost, as the chat's state has them now.
    total: Option<J>,
    compacts: bool,
    /// The conversation goes on in the agent's own Terminal.
    there: bool,
    place: Place,
}

impl Context {
    pub fn new(agent: &str, state: &J, place: Place) -> Context {
        let mut context = Context { agent: agent.to_owned(), told: None, total: None, compacts: false, there: false, place };
        context.state(state);
        context
    }

    /// That what fills it is not told. Claude Code tells that; in its own
    /// Terminal it is Moonship's mod that asks for it.
    fn untold(&self) -> String {
        match (self.agent.as_str(), self.there) {
            ("Claude Code", true) => "Without Moonship's mod Claude Code says how full it is here, not what fills it.".into(),
            (agent, _) => format!("{agent} says how full it is, not what fills it."),
        }
    }

    /// The lines of a total whose kinds the agent does not tell: no kind is
    /// made up for it.
    fn whole(&self, told: &J, used: f64, of: f64) -> Vec<Line> {
        let mut lines = vec![meter(vec![(used / of, INKS[0])], used, of, String::new())];
        lines.push(Line::Row(Row { swatch: Some(INKS[0]), title: "Used".into(), value: share(used, of), ..Row::default() }));
        lines.push(free(used, of));
        let compact = self.compacts.then(|| button("Compact", "compact"));
        lines.push(Line::Say(self.untold(), Tone::Quiet, compact.into_iter().collect()));
        let spent = told.get("usage").map(|usage| spent(usage, tokens)).unwrap_or_default();
        if !spent.is_empty() {
            lines.push(Line::Heading("The whole conversation".into()));
            lines.extend(spent.into_iter().map(|(what, value)| Line::Row(Row { title: what.into(), value, ..Row::default() })));
        }
        lines
    }
}

/// A part of the room, with its share of the whole.
fn share(tokens_of: f64, of: f64) -> String {
    format!("{} · {:.0}%", tokens(tokens_of), tokens_of / of * 100.)
}

fn meter(parts: Vec<(f64, usize)>, used: f64, of: f64, right: String) -> Line {
    Line::Meter(parts, format!("{} of {} used · {:.0}%", tokens(used), tokens(of), (used / of * 100.).round()), right)
}

fn free(used: f64, of: f64) -> Line {
    Line::Row(Row { dot: Some(Tone::Quiet), title: "Free".into(), value: share((of - used).max(0.), of), ..Row::default() })
}

impl Kind for Context {
    fn title(&self) -> String {
        "Context".into()
    }

    fn look(&self) -> Option<J> {
        Some(look("context"))
    }

    fn told(&self) -> bool {
        self.told.is_some() || self.total.is_some()
    }

    fn took(&mut self, answer: &J) {
        self.told = Some(answer.clone());
    }

    fn state(&mut self, state: &J) {
        let can = |what: &str| state.arr("can").iter().any(|c| c.as_str() == Some(what));
        self.compacts = can("compact");
        self.there = state.flag("follows");
        // The words of an answer to its look.
        self.total = can("room").then(|| {
            let mut total = state.get("context").cloned().unwrap_or_else(J::obj);
            if let Some(usage) = state.get("usage") {
                total.set("usage", usage.clone());
            }
            total
        });
    }

    fn lines(&self) -> Vec<Line> {
        let Some(told) = self.total.as_ref().or(self.told.as_ref()) else { return vec![] };
        let used = told.num("used").unwrap_or(0.);
        let of = told.num("of").unwrap_or(0.);
        if of <= 0. {
            return vec![Line::Say(format!("{} has not said how much this conversation holds yet: send a message first.", self.agent), Tone::Plain, vec![])];
        }
        if told.get("kinds").is_none() {
            return self.whole(told, used, of);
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
        let right = told.num("compacts").map(|at| format!("Compacts by itself at {}", tokens(at))).unwrap_or_default();
        let mut lines = vec![meter(parts, used, of, right)];
        let mut n = 0;
        for kind in &kinds {
            let tokens_of = kind.num("tokens").unwrap_or(0.);
            let later = kind.flag("later");
            let ink = (!later).then(|| {
                n += 1;
                INKS[(n - 1) % INKS.len()]
            });
            let note = if later { "Loaded when it is used" } else { "" };
            lines.push(Line::Row(Row { swatch: ink, dot: later.then_some(Tone::Quiet), title: kind.str("name").unwrap_or_default().to_owned(), note: note.into(), value: share(tokens_of, of), ..Row::default() }));
        }
        lines.push(free(used, of));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn words(context: &Context) -> Vec<String> {
        context
            .lines()
            .iter()
            .map(|line| match line {
                Line::Heading(words) => words.clone(),
                Line::Row(row) => format!("{} {}", row.title, row.value),
                Line::Say(words, _, buttons) => format!("{words}{}", buttons.iter().map(|b| format!(" [{}]", b.label)).collect::<String>()),
                Line::Meter(parts, left, right) => format!("{} {left} {right}", parts.len()).trim_end().to_owned(),
                _ => String::new(),
            })
            .collect()
    }

    fn state(text: &str) -> J {
        J::parse(text).unwrap()
    }

    #[test]
    fn a_total_alone_is_shown_as_it_is_told_and_nothing_is_made_up_of_what_fills_it() {
        let mut context = Context::new("Codex", &state(r#"{"can":["room"]}"#), Place::default());
        assert!(context.told());
        assert_eq!(words(&context), ["Codex has not said how much this conversation holds yet: send a message first."]);
        context.state(&state(r#"{"can":["room","compact"],"context":{"used":48000,"of":272000}}"#));
        let total = ["1 48.0k of 272k used · 18%", "Used 48.0k · 18%", "Free 224k · 82%", "Codex says how full it is, not what fills it. [Compact]"];
        assert_eq!(words(&context), total);
        // The answer to Refresh says no kinds either, also once the state has the word no more.
        context.took(&state(r#"{"used":48000,"of":272000}"#));
        assert_eq!(words(&context), total);
        context.state(&state(r#"{"can":["compact"]}"#));
        assert_eq!(words(&context), total);
        // Its tokens and cost, where told, are under it.
        context.state(&state(r#"{"can":["room"],"context":{"used":10,"of":100},"usage":{"input":31000,"output":5000,"cost":0.42}}"#));
        assert_eq!(words(&context)[3..], ["Codex says how full it is, not what fills it.", "The whole conversation", "Tokens used 31.0k in · 5.0k out", "Cost, as the agent counts it $0.42"]);
        // One that tells it by Moonship's mod alone is not said never to.
        for (agent, says) in [("Claude Code", "Without Moonship's mod Claude Code says how full it is here, not what fills it."), ("Codex", "Codex says how full it is, not what fills it.")] {
            let there = Context::new(agent, &state(r#"{"can":["room"],"follows":true,"context":{"used":10,"of":100}}"#), Place::default());
            assert_eq!(words(&there)[3..], [says]);
        }
    }

    #[test]
    fn what_fills_it_is_shown_by_kind_where_the_agent_tells_that() {
        let mut context = Context::new("Claude Code", &state(r#"{"can":["context","compact"],"context":{"used":5,"of":10}}"#), Place::default());
        assert!(!context.told() && context.lines().is_empty());
        context.took(&state(r#"{"used":30000,"of":200000,"kinds":[{"name":"System prompt","tokens":10000}]}"#));
        assert_eq!(words(&context), ["2 30.0k of 200k used · 15%", "System prompt 10.0k · 5%", "Messages 20.0k · 10%", "Free 170k · 85%", "Compact sums the conversation up, to free its room for what comes. [Compact]"]);
        context.took(&state(r#"{"kinds":[]}"#));
        assert_eq!(words(&context), ["Claude Code has not said how much this conversation holds yet: send a message first."]);
    }
}
