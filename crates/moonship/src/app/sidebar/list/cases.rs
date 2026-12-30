//! What the list shows of each case of docs/cases/list.txt, and what a press
//! on it opens. The tests of the phones read the same file.
use super::drawing::Lead;
use super::tests::listing;
use super::*;
use crate::layout::Layout;
use crate::rows::Wrote;

/// A computer of a case: what it tells, as its own window's list has it.
struct Computer {
    /// What the case calls it, and how it is: here, there, lost or off.
    name: String,
    how: String,
    bar: Bar,
    layout: Layout,
}

impl Computer {
    fn new(name: &str, how: &str) -> Computer {
        Computer { name: name.into(), how: how.into(), bar: listing(&[]), layout: Layout::default() }
    }

    /// Takes in a line that says what is there.
    fn hear(&mut self, now: u64, kind: &str, words: &[&str]) {
        let Computer { bar, layout, .. } = self;
        let id = words[0].parse::<u32>().unwrap_or(0);
        let ago = |word: &str| if word.is_empty() { 0 } else { now - word.parse::<u64>().unwrap() };
        let mut add = |bar: &mut Bar, id: &str, root: &str, project: &str, folder: &str, name: &str, branch: &str, terminals: &str, temp: bool| {
            let terminals: Vec<u32> = terminals.split(',').filter_map(|id| id.parse().ok()).collect();
            for &id in &terminals {
                layout.add(id);
                bar.facts.insert(id, Facts { id, folder: folder.into(), ..Facts::default() });
            }
            bar.projects.workspaces.push(Workspace {
                id: id.into(),
                added: bar.projects.workspaces.len(),
                folder: folder.into(),
                root: root.into(),
                project: project.into(),
                shared_prefix: 0,
                name: name.into(),
                branch: branch.into(),
                git: !branch.is_empty(),
                own: true,
                deletable: !temp && name != project,
                terminals,
                setup: None,
                temp,
                keep_in: None,
                checkout: None,
                named: false,
                repositories: vec![],
            });
        };
        fn row<'a>(bar: &'a mut Bar, id: &str) -> &'a mut Workspace {
            bar.projects.workspaces.iter_mut().find(|ws| ws.id == id).unwrap()
        }
        match (kind, words) {
            ("workspace", &[id, project, name, branch, terminals]) => {
                let root = format!("/code/{project}");
                let folder = if name == project { root.clone() } else { format!("/ws/{id}") };
                add(bar, id, &root, project, &folder, name, branch, terminals, false);
            }
            ("beside", &[id]) => {
                let ws = row(bar, id);
                (ws.folder, ws.own) = (ws.root.clone(), false);
            }
            ("named", &[id]) => row(bar, id).named = true,
            ("temp", &[id, folder, title, terminals]) => add(bar, id, folder, title, folder, title, "", terminals, true),
            ("coming", &[id, name, how, terminal, why]) => {
                let stage = match how {
                    "cloning" => Stage::Cloning,
                    "trust" => Stage::Trust,
                    "stopping" => Stage::Stopping,
                    "failed" => Stage::Failed,
                    _ => panic!("{words:?}"),
                };
                let terminal = terminal.parse().ok();
                terminal.into_iter().for_each(|id| layout.add(id));
                bar.projects.offers.arriving.push(Arriving { id: id.into(), folder: format!("/code/{name}"), title: name.into(), terminal, stage, why: why.into(), words: terminal.is_some(), ..Arriving::default() });
            }
            ("pull", &[id, number]) => {
                let pull = format!(r#"{{"version":1,"pulls":[{{"workspace":"{id}","number":{number},"title":"Draw less","url":"https://github.com/team/orbit/pull/{number}","state":"open","checks":"passing"}}]}}"#);
                bar.pulls.extend(crate::app::pull_marks::parse(&pull).unwrap());
            }
            ("terminal", &[_, program, app, status, message, title, name]) => {
                let facts = bar.facts.entry(id).or_default();
                *facts = Facts { id, program: program.into(), app: app.into(), status: status.into(), message: message.into(), title: title.into(), name: name.into(), ..facts.clone() };
            }
            ("chat", _) => bar.facts.get_mut(&id).unwrap().conversation = true,
            ("sleep", &[_, how, says]) => {
                let facts = bar.facts.get_mut(&id).unwrap();
                facts.sleep = match how {
                    "asleep" => crate::asleep::ASLEEP,
                    "waking" => crate::asleep::WAKING,
                    "not-woken" => crate::asleep::NOT_WOKEN,
                    _ => panic!("{words:?}"),
                };
                facts.sleep_says = says.into();
            }
            ("bell", _) => bar.facts.get_mut(&id).unwrap().inferred = true,
            ("ended", _) => bar.facts.get_mut(&id).unwrap().exited = Some(0),
            // It is among the Terminals of its workspace, as a computer tells it.
            ("helper", &[_, opener]) => {
                let opener = opener.parse().unwrap();
                bar.projects.workspaces.iter_mut().filter(|ws| ws.terminals.contains(&opener)).for_each(|ws| ws.terminals.push(id));
                layout.add_helper(id, opener);
            }
            ("unseen", _) => bar.sidebar.unseen.push(id),
            // The window remembers what it had in front.
            ("front", _) => {
                layout.focus(id).unwrap();
                bar.projects.remember(id);
                bar.focus = Some(id);
            }
            ("since", &[which, seconds]) => match bar.projects.offers.arriving.iter_mut().find(|one| one.id == which) {
                Some(one) => one.since = ago(seconds),
                None => bar.sidebar.since.push((id, ago(seconds))),
            },
            ("wrote", &[which, wrote, looked]) => {
                let listed = bar.projects.workspaces.iter().any(|ws| ws.id == which);
                let (kind, key) = match id {
                    0 if listed => (Of::Workspace, which.to_owned()),
                    0 => (Of::Project, format!("/code/{which}")),
                    _ => (Of::Terminal, which.to_owned()),
                };
                bar.sidebar.wrote.push(Wrote { kind, key, wrote: ago(wrote), looked: ago(looked) });
                bar.sidebar.tells_wrote = true;
            }
            ("touched", &[which, seconds]) => {
                let row = if id == 0 { Row::Workspace(which.into()) } else { Row::Terminal(id) };
                bar.sidebar.list.touched.push((row, ago(seconds)));
            }
            _ => panic!("{kind} {words:?}"),
        }
    }

    /// Its list as it is told once all is known of it.
    fn tells(&mut self) {
        let told = self.layout.sidebar();
        (self.bar.sidebar.rows, self.bar.sidebar.helpers, self.bar.sidebar.focus) = (told.rows, told.helpers, told.focus);
        self.bar.projects.index();
    }

    fn group(&self) -> Group {
        match self.how.as_str() {
            "here" => Group::local(),
            "there" => self.bar.group(&self.name, "online", "Online"),
            "lost" => self.bar.group(&self.name, "retrying", "Retrying…"),
            "off" => self.bar.group(&self.name, "offline", "Offline"),
            how => panic!("{how}"),
        }
    }
}

