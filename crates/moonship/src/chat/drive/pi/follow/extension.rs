//! What the chat of a Pi in a Terminal has from Moonship's extension there:
//! which conversation Pi shows and where it stands in its file, its model,
//! what fills its context and what it cost. And where the extension is not
//! there, why, and what a person can do about it.

use super::super::line::Heard;
use super::*;
use crate::agents::{self, Agent, Skill};
use crate::chat::drive::open::Offer;
use crate::models::{self, Model};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// How long the extension has to come: as this program begins to listen, or
/// as Pi goes to another conversation or loads its extensions anew.
const COMES: Duration = Duration::from_secs(3);
/// How often its file is looked at while it is not there.
const LOOKS: Duration = Duration::from_secs(2);
/// How long the Core may not know what Pi shows, which it is told again.
const UNKNOWN: Duration = Duration::from_secs(3);
/// The most models a list has.
const MOST: usize = 400;
/// Why nothing is chosen while an answer runs or a question waits.
const NOT_NOW: &str = "Once it is quiet.";

#[derive(Debug)]
pub(super) struct Extension {
    pub line: Line,
    /// The conversation Pi shows, as the extension said.
    shows: Option<String>,
    /// It was there, and since when it is awaited while it is not.
    was: bool,
    since: Instant,
    /// Pi goes to another conversation.
    leaves: bool,
    /// What it told last of the conversation: where it ends in its file and
    /// how many rows that has, its model, its context and its cost.
    pub state: J,
    /// Pi's models, the number they were asked for with, and the answer of a
    /// Pi of its own where there is no extension to ask.
    models: Vec<Model>,
    asked: Option<u64>,
    list: Option<Receiver<Vec<Model>>>,
    listed: bool,
    /// Its file as it was looked at last: when, how it is, and when it was
    /// put there, in microseconds since 1970.
    file: Option<(Instant, Skill, u64)>,
    /// Since when the Core knows no conversation of this Pi's.
    pub unknown: Option<Instant>,
}

impl Extension {
    pub fn new(line: Line) -> Extension {
        Extension {
            line,
            shows: None,
            was: false,
            since: Instant::now(),
            leaves: false,
            state: J::Null,
            models: Vec::new(),
            asked: None,
            list: None,
            listed: false,
            file: None,
            unknown: None,
        }
    }

    /// Whether it may still come.
    pub fn awaited(&self, now: Instant) -> bool {
        !self.line.here() && now < self.since + COMES
    }

    /// Whether it is there, or was until a moment ago.
    fn stands(&self, now: Instant) -> bool {
        self.line.here() || self.was && self.awaited(now)
    }

    /// Whether it tells what fills the conversation. What it told goes with
    /// it: a model chosen since is read from Pi's file.
    pub fn counts(&mut self, now: Instant) -> bool {
        let stands = self.stands(now);
        if !stands {
            self.state = J::Null;
        }
        stands
    }

    /// The conversation Pi shows, as it says itself.
    pub fn shown(&self, now: Instant) -> Option<&str> {
        self.shows.as_deref().filter(|_| self.stands(now))
    }

    /// Where Pi says the conversation ends (none: before its first message),
    /// once its file was read as far as Pi wrote it, `rows` rows.
    pub fn end(&self, rows: usize) -> Option<Option<String>> {
        (self.state.num("rows") == Some(rows as f64)).then(|| self.state.str("end").map(str::to_owned))
    }

    /// The model Pi works with, as it describes it.
    fn model(&self) -> Option<&J> {
        self.state.get("model").filter(|model| model.str("id").is_some())
    }
}

/// It is there, and this Pi runs from before.
pub(super) fn begun_before() -> Refusal {
    Refusal::offering("This Pi began before Moonship could do this. Type /reload in it to go back here.", Offer::Terminal)
}

/// This Pi was begun without it, or its settings leave it out.
pub(super) fn kept_out() -> Refusal {
    Refusal::offering("Pi's settings keep Moonship's extension out. Go back in the Terminal with /tree.", Offer::Terminal)
}

/// The id of the conversation Pi keeps in `file`: `TIME_ID.jsonl`.
fn session_in(file: &Path) -> Option<String> {
    let id = file.file_stem()?.to_str()?.rsplit('_').next()?;
    crate::resume::uuid(id).then(|| id.to_owned())
}

/// A model as Pi's own settings name it.
fn named(model: &J) -> String {
    format!("{}/{}", model.str("provider").unwrap_or_default(), model.str("id").unwrap_or_default())
}

/// The name of a model, and its provider, which stands beside it.
fn told(model: &Model) -> (&str, &str) {
    let provider = model.id.split('/').next().unwrap_or_default();
    let label = model.label.as_str();
    (label.strip_suffix(')').and_then(|label| label.strip_suffix(provider)?.strip_suffix(" (")).unwrap_or(label), provider)
}

