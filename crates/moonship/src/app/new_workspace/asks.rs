//! What the page asks computers while it stands on something: what is at the
//! folder that would be made, whether a repository can be read from there,
//! what of a project would stay on another computer, how far a clone is,
//! and what GitHub itself has for some words. Each is asked of one thing,
//! and an answer that comes once something else is chosen is nobody's.
use super::*;
use crate::app::new_work::{
    Apart, Kind, On, find::Within, joined, repository_key,
    told::{Check, Left, Look, Progress, Repositories},
    world::{Computer, Link, World},
};
use crate::projects::address;
use std::time::{Duration, Instant};

/// How long after the last letter a folder is asked about, and GitHub for
/// words; and how often a clone says how far it is.
const CHECK: Duration = Duration::from_millis(300);
const FIND: Duration = Duration::from_millis(400);
const PROGRESS: Duration = Duration::from_secs(1);

/// One question: of what, since when that is what the page stands on and
/// for how long it has to, and the answer on its way. One that was answered,
/// or that nobody could, is not asked again until the page stands on
/// something else in between.
struct Question<Of> {
    of: Of,
    since: Instant,
    wait: Duration,
    answer: Option<mpsc::Receiver<Said>>,
    over: bool,
}

#[derive(Default)]
pub(super) struct Asks {
    check: Option<Question<(String, String)>>,
    look: Option<Question<(String, String)>>,
    left: Option<Question<Apart>>,
    progress: Option<Question<(String, String)>>,
    find: Option<Question<(String, String)>>,
}

/// Asks what is to be known of `of`, once that has stood for `wait`; and what
/// came of it, with what it was asked of.
fn tend<Of: PartialEq + Clone>(slot: &mut Option<Question<Of>>, of: Option<Of>, wait: Duration, waker: Option<&Waker>, ask: impl FnOnce(&Of) -> Option<mpsc::Receiver<Said>>) -> Option<(Of, Said)> {
    let Some(of) = of else {
        *slot = None;
        return None;
    };
    if slot.as_ref().is_none_or(|question| question.of != of) {
        *slot = Some(Question { of, since: Instant::now(), wait, answer: None, over: false });
        if let Some(waker) = waker.filter(|_| !wait.is_zero()) {
            waker.wake_after(wait);
        }
    }
    let question = slot.as_mut()?;
    if question.over {
        return None;
    }
    let Some(answer) = &question.answer else {
        if question.since.elapsed() >= question.wait {
            question.answer = ask(&question.of);
            question.over = question.answer.is_none();
        }
        return None;
    };
    let said = match answer.try_recv() {
        Err(mpsc::TryRecvError::Empty) => return None,
        Err(_) => Err("Cannot reach this computer.".to_owned()),
        Ok(said) => said,
    };
    (question.answer, question.over) = (None, true);
    Some((question.of.clone(), said))
}

impl Asks {
    /// Everything is asked again: the computer is back, or something there
    /// was put right.
    pub fn anew(&mut self) {
        *self = Self::default();
    }
}

/// Asks a computer `args` off the window's thread: the answer comes with a
/// wake.
fn ask_there(there: &Computer<'_>, waker: Option<&Waker>, args: Vec<String>) -> Option<mpsc::Receiver<Said>> {
    let (tx, rx) = mpsc::channel();
    let (route, waker) = (there.route.clone(), waker.cloned());
    let asking = std::thread::Builder::new().name("new-work".into()).spawn(move || {
        if tx.send(projects::request(&route, &args.iter().map(String::as_str).collect::<Vec<_>>())).is_ok()
            && let Some(waker) = waker
        {
            waker.wake();
        }
    });
    asking.is_ok().then_some(rx)
}

/// One that answers what is asked here now.
fn answers<'w, 'a>(world: &'w World<'a>, name: &str) -> Option<&'w Computer<'a>> {
    world.find(name).filter(|there| there.link == Link::There && !there.older())
}

