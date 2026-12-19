//! Agent Status (`/status`, `/cost`, `/usage`): which agent and version,
//! whose account by the profile's name, the folder, the conversation, the
//! model with its effort, the mode, thinking, how full it is, what it
//! used, and what is left of the plan; with the other panels a press away.

use super::super::panel::Do;
use super::super::view::{Talk, Want};
use super::sheet::{Kind, Line, Row, Tone, button};
use super::{look, tokens};
use crate::app::icons::Icon;
use crate::chat::js::J;

pub struct Status {
    agent: String,
    told: Option<J>,
    state: J,
    /// The profile it runs under, and what is left of its plan, in
    /// hundredths, as the window knows them.
    profile: Option<String>,
    left: Option<f32>,
    /// The same in the words every place says it in: `19% left · resets
    /// 18:44` (0.30).
    said: String,
    /// The other panels the chat has.
    others: Vec<(&'static str, &'static str)>,
}

impl Status {
    pub fn new(agent: &str, talk: &Talk) -> Status {
        let held = talk.held_by.as_ref();
        let facts = talk.facts();
        // What the line over the field does not show now: Sub-agents and
        // To-dos while nothing of them goes on; never a panel the line
        // offers an inch away (0.30).
        let on_line = |of: &str| super::line::ON_LINE.contains(&of) || (of == super::AGENTS && !talk.reading.works.is_empty()) || (of == super::TODOS && talk.reading.plan.is_some());
        let others = super::ALL.iter().copied().filter(|of| *of != super::STATUS && !on_line(of) && super::offered(&facts, of)).map(|of| (of, super::line::name(of))).collect();
        Status { agent: agent.to_owned(), told: None, state: talk.conv.state.clone(), profile: held.map(|h| h.account.clone()).filter(|a| !a.is_empty()), left: held.and_then(|h| h.left).map(|(n, _)| n), said: held.map(|h| h.said.clone()).unwrap_or_default(), others }
    }

    fn option(&self, id: &str) -> Option<String> {
        let o = self.state.arr("options").iter().find(|o| o.str("id") == Some(id))?;
        let value = o.str("value").unwrap_or_default();
        let shown = o.str("shown").filter(|s| !s.is_empty()).map(str::to_owned);
        shown.or_else(|| o.arr("choices").iter().find(|c| c.str("id") == Some(value)).and_then(|c| c.str("name")).map(str::to_owned))
    }
}

fn row(icon: Icon, title: &str, value: String) -> Line {
    Line::Row(Row { icon: Some(icon), title: title.into(), value, ..Row::default() })
}

impl Kind for Status {
    fn title(&self) -> String {
        "Status".into()
    }

    fn look(&self) -> Option<J> {
        Some(look("status"))
    }

    fn told(&self) -> bool {
        self.told.is_some()
    }

    fn took(&mut self, answer: &J) {
        self.told = Some(answer.clone());
    }

    fn state(&mut self, state: &J) {
        self.state = state.clone();
    }

    fn lines(&self) -> Vec<Line> {
        let Some(told) = &self.told else { return vec![] };
        let mut lines = vec![];
        let agent_icon = Icon::agent(told.str("agent").unwrap_or_default());
        let version = told.str("version").map(|v| format!("Version {v}")).unwrap_or_default();
        lines.push(row(agent_icon, &self.agent, version));
        // Whose account: the profile's name, as the person named it.
        let mut account = told.str("email").map(str::to_owned).unwrap_or_default();
        if let Some(plan) = told.str("plan") {
            account = if account.is_empty() { plan.to_owned() } else { format!("{account} · {plan}") };
        }
        if let Some(profile) = &self.profile {
            lines.push(row(Icon::Agent, profile, account));
        } else if !account.is_empty() {
            lines.push(row(Icon::Agent, "Account", account));
        }
        if let Some(folder) = told.str("place").or_else(|| told.str("folder")) {
            let branch = told.str("branch").map(|b| format!("on {b}")).unwrap_or_default();
            lines.push(Line::Row(Row { icon: Some(Icon::Folder), title: folder.to_owned(), code: true, value: branch, ..Row::default() }));
        }
        if let Some(session) = told.str("session").filter(|s| !s.is_empty()) {
            lines.push(Line::Row(Row { icon: Some(Icon::Chat), title: "Conversation".into(), note: session.to_owned(), buttons: vec![button("Copy", format!("copy:{session}"))], ..Row::default() }));
        }
        lines.push(Line::Heading("Now".into()));
        if let Some(model) = self.option("model") {
            let effort = self.option("effort").map(|e| format!(" · {e}")).unwrap_or_default();
            lines.push(Line::Row(Row { title: "Model".into(), value: format!("{model}{effort}"), dot: Some(Tone::Quiet), ..Row::default() }));
        }
        if let Some(mode) = self.option("mode") {
            lines.push(Line::Row(Row { title: "Mode".into(), value: crate::app::talk::access::named(&mode), dot: Some(Tone::Quiet), ..Row::default() }));
        }
        if self.state.arr("options").iter().any(|o| o.str("id") == Some("thinking")) {
            let off = self.state.arr("options").iter().find(|o| o.str("id") == Some("thinking")).and_then(|o| o.str("value")) == Some("off");
            lines.push(Line::Row(Row { title: "Thinking".into(), value: if off { "Off · ⌥T turns it on".into() } else { "On · ⌥T turns it off".into() }, dot: Some(Tone::Quiet), ..Row::default() }));
        }
        if let Some(context) = self.state.get("context")
            && let (Some(used), Some(of)) = (context.num("used"), context.num("of"))
            && of > 0.
        {
            lines.push(Line::Row(Row { title: "Context".into(), value: format!("{} of {} used · {} left", tokens(used), tokens(of), tokens((of - used).max(0.))), dot: Some(if used / of >= 0.8 { Tone::Warn } else { Tone::Quiet }), ..Row::default() }));
        }
        // What it used, where its program tells it (the card's numbers).
        if let Some(usage) = self.state.get("usage") {
            let mut said = vec![];
            if let Some(cost) = usage.num("cost").filter(|c| *c > 0.) {
                said.push(format!("${cost:.2}"));
            }
            if let Some(input) = usage.num("input") {
                said.push(format!("{} in", tokens(input)));
            }
            if let Some(output) = usage.num("output") {
                said.push(format!("{} out", tokens(output)));
            }
            if !said.is_empty() {
                lines.push(Line::Row(Row { title: "Used".into(), value: said.join(" · "), dot: Some(Tone::Quiet), ..Row::default() }));
            }
        }
        if let Some(left) = self.left {
            let value = if self.said.is_empty() { format!("{left:.0}% left") } else { self.said.clone() };
            lines.push(Line::Row(Row { title: "Plan".into(), value, dot: Some(if left < 20. { Tone::Warn } else { Tone::Quiet }), ..Row::default() }));
        }
        if !self.others.is_empty() {
            let buttons = self.others.iter().map(|(of, words)| button(*words, format!("panel:{of}"))).collect();
            lines.push(Line::Say(String::new(), Tone::Quiet, buttons));
        }
        lines
    }

    fn act(&mut self, act: &str, _typed: &str) -> Vec<Do> {
        match act.split_once(':') {
            Some(("copy", session)) => {
                let session = session.to_owned();
                vec![Do::Then(Box::new(move |talk| talk.wants.push(Want::Clipboard(session))))]
            }
            Some(("panel", of)) => {
                let Some(of) = super::ALL.iter().copied().find(|o| *o == of) else { return vec![] };
                vec![Do::Then(Box::new(move |talk| super::open(talk, of)))]
            }
            _ => vec![],
        }
    }
}
