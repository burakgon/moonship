//! The one sentence of the page of a start, and its one next step. In this
//! order: what stops the start; what one has already; what is so of it. Red
//! is only what failed. The button says what it does, and while something is
//! missing what comes before that.
use super::{Aim, Apart, Do, Kind, On, Repo, find::Within, joined, leaf, told::{Check, Left, Look, Progress, Reach, SignIn, Taken}, world::{Computer, Link, Spot, World, amid}};
use crate::app::projects::Stage;

/// What computers answered to what the page asked, each with what it was
/// asked of: said of nothing else.
#[derive(Clone, Debug, Default)]
pub struct Asked {
    /// Of the folder that is to be made, by its computer.
    pub check: Option<(String, Check)>,
    /// Of the repository, by the computer that would clone it and by its key.
    pub look: Option<(String, String, Look)>,
    pub left: Option<(Apart, Left)>,
    /// Of a project on its way, by its computer and its id.
    pub progress: Option<(String, String, Progress)>,
}

impl Asked {
    pub fn check(&self, aim: &Aim, folder: &str) -> Option<&Check> {
        self.check.as_ref().filter(|(at, check)| *at == aim.at && check.folder == folder).map(|(_, check)| check)
    }

    /// Of the repository that is chosen, also while it is on its way.
    pub fn look(&self, aim: &Aim) -> Option<&Look> {
        let repo = match &aim.on {
            On::Repository(repo) => repo,
            On::Arriving(_) => aim.brings.as_ref()?,
            _ => return None,
        };
        self.look.as_ref().filter(|(at, key, _)| *at == aim.at && *key == super::repository_key(repo)).map(|(_, _, look)| look)
    }

    pub fn left(&self, aim: &Aim) -> Option<&Left> {
        self.left.as_ref().filter(|(of, _)| aim.apart.as_ref() == Some(of)).map(|(_, left)| left)
    }

    pub fn progress(&self, aim: &Aim) -> Option<&Progress> {
        let On::Arriving(id) = &aim.on else { return None };
        self.progress.as_ref().filter(|(at, of, _)| *at == aim.at && of == id).map(|(_, _, progress)| progress)
    }
}

/// Who would start, and with what.
#[derive(Clone, Debug, Default)]
pub struct Who {
    pub words: bool,
    /// It opens in a Terminal: a shell, or an agent in its own terminal.
    pub terminal: bool,
    /// No agent at all.
    pub shell: bool,
    /// The agent that was chosen is not on this computer.
    pub lacks: bool,
    /// Where in a project a conversation goes that is turned into one.
    pub into: super::turn::Into,
}

/// A sentence, how far something is, what one can do beside, and the step
/// that comes before a start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Says {
    pub words: String,
    /// Something failed.
    pub bad: bool,
    /// Something is in the way that a person can put right.
    pub warns: bool,
    pub percent: Option<u8>,
    pub links: Vec<(String, Do)>,
    pub next: Option<(String, Do)>,
    /// Where it goes is not said: what was written is no name.
    pub alone: bool,
}

const SWITCH: &str = "Switch to It";
const GONE: &str = "Its folder is not there any more.";

impl Says {
    pub fn plain(words: impl Into<String>) -> Self {
        Self { words: words.into(), ..Self::default() }
    }

    pub fn bad(words: impl Into<String>) -> Self {
        Self { words: words.into(), bad: true, ..Self::default() }
    }

    pub fn warns(words: impl Into<String>) -> Self {
        Self { words: words.into(), warns: true, ..Self::default() }
    }

    /// Whether it says why nothing can start, or how far something is, and
    /// not only what is so.
    pub fn stops(&self) -> bool {
        self.bad || self.warns || self.next.is_some() || self.percent.is_some() || !self.links.is_empty()
    }

    fn link(mut self, words: impl Into<String>, does: Do) -> Self {
        self.links.push((words.into(), does));
        self
    }

    pub fn next(mut self, words: &str, does: Do) -> Self {
        self.next = Some((words.to_owned(), does));
        self
    }

    pub(super) fn alone(mut self) -> Self {
        self.alone = true;
        self
    }
}

/// What a press on what is there already leads to.
fn to(computer: &str, spot: &Spot) -> Do {
    match spot {
        Spot::Project(root) => Do::Project(computer.to_owned(), root.clone()),
        Spot::Folder(folder) => Do::Folder(computer.to_owned(), folder.clone()),
    }
}

/// What is said of a computer whose Moonship does not know this page.
pub fn older(called: &str) -> String {
    format!("{called} has an older Moonship.")
}

