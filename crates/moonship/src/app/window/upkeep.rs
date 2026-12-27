//! What is done to a workspace once it is there: another name, and its end.
use super::confirm::{Asked, Matter};
use super::*;
use crate::app::{
    page::names,
    projects,
    question::{Question, Tone, Words},
    sidebar::Goes,
    talk::{self, Written},
    text_field::visible,
};
use crate::projects::leaving::CHANGED;
use crate::review::workspaces::removal;

/// A workspace the user was asked about, with what its computer says of it.
pub(super) struct Deletion {
    connection: Connection,
    id: String,
    name: String,
    /// Its folders, with those of its repositories.
    folders: Vec<String>,
    /// The computer proves by this that nothing changed since.
    key: Option<String>,
    /// An earlier Moonship deletes nothing: it lets go of a row that has no
    /// Terminal any more.
    older: bool,
    look: Look<Plan>,
    /// Its Terminals, as the computer told them.
    terminals: Vec<u32>,
    /// The user was told that what is written in its chats is lost.
    lost: bool,
}

impl Deletion {
    /// Whether its workspace goes to another window.
    pub(super) fn goes(&self, route: &Connection, goes: &Goes) -> bool {
        self.connection.same(route) && goes.workspace(&self.id)
    }
}

/// What a question asks its computer before it can be answered.
pub(super) enum Look<T> {
    /// Asked once what was closed before has ended, which would be counted
    /// among what is open.
    Wanted,
    Asked(mpsc::Receiver<Result<T, String>>),
    Over,
}

impl<T> Look<T> {
    /// What the computer says, once it does. It is asked when it `may` be.
    pub fn answer(&mut self, may: bool, ask: impl FnOnce() -> mpsc::Receiver<Result<T, String>>) -> Option<Result<T, String>> {
        if may && matches!(self, Look::Wanted) {
            *self = Look::Asked(ask());
        }
        let Look::Asked(looking) = self else { return None };
        let answer = match looking.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err("Connection lost. Reconnect to this computer.".to_owned()),
            Ok(answer) => answer,
        };
        *self = Look::Over;
        Some(answer)
    }
}

/// A workspace that is being deleted, or a project that is being removed.
pub(super) struct Leaving {
    pub connection: Connection,
    pub name: String,
    /// Its rows in the list, each with its folders.
    pub rows: Vec<(String, Vec<String>)>,
    /// The project, by its folder.
    pub project: Option<String>,
    /// What was written in its chats and not sent, put aside.
    pub written: Vec<Written>,
    pub answer: mpsc::Receiver<Result<(), String>>,
}

#[derive(Default)]
pub(super) struct Upkeep {
    leaving: Vec<Leaving>,
    naming: Vec<(Connection, mpsc::Receiver<Result<(), String>>)>,
}

/// What goes and what stays, as the computer tells it.
#[derive(Debug, Default, PartialEq, Eq)]
struct Plan {
    key: String,
    fate: String,
    terminals: Vec<u32>,
    uncommitted: u32,
    branch: String,
    commits: u32,
    lost: Vec<String>,
    more: u32,
    /// actions: the project's actions that run before it is deleted.
    runs: Vec<String>,
    /// Its repositories, of a project that has several, in their order.
    parts: Vec<Part>,
    /// What was made or changed beside those in its folder.
    loose: Vec<String>,
}

/// What goes of one of its repositories.
#[derive(Debug, Default, PartialEq, Eq)]
struct Part {
    id: String,
    name: String,
    uncommitted: u32,
    branch: String,
    commits: u32,
    lost: Vec<String>,
    more: u32,
}

/// How many lost files are named.
const LOST: usize = 4;

/// The files at stake, by those that are named of so many.
fn some(shown: &[String], all: usize) -> String {
    let rest = all.saturating_sub(shown.len());
    let rest = if rest > 0 { format!(" and {rest} more") } else { String::new() };
    format!("{}{rest}", shown.join(", "))
}

fn commits(n: u32) -> String {
    if n == 1 { "1 commit is nowhere else".into() } else { format!("{n} commits are nowhere else") }
}

fn whose(name: &str) -> String {
    format!("{name}{}", if name.ends_with(['s', 'S']) { "’" } else { "’s" })
}

/// Up to three by their names; more are counted.
fn those(names_of: &[String]) -> String {
    if names_of.len() > 3 { format!("{} repositories", names_of.len()) } else { names(names_of) }
}

impl Part {
    fn read(body: &str, value: &crate::json::Value) -> Option<Self> {
        let number = |key: &str| projects::number(body, value.get(key)?);
        Some(Self {
            id: projects::text(value, "id").unwrap_or_default(),
            name: visible(&projects::text(value, "name")?),
            uncommitted: number("uncommitted")?,
            branch: visible(&projects::text(value, "branch")?),
            commits: number("commits")?,
            lost: projects::array(value, "lost")?.iter().map(|name| Some(visible(name.as_str()?))).collect::<Option<_>>()?,
            more: number("more")?,
        })
    }

