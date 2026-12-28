//! Context (`/context`): what fills the conversation's room, by kind (its
//! instructions, tools, MCP tools, memory files, messages) where the agent
//! tells the kinds, as Claude Code does; else how full it is, and that the
//! agent does not say what fills it. How much is free, where it compacts by
//! itself and near which size it is to instead, and Compact.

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
    /// Near which size it compacts by itself is being chosen.
    chooses: bool,
    place: Place,
}

impl Context {
    pub fn new(agent: &str, state: &J, place: Place) -> Context {
        let mut context = Context { agent: agent.to_owned(), told: None, total: None, compacts: false, there: false, chooses: false, place };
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

    /// Where it compacts by itself, at `at`, and once that is asked for the
    /// sizes it may do so near instead.
    fn itself(&self, told: &J, at: f64) -> Vec<Line> {
        let sizes: Vec<f64> = told.arr("sizes").iter().filter_map(J::as_num).collect();
        let change = (!sizes.is_empty() && !self.chooses).then(|| button("Change…", "change"));
        let mut lines = vec![Line::Row(Row { title: "Compacts by itself".into(), value: format!("at {}", tokens(at)), buttons: change.into_iter().collect(), ..Row::default() })];
        if let Some(variable) = told.str("variable") {
            lines.push(Line::Say(format!("The variable {variable} says so. A change of it counts from the next start."), Tone::Quiet, vec![]));
        } else if self.chooses && !sizes.is_empty() {
            let chosen = told.num("size");
            // The one it has already is asked for no second time.
            let pill = |words: String, size: String, is: bool| (words, if is { "keep".to_owned() } else { format!("near:{size}") }, is);
            let own = pill("Automatic".into(), "auto".into(), chosen.is_none());
            let others = sizes.into_iter().map(|size| pill(tokens(size), typed(size), chosen == Some(size)));
            lines.push(Line::Choices("As it nears".into(), std::iter::once(own).chain(others).collect()));
            lines.push(Line::Say(format!("{} keeps this for the model, and recommends Automatic.", self.agent), Tone::Quiet, vec![]));
        }
        lines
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

/// Where it compacts by itself, which has a row of its own once one can
/// choose near which size, or a variable says it.
fn by_itself(told: &J) -> Option<f64> {
    told.num("compacts").filter(|_| !told.arr("sizes").is_empty() || told.get("variable").is_some())
}

/// A size as Claude Code's command takes it: 300k.
fn typed(size: f64) -> String {
    if size % 1000. == 0. { format!("{:.0}k", size / 1000.) } else { format!("{size:.0}") }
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
        let itself = by_itself(told);
        let right = told.num("compacts").filter(|_| itself.is_none()).map(|at| format!("Compacts by itself at {}", tokens(at))).unwrap_or_default();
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
        if let Some(at) = itself {
            lines.extend(self.itself(told, at));
        }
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
            // Its own command, whose answer stands in the conversation: a
            // turn that runs is not told of it, so it waits for its end.
            Some(("near", size)) => vec![Do::Ask(J::obj().with("do", "send").with("text", format!("/autocompact {size}")).with("files", J::Arr(vec![])).with("when", "after")), Do::Close],
            _ if matches!(act, "change" | "keep") => {
                self.chooses = act == "change";
                vec![]
            }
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

    /// The lines from "Free" on, a choice with its pills, the chosen one marked.
    fn after_free(context: &Context) -> Vec<String> {
        let pills = |line: &Line| match line {
            Line::Choices(caption, choices) => Some(format!("{caption}{}", choices.iter().map(|(label, _, is)| format!(" {}{label}", if *is { "*" } else { "" })).collect::<String>())),
            Line::Row(row) if !row.buttons.is_empty() => Some(format!("{} {}{}", row.title, row.value, row.buttons.iter().map(|b| format!(" [{}]", b.label)).collect::<String>())),
            _ => None,
        };
        let lines = context.lines();
        let from = lines.iter().position(|line| matches!(line, Line::Row(row) if row.title == "Free")).unwrap();
        lines.iter().zip(words(context)).skip(from + 1).map(|(line, words)| pills(line).unwrap_or(words)).collect()
    }

    /// What the button or the pill `label` does.
    fn press(context: &mut Context, label: &str) -> Vec<Do> {
        let act = context.lines().iter().find_map(|line| match line {
            Line::Choices(_, choices) => choices.iter().find(|(words, ..)| words == label).map(|(_, act, _)| act.clone()),
            Line::Row(row) => row.buttons.iter().find(|b| b.label == label).map(|b| b.act.clone()),
            _ => None,
        });
        context.act(&act.unwrap_or_else(|| panic!("no {label}")), "")
    }

    #[test]
    fn near_which_size_it_compacts_by_itself_is_chosen_beside_where_it_does_and_goes_as_claude_codes_own_command() {
        let mut context = Context::new("Claude Code", &state(r#"{"can":["context"]}"#), Place::default());
        let told = |more: &str| state(&format!(r#"{{"used":30000,"of":1000000,"kinds":[],"compacts":967000{more}}}"#));
        // One that does not say whose the size is has the number alone, where it was.
        context.took(&told(""));
        assert_eq!(words(&context)[0], "1 30.0k of 1.0M used · 3% Compacts by itself at 967k");
        assert!(after_free(&context).is_empty());
        context.took(&told(r#","sizes":[150000,200000,300000,500000]"#));
        assert_eq!(words(&context)[0], "1 30.0k of 1.0M used · 3%");
        assert_eq!(after_free(&context), ["Compacts by itself at 967k [Change…]"]);
        assert!(press(&mut context, "Change…").is_empty());
        let keeps = "Claude Code keeps this for the model, and recommends Automatic.";
        assert_eq!(after_free(&context), ["Compacts by itself at 967k", "As it nears *Automatic 150k 200k 300k 500k", keeps]);
        let sent = press(&mut context, "300k");
        assert!(matches!(&sent[..], [Do::Ask(asked), Do::Close] if asked.text() == r#"{"do":"send","text":"/autocompact 300k","files":[],"when":"after"}"#));
        // The one it has is asked for no second time, and Automatic takes a choice back.
        context.took(&told(r#","size":117500,"sizes":[117500,150000]"#));
        assert_eq!(after_free(&context)[1], "As it nears Automatic *118k 150k");
        assert!(matches!(&press(&mut context, "Automatic")[..], [Do::Ask(asked), Do::Close] if asked.str("text") == Some("/autocompact auto")));
        assert!(press(&mut context, "118k").is_empty());
        assert_eq!(after_free(&context), ["Compacts by itself at 967k [Change…]"]);
    }

    #[test]
    fn where_a_variable_says_near_which_size_it_compacts_no_choice_is_offered_that_would_count_for_nothing() {
        let mut context = Context::new("Claude Code", &state(r#"{"can":["context"]}"#), Place::default());
        context.took(&state(r#"{"used":30000,"of":150000,"kinds":[],"compacts":117000,"variable":"CLAUDE_CODE_AUTO_COMPACT_WINDOW"}"#));
        assert_eq!(after_free(&context), ["Compacts by itself at 117k", "The variable CLAUDE_CODE_AUTO_COMPACT_WINDOW says so. A change of it counts from the next start."]);
    }
}