/// "~/Developer is made too", of the folders above the one that is made.
fn made_too(there: &Computer<'_>, check: Option<&Check>) -> Option<String> {
    let above = check?.makes.last()?;
    Some(format!("{} is made too.", there.short(above)))
}

impl Aim {
    /// Whether nothing can be done on its computer but what is there.
    fn asks_more(&self, who: &Who) -> bool {
        match (self.kind, &self.on) {
            (Kind::New, _) => true,
            (Kind::NoProject, _) => !who.shell,
            (Kind::Existing, on) => matches!(on, On::Repository(_)),
        }
    }

    pub fn says(&self, world: &World<'_>, asked: &Asked, who: &Who) -> Says {
        let called = world.called(&self.at);
        let chosen = self.kind != Kind::Existing || self.on != On::Nothing;
        let there = world.find(&self.at);
        if self.trying && there.is_none_or(|there| there.link != Link::There) {
            return Says::plain("Connecting… Nothing is sent yet.").next("Connecting…", Do::Wait);
        }
        // It is known why nothing begins there, and that goes on by itself.
        // What is written stays.
        if chosen && let Some(why) = there.and_then(|there| there.route.says_why_not()) {
            return Says::bad(why).next("Waiting…", Do::Wait);
        }
        if chosen && there.is_none_or(Computer::off) {
            if let On::Lost(lost) = &self.on
                && self.kind == Kind::Existing
                && world.find(&lost.computer).is_none_or(Computer::off)
            {
                return self.lost(world, lost);
            }
            return Says::bad("Not connected.").next("Connect", Do::Connect);
        }
        let Some(there) = there else { return Says::plain("").next("Choose a Project", Do::Open(Within::All)) };
        if there.older() && self.asks_more(who) {
            return Says::plain(older(called)).next("Update It", Do::Update);
        }
        if let Some(turn) = &self.turn {
            return self.turn_says(turn, world, there, asked, &who.into);
        }
        match self.kind {
            Kind::New => self.new_says(world, there, asked),
            Kind::NoProject => self.loose_says(there),
            Kind::Existing => self.existing_says(world, there, asked),
        }
    }

    pub(super) fn existing_says(&self, world: &World<'_>, there: &Computer<'_>, asked: &Asked) -> Says {
        match &self.on {
            On::Nothing => {
                let nothing = world.0.iter().all(|computer| computer.projects().next().is_none() && computer.places().is_some_and(|places| places.folders.is_empty()));
                Says::plain(if nothing { format!("Nothing found on {} yet.", amid(&there.called)) } else { String::new() }).next("Choose a Project", Do::Open(Within::All))
            }
            On::Project(root) if there.gone(root) => Says::bad(GONE).next("Find It…", Do::Find),
            On::Project(_) => Says::plain(self.note),
            On::Folder(_) if !self.note.is_empty() => Says::plain(self.note),
            On::Folder(folder) => Says::plain(match asked.check(self, folder).and_then(|check| check.adds.as_ref()) {
                // The work starts in another folder than the one it names.
                Some((root, name)) if there.row(root).is_some() => format!("It is part of {name}, which is in your projects."),
                Some((_, name)) => format!("It is part of {name}, and that is what is added."),
                None => "Not in your projects yet.".to_owned(),
            }),
            On::Arriving(id) => self.arrives(there, id, asked),
            On::Lost(lost) => self.lost(world, lost),
            On::Repository(repo) => self.repository_says(world, there, repo, asked),
        }
    }

    fn arrives(&self, there: &Computer<'_>, id: &str, asked: &Asked) -> Says {
        let Some(one) = there.arrives(id) else { return Says::plain("") };
        if one.terminal.is_some() {
            // It is there, and its chat asks before anything runs in it.
            let words = if one.stage == Stage::Trust { "Do you trust this folder?".to_owned() } else { format!("{} is still being cloned.", one.title) };
            return Says::plain(words).next("Go to It", Do::GoTo(id.to_owned()));
        }
        let progress = asked.progress(self);
        match one.stage {
            Stage::Stopping => Says::plain("Stopping…").next("Stopping…", Do::Wait),
            Stage::Failed => Says::bad(failed(&one.why)).link("Details", Do::Details),
            _ => match progress.filter(|progress| !progress.waits.is_empty()) {
                // One number for the whole, and none while nothing comes.
                Some(progress) => Says::plain(format!("Waiting for {}…", progress.waits)).link("Stop", Do::Stop),
                None => Says { percent: Some(progress.and_then(|progress| progress.percent).unwrap_or(0)), ..Says::plain("Cloning…") }.link("Stop", Do::Stop),
            },
        }
    }

