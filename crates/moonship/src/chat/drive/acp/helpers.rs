//! The sub-agents an ACP agent tells of, as the protocol has them: each is a
//! session of its own that the agent began and names on the session it
//! belongs to (`subagent_update`), before anything of it. One that was seen
//! to work is a step of the chat that goes on by itself; what it says and
//! does is inside that step, and what it asks is asked under its name. None
//! of it is taken for the conversation's, and nothing is guessed: of an
//! agent that names none, none is known to work.

use super::voice::Voice;
use super::{Acp, reason};
use crate::chat::drive::Event;
use crate::chat::drive::claude::tools::learns;
use crate::chat::js::{self, J};
use crate::chat::ran::{HERE, within};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How many are known at most: past it, those that do nothing are let go.
const KIN: usize = 200;

/// An agent that goes on without a prompt, on what a sub-agent brought
/// back, does not say when it is done: once it told nothing for so long, and
/// for so long after it was stopped.
const STILL: Duration = Duration::from_secs(10);
const STOPS: Duration = Duration::from_secs(1);

const ASKING: &str = "Asking a sub-agent";
const ASKED: &str = "Asked a sub-agent";

#[derive(Debug, Default)]
pub struct Helpers {
    /// By their sessions.
    kin: HashMap<String, Helper>,
    /// The agent named one, in this chat.
    pub named: bool,
    /// How many work, as the chat was told.
    working: usize,
}

#[derive(Debug, Default)]
struct Helper {
    /// The sub-agent it belongs to, if it is one's.
    of: Option<String>,
    title: String,
    about: String,
    /// The first message it was given: its id, and its beginning.
    given: Option<(String, String)>,
    /// Where it works, if not where the one it belongs to does.
    folder: Option<String>,
    /// It can be stopped alone.
    stops: bool,
    /// Its step, once it was seen to work, and how many prompts there were.
    step: Option<J>,
    prompts: u64,
    voice: Voice,
}

impl Helper {
    /// What it is called: by the agent, else by what it was told first or
    /// what it is for.
    fn name(&self) -> String {
        let given = self.given.as_ref().map_or("", |(_, words)| words.as_str());
        [self.title.as_str(), given, self.about.as_str()].into_iter().map(line).find(|words| !words.is_empty()).unwrap_or_default()
    }

    /// What it was given, as its step says it.
    fn task(&self) -> J {
        let given = self.given.as_ref().map(|(_, words)| words.trim()).filter(|words| !words.is_empty());
        given.map_or_else(J::obj, |words| J::obj().with("task", words))
    }

    fn works(&self) -> bool {
        self.step.as_ref().is_some_and(|step| step.str("state") == Some("doing"))
    }
}

/// The first line of `text` that has words, not whole where it is long.
fn line(text: &str) -> String {
    text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default().chars().take(200).collect()
}

/// The words of a message, given as one part or as a list of them.
fn words(content: &J) -> String {
    let parts = if let J::Arr(parts) = content { parts.as_slice() } else { std::slice::from_ref(content) };
    parts.iter().filter_map(|part| part.str("text")).collect()
}

impl Helpers {
    pub fn works(&self) -> bool {
        self.working > 0
    }

    /// Whether `session` is one's.
    pub fn has(&self, session: &str) -> bool {
        self.kin.contains_key(session)
    }

    /// The one whose step is `step`.
    fn at(&self, step: &str) -> Option<&String> {
        self.kin.iter().find(|(_, helper)| helper.step.as_ref().is_some_and(|own| own.str("id") == Some(step))).map(|(id, _)| id)
    }

    /// Forgets them: another process is begun, which names those it has.
    pub fn forget(&mut self) {
        self.kin.clear();
    }

    /// Where the one of `session` works.
    fn folder(&self, session: &str) -> Option<&str> {
        let mut next = self.kin.get(session);
        for _ in 0..KIN {
            let helper = next?;
            if helper.folder.is_some() {
                return helper.folder.as_deref();
            }
            next = self.kin.get(helper.of.as_deref()?);
        }
        None
    }
}

impl Acp {
    /// What the agent tells of a session: of the conversation, or of a
    /// sub-agent it named. What it tells of one it never named is none of
    /// this chat's, once it names them; an agent that names none has the
    /// conversation alone, whatever it calls it.
    pub(super) fn told(&mut self, params: &J) {
        let session = params.str("sessionId").unwrap_or_default();
        let update = params.get("update").cloned().unwrap_or_default();
        if update.str("sessionUpdate") == Some("subagent_update") {
            self.names(session, &update);
        } else if self.helpers.has(session) {
            self.helper_told(session, &update);
        } else if !self.helpers.named || session.is_empty() || session == self.session {
            self.update(update);
        }
    }

