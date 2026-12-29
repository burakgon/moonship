//! `moonship chat --play FILE`: a conversation played from a script, with
//! no agent, so that windows and phones can be built and pictured.
//!
//! A script is JSON lines. A first line without `after` may name the
//! agent: `{"agent":"claude","name":"Claude Code"}`, and the session it
//! seems to have, which forks and side questions need; with `"deaf":true` it
//! does not hear a stop, and has to be ended. Every other line plays
//! `after` milliseconds after the one before it and carries what the
//! program tells clients (CONTRACT.md, section 3), without `n`:
//!
//!     {"after":0,"set":[ITEM,…]}            items, new or whole again
//!     {"after":40,"grow":{"id":"i3","text":"…"}}    or "out"; `from` is counted here
//!     {"after":0,"gone":["i9"]}
//!     {"after":0,"state":{…}}               options, can, context, limit, signin, form,
//!                                           doing; `phase`, `asks` and `queue` follow
//!                                           from the items
//!     {"after":0,"commands":[{"name":"/review","about":"…","hint":"…"}]}
//!                                           what "/" offers from then on
//!     {"after":0,"looks":{"mcp":{…},"context":{…}}}
//!                                           what the chat's panels are answered (0.29),
//!                                           by what they look at; a change is answered
//!                                           with the look of its panel, and a look the
//!                                           script has not is never answered
//!     {"after":0,"sent":"i8"}               the agent took a scripted message
//!     {"after":0,"end":"failed"}            the turn that runs ends: done, stopped,
//!                                           failed or unknown, and all in it with it
//!     "hold":true on any line               go on only once every card is answered
//!
//! Times named `began` or `until` under 10¹² are milliseconds from the
//! moment the line plays: -72000 is 72 seconds before. Requests are
//! answered simply: a sent message appears as sent, an answered card
//! closes, a stop ends the turn that runs and skips the rest of it.

use super::drive::{Driver, Event, Message};
use super::js::{self, J};
use super::talk::Back;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct Player {
    /// The script's lines, read one at a time as they play: a long script
    /// is never held as values.
    lines: Vec<String>,
    next: usize,
    /// The next line, read, and when it plays.
    ahead: Option<J>,
    due: Option<Instant>,
    /// Cards the script set that are still open, and whether it waits for
    /// them.
    open: Vec<String>,
    holding: bool,
    /// A stop skips the rest of the turn it ended.
    skipping: bool,
    /// It hears no stop, but for the one that ends it.
    deaf: bool,
    options: J,
    /// What `commands` answers, as the script last said.
    commands: J,
    /// What the chat's panels are answered, by what they look at.
    looks: J,
    events: Vec<Event>,
}

/// The script at `path`: its head, if it has one, and the player.
pub fn load(path: &str) -> Result<(J, Player), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("could not read {path} ({e})"))?;
    let mut head = J::obj();
    let mut lines = Vec::new();
    for (number, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let first = lines.is_empty() && head.members().is_empty();
        // Each line is checked now, so that a broken script fails at once;
        // it is read again when it plays.
        let value = J::parse(line).filter(|v| matches!(v, J::Obj(_))).ok_or_else(|| format!("{path}:{}: not a JSON object", number + 1))?;
        if first && value.get("after").is_none() && value.get("agent").is_some() {
            head = value;
        } else {
            lines.push(line.to_owned());
        }
    }
    let mut player =
        Player { lines, next: 0, ahead: None, due: None, open: Vec::new(), holding: false, skipping: false, deaf: head.flag("deaf"), options: J::Arr(Vec::new()), commands: J::Arr(Vec::new()), looks: J::obj(), events: Vec::new() };
    player.schedule(Instant::now());
    Ok((head, player))
}

impl Player {
    fn schedule(&mut self, from: Instant) {
        self.ahead = self.lines.get(self.next).and_then(|line| J::parse(line));
        self.due = self.ahead.as_ref().map(|line| from + Duration::from_millis(line.num("after").unwrap_or(0.0).max(0.0) as u64));
    }

