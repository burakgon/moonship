//! A start in what its computer has in no list yet. At one press of the
//! page's button that computer makes the folder, brings the repository or
//! adds the folder, and whoever was chosen starts in it; work without a
//! project starts in a folder as that is. Each press has a key of its own:
//! where no answer came it is asked again with the same one, and done once.
use super::{Aim, Kind, On, Repo, says::Asked, world::World};
use crate::{
    app::{
        connection::Connection,
        new_workspace::Order,
        projects::{self, number, read, text},
    },
    chat::js::J,
    json,
    projects::address,
};
use std::time::{Duration, Instant};

/// How long somebody waits for an answer over a line that went, and how
/// often it is asked for anew meanwhile.
const WAITS: Duration = Duration::from_secs(90);
const AGAIN: Duration = Duration::from_secs(1);

/// A repository to be brought, with what its link was about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bring {
    /// The very folder it goes to.
    pub folder: String,
    pub address: String,
    pub branch: String,
    pub pull: Option<u64>,
    /// The start goes to a new branch of it.
    pub fresh: bool,
    pub from: Option<Stays>,
}

/// The project of another computer that it is, and the files with secrets
/// that stay there: the question whether its folder is trusted offers them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stays {
    pub computer: String,
    pub root: String,
    pub private: Vec<(String, u64)>,
}

/// A computer as an order names it: this one by the name the answers of its
/// person are signed with, for the clients elsewhere that read it.
pub fn named(computer: &str) -> String {
    if computer == "local" { crate::app::talk::signed() } else { computer.to_owned() }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// Without a project, in this folder.
    Loose(String),
    New { folder: String, title: String },
    /// A folder that is there is added to the projects.
    Add { folder: String, fresh: bool },
    Clone(Bring),
}

/// What a press on the button begins with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Begins {
    pub what: What,
    /// The one of its press.
    pub key: String,
    /// The page as it stood, for the one that comes back.
    pub aim: Aim,
}

impl Begins {
    /// The folder it goes into where that is there already: none for one
    /// that is made or brought first.
    pub fn folder_there(&self) -> &str {
        match &self.what {
            What::Loose(folder) => folder,
            What::Add { folder, fresh: false } => folder,
            _ => "",
        }
    }

    /// It is there by now, in `folder`, and nobody started in it: the page
    /// goes on with that, and what is pressed next is no longer the same.
    pub fn stands(&mut self, folder: &str) {
        let note = if matches!(self.what, What::New { .. }) { "Made just now, empty." } else { "In your projects now." };
        let fresh = matches!(self.what, What::Add { fresh: true, .. });
        self.aim.made(folder, note);
        self.aim.fresh = fresh;
        self.what = What::Add { folder: folder.to_owned(), fresh };
    }
}

impl What {
    /// What of it is there before anybody starts: its folder.
    pub fn folder(&self) -> &str {
        match self {
            What::Loose(folder) | What::New { folder, .. } | What::Add { folder, .. } => folder,
            What::Clone(bring) => &bring.folder,
        }
    }

    /// What the button says while it is on its way.
    pub fn underway(&self) -> &'static str {
        match self {
            What::Loose(_) => "Starting…",
            What::New { .. } => "Creating…",
            What::Add { .. } => "Adding…",
            What::Clone(_) => "Cloning…",
        }
    }

    /// The order as its computer takes it, with whoever starts in it: with
    /// none it is only made, brought or added.
    pub fn order(&self, start: Option<J>) -> J {
        let place = |fresh: bool| if fresh { "branch" } else { "folder" };
        let order = match self {
            What::Loose(folder) => J::obj().with("folder", folder),
            What::New { folder, title } => J::obj().with("kind", "new").with("folder", folder).with("title", title).with("place", place(false)),
            What::Add { folder, fresh } => J::obj().with("kind", "add").with("folder", folder).with("place", place(*fresh)),
            What::Clone(bring) => {
                let mut order = J::obj().with("kind", "clone").with("folder", &bring.folder).with("address", &bring.address);
                if !bring.branch.is_empty() {
                    order.set("branch", &bring.branch);
                }
                if let Some(pull) = bring.pull {
                    order.set("pull", pull);
                }
                order.set("place", place(bring.fresh));
                if let Some(from) = &bring.from {
                    let private = from.private.iter().map(|(path, size)| J::obj().with("path", path).with("size", *size)).collect::<Vec<_>>();
                    order.set("from", J::obj().with("computer", named(&from.computer)).with("root", &from.root).with("private", private));
                }
                order
            }
        };
        match start {
            Some(start) => order.with("start", start),
            None => order,
        }
    }
}

