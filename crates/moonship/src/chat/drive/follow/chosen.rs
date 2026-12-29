//! What a client chooses in the chat of a conversation that goes on in its
//! Terminal: the model, how hard it thinks, what Claude Code may do unasked,
//! Compact, and what the conversation is called. Claude Code's own program
//! takes each as from a person's keys ([`super::typed`]), one at a time, while
//! it is quiet; Compact by Moonship's mod where that is there, and a name also
//! while an answer runs. The keys would give leave where Claude Code asks for
//! it: the mod keeps it from asking for as long as they go in, and with that a
//! model, a level and a mode go in while an answer runs, too. What holds is
//! read from what it writes down and from what stands beside its prompt: a
//! person chooses there as well.
use super::typed::{Choice, Compact, Pick, Rename, Round, free};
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
/// How long a person may stand in a mode on the way to another: Shift+Tab
/// goes from one to the next.
const PASSES: Duration = Duration::from_secs(3);
/// How long the mod may take to say whether nothing comes up; and how long the
/// keys of one choice may take then: less than it holds that back.
const HEARS: Duration = Duration::from_millis(1500);
const HOLDS: Duration = Duration::from_secs(5);
/// Why Full Access is not offered.
const NOT_FULL: &str = "Only where Claude Code was started with it.";
/// Why nothing is, while an answer runs or a question waits.
const NOT_NOW: &str = "Once it is quiet.";
/// Why the model is not, until Claude Code told which there are.
const ASKS: &str = "Asking Claude Code for its models…";

/// What a client asked for.
#[derive(Debug, Clone, PartialEq)]
enum What {
    Model(String),
    Effort(String),
    Mode(String),
    /// With what the summary should keep.
    Compact(String),
    /// What the conversation is to be called.
    Name(String),
}

impl What {
    /// Why it is not done, where nobody can say more.
    fn not(&self) -> Refusal {
        match self {
            What::Compact(_) | What::Name(_) => open::in_the_terminal(),
            _ => open::choose_there(),
        }
    }

    /// The option it is of, by its id, and the value: none for what is none.
    fn option(&self) -> Option<(&'static str, &str)> {
        match self {
            What::Model(value) => Some(("model", value)),
            What::Effort(value) => Some(("effort", value)),
            What::Mode(value) => Some(("mode", value)),
            What::Compact(_) | What::Name(_) => None,
        }
    }

    /// Whether its keys would give leave at a dialog that comes up.
    fn presses(&self) -> bool {
        !matches!(self, What::Compact(_))
    }

    /// Why it waits for an answer to end.
    fn works(&self) -> Refusal {
        match self {
            What::Compact(_) => "Compact once it is quiet.".into(),
            What::Name(_) => "Something else goes into the Terminal now. Try again in a moment.".into(),
            _ => open::works(),
        }
    }
}

/// Whether what Claude Code would ask is held back while the keys go in.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Held {
    Not,
    /// The mod was asked for it, with this number.
    Asked(u64),
    Since(Instant),
}

/// One of them on its way in, answered by its `key` once it is over.
#[derive(Debug)]
struct Change {
    key: String,
    what: What,
    held: Held,
    /// None while something else goes in.
    way: Option<Way>,
    until: Instant,
}

#[derive(Debug, Default)]
pub(super) struct Chosen {
    changes: VecDeque<Change>,
    /// The models as Claude Code lists them to a program, once it has; its
    /// answer while it is awaited; and whether the last one had none.
    models: Vec<J>,
    asked: Option<Receiver<Vec<J>>>,
    none: bool,
    /// Whether a client is there, and when what stands beside the prompt is
    /// read next.
    seen: bool,
    beside: Option<Instant>,
    /// Whether this Claude Code can be let do everything unasked, once that
    /// was looked at.
    full: Option<bool>,
    /// Whether the mod tells the mode: then the screen is not asked for it.
    tells: bool,
    /// The mode it is in, and since when: none where it was chosen here, or
    /// stood so before this reader came.
    within: Option<(String, Option<Instant>)>,
    /// The one that held before it, or before those that were only passed.
    before: Option<String>,
}

