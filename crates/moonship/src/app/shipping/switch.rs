//! Another branch for the project's own folder: a list to type in, the
//! branches of this clone first and then those of its remotes, and a new
//! branch of the name that is typed. A workspace with a folder of its own
//! keeps the branch it was made with, and is never offered this.
use super::onward::Branches;
use crate::app::{
    connection::Connection,
    icons::Icon,
    picker::{Face, Item, Layout, Pick, Picker},
    renderer::Mark,
    search::fold,
    sidebar::Rect,
    text_field::visible,
    theme::Theme,
};
use desktop::window::{Event, View};
use std::borrow::Cow;

const SWITCH: &str = "Switch";

enum Row {
    Head(&'static str),
    /// A branch made here from the name typed.
    New(String),
    Local(usize),
    Remote(usize),
    /// Checked out in another folder, which keeps it.
    Held(usize),
}

pub struct Switcher {
    pub connection: Connection,
    pub id: String,
    branches: Branches,
    list: Picker,
    rows: Vec<Row>,
    /// An agent works in the folder: nothing is switched under it, as Orca
    /// refuses then too.
    working: bool,
    /// The branch the workspace started from, marked in the list.
    base: String,
    /// What a press on a row that cannot be taken said.
    said: Option<String>,
}

/// What the person chose.
pub enum Switched {
    Stay,
    Close,
    /// A branch, whether it is new, and how many changed files there are.
    To { name: String, new: bool, remote: bool, changed: usize, current: String },
}

/// What Git takes as a branch's name, as far as the window can tell.
fn valid(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '/', '.'])
        && !name.ends_with(['/', '.'])
        && !name.ends_with(".lock")
        && !name.contains("..")
        && !name.contains("//")
        && !name.contains("@{")
        && name != "@"
        && name.chars().all(|c| !c.is_control() && !c.is_whitespace() && !"~^:?*[\\".contains(c))
}

impl Switcher {
    pub(super) fn new(connection: Connection, id: String, branches: Branches, working: bool, base: String) -> Self {
        let mut this = Self { connection, id, branches, list: Picker::default(), rows: Vec::new(), working, base, said: None };
        this.find();
        this
    }

    fn find(&mut self) {
        let typed = self.list.text.value.trim();
        let wanted = fold(typed);
        let fits = |name: &str| wanted.is_empty() || fold(name).contains(&wanted);
        let b = &self.branches;
        let mut rows = Vec::new();
        let known = typed == b.current || b.local.iter().any(|name| name == typed) || b.held.iter().any(|(name, _)| name == typed);
        let remote = b.remote.iter().any(|name| name.split_once('/').is_some_and(|(_, short)| short == typed));
        let new = valid(typed) && !known && !remote;
        let local: Vec<usize> = (0..b.local.len()).filter(|&at| fits(&b.local[at])).collect();
        let theirs: Vec<usize> = (0..b.remote.len()).filter(|&at| fits(&b.remote[at])).collect();
        let held: Vec<usize> = (0..b.held.len()).filter(|&at| fits(&b.held[at].0)).collect();
        if !local.is_empty() {
            rows.push(Row::Head("On this computer"));
            rows.extend(local.into_iter().map(Row::Local));
        }
        if !theirs.is_empty() {
            rows.push(Row::Head("On its remotes"));
            rows.extend(theirs.into_iter().map(Row::Remote));
        }
        if !held.is_empty() {
            rows.push(Row::Head("In other folders"));
            rows.extend(held.into_iter().map(Row::Held));
        }
        // A branch of that name is made from the row first in line where
        // none is found, and after those found otherwise: what is typed is
        // most often the start of one that is there.
        if new {
            let row = Row::New(typed.to_owned());
            if rows.is_empty() { rows.push(row) } else { rows.push(Row::Head("New")); rows.push(row) }
        }
        self.rows = rows;
        self.said = None;
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let heads = self.rows.iter().enumerate().filter(|(_, row)| matches!(row, Row::Head(_))).map(|(at, _)| at).collect();
        // While an agent works in the folder, Switch cannot be pressed.
        self.list.lay_out(size, scale, (self.rows.len(), usize::MAX), Some(SWITCH)).with_heads(heads).with_button_off(self.working)
    }

