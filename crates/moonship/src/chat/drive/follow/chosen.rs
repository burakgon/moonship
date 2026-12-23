//! What a client chooses in the chat of a conversation that goes on in its
//! Terminal: the model, how hard it thinks, what Claude Code may do unasked,
//! and Compact. Claude Code's own program takes each as from a person's keys
//! ([`super::typed`]), one at a time, while it is quiet; Compact by Moonship's
//! mod where that is there. What holds is read from what it writes down and
//! from what stands beside its prompt: a person chooses there as well.
use super::typed::{Choice, Compact, Pick, Round};
use super::way::Way;
use super::*;
use crate::chat::drive::alone::{Errand, Went};
use crate::chat::drive::claude::{effort_option, mode_option, model_name, model_option};
use crate::chat::drive::open::{self, Refusal};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// How often what stands beside the prompt is read while a client is there.
const BESIDE: Duration = Duration::from_secs(1);
/// How long a choice waits for what goes into the Terminal before it.
const WAITS: Duration = Duration::from_secs(12);
/// Why Full Access is not offered.
const NOT_FULL: &str = "Only where Claude Code was started with it.";
/// Why nothing is, while an answer runs or a question waits.
const NOT_NOW: &str = "Once it is quiet.";

/// What a client asked for.
#[derive(Debug, Clone, PartialEq)]
enum What {
    Model(String),
    Effort(String),
    Mode(String),
    /// With what the summary should keep.
    Compact(String),
}

impl What {
    /// Why it is not done, where nobody can say more.
    fn not(&self) -> Refusal {
        match self {
            What::Compact(_) => open::in_the_terminal(),
            _ => open::choose_there(),
        }
    }

    /// The option it is of, by its id, and the value: none for what is none.
    fn option(&self) -> Option<(&'static str, &str)> {
        match self {
            What::Model(value) => Some(("model", value)),
            What::Effort(value) => Some(("effort", value)),
            What::Mode(value) => Some(("mode", value)),
            What::Compact(_) => None,
        }
    }

    /// Why it waits for an answer to end.
    fn works(&self) -> Refusal {
        match self {
            What::Compact(_) => "Compact once it is quiet.".into(),
            _ => open::works(),
        }
    }
}

/// One of them on its way in, answered by its `key` once it is over.
#[derive(Debug)]
struct Change {
    key: String,
    what: What,
    /// None while something else goes in.
    way: Option<Way>,
    until: Instant,
}

#[derive(Debug, Default)]
pub(super) struct Chosen {
    changes: VecDeque<Change>,
    /// The models as Claude Code lists them to a program, once it has, and
    /// its answer while it is awaited.
    models: Vec<J>,
    asked: Option<Receiver<Vec<J>>>,
    /// Whether a client is there, and when what stands beside the prompt is
    /// read next.
    seen: bool,
    beside: Option<Instant>,
    /// Whether this Claude Code can be let do everything unasked, once that
    /// was looked at.
    full: Option<bool>,
    /// The mode it was in before it planned.
    before: Option<String>,
}

impl Chosen {
    /// Whether a choice is on its way in: nothing else is typed meanwhile.
    pub(super) fn busy(&self) -> bool {
        self.changes.front().is_some_and(|change| change.way.is_some())
    }

    pub(super) fn wake(&self) -> Option<Instant> {
        let change = self.changes.front()?;
        Some(change.way.as_ref().map_or_else(|| Instant::now() + STEP, Way::wake))
    }

    /// Whether a client is there.
    pub(super) fn seen(&self) -> bool {
        self.seen
    }

    /// What stands beside the prompt is read at the next turn.
    pub(super) fn again(&mut self) {
        self.beside = None;
    }

    /// The value of option `id` that is on its way in, the last where more
    /// are.
    fn comes(&self, id: &str) -> Option<&str> {
        self.changes.iter().rev().filter_map(|change| change.what.option()).find(|(of, _)| *of == id).map(|(_, value)| value)
    }

    /// The row of the model with that `value`.
    fn row(&self, value: &str) -> Option<&J> {
        self.models.iter().find(|m| m.str("value") == Some(value))
    }
}

/// The row of `models` that is the model `id`: its own rather than that of
/// the default, which stands for one of them.
fn listed<'a>(models: &'a [J], id: &str) -> Option<&'a J> {
    let is = |m: &&J| m.str("resolvedModel") == Some(id) || m.str("value") == Some(id);
    models.iter().filter(|m| m.str("value") != Some("default")).find(is).or_else(|| models.iter().find(is))
}