    fn play(&mut self, line: J) {
        let now = js::now_ms();
        if self.skipping {
            let begins = line.arr("set").iter().any(|i| i.str("kind") == Some("turn") && i.get("end").is_none());
            if !begins {
                return;
            }
            self.skipping = false;
        }
        for item in line.arr("set") {
            let item = rebase(item.clone(), now);
            if item.str("kind") == Some("ask") {
                let id = item.str("id").unwrap_or_default().to_owned();
                self.open.retain(|o| *o != id);
                if item.str("state") == Some("open") {
                    self.open.push(id);
                }
            }
            self.events.push(Event::Set(item));
        }
        if let Some(grow) = line.get("grow") {
            let id = grow.str("id").unwrap_or_default().to_owned();
            for field in ["text", "out"] {
                if let Some(text) = grow.str(field) {
                    self.events.push(Event::Grow { id: id.clone(), field, text: text.to_owned() });
                }
            }
        }
        let gone: Vec<String> = line.arr("gone").iter().filter_map(|g| g.as_str().map(str::to_owned)).collect();
        if !gone.is_empty() {
            self.open.retain(|o| !gone.contains(o));
            self.events.push(Event::Gone(gone));
        }
        if let Some(state) = line.get("state") {
            let mut state = rebase(state.clone(), now);
            for key in ["phase", "asks", "queue"] {
                state.remove(key);
            }
            if let Some(options) = state.get("options") {
                self.options = options.clone();
            }
            self.events.push(Event::State(state));
        }
        if let Some(commands) = line.get("commands") {
            self.commands = commands.clone();
        }
        for (at, look) in line.get("looks").map(J::members).unwrap_or_default() {
            self.looks.set(at, look.clone());
        }
        if let Some(id) = line.str("sent") {
            self.events.push(Event::Sent(id.to_owned()));
        }
        if let Some(end) = line.str("end") {
            let end = match end {
                "done" => "done",
                "stopped" => "stopped",
                "unknown" => "unknown",
                _ => "failed",
            };
            self.open.clear();
            self.events.push(Event::Ended(end));
        }
        if line.flag("hold") {
            self.holding = true;
        }
    }
}

/// `began` and `until` under 10¹², taken as offsets from `now`.
fn rebase(value: J, now: f64) -> J {
    match value {
        J::Obj(members) => J::Obj(
            members
                .into_iter()
                .map(|(key, value)| match (key.as_str(), &value) {
                    ("began" | "until", J::Num(n)) if n.abs() < 1e12 => (key, J::Num(now + n)),
                    _ => (key, rebase(value, now)),
                })
                .collect(),
        ),
        J::Arr(values) => J::Arr(values.into_iter().map(|v| rebase(v, now)).collect()),
        other => other,
    }
}

impl Driver for Player {
    fn wake(&self) -> Option<Instant> {
        if self.holding && !self.open.is_empty() { None } else { self.due }
    }

