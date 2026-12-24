//! What the page can be of, under the chip that names it: which of several
//! repositories, what is not committed, the branch, its last commits, each
//! turn of the chat, and "Compare with…", which finds any branch, remote
//! branch or commit. A field on top narrows the rows.
use super::{Beside, Changes, Connection, Outcome, Shown, scene::Geometry};
use crate::app::{
    icons::Icon,
    picker::{Face, Item, Pick, Picker},
    search::fold,
    sidebar::Rect,
    theme::Theme,
};
use crate::review::{self, Answer, Call};
use desktop::window::{Event, View};
use std::borrow::Cow;
use std::sync::mpsc;

/// A row of the source menu, as the window gives them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceItem {
    pub title: String,
    /// At its end: how many files, how long ago.
    pub end: String,
    /// What it shows; none is what is not committed.
    pub shown: Option<Shown>,
    /// What the page calls it.
    pub name: String,
    pub group: Group,
    /// It is what the page shows now.
    pub held: bool,
    /// It is of another repository of the workspace: which one, among those
    /// that have the same to show.
    pub beside: Option<(Beside, Vec<Beside>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Repositories,
    Top,
    Commits,
    Turns,
    /// "Show All N Commits ›", and "Compare with…".
    More,
    Compare,
}

impl Group {
    fn heading(self) -> Option<&'static str> {
        match self {
            Group::Repositories => Some("Repositories"),
            Group::Commits => Some("Commits"),
            Group::Turns => Some("Turns of this chat"),
            _ => None,
        }
    }
}

/// A row of the list: a heading, or one of the items. Under the repositories
/// what comes is of one of them, the item that a heading names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Head(&'static str),
    Of(usize),
    Item(usize),
}

pub(super) struct Open {
    picker: Picker,
    items: Vec<SourceItem>,
    /// The rows of Compare with…: branches, remote ones, then commits.
    bases: Option<Result<Vec<SourceItem>, &'static str>>,
    reading: Option<mpsc::Receiver<Result<Vec<SourceItem>, &'static str>>>,
    /// All commits are shown, not the last five.
    all: bool,
}

const SOME: usize = 5;

impl Open {
    /// What is in the list now, by what is typed.
    fn lines(&self) -> Vec<Line> {
        let term = fold(&self.picker.text.value);
        let source: &[SourceItem] = match &self.bases {
            Some(Ok(bases)) => bases,
            Some(Err(_)) => &[],
            None => &self.items,
        };
        let of = self.items.iter().position(|item| item.group == Group::Repositories && item.held);
        let mut lines = Vec::new();
        let mut heading = None;
        let mut commits = 0;
        for (at, item) in source.iter().enumerate() {
            let found = term.is_empty() || fold(&item.title).contains(&term) || fold(&item.end).contains(&term);
            if !found {
                continue;
            }
            if item.group == Group::Commits && term.is_empty() && !self.all && self.bases.is_none() {
                commits += 1;
                if commits > SOME {
                    continue;
                }
            }
            if item.group == Group::More && item.title.starts_with("Show All") && (self.all || !term.is_empty()) {
                continue;
            }
            let head = match (&self.bases, item.group) {
                (Some(_), _) => Some(Line::Head(if matches!(item.shown, Some(Shown::Compare(..))) && item.end == "commit" { "Commits" } else { "Branches" })),
                (None, Group::Top) => of.map(Line::Of),
                (None, group) => group.heading().map(Line::Head),
            };
            if head != heading {
                lines.extend(head);
                heading = head;
            }
            lines.push(Line::Item(at));
        }
        lines
    }

    /// What a heading says.
    fn heading(&self, line: Line) -> Option<Cow<'static, str>> {
        match line {
            Line::Head(words) => Some(words.into()),
            Line::Of(at) => {
                let one = &self.items[at];
                Some(format!("Changes in {}", one.beside.as_ref().map_or(&one.title, |(one, _)| &one.short)).into())
            }
            Line::Item(_) => None,
        }
    }

    fn item(&self, at: usize) -> Option<&SourceItem> {
        match &self.bases {
            Some(Ok(bases)) => bases.get(at),
            Some(Err(_)) => None,
            None => self.items.get(at),
        }
    }
}

