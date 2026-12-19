//! A profile's environment on the Agents page: a row for each variable, its
//! name and its value in two fields, and always an empty row at the end to
//! type the next one in. The values come from the profile's computer, asked
//! for the profile whose detail is shown alone: where a name looks like a
//! key's its value is dotted until its eye is pressed, which asks for that
//! one alone. A computer of before 0.28 tells no value: there every row is
//! dotted, has no eye, and its name is no field.
use super::{Agents, Control, flag, page::Spot};
use crate::app::{connection::Connection, projects::{array, text}, text_field::TextField};
use crate::profiles::{hidden, looks_secret};
use desktop::window::Waker;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// What stands in a field whose value is not shown.
pub const DOTS: &str = "••••••••••••";
/// What is said under the rows: of a computer that locks a variable, and
/// of one before 0.30, which keeps every value in the profiles file.
pub const NOTE: &str = "API keys, base URLs and other settings for every start of this profile. A locked value is kept out of the profiles file and never shown: type a new one to replace it.";
pub const NOTE_BEFORE: &str = "API keys, base URLs and other settings for every start of this profile. They are kept in its profiles file.";
const NO_NAME: &str = "A variable needs a name, as HTTPS_PROXY.";
/// The most lines of a paste made rows at once.
pub const MOST_PASTED: usize = 200;
/// How long a profile's values are not asked again after its computer did
/// not tell them.
const ASK_AGAIN: Duration = Duration::from_secs(5);

/// The number of a row's field, for a row past the 65,536th none.
pub fn field_at(at: usize) -> u16 {
    u16::try_from(at).unwrap_or(u16::MAX)
}

/// What a field takes of `text`: as one typed or pasted into it is cut and
/// cleaned.
fn as_typed(text: &str) -> String {
    let mut field = TextField::default();
    field.insert(text, true);
    field.value
}
/// How long Saved stands beside a field its computer took: as on every
/// card.
pub use crate::app::card::SAVED_FOR;

/// A variable, as a row.
#[derive(Clone, Debug, Default)]
pub struct Row {
    /// Its name as its computer holds it, or the form: none for a row being
    /// typed, the empty one at the end or one pasted that was refused.
    pub held: Option<String>,
    pub name: TextField,
    pub value: TextField,
    /// Why its computer refused what it says, which stands under it.
    pub refused: Option<String>,
    /// What its value's field was last filled with: the field is changed
    /// only where it says something else since.
    pub filled: String,
    /// A row being typed is locked where its lock is pressed: its value is
    /// kept apart once it is set, where its computer locks one. The person
    /// ticks which are secret: none is by its name.
    pub locked: bool,
}

impl Row {
    fn typed() -> Row {
        Row::default()
    }

    fn of(name: &str) -> Row {
        Row { held: Some(name.to_owned()), name: TextField::new(name.to_owned(), false), ..Row::default() }
    }

    /// Whether nothing is typed in it.
    fn empty(&self) -> bool {
        self.held.is_none() && self.name.value.trim().is_empty() && self.value.value.is_empty() && self.refused.is_none()
    }
}

/// An answer of the profile's computer on its way.
type Answer = mpsc::Receiver<Result<String, String>>;

/// What the computer of the profile shown told of its variables' values.
pub struct Values {
    pub section: usize,
    pub id: String,
    /// By name: its value, none where it is hidden.
    pub told: Vec<(String, Option<String>)>,
    /// The names it was asked with last; and the answer on its way.
    asked: Vec<String>,
    asking: Option<Answer>,
    /// It told them once: while they are asked anew after a change, the
    /// rows go on telling what is known.
    answered: bool,
    /// Values asked alone, by name; whether its eye shows it once told,
    /// as one asked by its eye is.
    one: Vec<(String, Answer, bool)>,
    /// Its computer tells none: one of before 0.28.
    pub earlier: bool,
    /// The names whose eye is pressed.
    pub shown: Vec<String>,
    /// Since 0.30: where its computer keeps locked values, in its words;
    /// and the names held in plain text that look like keys, offered to be
    /// locked.
    pub kept_in: Option<String>,
    pub looks: Vec<String>,
    /// Those a test build locked, with no value here: to be given again.
    pub unkept: Vec<String>,
    /// Its computer did not answer: when to ask again, and whether the
    /// window is woken for it.
    again: Option<(Instant, bool)>,
}

impl Values {
    /// A change of its own was answered for `names`: an answer asked before
    /// would tell what was, and is asked anew; what is asked alone of them
    /// goes. Whether an eye pressed meanwhile wants one of them shown.
    fn changed(&mut self, names: &[&str]) -> bool {
        self.asking = None;
        self.asked.clear();
        let mut show = false;
        self.one.retain(|(asked, _, shown)| {
            let of = names.contains(&asked.as_str());
            show |= of && *shown;
            !of
        });
        show
    }
}

#[cfg(test)]
impl Values {
    /// Values told of the profile `id` of the section `section`, as its
    /// computer's answer gives them.
    pub(super) fn told(section: usize, id: &str, told: Vec<(String, Option<String>)>) -> Self {
        Values { section, id: id.to_owned(), told, asked: Vec::new(), asking: None, answered: true, one: Vec::new(), earlier: false, shown: Vec::new(), kept_in: None, looks: Vec::new(), unkept: Vec::new(), again: None }
    }
}

/// Which of a row's two fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    Name,
    Value,
}

/// What Saved stands beside: a field of the page, or a variable's half.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    Field(Control),
    Variable(String, Half),
}

/// Asks `connection` for what `words` of profiles answer, on a thread of
/// its own; the waker wakes the window once it is told.
fn ask(connection: Connection, words: Vec<String>, waker: &Waker) -> Answer {
    let (tx, rx) = mpsc::channel();
    let waker = waker.clone();
    let asked = std::thread::Builder::new().name("profile-values".into()).spawn(move || {
        let _ = tx.send(connection.profiles(&words));
        waker.wake();
    });
    if asked.is_err() {
        let (tx, failed) = mpsc::channel();
        let _ = tx.send(Err("Could not ask the computer.".to_owned()));
        return failed;
    }
    rx
}

/// The variables a paste into a name gives, each a name and its value: one
/// `NAME=value` or a whole `.env` file, a line each. `export ` in front is
/// dropped, lines that are empty or begin with `#` are skipped, and one
/// pair of quotes around a value is taken off. None where it is a name, a
/// line without `=`, to be pasted as it is.
pub fn pasted(words: &str) -> Option<Vec<(String, String)>> {
    let lines: Vec<&str> = words.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).collect();
    if lines.len() < 2 && !lines.first().is_some_and(|line| line.contains('=')) {
        return None;
    }
    let unquoted = |value: &str| -> String {
        for quote in ['"', '\''] {
            if let Some(inner) = value.strip_prefix(quote).and_then(|rest| rest.strip_suffix(quote)) {
                return inner.to_owned();
            }
        }
        value.to_owned()
    };
    Some(
        lines
            .into_iter()
            .map(|line| line.strip_prefix("export ").map_or(line, str::trim_start))
            .map(|line| match line.split_once('=') {
                Some((name, value)) => (name.trim().to_owned(), unquoted(value.trim())),
                None => (line.to_owned(), String::new()),
            })
            .collect(),
    )
}