impl Follow {
    /// What the extension said.
    pub(super) fn hears(&mut self, heard: Heard, now: Instant) {
        match heard {
            Heard::Hello { session, file, .. } => self.greeted(session, file, now),
            Heard::State(state) => {
                self.extension.state = state;
                self.grow();
                self.wish(now);
                self.tell_state();
                // Pi's Status goes with it, and it told the Core of that.
                if self.watch.wake() > now + SEEN {
                    self.watch.again(now + SEEN);
                }
            }
            Heard::Answer(n, result) if self.extension.asked == Some(n) => {
                self.extension.asked = None;
                if let Ok(told) = result {
                    self.extension.models = models::of_pi(&told);
                    self.tell_state();
                }
            }
            Heard::Answer(n, result) if self.out.front().is_some_and(|out| out.step == Step::Given(n)) => self.given(result, now),
            Heard::Answer(n, result) => self.wished(n, result),
            // Pi takes back what it told the Core of this one, and tells of
            // the next once something was said in it: the Core hears of it
            // before, so that the Terminal is not without one in between.
            Heard::Leaves(file) => {
                if let Some(session) = session_in(&file) {
                    self.watch.shows(self.told.pid, &session, &self.told.folder);
                    self.extension.leaves = true;
                }
                self.extension.line.go();
            }
            Heard::Gone => self.parted(now),
        }
    }

    fn greeted(&mut self, session: String, file: Option<PathBuf>, now: Instant) {
        let extension = &mut self.extension;
        (extension.was, extension.leaves, extension.unknown) = (true, false, None);
        extension.asked = extension.line.ask(J::obj().with("do", "models"), COMES);
        if session.is_empty() {
            return;
        }
        extension.shows = Some(session.clone());
        if session != self.told.session {
            let folder = self.told.folder.clone();
            self.another(session, &folder, file);
        } else if self.grow.path.is_none() {
            self.grow.path = file;
        }
        self.wish(now);
        self.tell_state();
    }

    /// The line is gone: Pi goes to its next conversation, loads its
    /// extensions anew, or ends.
    fn parted(&mut self, now: Instant) {
        self.extension.since = now;
        // Else the Core's word counts, as without the extension.
        if !self.extension.leaves {
            self.extension.shows = None;
        }
        // It may have been taken in: Pi's file tells.
        if self.out.front().is_some_and(|out| matches!(out.step, Step::Given(_))) {
            let id = self.out[0].id.clone();
            self.told_of(id, Event::Unsure);
            self.next_out(now);
        }
        self.unanswered(now);
        self.tell_state();
    }

    /// The Core knows no conversation of this Pi's: whether that is as one
    /// began there in which nothing was said yet. It is told of it again, as
    /// a Core that took over meanwhile does not know, and for a moment only.
    pub(super) fn shows_more(&mut self, now: Instant) -> bool {
        let Some(session) = self.extension.shown(now).map(str::to_owned) else { return false };
        let since = *self.extension.unknown.get_or_insert(now);
        self.watch.shows(self.told.pid, &session, &self.told.folder);
        now < since + UNKNOWN
    }

    /// Whether Pi takes pictures from here.
    pub(super) fn takes_pictures(&self) -> bool {
        self.extension.line.here() && self.extension.model().is_some_and(super::super::takes_pictures)
    }

    /// The model Pi works with, and how hard it thinks, as far as known.
    pub(super) fn model(&self) -> Option<String> {
        self.extension.model().map(named).or_else(|| self.said.model.clone())
    }

    pub(super) fn effort(&self) -> Option<&str> {
        self.extension.state.str("thinkingLevel").or(self.said.effort.as_deref())
    }