/// Who starts and with what, as an order says it. The files are there
/// already, by their paths on that computer; those that still have to get
/// there it waits for by their names, `by` which computer.
pub fn start(order: &Order, files: &[String], awaits: &[String], by: &str) -> J {
    let mut start = J::obj().with("agent", &order.agent).with("words", if order.task { order.words.as_str() } else { "" });
    if !order.choice.model.is_empty() {
        start.set("model", &order.choice.model);
        if !order.choice.effort.is_empty() {
            start.set("effort", &order.choice.effort);
        }
    } else if order.default {
        start.set("default", true);
    }
    // Words that nobody is told are its name, where there are any.
    let unsaid = order.name.trim().is_empty() && !order.task && !order.words.trim().is_empty();
    let name = if unsaid { crate::projects::first_line(&order.words) } else { order.name.trim().to_owned() };
    if !name.is_empty() {
        start.set("name", name);
    }
    if !files.is_empty() {
        start.set("files", files.iter().map(J::from).collect::<Vec<_>>());
    }
    if !awaits.is_empty() {
        start.set("awaits", awaits.iter().map(|name| J::obj().with("name", name).with("from", by)).collect::<Vec<_>>());
    }
    start
}

/// A key nobody has.
pub fn key() -> String {
    let mut bytes = [0u8; 16];
    if crate::sys::random(&mut bytes).is_err() {
        // Nobody else presses in this very moment.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos());
        bytes = (now ^ u128::from(std::process::id()) << 96).to_be_bytes();
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The last order whose answer did not come, with its key: it may have been
/// done, and the same once more has the same one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unanswered(Option<(String, String)>);

impl Unanswered {
    /// The key for this order: that of the last press where it is the same
    /// and nobody knows what became of it.
    pub fn key_for(&mut self, order: &str) -> String {
        self.0.take().filter(|(was, _)| was == order).map_or_else(key, |(_, key)| key)
    }

    /// What was asked for came to nothing, for `why`.
    pub fn fell(&mut self, order: String, key: &str, why: &str) {
        self.0 = unanswered(why).then(|| (order, key.to_owned()));
    }
}

/// Whether what is said of a request is that its answer did not come: then
/// it may have been done.
pub fn unanswered(why: &str) -> bool {
    let waits = ["Cannot reach", "Reconnect", "This start is still being made"];
    [crate::projects::CHECK, crate::projects::UPDATE].contains(&why) || why.is_empty() || waits.iter().any(|begins| why.starts_with(begins))
}

/// What its computer answered: what is there now, or on its way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Begun {
    /// The id the project's own folder has, or will have.
    pub id: String,
    pub folder: String,
    /// It is being brought: the list says how far it is.
    pub coming: bool,
    pub terminal: Option<u32>,
    /// The folder has Git, and its first commit.
    pub git: bool,
    pub commit: bool,
    pub warning: Option<String>,
}

impl Begun {
    pub fn read(body: &str) -> Option<Self> {
        let root = read(body)?;
        let holds = |key: &str| root.get(key).is_none_or(|flag| !matches!(flag.kind, json::Kind::Bool) || &body[flag.start..flag.end] == "true");
        let coming = match root.get("state")?.as_str()? {
            "coming" => true,
            "there" => false,
            _ => return None,
        };
        Some(Self {
            id: text(&root, "id").unwrap_or_default(),
            folder: text(&root, "folder")?,
            coming,
            terminal: root.get("terminal").and_then(|n| number(body, n)).filter(|id| *id != 0),
            git: holds("git"),
            commit: holds("commit"),
            warning: text(&root, "warning").filter(|says| !says.is_empty()),
        })
    }

    /// What the page says of what it made or added.
    pub fn note(&self, what: &What) -> &'static str {
        match what {
            What::New { .. } if !self.git => "Made just now, empty.",
            What::New { .. } if !self.commit => "Made just now, empty, with Git, without a first commit.",
            What::New { .. } => "Made just now, empty, with Git.",
            _ => "In your projects now.",
        }
    }
}

