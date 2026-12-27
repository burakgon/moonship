//! Pictures of the one list of all computers, on a quiet day and on a busy
//! one, all of it made up: four computers, one of which is lost on the way.
//! Made by hand, on a Mac as on Linux, to be looked at.
use super::new_work_pictures::Pictures;
use super::*;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// The agent new work starts with where nobody chose another: it is not said
/// of a row that it is this one.
const USUAL: &str = "claude-code";
const OTHER: &str = "codex";

/// A piece of work in a project's folder: the agent, what goes on, what it
/// says, its conversation's title, and how long ago the person wrote to it.
struct Work(&'static str, &'static str, &'static str, &'static str, u64);

/// A project of a computer: its folder, its branch where it has Git, and what
/// is open in it. One with nothing has a shell, looked at so long ago.
type Projects = &'static [(&'static str, &'static str, &'static [Work], u64)];

/// What an agent's program is here: it says what goes on and what its
/// conversation is called, and goes on at a line typed to it.
fn program(Work(agent, state, word, title, _): &Work) -> String {
    let base64 = |text: &str| {
        let out = Command::new("/bin/sh").args(["-c", "printf %s \"$1\" | base64 | tr -d '\\n'", "sh", text]).output().unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    let says = |state: &str, word: &str| format!(r"printf '\033]7501;state={state}:app={agent}:msg={}\007'", base64(word));
    // An answer comes once the whole computer is filled: what was one before
    // its Core began is no news any more.
    let first = if *state == "done" { format!("{}; until [ -e ../answered ]; do sleep .1; done; {}", says("working", "Reading"), says(state, word)) } else { says(state, word) };
    format!(r"printf '\033]0;{}\007'; {first}; exec cat", title.replace('\'', "’"))
}

/// Opens a tab with an agent in a folder.
fn opened(host: &Client, folder: &str, work: &Work) -> String {
    let out = host.command(&["open", "--tab", "--", "sh", "-c", &program(work)]).current_dir(host.0.join(folder)).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    until(|| host.ok(&["status"]).lines().any(|line| line.starts_with(&format!("{id}\t"))));
    id
}

/// Opens a shell in a folder of its own, without a project, and types an
/// agent there where one is given.
fn without_a_project(host: &Client, folder: &str, work: Option<&Work>) {
    let path = host.0.join(folder);
    std::fs::create_dir(&path).unwrap();
    let made = host.ok(&["projects", "temp", path.to_str().unwrap()]);
    let id = made.split(r#""terminal":"#).nth(1).unwrap().split(',').next().unwrap();
    if let Some(work) = work {
        std::fs::write(path.join("agent"), program(work)).unwrap();
        host.ok(&["write", id, "exec sh ./agent\r"]);
        until(|| host.ok(&["status"]).lines().any(|line| line.starts_with(&format!("{id}\t"))));
    }
}

/// Has a computer have seen the pull request of the branch in a project's
/// folder.
fn a_pull_request(host: &Client, folder: &str, number: u32, checks: &str) {
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).skip(1).find(|row| row.contains(&format!(r#"/{folder}""#))).unwrap();
    let note = host.0.join(format!("state/restore.projects.{}.pull", row.split('"').next().unwrap()));
    let url = format!("https://github.com/team/{folder}/pull/{number}");
    super::mcp_page::private(&note, &format!(r#"{{"version":1,"repo":"team/{folder}","branch":"main","number":{number},"title":"Draw less","url":"{url}","state":"open","checks":"{checks}","seen":1}}"#));
}

/// Fills a computer, each project by when its person last wrote in it.
fn fill(host: &Client, projects: Projects) {
    let mut times = Vec::new();
    for (folder, branch, works, looked) in projects {
        let path = host.0.join(folder);
        std::fs::create_dir_all(&path).unwrap();
        if !branch.is_empty() {
            super::list::git(host, folder, &["init", "-q", "-b", branch]);
            super::list::git(host, folder, &["commit", "-q", "--allow-empty", "-m", "Begun"]);
        }
        if works.is_empty() {
            times.push((terminal_in(host, folder, "Shell"), *looked));
        }
        for work in *works {
            times.push((opened(host, folder, work), work.4));
        }
    }
    wrote_ago(host, &times);
    std::fs::write(host.0.join("answered"), "").unwrap();
}

/// Has the person have written so long ago to each of these Terminals, and
/// last in their workspaces and projects by those. A computer keeps when that
/// was in a file that it reads as it starts: the Core that runs ends, and the
/// next one begins with this.
fn wrote_ago(host: &Client, times: &[(String, u64)]) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let (file, list) = (host.0.join("state/list"), host.ok(&["projects", "list"]));
    let mut of: Vec<(u32, String, u64)> = times.iter().map(|(id, ago)| (1, id.clone(), *ago)).collect();
    let field = |row: &str, name: &str| row.split(&format!(r#""{name}":""#)).nth(1).and_then(|rest| rest.split('"').next()).unwrap_or_default().to_owned();
    for row in list.split(r#"{"id":""#).skip(1) {
        let terminals: Vec<&str> = row.split(r#""terminals":["#).nth(1).and_then(|rest| rest.split(']').next()).unwrap_or_default().split(',').collect();
        let Some(last) = times.iter().filter(|(id, _)| terminals.contains(&id.as_str())).map(|(_, ago)| *ago).min() else { continue };
        of.push((0, row.split('"').next().unwrap().to_owned(), last));
        of.push((2, field(row, "root"), last));
    }
    // It is written a moment after the last of them was opened.
    let record = |kind: u32, key: &str| [&kind.to_le_bytes()[..], &u32::try_from(key.len()).unwrap().to_le_bytes(), key.as_bytes()].concat();
    let find = |bytes: &[u8], record: &[u8]| bytes.windows(record.len()).rposition(|window| window == record);
    until(|| std::fs::read(&file).is_ok_and(|bytes| of.iter().filter(|one| one.0 == 1).all(|(kind, key, _)| find(&bytes, &record(*kind, key)).is_some())));
    let mut bytes = std::fs::read(&file).unwrap();
    for (kind, key, ago) in of {
        let record = record(kind, &key);
        let Some(at) = find(&bytes, &record).map(|at| at + record.len()) else { continue };
        let when = (now - ago).to_le_bytes();
        bytes[at..at + 8].copy_from_slice(&when);
        bytes[at + 8..at + 16].copy_from_slice(&when);
    }
    let core = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap().trim().to_owned();
    std::fs::write(&file, &bytes).unwrap();
    assert!(Command::new("kill").args(["-KILL", &core]).status().unwrap().success());
    until(|| std::fs::read_to_string(host.0.join("r/core.pid")).is_ok_and(|pid| pid.trim() != core) && host.run(&["layout"]).status.success());
}

/// This computer and three others that it is connected to by a stand-in for
/// ssh, each by the name it has here.
struct Computers {
    here: Client,
    there: [(&'static str, Client); 3],
}

impl Computers {
    fn new() -> Self {
        let all = Self { here: Client::new(), there: ["workbench", "attic-expert", "mini"].map(|name| (name, Client::new())) };
        for (name, there) in &all.there {
            Pair::reaches(&all.here, there, "", "");
            std::fs::rename(all.here.0.join("ssh"), all.here.0.join(format!("ssh-{name}"))).unwrap();
        }
        let leads = r#"#!/bin/sh
host=""; seen=""
for a in "$@"; do
  if [ -n "$seen" ] && [ -z "$host" ]; then host="$a"; fi
  [ "$a" = "--" ] && seen=1
done
[ -e "HERE/away-$host" ] && { echo "ssh: connect to host $host port 22: No route to host" >&2; exit 255; }
echo $$ > "HERE/way-$host"
exec "HERE/ssh-$host" "$@"
"#;
        write_lab_program(&all.here.0.join("ssh"), &leads.replace("HERE", &all.here.0.display().to_string()));
        all
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.here.command(args);
        command.env("PATH", format!("{}:/usr/bin:/bin", self.here.0.display()));
        command
    }

    fn connect(&self) {
        for (name, _) in &self.there {
            self.here.ok(&["bridge", "add", name, &format!("dev@{name}")]);
            let out = self.command(&["bridge", "connect", name]).output().unwrap();
            assert!(out.status.success(), "{out:?}");
        }
    }

    /// One goes away on the road, and nobody let go of it.
    fn lose(&self, name: &str) {
        std::fs::write(self.here.0.join(format!("away-{name}")), "").unwrap();
        let way = std::fs::read_to_string(self.here.0.join(format!("way-{name}"))).unwrap();
        assert!(Command::new("kill").args(["-KILL", way.trim()]).status().unwrap().success());
    }

    fn window(&self) -> App {
        let mut app = App::launch(&mut self.command(&["app", "--control"]));
        app.ask("resize 1200 1120");
        app
    }
}

/// How many projects the list has by now, of all computers.
fn projects(app: &mut App) -> usize {
    app.scene().lines().filter(|line| line.starts_with("heading ")).count()
}

/// The list at this width in points, by its edge.
fn wide(app: &mut App, width: i32) {
    let scene = app.scene();
    let [x, y, ..] = rect_of(&scene, "edge sidebar ");
    // Two pixels are a point here, on Linux as on a Mac, and the button ends
    // ten points before each side of the list.
    let by = width * 2 - (rect_of(&scene, "button search ")[2] + 40);
    app.at_once(&[format!("mouse down 0 {} {}", x + 4, y + 500), format!("mouse drag 0 {} {}", x + 4 + by, y + 500), format!("mouse up 0 {} {}", x + 4 + by, y + 500)]);
    app.ask("mouse move 0 2200 1500");
}

/// The list at each width it can have, light and dark.
fn at_each_width(app: &mut App, pictures: &Pictures, name: &str) {
    for width in [240, 344, 400] {
        wide(app, width);
        pictures.take(app, &format!("{name}-{width}"));
    }
    wide(app, 344);
}

/// Pictures of the list on a quiet day, with the pointer on a heading, with
/// one of the computers away, and of what stands without a project.
#[test]
#[ignore = "takes pictures: LIST_PICTURES=FOLDER cargo test --test bridges -- --ignored list_pictures"]
fn pictures_of_a_quiet_day_on_four_computers() {
    let pictures = Pictures::asked("LIST");
    let all = Computers::new();
    fill(&all.here, &[
        ("orbit", "main", &[Work(USUAL, "working", "Reading the drawing", "The sidebar drawn anew", 0), Work(USUAL, "idle", "It is read", "Claude Code · harbour", 9 * HOUR)], 0),
        ("skylark-desktop", "flight-colour", &[Work(USUAL, "working", "Building", "Skylark for the desktop, with the page of its settings", 6 * HOUR), Work(OTHER, "idle", "Done", "Mobil toplantı özeti", 2 * DAY)], 0),
        ("paper-plane-ios", "paid-plan", &[Work(USUAL, "idle", "Done", "The page of the plan", DAY)], 0),
        ("hava-durumu", "main", &[Work(USUAL, "idle", "Done", "Haftalık tahmin", DAY + HOUR)], 0),
        ("tide-tables-for-every-harbour-of-the-coast", "main", &[Work(USUAL, "idle", "Done", "The tables", DAY + 5 * HOUR)], 0),
        ("otter-sketch", "", &[Work(USUAL, "idle", "Done", "One", 2 * DAY), Work(USUAL, "idle", "Done", "Two", 3 * DAY)], 0),
        ("lantern", "main", &[Work(USUAL, "idle", "Done", "The light", 2 * DAY + HOUR)], 0),
        ("moss", "", &[], 3 * DAY),
        ("pebble", "", &[], 5 * DAY),
    ]);
    fill(&all.there[0].1, &[
        ("envelopes", "cloud", &[Work(USUAL, "idle", "Done", "Alan adından yönlendirme", 9 * HOUR + 60), Work(USUAL, "idle", "Done", "Where the mail is kept", 18 * HOUR)], 0),
        ("Toolbox", "main", &[Work(USUAL, "idle", "Done", "The tools", 20 * HOUR)], 0),
        ("lantern", "main", &[Work(USUAL, "idle", "Done", "The light there", 22 * HOUR)], 0),
        ("gladiolus", "main", &[Work(USUAL, "idle", "Done", "The flowers", DAY + 3 * HOUR)], 0),
    ]);
    fill(&all.there[1].1, &[
        ("northwind.example-notes", "main", &[Work(USUAL, "idle", "Done", "The notes", 18 * HOUR + 60)], 0),
        ("lantern", "main", &[Work(USUAL, "idle", "Done", "The light of the attic", DAY + 4 * HOUR)], 0),
    ]);
    fill(&all.there[2].1, &[("OpenSkies", "main", &[Work(USUAL, "idle", "Done", "The skies", 2 * DAY + 2 * HOUR)], 0)]);
    all.connect();
    let mut app = all.window();
    until(|| projects(&mut app) == 16);
    app.back_to("local.orbit");
    see(&mut app, "\npane 1 ");
    at_each_width(&mut app, &pictures, "quiet");
    for (name, on) in [("quiet-on-a-shut-one", "workspace local.hava-durumu"), ("quiet-on-an-open-one", "workspace local.skylark-desktop"), ("quiet-on-another-computers", "workspace workbench.lantern")] {
        let (x, y) = app.center_of(on);
        app.ask(&format!("mouse move 0 {x} {y}"));
        pictures.take(&mut app, name);
    }
    app.ask("mouse move 0 2200 1500");
    all.lose("workbench");
    until(|| app.way("workbench") == "retrying");
    see(&mut app, "\nheading workbench.envelopes ");
    until(|| app.scene().lines().any(|line| line.starts_with("heading workbench.envelopes ") && line.contains(" lost ")));
    at_each_width(&mut app, &pictures, "lost");
    // What a press on one of them says meanwhile, and once it was for nothing.
    app.click("workspace workbench.gladiolus");
    see(&mut app, " Connecting to workbench…\n");
    pictures.take(&mut app, "lost-pressed");
    until(|| app.scene().contains("\nbutton opening-again "));
    pictures.take(&mut app, "lost-not-reached");
}

/// Pictures of a day with much at work: a question, an answer nobody read, a
/// failure, what was left for long, several in one piece of work, and work
/// without a project.
#[test]
#[ignore = "takes pictures: LIST_PICTURES=FOLDER cargo test --test bridges -- --ignored list_pictures"]
fn pictures_of_a_busy_day_on_two_computers() {
    let pictures = Pictures::asked("LIST");
    let all = Computers::new();
    fill(&all.here, &[
        ("orbit", "main", &[
            Work(USUAL, "working", "Reading the drawing", "The sidebar drawn anew", 0),
            Work(OTHER, "blocked:kind=question", "Anahtar bu bilgisayarda mı kalsın?", "Linux paketinin imzası", 60),
            Work(USUAL, "working", "Sending", "A file from the phone", 18 * MINUTE),
            Work(USUAL, "idle", "Done", "The contrast of the themes", 3 * HOUR),
            Work(USUAL, "idle", "Done", "Older one", DAY),
            Work(USUAL, "idle", "Done", "Older two", DAY),
            Work(USUAL, "idle", "Done", "Older three", 2 * DAY),
        ], 0),
        ("open-harbour-iphone", "main", &[Work(USUAL, "done", "Six of them are closed, two wait for an answer.", "The open issues", 8 * MINUTE)], 0),
        ("skylark-desktop", "main", &[Work(USUAL, "working", "Building", "Skylark for the desktop, with the page of its settings", HOUR)], 0),
        ("hava-durumu", "main", &[Work(USUAL, "idle", "Done", "Haftalık tahmin", DAY + HOUR)], 0),
        ("otter-sketch", "", &[Work(USUAL, "idle", "Done", "One", 2 * DAY), Work(USUAL, "idle", "Done", "Two", 3 * DAY)], 0),
    ]);
    fill(&all.there[0].1, &[
        ("envelopes", "main", &[Work(USUAL, "working", "Writing", "Where the mail is kept", 12 * MINUTE)], 0),
        ("lantern", "main", &[Work(OTHER, "error", "Derleme durdu, imza bulunamadı.", "The light for Android", 2 * HOUR)], 0),
        ("gladiolus", "main", &[Work(USUAL, "idle", "Done", "The flowers", DAY + 3 * HOUR)], 0),
    ]);
    without_a_project(&all.here, "scratch", Some(&Work(USUAL, "idle", "It is one", "What a monad is", 0)));
    without_a_project(&all.there[0].1, "sums", None);
    a_pull_request(&all.here, "open-harbour-iphone", 31, "passing");
    a_pull_request(&all.here, "skylark-desktop", 13, "none");
    all.connect();
    let mut app = all.window();
    until(|| projects(&mut app) == 10 && app.scene().contains(" What a monad is | "));
    until(|| [" done back ", " #31 ", " #13 "].iter().all(|told| app.scene().contains(told)));
    app.back_to("local.orbit");
    see(&mut app, "\npane 1 ");
    at_each_width(&mut app, &pictures, "busy");
    app.click("older local.orbit");
    pictures.take(&mut app, "busy-all-of-one");
    app.click("fold local.orbit");
    app.ask("mouse move 0 2200 1500");
    pictures.take(&mut app, "busy-shut-by-hand");
}