    fn item(&self, at: usize) -> Item<'_> {
        let b = &self.branches;
        let (face, name, aside): (Face, Cow<'_, str>, Cow<'_, str>) = match self.rows.get(at) {
            Some(Row::Head(words)) => (Face::None, Cow::Borrowed(*words), Cow::Borrowed("")),
            Some(Row::New(name)) => (Face::Icon(Icon::Plus), Cow::Owned(format!("New Branch “{}”", visible(name))), Cow::Owned(format!("from {}", visible(&b.current)))),
            Some(Row::Local(at)) => {
                let name = b.local.get(*at).map_or("", String::as_str);
                (Face::Icon(Icon::Branch), Cow::Borrowed(name), Cow::Borrowed(if !name.is_empty() && name == self.base { "base" } else { "" }))
            }
            Some(Row::Held(at)) => {
                let (name, folder) = b.held.get(*at).map_or(("", ""), |(name, folder)| (name.as_str(), folder.as_str()));
                let folder = folder.rsplit('/').find(|part| !part.is_empty()).unwrap_or(folder);
                (Face::Icon(Icon::Branch), Cow::Borrowed(name), Cow::Owned(format!("in {}", visible(folder))))
            }
            Some(Row::Remote(at)) => (Face::Icon(Icon::Branch), Cow::Borrowed(b.remote.get(*at).map_or("", String::as_str)), Cow::Borrowed("gets a branch here")),
            None => (Face::None, Cow::Borrowed(""), Cow::Borrowed("")),
        };
        Item { face, name, aside, end: Cow::Borrowed(""), ink: None, state: None }
    }

    fn note(&self) -> String {
        if let Some(said) = &self.said {
            return said.clone();
        }
        if self.working {
            return "An agent is working in this folder. Wait for it to finish before switching branches.".into();
        }
        let changed = match self.branches.changed {
            0 => String::new(),
            1 => " 1 changed file goes along, or is kept first.".into(),
            count => format!(" {count} changed files go along, or are kept first."),
        };
        if self.rows.is_empty() { "No branch of that name. Git does not take it as a new one.".into() } else { format!("On {}.{changed}", visible(&self.branches.current)) }
    }

    /// The key of the list as it was read: a switch is to what it showed.
    pub fn key(&self) -> &str {
        &self.branches.key
    }

    pub fn select_all(&mut self) {
        self.list.text.select_all();
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Switched {
        view.request_frame();
        let layout = self.lay_out(size, scale);
        let pick = match self.list.input(view, event, &layout) {
            Pick::Done => self.list.chosen(&layout).map_or(Pick::Stay, Pick::Take),
            pick => pick,
        };
        match pick {
            Pick::Stay | Pick::Done => Switched::Stay,
            Pick::Typed => {
                self.find();
                Switched::Stay
            }
            Pick::Back if !matches!(event, Event::Key(key) if key.code == 0x35) => Switched::Stay,
            Pick::Close | Pick::Back => Switched::Close,
            Pick::Take(at) => {
                let b = &self.branches;
                let (name, new, remote) = match self.rows.get(at) {
                    Some(Row::New(name)) => (name.clone(), true, false),
                    Some(Row::Local(at)) => (b.local.get(*at).cloned().unwrap_or_default(), false, false),
                    Some(Row::Remote(at)) => (b.remote.get(*at).cloned().unwrap_or_default(), false, true),
                    Some(Row::Held(at)) => {
                        let folder = b.held.get(*at).map_or("", |(_, folder)| folder.as_str());
                        self.said = Some(format!("That branch is checked out in {}. Open the workspace of that folder instead.", visible(folder)));
                        return Switched::Stay;
                    }
                    _ => return Switched::Stay,
                };
                if self.working {
                    return Switched::Stay;
                }
                if name.is_empty() {
                    return Switched::Stay;
                }
                Switched::To { name, new, remote, changed: b.changed, current: b.current.clone() }
            }
        }
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Rect {
        crate::app::picker::behind(size, theme, marks);
        let note = self.note();
        self.list.draw(&self.lay_out(size, scale), theme, "Switch to a branch, or name a new one", &note, Some(SWITCH), |at| self.item(at), marks)
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let layout = self.lay_out(size, scale);
        format!("git switch {}\ngit switch-note {}\n{}", layout.card, self.note(), self.list.describe(&layout, |at| self.item(at)))
    }
}