    /// The model and how hard it thinks, to choose from where Pi's models are
    /// known. One that was chosen here shows so at once, and takes no other
    /// until Pi has it; nor does either while Pi works or asks.
    pub(super) fn options(&self) -> Vec<J> {
        let Some(value) = self.comes("model").map(str::to_owned).or_else(|| self.model()) else { return Vec::new() };
        let models = &self.extension.models;
        let choices: Vec<J> = models
            .iter()
            .take(MOST)
            .map(|model| {
                let (name, provider) = told(model);
                let choice = J::obj().with("id", model.id.as_str()).with("name", name).with("about", provider);
                // How hard it can think, where it is to choose (0.52).
                if model.efforts.len() > 1 { choice.with("efforts", J::Arr(model.efforts.iter().map(|level| J::from(level.as_str())).collect())) } else { choice }
            })
            .collect();
        let locked = |option: J, locked: bool| if locked { option.with("locked", true) } else { option };
        // One that is on no list, as that of a provider signed out since.
        let own = self.extension.model().map(|model| models::of_pi(&J::obj().with("models", J::Arr(vec![model.clone()])))).unwrap_or_default();
        let model = models.iter().chain(&own).find(|model| model.id == value);
        let shown = model.map_or_else(|| value.rsplit('/').next().unwrap_or(&value), |model| told(model).0);
        let mut options = vec![locked(super::super::model_option(&value, shown, choices), models.is_empty())];
        let effort = self.comes("effort").or_else(|| self.effort());
        options.extend(match model.filter(|_| !models.is_empty()) {
            Some(model) => super::super::effort_option(effort.unwrap_or_default(), &model.efforts),
            None => effort.map(|level| J::obj().with("id", "effort").with("name", "Effort").with("value", level).with("shown", super::super::level_name(level)).with("locked", true).with("choices", J::Arr(Vec::new()))),
        });
        for option in options.iter_mut().filter(|option| !option.flag("locked")) {
            if self.works() || option.str("id").is_some_and(|id| self.comes(id).is_some()) {
                option.set("why", NOT_NOW);
            }
        }
        options
    }

    /// Asks a Pi of its own for the list of models, once and away from the
    /// loop, where there is no extension to ask and a client is there to see
    /// it; and takes in what it said. Not where this Pi keeps its own in a
    /// folder of another account's, whose models may be others.
    pub(super) fn listed(&mut self, now: Instant) {
        if let Some(list) = &self.extension.list {
            match list.try_recv() {
                Ok(models) => {
                    self.extension.list = None;
                    if self.extension.models.is_empty() {
                        self.extension.models = models;
                        self.tell_state();
                    }
                }
                Err(TryRecvError::Disconnected) => self.extension.list = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.extension.listed || !self.seen || self.extension.line.here() || self.extension.awaited(now) {
            return;
        }
        self.extension.listed = true;
        if self.extension_path() != Agent::Pi.home().and_then(|home| Agent::Pi.extension_in(&home)) {
            return;
        }
        let (tell, list) = mpsc::channel();
        let asks = move || drop(tell.send(models::discover("pi").models));
        if std::thread::Builder::new().name("chat-models".into()).spawn(asks).is_ok() {
            self.extension.list = Some(list);
        }
    }

    /// Where this Pi loads Moonship's extension from.
    pub(super) fn extension_path(&self) -> Option<PathBuf> {
        Agent::Pi.extension_in(&home_of(self.told.pid)?)
    }

    /// How the extension's file is now, and when it was put there.
    fn extension_file(&mut self, path: &Path, now: Instant) -> (Skill, u64) {
        if let Some((_, how, put)) = self.extension.file.filter(|(at, ..)| now < *at + LOOKS) {
            return (how, put);
        }
        let put = std::fs::metadata(path).and_then(|file| file.modified()).ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |at| at.as_micros() as u64);
        let how = agents::extension_state(path);
        self.extension.file = Some((now, how, put));
        (how, put)
    }

    /// The extension's file was put there just now.
    pub(super) fn look_again(&mut self) {
        self.extension.file = None;
    }

    /// Why this Pi goes back in no message of the conversation, where that is
    /// known: it has no extension of Moonship's, or does not run it.
    pub(super) fn without(&mut self, now: Instant) -> Option<Refusal> {
        if self.extension.line.here() {
            return None;
        }
        let Some(path) = self.extension_path() else { return Some(open::needs_extension(NAME)) };
        let (how, put) = self.extension_file(&path, now);
        if !matches!(how, Skill::Current | Skill::Outdated) {
            return Some(open::needs_extension(NAME));
        }
        if self.extension.awaited(now) {
            return None;
        }
        // Stopped in its shell it says nothing, and that is told of a press.
        let pi = crate::sys::process(self.told.pid).filter(|pi| pi.tty.is_none() || pi.foreground == pi.group)?;
        Some(if pi.started < put { begun_before() } else { kept_out() })
    }

    /// The same as the state has it, with the file where one is to be put
    /// there.
    pub(super) fn no_way_back(&mut self, now: Instant) -> Option<J> {
        let refusal = self.without(now)?;
        let told = refusal.json();
        Some(match self.extension_path().filter(|_| refusal.offer == Some(Offer::SetUp)) {
            Some(path) => told.with("file", crate::chat::holds::homely(&path)),
            None => told,
        })
    }

    /// Waits a moment for the extension, as this program only just began to
    /// listen: it comes at once where it is there.
    pub(super) fn await_extension(&mut self) {
        let until = Instant::now() + Duration::from_secs(1);
        while self.without(Instant::now()).is_none() && !self.extension.line.here() && Instant::now() < until {
            self.extension.line.tick(Instant::now());
            for fd in self.extension.line.fds() {
                self.ready(fd);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
