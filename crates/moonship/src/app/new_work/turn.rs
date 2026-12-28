//! The page as a conversation without a project goes on in one: which folder
//! that is, what the page says of it, and what its button asks for. The
//! conversation stands on the card where the words would be, and stays on its
//! computer, which told beforehand what the page has to know.
use super::{
    Aim, Do, Kind, On,
    find::Within,
    says::{Asked, Says},
    world::{Computer, World},
};
use crate::agents::Agent;
use crate::asleep::Lost;
use crate::projects::turn::{Goes, How, Look, Moved, Own, To};

/// The conversation, and what is chosen for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    pub terminal: u32,
    pub title: String,
    pub agent: Option<Agent>,
    pub look: Look,
    /// Which of the folders it has of its own becomes the project; none for a
    /// new one, or while neither is chosen.
    own: Option<usize>,
    neither: bool,
    /// The one of its own that is offered beside a new one.
    last: usize,
    /// The piece of work of its project that has the folder it works in.
    pub work: Option<String>,
}

/// Where in a project of the list a conversation goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Into {
    #[default]
    Folder,
    /// A piece of work that is there, by its id.
    Work(String),
    Branch,
}

impl Turn {
    pub fn new(terminal: u32, title: String, agent: Option<Agent>, look: Look) -> Self {
        Self { terminal, title, agent, look, ..Self::default() }
    }

    /// The folder of its own that is offered beside a new one, with how many
    /// more there are.
    pub fn offered(&self) -> Option<(&Own, usize)> {
        Some((self.look.own.get(self.last)?, self.look.own.len() - 1))
    }

    /// Its place among those it has.
    pub fn shown(&self) -> usize {
        self.last
    }

    /// What it says under that folder's name.
    pub fn offers(&self) -> String {
        let Some((own, more)) = self.offered() else { return String::new() };
        let how = if own.how == How::Works { "Where it works now" } else { "Made in this conversation" };
        if more == 0 { how.to_owned() } else { format!("{how}, {more} more") }
    }

    /// Whether neither that folder nor a new one is chosen yet: nothing says
    /// where it works.
    pub fn neither(&self) -> bool {
        self.neither
    }

    /// What it made in the folder it leaves, which stays there: "notes.txt and
    /// 3 other files stay in ~."
    pub(super) fn left(&self, there: &Computer<'_>) -> Option<String> {
        let files = Moved { loose: self.look.loose.clone(), ..Moved::default() }.left();
        let stay = if self.look.loose.len() > 1 { "stay" } else { "stays" };
        (!files.is_empty()).then(|| format!("{files} {stay} in {}.", there.short(&self.look.now)))
    }

    /// A name is written: it is for a new folder.
    pub(super) fn wrote_name(&mut self) {
        (self.own, self.neither) = (None, false);
    }
}

/// What ends with its agent's program, which begins again elsewhere: by name,
/// or as many as its computer counted where nobody can name them.
fn stops(ends: &[String]) -> Option<String> {
    match ends {
        [] => None,
        [one] if one.ends_with(" commands it started") => Some(format!("{one} stop with it.")),
        [one] => Some(format!("{one} stops with it.")),
        [one, more @ ..] => Some(format!("{one} and {} more stop with it.", more.len())),
    }
}

impl Aim {
    /// The page of a conversation of `computer`: with `folder`, the one that
    /// was pressed, or with the first it has of its own, unless nothing says
    /// where it works. One that is of a project already leads to that. None
    /// where the folder that was pressed is not among its own any more.
    pub fn turning(world: &World<'_>, computer: &str, turn: Turn, folder: Option<&str>) -> Option<Self> {
        let at = match folder {
            Some(folder) => Some(turn.look.own.iter().position(|own| own.folder == folder)?),
            None => (!turn.look.own.is_empty()).then_some(0),
        };
        // Out of a project it goes to another one, which its person chooses.
        let kind = if turn.look.within.is_some() && at.is_none() { Kind::Existing } else { Kind::New };
        let mut aim = Self { kind, ..Self::at(computer) };
        let neither = folder.is_none() && at.is_some() && turn.look.now.is_empty();
        // The project it told is that of the first.
        let of = turn.look.project.clone().filter(|_| at.is_none_or(|at| at == 0) && !neither);
        aim.turn = Some(Turn { own: at.filter(|_| !neither), neither, last: at.unwrap_or(0), ..turn });
        let root = of.as_ref().and_then(|of| world.find(computer)?.bar.projects.saved().find(|ws| ws.id == of.id)).map(|ws| ws.root.clone());
        if let (Some(of), Some(root)) = (of, root) {
            aim.project(computer, &root);
            if let Some(turn) = &mut aim.turn {
                turn.work = of.work;
            }
        } else if let Some(at) = at.filter(|_| !neither) {
            aim.become_own(world, Some(at));
        }
        Some(aim)
    }

    /// One of the folders it has of its own is chosen, or a new one. One that
    /// is a project of the list by now is that project.
    pub fn become_own(&mut self, world: &World<'_>, at: Option<usize>) {
        let Some(turn) = &mut self.turn else { return };
        (turn.own, turn.neither) = (at.filter(|at| *at < turn.look.own.len()), false);
        turn.last = turn.own.unwrap_or(turn.last);
        let folder = turn.own.map(|at| turn.look.own[at].folder.clone());
        let root = folder.and_then(|folder| Some(world.find(&self.at)?.row(&folder)?.root.clone()));
        match root {
            Some(root) => {
                let at = self.at.clone();
                self.project(&at, &root);
            }
            None => self.choose(Kind::New),
        }
    }