    /// The agent names a sub-agent of `parent`, or tells anew of one.
    fn names(&mut self, parent: &str, update: &J) {
        let Some(id) = update.str("sessionId").filter(|id| !id.is_empty() && *id != parent && *id != self.session) else { return };
        let of = (!parent.is_empty() && parent != self.session).then(|| parent.to_owned());
        if of.as_ref().is_some_and(|of| !self.helpers.has(of)) {
            return;
        }
        self.helpers.named = true;
        if !self.helpers.has(id) {
            if self.helpers.kin.len() >= KIN {
                self.helpers.kin.retain(|_, helper| helper.works());
            }
            self.helpers.kin.insert(id.to_owned(), Helper { of, ..Helper::default() });
        }
        let Some(helper) = self.helpers.kin.get_mut(id) else { return };
        // What is left out stays as it was. What it can and does is so now:
        // of a conversation that is told all over again it was so once.
        for (what, value) in update.members() {
            match what.as_str() {
                "title" => value.as_str().unwrap_or_default().clone_into(&mut helper.title),
                "description" => value.as_str().unwrap_or_default().clone_into(&mut helper.about),
                "cwd" => helper.folder = value.as_str().map(str::to_owned),
                "capabilities" if !self.loading => helper.stops = matches!(value.get("cancel"), Some(J::Obj(_))),
                _ => {}
            }
        }
        self.helper_shown(id);
        if let Some(state) = update.get("state").filter(|_| !self.loading) {
            self.helper_state(id, state);
        }
    }

    fn helper_state(&mut self, id: &str, state: &J) {
        match state.str("state") {
            Some("running" | "requires_action") => self.helper_works(id),
            Some("idle") => {
                let why = state.str("stopReason").unwrap_or("end_turn");
                match why {
                    "cancelled" => self.helper_over(id, "stopped", None),
                    "error" => self.helper_over(id, "failed", Some(state.get("error").and_then(|e| e.str("message")).unwrap_or("The agent does not say why."))),
                    "max_tokens" | "max_turn_requests" | "refusal" => {
                        let why = reason(why, self.who.title()).text;
                        self.helper_over(id, "failed", Some(&why));
                    }
                    _ => self.helper_over(id, "done", None),
                }
            }
            // It may work or not: it is not shown to.
            Some("unknown") | None => {
                if self.helpers.kin.get(id).is_some_and(Helper::works) {
                    let words = format!("{} no longer knows whether it works.", self.who.title());
                    self.helper_over(id, "stopped", Some(&words));
                }
            }
            // A state of the agent's own does not say that it ended.
            Some(_) => {}
        }
    }

    /// The step of a sub-agent, made and told of where it has none yet.
    fn helper_step(&mut self, id: &str) -> Option<String> {
        let known = self.helpers.kin.get(id)?.step.is_some();
        let own = self.helper_made(id)?;
        if !known && let Some(step) = self.helpers.kin.get(id).and_then(|helper| helper.step.clone()) {
            self.events.push(Event::Set(step));
        }
        Some(own)
    }

    /// Its step, made where it has none: in that of the one it belongs to.
    fn helper_made(&mut self, id: &str) -> Option<String> {
        let helper = self.helpers.kin.get(id)?;
        if let Some(step) = &helper.step {
            return step.str("id").map(str::to_owned);
        }
        let inside = helper.of.clone().and_then(|of| self.helper_step(&of));
        let own = self.made("sa");
        let helper = self.helpers.kin.get_mut(id)?;
        let mut step = J::obj().with("id", own.as_str()).with("kind", "step").with("verb", "agent").with("title", ASKED).with("what", helper.name()).with("state", "done");
        if let Some(inside) = inside {
            step.set("in", inside);
        }
        learns(&mut step, helper.task());
        helper.voice = Voice::inside(&own);
        helper.step = Some(step);
        helper.prompts = self.prompts;
        Some(own)
    }

    /// Its step says what it is called now, and whether it can be stopped.
    fn helper_shown(&mut self, id: &str) {
        let Some(helper) = self.helpers.kin.get_mut(id) else { return };
        let (name, stops, task) = (helper.name(), helper.stops && helper.works(), helper.task());
        let Some(step) = helper.step.as_mut() else { return };
        let was = step.clone();
        step.set("what", name);
        learns(step, task);
        if stops {
            step.set("stop", true);
        } else {
            step.remove("stop");
        }
        if *step != was {
            self.events.push(Event::Set(step.clone()));
        }
    }