impl NewWorkspace {
    /// Asks what the page has to know of what it stands on now, and takes
    /// what came. Whether something that is said changed.
    pub(super) fn tend_asks(&mut self, world: &World<'_>) -> bool {
        let waker = self.waker.clone();
        let waker = waker.as_ref();
        let at = self.aim.at.clone();
        let words = |all: &[&str]| all.iter().map(|word| (*word).to_owned()).collect::<Vec<String>>();
        let mut changed = false;

        let there = answers(world, &at);
        // Of a folder that is there only what has Git itself is known to be the
        // project it becomes.
        let added = || match (self.aim.kind, &self.aim.on) {
            (Kind::Existing, On::Folder(folder)) if self.aim.note.is_empty() && !there?.found(folder).is_some_and(|found| found.git) => Some(folder.clone()),
            _ => None,
        };
        let folder = there.and_then(|_| self.aim.makes_at(world).or_else(added)).map(|folder| (at.clone(), folder));
        if let Some(((at, _), Ok(body))) = tend(&mut self.asks.check, folder, CHECK, waker, |(_, folder)| ask_there(there?, waker, words(&["check", folder])))
            && let Some(check) = Check::read(&body)
        {
            self.asked.check = Some((at, check));
            changed = true;
        }

        // What a project has is read first: a branch it knows needs no server.
        let repo = self.aim.asks_of(world).filter(|_| self.source.is_none() || matches!(self.known, Known::Read(_)));
        let of = there.zip(repo.as_ref()).map(|(_, repo)| (at.clone(), repository_key(repo)));
        let own = self.aim.clone_in.mine.then(|| self.aim.makes_at(world)).flatten();
        let asks = |_: &(String, String)| {
            let mut args = words(&["look", &repo.as_ref()?.address()]);
            args.extend(own);
            ask_there(there?, waker, args)
        };
        if let Some(((at, key), said)) = tend(&mut self.asks.look, of, Duration::ZERO, waker, asks) {
            // One that could not ask says nothing of the repository: the
            // clone will.
            if let Some(look) = said.ok().and_then(|body| Look::read(&body)) {
                self.take_folder(&look);
                self.aim.leads_to(&look.branch);
                self.take_want();
                // By the name of its branch alone it is still what was asked
                // about: nothing is asked of it again.
                let key = self.aim.asks_of(world).map_or(key, |repo| repository_key(&repo));
                if let Some(question) = &mut self.asks.look {
                    question.of = (at.clone(), key.clone());
                }
                self.asked.look = Some((at, key, look));
                changed = true;
            }
        }

        let apart = self.aim.apart.clone().filter(|apart| self.aim.kind == Kind::Existing && answers(world, &apart.computer).is_some());
        if let Some((apart, Ok(body))) = tend(&mut self.asks.left, apart, Duration::ZERO, waker, |apart| ask_there(answers(world, &apart.computer)?, waker, words(&["left", &apart.root])))
            && let Some(left) = Left::read(&body)
        {
            self.asked.left = Some((apart, left));
            changed = true;
        }

        let coming = match &self.aim.on {
            On::Arriving(id) if self.aim.kind == Kind::Existing => there.filter(|there| there.arrives(id).is_none_or(|one| one.terminal.is_none())).map(|_| (at.clone(), id.clone())),
            _ => None,
        };
        if let Some(((at, id), said)) = tend(&mut self.asks.progress, coming, Duration::ZERO, waker, |(_, id)| ask_there(there?, waker, words(&["coming", id]))) {
            if let Some(progress) = said.ok().and_then(|body| Progress::read(&body)) {
                self.asked.progress = Some((at, id, progress));
                changed = true;
            }
            // Once more in a second, for as long as the page stands on it.
            if let Some(question) = &mut self.asks.progress {
                (question.since, question.wait, question.over) = (Instant::now(), PROGRESS, false);
            }
            if let Some(waker) = waker {
                waker.wake_after(PROGRESS);
            }
        }
        changed | self.tend_find(world, waker)
    }

    /// The computer of the page would put the repository into another folder
    /// than the page thought, as one of its name is there that is in no
    /// list: it goes beside that, under its owner's name.
    fn take_folder(&mut self, look: &Look) {
        let On::Repository(repo) = &self.aim.on else { return };
        if self.aim.clone_in.mine || !look.by_owner || !look.folder.starts_with('/') {
            return;
        }
        let (parent, leaf) = (crate::app::new_work::above(&look.folder).to_owned(), crate::app::new_work::leaf(&look.folder).to_owned());
        let own = leaf == repo.site.name;
        (self.aim.clone_in.parent, self.aim.clone_in.leaf) = (Some(parent), if own { String::new() } else { leaf });
    }

    /// Inside Clone Repository…, GitHub is asked for the words that were
    /// typed: what it has comes under what is there already.
    fn tend_find(&mut self, world: &World<'_>, waker: Option<&Waker>) -> bool {
        let typed = self.finder.as_ref().filter(|finder| finder.within == Within::Repositories).map(|finder| finder.text.value.trim().to_owned());
        let typed = typed.filter(|typed| typed.chars().count() > 1 && address::pasted(typed).is_none());
        let signed = |there: &&Computer<'_>| there.link == Link::There && !there.older() && there.places().is_some_and(|places| places.github.as_deref().is_some_and(|login| !login.is_empty()));
        let there = world.find(&self.aim.at).filter(signed).or_else(|| world.0.iter().find(signed));
        let of = typed.zip(there).map(|(typed, there)| (there.name.to_owned(), typed));
        let asks = |(_, typed): &(String, String)| ask_there(there?, waker, ["repositories", "--find", typed].map(str::to_owned).to_vec());
        let Some(((_, typed), Ok(body))) = tend(&mut self.asks.find, of, FIND, waker, asks) else { return false };
        let Some(found) = Repositories::read(&body) else { return false };
        if let Some(finder) = &mut self.finder {
            finder.found = Some((typed, found.all));
        }
        true
    }
}

impl crate::app::new_work::Repo {
    /// The address its computer is given: as it was written, or that of its
    /// page.
    pub fn address(&self) -> String {
        let typed = self.typed.trim();
        if typed.is_empty() {
            let about = match (&self.site.pull, &self.site.branch) {
                (Some(pull), _) => joined("/pull", &pull.to_string()),
                (None, Some(branch)) => joined("/tree", branch),
                (None, None) => String::new(),
            };
            return format!("https://{}{about}", self.origin());
        }
        if typed.contains("://") || typed.contains("git@") { typed.to_owned() } else { format!("https://{typed}") }
    }
}