    /// The folder of its own that a conversation becomes a project with, while
    /// that is chosen.
    pub fn own(&self) -> Option<&Own> {
        let turn = self.turn.as_ref().filter(|_| self.kind == Kind::New)?;
        turn.look.own.get(turn.own?)
    }

    /// The names of all it has, with where each is and whether it is chosen.
    pub fn owns(&self) -> Vec<(String, bool)> {
        let Some(turn) = &self.turn else { return vec![] };
        turn.look.own.iter().enumerate().map(|(n, own)| (own.folder.clone(), turn.own == Some(n) && self.kind == Kind::New)).collect()
    }

    /// How the conversation goes on in what is chosen: it is only touched
    /// where that is another folder than its own.
    pub fn goes_on(&self, world: &World<'_>, into: &Into) -> Goes {
        let Some(turn) = &self.turn else { return Goes::Stays };
        let own = |folder: &str| turn.look.own.iter().find(|own| own.folder == folder).map(|own| own.goes);
        let there = |folder: &str| !turn.look.now.is_empty() && turn.look.now == folder;
        match (self.kind, &self.on) {
            (Kind::Existing, On::Folder(folder)) => own(folder).unwrap_or(turn.look.goes),
            (Kind::Existing, On::Project(root)) => {
                let folder = match into {
                    Into::Folder => Some(root.as_str()),
                    Into::Work(id) => world.find(&self.at).and_then(|at| at.bar.projects.workspaces.iter().find(|ws| ws.id == *id)).map(|ws| ws.folder.as_str()),
                    Into::Branch => None,
                };
                let stays = folder.is_some_and(|folder| there(folder) || own(folder) == Some(Goes::Stays));
                if stays { Goes::Stays } else { turn.look.goes }
            }
            _ => self.own().map_or(turn.look.goes, |own| own.goes),
        }
    }

    /// What the button asks its computer for.
    pub fn turns_to(&self, world: &World<'_>, into: &Into) -> Option<To> {
        match (self.kind, &self.on) {
            (Kind::New, _) => match self.own() {
                Some(own) => Some(To::Own { folder: own.folder.clone() }),
                None => Some(To::New { folder: self.makes_at(world)?, title: self.name.value.trim().to_owned() }),
            },
            (Kind::Existing, On::Folder(folder)) => Some(To::Own { folder: folder.clone() }),
            (Kind::Existing, On::Project(root)) => {
                let id = world.find(&self.at)?.row(root)?.id.clone();
                Some(match into {
                    Into::Folder => To::Project { id, work: None },
                    Into::Work(work) => To::Project { id, work: Some(work.clone()) },
                    Into::Branch => To::Branch { id },
                })
            }
            _ => None,
        }
    }

    /// The one sentence there is to say of where the conversation goes on,
    /// and what comes before that.
    pub(super) fn turn_says(&self, turn: &Turn, world: &World<'_>, there: &Computer<'_>, asked: &Asked, into: &Into) -> Says {
        let says = match (self.kind, &self.on) {
            (Kind::New, _) if turn.neither => return Says::plain("").next("Choose a Folder", Do::Halves),
            (Kind::New, _) => match self.own() {
                Some(own) if own.how == How::Works => Says::plain("The conversation works there now. It becomes a project as it is."),
                Some(_) => Says::plain("Made in this conversation. It becomes a project as it is."),
                None => self.new_says(world, there, asked),
            },
            (_, On::Project(root)) if there.gone(root) => return self.existing_says(world, there, asked),
            (_, On::Project(_)) if turn.look.within.is_some() && self.goes_on(world, into) == Goes::Stays => {
                return Says::plain("The conversation works there now.").next("Choose Another", Do::Open(Within::All));
            }
            (_, On::Project(_)) => match turn.look.within.as_deref().filter(|name| !name.is_empty()) {
                Some(name) => Says::plain(&format!("The conversation goes on there. What it changed stays in {name}.")),
                None => Says::plain("The conversation goes on there."),
            },
            (_, On::Folder(_)) => Says::plain("Not in your projects yet. It becomes one as it is."),
            _ => return Says::plain("").next("Choose a Project", Do::Open(Within::All)),
        };
        if says.next.is_some() || self.goes_on(world, into) == Goes::Stays {
            return says;
        }
        // Its agent begins again there: what stands in the way of that, and
        // what ends with it.
        if !turn.look.prompt.trim().is_empty() {
            return Says::warns("There is unsent text in the Terminal's own prompt.").next("Show Terminal", Do::Back);
        }
        let unseen = turn.look.unseen.then(|| Lost::Unseen.line(&turn.title));
        let words = [says.words].into_iter().chain(stops(&turn.look.ends)).chain(unseen).collect::<Vec<_>>().join(" ");
        Says { words, ..says }
    }

    /// Whether the page says of the conversation that nobody can see what is
    /// typed at the prompt that ends with its agent's program.
    pub fn says_unseen(&self, world: &World<'_>, into: &Into) -> bool {
        self.turn.as_ref().is_some_and(|turn| turn.look.unseen) && self.goes_on(world, into) != Goes::Stays
    }

    /// What the button of such a page says.
    pub(super) fn turn_verb(&self) -> &'static str {
        if matches!((self.kind, &self.on), (Kind::Existing, On::Project(_))) || self.turn.as_ref().is_some_and(|turn| turn.look.within.is_some()) { "Move to It" } else { "Turn into Project" }
    }

    /// What it says while its computer sees to that.
    pub fn turn_underway(&self) -> &'static str {
        if self.turn_verb() == "Move to It" { "Moving…" } else { "Turning…" }
    }
}
