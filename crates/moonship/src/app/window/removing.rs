//! A project leaves Moonship, asked and done in one way wherever that is
//! asked for: in the list or on its page. Its tabs close, its rows leave the
//! list and what was set for it is forgotten, all at once; the question names
//! them, as its computer tells them. Nothing on the disk changes.
use super::confirm::{Asked, Matter};
use super::upkeep::{Leaving, Look, asked, away, short, still_working, unsaved_files, unsent_words};
use super::*;
use crate::app::{
    projects,
    question::{Question, Tone, Words},
    talk::{self, Written},
    text_field::visible,
};
use crate::projects::leaving::CHANGED;

const WORDS: Words = Words { card: "remove-project card", cancel: "cancel", accept: "remove" };

/// A project the user was asked about.
pub(super) struct Removal {
    connection: Connection,
    root: String,
    name: String,
    look: Look<Plan>,
    /// What goes, once its computer told it: until then nothing can.
    plan: Option<Plan>,
    /// It was not as the user had seen it, and is asked about anew.
    again: bool,
    /// The user was told that what is written in its chats is lost.
    lost: bool,
    /// How many files are not saved in windows of its own, as they were told.
    elsewhere: usize,
}

/// What goes with a project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Plan {
    /// The computer proves by this that nothing changed since. An earlier
    /// one gives none, and takes a project out only once its tabs are closed.
    key: Option<String>,
    /// Its rows in the list, its own folder's first, and its Terminals.
    rows: Vec<String>,
    terminals: Vec<u32>,
    /// What was set for it, as its page calls it.
    settings: Vec<String>,
}

impl Plan {
    fn read(body: &str) -> Option<Self> {
        let value = projects::read(body)?;
        let words = |key: &str| projects::array(&value, key)?.iter().map(|word| word.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>();
        let variables = value.get("variables").and_then(|v| projects::number(body, v)).unwrap_or(0);
        let called = |word: String| match word.as_str() {
            "new-work" => Some("New Work".to_owned()),
            "copied" => Some("Copied Files".to_owned()),
            "variables" => Some(if variables == 1 { "1 variable".to_owned() } else { format!("{variables} variables") }),
            "cleanup" => Some("Cleanup".to_owned()),
            "name-and-mark" => Some("Name and Mark".to_owned()),
            // Of a later Moonship.
            _ => None,
        };
        Some(Self {
            key: Some(projects::text(&value, "key")?),
            rows: words("workspaces")?,
            terminals: projects::array(&value, "terminals")?.iter().map(|id| projects::number(body, id)).collect::<Option<_>>()?,
            settings: words("settings")?.into_iter().filter_map(called).collect(),
        })
    }

    /// Whether its computer does it as it is.
    fn may_go(&self) -> bool {
        self.key.is_some() || self.terminals.is_empty()
    }
}

/// What the window knows by name of what goes.
#[derive(Default)]
struct Known {
    rows: Vec<String>,
    tabs: Vec<String>,
    working: Vec<String>,
    unsaved: usize,
    /// How many folders its rows have.
    folders: usize,
}

/// In the order of what matters: what is lost, what still works there, and
/// then what goes and what stays.
fn lines(plan: &Plan, known: &Known, unsent: Option<(Tone, String)>, computer: &str) -> Vec<(Tone, String)> {
    let tabs = &known.tabs;
    if !plan.may_go() {
        let close = if tabs.len() == 1 { "its tab".to_owned() } else { format!("its {} tabs", tabs.len()) };
        return vec![(Tone::Busy, format!("Close {close} first, or update Moonship on {computer}."))];
    }
    let mut lines: Vec<_> = unsaved_files(known.unsaved).into_iter().chain(still_working(&known.working)).collect();
    if !tabs.is_empty() {
        lines.push((Tone::Plain, format!("{}: {}.", if tabs.len() == 1 { "Its tab closes".to_owned() } else { format!("{} tabs close", tabs.len()) }, named(tabs))));
    }
    lines.extend(unsent);
    lines.push((Tone::Plain, match &known.rows[..] {
        [] | [_] => "Its row leaves the list.".to_owned(),
        rows => format!("{} rows leave the list: {}.", rows.len(), named(rows)),
    }));
    if !plan.settings.is_empty() {
        lines.push((Tone::Plain, format!("Its settings here go: {}.", plan.settings.join(", "))));
    } else if plan.key.is_none() {
        lines.push((Tone::Plain, "Its settings here go.".to_owned()));
    }
    lines.push((Tone::Plain, if known.folders > 1 { "Its folders and everything in them stay where they are." } else { "The folder and everything in it stay where they are." }.to_owned()));
    lines
}

/// Names in a sentence, four of them at most.
fn named(names: &[String]) -> String {
    let shown: Vec<String> = names.iter().take(4).map(|name| short(name)).collect();
    match (names.len() - shown.len(), &shown[..]) {
        (0, [first @ .., last]) if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        (0, _) => shown.concat(),
        (more, _) => format!("{} and {more} more", shown.join(", ")),
    }
}

/// Takes it out: in one request, or as an earlier computer does it.
fn take_out(route: &Connection, root: &str, plan: &Plan) -> Result<(), String> {
    let ask = |args: &[&str]| projects::request(route, args).map(drop);
    match &plan.key {
        Some(key) => ask(&["remove", root, key]),
        None => match ask(&["remove", root]) {
            // The earliest keep nothing of a project but its rows.
            Err(why) if why == crate::projects::UNKNOWN => plan.rows.iter().rev().try_for_each(|id| ask(&["forget", id])),
            done => done,
        },
    }
}

impl Viewer {
    /// Remove from Moonship…: asks its computer what goes with a project,
    /// and shows the question at once. The main window does, which has all
    /// projects: this one's, and its workspaces, can each have a window of
    /// their own, and those close with them.
    pub(super) fn remove_project(&mut self, view: View, connection: &Connection, root: &str) {
        if self.main() {
            return self.ask_to_remove(view, connection, root, false);
        }
        let root = root.to_owned();
        self.have_main(view, true, move |main, view| {
            let route = main.connection.clone();
            main.ask_to_remove(view, &route, &root, false);
        });
    }