    /// The files Git ignores that go with several repositories: of each one
    /// before a second of any, by the repository they are in.
    fn all_lost(parts: &[Part]) -> Option<String> {
        let mut shown: Vec<(usize, usize)> = (0..LOST).flat_map(|n| parts.iter().enumerate().filter(move |(_, part)| part.lost.len() > n).map(move |(of, _)| (of, n))).take(LOST).collect();
        shown.sort_unstable();
        let shown: Vec<String> = shown.into_iter().map(|(of, n)| format!("{}/{}", parts[of].name, parts[of].lost[n])).collect();
        (!shown.is_empty()).then(|| some(&shown, parts.iter().map(Part::at_stake).sum()))
    }

    fn at_stake(&self) -> usize {
        self.lost.len() + self.more as usize
    }

    /// What becomes of the folders and the branches of several.
    fn go(parts: &[Part]) -> String {
        let of = |stays: bool| parts.iter().filter(move |part| !part.branch.is_empty() && (part.commits > 0) == stays);
        let (gone, kept): (Vec<&Part>, Vec<&Part>) = (of(false).collect(), of(true).collect());
        let named = |parts: &[&Part]| those(&parts.iter().map(|part| part.name.clone()).collect::<Vec<_>>());
        let all = those(&parts.iter().map(|part| part.name.clone()).collect::<Vec<_>>());
        if let [one] = parts {
            return match &gone[..] {
                [_] => format!("The folder and the branch of {all} go."),
                [] if one.commits > 0 => format!("The folder of {all} goes. Its branch {} stays: {}.", one.branch, commits(one.commits)),
                _ => format!("The folder of {all} goes."),
            };
        }
        if gone.len() == parts.len() {
            return format!("The folders and branches of {all} go.");
        }
        let Some(branch) = gone.iter().chain(&kept).map(|part| &part.branch).next() else { return format!("The folders of {all} go.") };
        // Elsewhere than in their names they are one branch, and said as one.
        let one = gone.iter().chain(&kept).all(|part| part.branch == *branch);
        let count = commits(kept.iter().map(|part| part.commits).sum());
        let goes = match &gone[..] {
            [] => String::new(),
            [part] => format!("{} branch {} goes too", whose(&part.name), part.branch),
            many if one => format!("The branch {branch} goes too in {}", named(many)),
            many => format!("The branches of {} go too", named(many)),
        };
        let stays = match &kept[..] {
            [] => String::new(),
            [part] if goes.is_empty() || !one => format!("{} branch {} stays: {count}", whose(&part.name), part.branch),
            [part] => format!("{} stays: {count}", whose(&part.name)),
            many if one && goes.is_empty() => format!("The branch {branch} stays in {}: {count}", named(many)),
            many if one => format!("it stays in {}: {count}", named(many)),
            many => format!("{} branches of {} stay: {count}", if goes.is_empty() { "The" } else { "the" }, named(many)),
        };
        let between = if goes.is_empty() || stays.is_empty() { "" } else { "; " };
        format!("Their folders go. {goes}{between}{stays}.")
    }

    /// What several keep in Git's stash.
    fn stashed(parts: &[Part]) -> Option<String> {
        let files = |n: u32| if n == 1 { "1 uncommitted file".to_owned() } else { format!("{n} uncommitted files") };
        let with: Vec<&Part> = parts.iter().filter(|part| part.uncommitted > 0).collect();
        let sum: u32 = with.iter().map(|part| part.uncommitted).sum();
        let said = match &with[..] {
            [] => return None,
            [first, rest @ ..] if with.len() <= 3 => {
                let rest = rest.iter().map(|part| format!("{} of {}", part.uncommitted, part.name));
                names(&std::iter::once(format!("{} of {}", files(first.uncommitted), first.name)).chain(rest).collect::<Vec<_>>())
            }
            many => format!("{} of {} repositories", files(sum), many.len()),
        };
        Some(format!("{said} {} kept in Git’s stash.", if sum == 1 { "is" } else { "are" }))
    }
}

impl Plan {
    fn read(body: &str) -> Option<Self> {
        let value = projects::read(body)?;
        let number = |key: &str| projects::number(body, value.get(key)?);
        let names = projects::array(&value, "lost")?;
        Some(Self {
            key: projects::text(&value, "key")?,
            fate: projects::text(&value, "folder")?,
            terminals: projects::array(&value, "terminals")?.iter().map(|id| projects::number(body, id)).collect::<Option<_>>()?,
            uncommitted: number("uncommitted")?,
            branch: projects::text(&value, "branch")?,
            commits: number("commits")?,
            lost: names.iter().map(|name| Some(crate::app::text_field::visible(name.as_str()?))).collect::<Option<_>>()?,
            more: number("more")?,
            runs: projects::array(&value, "runs").map(|names| names.iter().filter_map(|n| Some(crate::app::text_field::visible(n.as_str()?))).take(5).collect()).unwrap_or_default(),
            parts: projects::array(&value, "repositories").unwrap_or_default().iter().map(|part| Part::read(body, part)).collect::<Option<_>>()?,
            loose: projects::array(&value, "loose").unwrap_or_default().iter().map(|name| Some(visible(name.as_str()?))).collect::<Option<_>>()?,
        })
    }