/// An order as its computer has it, read again for the page that comes back
/// where it came to nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ordered {
    kind: String,
    folder: String,
    title: String,
    address: String,
    branch: String,
    pull: Option<u64>,
    fresh: bool,
    /// The project of another computer that it is, by that one's name and the
    /// folder there.
    apart: Option<(String, String)>,
    /// Who was to start, by the word its computer starts it with, and with
    /// which model and effort.
    pub agent: String,
    pub model: String,
    pub effort: String,
    /// The files the start goes with, by their paths on the computer it is
    /// for, and the names of those that were on their way there.
    pub files: Vec<String>,
    awaits: Vec<String>,
}

/// The name a file goes by.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

impl Ordered {
    pub fn read(order: &str) -> Option<Self> {
        let root = J::parse(order)?;
        let start = root.get("start").cloned().unwrap_or_else(J::obj);
        let word = |of: &J, key: &str| of.str(key).unwrap_or_default().to_owned();
        Some(Self {
            kind: word(&root, "kind"),
            folder: word(&root, "folder"),
            title: word(&root, "title"),
            address: word(&root, "address"),
            branch: word(&root, "branch"),
            pull: root.num("pull").map(|pull| pull as u64),
            fresh: word(&root, "place") == "branch",
            apart: root.get("from").map(|from| (word(from, "computer"), word(from, "root"))),
            agent: word(&start, "agent"),
            model: word(&start, "model"),
            effort: word(&start, "effort"),
            files: start.arr("files").iter().filter_map(|file| Some(file.as_str()?.to_owned())).collect(),
            awaits: start.arr("awaits").iter().filter_map(|file| Some(file.str("name")?.to_owned())).collect(),
        })
    }

    /// The files that come back with the page, by their paths on this
    /// computer: those of an order for this one as they lie here, and those
    /// that went from here to another (`sent`). And the names of those that
    /// are not here.
    pub fn files_back(&self, here: bool, told: &super::told::Progress, sent: &[String]) -> (Vec<String>, Vec<String>) {
        let mut files: Vec<String> = if here { self.files.clone() } else { sent.to_vec() };
        let mut gone: Vec<String> = Vec::new();
        for (name, path) in &told.attached {
            let name = if name.is_empty() { file_name(path) } else { name };
            if here && !files.contains(path) {
                files.push(path.clone());
            } else if !here && !files.iter().any(|file| file_name(file) == name) {
                gone.push(name.to_owned());
            }
        }
        for name in self.awaits.iter().filter(|_| !here && sent.is_empty()) {
            if !gone.contains(name) {
                gone.push(name.clone());
            }
        }
        (files, gone)
    }

    /// The page stands on what it was given for, and says why that came to
    /// nothing: nothing where a person stopped it.
    pub fn onto(&self, aim: &mut Aim, computer: &str, told: &super::told::Progress) {
        match self.kind.as_str() {
            "clone" => {
                let Some(mut site) = address::place(&self.address) else { return };
                (site.branch, site.pull) = (Some(self.branch.clone()).filter(|branch| !branch.is_empty()).or(site.branch), self.pull.or(site.pull));
                aim.repository_again(computer, Repo { site, typed: String::new() }, &self.folder, self.fresh);
                aim.apart = self.apart.clone().map(|(from, root)| super::Apart { computer: if from == named("local") { "local".into() } else { from }, root });
                aim.failed = (!told.why.is_empty()).then(|| super::Failed { why: super::says::failed(&told.why), detail: told.detail.clone() });
            }
            "new" => {
                aim.on_new(computer, &self.title, &self.folder);
            }
            _ => {
                aim.folder(computer, &self.folder);
                aim.fresh = self.fresh;
            }
        }
    }
}