    fn ask_to_remove(&mut self, view: View, connection: &Connection, root: &str, again: bool) {
        // Its computer counts what was closed until that has ended.
        self.end_held(view);
        let row = self.bar_at(connection).and_then(|bar| {
            let rows = || bar.projects.saved().filter(|ws| ws.root == root);
            Some((rows().next()?.project.clone(), rows().any(|ws| bar.leaving.contains(&ws.id))))
        });
        if matches!(row, Some((_, true))) {
            return;
        }
        let name = row.map_or_else(|| folder_name(root), |(name, _)| name);
        let mut question = Question::new(WORDS, format!("Remove “{}” from Moonship?", visible(&name)), vec![(Tone::Plain, "Looking at what goes…".into())], "Remove");
        question.waits = true;
        // Return alone removes nothing.
        question.hesitate();
        let removal = Removal { connection: connection.clone(), root: root.to_owned(), name, look: Look::Wanted, plan: None, again, lost: false, elsewhere: 0 };
        self.set_aside();
        self.ask(view, Matter::RemoveProject(removal), question);
        self.place();
        self.look_before_removing(view);
    }

    pub(super) fn look_before_removing(&mut self, view: View) {
        let may = self.closings_over();
        let Some(Asked { matter: Matter::RemoveProject(removal), .. }) = &mut self.confirmation else { return };
        let (route, root, again) = (removal.connection.clone(), removal.root.clone(), removal.again);
        let args = vec!["remove".into(), root.clone(), "--look".into()];
        let Some(answer) = removal.look.answer(may, || asked(view, &route, args, Plan::read)) else { return };
        let answer = match answer {
            Err(reason) if reason == projects::older(&route) => Ok(self.plan_of_earlier(&route, &root)),
            answer => answer,
        };
        let (mut lines, plan) = match answer {
            Ok(plan) => (self.lines_of(&route, &root, &plan), Some(plan).filter(Plan::may_go)),
            Err(reason) => (vec![(Tone::Busy, reason)], None),
        };
        if again && plan.is_some() {
            lines.insert(0, (Tone::Busy, "It changed meanwhile: look again at what goes.".into()));
        }
        if let Some(Asked { matter: Matter::RemoveProject(removal), question }) = &mut self.confirmation {
            (question.lines, question.waits) = (lines, plan.is_none());
            question.hesitate();
            removal.plan = plan;
            removal.elsewhere = windows::unsaved_of(route.name(), &root);
        }
        view.request_frame();
    }