    /// What nobody has any more: what Git ignores, and what was made or
    /// changed beside the repositories, which it knows nothing of.
    fn lost_words(&self) -> Vec<String> {
        let all = self.lost.len() + self.more as usize;
        let ignored = match &self.parts[..] {
            [] if !self.loose.is_empty() => None,
            [] => (all > 0).then(|| some(&self.lost[..self.lost.len().min(LOST)], all)),
            [one] => (one.at_stake() > 0).then(|| some(&one.lost[..one.lost.len().min(LOST)], one.at_stake())),
            parts => Part::all_lost(parts),
        };
        let beside = all.saturating_sub(self.parts.iter().map(Part::at_stake).sum());
        let loose = (!self.loose.is_empty()).then(|| some(&self.loose[..self.loose.len().min(LOST)], beside));
        let whose = if self.parts.len() > 1 { "the repositories" } else { "the repository" };
        let ignored = ignored.map(|files| format!("Lost for good, as Git ignores them: {files}."));
        ignored.into_iter().chain(loose.map(|files| format!("Lost for good, made or changed beside {whose}: {files}."))).collect()
    }

    /// Those of the workspace's repositories that nothing is deleted of, as
    /// their folders are gone, by their names.
    fn gone(&self, all: &[projects::Repository]) -> Vec<String> {
        if self.fate != "deleted" || self.parts.is_empty() {
            return Vec::new();
        }
        all.iter().filter(|one| !self.parts.iter().any(|part| part.id == one.id)).map(|one| visible(&one.name)).collect()
    }

    /// In the order of what matters: what is lost, what still works there,
    /// and then what becomes of the rest. The folders of those `gone` were
    /// taken away before.
    fn lines(&self, working: &[String], unsaved: usize, gone: &[String]) -> Vec<(Tone, String)> {
        let mut lines: Vec<_> = self.lost_words().into_iter().map(|words| (Tone::Lost, words)).collect();
        lines.extend(unsaved_files(unsaved).into_iter().chain(still_working(working)));
        match &self.runs[..] {
            [] => {}
            [one] => lines.push((Tone::Busy, format!("{one} runs first: if it fails, nothing is deleted."))),
            [first @ .., last] => lines.push((Tone::Busy, format!("{} and {last} run first: if one fails, nothing is deleted.", first.join(", ")))),
        }
        lines.push((Tone::Plain, match self.fate.as_str() {
            "deleted" if self.parts.len() > 1 || !gone.is_empty() => Part::go(&self.parts),
            "deleted" if self.branch.is_empty() => "Its folder goes.".into(),
            "deleted" if self.commits > 0 => format!("Its folder goes. The branch {} stays: {}.", self.branch, commits(self.commits)),
            "deleted" => "Its folder and its branch go.".into(),
            "missing" => "Its folder is gone already.".into(),
            "shared" => "The folder stays: another workspace uses it.".into(),
            _ => "The folder and everything in it stay where they are.".into(),
        }));
        match gone {
            [] => {}
            [one] => lines.push((Tone::Plain, format!("{} folder is gone already: nothing of it is deleted.", whose(one)))),
            many => lines.push((Tone::Plain, format!("The folders of {} are gone already: nothing of them is deleted.", those(many)))),
        }
        if self.parts.len() > 1 || !gone.is_empty() {
            lines.extend(Part::stashed(&self.parts).map(|words| (Tone::Plain, words)));
        } else if self.uncommitted > 0 {
            lines.push((Tone::Plain, format!("{} in Git’s stash.", if self.uncommitted == 1 { "1 uncommitted file is kept".into() } else { format!("{} uncommitted files are kept", self.uncommitted) })));
        }
        match self.terminals.len() {
            0 => {}
            1 => lines.push((Tone::Plain, "Its tab closes.".into())),
            n => lines.push((Tone::Plain, format!("Its {n} tabs close."))),
        }
        lines
    }
}

/// The open files of a folder that go with its row.
pub(super) fn unsaved_files(unsaved: usize) -> Option<(Tone, String)> {
    let files = if unsaved == 1 { "1 open file".to_owned() } else { format!("{unsaved} open files") };
    (unsaved > 0).then(|| (Tone::Lost, format!("{files} with changes you did not save.")))
}

pub(super) fn still_working(working: &[String]) -> Option<(Tone, String)> {
    match working {
        [] => None,
        [one] => Some((Tone::Busy, format!("{one} is still working there."))),
        many => Some((Tone::Busy, format!("{} agents are still working there.", many.len()))),
    }
}

/// Where what was written goes in the chats that close and was not sent; or,
/// with none, that it is lost.
pub(super) fn unsent_words(bar: &Bar, written: &[Written], goes: Option<&str>) -> Option<(Tone, String)> {
    let chats = match written {
        [] => return None,
        [one] => format!("“{}”", short(&bar.name(one.terminal()))),
        many => format!("{} chats", many.len()),
    };
    let tone = if goes.is_some() { Tone::Plain } else { Tone::Lost };
    Some((tone, format!("What you wrote in {chats} and did not send {}.", goes.unwrap_or("is lost"))))
}

