//! What is done to a workspace once it is there: another name, and its end.
use super::confirm::{Asked, Matter};
use super::*;
use crate::app::{
    projects,
    question::{Question, Tone, Words},
};
use crate::json::Kind;

/// A workspace the user was asked about, with what its computer says of it.
pub(super) struct Deletion {
    connection: Connection,
    id: String,
    name: String,
    folder: String,
    /// The computer proves by this that nothing changed since.
    key: Option<String>,
    /// An earlier Moonship deletes nothing: it lets go of a row that has no
    /// Terminal any more.
    older: bool,
    looking: Option<mpsc::Receiver<Result<Plan, String>>>,
}

/// One that is being deleted.
struct Leaving {
    connection: Connection,
    id: String,
    name: String,
    folder: String,
    answer: mpsc::Receiver<Result<(), String>>,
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
    terminals: usize,
    uncommitted: u32,
    branch: String,
    commits: u32,
    lost: Vec<String>,
    more: u32,
    /// actions: the project's actions that run before it is deleted.
    runs: Vec<String>,
}

impl Plan {
    fn read(body: &str) -> Option<Self> {
        let value = projects::read(body)?;
        let number = |key: &str| projects::number(body, value.get(key)?);
        let names = projects::array(&value, "lost")?;
        Some(Self {
            key: projects::text(&value, "key")?,
            fate: projects::text(&value, "folder")?,
            terminals: match &value.get("terminals")?.kind {
                Kind::Array(all) => all.len(),
                _ => return None,
            },
            uncommitted: number("uncommitted")?,
            branch: projects::text(&value, "branch")?,
            commits: number("commits")?,
            lost: names.iter().map(|name| Some(crate::app::text_field::visible(name.as_str()?))).collect::<Option<_>>()?,
            more: number("more")?,
            runs: projects::array(&value, "runs").map(|names| names.iter().filter_map(|n| Some(crate::app::text_field::visible(n.as_str()?))).take(5).collect()).unwrap_or_default(),
        })
    }

    /// In the order of what matters: what is lost, what still works there,
    /// and then what becomes of the rest.
    fn lines(&self, working: &[String], unsaved: usize) -> Vec<(Tone, String)> {
        let many = |n: usize, one: &str, more: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {more}") };
        let mut lines = Vec::new();
        if !self.lost.is_empty() {
            let shown = self.lost.iter().take(4).map(String::as_str).collect::<Vec<_>>().join(", ");
            let rest = self.lost.len().saturating_sub(4) + self.more as usize;
            let rest = if rest > 0 { format!(" and {rest} more") } else { String::new() };
            lines.push((Tone::Lost, format!("Lost for good, as Git ignores them: {shown}{rest}.")));
        }
        if unsaved > 0 {
            lines.push((Tone::Lost, format!("{} with changes you did not save.", many(unsaved, "open file", "open files"))));
        }
        match working {
            [] => {}
            [one] => lines.push((Tone::Busy, format!("{one} is still working there."))),
            many => lines.push((Tone::Busy, format!("{} agents are still working there.", many.len()))),
        }
        match &self.runs[..] {
            [] => {}
            [one] => lines.push((Tone::Busy, format!("{one} runs first: if it fails, nothing is deleted."))),
            [first @ .., last] => lines.push((Tone::Busy, format!("{} and {last} run first: if one fails, nothing is deleted.", first.join(", ")))),
        }
        lines.push((Tone::Plain, match self.fate.as_str() {
            "deleted" if self.branch.is_empty() => "Its folder goes.".into(),
            "deleted" if self.commits > 0 => {
                format!("Its folder goes. The branch {} stays: {} nowhere else.", self.branch, if self.commits == 1 { "1 commit is".into() } else { format!("{} commits are", self.commits) })
            }
            "deleted" => "Its folder and its branch go.".into(),
            "missing" => "Its folder is gone already.".into(),
            "shared" => "The folder stays: another workspace uses it.".into(),
            _ => "The folder and everything in it stay where they are.".into(),
        }));
        if self.uncommitted > 0 {
            lines.push((Tone::Plain, format!("{} in Git’s stash.", if self.uncommitted == 1 { "1 uncommitted file is kept".into() } else { format!("{} uncommitted files are kept", self.uncommitted) })));
        }
        if self.terminals > 0 {
            lines.push((Tone::Plain, if self.terminals == 1 { "Its tab closes.".into() } else { format!("Its {} tabs close.", self.terminals) }));
        }
        lines
    }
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

/// Asks a computer on a thread of its own.
fn asked<T: Send + 'static>(view: View, connection: &Connection, args: Vec<String>, read: impl FnOnce(&str) -> Option<T> + Send + 'static) -> mpsc::Receiver<Result<T, String>> {
    let (tx, rx) = mpsc::channel();
    let (route, waker) = (connection.clone(), view.waker());
    let _ = std::thread::Builder::new().name("workspace".into()).spawn(move || {
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        let answer = projects::request(&route, &args)
            .map_err(|reason| if reason == crate::projects::UNKNOWN { projects::older(&route) } else { reason })
            .and_then(|body| read(&body).ok_or_else(|| "Could not confirm what happened. Look at the list before trying again.".to_owned()));
        if tx.send(answer).is_ok() {
            waker.wake();
        }
    });
    rx
}