/// The computer a list knows by a name, as the cases call it.
fn computer(name: &str) -> Option<&str> {
    match name {
        "local" => None,
        HERE => Some("here"),
        name => Some(name),
    }
}

/// How the list is shown, a line for each row as a case has it.
fn rows(bar: &Bar) -> Vec<String> {
    let line = |place: &Place| -> Option<String> {
        let (group, entry) = bar.list.entry(place.kind)?;
        let number = |pull: Option<&crate::app::pull_marks::Mark>| pull.map(|mark| mark.number.to_string()).unwrap_or_default();
        let deep = ((f64::from(place.rect.x) - layout::LEFT) / layout::STEP).to_string();
        let words = match place.kind {
            Kind::Project(at, first) => {
                let says = bar.head_says(at, first);
                let state = says.sign.map_or(if group.lost() { "lost" } else { "" }, |(state, _)| state.word()).to_owned();
                let on = says.computer.and_then(computer).unwrap_or_default().to_owned();
                if entry.coming.is_some() {
                    vec![deep, "coming".into(), entry.heading().into(), state, says.age.into(), bar.list.second(place.kind).unwrap_or_default().into(), on]
                } else {
                    let drawer = bar.drawer_open(&group.name, &entry.root).map_or("", |open| if open { "open" } else { "shut" });
                    let count = says.count.map(|count| count.to_string()).unwrap_or_default();
                    vec![deep, "project".into(), entry.heading().into(), state, says.age.into(), drawer.into(), count, says.branch.unwrap_or_default().into(), number(says.pull), on]
                }
            }
            Kind::Older(..) => vec![deep, "older".into(), bar.older_words(place.kind)],
            Kind::Entry(..) | Kind::Agent(..) | Kind::Helper(..) => {
                let says = bar.row_says(place.kind, false)?;
                let what = match place.kind {
                    Kind::Entry(..) if entry.temp => "folder",
                    Kind::Entry(..) => "task",
                    Kind::Agent(..) => "agent",
                    _ => "helper",
                };
                let state = if group.lost() { "lost" } else { says.state.word() };
                let mark = match says.lead {
                    // By the word it has for itself.
                    Lead::Agent(who, ..) => {
                        let word = crate::agents::Agent::offered(who).map_or(who, |agent| agent.word());
                        format!("{word}{}", if says.apart { "+branch" } else { "" })
                    }
                    Lead::Branch => "branch".into(),
                    Lead::Shell => "shell".into(),
                    Lead::Page => "page".into(),
                };
                vec![deep, what.into(), says.name.into(), state.into(), says.age.into(), says.line.unwrap_or_default().into(), mark, number(says.pull)]
            }
            _ => return None,
        };
        Some(words.into_iter().map(|word| if word.is_empty() { "-".to_owned() } else { word }).collect::<Vec<_>>().join("\t"))
    };
    bar.list.places.iter().filter_map(line).collect()
}