    fn lost(&self, world: &World<'_>, lost: &super::Lost) -> Says {
        let says = if world.find(&lost.computer).is_none_or(Computer::off) {
            Says::plain(format!("{} is not connected, and {} has no address to clone from.", world.called(&lost.computer), lost.name))
        } else {
            let says = Says::plain("Not found there, and it has no address to clone from.");
            if lost.git { says.link("Publish It…", Do::Publish) } else { says }
        };
        says.next("Find Folder…", Do::ItIsThere)
    }

    fn repository_says(&self, world: &World<'_>, there: &Computer<'_>, repo: &Repo, asked: &Asked) -> Says {
        let whose = repo.whose();
        if let Some(failed) = &self.failed {
            let says = Says::bad(&failed.why);
            return if failed.detail.is_empty() { says } else { says.link("Details", Do::Details) };
        }
        let look = asked.look(self);
        if let Some(look) = look {
            match look.reach {
                Reach::Refused => {
                    // Nobody signs in there without GitHub's own program.
                    let program = there.needs_gh().filter(|_| look.sign_in == SignIn::GitHub);
                    let more = program.as_ref().map(|says| format!(" {says}")).unwrap_or_default();
                    let says = Says::bad(format!("{} can’t read {whose}.{more}", there.called));
                    let says = if look.why.is_empty() { says } else { says.link("Details", Do::Details) };
                    return match look.sign_in {
                        SignIn::GitHub if program.is_none() => says.next("Sign In There…", Do::SignIn),
                        _ => says.next("Try Again", Do::LookAgain),
                    };
                }
                Reach::NoGit => {
                    let says = Says::plain(format!("{} has no Git, which clones it.", there.called));
                    let known = there.places().is_none_or(|places| !places.install.is_empty());
                    return if known { says.next("Install Git…", Do::InstallGit) } else { says.next("Try Again", Do::LookAgain) };
                }
                Reach::Open | Reach::Silent | Reach::Empty => {}
            }
        }
        if !self.clone_in.mine
            && let Some(have) = there.have(&repo.origin()).first()
        {
            let words = if world.many() { format!("You have it on {}.", amid(&there.called)) } else { "You have it already.".to_owned() };
            return Says::plain(words).next(SWITCH, Do::Same(self.at.clone(), have.clone()));
        }
        let folder = self.makes_at(world);
        let check = folder.as_deref().and_then(|folder| asked.check(self, folder));
        if folder.as_deref().is_some_and(|folder| there.taken(folder).is_some()) || check.is_some_and(|check| check.taken != Taken::Nothing) {
            return Says::plain("Another folder has that name.").next("Change the Folder…", Do::Path);
        }
        if let Some(says) = check.and_then(cannot) {
            return says;
        }
        if look.is_some_and(|look| look.reach == Reach::Empty) {
            return Says::plain(format!("From {whose}. Nothing is in it yet."));
        }
        // What only the other computer has stays there.
        if let Some(apart) = &self.apart {
            let of = world.called(&apart.computer);
            if world.find(&apart.computer).is_none_or(Computer::off) {
                return Says::plain(format!("{of} is not connected. What was not pushed from there will be missing."));
            }
            if let Some((left, many)) = asked.left(self).and_then(Left::says) {
                return Says::plain(format!("{left} {} on {}.", if many { "stay" } else { "stays" }, amid(of))).link("It Is There Already…", Do::ItIsThere);
            }
        }
        let says = format!("From {whose}");
        match made_too(there, check) {
            Some(made) => Says::plain(format!("{says}. {made}")),
            None => Says::plain(says),
        }
    }

    fn loose_says(&self, there: &Computer<'_>) -> Says {
        let project = there.taken(&self.folder).filter(|_| !self.folder.is_empty());
        if let Some(Spot::Project(root)) = project {
            let name = there.name_of(&root).unwrap_or_else(|| leaf(&root).to_owned());
            return Says::plain(format!("That is {name}.")).next(SWITCH, Do::Project(self.at.clone(), root));
        }
        Says::plain("Nothing is added to your projects.")
    }