/// Asks a computer for it, and once more with the same key while no answer
/// comes.
pub fn ask(connection: &Connection, key: &str, order: &J) -> Result<Begun, String> {
    let (order, until) = (order.text(), Instant::now() + WAITS);
    loop {
        match projects::request(connection, &["begin", key, &order]) {
            Ok(body) => return Begun::read(&body).ok_or_else(|| crate::projects::CHECK.to_owned()),
            Err(why) if unanswered(&why) && !connection.retired() && Instant::now() < until => std::thread::sleep(AGAIN),
            Err(why) if why == crate::projects::UNKNOWN => return Err(projects::older(connection)),
            Err(why) => return Err(why),
        }
    }
}

impl Aim {
    /// What a press begins with where that is no project of the list: none
    /// for one, whose work starts as ever.
    pub fn begins(&self, world: &World<'_>, asked: &Asked) -> Option<What> {
        let there = world.find(&self.at)?;
        match (self.kind, &self.on) {
            (Kind::NoProject, _) => Some(What::Loose(self.stands_in(world).unwrap_or_else(|| "~".to_owned()))),
            (Kind::New, _) => Some(What::New { folder: self.makes_at(world)?, title: self.name.value.trim().to_owned() }),
            (Kind::Existing, On::Folder(folder)) => Some(What::Add { folder: folder.clone(), fresh: self.fresh }),
            (Kind::Existing, On::Repository(repo)) => Some(What::Clone(self.brings_it(asked, repo, self.makes_at(world)?))),
            // Its clone was begun without words: they go to it now.
            (Kind::Existing, On::Arriving(id)) => {
                let one = there.arrives(id)?;
                Some(What::Clone(self.brings_it(asked, self.brings.as_ref()?, one.folder.clone())))
            }
            // What a link was about is not in the project yet: its computer
            // fetches it.
            (Kind::Existing, On::Project(root)) => {
                let (want, site) = (self.want.as_ref()?, there.site_of(root)?);
                let mut bring = self.brings_it(asked, &Repo { site, typed: String::new() }, root.clone());
                (bring.branch, bring.pull, bring.fresh) = (want.branch.clone(), want.pull, true);
                Some(What::Clone(bring))
            }
            (Kind::Existing, On::Nothing | On::Lost(_)) => None,
        }
    }