/// What a press on one opens, as the cases say it.
fn opens(bar: &Bar, what: &str, which: &str) -> String {
    let (of, on) = which.split_once('@').unwrap_or((which, "local"));
    let pressed = |place: &&Place| {
        let Some((group, entry)) = bar.list.entry(place.kind) else { return false };
        let project = entry.heading() == of && group.name == on;
        match (what, place.kind) {
            ("project", Kind::Project(..)) => project && entry.coming.is_none(),
            ("coming", Kind::Project(..)) => project && entry.coming.is_some(),
            ("arrow", Kind::Arrow(..)) | ("+", Kind::Add(..)) | ("sign", Kind::Sign(..)) | ("older", Kind::Older(..)) => project,
            ("task", Kind::Entry(..)) => entry.workspace == of && !entry.temp,
            ("folder", Kind::Entry(..)) => entry.workspace == of && entry.temp,
            ("agent", Kind::Agent(_, _, at)) => entry.agents[at].terminal.to_string() == of,
            ("helper", Kind::Helper(_, _, at)) => entry.helpers[at].terminal.to_string() == of,
            _ => false,
        }
    };
    let Some(place) = bar.list.places.iter().find(pressed) else { return "none\t-".into() };
    let Rect { x, y, width, height } = place.rect;
    let lost = bar.list.entry(place.kind).is_some_and(|(group, _)| group.lost());
    let tab = |id: u32| format!("{}\t{id}", if lost { "later" } else { "tab" });
    let project = |computer: &str, root: &str| {
        let name = if root.is_empty() { NO_PROJECT } else { root.trim_start_matches("/code/") };
        if computer == "local" { name.to_owned() } else { format!("{name}@{computer}") }
    };
    match bar.list_action_at(f64::from(x + width / 2), f64::from(y + height / 2)) {
        Some(Action::Project { terminal: Some(id), .. } | Action::Open { terminal: Some(id), .. } | Action::Agent { terminal: id, .. } | Action::Helper { terminal: id, .. }) => tab(id),
        Some(Action::Project { computer, project: root, terminal: None } | Action::Add { computer, project: root }) => format!("page\t{}", project(&computer, &root)),
        Some(Action::Temp(computer)) => format!("page\t{}", project(&computer, "")),
        // Nothing of it is open: the page, at its folder.
        Some(Action::Open { workspace, terminal: None, .. }) => format!("folder\t{workspace}"),
        Some(Action::Fold { computer, project: root }) => {
            let how = if bar.drawer_open(&computer, &root) == Some(true) { "shut" } else { "open" };
            format!("{how}\t{}", project(&computer, &root))
        }
        Some(Action::Older { computer, project: root }) => format!("more\t{}", project(&computer, &root)),
        Some(Action::Coming { id, .. }) => {
            let one = bar.projects.offers.arrives(&id).unwrap();
            format!("{}\t{}", if one.stage == Stage::Failed { "back" } else { "page" }, one.title)
        }
        other => format!("{other:?}"),
    }
}

/// The rows and the presses a case says, and those that are.
fn case(lines: &[&str]) -> (Vec<String>, Vec<String>) {
    let now = crate::core::seconds();
    let mut computers = vec![Computer::new("local", "here")];
    let (mut said, mut presses, mut shut) = (vec![], vec![], vec![]);
    for line in lines {
        let (kind, rest) = line.split_once('\t').unwrap();
        let words: Vec<&str> = rest.split('\t').map(|word| if word == "-" { "" } else { word }).collect();
        match (kind, &words[..]) {
            ("computer", &[_, "here"]) => {}
            ("computer", &[name, how]) => computers.push(Computer::new(name, how)),
            ("shut", &[project]) => shut.push(project.to_owned()),
            ("row", _) => said.push(rest.to_owned()),
            ("press", &[what, which, ..]) => presses.push((what, which, rest)),
            _ => computers.last_mut().unwrap().hear(now, kind, &words),
        }
    }
    computers.iter_mut().for_each(Computer::tells);
    let groups: Vec<Group> = computers.iter().map(Computer::group).collect();
    let mut bar = computers.swap_remove(0).bar;
    let take = |bar: &mut Bar| {
        bar.lay_out((1280, 1200), 1.);
        bar.groups_changed("local", groups.clone());
    };
    take(&mut bar);
    for project in shut {
        bar.turn_drawer("local", &format!("/code/{project}"));
        take(&mut bar);
    }
    let mut is = rows(&bar);
    for (what, which, press) in presses {
        said.push(press.to_owned());
        is.push(format!("{what}\t{which}\t{}", opens(&bar, what, which)));
    }
    (said, is)
}

#[test]
fn the_list_shows_what_the_cases_say() {
    let file = include_str!("../../../../../../docs/cases/list.txt");
    let lines: Vec<&str> = file.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).collect();
    let cases: Vec<_> = lines.split(|line| line.starts_with("case\t")).skip(1).collect();
    let names = lines.iter().filter_map(|line| line.strip_prefix("case\t"));
    assert!(cases.len() > 5);
    let mut wrong = String::new();
    for (name, case_lines) in names.zip(cases) {
        let (said, is) = case(case_lines);
        if said != is {
            let _ = write!(wrong, "\n{name}\n  said\n    {}\n  is\n    {}\n", said.join("\n    "), is.join("\n    "));
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}