    /// What goes with a project of a computer that knows of no look, as its
    /// list has it.
    fn plan_of_earlier(&self, route: &Connection, root: &str) -> Plan {
        let Some(bar) = self.bar_at(route) else { return Plan::default() };
        let mut rows: Vec<_> = bar.projects.saved().filter(|ws| ws.root == root).collect();
        rows.sort_by_key(|ws| !ws.main());
        Plan {
            terminals: rows.iter().flat_map(|ws| bar.open_in(ws)).filter(|&id| bar.has_terminal(id)).collect(),
            rows: rows.iter().map(|ws| ws.id.clone()).collect(),
            ..Plan::default()
        }
    }

    fn lines_of(&self, route: &Connection, root: &str, plan: &Plan) -> Vec<(Tone, String)> {
        let tab = |id: &u32| match self.bar_at(route).filter(|bar| bar.has_terminal(*id)) {
            Some(bar) => bar.name(*id).into_owned(),
            None => format!("Terminal {id}"),
        };
        let mut known = Known { tabs: plan.terminals.iter().map(tab).collect(), ..Known::default() };
        let Some(bar) = self.bar_at(route) else { return lines(plan, &known, None, route.name()) };
        let rows: Vec<_> = plan.rows.iter().filter_map(|id| bar.projects.find(id)).collect();
        known.rows = rows.iter().map(|ws| if ws.main() { ws.project.clone() } else { ws.name.clone() }).collect();
        known.working = plan.rows.iter().flat_map(|id| bar.working_in(id)).collect();
        let folders: std::collections::BTreeSet<_> = rows.iter().map(|ws| ws.folder.as_str()).collect();
        known.folders = folders.len();
        let goes = |id: &str| plan.rows.iter().any(|row| row == id);
        known.unsaved = folders.iter().filter(|folder| !self.stays_in(route, folder, goes)).map(|folder| self.unsaved_in(route, folder)).sum::<usize>() + windows::unsaved_of(route.name(), root);
        let unsent = unsent_words(bar, &self.unsent_there(route, root, plan), Some("stays in the project’s drafts for when you add it again"));
        lines(plan, &known, unsent, route.name())
    }

    /// What was written and not sent in the chats that close with a project.
    /// Its drafts are kept by its folder: added again, it has them.
    fn unsent_there(&self, route: &Connection, root: &str, plan: &Plan) -> Vec<Written> {
        self.bar_at(route).map(|bar| self.talks.written(route, bar, &plan.terminals, |_| Some(root.to_owned()))).unwrap_or_default()
    }

    /// The question answered: the project goes.
    pub(super) fn remove_now(&mut self, view: View, removal: Removal, question: Question) {
        let Some(plan) = removal.plan.clone() else { return };
        // The question holds up this window alone.
        if windows::unsaved_of(removal.connection.name(), &removal.root) > removal.elsewhere {
            return self.ask_to_remove(view, &removal.connection, &removal.root, true);
        }
        let mut written = self.unsent_there(&removal.connection, &removal.root, &plan);
        if let Err(why) = talk::put_aside(&mut written)
            && !removal.lost
        {
            let route = removal.connection.clone();
            return self.ask_of_lost(view, &route, Matter::RemoveProject(Removal { lost: true, ..removal }), question, &written, why);
        }
        let Removal { connection, root, name, .. } = removal;
        let row = |id: &String| self.bar_at(&connection)?.projects.find(id).map(|ws| (ws.id.clone(), ws.folder.clone()));
        let rows = plan.rows.iter().filter_map(row).collect();
        if let Some(page) = &mut self.projects_page {
            page.leaves(connection.name(), &root, true);
        }
        let (route, folder) = (connection.clone(), root.clone());
        let answer = away(view, move || take_out(&route, &folder, &plan));
        self.take_leave(view, Leaving { connection, name, rows, project: Some(root), written, answer });
    }