impl Changes {
    /// Opens the source menu under the chip, with the window's rows.
    pub fn open_sources(&mut self, items: Vec<SourceItem>, under: Rect) {
        let held = items.iter().position(|item| item.held && item.group != Group::Repositories).unwrap_or(0);
        let mut open = Open { picker: Picker::default(), items, bases: None, reading: None, all: false };
        open.picker.under = Some(under);
        let lines = open.lines();
        let at = lines.iter().position(|line| *line == Line::Item(held)).unwrap_or(0);
        open.picker = Picker::on(at);
        open.picker.under = Some(under);
        self.picker = Some(open);
    }

    fn size_of(g: &Geometry) -> (usize, usize) {
        ((g.area.x + g.area.width).max(0) as usize, (g.area.y + g.area.height).max(0) as usize)
    }

    pub(super) fn picker_draw(&self, open: &Open, g: &Geometry, theme: &Theme, scene: &mut super::scene::Scene) -> Option<Rect> {
        let lines = open.lines();
        let heads: Vec<usize> = lines.iter().enumerate().filter(|(_, line)| !matches!(line, Line::Item(_))).map(|(at, _)| at).collect();
        let layout = open.picker.lay_out(Self::size_of(g), g.scale, (lines.len(), lines.len()), None).with_heads(heads);
        let hint = if open.bases.is_some() { "Branch or commit" } else { "Find a commit, turn or branch" };
        let note = match &open.bases {
            Some(Err(why)) => *why,
            _ if open.reading.is_some() => "Reading the branches…",
            _ => "Nothing has that in its name",
        };
        let plain = |name: Cow<'static, str>, end: Cow<'static, str>| Item { face: Face::None, name, aside: Cow::Borrowed(""), end, ink: None, state: None };
        let head = |at: usize| lines.get(at).map(|line| plain(open.heading(*line).unwrap_or_default(), Cow::Borrowed("")));
        let item = |at: usize| match lines.get(at) {
            Some(Line::Item(i)) => {
                let item = open.item(*i);
                let icon = match item.map(|item| &item.shown) {
                    _ if item.is_some_and(|item| item.group == Group::Repositories) => Icon::Folder,
                    Some(None) => Icon::Pencil,
                    Some(Some(Shown::Branch(_))) => Icon::Branch,
                    Some(Some(Shown::Commit(_))) => Icon::Commit,
                    Some(Some(Shown::Turn(_))) => Icon::Chat,
                    Some(Some(Shown::Compare(..))) if item.is_some_and(|item| item.end == "commit") => Icon::Commit,
                    Some(Some(Shown::Compare(..))) => Icon::Branch,
                    _ if item.is_some_and(|item| item.group == Group::Compare) => Icon::Search,
                    _ => Icon::More,
                };
                let state = item.filter(|item| item.held).map(|_| (Icon::Check, theme.chrome.secondary));
                Item {
                    face: Face::Icon(icon),
                    name: Cow::Owned(item.map(|item| item.title.clone()).unwrap_or_default()),
                    aside: Cow::Borrowed(""),
                    end: Cow::Owned(item.map(|item| item.end.clone()).unwrap_or_default()),
                    ink: None,
                    state,
                }
            }
            _ => head(at).unwrap_or_else(|| plain(Cow::Borrowed(""), Cow::Borrowed(""))),
        };
        let caret = open.picker.draw(&layout, theme, hint, note, None, item, &mut scene.marks);
        if let Some(words) = &mut scene.words {
            let describe = open.picker.describe(&layout, |at| match lines.get(at) {
                Some(Line::Item(i)) => {
                    let item = open.item(*i);
                    plain(item.map(|item| item.title.clone()).unwrap_or_default().into(), item.map(|item| format!("{}{}", item.end, if item.held { " | held" } else { "" })).unwrap_or_default().into())
                }
                _ => head(at).unwrap_or_else(|| plain(Cow::Borrowed(""), Cow::Borrowed(""))),
            });
            words.push_str(&describe);
            if layout.card.height > 0 && lines.is_empty() {
                words.push_str(&format!("picker-note {note}\n"));
            }
        }
        Some(caret)
    }