impl Viewer {
    /// The list has the new name at once. The computer's answer settles it.
    pub(super) fn name_workspace(&mut self, view: View, id: String, name: String) {
        let name = name.trim().to_owned();
        let Some(bar) = &mut self.bar else { return };
        let Some(ws) = bar.projects.workspaces.iter_mut().find(|ws| ws.id == id) else { return };
        if name.is_empty() || ws.name == name {
            return;
        }
        ws.name.clone_from(&name);
        // A temp project a person names has a name to keep from now on.
        ws.named |= ws.temp;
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

    /// Asks what a workspace takes with it, and shows the question at once.
    pub(super) fn delete_workspace(&mut self, view: View, id: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == id) else { return };
        if !bar.projects.ready || self.connection.stale() || bar.leaving.contains(id) {
            return;
        }
        let name = if ws.main() { ws.project.clone() } else { ws.name.clone() };
        // A project goes from Moonship as its page says it (0.31).
        let (title, accept) = if ws.deletable {
            (format!("Delete “{name}”?"), "Delete")
        } else if ws.main() {
            (format!("Remove “{name}” from Moonship?"), "Remove")
        } else {
            (format!("Remove “{name}” from the list?"), "Remove")
        };
        let words = Words { card: "delete card", cancel: "cancel", accept: "confirm" };
        let mut question = Question::new(words, title, vec![(Tone::Plain, "Looking at what is there…".into())], accept);
        question.waits = true;
        let deletion = Deletion {
            connection: self.connection.clone(),
            id: id.to_owned(),
            name,
            folder: ws.folder.clone(),
            key: None,
            older: false,
            looking: Some(asked(view, &self.connection, vec!["delete".into(), id.to_owned()], Plan::read)),
        };
        self.set_aside();
        self.ask(view, Matter::Delete(deletion), question);
        self.place();
    }

    pub(super) fn delete_now(&mut self, view: View, deletion: Deletion) {
        let Deletion { connection, id, name, folder, key, older, .. } = deletion;
        let args = match key {
            Some(key) => vec!["delete".into(), id.clone(), key],
            None if older => vec!["forget".into(), id.clone()],
            // It could not be done before: look again.
            None => return self.delete_workspace(view, &id),
        };
        let answer = asked(view, &connection, args, |_| Some(()));
        if let Some(bar) = self.bar_of(&connection) {
            bar.leaving.insert(id.clone());
        }
        self.upkeep.leaving.push(Leaving { connection, id, name, folder, answer });
        self.list_starts(view);
        self.lay_out_again(view);
    }

    pub(super) fn deleting(&self) -> bool {
        !self.upkeep.leaving.is_empty()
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
        let mut over = Vec::new();
        self.upkeep.leaving.retain_mut(|job| {
            let answer = match job.answer.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(_) => Err("The connection ended before it was done. Look at the list.".to_owned()),
                Ok(answer) => answer,
            };
            over.push((job.connection.clone(), job.id.clone(), job.name.clone(), job.folder.clone(), answer));
            false
        });
        for (route, id, name, folder, answer) in over {
            if let Some(bar) = self.bar_of(&route) {
                bar.leaving.remove(&id);
                bar.projects.refresh();
            }
            match answer {
                Ok(()) => self.forget_documents(&route, &folder),
                Err(reason) if self.connection.same(&route) && !self.tool_in_front() => {
                    let words = Words { card: "delete card", cancel: "cancel", accept: "confirm" };
                    let question = Question::new(words, format!("“{name}” is still there"), vec![(Tone::Busy, reason)], "Refresh");
                    let deletion = Deletion { connection: route, id, name, folder, key: None, older: false, looking: None };
                    self.ask(view, Matter::Delete(deletion), question);
                }
                Err(reason) => {
                    if let Some(bar) = &mut self.bar {
                        bar.word = Some(format!("{name} was not deleted. {reason}"));
                    }
                }
            }
            self.lay_out_again(view);
            view.waker().wake();
        }
    }

    fn look_before_deleting(&mut self, view: View) {
        let Some(Asked { matter: Matter::Delete(deletion), .. }) = &mut self.confirmation else { return };
        let Some(looking) = &deletion.looking else { return };
        let answer = match looking.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Connection lost. Reconnect to this computer.".to_owned()),
            Ok(answer) => answer,
        };
        deletion.looking = None;
        let (id, folder) = (deletion.id.clone(), deletion.folder.clone());
        let mut older = false;
        let lines = match &answer {
            Ok(plan) => {
                let working = self.bar.as_ref().map(|bar| bar.working_in(&id)).unwrap_or_default();
                // A folder that stays keeps its files.
                let unsaved = if plan.fate == "deleted" { self.unsaved_in(&folder) } else { 0 };
                plan.lines(&working, unsaved)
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
        assert_eq!((plan.terminals, plan.commits, plan.lost.len()), (2, 2, 5));
        let lines = plan.lines(&["Codex".into()], 1);
        let says: Vec<_> = lines.iter().map(|(tone, text)| (*tone, text.as_str())).collect();
        assert_eq!(says, [
            (Tone::Lost, "Lost for good, as Git ignores them: .env, a, b, c and 8 more."),
            (Tone::Lost, "1 open file with changes you did not save."),
            (Tone::Busy, "Codex is still working there."),
            (Tone::Plain, "Its folder goes. The branch ms/idle stays: 2 commits are nowhere else."),
            (Tone::Plain, "3 uncommitted files are kept in Git’s stash."),
            (Tone::Plain, "Its 2 tabs close."),
        ]);
        let clean = Plan { fate: "deleted".into(), branch: "ms/idle".into(), terminals: 1, ..Plan::default() };
        assert_eq!(clean.lines(&[], 0), [(Tone::Plain, "Its folder and its branch go.".into()), (Tone::Plain, "Its tab closes.".into())]);
        let own = Plan { fate: "kept".into(), ..Plan::default() };
        assert_eq!(own.lines(&[], 0), [(Tone::Plain, "The folder and everything in it stay where they are.".into())]);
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