/// The values an answer to `values` tells, by name: none where hidden and
/// not told. Since 0.30 one that looks like a key is told with its value
/// and marked hidden, and one locked is told by its name alone.
fn told_values(body: &str) -> Option<Vec<(String, Option<String>)>> {
    Some(told_all(body)?.into_iter().map(|(name, value, _)| (name, value)).collect())
}

/// The same, with whether each is marked hidden.
fn told_all(body: &str) -> Option<Vec<(String, Option<String>, bool)>> {
    let root = crate::json::parse(body)?;
    let listed = array(&root, "values")?;
    Some(
        listed
            .iter()
            .filter_map(|v| {
                let name = text(v, "name").filter(|name| !name.is_empty())?;
                let hidden = flag(body, v, "hidden");
                let value = if flag(body, v, "secret") { None } else { text(v, "value") };
                Some((name, value, hidden))
            })
            .collect(),
    )
}

impl Agents {
    /// The names the rows are of, once each: the form's, or the chosen
    /// profile's.
    pub(super) fn env_names(&self) -> Vec<String> {
        let listed = match &self.adding {
            Some(adding) => adding.variables(),
            None => self.chosen_profile().map(|profile| profile.environment.clone()).unwrap_or_default(),
        };
        let mut names: Vec<String> = Vec::new();
        for name in listed {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// The values told of the profile shown, where they are of it.
    fn values_of_chosen(&self) -> Option<&Values> {
        let id = self.chosen_id()?;
        self.values.as_ref().filter(|values| values.section == self.tab && values.id == id)
    }

    /// Whether the rows can say values: the form's always, a profile's
    /// where its computer told them. While they are asked anew after a
    /// change they still can: an eye stays where it was and a name stays a
    /// field, however long its computer takes to answer.
    pub(super) fn tells_values(&self) -> bool {
        self.adding.is_some() || self.values_of_chosen().is_some_and(|values| !values.earlier && (values.asking.is_none() || values.answered))
    }

    /// The value of the variable `name` as it is known: typed in the form,
    /// or told by its computer.
    pub(super) fn known_value(&self, name: &str) -> Option<String> {
        match &self.adding {
            Some(adding) => adding.added.iter().rev().find(|(known, _)| known == name).map(|(_, value)| value.clone()),
            None => self.values_of_chosen()?.told.iter().find(|(known, _)| known == name)?.1.clone(),
        }
    }

    /// Whether the eye of `name` is pressed: its value shown, or to be
    /// shown once its computer told it.
    fn eye_open(&self, name: &str) -> bool {
        match &self.adding {
            Some(_) => self.form_shown.iter().any(|shown| shown == name),
            None => self.values_of_chosen().is_some_and(|values| values.shown.iter().any(|shown| shown == name) || values.one.iter().any(|(asked, _, show)| asked == name && *show)),
        }
    }

    /// Whether the value of `name` is hidden behind an eye: its name looks
    /// like a key's, its value as it is known begins as an issued key's, or
    /// its computer told it as hidden.
    pub(super) fn secret(&self, name: &str) -> bool {
        // A locked one is a key for certain; one in plain text that looks
        // like one is dotted behind its eye as before, and offered a lock.
        if self.can_lock() && self.held_locked(name) {
            return true;
        }
        let told_hidden = self.adding.is_none() && self.values_of_chosen().is_some_and(|values| !values.earlier && values.told.iter().any(|(known, value)| known == name && value.is_none()));
        looks_secret(name) || told_hidden || self.known_value(name).is_some_and(|value| hidden(name, &value))
    }

    /// Whether the value of the row `at` is drawn as dots: it is a key's
    /// and its eye is not pressed, or its value is not known. What is typed
    /// is shown while it is typed; once kept it follows the rule.
    pub(super) fn dotted(&self, at: usize) -> bool {
        let Some(row) = self.env.get(at) else { return false };
        if self.focus == Some(Spot::Field(Control::EnvValue(field_at(at)))) {
            return false;
        }
        // Where its computer locks: a locked value typed is dotted once
        // left, one kept is never told; a plain one is shown as it is.
        // A locked value typed is dotted once left; one kept is never told,
        // and where it is kept stands in its empty field.
        if self.is_locked(at) {
            return !row.value.value.is_empty();
        }
        // Typed, or refused: what may be a key, by its name or how its
        // value begins, as soon as its field has not the keys.
        let typed = &row.value.value;
        let may_be_key = |name: &str| !typed.is_empty() && hidden(name, typed);
        match &row.held {
            None => may_be_key(row.name.value.trim()),
            Some(name) if row.refused.is_some() => !typed.is_empty() && (self.secret(name) || may_be_key(name)),
            Some(name) => self.known_value(name).is_none() || (self.secret(name) && !self.eye_open(name)),
        }
    }

    /// Whether the row `at` has an eye: its name looks like a key's, and its
    /// value can be told. With it, whether it is pressed.
    pub(super) fn eye(&self, at: usize) -> Option<bool> {
        // A locked value is never told: nothing to show.
        if self.is_locked(at) {
            return None;
        }
        let name = self.env.get(at)?.held.as_ref()?;
        let can = self.secret(name) && self.tells_values() && (self.adding.is_none() || self.known_value(name).is_some());
        can.then(|| self.eye_open(name))
    }

    /// Whether the name of the row `at` is a field: not where its computer
    /// tells no value, nor in the form where it is of the profile it is
    /// like, whose value it does not know.
    pub(super) fn name_editable(&self, at: usize) -> bool {
        let Some(row) = self.env.get(at) else { return false };
        match (&row.held, &self.adding) {
            (None, _) => true,
            (Some(name), Some(_)) => self.known_value(name).is_some(),
            (Some(_), None) => self.tells_values(),
        }
    }

    /// Whether the computer of what is shown locks a variable, its value
    /// kept apart: one of 0.30 and after.
    pub(super) fn can_lock(&self) -> bool {
        self.section().is_some_and(|section| section.locks && (self.adding.is_some() || section.setup))
    }

    /// Whether the variable `name` held is locked: in the form as it was
    /// typed, else as its computer tells it.
    pub(super) fn held_locked(&self, name: &str) -> bool {
        match &self.adding {
            Some(adding) => adding.locked.iter().any(|known| known == name),
            None => self.chosen_profile().is_some_and(|profile| profile.secret.iter().any(|known| known == name)),
        }
    }

    /// Whether the row `at` is locked, where its computer locks one.
    pub(super) fn is_locked(&self, at: usize) -> bool {
        let Some(row) = self.env.get(at) else { return false };
        self.can_lock()
            && match &row.held {
                Some(name) => self.held_locked(name),
                None => row.locked,
            }
    }

    /// What stands in the empty value of a locked variable held.
    pub(super) fn kept_words(&self) -> String {
        self.values_of_chosen().and_then(|values| values.kept_in.clone()).unwrap_or_else(|| "Locked".to_owned())
    }

    /// The variables held in plain text that look like keys, as its
    /// computer told: offered to be locked at once.
    pub(super) fn plain_keys(&self) -> Vec<String> {
        if self.adding.is_some() {
            return Vec::new();
        }
        let Some(values) = self.values_of_chosen() else { return Vec::new() };
        values.looks.iter().filter(|name| !self.held_locked(name) && self.env.iter().any(|row| row.held.as_deref() == Some(name.as_str()))).cloned().collect()
    }

    /// The lock of the row `at`: a row typed, or the form's, is locked or
    /// not as it is pressed; a variable held has its value moved by its
    /// computer, into the place kept apart or back into the file.
    pub(super) fn press_lock(&mut self, at: usize, waker: &Waker) {
        let locked = self.is_locked(at);
        let Some(row) = self.env.get_mut(at) else { return };
        let Some(name) = row.held.clone() else {
            row.locked = !row.locked;
            return;
        };
        if let Some(adding) = &mut self.adding {
            adding.locked.retain(|known| *known != name);
            if !locked {
                adding.locked.push(name);
            }
            adding.asked = false;
            self.refill_env();
            return;
        }
        let Some(id) = self.chosen_id().map(str::to_owned) else { return };
        let words = vec![vec!["set".to_owned(), id.clone(), if locked { "unlock" } else { "lock" }.to_owned(), name.clone()]];
        self.queue(&id, Control::Variable, words, false, name, waker);
    }

    /// Locks every variable of `plain_keys` at once.
    pub(super) fn lock_plain_keys(&mut self, waker: &Waker) {
        let Some(id) = self.chosen_id().map(str::to_owned) else { return };
        for name in self.plain_keys() {
            let words = vec![vec!["set".to_owned(), id.clone(), "lock".to_owned(), name.clone()]];
            self.queue(&id, Control::Variable, words, false, name, waker);
        }
    }

    /// The variables of the profile shown that a test build locked, with
    /// no value here, while they are still so.
    pub(super) fn unkept(&self) -> Vec<String> {
        self.values_of_chosen().map(|values| values.unkept.iter().filter(|name| self.env.iter().any(|row| row.held.as_deref() == Some(name.as_str()))).cloned().collect()).unwrap_or_default()
    }

    /// Shows the row to type a variable in, and gives its name the keys.
    pub(super) fn add_variable(&mut self) {
        self.refill_env();
        self.focus = Some(Spot::Field(Control::EnvName(field_at(self.empty_row()))));
    }

    /// Whether the empty row at the end is drawn: always, so that the next
    /// is typed where it stands; + Add Variable gives it the keys.
    pub(super) fn empty_row_shown(&self) -> bool {
        true
    }

    /// The row whose field `control` is, and which half.
    pub(super) fn env_field(control: Control) -> Option<(usize, Half)> {
        match control {
            Control::EnvName(at) => Some((usize::from(at), Half::Name)),
            Control::EnvValue(at) => Some((usize::from(at), Half::Value)),
            _ => None,
        }
    }

    /// Whether the value of the row `at` is typed in the detail, where it is
    /// not what its computer holds: Return saves it.
    pub(super) fn typing_value(&self, at: usize) -> bool {
        let Some(row) = self.env.get(at).filter(|_| self.adding.is_none()) else { return false };
        match &row.held {
            Some(_) => row.value.value != row.filled,
            None => !row.value.value.is_empty(),
        }
    }

    /// How the seam names the row `at`: by its name held; `+` for the empty
    /// one at the end, `+NAME` for another typed.
    pub(super) fn row_word(&self, at: usize) -> String {
        match self.env.get(at) {
            Some(Row { held: Some(name), .. }) => name.clone(),
            Some(row) if at + 1 < self.env.len() => format!("+{}", row.name.value.trim()),
            _ => "+".to_owned(),
        }
    }

    /// Whether the field `control` of a row is the one its refusal is of:
    /// its name, unless what was refused is its value alone.
    pub(super) fn env_refused(&self, control: Control) -> bool {
        let Some((at, half)) = Self::env_field(control) else { return false };
        let Some(why) = self.env.get(at).and_then(|row| row.refused.as_deref()) else { return false };
        let of_value = why.contains("value") && !why.contains("name");
        (half == Half::Value) == of_value
    }

    /// Keeps an empty row at the end once the last is typed in, so that one
    /// always stands under what is typed.
    pub(super) fn grow_env(&mut self, control: Control) {
        if Self::env_field(control).is_some() && self.env.last().is_none_or(|row| !row.empty()) {
            self.env.push(Row::typed());
        }
    }

    /// The index of the empty row at the end.
    pub(super) fn empty_row(&self) -> usize {
        self.env.len().saturating_sub(1)
    }

    /// Asks the profile's computer what its variables hold, where it shows
    /// one whose computer sets profiles up and that was not asked with the
    /// names it has now.
    pub(super) fn want_values(&mut self, waker: &Waker) {
        if self.adding.is_some() {
            return;
        }
        let Some(profile) = self.chosen_profile().cloned() else { return };
        let Some(section) = self.section().filter(|section| section.setup) else { return };
        let connection = section.connection.clone();
        let names = self.env_names();
        if let Some(values) = &mut self.values
            && values.section == self.tab
            && values.id == profile.id
        {
            // One that did not answer is asked again after a while.
            if let Some((at, woken)) = &mut values.again {
                let now = Instant::now();
                if now < *at {
                    if !*woken {
                        *woken = true;
                        waker.wake_after(at.saturating_duration_since(now) + Duration::from_millis(5));
                    }
                    return;
                }
                values.again = None;
                values.asked.clear();
            }
            // Asked with these names, or one that cannot tell.
            if values.earlier || values.asking.is_some() || values.asked == names {
                return;
            }
            values.asked = names;
            values.asking = Some(ask(connection, vec!["values".to_owned(), profile.id.clone()], waker));
            return;
        }
        let asking = Some(ask(connection, vec!["values".to_owned(), profile.id.clone()], waker));
        self.values = Some(Values { section: self.tab, id: profile.id, told: Vec::new(), asked: names, asking, answered: false, one: Vec::new(), earlier: false, shown: Vec::new(), kept_in: None, looks: Vec::new(), unkept: Vec::new(), again: None });
    }

    /// Takes what came of the values asked; whether anything did.
    pub(super) fn poll_values(&mut self) -> bool {
        let Some(values) = &mut self.values else { return false };
        let mut came = false;
        if let Some(answer) = values.asking.as_ref().and_then(|rx| rx.try_recv().ok()) {
            values.asking = None;
            came = true;
            let unknown = answer.as_ref().is_err_and(|why| why == crate::profiles::UNKNOWN);
            let failed = answer.is_err() && !unknown;
            let body = answer.ok();
            if let Some(body) = &body {
                values.kept_in = crate::json::parse(body).and_then(|root| text(&root, "keptIn")).filter(|said| !said.is_empty());
                let root = crate::json::parse(body);
                let listed = root.as_ref().and_then(|root| array(root, "values")).unwrap_or_default();
                let secret = |name: &str| listed.iter().any(|v| text(v, "name").as_deref() == Some(name) && flag(body, v, "secret"));
                values.looks = told_all(body).unwrap_or_default().into_iter().filter(|(name, _, hidden)| *hidden && !secret(name)).map(|(name, ..)| name).collect();
                values.unkept = listed.iter().filter(|v| flag(body, v, "unkept")).filter_map(|v| text(v, "name")).collect();
            }
            match body.as_deref().and_then(told_values) {
                // It did not answer: asked again after a while, as one that
                // tells.
                None if failed => values.again = Some((Instant::now() + ASK_AGAIN, false)),
                Some(told) => {
                    // What was asked alone and told since stays.
                    let mut told = told;
                    for (name, value) in &mut told {
                        if value.is_none()
                            && let Some((_, known)) = values.told.iter().find(|(known, _)| known == name)
                        {
                            value.clone_from(known);
                        }
                    }
                    values.told = told;
                    values.answered = true;
                }
                // One of before does not know the question: dotted, no eye.
                None => values.earlier = true,
            }
        }
        let mut at = 0;
        while at < values.one.len() {
            match values.one[at].1.try_recv() {
                Ok(answer) => {
                    let (name, _, show) = values.one.remove(at);
                    came = true;
                    let value = answer.ok().and_then(|body| crate::json::parse(&body).and_then(|root| text(&root, "value")));
                    if let Some(value) = value {
                        match values.told.iter_mut().find(|(known, _)| *known == name) {
                            Some(known) => known.1 = Some(value),
                            None => values.told.push((name.clone(), Some(value))),
                        }
                        if show && !values.shown.contains(&name) {
                            values.shown.push(name);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => at += 1,
                Err(mpsc::TryRecvError::Disconnected) => drop(values.one.remove(at)),
            }
        }
        if came {
            self.refill_env();
        }
        came
    }

    /// The eye of the row `at`: a press shows its value, at once where it
    /// is known, else once its computer told it; another hides it. A press
    /// is never lost to a question on its way, nor undone by its answer.
    pub(super) fn press_eye(&mut self, at: usize, waker: &Waker) {
        let Some(name) = self.env.get(at).and_then(|row| row.held.clone()) else { return };
        if self.adding.is_some() {
            match self.form_shown.iter().position(|shown| *shown == name) {
                Some(open) => drop(self.form_shown.remove(open)),
                None => self.form_shown.push(name),
            }
            self.refill_env();
            return;
        }
        let known = self.known_value(&name).is_some();
        let open = self.eye_open(&name);
        let connection = self.section().map(|section| section.connection.clone());
        let Some(id) = self.chosen_id().map(str::to_owned) else { return };
        let tab = self.tab;
        let Some(values) = self.values.as_mut().filter(|values| values.section == tab && values.id == id) else { return };
        values.shown.retain(|shown| *shown != name);
        // What is asked of it alone already, as after its name was called
        // anew, shows it once told as the press says.
        let mut asking = false;
        for (_, _, show) in values.one.iter_mut().filter(|(asked, ..)| *asked == name) {
            *show = !open;
            asking = true;
        }
        if !open && known {
            values.shown.push(name);
        } else if !open
            && !asking
            && let Some(connection) = connection
        {
            let rx = ask(connection, vec!["value".to_owned(), id, name.clone()], waker);
            values.one.push((name, rx, true));
        }
        self.refill_env();
    }

    /// The rows anew from the names, as they are held, keeping what is
    /// typed: a field with the keys, a row refused, a row being typed; and
    /// an empty row at the end.
    pub(super) fn refill_env(&mut self) {
        let names = self.env_names();
        // What has the keys in a row, by the row it is, to find it again:
        // a field, an eye, a × or the answers to its question.
        type Spotted = fn(usize) -> Spot;
        let focused: Option<(Result<String, usize>, Spotted)> = match self.focus {
            Some(Spot::Field(Control::EnvName(at))) => Some((self.row_key(usize::from(at)), |at| Spot::Field(Control::EnvName(field_at(at))))),
            Some(Spot::Field(Control::EnvValue(at))) => Some((self.row_key(usize::from(at)), |at| Spot::Field(Control::EnvValue(field_at(at))))),
            Some(Spot::Eye(at)) => Some((self.row_key(at), Spot::Eye)),
            Some(Spot::Unset(at)) => Some((self.row_key(at), Spot::Unset)),
            Some(Spot::KeyRemove(at)) => Some((self.row_key(at), Spot::KeyRemove)),
            Some(Spot::KeyKeep(at)) => Some((self.row_key(at), Spot::KeyKeep)),
            _ => None,
        };
        let removing = self.env_removing.map(|at| self.row_key(at));
        let old = std::mem::take(&mut self.env);
        let (mut held, mut typed): (Vec<Row>, Vec<Row>) = old.into_iter().partition(|row| row.held.is_some());
        let mut rows: Vec<Row> = Vec::new();
        for name in &names {
            let row = match held.iter().position(|row| row.held.as_deref() == Some(name)) {
                Some(at) => held.remove(at),
                None => Row::of(name),
            };
            rows.push(row);
        }
        typed.retain(|row| !row.empty());
        rows.extend(typed);
        rows.push(Row::typed());
        self.env = rows;
        // Where the keys were, and the question; a field of a row gone goes
        // to the empty row, the keys on a row's × or question nowhere.
        if let Some((key, spot)) = focused {
            let is_field = matches!(spot(0), Spot::Field(_));
            self.focus = match self.find_row(&key) {
                Some(at) => Some(spot(at)),
                None if is_field => Some(spot(self.empty_row())),
                None => None,
            };
        }
        self.env_removing = removing.and_then(|key| self.find_row(&key));
        if matches!(self.focus, Some(Spot::KeyKeep(at) | Spot::KeyRemove(at)) if self.env_removing != Some(at)) {
            self.focus = None;
        }
        // Each field that has not the keys shows what is held.
        let on_its_way: Vec<String> = self.env_on_its_way();
        for at in 0..self.env.len() {
            let Some(name) = self.env[at].held.clone() else { continue };
            if self.env[at].refused.is_some() || on_its_way.contains(&name) {
                continue;
            }
            if self.focus != Some(Spot::Field(Control::EnvName(field_at(at)))) && self.env[at].name.value != name {
                self.env[at].name = TextField::new(name.clone(), false);
            }
            if self.focus != Some(Spot::Field(Control::EnvValue(field_at(at)))) {
                let shown = self.known_value(&name).filter(|_| !self.secret(&name) || self.eye_open(&name)).unwrap_or_default();
                if self.env[at].value.value != shown {
                    self.env[at].value = TextField::new(shown.clone(), false);
                }
                self.env[at].filled = shown;
            }
        }
    }

    /// What tells a row from the others: its name held, or its place among
    /// the rows typed.
    fn row_key(&self, at: usize) -> Result<String, usize> {
        match self.env.get(at).and_then(|row| row.held.clone()) {
            Some(name) => Ok(name),
            None => Err(self.env.iter().take(at).filter(|row| row.held.is_none()).count()),
        }
    }

    fn find_row(&self, key: &Result<String, usize>) -> Option<usize> {
        match key {
            Ok(name) => self.env.iter().position(|row| row.held.as_ref() == Some(name)),
            Err(nth) => self.env.iter().enumerate().filter(|(_, row)| row.held.is_none()).nth(*nth).map(|(at, _)| at),
        }
    }

    /// The names of the variables whose change is on its way.
    pub(super) fn env_on_its_way(&self) -> Vec<String> {
        let Some(id) = self.chosen_id() else { return Vec::new() };
        self.sending
            .iter()
            .map(|(job, _)| job)
            .chain(self.queue.iter())
            .filter(|job| job.section == self.tab && job.id == id && matches!(job.control, Control::EnvName(_) | Control::EnvValue(_) | Control::Variable))
            .flat_map(|job| {
                // A name called anew: the old one too.
                let old = match job.words.first().map(Vec::as_slice) {
                    Some([rename, _, old, _]) if rename == "rename" => Some(old.clone()),
                    _ => None,
                };
                std::iter::once(job.shown.clone()).chain(old)
            })
            .collect()
    }

    /// The name the variable `held` has once the renames of it on their way
    /// are answered.
    fn renamed_to(&self, held: &str) -> String {
        let Some(id) = self.chosen_id() else { return held.to_owned() };
        let mut name = held.to_owned();
        for job in self.sending.iter().map(|(job, _)| job).chain(self.queue.iter()).filter(|job| job.section == self.tab && job.id == id) {
            for words in &job.words {
                if let [rename, _, old, new] = words.as_slice()
                    && rename == "rename"
                    && *old == name
                {
                    name.clone_from(new);
                }
            }
        }
        name
    }

    /// Keeps what the field `control` of a row says, as Return or leaving
    /// it does: a name held is called anew; a value is set, and a row typed
    /// is set with its name. In the form, the form keeps it. Whether it was
    /// kept or nothing was to keep: a refusal says no.
    pub(super) fn keep_env(&mut self, control: Control, waker: &Waker) -> bool {
        let Some((at, half)) = Self::env_field(control) else { return true };
        let Some(row) = self.env.get(at).cloned() else { return true };
        let name = row.name.value.trim().to_owned();
        let value = row.value.value.clone();
        match (&row.held, half) {
            // A name held, called anew.
            (Some(held), Half::Name) => {
                if name == *held {
                    return true;
                }
                if self.adding.is_some() {
                    return self.rename_in_form(at, held, &name);
                }
                let Some(id) = self.chosen_id().map(str::to_owned) else { return true };
                let words = vec![vec!["rename".to_owned(), id.clone(), held.clone(), name.clone()]];
                self.queue(&id, control, words, false, name, waker);
                true
            }
            // A value held, set where it says something else than it was
            // filled with: dotted and left empty, or entered before its
            // value came, it stays. By its new name where a rename of it is
            // on its way.
            (Some(held), Half::Value) => {
                if value == row.filled || value.trim_end() == row.filled {
                    self.refill_env();
                    return true;
                }
                let name = if self.adding.is_some() { held.clone() } else { self.renamed_to(held) };
                self.set_variable(at, name, value, control, waker)
            }
            // A row typed: its name waits for its value.
            (None, Half::Name) => true,
            (None, Half::Value) => {
                if name.is_empty() && value.is_empty() {
                    return true;
                }
                if name.is_empty() {
                    if let Some(row) = self.env.get_mut(at) {
                        row.refused = Some(NO_NAME.to_owned());
                    }
                    return false;
                }
                self.set_variable(at, name, value, control, waker)
            }
        }
    }

    /// Sets the variable `name` to `value`: on the profile's computer, or
    /// in the form, where its name is looked at here.
    fn set_variable(&mut self, at: usize, name: String, value: String, control: Control, waker: &Waker) -> bool {
        let kept = self.set_one(at, name, value, control, waker);
        self.refill_env();
        kept
    }

    /// The same without filling the rows anew, for a paste to fill them
    /// once.
    fn set_one(&mut self, at: usize, name: String, value: String, control: Control, waker: &Waker) -> bool {
        // Its computer keeps a value without the spaces after it: the row
        // says what it keeps, and the field does not go on saying that
        // Return saves it.
        let value = value.trim_end().to_owned();
        if let Some(row) = self.env.get_mut(at)
            && row.value.value.trim_end() == value
            && row.value.value != value
        {
            row.value = TextField::new(value.clone(), false);
        }
        if let Some(adding) = &mut self.adding {
            if let Err(why) = crate::profiles::variable_name(&name) {
                if let Some(row) = self.env.get_mut(at) {
                    row.refused = Some(why);
                }
                return false;
            }
            let locks = self.sections.get(self.tab).is_some_and(|section| section.locks);
            let row_locked = self.env.get(at).is_some_and(|row| row.held.is_none() && row.locked);
            if locks && row_locked && !adding.locked.contains(&name) {
                adding.locked.push(name.clone());
            }
            match adding.added.iter_mut().find(|(known, _)| *known == name) {
                Some(added) => added.1 = value,
                None => adding.added.push((name.clone(), value)),
            }
            adding.asked = false;
            if let Some(row) = self.env.get_mut(at) {
                row.refused = None;
                if row.held.is_none() {
                    *row = Row::typed();
                }
            }
            return true;
        }
        let Some(id) = self.chosen_id().map(str::to_owned) else { return true };
        let key = if self.is_locked(at) { "secret" } else { "variable" };
        let words = vec![vec!["set".to_owned(), id.clone(), key.to_owned(), format!("{name}={value}")]];
        if let Some(row) = self.env.get_mut(at) {
            row.refused = None;
        }
        self.queue(&id, control, words, false, name, waker);
        true
    }

    /// A variable of the form called anew, with its value.
    fn rename_in_form(&mut self, at: usize, held: &str, name: &str) -> bool {
        let refused = match name {
            "" => Some(NO_NAME.to_owned()),
            _ if self.env_names().iter().any(|known| known == name) => Some(format!("{name} is set already: give it its value in its own row")),
            _ => crate::profiles::variable_name(name).err(),
        };
        if let Some(why) = refused {
            if let Some(row) = self.env.get_mut(at) {
                row.refused = Some(why);
            }
            return false;
        }
        if let Some(adding) = &mut self.adding {
            for (known, _) in &mut adding.added {
                if known == held {
                    name.clone_into(known);
                }
            }
            // Not copied by its old name as well.
            adding.copied.retain(|known| known != held);
            adding.asked = false;
        }
        if let Some(shown) = self.form_shown.iter_mut().find(|shown| *shown == held) {
            name.clone_into(shown);
        }
        if let Some(row) = self.env.get_mut(at) {
            row.held = Some(name.to_owned());
            row.refused = None;
        }
        self.refill_env();
        true
    }

    /// Pasted into the name of the row `at`: `NAME=value` fills both of its
    /// fields; several lines, a whole `.env`, make a row each, set at once,
    /// `MOST_PASTED` at most. Whether it was such a paste.
    pub(super) fn paste_env(&mut self, at: usize, words: &str, waker: &Waker) -> bool {
        let Some(pairs) = pasted(words) else { return false };
        self.env_left_out = 0;
        // As a field takes them; a line that names nothing and holds
        // nothing is none.
        let mut pairs: Vec<(String, String)> = pairs.into_iter().map(|(name, value)| (as_typed(&name).trim().to_owned(), as_typed(&value))).filter(|(name, value)| !name.is_empty() || !value.is_empty()).collect();
        if pairs.is_empty() {
            return true;
        }
        if let [(name, value)] = pairs.as_slice() {
            let (name, value) = (name.clone(), value.clone());
            let Some(row) = self.env.get_mut(at) else { return true };
            let held = row.held.clone();
            row.name = TextField::new(name.clone(), false);
            row.value = TextField::new(value.clone(), false);
            row.refused = None;
            // A variable held pasted over with another name: called so,
            // with that value, in one change, and the keys go on.
            if let Some(held) = held.filter(|held| *held != name && self.adding.is_none()) {
                let Some(id) = self.chosen_id().map(str::to_owned) else { return true };
                let words = vec![vec!["rename".to_owned(), id.clone(), held, name.clone()], vec!["set".to_owned(), id.clone(), "variable".to_owned(), format!("{name}={value}")]];
                self.queue(&id, Control::EnvName(field_at(at)), words, false, name, waker);
                self.refill_env();
                self.focus = Some(Spot::Field(Control::EnvName(field_at(self.empty_row()))));
                return true;
            }
            // Its value next: leaving the name keeps it.
            self.keep_env(Control::EnvName(field_at(at)), waker);
            self.grow_env(Control::EnvName(field_at(at)));
            self.focus = Some(Spot::Field(Control::EnvValue(field_at(at))));
            return true;
        }
        if pairs.len() > MOST_PASTED {
            self.env_left_out = pairs.len() - MOST_PASTED;
            pairs.truncate(MOST_PASTED);
        }
        // A name said twice is one variable, its value the last said.
        let mut once: Vec<(String, String)> = Vec::new();
        for (name, value) in pairs {
            match once.iter_mut().find(|(known, _)| !name.is_empty() && *known == name) {
                Some(known) => known.1 = value,
                None => once.push((name, value)),
            }
        }
        // The row typed pasted into is the first of them; each is set, the
        // rows filled anew once at the end.
        if self.env.get(at).is_some_and(|row| row.held.is_none()) {
            self.env.remove(at);
        }
        self.env.retain(|row| !row.empty());
        for (name, value) in once {
            let mut row = Row::typed();
            row.name = TextField::new(name.clone(), false);
            row.value = TextField::new(value.clone(), false);
            self.env.push(row);
            let place = self.env.len() - 1;
            if name.is_empty() {
                self.env[place].refused = Some(NO_NAME.to_owned());
                continue;
            }
            self.set_one(place, name, value, Control::EnvValue(field_at(place)), waker);
        }
        self.refill_env();
        self.focus = Some(Spot::Field(Control::EnvName(field_at(self.empty_row()))));
        true
    }

    /// What Paste .env… found, added once the person said so: a row each,
    /// locked, a name said twice taking the value said last.
    pub(super) fn add_pasted(&mut self, found: Vec<(String, String)>, left: usize, waker: &Waker) {
        self.env_left_out = left;
        let mut once: Vec<(String, String)> = Vec::new();
        for (name, value) in found {
            let (name, value) = (as_typed(&name).trim().to_owned(), as_typed(&value));
            match once.iter_mut().find(|(known, _)| *known == name) {
                Some(known) => known.1 = value,
                None => once.push((name, value)),
            }
        }
        self.env.retain(|row| !row.empty());
        for (name, value) in once {
            let mut row = Row::typed();
            row.name = TextField::new(name.clone(), false);
            row.value = TextField::new(value.clone(), false);
            self.env.push(row);
            let place = self.env.len() - 1;
            self.set_one(place, name, value, Control::EnvValue(field_at(place)), waker);
        }
        self.refill_env();
    }

    /// What a control of a row says under the pointer.
    pub(super) fn row_tip(&self, spot: &Spot) -> Option<String> {
        let name = |at: usize| self.env.get(at).map(|row| row.held.clone().unwrap_or_else(|| row.name.value.trim().to_owned())).filter(|name| !name.is_empty());
        match spot {
            Spot::Lock(at) if self.is_locked(*at) => Some("Locked: kept apart from the profiles file and never shown. Press to keep it in plain text".to_owned()),
            Spot::Lock(_) => Some("Plain text in the profiles file, which agents can read. Press to lock it".to_owned()),
            Spot::Unset(at) => Some(name(*at).map_or_else(|| "Remove this row".to_owned(), |name| format!("Remove {name}"))),
            Spot::Eye(at) => Some(if self.eye(*at) == Some(true) { "Hide its value" } else { "Show its value" }.to_owned()),
            _ => None,
        }
    }

    /// The × of the row `at`: a row typed goes; a variable that looks like
    /// a key asks once in its row; any other is taken away at once.
    pub(super) fn press_unset(&mut self, at: usize, waker: &Waker) {
        let Some(row) = self.env.get(at).cloned() else { return };
        let Some(name) = row.held else {
            self.env.remove(at);
            self.refill_env();
            return;
        };
        if self.secret(&name) && self.env_removing != Some(at) {
            self.env_removing = Some(at);
            self.focus = Some(Spot::KeyKeep(at));
            return;
        }
        self.unset_now(at, waker);
    }

    /// Takes the variable of the row `at` away.
    pub(super) fn unset_now(&mut self, at: usize, waker: &Waker) {
        self.env_removing = None;
        let Some(name) = self.env.get(at).and_then(|row| row.held.clone()) else { return };
        if matches!(self.focus, Some(Spot::KeyKeep(_) | Spot::KeyRemove(_))) {
            self.focus = None;
        }
        if let Some(adding) = &mut self.adding {
            adding.added.retain(|(known, _)| *known != name);
            adding.copied.retain(|known| *known != name);
            adding.asked = false;
            self.refill_env();
            return;
        }
        let Some(id) = self.chosen_id().map(str::to_owned) else { return };
        let words = vec![vec!["set".to_owned(), id.clone(), "variable".to_owned(), name.clone()]];
        self.queue(&id, Control::Variable, words, false, name, waker);
    }

    /// Keep, to the question of the ×.
    pub(super) fn keep_key(&mut self) {
        if let Some(at) = self.env_removing.take() {
            self.focus = Some(Spot::Unset(at));
        }
    }

    /// Esc in a field of a row: it shows again what it held.
    pub(super) fn restore_env(&mut self, control: Control) {
        let Some((at, half)) = Self::env_field(control) else { return };
        let Some(row) = self.env.get_mut(at) else { return };
        row.refused = None;
        match (&row.held, half) {
            (Some(name), Half::Name) => row.name = TextField::new(name.clone(), false),
            (Some(_), Half::Value) => row.value = TextField::default(),
            (None, Half::Name) => row.name = TextField::default(),
            (None, Half::Value) => row.value = TextField::default(),
        }
        self.focus = None;
        self.refill_env();
    }

    /// What its computer answered a change of a variable of the profile
    /// shown: the value it holds now, a name called anew, one taken away; or
    /// why not, under its row.
    pub(super) fn answered_env(&mut self, control: Control, name: &str, words: &[Vec<String>], refused: Option<&str>, waker: &Waker) {
        let Some(why) = refused else {
            match (control, words.first().map(Vec::as_slice)) {
                (Control::EnvValue(_), Some([_, _, key, _])) if key == "secret" => {
                    self.env.retain(|row| !(row.held.is_none() && row.refused.is_none() && row.name.value.trim() == name));
                    if let Some(row) = self.env.iter_mut().find(|row| row.held.as_deref() == Some(name)) {
                        row.value = TextField::default();
                        row.filled = String::new();
                    }
                    if let Some(values) = self.values.as_mut().filter(|values| !values.earlier) {
                        values.changed(&[name]);
                        values.told.retain(|(known, _)| known != name);
                        values.shown.retain(|known| known != name);
                    }
                    self.saved = Some((Kept::Variable(name.to_owned(), Half::Value), Instant::now()));
                }
                (Control::EnvValue(_), Some([_, _, _, said])) => {
                    // A row typed with its name was set: its name is held now.
                    self.env.retain(|row| !(row.held.is_none() && row.refused.is_none() && row.name.value.trim() == name));
                    let value = said.split_once('=').map_or("", |(_, value)| value).to_owned();
                    // One of before tells none: it stays dotted.
                    if let Some(values) = self.values.as_mut().filter(|values| !values.earlier) {
                        if values.changed(&[name]) && !values.shown.iter().any(|known| known == name) {
                            values.shown.push(name.to_owned());
                        }
                        match values.told.iter_mut().find(|(known, _)| known == name) {
                            Some(known) => known.1 = Some(value),
                            None => values.told.push((name.to_owned(), Some(value))),
                        }
                    }
                    self.saved = Some((Kept::Variable(name.to_owned(), Half::Value), Instant::now()));
                }
                (Control::EnvName(_), Some([_, id, old, new])) => {
                    let connection = self.sections.get(self.tab).map(|section| section.connection.clone());
                    if let Some(values) = &mut self.values {
                        let pressed = values.changed(&[old.as_str(), new.as_str()]);
                        // Its value, by its new name: what it was, known at
                        // once where it was told, else asked alone. Shown
                        // where it was, where its eye was pressed meanwhile,
                        // or where its new name is no key's; else dotted.
                        let known = values.told.iter().find(|(known, _)| known == old).and_then(|(_, value)| value.clone());
                        values.told.retain(|(known, _)| known != old && known != new);
                        let shown = values.shown.contains(old) || pressed;
                        values.shown.retain(|known| known != old && known != new);
                        match known {
                            Some(value) => {
                                values.told.push((new.clone(), Some(value)));
                                if shown {
                                    values.shown.push(new.clone());
                                }
                            }
                            None => {
                                if let Some(connection) = connection {
                                    let rx = ask(connection, vec!["value".to_owned(), id.clone(), new.clone()], waker);
                                    values.one.push((new.clone(), rx, shown));
                                }
                            }
                        }
                    }
                    if let Some(row) = self.env.iter_mut().find(|row| row.held.as_deref() == Some(old.as_str())) {
                        row.held = Some(new.clone());
                    }
                    self.saved = Some((Kept::Variable(new.clone(), Half::Name), Instant::now()));
                }
                (Control::Variable, _) => {
                    if let Some(values) = &mut self.values {
                        values.changed(&[name]);
                        values.told.retain(|(known, _)| known != name);
                        values.shown.retain(|known| known != name);
                    }
                }
                _ => {}
            }
            waker.wake_after(SAVED_FOR + Duration::from_millis(5));
            self.refill_env();
            return;
        };
        // Under the row it is of: the one typed with that name, or the one
        // held called so, or before the rename.
        let old = match words.first().map(Vec::as_slice) {
            Some([_, _, old, _]) if matches!(control, Control::EnvName(_)) => Some(old.clone()),
            _ => None,
        };
        let at = self
            .env
            .iter()
            .position(|row| row.held.is_none() && row.name.value.trim() == name)
            .or_else(|| self.env.iter().position(|row| row.held.as_deref() == Some(old.as_deref().unwrap_or(name))))
            .or_else(|| self.env.iter().position(|row| row.held.as_deref() == Some(name)));
        if let Some(at) = at {
            self.env[at].refused = Some(why.to_owned());
        }
    }

    /// Whether Saved stands beside `kept` now.
    pub(super) fn is_saved(&self, kept: &Kept) -> bool {
        self.saved.as_ref().is_some_and(|(saved, at)| saved == kept && at.elapsed() < SAVED_FOR)
    }

    /// The form's refusal of a variable, under its row: the one it names.
    pub(super) fn form_env_refusal(&mut self, why: &str) {
        // The name it is about: between quotes where it has a space, else
        // its first word.
        let first = match why.strip_prefix('"').and_then(|rest| rest.split_once('"')) {
            Some((quoted, _)) => quoted,
            None => why.split(' ').next().unwrap_or_default().trim_matches('"'),
        };
        let at = self.env.iter().position(|row| row.held.as_deref() == Some(first) || row.name.value.trim() == first).unwrap_or_else(|| self.empty_row());
        if let Some(row) = self.env.get_mut(at) {
            row.refused = Some(why.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paste_into_a_name_of_one_variable_or_a_whole_env_file_gives_its_names_and_values() {
        assert_eq!(pasted("HTTPS_PROXY=http://proxy:3128"), Some(vec![("HTTPS_PROXY".to_owned(), "http://proxy:3128".to_owned())]));
        // A name alone is pasted as it is.
        assert_eq!(pasted("HTTPS_PROXY"), None);
        assert_eq!(pasted("  "), None);
        let file = "# The lab's\n\nexport ANTHROPIC_API_KEY=\"sk-ant-lab-0000\"\nOPENAI_BASE_URL='https://gw.example/v1'\n  NOTE = a \"b\" c \n#SKIPPED=1\nEMPTY=\nA=b=c\nQUOTE=\"half\n";
        let told = pasted(file).unwrap();
        let want: Vec<(String, String)> = [("ANTHROPIC_API_KEY", "sk-ant-lab-0000"), ("OPENAI_BASE_URL", "https://gw.example/v1"), ("NOTE", "a \"b\" c"), ("EMPTY", ""), ("A", "b=c"), ("QUOTE", "\"half")].iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        assert_eq!(told, want);
        // A line without = among others is a row too, which its computer refuses or sets empty.
        assert_eq!(pasted("A=1\nWORD").unwrap(), [("A".to_owned(), "1".to_owned()), ("WORD".to_owned(), String::new())]);
        // Windows' line ends.
        assert_eq!(pasted("A=1\r\nB=2\r\n").unwrap(), [("A".to_owned(), "1".to_owned()), ("B".to_owned(), "2".to_owned())]);
    }

    #[test]
    fn the_keys_on_a_keys_question_or_a_rows_cross_follow_its_variable_when_the_rows_move() {
        use crate::app::agents::{Pick, Section, Show};
        let list = |names: &str| format!(r#"{{"file":"/h/p","profiles":[{{"id":"claude@work","agent":"claude","title":"Claude Code · Work","name":"Work","program":"","home":"","arguments":"","environment":[{names}],"model":"","effort":""}}]}}"#);
        // A computer that is never reached: nothing is asked of a Core.
        let connection = Connection::default();
        connection.retire();
        let mut section = Section::new("local".into(), "This Mac".into(), connection, None);
        section.told(&list(r#""X","B_KEY","D""#));
        let mut page = Agents::new(vec![section], Show::First);
        page.chosen = Some(Pick::Profile("claude@work".into()));
        page.refill_env();
        assert_eq!(page.env.iter().position(|row| row.held.as_deref() == Some("B_KEY")), Some(1));
        // Remove of B_KEY's question has the keys; elsewhere, X above it goes.
        page.env_removing = Some(1);
        page.focus = Some(Spot::KeyRemove(1));
        page.sections[0].told(&list(r#""B_KEY","D""#));
        page.refill_env();
        assert_eq!(page.env_removing, Some(0));
        assert!(page.focus == Some(Spot::KeyRemove(0)));
        // A row's × the same, and one whose row went has no keys.
        page.env_removing = None;
        page.focus = Some(Spot::Unset(1));
        page.sections[0].told(&list(r#""D""#));
        page.refill_env();
        assert!(page.focus == Some(Spot::Unset(0)));
        page.focus = Some(Spot::Unset(0));
        page.sections[0].told(&list(""));
        page.refill_env();
        assert!(page.focus.is_none());
    }

    #[test]
    fn a_keys_eye_and_a_names_field_stay_while_the_values_are_asked_anew_after_a_change() {
        use crate::app::agents::{Pick, Section, Show};
        let list = |names: &str| format!(r#"{{"file":"/h/p","profiles":[{{"id":"claude@work","agent":"claude","title":"Claude Code · Work","name":"Work","program":"","home":"","arguments":"","environment":[{names}],"model":"","effort":""}}]}}"#);
        // A computer that is never reached: nothing is asked of a Core.
        let connection = Connection::default();
        connection.retire();
        let mut section = Section::new("local".into(), "This Mac".into(), connection, None);
        section.told(&list(r#""USED","PROXY_TOKEN""#));
        let mut page = Agents::new(vec![section], Show::First);
        page.chosen = Some(Pick::Profile("claude@work".into()));
        // Asked for the first time, nothing told yet: no eye, no field.
        let (_tx, rx) = mpsc::channel();
        let mut values = Values::told(0, "claude@work", Vec::new());
        values.answered = false;
        values.asking = Some(rx);
        page.values = Some(values);
        page.refill_env();
        let key = page.env.iter().position(|row| row.held.as_deref() == Some("PROXY_TOKEN")).unwrap();
        assert!(!page.tells_values() && page.eye(key).is_none() && !page.name_editable(key));
        // Told once, then asked anew after a change: the eye and the field
        // stay while that answer is on its way.
        let (_tx, rx) = mpsc::channel();
        let mut values = Values::told(0, "claude@work", vec![("USED".into(), Some("19".into())), ("PROXY_TOKEN".into(), None)]);
        values.asking = Some(rx);
        page.values = Some(values);
        assert!(page.tells_values());
        assert_eq!(page.eye(key), Some(false));
        assert!(page.name_editable(key));
    }

    #[test]
    fn a_computer_that_did_not_answer_the_values_is_asked_again_and_one_that_does_not_know_them_is_of_before() {
        use crate::app::{agents::Section, connection::Connection};
        for (answer, earlier) in [("This computer did not answer.", false), ("Cannot reach this computer.", false), (crate::profiles::UNKNOWN, true)] {
            // A computer that is never reached: nothing is asked of a Core.
            let connection = Connection::default();
            connection.retire();
            let mut page = Agents::new(vec![Section::new("local".into(), "This Mac".into(), connection, Some(Vec::new()))], crate::app::agents::Show::First);
            let (tx, rx) = mpsc::channel();
            tx.send(Err(answer.to_owned())).unwrap();
            let mut values = Values::told(0, "claude@work", Vec::new());
            values.asking = Some(rx);
            page.values = Some(values);
            assert!(page.poll_values());
            let values = page.values.as_ref().unwrap();
            assert_eq!(values.earlier, earlier, "{answer}");
            assert_eq!(values.again.is_some(), !earlier, "{answer}");
        }
    }

    #[test]
    fn a_variable_of_the_profile_like_it_called_anew_in_the_form_is_not_copied_by_its_old_name() {
        use crate::app::{agents::{Adding, Section, Show}, connection::Connection};
        let connection = Connection::default();
        connection.retire();
        let mut page = Agents::new(vec![Section::new("local".into(), "This Mac".into(), connection, Some(Vec::new()))], Show::First);
        let mut adding = Adding::new(crate::agents::Agent::Claude, true);
        adding.like = Some("claude@work".into());
        adding.copied = vec!["HTTPS_PROXY".into(), "USED".into()];
        adding.added = vec![("HTTPS_PROXY".into(), "http://proxy:3128".into())];
        page.adding = Some(adding);
        page.refill_env();
        let at = page.env.iter().position(|row| row.held.as_deref() == Some("HTTPS_PROXY")).unwrap();
        assert!(page.rename_in_form(at, "HTTPS_PROXY", "ALL_PROXY"));
        let adding = page.adding.as_ref().unwrap();
        assert_eq!(adding.copied, ["USED"]);
        assert_eq!(adding.added, [("ALL_PROXY".to_owned(), "http://proxy:3128".to_owned())]);
    }

    #[test]
    fn an_answer_of_values_gives_each_by_its_name_and_a_hidden_one_as_none() {
        let told = told_values(r#"{"values":[{"name":"HTTPS_PROXY","value":"http://proxy:3128"},{"name":"ANTHROPIC_API_KEY","hidden":true},{"name":"","value":"x"}]}"#).unwrap();
        assert_eq!(told, [("HTTPS_PROXY".to_owned(), Some("http://proxy:3128".to_owned())), ("ANTHROPIC_API_KEY".to_owned(), None)]);
        assert_eq!(told_values(r#"{"profiles":[]}"#), None);
    }
}