    pub(super) fn picker_input(&mut self, view: View, event: &Event, g: &Geometry) -> Outcome {
        let size = Self::size_of(g);
        // The branches came.
        if let Some(open) = &mut self.picker
            && let Some(rx) = &open.reading
        {
            match rx.try_recv() {
                Ok(bases) => (open.bases, open.reading) = (Some(bases), None),
                Err(mpsc::TryRecvError::Disconnected) => (open.bases, open.reading) = (Some(Err("The computer did not answer.")), None),
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let Some(open) = &mut self.picker else { return Outcome::Stay };
        if matches!(event, Event::Wake) {
            return Outcome::Stay;
        }
        let lines = open.lines();
        let heads: Vec<usize> = lines.iter().enumerate().filter(|(_, line)| !matches!(line, Line::Item(_))).map(|(at, _)| at).collect();
        let layout = open.picker.lay_out(size, g.scale, (lines.len(), lines.len()), None).with_heads(heads);
        let pick = open.picker.input(view, event, &layout);
        view.request_frame();
        match pick {
            Pick::Take(at) => {
                let Some(Line::Item(i)) = lines.get(at) else { return Outcome::Stay };
                let Some(item) = open.item(*i).cloned() else { return Outcome::Stay };
                match item.group {
                    Group::More => {
                        open.all = true;
                        open.picker.reset();
                        Outcome::Stay
                    }
                    Group::Compare if item.shown.is_none() => {
                        open.picker.text = Default::default();
                        open.picker.reset();
                        let (connection, call) = (self.connection.clone(), self.home.call.clone());
                        open.reading = bases(view, connection, call);
                        if open.reading.is_none() {
                            open.bases = Some(Err("This computer has no room for another task right now."));
                        } else {
                            open.bases = Some(Ok(Vec::new()));
                        }
                        Outcome::Stay
                    }
                    _ => {
                        self.picker = None;
                        match item.beside {
                            Some((one, all)) => Outcome::Beside(one, all),
                            None => Outcome::Show(item.shown, item.name),
                        }
                    }
                }
            }
            Pick::Back if open.bases.is_some() => {
                (open.bases, open.reading) = (None, None);
                open.picker.reset();
                Outcome::Stay
            }
            Pick::Back | Pick::Close => {
                self.picker = None;
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    /// The branches came while the list waits: it is drawn again.
    pub(super) fn picker_wake(&mut self, view: View) {
        if let Some(open) = &mut self.picker
            && let Some(rx) = &open.reading
        {
            match rx.try_recv() {
                Ok(bases) => (open.bases, open.reading) = (Some(bases), None),
                Err(mpsc::TryRecvError::Disconnected) => (open.bases, open.reading) = (Some(Err("The computer did not answer.")), None),
                Err(mpsc::TryRecvError::Empty) => return,
            }
            view.request_frame();
        }
    }
}

/// Reads the branches and commits there are to compare with, off the
/// window's thread.
fn bases(view: View, connection: Connection, call: Call) -> Option<mpsc::Receiver<Result<Vec<SourceItem>, &'static str>>> {
    let (tx, rx) = mpsc::channel();
    let wake = view.waker();
    std::thread::Builder::new()
        .name("diff-bases".into())
        .spawn(move || {
            let answer = if connection.stale() || connection.retired() {
                Err(super::LOST)
            } else {
                connection.stream(false).map_err(|_| super::LOST).and_then(|stream| review::run(stream, connection.remote(), call.bases()))
            };
            let items = match answer {
                Ok(Answer::Catalog(catalog)) => {
                    let mut items: Vec<SourceItem> = catalog
                        .branches
                        .into_iter()
                        .map(|branch| SourceItem {
                            end: if branch.detail.starts_with("Remote") { "remote".into() } else { String::new() },
                            title: branch.name.clone(),
                            shown: Some(Shown::Compare(branch.key)),
                            name: branch.name,
                            group: Group::Compare,
                            held: false,
                            beside: None,
                        })
                        .collect();
                    items.extend(catalog.commits.into_iter().map(|commit| SourceItem {
                        title: format!("{}  {}", commit.short.get(..7).unwrap_or(&commit.short), commit.name),
                        end: "commit".into(),
                        shown: Some(Shown::Compare(commit.key)),
                        name: commit.short.get(..7).unwrap_or(&commit.short).to_owned(),
                        group: Group::Compare,
                        held: false,
                        beside: None,
                    }));
                    Ok(items)
                }
                Ok(_) => Err(super::LOST),
                Err(reason) if review::older(reason) => Err("Update Moonship on that computer to compare with any branch."),
                Err(reason) => Err(review::in_words(reason)),
            };
            if tx.send(items).is_ok() {
                wake.wake();
            }
        })
        .ok()?;
    Some(rx)
}