    fn brings_it(&self, asked: &Asked, repo: &Repo, folder: String) -> Bring {
        let from = self.apart.as_ref().map(|apart| Stays {
            computer: apart.computer.clone(),
            root: apart.root.clone(),
            private: asked.left(self).map(|left| left.private.clone()).unwrap_or_default(),
        });
        Bring { folder, address: repo.address(), branch: repo.site.branch.clone().unwrap_or_default(), pull: repo.site.pull, fresh: self.fresh, from }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::new_work::{Apart, told::Left, world::made};

    fn repo(typed: &str) -> Repo {
        Repo { site: address::pasted(typed).unwrap(), typed: typed.to_owned() }
    }

    #[test]
    fn an_order_says_what_is_made_brought_or_added_as_its_computer_takes_it() {
        let all = made::four();
        let world = made::world(&all);
        let mut aim = Aim::at("local");
        aim.begin_named("Hava Durumu");
        let what = aim.begins(&world, &Asked::default()).unwrap();
        assert_eq!(what.order(None).text(), r#"{"kind":"new","folder":"/Users/ada/Developer/hava-durumu","title":"Hava Durumu","place":"folder"}"#);

        aim.folder("local", "/Users/ada/Developer/clipboard");
        aim.fresh = true;
        assert_eq!(aim.begins(&world, &Asked::default()).unwrap().order(None).text(), r#"{"kind":"add","folder":"/Users/ada/Developer/clipboard","place":"branch"}"#);

        aim.repository(&world, repo("https://github.com/charm/gum/pull/812"), "workbench");
        let what = aim.begins(&world, &Asked::default()).unwrap();
        assert_eq!(what.order(None).text(), r#"{"kind":"clone","folder":"/home/ada/Developer/gum","address":"https://github.com/charm/gum/pull/812","pull":812,"place":"branch"}"#);
        assert_eq!((what.folder(), what.underway()), ("/home/ada/Developer/gum", "Cloning…"));

        // Nothing is begun for a project that is there: it starts as ever.
        aim.project("local", "/Users/ada/Developer/orbit");
        assert_eq!(aim.begins(&world, &Asked::default()), None);
        assert_eq!(Aim::at("local").begins(&world, &Asked::default()), None);
    }

    #[test]
    fn a_project_of_another_computer_goes_with_the_files_that_stay_there() {
        let all = made::four();
        let world = made::world(&all);
        let mut aim = Aim::at("local");
        aim.project("local", "/Users/ada/Developer/orbit");
        aim.to_computer(&world, "workbench");
        let of = Apart { computer: "local".into(), root: "/Users/ada/Developer/orbit".into() };
        let asked = Asked { left: Some((of, Left { commits: 2, changed: 5, private: vec![(".env".into(), 812)] })), ..Asked::default() };
        let what = aim.begins(&world, &asked).unwrap();
        let order = what.order(None).text().replace(&named("local"), "MACBOOK");
        assert_eq!(order, r#"{"kind":"clone","folder":"/home/ada/Developer/orbit","address":"https://github.com/ada/orbit","place":"folder","from":{"computer":"MACBOOK","root":"/Users/ada/Developer/orbit","private":[{"path":".env","size":812}]}}"#);
    }

    #[test]
    fn whoever_starts_is_told_with_the_words_and_a_terminal_alone_has_them_as_its_name() {
        let order = Order { agent: "chat:claude@work".into(), words: "Fix the login\nand its test".into(), task: true, choice: crate::models::Choice { model: "opus".into(), effort: "high".into(), ..Default::default() }, ..Order::none() };
        assert_eq!(start(&order, &["/up/a.jpg".into()], &[], "").text(), r#"{"agent":"chat:claude@work","words":"Fix the login\nand its test","model":"opus","effort":"high","files":["/up/a.jpg"]}"#);
        let plain = Order { words: "Server\nlogs".into(), ..Order::none() };
        assert_eq!(start(&plain, &[], &[], "").text(), r#"{"agent":"","words":"","name":"Server"}"#);
        // With nothing written it is called nothing.
        assert_eq!(start(&Order { words: " \n".into(), ..Order::none() }, &[], &[], "").text(), r#"{"agent":"","words":""}"#);
        let waits = Order { agent: "agent:codex".into(), task: true, default: true, ..Order::none() };
        assert_eq!(start(&waits, &[], &["photo.jpg".into()], "Workshop").text(), r#"{"agent":"agent:codex","words":"","default":true,"awaits":[{"name":"photo.jpg","from":"Workshop"}]}"#);
    }

    /// The files come back with the page as well: those that lie on this
    /// computer; of another the ones that went there from here, and by name
    /// what is only there.
    #[test]
    fn the_files_of_a_start_that_came_to_nothing_are_on_its_page_again_or_named() {
        let told = |attached: &str| super::super::told::Progress::read(&format!(r#"{{"version":1,"key":"k1","state":"failed","stopped":true,"attached":[{attached}],"said":[]}}"#)).unwrap();
        let words = |all: &[&str]| all.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
        let here = Ordered::read(r#"{"kind":"clone","folder":"/h/gum","start":{"agent":"claude","files":["/h/a.png"]}}"#).unwrap();
        let progress = told(r#"{"name":"a.png","path":"/h/a.png"},{"name":"b.png","path":"/h/b.png"}"#);
        assert_eq!((progress.key.as_str(), progress.why.as_str()), ("k1", ""));
        assert_eq!(here.files_back(true, &progress, &[]), (words(&["/h/a.png", "/h/b.png"]), vec![]));
        let far = Ordered::read(r#"{"kind":"clone","folder":"/h/gum","start":{"agent":"claude","awaits":[{"name":"a.png","from":"Workshop"}]}}"#).unwrap();
        let progress = told(r#"{"name":"a.png","path":"/up/1/a.png"},{"name":"c.pdf","path":"/up/2/c.pdf"}"#);
        assert_eq!(far.files_back(false, &progress, &words(&["/Users/ada/a.png"])), (words(&["/Users/ada/a.png"]), words(&["c.pdf"])));
        // Given on another window, before this one was there.
        assert_eq!(far.files_back(false, &told(""), &[]), (vec![], words(&["a.png"])));
    }

    #[test]
    fn a_press_has_a_key_of_its_own_and_the_same_once_more_where_no_answer_came() {
        let mut last = Unanswered::default();
        let first = last.key_for("a");
        assert!(first.len() == 32 && first.bytes().all(|byte| byte.is_ascii_hexdigit()));
        // Refused, it was told: the next press is another.
        last.fell("a".into(), &first, "It cannot be written there.");
        assert_ne!(last.key_for("a"), first);
        last.fell("a".into(), &first, crate::projects::CHECK);
        assert_eq!(last.clone().key_for("a"), first);
        // One that is still at it is asked again as well.
        last.fell("a".into(), &first, "This start is still being made. Ask again in a moment.");
        assert_eq!(last.clone().key_for("a"), first);
        // What was changed since is another order.
        assert_ne!(last.key_for("b"), first);
    }

    #[test]
    fn a_project_that_stands_without_its_start_is_what_the_page_goes_on_with() {
        let all = made::four();
        let world = made::world(&all);
        let mut aim = Aim::at("local");
        aim.begin_named("Hava Durumu");
        let what = aim.begins(&world, &Asked::default()).unwrap();
        let mut begins = Begins { what, key: "k".into(), aim };
        begins.stands("/Users/ada/Developer/hava-durumu");
        assert_eq!((&begins.what, begins.aim.kind, &begins.aim.on), (&What::Add { folder: "/Users/ada/Developer/hava-durumu".into(), fresh: false }, Kind::Existing, &On::Folder("/Users/ada/Developer/hava-durumu".into())));
        // The name was used: the next new project has one of its own.
        assert!(begins.aim.name.value.is_empty() && !begins.aim.note.is_empty());
        assert_eq!(begins.aim.begins(&world, &Asked::default()).as_ref(), Some(&begins.what));
    }

    #[test]
    fn a_computer_tells_what_is_there_now_and_what_is_on_its_way() {
        let made = Begun::read(r#"{"version":1,"key":"k","id":"p1","folder":"/h/sera","state":"there","git":true,"commit":false,"warning":""}"#).unwrap();
        let new = What::New { folder: "/h/sera".into(), title: "Sera".into() };
        assert_eq!((made.coming, made.terminal, made.warning.clone(), made.note(&new)), (false, None, None, "Made just now, empty, with Git, without a first commit."));
        assert_eq!(Begun { git: true, commit: true, ..made.clone() }.note(&new), "Made just now, empty, with Git.");
        assert_eq!(Begun { git: false, ..made }.note(&new), "Made just now, empty.");
        let comes = Begun::read(r#"{"version":1,"key":"k","id":"c1","folder":"/h/gum","state":"coming","terminal":7}"#).unwrap();
        assert_eq!((comes.coming, comes.terminal), (true, Some(7)));
        assert_eq!(Begun::read(r#"{"version":1,"state":"later","folder":"/h"}"#), None);
    }
}