/// A name in a sentence, which a long one would fill.
pub(super) fn short(name: &str) -> String {
    let name = visible(name);
    if name.chars().count() > 40 { format!("{}…", name.chars().take(39).collect::<String>().trim_end()) } else { name }
}

/// What an earlier Moonship does with a workspace: it lets go of the row and
/// touches nothing else, once no Terminal is open in it.
fn before_0_17(computer: &str, open: usize, branch: bool) -> Vec<(Tone, String)> {
    let stays = if branch { "Its folder and its branch stay where they are." } else { "The folder and everything in it stay where they are." };
    let mut lines = vec![(Tone::Plain, stays.to_owned())];
    if open > 0 {
        let tabs = if open == 1 { "its tab".to_owned() } else { format!("its {open} tabs") };
        lines.insert(0, (Tone::Busy, format!("Close {tabs} first, or update Moonship on {computer}.")));
    } else if branch {
        lines.push((Tone::Plain, format!("Update Moonship on {computer} to delete them too.")));
    }
    lines
}

/// Does what waits for a computer on a thread of its own.
pub(super) fn away<T: Send + 'static>(view: View, work: impl FnOnce() -> Result<T, String> + Send + 'static) -> mpsc::Receiver<Result<T, String>> {
    let (tx, rx) = mpsc::channel();
    let waker = view.waker();
    let _ = std::thread::Builder::new().name("workspace".into()).spawn(move || {
        if tx.send(work()).is_ok() {
            waker.wake();
        }
    });
    rx
}

/// Asks a computer one thing there.
pub(super) fn asked<T: Send + 'static>(view: View, connection: &Connection, args: Vec<String>, read: impl FnOnce(&str) -> Option<T> + Send + 'static) -> mpsc::Receiver<Result<T, String>> {
    let route = connection.clone();
    away(view, move || {
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        projects::request(&route, &args)
            .map_err(|reason| if reason == crate::projects::UNKNOWN { projects::older(&route) } else { reason })
            .and_then(|body| read(&body).ok_or_else(|| "Could not confirm what happened. Look at the list before trying again.".to_owned()))
    })
}

impl Viewer {
    /// The list has the new name at once. The computer's answer settles it.
    pub(super) fn name_workspace(&mut self, view: View, id: String, name: String) {
        let name = name.trim().to_owned();
        let Some(bar) = &mut self.bar else { return };
        let Some(ws) = bar.projects.workspaces.iter_mut().find(|ws| ws.id == id) else { return };
        // The very words it was begun with may be the name they want.
        if name.is_empty() || ws.name == name && ws.named {
            return;
        }
        ws.name.clone_from(&name);
        // From now on it goes by that, whatever its conversation is called.
        ws.named = true;
        bar.lay_out(self.size, self.glyphs.scale);
        self.upkeep.naming.push((self.connection.clone(), asked(view, &self.connection, vec!["rename".into(), id, name], |_| Some(()))));
    }

    /// Keep as Project, or as a workspace of the project its folder is in:
    /// the computer in front saves a temp project with its Terminals. The
    /// list is asked again when it answers, and what it refuses is said in
    /// the line over the list's foot, as for a name.
    pub(super) fn keep_temp(&mut self, view: View, id: String) {
        // A name a person gave it becomes the project's, where the project
        // is its folder: a project goes by the name its settings give it.
        let named = self
            .bar
            .as_ref()
            .and_then(|bar| bar.projects.workspaces.iter().find(|ws| ws.temp && ws.id == id))
            .filter(|ws| ws.named && ws.keep_in.is_none() && ws.root == ws.folder)
            .map(|ws| (ws.root.clone(), ws.name.clone()));
        let (tx, rx) = mpsc::channel();
        let (route, waker) = (self.connection.clone(), view.waker());
        let _ = std::thread::Builder::new().name("workspace".into()).spawn(move || {
            let kept = projects::request(&route, &["keep", &id]).map_err(|reason| if reason == crate::projects::UNKNOWN { projects::older(&route) } else { reason });
            // It is kept either way: a name that could not be given here
            // is given in the project's settings.
            if let (Ok(_), Some((root, name))) = (&kept, &named) {
                let _ = projects::request(&route, &["settings", root, "name", name]);
            }
            if tx.send(kept.map(drop)).is_ok() {
                waker.wake();
            }
        });
        self.upkeep.naming.push((self.connection.clone(), rx));
    }