    /// It left, or not: the page that showed it is told, and where it was
    /// not as the user had seen it, it is asked about anew.
    pub(super) fn project_left(&mut self, view: View, route: &Connection, root: &str, name: &str, answer: Result<(), String>) {
        if let Some(page) = &mut self.projects_page {
            match &answer {
                Ok(()) => page.left(route.name(), root),
                Err(_) => page.leaves(route.name(), root, false),
            }
        }
        match answer {
            Ok(()) => {}
            Err(reason) if reason == CHANGED && self.confirmation.is_none() => self.ask_to_remove(view, route, root, true),
            Err(reason) => self.toast_failed(view, format!("{} was not removed. {reason}", visible(name))),
        }
    }
}

/// What a project is called that was given no name.
fn folder_name(root: &str) -> String {
    root.rsplit('/').find(|part| !part.is_empty()).unwrap_or(root).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"version":1,"key":"9f","root":"/w/orbit","workspaces":["7f","a1"],"terminals":[3,5,8],"settings":["new-work","copied","variables","moons","name-and-mark"],"variables":3}"#;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn what_goes_with_a_project_is_named_and_what_stays_comes_last() {
        let plan = Plan::read(ANSWER).unwrap();
        assert_eq!((plan.rows.len(), &plan.terminals[..], plan.key.as_deref()), (2, &[3, 5, 8][..], Some("9f")));
        let known = Known { rows: names(&["orbit", "Fix login"]), tabs: names(&["zsh", "Fix login", "npm run dev"]), working: names(&["Codex"]), unsaved: 1, folders: 2 };
        let says = |plan: &Plan, known: &Known, unsent| lines(plan, known, unsent, "studio");
        let kept = (Tone::Plain, "What you wrote stays.".to_owned());
        assert_eq!(says(&plan, &known, Some(kept.clone())), [
            (Tone::Lost, "1 open file with changes you did not save.".to_owned()),
            (Tone::Busy, "Codex is still working there.".to_owned()),
            (Tone::Plain, "3 tabs close: zsh, Fix login and npm run dev.".to_owned()),
            kept,
            (Tone::Plain, "2 rows leave the list: orbit and Fix login.".to_owned()),
            (Tone::Plain, "Its settings here go: New Work, Copied Files, 3 variables, Name and Mark.".to_owned()),
            (Tone::Plain, "Its folders and everything in them stay where they are.".to_owned()),
        ]);
        // One row with one tab, nothing set.
        let one = Plan { terminals: vec![3], rows: names(&["7f"]), settings: vec![], ..plan };
        let known = Known { rows: names(&["orbit"]), tabs: names(&["zsh"]), folders: 1, ..Known::default() };
        assert_eq!(says(&one, &known, None), [
            (Tone::Plain, "Its tab closes: zsh.".to_owned()),
            (Tone::Plain, "Its row leaves the list.".to_owned()),
            (Tone::Plain, "The folder and everything in it stay where they are.".to_owned()),
        ]);
    }

    #[test]
    fn an_earlier_computer_takes_a_project_out_once_its_tabs_are_closed() {
        let earlier = Plan { rows: names(&["7f"]), ..Plan::default() };
        let known = Known { rows: names(&["orbit"]), folders: 1, ..Known::default() };
        let says = |plan: &Plan, known: &Known| lines(plan, known, None, "studio").into_iter().map(|(_, text)| text).collect::<Vec<_>>();
        assert!(earlier.may_go());
        assert_eq!(says(&earlier, &known), ["Its row leaves the list.", "Its settings here go.", "The folder and everything in it stay where they are."]);
        let open = Plan { terminals: vec![3, 4], ..earlier };
        assert!(!open.may_go());
        assert_eq!(says(&open, &Known { tabs: names(&["zsh", "Codex"]), ..known }), ["Close its 2 tabs first, or update Moonship on studio."]);
    }

    #[test]
    fn many_names_and_long_ones_are_cut_short_in_a_sentence() {
        assert_eq!(named(&names(&["a", "b", "c", "d"])), "a, b, c and d");
        assert_eq!(named(&names(&["a", "b", "c", "d", "e", "f", "g"])), "a, b, c, d and 3 more");
        let long = named(&names(&["Giriş ekranındaki doğrulama hatasını düzelt ve sınamaları ekle"]));
        assert!(long.chars().count() <= 40 && long.starts_with("Giriş ekranındaki") && long.ends_with('…'), "{long}");
    }

    #[test]
    fn an_answer_that_is_not_understood_removes_nothing() {
        for wrong in ["", "{}", r#"{"version":2}"#, &ANSWER.replace("\"key\":\"9f\",", ""), &ANSWER.replace("[3,", "[\"3\",")] {
            assert_eq!(Plan::read(wrong), None, "{wrong}");
        }
    }
}