impl Chosen {
    /// Whether a choice is on its way in: nothing else is typed meanwhile.
    pub(super) fn busy(&self) -> bool {
        self.changes.front().is_some_and(|change| change.way.is_some() || change.held != Held::Not)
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

    /// The same conversation goes on in another process: what there is to
    /// choose stays, and who looks.
    pub(super) fn elsewhere(&mut self) {
        let before = std::mem::take(self);
        *self = Chosen { seen: before.seen, models: before.models, asked: before.asked, none: before.none, ..Chosen::default() };
    }

    /// It is in `mode` now, `since` then.
    fn enters(&mut self, mode: &str, since: Option<Instant>) {
        if self.within.as_ref().is_some_and(|(is, _)| is == mode) {
            return;
        }
        if let Some((was, since)) = self.within.replace((mode.to_owned(), since))
            && was != "plan"
            && since.is_none_or(|since| since.elapsed() >= PASSES)
        {
            self.before = Some(was);
        }
    }

    /// The mode it goes back to from planning.
    fn back_to(&self) -> Option<&str> {
        let held = self.within.as_ref().map(|(mode, _)| mode.as_str()).filter(|mode| *mode != "plan");
        held.or(self.before.as_deref())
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
    /// Whether clients are there, told with each turn of the loop. The first
    /// that comes has Claude Code asked for its models, away from the loop;
    /// where it told of none it is asked again only as somebody comes anew.
    pub(super) fn looked_at(&mut self, seen: bool) {
        let comes = seen && !std::mem::replace(&mut self.chosen.seen, seen);
        if seen && (comes || !self.chosen.none) {
            self.asks_for_models();
        }
    }

    /// Asks Claude Code for its models, unless they are known or on their
    /// way.
    fn asks_for_models(&mut self) {
        if !self.chosen.models.is_empty() || self.chosen.asked.is_some() {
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
        let told = self.chosen.asked.as_ref().map(Receiver::try_recv);
        if let Some(models) = told.filter(|told| !matches!(told, Err(TryRecvError::Empty))).map(Result::unwrap_or_default) {
            (self.chosen.none, self.chosen.models, self.chosen.asked) = (models.is_empty(), models, None);
        }
        if !self.chosen.seen || self.told.status == "blocked" || self.listed() || self.chosen.beside.is_some_and(|at| now < at) {
            return;
        }
        self.chosen.beside = Some(now + BESIDE);
        let Some(screen) = self.screen().ok().filter(|screen| !screen.modes().synchronized) else { return };
        if let Some(mode) = prompt::access(&screen).filter(|_| !self.chosen.tells) {
            self.reader.enters(mode.to_owned());
        }
        if let Some(effort) = prompt::effort(&screen) {
            self.reader.effort = Some(effort);
        }
    }

    /// The mod says which mode Claude Code is in.
    pub(super) fn is_in(&mut self, mode: String) {
        self.chosen.tells = true;
        self.reader.enters(mode);
    }

    /// Whether a model, a level or a mode has to wait for the answer that
    /// runs, or for the person's own: nobody keeps a dialog away then.
    fn later(&self) -> bool {
        match self.told.status.as_str() {
            "working" => !self.line.can("hold"),
            status => status == "blocked",
        }
    }

    /// What Claude Code was started with, its `arguments`, holds while nobody
    /// tells more: so a new conversation says what it may do unasked, and how
    /// hard it thinks, before anything is written down or stands on its
    /// screen. Whether they say anything.
    pub(super) fn started_with(&mut self, arguments: &[String]) -> bool {
        let options = &arguments[..arguments.iter().position(|a| a == "--").unwrap_or(arguments.len())];
        let given = |flag: &str| {
            options.iter().enumerate().rev().find_map(|(at, a)| match a.strip_prefix(flag)? {
                "" => options.get(at + 1).map(String::as_str),
                value => value.strip_prefix('='),
            })
        };
        let all = options.iter().any(|a| a == "--dangerously-skip-permissions").then_some("bypassPermissions");
        let mode = all.or_else(|| given("--permission-mode")).filter(|_| self.reader.mode.is_none());
        let effort = given("--effort").filter(|_| self.reader.effort.is_none());
        if let Some(mode) = mode {
            self.reader.enters(mode.to_owned());
        }
        if let Some(effort) = effort {
            self.reader.effort = Some(effort.to_owned());
        }
        mode.or(effort).is_some()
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
            What::Name(name) => self.reader.called.person() == Some(name),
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
        // While one is on its way, what is read is passed.
        if let Some(mode) = mode.as_deref().filter(|_| self.chosen.comes("mode").is_none()) {
            let since = self.chosen.within.is_some().then(Instant::now);
            self.chosen.enters(mode, since);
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
            options.extend(effort_option(row, chosen.comes("effort").or(self.reader.effort.as_deref()).unwrap_or_default(), None));
        } else if !value.is_empty() {
            let why = if chosen.none { open::choose_there().why } else { ASKS.to_owned() };
            options.push(model_option(value, &shown, &[]).with("locked", true).with("why", why));
        }
        options.extend(mode.map(|mode| mode_option(chosen.comes("mode").unwrap_or(&mode), row, chosen.back_to(), not_full)));
        let busy = self.later();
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
            ("name", _) => What::Name(request.str("text").unwrap_or_default().to_owned()),
            (_, "model") => What::Model(value.clone()),
            (_, "effort") => What::Effort(value.clone()),
            (_, "mode") => What::Mode(value.clone()),
            _ => return Err(crate::chat::asked::NOT_HERE.into()),
        };
        let said = match self.told.status.as_str() {
            _ if self.is_so(&what) && self.chosen.changes.is_empty() => Some(Ok(J::obj())),
            // A name is taken while an answer runs, too.
            "working" if matches!(what, What::Compact(_)) || self.later() && !matches!(what, What::Name(_)) => Some(Err(what.works())),
            "blocked" => Some(Err(open::asks())),
            _ => None,
        };
        match said {
            Some(said) => self.events.push(Event::Answer(key.to_owned(), said)),
            None => {
                // The one that showed as this was chosen is no passing one.
                if let (What::Mode(_), Some((_, since))) = (&what, &mut self.chosen.within) {
                    *since = None;
                }
                // A message that waited may go with a model where nobody has
                // looked since this program began.
                if matches!(what, What::Model(_)) && !self.chosen.none {
                    self.asks_for_models();
                }
                self.chosen.changes.push_back(Change { key: key.to_owned(), what, held: Held::Not, way: None, until: Instant::now() + WAITS });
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
            // It asks by now: that is its person's to answer first.
            let asks = change.what.presses() && self.told.status == "blocked";
            if asks || now >= change.until {
                let why = if asks { open::asks() } else { change.what.works() };
                return self.changed(change, Err(why));
            }
            let unknown = matches!(change.what, What::Model(_)) && self.chosen.asked.is_some();
            let waits = unknown || matches!(change.held, Held::Asked(_));
            if !waits && self.going.is_none() && self.out.front().is_none_or(|out| out.step == Step::Waits) {
                // It was chosen twice, or by its person there meanwhile.
                if self.is_so(&change.what) {
                    return self.changed(change, Ok(J::obj()));
                }
                let holds = (change.held == Held::Not && change.what.presses() && self.line.can("hold")).then(|| self.line.ask(J::obj().with("do", "hold"), HEARS));
                if let Some(asked) = holds.flatten() {
                    change.held = Held::Asked(asked);
                } else {
                    match self.way(&change.what, change.held != Held::Not, now) {
                        Ok(way) => change.way = Some(way),
                        Err(why) => return self.changed(change, Err(why)),
                    }
                }
            }
            return self.chosen.changes.push_front(change);
        };
        let over = matches!(change.held, Held::Since(at) if now >= at + HOLDS);
        let went = if over { Went::Unsigned } else { way.tick(&mut self.watch, &mut self.line, self.told.pid, now) };
        // Its record may say so before the screen is read again.
        let named = matches!(change.what, What::Name(_)) && self.is_so(&change.what);
        self.went(change, if named { Went::Done } else { went });
    }

    /// What the mod said to what it was asked with number `n`, or that it
    /// went.
    pub(super) fn mod_changed(&mut self, answer: Option<(u64, &Result<J, String>)>, now: Instant) {
        if answer.is_none() {
            self.chosen.tells = false;
        }
        let Some(mut change) = self.chosen.changes.pop_front() else { return };
        if let Held::Asked(asked) = change.held {
            // Something is asked there any moment: it is tried again until that
            // is told, or was settled without its person.
            match answer {
                Some((n, said)) if n == asked => change.held = if *said == Ok(J::Bool(true)) { Held::Since(now) } else { Held::Not },
                Some(_) => {}
                None => change.held = Held::Not,
            }
            return self.chosen.changes.push_front(change);
        }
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

    /// How it goes in, or why it cannot; also while an answer runs, where what
    /// would be asked meanwhile is `held` back.
    fn way(&self, what: &What, held: bool, now: Instant) -> Result<Way, Refusal> {
        let not = |name| if free(&[name], &self.own_commands()).is_none() { Err(open::taken(name)) } else { Ok(()) };
        let keys: Box<dyn Errand> = match what {
            What::Model(value) => {
                let name = self.chosen.row(value).and_then(|row| row.str("displayName")).ok_or_else(|| what.not())?;
                not("/model")?;
                Box::new(Choice::new(Pick::Model(name.to_owned())).held(held))
            }
            What::Effort(level) => {
                not("/model")?;
                Box::new(Choice::new(Pick::Effort(level.clone())).held(held))
            }
            What::Mode(mode) => Box::new(Round::new(mode).held(held)),
            What::Name(name) => {
                not("/rename")?;
                Box::new(Rename::new(name).ok_or_else(|| what.not())?)
            }
            What::Compact(words) => {
                let mut asks = J::obj().with("do", "compact");
                if !words.trim().is_empty() {
                    asks.set("words", words.trim());
                }
                let taken = not("/compact");
                let keys = Compact::new(words).filter(|_| taken.is_ok()).map(|keys| Box::new(keys) as Box<dyn Errand>);
                return Way::new(&self.line, asks, keys, now).ok_or_else(|| taken.err().unwrap_or_else(|| what.not()));
            }
        };
        Ok(Way::typed(keys, now))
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
            What::Mode(mode) => {
                self.chosen.enters(mode, None);
                self.reader.enters(mode.clone());
            }
            What::Compact(_) | What::Name(_) => {}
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
        self.lets_go(change.held);
        self.tell_state();
        self.events.push(Event::Answer(change.key, said));
    }

    /// What was held back for its keys comes up now.
    fn lets_go(&mut self, held: Held) {
        if held != Held::Not {
            self.line.ask(J::obj().with("do", "go"), HEARS);
        }
    }

    /// Nothing more goes in: the Terminal, or this program, ends.
    pub(super) fn none_changed(&mut self, why: &str) {
        for change in std::mem::take(&mut self.chosen.changes) {
            if let Some(way) = change.way {
                way.signed(&mut self.watch);
            }
            self.lets_go(change.held);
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
pub(super) mod tests {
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

    pub fn follow() -> Follow {
        let (ours, _) = std::os::unix::net::UnixStream::pair().unwrap();
        let told = Told { agent: "claude".into(), pid: i32::MAX, session: "one".into(), ..Told::default() };
        Follow::new(Watch::stand_in(7, ours, Instant::now()), told)
    }

    /// Each asking starts a Claude Code: with somebody there all the while,
    /// one that told of no models is not asked at every turn of the loop.
    #[test]
    fn a_claude_code_that_told_of_no_models_is_not_asked_over_and_over() {
        let mut reader = follow();
        let (tell, asked) = channel();
        (reader.chosen.seen, reader.chosen.asked) = (true, Some(asked));
        tell.send(Vec::new()).unwrap();
        reader.beside(Instant::now());
        for _ in 0..3 {
            reader.looked_at(true);
            assert!(reader.chosen.none && reader.chosen.asked.is_none());
        }
    }

    /// A message that waits may go with a model of its own where nobody has
    /// looked since the chat's program began: Claude Code is asked which there
    /// are before it is said that this one is none.
    #[test]
    fn a_model_chosen_before_anybody_looked_waits_for_the_models_to_be_known() {
        for (told, goes) in [(models(), true), (Vec::new(), false)] {
            let mut reader = follow();
            let (tell, asked) = channel();
            reader.chosen.asked = Some(asked);
            reader.change("k", "option", &J::obj().with("id", "model").with("value", "haiku")).unwrap();
            let now = Instant::now();
            let answered = |reader: &mut Follow| reader.events.drain(..).filter(|event| matches!(event, Event::Answer(..))).count();
            reader.beside(now);
            reader.changing(now);
            assert_eq!((answered(&mut reader), reader.chosen.changes.len(), reader.chosen.busy()), (0, 1, false));
            tell.send(told).unwrap();
            reader.beside(now);
            reader.changing(now);
            assert_eq!((answered(&mut reader), reader.chosen.busy()), (usize::from(!goes), goes));
        }
    }

    /// Shift+Tab goes by way of the others: what was only passed there, by a
    /// person or for one, was nobody's choice.
    #[test]
    fn planning_goes_back_to_the_mode_that_held_and_never_to_one_that_was_passed() {
        let mut reader = follow();
        let reads = |reader: &mut Follow, mode: &str| {
            reader.reader.mode = Some(mode.into());
            let mode = reader.options().into_iter().find(|option| option.str("id") == Some("mode")).unwrap();
            (mode.str("value").unwrap().to_owned(), mode.str("before").map(str::to_owned))
        };
        let plans = |back: &str| ("plan".to_owned(), Some(back.to_owned()));
        reads(&mut reader, "default");
        reads(&mut reader, "acceptEdits");
        assert_eq!(reads(&mut reader, "plan"), plans("default"), "passed by its person");
        reads(&mut reader, "acceptEdits");
        reader.chosen.within.as_mut().unwrap().1 = Instant::now().checked_sub(PASSES);
        assert_eq!(reads(&mut reader, "plan"), plans("acceptEdits"), "it was in that one for a while");
        // Chosen in the chat, the chip says it from the first moment on, and
        // what is read of the way there changes nothing.
        reads(&mut reader, "default");
        reader.change("k", "option", &J::obj().with("id", "mode").with("value", "plan")).unwrap();
        for passed in ["default", "acceptEdits"] {
            assert_eq!(reads(&mut reader, passed), plans("default"), "on its way past {passed}");
        }
        let change = reader.chosen.changes.pop_front().unwrap();
        reader.took(&change.what);
        assert_eq!(reads(&mut reader, "plan"), plans("default"));
        // One that was chosen there holds, for however short a while.
        for mode in ["acceptEdits", "plan"] {
            reader.took(&What::Mode(mode.into()));
        }
        assert_eq!(reads(&mut reader, "plan"), plans("acceptEdits"));
    }

    #[test]
    fn a_new_conversation_says_what_claude_code_was_started_with_until_more_is_known() {
        let with = |reader: &mut Follow, line: &str| reader.started_with(&line.split(' ').map(str::to_owned).collect::<Vec<_>>());
        let holds = |reader: &Follow| (reader.reader.mode.clone(), reader.reader.effort.clone());
        let is = |mode: Option<&str>, effort: Option<&str>| (mode.map(str::to_owned), effort.map(str::to_owned));
        for (line, mode, effort) in [
            ("claude --dangerously-skip-permissions --effort max -- Begin", Some("bypassPermissions"), Some("max")),
            ("claude --permission-mode=plan --effort low --effort=high", Some("plan"), Some("high")),
            ("claude --permission-mode auto", Some("auto"), None),
            ("claude --model opus -- --effort max --permission-mode plan", None, None),
            ("claude --effort", None, None),
        ] {
            let mut reader = follow();
            assert_eq!((with(&mut reader, line), holds(&reader)), (mode.or(effort).is_some(), is(mode, effort)), "{line}");
        }
        // What its transcript or its screen told holds.
        let mut reader = follow();
        reader.reader.enters("acceptEdits".into());
        reader.reader.effort = Some("low".into());
        assert!(!with(&mut reader, "claude --effort max --permission-mode plan"));
        assert_eq!(holds(&reader), is(Some("acceptEdits"), Some("low")));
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