    /// Asks what a workspace takes with it, and shows the question at once, in
    /// the window that has it: what is open of it there is not saved, or was
    /// written and not sent. A project's own folder goes with the project.
    pub(super) fn delete_workspace(&mut self, view: View, id: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == id) else { return };
        if !bar.projects.ready || self.connection.stale() || bar.leaving.contains(id) {
            return;
        }
        if ws.main() && !ws.deletable {
            let (route, root) = (self.connection.clone(), ws.root.clone());
            return self.remove_project(view, &route, &root);
        }
        let computer = self.connection.name();
        if let Some(there) = self.window_of(computer, id) {
            let (computer, id) = (computer.to_owned(), id.to_owned());
            return self.lead(view, there, &computer, move |there, view| there.delete_workspace(view, &id));
        }
        let name = ws.name.clone();
        let (title, accept) = if ws.deletable { (format!("Delete “{name}”?"), "Delete") } else { (format!("Remove “{name}” from the list?"), "Remove") };
        let words = Words { card: "delete card", cancel: "cancel", accept: "confirm" };
        let mut question = Question::new(words, title, vec![(Tone::Plain, "Looking at what is there…".into())], accept);
        question.waits = true;
        let deletion = Deletion {
            connection: self.connection.clone(),
            id: id.to_owned(),
            name,
            folders: ws.folders().map(str::to_owned).collect(),
            key: None,
            older: false,
            look: Look::Wanted,
            terminals: vec![],
            lost: false,
        };
        self.end_held(view);
        self.set_aside();
        self.ask(view, Matter::Delete(deletion), question);
        self.place();
        self.look_before_deleting(view);
    }

    pub(super) fn delete_now(&mut self, view: View, deletion: Deletion, question: Question) {
        let args = match &deletion.key {
            Some(key) => vec!["delete".into(), deletion.id.clone(), key.clone()],
            None if deletion.older => vec!["forget".into(), deletion.id.clone()],
            // It could not be done before: look again.
            None => return self.delete_workspace(view, &deletion.id),
        };
        let mut written = self.unsent_of(&deletion);
        if let Err(why) = talk::put_aside(&mut written)
            && !deletion.lost
        {
            let route = deletion.connection.clone();
            return self.ask_of_lost(view, &route, Matter::Delete(Deletion { lost: true, ..deletion }), question, &written, why);
        }
        let Deletion { connection, id, name, folders, .. } = deletion;
        let answer = asked(view, &connection, args, |_| Some(()));
        self.take_leave(view, Leaving { connection, name, rows: vec![(id, folders)], project: None, written, answer });
    }

    /// What was written and not sent in the chats of a workspace.
    fn unsent_of(&self, deletion: &Deletion) -> Vec<Written> {
        let Some(bar) = self.bar_at(&deletion.connection) else { return vec![] };
        self.talks.written(&deletion.connection, bar, &deletion.terminals, |id| bar.drafts_go_to(id, &deletion.terminals))
    }

    /// The same question again where what was written in its chats cannot be
    /// put aside: a cost it did not name.
    pub(super) fn ask_of_lost(&mut self, view: View, route: &Connection, matter: Matter, mut question: Question, written: &[Written], why: String) {
        let lost = self.bar_at(route).and_then(|bar| unsent_words(bar, written, None));
        question.lines = lost.into_iter().chain([(Tone::Plain, why)]).collect();
        question.settle();
        self.ask(view, matter, question);
    }

    /// Takes out what of all that is on its way out is in another window from
    /// now on: the answer comes there, and what was written in its chats.
    pub(super) fn leaving_part(&mut self, route: &Connection, goes: &Goes) -> Vec<Leaving> {
        let of = |leaving: &Leaving| {
            leaving.connection.same(route)
                && match &leaving.project {
                    Some(root) => goes.project(root),
                    None => leaving.rows.iter().any(|(id, _)| goes.workspace(id)),
                }
        };
        let part: Vec<Leaving> = self.upkeep.leaving.extract_if(.., |leaving| of(leaving)).collect();
        if let Some(bar) = self.bar_of(route) {
            bar.leaving.retain(|id| !part.iter().any(|leaving| leaving.rows.iter().any(|(row, _)| row == id)));
        }
        part
    }

    /// Its rows are on their way out, until its computer says how it went.
    pub(super) fn take_leave(&mut self, view: View, leaving: Leaving) {
        if let Some(bar) = self.bar_of(&leaving.connection) {
            bar.leaving.extend(leaving.rows.iter().map(|(id, _)| id.clone()));
        }
        self.upkeep.leaving.push(leaving);
        self.list_starts(view);
        self.lay_out_again(view);
    }

    /// What is still on its way out, which quitting would cut short.
    pub(super) fn still_leaving(&self) -> Option<&'static str> {
        let leaving = self.upkeep.leaving.first()?;
        Some(if leaving.project.is_some() { "A project is still being removed." } else { "A workspace is still being deleted." })
    }

    fn lay_out_again(&mut self, view: View) {
        self.update_groups(view);
        if let Some(bar) = &mut self.bar {
            bar.lay_out(self.size, self.glyphs.scale);
        }
        view.request_frame();
    }

    /// Takes what came in from the computers.
    pub(super) fn tend_workspaces(&mut self, view: View) {
        let answered: Vec<_> = {
            let naming = std::mem::take(&mut self.upkeep.naming);
            let (done, still): (Vec<_>, Vec<_>) = naming.into_iter().map(|(route, rx)| (rx.try_recv(), route, rx)).partition(|(answer, ..)| !matches!(answer, Err(mpsc::TryRecvError::Empty)));
            self.upkeep.naming = still.into_iter().map(|(_, route, rx)| (route, rx)).collect();
            done.into_iter().map(|(answer, route, _)| (answer, route)).collect()
        };
        for (answer, route) in answered {
            if let Some(bar) = self.bar_of(&route) {
                bar.projects.refresh();
                if let Ok(Err(reason)) = answer {
                    bar.word = Some(reason);
                }
            }
            view.waker().wake();
        }
        self.look_before_deleting(view);
        self.look_before_removing(view);
        let mut over = Vec::new();
        for leaving in std::mem::take(&mut self.upkeep.leaving) {
            match leaving.answer.try_recv() {
                Err(mpsc::TryRecvError::Empty) => self.upkeep.leaving.push(leaving),
                Err(_) => over.push((leaving, Err("The connection ended before it was done. Look at the list.".to_owned()))),
                Ok(answer) => over.push((leaving, answer)),
            }
        }
        for (Leaving { connection: route, name, rows, project, mut written, .. }, answer) in over {
            if let Some(bar) = self.bar_of(&route) {
                bar.leaving.retain(|id| !rows.iter().any(|(row, _)| row == id));
                bar.projects.refresh();
            }
            if answer.is_ok() {
                self.talks.forget_written(&route, &mut written);
                for (_, folders) in &rows {
                    let gone: Vec<String> = folders.iter().filter(|folder| !self.stays_in(&route, folder, |row| rows.iter().any(|(id, _)| row == id))).cloned().collect();
                    windows::tell_all(|| {
                        let (route, gone) = (route.clone(), gone.clone());
                        windows::Word::Do(Box::new(move |there, _| there.forget_documents(&route, &gone)))
                    });
                }
            } else if matches!(&answer, Err(reason) if [CHANGED, removal::CHANGED].contains(&reason.as_str())) {
                talk::take_back(&mut written);
            }
            // After any other failure its tabs may be gone all the same: what
            // was written there stays in the drafts, as was said.
            match (project, answer) {
                (Some(root), answer) => self.project_left(view, &route, &root, &name, answer),
                (None, Ok(())) => {}
                (None, Err(reason)) if self.connection.same(&route) && !self.tool_in_front() => {
                    let words = Words { card: "delete card", cancel: "cancel", accept: "confirm" };
                    let question = Question::new(words, format!("“{name}” is still there"), vec![(Tone::Busy, reason)], "Refresh");
                    let Some((id, folders)) = rows.into_iter().next() else { continue };
                    let deletion = Deletion { connection: route, id, name, folders, key: None, older: false, look: Look::Over, terminals: vec![], lost: false };
                    self.ask(view, Matter::Delete(deletion), question);
                }
                (None, Err(reason)) => {
                    if let Some(bar) = &mut self.bar {
                        bar.word = Some(format!("{name} was not deleted. {reason}"));
                    }
                }
            }
            self.lay_out_again(view);
            view.waker().wake();
        }
    }

    /// Whether a folder has another row in the list than those that go: what
    /// is open of it stays then.
    pub(super) fn stays_in(&self, route: &Connection, folder: &str, goes: impl Fn(&str) -> bool) -> bool {
        self.bar_at(route).is_some_and(|bar| bar.projects.workspaces.iter().any(|ws| ws.folders().any(|its| its == folder) && !goes(&ws.id)))
    }

    fn look_before_deleting(&mut self, view: View) {
        let may = self.closings_over();
        let Some(Asked { matter: Matter::Delete(deletion), .. }) = &mut self.confirmation else { return };
        let (route, args) = (deletion.connection.clone(), vec!["delete".into(), deletion.id.clone()]);
        let Some(answer) = deletion.look.answer(may, || asked(view, &route, args, Plan::read)) else { return };
        if let Ok(plan) = &answer {
            deletion.terminals.clone_from(&plan.terminals);
        }
        let (id, folders) = (deletion.id.clone(), deletion.folders.clone());
        let mut older = false;
        let lines = match &answer {
            Ok(plan) => {
                let working = self.bar.as_ref().map(|bar| bar.working_in(&id)).unwrap_or_default();
                let gone = self.bar.as_ref().and_then(|bar| bar.projects.find(&id)).map(|ws| plan.gone(&ws.repositories)).unwrap_or_default();
                let mut lines = plan.lines(&working, self.unsaved_in(&route, &folders, |row| row == id), &gone);
                if let (Some(Asked { matter: Matter::Delete(deletion), .. }), Some(bar)) = (&self.confirmation, &self.bar) {
                    lines.extend(unsent_words(bar, &self.unsent_of(deletion), Some("goes to the project’s drafts")));
                }
                lines
            }
            Err(reason) if *reason == projects::older(&deletion.connection) => {
                let computer = deletion.connection.name().to_owned();
                let ws = self.bar.as_ref().and_then(|bar| bar.projects.workspaces.iter().find(|ws| ws.id == id));
                // Its list may still count a tab that has just closed.
                let there = |id: &&u32| self.bar.as_ref().is_some_and(|bar| bar.has_terminal(**id));
                let open = ws.map_or(0, |ws| ws.terminals.iter().filter(there).count());
                older = open == 0;
                before_0_17(&computer, open, ws.is_some_and(projects::Workspace::linked))
            }
            Err(reason) => vec![(Tone::Busy, reason.clone())],
        };
        if let Some(Asked { matter: Matter::Delete(deletion), question }) = &mut self.confirmation {
            deletion.key = answer.ok().map(|plan| plan.key);
            deletion.older = older;
            question.lines = lines;
            question.waits = deletion.key.is_none() && !older;
            question.settle();
        }
        view.request_frame();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"version":1,"key":"ab","workspace":"7f","name":"Idle","folder":"deleted","terminals":[1,4],"uncommitted":3,"branch":"ms/idle","commits":2,"lost":[".env","a","b","c","d"],"more":7}"#;

    #[test]
    fn what_is_lost_comes_first_and_what_is_kept_is_named() {
        let plan = Plan::read(ANSWER).unwrap();
        assert_eq!((&plan.terminals[..], plan.commits, plan.lost.len()), (&[1, 4][..], 2, 5));
        let lines = plan.lines(&["Codex".into()], 1, &[]);
        let says: Vec<_> = lines.iter().map(|(tone, text)| (*tone, text.as_str())).collect();
        assert_eq!(says, [
            (Tone::Lost, "Lost for good, as Git ignores them: .env, a, b, c and 8 more."),
            (Tone::Lost, "1 open file with changes you did not save."),
            (Tone::Busy, "Codex is still working there."),
            (Tone::Plain, "Its folder goes. The branch ms/idle stays: 2 commits are nowhere else."),
            (Tone::Plain, "3 uncommitted files are kept in Git’s stash."),
            (Tone::Plain, "Its 2 tabs close."),
        ]);
        let clean = Plan { fate: "deleted".into(), branch: "ms/idle".into(), terminals: vec![1], ..Plan::default() };
        assert_eq!(clean.lines(&[], 0, &[]), [(Tone::Plain, "Its folder and its branch go.".into()), (Tone::Plain, "Its tab closes.".into())]);
        let own = Plan { fate: "kept".into(), ..Plan::default() };
        assert_eq!(own.lines(&[], 0, &[]), [(Tone::Plain, "The folder and everything in it stay where they are.".into())]);
    }

    /// Of a piece of work in several repositories each line names those it is
    /// about, and all of them are asked about.
    #[test]
    fn of_several_repositories_it_is_said_what_each_loses_and_keeps() {
        let told = Plan::read(projects::told::works("deletion")).unwrap();
        let says = |plan: &Plan| plan.lines(&[], 0, &[]).into_iter().map(|(_, text)| text).collect::<Vec<_>>();
        assert_eq!(says(&told), [
            "Lost for good, as Git ignores them: server/.env.local.",
            "Lost for good, made or changed beside the repositories: notes.md.",
            "Their folders go. The branch ms/fix-login goes too in server and notes; web’s stays: 1 commit is nowhere else.",
            "1 uncommitted file of server is kept in Git’s stash.",
            "Its tab closes.",
        ]);
        let part = |name: &str, commits: u32, uncommitted: u32, lost: &[&str], more: u32| Part { id: name.into(), name: name.into(), branch: "ms/fix".into(), commits, uncommitted, lost: lost.iter().map(|name| (*name).to_owned()).collect(), more };
        let plan = |parts: Vec<Part>| Plan { fate: "deleted".into(), branch: "ms/fix".into(), parts, ..Plan::default() };
        // Each repository has a word before any has a second.
        let all = plan(vec![part("web", 0, 1, &["a", "b", "c", "d", "e"], 2), part("server", 2, 3, &[".env.local"], 0), part("docs", 0, 0, &[], 0)]);
        assert_eq!(says(&all), [
            "Lost for good, as Git ignores them: web/a, web/b, web/c, server/.env.local and 4 more.",
            "Their folders go. The branch ms/fix goes too in web and docs; server’s stays: 2 commits are nowhere else.",
            "1 uncommitted file of web and 3 of server are kept in Git’s stash.",
        ]);
        // Nothing at stake, or everything.
        let go = |all: &[(&str, u32)]| Part::go(&all.iter().map(|(name, commits)| part(name, *commits, 0, &[], 0)).collect::<Vec<_>>());
        assert_eq!(go(&[("web", 0), ("server", 0)]), "The folders and branches of web and server go.");
        assert_eq!(go(&[("web", 0), ("server", 2)]), "Their folders go. web’s branch ms/fix goes too; server’s stays: 2 commits are nowhere else.");
        assert_eq!(go(&[("docs", 0), ("web", 1), ("server", 2)]), "Their folders go. docs’ branch ms/fix goes too; it stays in web and server: 3 commits are nowhere else.");
        assert_eq!(go(&[("web", 1), ("server", 2)]), "Their folders go. The branch ms/fix stays in web and server: 3 commits are nowhere else.");
        assert_eq!(go(&[("a", 0), ("b", 0), ("c", 0), ("d", 0), ("e", 1)]), "Their folders go. The branch ms/fix goes too in 4 repositories; e’s stays: 1 commit is nowhere else.");
        // A branch of another name was checked out in one of them, or none.
        let mut two = vec![part("web", 0, 0, &[], 0), part("server", 2, 0, &[], 0)];
        two[1].branch = "try".into();
        assert_eq!(Part::go(&two), "Their folders go. web’s branch ms/fix goes too; server’s branch try stays: 2 commits are nowhere else.");
        two[0].branch = String::new();
        assert_eq!(Part::go(&two), "Their folders go. server’s branch try stays: 2 commits are nowhere else.");
        two[1].branch = String::new();
        assert_eq!(Part::go(&two), "The folders of web and server go.");
    }

    /// Nothing is deleted of one whose folder was taken away before: the
    /// others go by their names then, also where there is one left.
    #[test]
    fn a_repository_whose_folder_is_gone_is_named_as_one_that_nothing_is_deleted_of() {
        let one = |name: &str| projects::Repository { id: name.into(), name: name.into(), ..projects::Repository::default() };
        let part = |name: &str, commits: u32, uncommitted: u32| Part { id: name.into(), name: name.into(), branch: "ms/fix".into(), commits, uncommitted, ..Part::default() };
        let plan = |parts: Vec<Part>| Plan { fate: "deleted".into(), branch: "ms/fix".into(), uncommitted: parts.iter().map(|part| part.uncommitted).sum(), parts, ..Plan::default() };
        let says = |plan: &Plan, all: &[&str]| {
            let gone = plan.gone(&all.iter().map(|name| one(name)).collect::<Vec<_>>());
            plan.lines(&[], 0, &gone).into_iter().map(|(_, text)| text).collect::<Vec<_>>()
        };
        assert_eq!(says(&plan(vec![part("web", 0, 0)]), &["web", "server"]), ["The folder and the branch of web go.", "server’s folder is gone already: nothing of it is deleted."]);
        assert_eq!(says(&plan(vec![part("web", 2, 1)]), &["server", "web", "docs"]), [
            "The folder of web goes. Its branch ms/fix stays: 2 commits are nowhere else.",
            "The folders of server and docs are gone already: nothing of them is deleted.",
            "1 uncommitted file of web is kept in Git’s stash.",
        ]);
        assert_eq!(says(&plan(vec![part("web", 0, 0), part("server", 0, 0)]), &["web", "server", "docs"])[1], "docs’ folder is gone already: nothing of it is deleted.");
        // All are there: not a word more.
        assert_eq!(says(&plan(vec![part("web", 0, 0), part("server", 0, 0)]), &["web", "server"]), ["The folders and branches of web and server go."]);
    }

    /// One repository alone in a folder of its own is no more than that; what
    /// lies beside it there is named all the same.
    #[test]
    fn one_repository_with_files_beside_it_says_what_is_lost_of_both() {
        let body = r#"{"version":1,"key":"ab","workspace":"7f","name":"Idle","folder":"deleted","terminals":[],"uncommitted":0,"branch":"ms/idle","commits":0,"lost":["api/.env","notes.md","plan.md"],"more":0,"repositories":[{"id":"7f","name":"api","folder":"/w/idle/api","uncommitted":0,"branch":"ms/idle","commits":0,"lost":[".env"],"more":0}],"loose":["notes.md","plan.md"]}"#;
        let says: Vec<_> = Plan::read(body).unwrap().lines(&[], 0, &[]).into_iter().map(|(_, text)| text).collect();
        assert_eq!(says, ["Lost for good, as Git ignores them: .env.", "Lost for good, made or changed beside the repository: notes.md, plan.md.", "Its folder and its branch go."]);
    }

    #[test]
    fn a_computer_before_0_17_lets_go_of_a_row_without_tabs_and_touches_nothing() {
        let says = |open, branch| before_0_17("studio", open, branch).into_iter().map(|(tone, text)| (tone == Tone::Busy, text)).collect::<Vec<_>>();
        let stays = (false, "Its folder and its branch stay where they are.".to_owned());
        assert_eq!(says(0, true), [stays.clone(), (false, "Update Moonship on studio to delete them too.".into())]);
        assert_eq!(says(1, true), [(true, "Close its tab first, or update Moonship on studio.".into()), stays.clone()]);
        assert_eq!(says(3, true)[0].1, "Close its 3 tabs first, or update Moonship on studio.");
        assert_eq!(says(0, false), [(false, "The folder and everything in it stay where they are.".into())]);
    }

    #[test]
    fn an_answer_that_is_not_understood_deletes_nothing() {
        for wrong in ["", "{}", r#"{"version":2}"#, &ANSWER.replace("\"key\":\"ab\",", ""), &ANSWER.replace("\"lost\":[", "\"lost\":[1,")] {
            assert_eq!(Plan::read(wrong), None, "{wrong}");
        }
    }
}