/// The rows a choice is made of: without that of the default where another
/// is the same model.
fn offered(models: &[J]) -> Vec<J> {
    let other = |m: &J| m.str("resolvedModel").and_then(|id| listed(models, id)).is_some_and(|row| row.str("value") != Some("default"));
    models.iter().filter(|m| m.str("value") != Some("default") || !other(m)).cloned().collect()
}

impl Follow {
    /// A client came, or the last one left. The first has Claude Code asked
    /// for its models, away from the loop.
    pub(super) fn looked_at(&mut self, seen: bool) {
        self.chosen.seen = seen;
        if !seen || !self.chosen.models.is_empty() || self.chosen.asked.is_some() {
            return;
        }
        let folder = crate::sys::variable(self.told.pid, "CLAUDE_CONFIG_DIR").filter(|folder| !folder.is_empty()).map(PathBuf::from);
        let (tell, told) = channel();
        let asks = move || {
            let _ = tell.send(crate::models::of_claude(folder.as_deref()));
        };
        if std::thread::Builder::new().name("chat-models".into()).spawn(asks).is_ok() {
            self.chosen.asked = Some(told);
        }
    }

    /// The models, once they came, and what stands beside the prompt now.
    pub(super) fn beside(&mut self, now: Instant) {
        if let Some(asked) = &self.chosen.asked {
            match asked.try_recv() {
                Ok(models) => (self.chosen.models, self.chosen.asked) = (models, None),
                Err(TryRecvError::Disconnected) => self.chosen.asked = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if !self.chosen.seen || self.told.status == "blocked" || self.chosen.beside.is_some_and(|at| now < at) {
            return;
        }
        self.chosen.beside = Some(now + BESIDE);
        let Some(screen) = self.screen().ok().filter(|screen| !screen.modes().synchronized) else { return };
        if let Some(mode) = prompt::access(&screen) {
            self.reader.mode = Some(mode.to_owned());
        }
        if let Some(effort) = prompt::effort(&screen) {
            self.reader.effort = Some(effort);
        }
    }

    /// The row of the model that answers, where it is listed.
    fn model(&self) -> Option<&J> {
        let models = &self.chosen.models;
        // A model of a larger size goes by a name of its own in the request.
        let asked = self.reader.requested.as_deref().and_then(|id| listed(models, id));
        asked.or_else(|| self.reader.model.as_deref().and_then(|id| listed(models, id)))
    }

    /// Whether `what` holds already.
    fn is_so(&self, what: &What) -> bool {
        match what {
            What::Model(value) => self.model().is_some_and(|row| row.str("value") == Some(value)),
            What::Effort(level) => self.reader.effort.as_ref() == Some(level),
            What::Mode(mode) => self.reader.mode.as_ref() == Some(mode),
            What::Compact(_) => false,
        }
    }

    /// The options, as Claude Code's record and its screen tell them. One
    /// that was chosen here shows so at once, and takes no other until it is.
    pub(super) fn options(&mut self) -> Vec<J> {
        // One started with it can go back to it; so can one that was in it.
        let mode = self.reader.mode.clone();
        let pid = self.told.pid;
        let full = self.chosen.full.get_or_insert_with(|| may_do_all(&crate::sys::arguments(pid)));
        *full |= mode.as_deref() == Some("bypassPermissions");
        let not_full = (!*full).then_some(NOT_FULL);
        if let Some(mode) = mode.clone().filter(|mode| mode != "plan") {
            self.chosen.before = Some(mode);
        }
        let chosen = &self.chosen;
        let models = &chosen.models;
        let comes = chosen.comes("model").and_then(|value| chosen.row(value));
        let model = comes.map_or(self.reader.model.as_deref(), |row| row.str("resolvedModel").or(row.str("value")));
        let row = comes.or_else(|| self.model());
        let (value, shown) = match (row, model) {
            // The default goes by the model it stands for.
            (Some(row), Some(id)) if row.str("value") == Some("default") => ("default", model_name(id)),
            (Some(row), _) => (row.str("value").unwrap_or_default(), row.str("displayName").unwrap_or_default().to_owned()),
            (None, Some(id)) => (id, model_name(id)),
            // Nothing was answered yet.
            (None, None) => ("", "Model".to_owned()),
        };
        let mut options = Vec::new();
        if !models.is_empty() {
            options.push(model_option(value, &shown, &offered(models)));
            options.extend(effort_option(row, chosen.comes("effort").or(self.reader.effort.as_deref()).unwrap_or_default()));
        } else if !value.is_empty() {
            options.push(model_option(value, &shown, &[]).with("locked", true));
        }
        options.extend(mode.map(|mode| mode_option(chosen.comes("mode").unwrap_or(&mode), row, chosen.before.as_deref(), not_full)));
        let busy = matches!(self.told.status.as_str(), "working" | "blocked");
        for option in options.iter_mut().filter(|option| !option.flag("locked")) {
            if busy || option.str("id").is_some_and(|id| chosen.comes(id).is_some()) {
                option.set("why", NOT_NOW);
            }
        }
        options
    }

    /// A client asks for `what`: answered once Claude Code has it, or said
    /// why not.
    pub(super) fn change(&mut self, key: &str, what: &str, request: &J) -> Result<(), String> {
        let id = request.str("id").unwrap_or_default();
        let value = request.str("value").unwrap_or_default().to_owned();
        let what = match (what, id) {
            ("compact", _) => What::Compact(request.str("words").unwrap_or_default().to_owned()),
            (_, "model") => What::Model(value.clone()),
            (_, "effort") => What::Effort(value.clone()),
            (_, "mode") => What::Mode(value.clone()),
            _ => return Err(crate::chat::asked::NOT_HERE.into()),
        };
        let said = match self.told.status.as_str() {
            _ if self.is_so(&what) && self.chosen.changes.is_empty() => Some(Ok(J::obj())),
            "working" => Some(Err(what.works())),
            "blocked" => Some(Err(open::asks())),
            _ => None,
        };
        match said {
            Some(said) => self.events.push(Event::Answer(key.to_owned(), said)),
            None => {
                self.chosen.changes.push_back(Change { key: key.to_owned(), what, way: None, until: Instant::now() + WAITS });
                self.tell_state();
            }
        }
        Ok(())
    }

    /// The first of what was asked for, a step on. It begins once no message
    /// is being typed, and nothing else is to be shown.
    pub(super) fn changing(&mut self, now: Instant) {
        let Some(mut change) = self.chosen.changes.pop_front() else { return };
        let Some(way) = change.way.as_mut() else {
            if now >= change.until {
                let why = change.what.works();
                return self.changed(change, Err(why));
            }
            if self.going.is_none() && self.out.front().is_none_or(|out| out.step == Step::Waits) {
                // It was chosen twice, or by its person there meanwhile.
                if self.is_so(&change.what) {
                    return self.changed(change, Ok(J::obj()));
                }
                change.way = self.way(&change.what, now);
                if change.way.is_none() {
                    return self.not_changed(change);
                }
            }
            return self.chosen.changes.push_front(change);
        };
        let went = way.tick(&mut self.watch, &mut self.line, self.told.pid, now);
        self.went(change, went);
    }

    /// What the mod said to what it was asked with number `n`, or that it
    /// went.
    pub(super) fn mod_changed(&mut self, answer: Option<(u64, &Result<J, String>)>, now: Instant) {
        let Some(mut change) = self.chosen.changes.pop_front() else { return };
        let went = change.way.as_mut().and_then(|way| match answer {
            Some((n, said)) => way.answered(&mut self.watch, n, said, now),
            None => way.gone(),
        });
        self.went(change, went.unwrap_or(Went::On));
    }

    /// How far `change` is, or how it ended.
    fn went(&mut self, mut change: Change, went: Went) {
        if !matches!(went, Went::On | Went::Now)
            && let Some(way) = change.way.take()
        {
            way.signed(&mut self.watch);
        }
        match went {
            Went::On | Went::Now => self.chosen.changes.push_front(change),
            Went::Done => {
                self.took(&change.what);
                self.changed(change, Ok(J::obj()));
            }
            Went::Unsigned => self.not_changed(change),
            Went::Not(why) => {
                let why = if why == open::works() { change.what.works() } else { why };
                self.changed(change, Err(why));
            }
        }
    }

    /// How it goes in; none where it cannot.
    fn way(&self, what: &What, now: Instant) -> Option<Way> {
        let keys: Box<dyn Errand> = match what {
            What::Model(value) => {
                let name = self.chosen.row(value)?.str("displayName")?;
                Box::new(Choice::new(Pick::Model(name.to_owned())))
            }
            What::Effort(level) => Box::new(Choice::new(Pick::Effort(level.clone()))),
            What::Mode(mode) => Box::new(Round::new(mode)),
            What::Compact(words) => {
                let mut asks = J::obj().with("do", "compact");
                if !words.trim().is_empty() {
                    asks.set("words", words.trim());
                }
                let keys = Compact::new(words).map(|keys| Box::new(keys) as Box<dyn Errand>);
                return Way::new(&self.line, asks, keys, now);
            }
        };
        Some(Way::typed(keys, now))
    }

    /// Claude Code took it: it holds before the next answer tells of it.
    fn took(&mut self, what: &What) {
        match what {
            What::Model(value) => {
                let model = self.chosen.row(value).and_then(|m| m.str("resolvedModel")).unwrap_or(value).to_owned();
                self.reader.takes(&model);
                self.reader.requested = Some(model);
                self.measured_anew();
            }
            What::Effort(level) => self.reader.effort = Some(level.clone()),
            What::Mode(mode) => self.reader.mode = Some(mode.clone()),
            What::Compact(_) => {}
        }
        self.chosen.again();
        self.tell_state();
    }

    fn not_changed(&mut self, change: Change) {
        let why = change.what.not();
        self.changed(change, Err(why));
    }

    /// It is over: what holds is told before the answer.
    fn changed(&mut self, change: Change, said: Result<J, Refusal>) {
        self.tell_state();
        self.events.push(Event::Answer(change.key, said));
    }

    /// Nothing more goes in: the Terminal, or this program, ends.
    pub(super) fn none_changed(&mut self, why: &str) {
        for change in std::mem::take(&mut self.chosen.changes) {
            if let Some(way) = change.way {
                way.signed(&mut self.watch);
            }
            self.events.push(Event::Answer(change.key, Err(why.into())));
        }
    }
}

/// Whether Claude Code started with these `arguments` can be let do
/// everything unasked: it goes on to that mode only then.
fn may_do_all(arguments: &[String]) -> bool {
    arguments.iter().any(|a| matches!(a.as_str(), "--dangerously-skip-permissions" | "--allow-dangerously-skip-permissions" | "--permission-mode=bypassPermissions"))
        || arguments.windows(2).any(|two| two[0] == "--permission-mode" && two[1] == "bypassPermissions")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Claude Code lists them, cut to what is read.
    fn models() -> Vec<J> {
        let rows = r#"[{"value":"default","resolvedModel":"claude-opus-5-5","displayName":"Default (recommended)"},{"value":"opus","resolvedModel":"claude-opus-5-5","displayName":"Opus 5.5"},{"value":"opus[1m]","resolvedModel":"claude-opus-5-5[1m]","displayName":"Opus 5.5 (1M context)"},{"value":"haiku","resolvedModel":"claude-haiku-5-5","displayName":"Haiku 5.5"}]"#;
        J::parse(rows).unwrap().as_arr().to_vec()
    }

    #[test]
    fn a_model_is_the_row_of_its_own_and_the_default_is_offered_only_where_no_other_row_is_it() {
        let names = |rows: &[J]| rows.iter().filter_map(|m| m.str("value")).map(str::to_owned).collect::<Vec<_>>();
        let rows = models();
        let is = |id: &str| listed(&rows, id).and_then(|m| m.str("value"));
        assert_eq!((is("claude-opus-5-5"), is("claude-opus-5-5[1m]"), is("haiku"), is("claude-opus-4-8")), (Some("opus"), Some("opus[1m]"), Some("haiku"), None));
        assert_eq!(names(&offered(&rows)), ["opus", "opus[1m]", "haiku"]);
        let alone = [rows[0].clone(), rows[3].clone()];
        assert_eq!((names(&offered(&alone)), listed(&alone, "claude-opus-5-5").and_then(|m| m.str("value"))), (vec!["default".to_owned(), "haiku".into()], Some("default")));
    }

    #[test]
    fn everything_unasked_is_offered_only_where_claude_code_was_started_with_it() {
        let started = |line: &str| may_do_all(&line.split(' ').map(str::to_owned).collect::<Vec<_>>());
        for line in ["claude --dangerously-skip-permissions", "claude --allow-dangerously-skip-permissions -c", "claude --permission-mode bypassPermissions", "claude --permission-mode=bypassPermissions"] {
            assert!(started(line), "{line}");
        }
        assert!(!started("claude --permission-mode plan") && !started("claude bypassPermissions --permission-mode"));
    }
}
