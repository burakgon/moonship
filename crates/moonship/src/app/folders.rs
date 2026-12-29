//! The folders of a computer this one has no panel for, to choose one that
//! holds a project. Only the computer itself resolves what it is shown.
use super::{
    connection::Connection,
    icons::Icon,
    picker::{Face, Item, Pick, Picker},
    renderer::Mark,
    sidebar::Rect,
    text_field::TextField,
    theme::Theme,
};
use crate::review::workspaces::{self, Answer, Browse, Call, Folders as Listing, Issue};
use desktop::window::{Event, View};
use std::sync::mpsc;

type Reading = mpsc::Receiver<Result<Listing, Issue>>;

pub struct Folders {
    pub connection: Connection,
    list: Picker,
    listing: Option<Listing>,
    steps: Vec<String>,
    /// The folder asked for, and the one it was asked from.
    pending: Option<(Vec<String>, Reading)>,
    /// What was typed when it was asked for.
    asked: String,
    problem: Option<String>,
    /// What is looked for: a project, or a repository for one.
    sought: &'static str,
}

pub enum Outcome {
    Stay,
    Close,
    Chosen(String),
}

impl Folders {
    pub fn open(view: View, connection: Connection) -> Self {
        Self::of(view, connection, "project")
    }

    /// The same for a Git repository that goes into a project.
    pub fn of_repositories(view: View, connection: Connection) -> Self {
        Self::of(view, connection, "repository")
    }

    /// The same for any folder, which is named in a message or that a chat
    /// goes on in: one with Git opens as every other does.
    pub fn of_any(view: View, connection: Connection) -> Self {
        Self::of(view, connection, "folder")
    }

    fn of(view: View, connection: Connection, sought: &'static str) -> Self {
        let mut this = Self { connection, list: Picker::default(), listing: None, steps: vec![], pending: None, asked: String::new(), problem: None, sought };
        this.go(view, vec![]);
        this
    }

    fn choose(&self) -> &'static str {
        match self.sought {
            "project" => "Open This Folder",
            "repository" => "Add This Folder",
            _ => "Choose This Folder",
        }
    }

    fn go(&mut self, view: View, steps: Vec<String>) {
        self.problem = None;
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), view.waker());
        let browse = Browse { steps: steps.clone(), ..Browse::default() };
        let asked = std::thread::Builder::new().name("folders".into()).spawn(move || {
            let listing = || {
                let stream = connection.stream(false).map_err(|_| Issue::Offline)?;
                match workspaces::run(stream, connection.remote(), Call::list(0, "").browse(browse))? {
                    Answer::Folders(listing) => Ok(listing),
                    _ => Err(Issue::Check),
                }
            };
            if tx.send(listing()).is_ok() {
                waker.wake();
            }
        });
        if asked.is_ok() {
            self.pending = Some((steps, rx));
            self.asked = self.list.text.value.clone();
        } else {
            self.problem = Some(Issue::Busy.message().into());
        }
    }

    pub fn wake(&mut self) -> bool {
        let Some((_, answer)) = &self.pending else { return false };
        let answer = match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err(Issue::Offline),
            Ok(answer) => answer,
        };
        let Some((steps, _)) = self.pending.take() else { return false };
        match answer {
            Ok(listing) => {
                // Back up, the folder it came from is the chosen one.
                let from = self.steps.get(steps.len()).filter(|_| self.steps.starts_with(&steps)).cloned();
                let at = from.and_then(|name| listing.items.iter().position(|(item, _)| *item == name));
                (self.steps, self.listing) = (steps, Some(listing));
                // What was typed while it was read is meant for it.
                let typed = self.list.text.value.strip_prefix(self.asked.as_str()).unwrap_or_default().to_owned();
                self.list = Picker::on(at.filter(|_| typed.is_empty()).unwrap_or(0));
                if !typed.is_empty() {
                    self.list.text = TextField::new(typed, false);
                }
            }
            Err(issue) => self.problem = Some(issue.message().into()),
        }
        true
    }

    /// Why the folder could not be added: it stays, for another one.
    pub fn failed(&mut self, reason: String) {
        self.problem = Some(reason);
    }

    fn found(&self) -> Vec<&(String, bool)> {
        let query = super::search::fold(self.list.text.value.trim());
        let items = self.listing.iter().flat_map(|listing| &listing.items);
        items.filter(|(name, _)| super::search::fold(name).contains(&query)).collect()
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let found: Vec<_> = self.found().into_iter().cloned().collect();
        let layout = self.list.lay_out(size, scale, (found.len(), usize::MAX), Some(self.choose()));
        // Left and Right go up and into a folder while nothing is typed.
        let into = matches!(event, Event::Key(key) if key.code == 0x7c && !key.composing
            && key.kind == Some(desktop::window::KeyKind::Down)) && self.list.text.value.is_empty();
        let pick = match self.list.chosen(&layout) {
            Some(at) if into => Pick::Take(at),
            _ => self.list.input(view, event, &layout),
        };
        match pick {
            Pick::Close => return Outcome::Close,
            Pick::Back => match self.steps.split_last() {
                Some((_, above)) => self.go(view, above.to_vec()),
                None => return Outcome::Close,
            },
            Pick::Done => {
                if let Some(listing) = &self.listing {
                    return Outcome::Chosen(listing.path.clone());
                }
            }
            Pick::Take(at) => {
                if let Some((name, git)) = found.into_iter().nth(at) {
                    if git && !into && self.sought != "folder" {
                        // A project is what one comes here for.
                        if let Some(listing) = &self.listing {
                            return Outcome::Chosen(format!("{}/{name}", listing.path.trim_end_matches('/')));
                        }
                    }
                    let mut steps = self.steps.clone();
                    steps.push(name);
                    self.go(view, steps);
                }
            }
            Pick::Stay | Pick::Typed => {}
        }
        Outcome::Stay
    }

    pub fn select_all(&mut self) {
        self.list.text.select_all();
    }

    fn note(&self) -> String {
        match (&self.problem, &self.listing) {
            (Some(problem), _) => problem.clone(),
            (None, None) => "Reading the folders…".into(),
            (None, Some(listing)) => listing.path.clone(),
        }
    }

    fn hint(&self) -> String {
        let place = self.steps.last().map_or("the home folder", String::as_str);
        match self.connection.name() {
            "local" => format!("Find a {} in {place}", self.sought),
            name => format!("Find a {} on {name}, in {place}", self.sought),
        }
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Rect {
        super::picker::behind(size, theme, marks);
        let found = self.found();
        let layout = self.list.lay_out(size, scale, (found.len(), usize::MAX), Some(self.choose()));
        self.list.draw(&layout, theme, &self.hint(), &self.note(), Some(self.choose()), |at| item(found[at]), marks)
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let found = self.found();
        let layout = self.list.lay_out(size, scale, (found.len(), usize::MAX), Some(self.choose()));
        format!("folders {} 0 0 0 0 {}\n{}", self.connection.name(), self.note(), self.list.describe(&layout, |at| item(found[at])))
    }
}

fn item((name, git): &(String, bool)) -> Item<'_> {
    Item { face: Face::Icon(Icon::Folder), name: name.as_str().into(), aside: "".into(), end: if *git { "Git".into() } else { "".into() }, ink: None, state: None }
}