    pub(super) fn new_says(&self, world: &World<'_>, there: &Computer<'_>, asked: &Asked) -> Says {
        let typed = self.name.value.trim();
        // A conversation stays on its computer: nothing is brought for it.
        let stays = self.turn.is_some();
        if !stays && crate::projects::address::pasted(typed).is_some() {
            return Says::plain("That is a repository’s address.").next("Clone It…", Do::CloneNamed).alone();
        }
        if super::an_address(typed) {
            return Says::plain("That is an address, not a name.").next("Name It", Do::Name).alone();
        }
        let git = there.places().is_none_or(|places| places.git);
        let left = self.turn.as_ref().and_then(|turn| turn.left(there));
        let empty = if left.is_none() { ", empty" } else { "" };
        let plain = |inside: &str| if git { format!("A new folder{empty}, with Git{inside}.") } else { format!("A new folder{empty}, without Git{inside}: no branches, no checkpoints.") };
        let made = |made: String| left.iter().fold(made, |made, left| format!("{made} {left}"));
        let Some((parent, own)) = self.slot(world) else {
            // It will do, and where it goes is not told yet: the press waits
            // for that.
            if !stays && self.unplaced(world) {
                return Says::plain(made(plain("")));
            }
            return Says::plain(if typed.is_empty() { made(plain("")) } else { "Name it with a letter or a digit.".to_owned() }).next("Name It", Do::Name);
        };
        let folder = joined(&parent, &own);
        let check = asked.check(self, &folder);
        let spot = there.taken(&folder).or_else(|| match check?.taken {
            Taken::Nothing | Taken::File => None,
            Taken::Project => Some(Spot::Project(folder.clone())),
            Taken::Folder => Some(Spot::Folder(folder.clone())),
        });
        if spot.is_some() || check.is_some_and(|check| check.taken == Taken::File) {
            let says = Says::plain(if world.many() { format!("That name is taken on {}.", amid(&there.called)) } else { "That name is taken.".to_owned() });
            let says = match &spot {
                Some(spot) => says.link(SWITCH, to(&self.at, spot)),
                None => says,
            };
            return says.next("Change the Name", Do::Name);
        }
        if let Some(says) = check.and_then(cannot) {
            return says;
        }
        let another = world.0.iter().filter(|other| !stays && other.name != there.name && !other.off()).find_map(|other| Some((other, other.of_name(typed, &own)?)));
        if let Some((other, spot)) = another {
            let says = Says::plain(format!("{} has one of that name.", other.called)).link(SWITCH, to(other.name, &spot));
            return match other.site_of(spot.folder()) {
                Some(_) => says.link(format!("Clone It to {}", there.called), Do::CloneFrom(other.name.to_owned(), spot.folder().to_owned())),
                None => says,
            };
        }
        let inside = check.map(|check| check.inside.as_str()).filter(|inside| !inside.is_empty()).map(|inside| format!(", inside {inside}"));
        let made = made(plain(&inside.unwrap_or_default()));
        let says = Says::plain(match made_too(there, check) {
            Some(too) => format!("{made} {too}"),
            None => made,
        });
        // Only where the line that brings it is known.
        if git || stays || there.places().is_some_and(|places| places.install.is_empty()) { says } else { says.link("Install Git…", Do::InstallGit) }
    }

    /// What the button does once nothing is missing. Without words it only
    /// makes, brings or adds; with them, or in a Terminal, the start is with
    /// it.
    pub fn verb(&self, who: &Who) -> &'static str {
        if self.turn.is_some() {
            return self.turn_verb();
        }
        let starts = who.words || who.terminal || who.shell;
        match (self.kind, &self.on) {
            (Kind::New, _) => if starts { "Create & Start" } else { "Create" },
            (Kind::Existing, On::Repository(_)) => if starts { "Clone & Start" } else { "Clone" },
            (Kind::Existing, On::Folder(_)) if self.note.is_empty() => if starts { "Add & Start" } else { "Add" },
            _ => "Start",
        }
    }

    /// Whether a press on the button starts somebody.
    pub fn starts(&self, who: &Who) -> bool {
        self.verb(who).ends_with("Start")
    }

    /// The step before a start: that of the sentence, or an agent where the
    /// one that was chosen is not there.
    pub fn next(&self, says: &Says, who: &Who) -> Option<(String, Do)> {
        says.next.clone().or_else(|| (who.lacks && self.starts(who)).then(|| (AGENT.to_owned(), Do::Agent)))
    }
}

/// The step where who was chosen cannot start here.
pub const AGENT: &str = "Choose an Agent…";

/// Where a folder cannot be made, why.
fn cannot(check: &Check) -> Option<Says> {
    (!check.writes).then(|| Says::bad("It cannot be written there.").next("Change the Folder…", Do::Path))
}

/// "Couldn’t clone it: github.com did not answer."
pub fn failed(why: &str) -> String {
    if why.is_empty() { "Couldn’t clone it.".to_owned() } else { format!("Couldn’t clone it: {why}") }
}