    fn helper_works(&mut self, id: &str) {
        let Some(helper) = self.helpers.kin.get_mut(id).filter(|helper| !helper.works()) else { return };
        // What it is given under a later message is another step.
        if helper.prompts != self.prompts {
            helper.step = None;
        }
        self.helper_made(id);
        let Some(helper) = self.helpers.kin.get_mut(id) else { return };
        if let Some(step) = helper.step.as_mut() {
            for (what, value) in [("title", J::from(ASKING)), ("state", J::from("doing")), ("background", J::from(true)), ("began", J::from(js::now_ms().round()))] {
                step.set(what, value);
            }
            step.remove("ms");
            step.remove("out");
            if helper.stops {
                step.set("stop", true);
            }
            self.events.push(Event::Set(step.clone()));
        }
        self.helpers_counted();
    }

    /// It does nothing more for now, and why where that is not that it is
    /// done: what is open inside its step ends with it.
    fn helper_over(&mut self, id: &str, how: &'static str, why: Option<&str>) {
        // One never seen to work, in a turn the agent is in, was quick.
        let quick = self.prompt.as_ref().is_some_and(|(_, _, heard)| *heard);
        if self.helpers.kin.get(id).is_none_or(|helper| helper.step.is_none() && !quick) {
            return;
        }
        let known = self.helpers.kin.get(id).is_some_and(|helper| helper.step.is_some());
        let Some(own) = self.helper_made(id) else { return };
        let note = self.made("nt");
        let Some(helper) = self.helpers.kin.get_mut(id) else { return };
        let works = helper.works();
        let Some(step) = helper.step.as_mut().filter(|step| works || !known || step.str("state") != Some(how)) else { return };
        self.events.extend(helper.voice.over());
        match why {
            // Under what it said, where it said something.
            Some(why) if helper.voice.said => self.events.push(Event::Set(J::obj().with("id", note).with("kind", "note").with("in", own.as_str()).with("tone", if how == "failed" { "bad" } else { "plain" }).with("text", why))),
            Some(why) => step.set("out", why),
            None => {}
        }
        step.set("title", ASKED);
        step.set("state", how);
        step.remove("stop");
        if let Some(began) = step.num("began").filter(|_| works) {
            step.set("ms", (js::now_ms() - began).max(0.0));
        }
        self.events.push(Event::Set(step.clone()));
        if how == "stopped" && why.is_none() {
            self.unasked(|item| item.str("in") == Some(own.as_str()));
        }
        self.helpers_counted();
    }

    fn helpers_counted(&mut self) {
        let working = self.helpers.kin.values().filter(|helper| helper.works()).count();
        if working != self.helpers.working {
            self.helpers.working = working;
            self.events.push(Event::State(J::obj().with("background", if working == 0 { J::Null } else { J::from(working) })));
        }
    }

    /// What a sub-agent's own session tells. Its room, its plan and its
    /// options are not the conversation's.
    fn helper_told(&mut self, id: &str, update: &J) {
        if self.loading && !self.replay {
            return;
        }
        match update.str("sessionUpdate") {
            Some("agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "tool_call_update") => {
                self.helper_step(id);
                self.says(Some(id), update);
            }
            // What the agent told it to do, or another of its sub-agents.
            Some(kind @ ("session_message" | "session_message_chunk")) if update.str("senderSessionId") != Some(id) => {
                let Some(helper) = self.helpers.kin.get_mut(id) else { return };
                let message = update.str("messageId").unwrap_or_default();
                let (first, given) = helper.given.get_or_insert_with(|| (message.to_owned(), String::new()));
                if first != message {
                    return;
                }
                let content = update.get("content").map(words);
                match content {
                    Some(words) if kind == "session_message" => *given = words,
                    Some(words) if given.len() < 1024 => given.push_str(&words),
                    _ => {}
                }
                self.helper_shown(id);
            }
            _ => {}
        }
    }

    /// What the conversation, or the sub-agent of session `of`, says or does.
    pub(super) fn says(&mut self, of: Option<&str>, update: &J) {
        let voice = match of {
            None => &mut self.voice,
            Some(of) => match self.helpers.kin.get_mut(of) {
                Some(helper) => &mut helper.voice,
                None => return,
            },
        };
        let (nonce, parts) = (&self.nonce, &mut self.parts);
        let mut made = |of: &str| {
            *parts += 1;
            format!("{of}-{nonce}-{parts}")
        };
        let now = (!self.loading).then(Instant::now);
        let mut events = voice.takes(update, self.who.name(), &self.folder, now, &mut made);
        // One that works elsewhere runs its commands there.
        if let Some(folder) = of.and_then(|of| self.helpers.folder(of)).filter(|folder| *folder != self.folder) {
            for event in &mut events {
                if let Event::Set(item) = event
                    && let Some(here) = item.str(HERE).map(|here| within(folder, here))
                {
                    item.set(HERE, here);
                }
            }
        }
        self.events.extend(events);
    }