    fn tick(&mut self, now: Instant) {
        if self.holding && self.open.is_empty() {
            self.holding = false;
            self.schedule(now);
        }
        // One line a round: what it brings is taken in and told before the
        // next is read, so that a long script never sits in memory at once.
        // A line that tells nothing (what "/" offers, the panels' looks, one
        // a stop skips) lets the next that is due play in the same round.
        while !self.holding && self.due.is_some_and(|due| due <= now) {
            let line = self.ahead.take().unwrap_or_default();
            self.next += 1;
            let told = self.events.len();
            self.play(line);
            self.schedule(now);
            if self.events.len() > told {
                break;
            }
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn send(&mut self, message: &Message) -> Result<bool, String> {
        self.events.push(Event::Sent(message.id.to_owned()));
        Ok(false)
    }

    fn answer(&mut self, ask: &J, _answer: &J) -> Result<bool, String> {
        let id = ask.str("id").unwrap_or_default();
        self.open.retain(|o| o != id);
        Ok(true)
    }

    fn commands(&mut self) -> J {
        self.commands.clone()
    }

    fn asks(&mut self, _key: &str, what: &str, request: &J) -> Result<Option<J>, String> {
        let at = match what {
            "look" => request.str("at").unwrap_or_default(),
            "mcp" if request.str("act") == Some("signin") => "signin",
            "mcp" => "mcp",
            "listed-agents" => "listed-agents",
            "shell" => {
                let line = request.str("command").unwrap_or_default();
                let id = format!("shell-{}", js::now_ms());
                self.events.push(Event::Set(J::obj().with("id", id).with("kind", "step").with("verb", "run").with("title", "You ran").with("what", line).with("state", "done").with("by", "you").with("out", "").with("exit", 0.0).with("ms", 40.0)));
                return Ok(Some(J::obj()));
            }
            _ => return Ok(Some(J::obj())),
        };
        // What the script does not answer is never answered, as an agent
        // that is slow: the panel says so in its time.
        Ok(self.looks.get(at).cloned())
    }

    fn stop(&mut self, hard: bool) -> Result<(), String> {
        if self.deaf && !hard {
            return Ok(());
        }
        self.open.clear();
        self.holding = false;
        self.skipping = true;
        self.events.push(Event::Ended("stopped"));
        Ok(())
    }

    fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
        let J::Arr(options) = &mut self.options else { return Err("This play has no options.".into()) };
        let option = options.iter_mut().find(|o| o.str("id") == Some(id)).ok_or("This play has no such option.")?;
        let shown = option.arr("choices").iter().find(|c| c.get("id") == Some(value)).and_then(|c| c.str("name")).map(str::to_owned);
        // Planning first, it goes back to the mode it was in, as Claude's
        // driver tells it.
        let plans = option.arr("choices").iter().any(|c| c.get("id") == Some(value) && c.flag("plan"));
        let was = option.get("value").cloned().unwrap_or(J::Null);
        let planned = option.arr("choices").iter().any(|c| c.get("id") == Some(&was) && c.flag("plan"));
        if plans && !planned {
            option.set("before", was);
        }
        option.set("value", value.clone());
        if let Some(shown) = shown {
            option.set("shown", shown);
        }
        self.events.push(Event::State(J::obj().with("options", self.options.clone())));
        Ok(())
    }

    fn act(&mut self, _item: &J, action: &str) -> Result<(), String> {
        if action == "continue-at-reset" {
            self.events.push(Event::State(J::obj().with("limit", J::Null)));
        }
        Ok(())
    }

    /// A played conversation goes back as any other, its agent with it.
    fn can_go_back(&self) -> bool {
        true
    }

    fn go_back(&mut self, _back: &Back) -> Result<J, String> {
        self.skipping = false;
        Ok(J::Null)
    }

    fn undo_back(&mut self, _was: &J) -> Result<(), String> {
        Ok(())
    }

    fn control(&mut self, what: &str, request: &J) -> Result<(), String> {
        match what {
            "form" => {
                let form = request.str("form").filter(|f| matches!(*f, "chat" | "terminal")).ok_or("Chat or terminal.")?;
                self.events.push(Event::State(J::obj().with("form", form)));
                Ok(())
            }
            _ => Err("A play does not do that.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_under_a_trillion_are_taken_from_now() {
        let item = J::parse(r#"{"id":"i1","kind":"turn","began":-72000,"limit":{"until":3600000},"at":4}"#).unwrap();
        let rebased = rebase(item, 1_797_000_000_000.0);
        assert_eq!(rebased.num("began"), Some(1_796_999_928_000.0));
        assert_eq!(rebased.get("limit").unwrap().num("until"), Some(1_797_003_600_000.0));
        assert_eq!(rebased.num("at"), Some(4.0));
    }
}