    /// A person allowed the step `step`, whosever it is.
    pub(super) fn allowed(&mut self, step: &str) {
        let now = Instant::now();
        self.voice.allowed(step, now);
        for helper in self.helpers.kin.values_mut() {
            helper.voice.allowed(step, now);
        }
    }

    /// The card `item` of a request for `session`: one a sub-agent asks is
    /// inside its step, and says whose it is and where that works, if not
    /// in the chat's folder. The step it is for has the chat's name.
    pub(super) fn whose(&mut self, session: &str, mut item: J) -> J {
        let Some(own) = self.helper_step(session) else {
            if let Some(step) = item.str("step").and_then(|call| self.voice.step(call)).map(str::to_owned) {
                item.set("step", step);
            }
            return item;
        };
        let Some(helper) = self.helpers.kin.get_mut(session) else { return item };
        self.events.extend(helper.voice.close());
        if let Some(step) = item.remove("step").and_then(|call| helper.voice.step(call.as_str()?).map(str::to_owned)) {
            item.set("step", step);
        }
        let name = helper.name();
        let mut why = if name.is_empty() { "For a sub-agent".to_owned() } else { format!("For a sub-agent: {name}") };
        if let Some(folder) = self.helpers.folder(session).filter(|folder| *folder != self.folder) {
            why = format!("{why}\nIt works in {folder}");
        }
        if let Some(more) = item.str("why") {
            why = format!("{why}\n{more}");
        }
        item.with("why", why).with("in", own)
    }

    /// Takes back the cards `which` holds for: each is answered cancelled.
    pub(super) fn unasked(&mut self, which: impl Fn(&J) -> bool) {
        let over: Vec<String> = self.asks.iter().filter(|(_, (_, item))| which(item)).map(|(key, _)| key.clone()).collect();
        for key in over {
            if let Some((id, item)) = self.asks.remove(&key) {
                self.reply(&id, J::obj().with("outcome", J::obj().with("outcome", "cancelled")));
                self.events.push(Event::Set(item.with("state", "gone")));
            }
        }
    }

    /// Whether the card `item` is of a sub-agent that works: it outlives the
    /// turn.
    pub(super) fn of_one_at_work(&self, item: &J) -> bool {
        item.str("in").and_then(|step| self.helpers.kin.get(self.helpers.at(step)?)).is_some_and(Helper::works)
    }

    /// Stops the sub-agent whose step is `step`, and nothing else: the agent
    /// says once it stopped.
    pub(super) fn stop_helper(&mut self, step: &str) -> Result<(), String> {
        let session = self.helpers.at(step).filter(|id| self.helpers.kin.get(*id).is_some_and(|helper| helper.stops && helper.works())).cloned();
        let session = session.ok_or("It has ended already, or cannot be stopped alone.")?;
        self.unasked(|item| item.str("in") == Some(step));
        self.notify("session/cancel", J::obj().with("sessionId", session));
        Ok(())
    }

    /// The agent's process is gone, and with it whoever worked for it.
    pub(super) fn helpers_lost(&mut self) {
        let working: Vec<String> = self.helpers.kin.iter().filter(|(_, helper)| helper.works()).map(|(id, _)| id.clone()).collect();
        for id in working {
            self.helper_over(&id, "stopped", None);
        }
        self.unasked(|item| item.get("in").is_some());
        self.helpers.forget();
    }

    /// The agent goes on without a prompt, as it may once a sub-agent
    /// brought something back: a turn like any other, that shows and can be
    /// stopped.
    pub(super) fn own_work(&mut self) {
        if self.prompt.is_some() || self.loading || !self.ready || !self.helpers.named {
            return;
        }
        if self.own.is_none() {
            if let Some(process) = self.process.as_mut() {
                process.turn(true);
            }
            let turn = self.made("t");
            self.events.push(Event::Set(J::obj().with("id", turn).with("kind", "turn").with("began", js::now_ms())));
        }
        self.own = Some(Instant::now());
    }

    /// When that turn is over, unless more is told until then: not while a
    /// step or a card of it is open, but where it was stopped.
    pub(super) fn own_over(&self) -> Option<Instant> {
        let last = self.own?;
        if self.stopping {
            return Some(last + STOPS);
        }
        let open = self.voice.doing() || self.asks.values().any(|(_, item)| item.get("in").is_none());
        (!open).then(|| last + STILL)
    }
}

#[cfg(test)]
mod tests;
