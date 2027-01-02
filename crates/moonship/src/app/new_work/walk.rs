//! What the page of a start says and does, walked as a person would: each of
//! the three kinds, the list, repositories and their addresses, a clone on
//! its way, which computer, and the first day.
use super::{begin::What, find::{self, Finder, Row, Within, places}, says::{Asked, Says, Who}, told::Places, turn::{Into, Turn}, world::{Link, made::{Made, four, one, world}}, *};
use crate::{agents::Agent, app::text_field::TextField, projects::turn::{Goes, How, Look, Of, Own}};

const HERE: &str = "local";
const THERE: &str = "workbench";

/// The page over made-up computers, with what was written on it.
struct Page {
    computers: Vec<Made>,
    aim: Aim,
    asked: Asked,
    who: Who,
    list: Option<Finder>,
}

impl Page {
    fn of(computers: Vec<Made>) -> Self {
        let mut aim = Aim::at(HERE);
        if computers[0].bar.projects.mains().next().is_some() {
            aim.project(HERE, "/Users/ada/Developer/orbit");
        }
        Self { computers, aim, asked: Asked::default(), who: Who::default(), list: None }
    }

    fn new() -> Self {
        Self::of(four())
    }

    fn says(&self) -> Says {
        self.aim.says(&world(&self.computers), &self.asked, &self.who)
    }

    fn tells(&self) -> String {
        self.says().words
    }

    /// What the button says, and whether that is the last step.
    fn step(&self) -> Option<String> {
        self.aim.next(&self.says(), &self.who).map(|(words, _)| words)
    }

    fn ready(&self, verb: &str) -> bool {
        self.step().is_none() && self.aim.verb(&self.who) == verb
    }

    fn links(&self) -> Vec<String> {
        self.says().links.into_iter().map(|(words, _)| words).collect()
    }

    fn does(&mut self, does: Do) {
        let world = world(&self.computers);
        let at = self.aim.at.clone();
        self.list = None;
        match does {
            Do::Project(computer, root) => self.aim.project(&computer, &root),
            Do::Folder(computer, folder) => self.aim.folder(&computer, &folder),
            Do::Same(computer, spot) => self.aim.same(&world, &computer, &spot),
            Do::Arriving(computer, id) => self.aim.arriving(&computer, &id),
            Do::Repository(repo) => self.aim.repository(&world, *repo, &at),
            Do::CloneNamed => assert!(self.aim.clone_named(&world, &at)),
            Do::CloneFrom(computer, root) => self.aim.clone_of(&world, &computer, &root),
            Do::CloneTo(computer) => self.aim.go_to(&world, &computer),
            Do::Computer(computer) => self.aim.computer(&world, &computer),
            Do::Named(name) => self.aim.begin_named(&name),
            Do::Kind(kind) => {
                self.aim.choose(kind);
                self.aim.take_at_hand(&world, true);
            }
            Do::Own(own) => self.aim.become_own(&world, Some(own)),
            Do::Open(within) => self.list = Some(Finder::new(within, "")),
            other => panic!("nothing here does {other:?}"),
        }
    }

    fn link(&mut self, words: &str) {
        let (_, does) = self.says().links.into_iter().find(|(known, _)| known == words).unwrap_or_else(|| panic!("no {words}"));
        self.does(does);
    }

    /// The button is pressed while something is missing.
    fn press(&mut self) {
        let (_, does) = self.aim.next(&self.says(), &self.who).expect("a step");
        self.does(does);
    }

    fn name(&mut self, name: &str) {
        self.aim.name = TextField::new(name.to_owned(), false);
        self.aim.wrote_name();
    }

    fn write(&mut self, words: bool) {
        self.who.words = words;
    }

    fn open(&mut self, within: Within, typed: &str) -> Vec<Row> {
        self.list = Some(Finder::new(within, typed));
        self.rows()
    }

    fn rows(&self) -> Vec<Row> {
        self.list.as_ref().unwrap().rows(&self.aim, &world(&self.computers))
    }

    fn foot(&self) -> Vec<String> {
        let list = self.list.as_ref().unwrap();
        list.foot(&self.aim, &world(&self.computers), &self.rows()).into_iter().map(|row| row.name).collect()
    }

    /// The first row of the list with these letters.
    fn find(&mut self, typed: &str) {
        let does = self.open(Within::All, typed).first().unwrap_or_else(|| panic!("nothing for {typed}")).does.clone();
        self.does(does);
    }

    /// A conversation of this Mac without a project, on the page where it
    /// becomes one, with the folder of its own that was pressed.
    fn turning(computers: Vec<Made>, look: Look, pressed: Option<&str>) -> Self {
        let turn = Turn::new(7, "Sort my photos by date".into(), Some(Agent::Claude), look);
        let aim = Aim::turning(&world(&computers), HERE, turn, pressed).expect("the page of a conversation");
        Self { computers, aim, asked: Asked::default(), who: Who::default(), list: None }
    }

    /// One of the folders it has of its own is chosen, or a new one.
    fn own(&mut self, at: Option<usize>) {
        self.aim.become_own(&world(&self.computers), at);
    }

    /// What its button asks for.
    fn to(&self) -> Option<String> {
        self.aim.turns_to(&world(&self.computers), &self.who.into).map(|to| to.text())
    }

    /// Where it goes, as the page shows it.
    fn way(&self) -> String {
        let world = world(&self.computers);
        let there = world.find(&self.aim.at).unwrap();
        self.aim.stands_in(&world).map(|folder| there.short(&folder)).unwrap_or_default()
    }

    fn named(&self) -> String {
        self.aim.named(&world(&self.computers))
    }

    fn place(&self, computer: &str) -> find::Place {
        places(&self.aim, &world(&self.computers)).into_iter().find(|place| place.computer == computer).unwrap()
    }
}

#[test]
fn each_kind_keeps_what_was_chosen_in_it_and_one_not_touched_follows_the_computer() {
    let mut page = Page::new();
    assert_eq!((page.named().as_str(), page.way().as_str(), page.ready("Start")), ("orbit", "~/Developer/orbit", true));
    page.write(true);
    page.does(Do::Kind(Kind::New));
    assert_eq!(page.step().as_deref(), Some("Name It"));
    page.name("hava-durumu");
    assert_eq!((page.way().as_str(), page.ready("Create & Start")), ("~/Developer/hava-durumu", true));
    // The computer changes, the name stays.
    page.does(Do::Computer(THERE.into()));
    assert_eq!((page.aim.at.as_str(), page.aim.name.value.as_str()), (THERE, "hava-durumu"));
    page.does(Do::Kind(Kind::Existing));
    assert_eq!((page.aim.at.as_str(), page.named().as_str()), (HERE, "orbit"));
    page.does(Do::Kind(Kind::New));
    assert_eq!((page.aim.at.as_str(), page.aim.name.value.as_str()), (THERE, "hava-durumu"));
    // Nothing was chosen without a project yet: it follows, and then keeps
    // its own.
    page.does(Do::Kind(Kind::NoProject));
    assert_eq!((page.aim.at.as_str(), page.named().as_str(), page.way().as_str()), (THERE, "workbench", "~"));
    page.does(Do::Computer("mini".into()));
    page.does(Do::Kind(Kind::Existing));
    page.does(Do::Kind(Kind::NoProject));
    assert_eq!(page.aim.at, "mini");
}

#[test]
fn before_a_project_was_chosen_the_page_has_the_one_that_was_written_in_last() {
    // Nothing was chosen of one's projects: the page began without one.
    let begins = |computers: Vec<Made>| {
        let mut page = Page::of(computers);
        page.aim = Aim::at(HERE);
        page.aim.loose(HERE, "");
        page
    };
    let stands = |page: &Page| (page.aim.at.clone(), page.named());
    let is = |at: &str, name: &str| (at.to_owned(), name.to_owned());
    let mut computers = four();
    computers[0].wrote("recipes", 40);
    computers[1].wrote("envelope", 70);
    computers[2].wrote("site", 90);
    // On that of whichever computer is there, and its computer goes with it.
    computers[2].link = Link::Off;
    let mut page = begins(computers);
    page.does(Do::Kind(Kind::Existing));
    assert_eq!((stands(&page), page.ready("Start")), (is(THERE, "envelope"), true));
    // A new project stays on the computer that shows, and work without one
    // is where it was.
    page.does(Do::Kind(Kind::New));
    assert_eq!(page.aim.at, THERE);
    page.does(Do::Kind(Kind::NoProject));
    assert_eq!(page.aim.at, HERE);
    page.does(Do::Kind(Kind::Existing));
    assert_eq!(stands(&page), is(THERE, "envelope"));
    // Where nobody tells when one wrote it is the first of the list.
    let mut page = begins(four());
    page.does(Do::Kind(Kind::Existing));
    assert_eq!(stands(&page), is(HERE, "orbit"));
    // Whoever has none at all is asked to choose, until there is one.
    let mut page = begins(vec![Made::new("local", "This Mac", "/Users/ada", "/Users/ada/Developer")]);
    page.does(Do::Kind(Kind::Existing));
    assert_eq!((page.named().as_str(), page.step().as_deref()), ("", Some("Choose a Project")));
    page.computers.push(Made::new("workbench", "workbench", "/home/ada", "/home/ada/Developer").project("envelope", "main", ""));
    // By itself it goes to none of another computer: this one was chosen.
    assert!(!page.aim.take_at_hand(&world(&page.computers), false));
    page.computers[0].add("orbit", "main", "ada/orbit", "");
    assert!(page.aim.take_at_hand(&world(&page.computers), false));
    assert_eq!(stands(&page), is(HERE, "orbit"));
}

#[test]
fn without_a_project_nothing_is_added_and_a_projects_folder_is_started_as_that_project() {
    let mut page = Page::new();
    page.aim.loose(HERE, "");
    assert_eq!((page.tells().as_str(), page.ready("Start")), ("Nothing is added to your projects.", true));
    page.aim.folder = "/Users/ada/Downloads".into();
    assert_eq!((page.way().as_str(), page.tells().as_str()), ("~/Downloads", "Nothing is added to your projects."));
    // Another computer has a folder of that name too, and one has not.
    page.does(Do::Computer(THERE.into()));
    assert_eq!(page.way(), "~/Downloads");
    page.aim.folder = "/home/ada/else".into();
    page.does(Do::Computer(HERE.into()));
    assert_eq!(page.way(), "~");
    page.aim.folder = "/Users/ada/Developer/orbit".into();
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("That is orbit.", Some("Switch to It")));
    page.press();
    assert_eq!((page.aim.kind, page.named().as_str(), page.ready("Start")), (Kind::Existing, "orbit", true));
}

#[test]
fn another_folder_is_offered_only_where_it_is() {
    let mut page = Page::new();
    page.aim.loose(HERE, "");
    let offers = |page: &Page| {
        let world = world(&page.computers);
        let there = world.find(&page.aim.at).unwrap();
        (find::elsewhere(there), find::general(&page.aim, &world).into_iter().map(|row| row.name).collect::<Vec<_>>())
    };
    assert_eq!(offers(&page), ("~/Developer, Downloads or any other".into(), vec!["~/Developer".into(), "~/Downloads".into(), "~/Desktop".into()]));
    // A server has no Downloads, and one keeps its projects in the home folder
    // itself, which is the other half.
    for (usual, there, general, says, names) in [
        ("/Users/ada/work", true, r#""/Users/ada/work""#, "~/work or any other", vec!["~/work"]),
        ("/Users/ada/work", false, r#""/Users/ada/Downloads""#, "Downloads or any other", vec!["~/Downloads"]),
        ("/Users/ada", true, r#""/Users/ada","/Users/ada/Desktop""#, "Any folder on This Mac", vec!["~/Desktop"]),
    ] {
        page.computers[0].heard.places = Places::read(&format!(r#"{{"version":1,"home":"/Users/ada","usual":"{usual}","usualThere":{there},"last":[],"general":[{general}],"git":true,"folders":[]}}"#));
        assert_eq!(offers(&page), (says.into(), names.into_iter().map(str::to_owned).collect()));
    }
    // Before the computer has told, only a folder one chooses.
    page.computers[0].heard.places = None;
    assert!(offers(&page).1.is_empty());
}

#[test]
fn a_new_project_is_only_made_without_words_and_starts_with_them() {
    let mut page = Page::new();
    page.does(Do::Kind(Kind::New));
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("A new folder, empty, with Git.", Some("Name It")));
    page.name("sera");
    assert!(page.ready("Create"));
    page.write(true);
    assert!(page.ready("Create & Start"));
    // No agent there: it can still be made, and with words one is asked for.
    page.who.lacks = true;
    assert_eq!(page.step().as_deref(), Some("Choose an Agent…"));
    page.write(false);
    assert!(page.ready("Create"));
    page.who = Who { shell: true, ..Who::default() };
    assert!(page.ready("Create & Start"));
}

/// A computer that was connected this moment and has no project in its home
/// folder: where its projects go is not known until it told, and a name that
/// will do is not asked for again.
#[test]
fn a_new_project_waits_for_where_it_goes_and_not_for_another_name() {
    let mut page = Page::of(vec![Made::new("local", "This Mac", "/Users/ada", "/Users/ada/Developer").project("orbit", "main", "ada/orbit"), Made::new("studio", "studio", "/home/ada", "/home/ada/Developer")]);
    let told = page.computers[1].heard.places.take();
    page.does(Do::Kind(Kind::New));
    page.does(Do::Computer("studio".into()));
    page.name("Kite");
    assert_eq!((page.tells().as_str(), page.step()), ("A new folder, empty, with Git.", None));
    assert!(page.aim.unplaced(&world(&page.computers)) && page.ready("Create"));
    // One that will not do is asked for as ever.
    page.name("…");
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("Name it with a letter or a digit.", Some("Name It")));
    page.name("Kite");
    page.computers[1].heard.places = told;
    assert!(page.ready("Create") && !page.aim.unplaced(&world(&page.computers)));
}

/// A press that waits is for what was pressed. A folder that was added becomes
/// its project by itself; another project is chosen, and a name is written.
#[test]
fn what_was_pressed_is_the_project_of_its_folder_and_no_other() {
    let folder = "/Users/ada/Developer/kite";
    let mut page = Page::new();
    let stays = |page: &Page, pressed: &Aim| page.aim.stays(pressed, &world(&page.computers));
    page.does(Do::Folder(HERE.into(), folder.into()));
    let pressed = page.aim.clone();
    assert!(stays(&page, &pressed));
    page.does(Do::Project(HERE.into(), "/Users/ada/Developer/orbit".into()));
    assert!(!stays(&page, &pressed));
    page.does(Do::Folder(HERE.into(), folder.into()));
    page.computers[0].add("kite", "main", "", "");
    assert!(page.aim.settle(&world(&page.computers)) && page.aim.on == On::Project(folder.into()) && stays(&page, &pressed));
    page.does(Do::Kind(Kind::New));
    page.name("Ki");
    let pressed = page.aim.clone();
    assert!(stays(&page, &pressed));
    page.name("Kit");
    assert!(!stays(&page, &pressed));
}

#[test]
fn a_name_that_is_taken_leads_to_another_name_and_never_into_the_old_one() {
    let mut page = Page::new();
    page.does(Do::Kind(Kind::New));
    page.write(true);
    page.name("openzip");
    assert_eq!((page.tells().as_str(), page.step().as_deref(), page.links()), ("That name is taken on This Mac.", Some("Change the Name"), vec!["Switch to It".to_owned()]));
    page.link("Switch to It");
    assert_eq!((page.aim.on.clone(), page.ready("Add & Start"), page.tells().as_str()), (On::Folder("/Users/ada/Developer/openzip".into()), true, "Not in your projects yet."));
    // The name was used up with it.
    page.does(Do::Kind(Kind::New));
    assert_eq!(page.aim.name.value, "");
    page.write(false);
    page.name("orbit");
    assert_eq!(page.step().as_deref(), Some("Change the Name"));
    page.link("Switch to It");
    assert_eq!(page.aim.on, On::Project("/Users/ada/Developer/orbit".into()));
    // A Mac's disk takes capital letters for small ones.
    let mut page = Page::new();
    page.does(Do::Kind(Kind::New));
    page.aim.put_at(&world(&page.computers), "~/Developer/Orbit");
    assert_eq!(page.tells(), "That name is taken on This Mac.");
}

#[test]
fn the_page_says_that_a_repository_is_added_in_the_place_of_a_folder_of_it() {
    let mut page = Page::new();
    page.does(Do::Folder(HERE.to_owned(), "/Users/ada/acme/docs".into()));
    assert_eq!((page.tells().as_str(), page.ready("Add")), ("Not in your projects yet.", true));
    let check = |more: &str| Some((HERE.to_owned(), told::Check::read(&format!(r#"{{"version":1,"folder":"/Users/ada/acme/docs","taken":"folder","writes":true{more}}}"#)).unwrap()));
    page.asked.check = check(r#","adds":{"root":"/Users/ada/acme","name":"acme"}"#);
    assert_eq!((page.tells().as_str(), page.ready("Add")), ("It is part of acme, and that is what is added.", true));
    page.asked.check = check(r#","adds":{"root":"/Users/ada/Developer/orbit","name":"orbit"}"#);
    assert_eq!(page.tells(), "It is part of orbit, which is in your projects.");
    // One that is added itself, though something is around it.
    page.asked.check = check(r#","inside":{"root":"/Users/ada/acme","name":"acme"}"#);
    assert_eq!(page.tells(), "Not in your projects yet.");
}

#[test]
fn one_of_that_name_elsewhere_is_said_and_not_refused() {
    let mut page = Page::new();
    page.does(Do::Kind(Kind::New));
    page.name("envelope");
    assert_eq!((page.tells().as_str(), page.ready("Create"), page.links()), ("workbench has one of that name.", true, vec!["Switch to It".to_owned(), "Clone It to This Mac".to_owned()]));
    page.link("Switch to It");
    assert_eq!((page.aim.at.as_str(), page.named().as_str()), (THERE, "envelope"));
    page.does(Do::Kind(Kind::New));
    page.aim.computer(&world(&page.computers), HERE);
    page.name("envelope");
    page.link("Clone It to This Mac");
    assert_eq!((page.aim.at.as_str(), page.ready("Clone")), (HERE, true));
    page.asked.left = Some((Apart { computer: THERE.into(), root: "/home/ada/Developer/envelope".into() }, told::Left { commits: 0, changed: 0, private: vec![(".env".into(), 9)] }));
    assert_eq!(page.tells(), ".env stays on workbench.");
    // One that was never published can be gone to, not cloned.
    let mut page = Page::new();
    page.does(Do::Kind(Kind::New));
    page.does(Do::Computer(THERE.into()));
    page.name("recipes");
    assert_eq!((page.tells().as_str(), page.links()), ("This Mac has one of that name.", vec!["Switch to It".to_owned()]));
}

#[test]
fn the_folder_is_spelled_plainly_and_the_name_stays_as_typed() {
    let mut page = Page::new();
    page.does(Do::Kind(Kind::New));
    for (name, way) in [("Güneş Işığı", "~/Developer/gunes-isigi"), ("Погода", "~/Developer/погода"), ("Hava Durumu", "~/Developer/hava-durumu")] {
        page.name(name);
        assert_eq!((page.way().as_str(), page.ready("Create")), (way, true));
    }
    assert_eq!(page.named(), "Hava Durumu");
    page.name("!!!");
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("Name it with a letter or a digit.", Some("Name It")));
    // A name is a name: GitHub is not asked about it.
    page.name("super-zarta");
    assert_eq!((page.tells().as_str(), page.links().len()), ("A new folder, empty, with Git.", 0));
}

#[test]
fn the_whole_way_can_be_written_and_is_there_again_after_looking_elsewhere() {
    let mut page = Page::new();
    page.does(Do::Kind(Kind::New));
    page.name("sera");
    assert!(page.aim.put_at(&world(&page.computers), "~/is/sera-web"));
    assert_eq!((page.way().as_str(), page.named().as_str()), ("~/is/sera-web", "sera"));
    page.does(Do::Kind(Kind::Existing));
    page.find("zarta");
    page.does(Do::Kind(Kind::New));
    assert_eq!((page.way().as_str(), page.named().as_str()), ("~/is/sera-web", "sera"));
    // Its own name again is no other name.
    assert!(page.aim.put_at(&world(&page.computers), "/tmp/sera"));
    assert_eq!((page.aim.new_in.leaf.as_str(), page.way().as_str()), ("", "/tmp/sera"));
    page.name("bahce");
    assert_eq!(page.way(), "/tmp/bahce");
    assert!(!page.aim.put_at(&world(&page.computers), "sera"));
    page.aim.put_in("/Users/ada/Developer");
    assert_eq!(page.way(), "~/Developer/bahce");
}

#[test]
fn what_its_computer_says_of_the_folder_is_said_before_it_is_made() {
    let mut page = Page::new();
    page.does(Do::Kind(Kind::New));
    page.name("sera");
    let check = |more: &str| Some((HERE.to_owned(), told::Check::read(&format!(r#"{{"version":1,"folder":"/Users/ada/Developer/sera"{more}}}"#)).unwrap()));
    page.asked.check = check(r#","taken":"","makes":["/Users/ada/Developer"],"writes":true"#);
    assert_eq!((page.tells().as_str(), page.ready("Create")), ("A new folder, empty, with Git. ~/Developer is made too.", true));
    page.asked.check = check(r#","taken":"","writes":true,"inside":{"root":"/Users/ada","name":"acme"}"#);
    assert_eq!(page.tells(), "A new folder, empty, with Git, inside acme.");
    let with_git = std::mem::replace(&mut page.computers[0], Made::new("local", "This Mac", "/Users/ada", "/Users/ada/Developer").without_git());
    assert_eq!(page.tells(), "A new folder, empty, without Git, inside acme: no branches, no checkpoints.");
    page.computers[0] = with_git;
    page.asked.check = check(r#","taken":"","writes":false"#);
    assert_eq!((page.tells().as_str(), page.says().bad, page.step().as_deref()), ("It cannot be written there.", true, Some("Change the Folder…")));
    page.asked.check = check(r#","taken":"file","writes":true"#);
    assert_eq!((page.tells().as_str(), page.links().len(), page.step().as_deref()), ("That name is taken on This Mac.", 0, Some("Change the Name")));
    page.asked.check = check(r#","taken":"folder","writes":true"#);
    assert_eq!(page.links(), ["Switch to It"]);
    // Of another name than the one that is there now it says nothing.
    page.name("serb");
    assert_eq!((page.tells().as_str(), page.ready("Create")), ("A new folder, empty, with Git.", true));
}

#[test]
fn without_git_it_is_a_plain_folder_and_no_refusal() {
    let mut page = Page::of(vec![Made::new("local", "This Mac", "/Users/ada", "/Users/ada/Developer").without_git()]);
    page.does(Do::Kind(Kind::New));
    page.name("notlar");
    assert_eq!((page.tells().as_str(), page.links(), page.ready("Create")), ("A new folder, empty, without Git: no branches, no checkpoints.", vec!["Install Git…".to_owned()], true));
}

#[test]
fn the_list_finds_projects_everywhere_then_folders_then_repositories() {
    let mut page = Page::new();
    let rows = page.open(Within::All, "harb");
    assert_eq!(rows.iter().map(|row| (row.name.as_str(), row.computer.as_str())).collect::<Vec<_>>(), [("harbor", "This Mac"), ("harbor", "workbench"), ("harbor", "attic")]);
    page.does(rows[1].does.clone());
    assert_eq!((page.aim.at.as_str(), page.named().as_str()), (THERE, "harbor"));
    // Of one that is on one computer alone, and that is this one, no
    // computer is said.
    let rows = page.open(Within::All, "orbit");
    assert_eq!((rows[0].computer.as_str(), rows[0].tick), ("", false));
    let rows = page.open(Within::All, "z");
    let all: Vec<_> = rows.iter().map(|row| (row.group.as_str(), format!("{}{}", row.owner, row.name), row.computer.as_str(), row.end.as_str())).collect();
    assert_eq!(all, [
        ("Folders not in your projects", "openzip".to_owned(), "This Mac", "~/Developer"),
        ("Folders not in your projects", "openzip".to_owned(), "workbench", "~/Developer"),
        ("On your GitHub, not on workbench", "ada/super-zarta".to_owned(), "", "Private"),
    ]);
    // Nothing typed: the projects alone.
    assert_eq!(page.open(Within::All, "").len(), 9);
}

#[test]
fn nothing_found_makes_nothing_by_itself_and_leads_to_a_new_project_of_that_name() {
    let mut page = Page::new();
    assert!(page.open(Within::All, "yepyeni").is_empty());
    assert_eq!(page.foot(), ["New Project “yepyeni”…", "Open Folder…", "Clone Repository…"]);
    let nothing = |page: &Page| page.list.as_ref().unwrap().nothing(&page.aim, &world(&page.computers), &[]);
    assert_eq!(nothing(&page).as_deref(), Some("Nothing found for “yepyeni”."));
    page.does(Do::Named("yepyeni".into()));
    assert_eq!((page.aim.kind, page.named().as_str(), page.ready("Create")), (Kind::New, "yepyeni", true));
    // What could not be asked is named.
    page.computers[1].link = Link::Off;
    page.open(Within::All, "keeper-web");
    assert_eq!(nothing(&page).as_deref(), Some("Nothing found for “keeper-web”. workbench is not connected."));
    page.computers[2].link = Link::Off;
    assert_eq!(nothing(&page).as_deref(), Some("Nothing found for “keeper-web”. workbench and attic are not connected."));
    // No row of it is a silent computer's folder; its projects are told, as
    // what they are.
    assert_eq!(page.open(Within::All, "envelope")[0].end, "Not connected");
}

#[test]
fn inside_clone_repository_there_are_only_those_not_here_with_where_they_are() {
    let mut page = Page::new();
    let rows = page.open(Within::Repositories, "");
    assert_eq!(rows.iter().map(|row| (row.name.as_str(), row.end.as_str())).collect::<Vec<_>>(), [("envelope", "On workbench"), ("homebrew", "Public"), ("super-zarta", "Private"), ("keeper", "On workbench"), ("pg-flash", "Public")]);
    assert_eq!(page.foot(), ["All Projects"]);
    page.does(rows[2].does.clone());
    assert_eq!((page.tells().as_str(), page.ready("Clone")), ("From ada/super-zarta", true));
    // What GitHub itself found joins below.
    page.open(Within::Repositories, "gum");
    page.list.as_mut().unwrap().found = Some(("gum".into(), vec![told::Repository { name: "charm/gum".into(), private: false }]));
    assert_eq!(page.rows().iter().map(|row| (row.owner.as_str(), row.group.as_str())).collect::<Vec<_>>(), [("charm/", "On GitHub")]);
    page.list.as_mut().unwrap().text = TextField::new("gu".into(), false);
    assert!(page.rows().is_empty());
    // Nobody is signed in to GitHub: an address will do.
    let mut page = Page::of(vec![Made::new("local", "This Mac", "/Users/ada", "/Users/ada/Developer").signed_out()]);
    page.open(Within::Repositories, "");
    assert_eq!(page.foot(), ["Sign In to GitHub…", "All Projects"]);
    let nothing = |page: &Page| page.list.as_ref().unwrap().nothing(&page.aim, &world(&page.computers), &[]).unwrap();
    assert!(nothing(&page).starts_with("Paste a repository’s address."), "{}", nothing(&page));
    // Without GitHub's own program there is no sign-in to offer: that it is
    // missing is said in its place, and where a repository cannot be read.
    let mut page = Page::of(vec![Made::new("local", "This Mac", "/Users/ada", "/Users/ada/Developer").without_gh()]);
    page.open(Within::Repositories, "");
    assert_eq!(page.foot(), ["All Projects"]);
    assert_eq!(nothing(&page), "Paste a repository’s address. Install GitHub CLI (gh) on This Mac to see your repositories.");
    page.open(Within::Repositories, "zarta");
    assert_eq!(nothing(&page), "Nothing found for “zarta”. Install GitHub CLI (gh) on This Mac to see your repositories.");
    page.find("github.com/ada/super-zarta");
    let On::Repository(repo) = &page.aim.on else { panic!() };
    page.asked.look = Some((HERE.to_owned(), repository_key(repo), told::Look::read(r#"{"version":1,"folder":"/x","state":"refused","signIn":"github"}"#).unwrap()));
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("This Mac can’t read ada/super-zarta. Install GitHub CLI (gh) on This Mac to see your repositories.", Some("Try Again")));
}

#[test]
fn a_folder_is_opened_on_the_computer_one_says_and_the_button_adds_it() {
    let mut page = Page::new();
    page.computers[3].link = Link::Off;
    let rows = page.open(Within::Computers, "");
    assert_eq!(rows.iter().map(|row| (row.name.as_str(), row.off)).collect::<Vec<_>>(), [("This Mac", false), ("workbench", false), ("attic", false), ("mini", true)]);
    page.does(Do::Folder(HERE.into(), "/Users/ada/Developer/clipboard".into()));
    assert_eq!((page.named().as_str(), page.ready("Add")), ("clipboard", true));
    // With one computer the file window opens at once.
    let mut page = Page::of(one());
    page.open(Within::All, "");
    let list = page.list.as_ref().unwrap();
    assert_eq!(list.foot(&page.aim, &world(&page.computers), &page.rows())[0].does, Do::OpenFolder(HERE.into()));
}

#[test]
fn two_of_one_name_on_a_computer_are_told_apart_by_their_folders() {
    let mut page = Page::new();
    page.computers[0].add("/Users/ada/is/orbit", "main", "", "");
    let rows = page.open(Within::All, "orbit");
    assert_eq!(rows.iter().map(|row| row.end.as_str()).collect::<Vec<_>>(), ["~/Developer", "~/is"]);
}

#[test]
fn a_folder_that_is_gone_is_found_again_before_a_start() {
    let mut page = Page::new();
    page.computers[0].add("lost", "main", "ada/lost", r#","missing":true"#);
    page.does(Do::Project(HERE.into(), "/Users/ada/Developer/lost".into()));
    assert_eq!((page.tells().as_str(), page.says().bad, page.step().as_deref()), ("Its folder is not there any more.", true, Some("Find It…")));
}

#[test]
fn an_address_is_no_name_and_what_its_link_is_about_goes_along() {
    let mut page = Page::new();
    page.does(Do::Kind(Kind::New));
    page.name("https://github.com/charm/gum");
    assert_eq!((page.tells().as_str(), page.says().alone, page.step().as_deref()), ("That is a repository’s address.", true, Some("Clone It…")));
    page.press();
    assert_eq!((page.named().as_str(), page.tells().as_str(), page.ready("Clone")), ("gum", "From charm/gum", true));
    let On::Repository(repo) = &page.aim.on else { panic!() };
    assert_eq!(repo.typed, "https://github.com/charm/gum");
    page.does(Do::Kind(Kind::New));
    assert_eq!(page.aim.name.value, "");
    page.name("git@");
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("That is an address, not a name.", Some("Name It")));
    page.find("git@git.example.com:ada/gum.git");
    assert_eq!(page.tells(), "From git.example.com/ada/gum");
}

#[test]
fn another_repository_of_the_same_name_goes_into_a_folder_of_its_owner() {
    let mut page = Page::new();
    page.find("https://github.com/charm/kalp");
    assert_eq!((page.way().as_str(), page.tells().as_str(), page.ready("Clone")), ("~/Developer/charm/kalp", "From charm/kalp", true));
    // Nor is a namesake taken for it on another computer.
    page.find("https://github.com/charm/envelope");
    assert_eq!((page.place(THERE).says.as_str(), page.place(THERE).does), ("Not found there, will be cloned", Do::CloneTo(THERE.into())));
    page.does(Do::CloneTo(THERE.into()));
    assert_eq!((page.aim.at.as_str(), page.tells().as_str(), page.way().as_str()), (THERE, "From charm/envelope", "~/Developer/charm/envelope"));
    // Nothing of it is left once another project is chosen.
    page.find("orbit");
    page.does(Do::CloneTo(THERE.into()));
    let On::Repository(repo) = &page.aim.on else { panic!() };
    assert_eq!((repo.whose().as_str(), page.aim.apart.clone()), ("ada/orbit", Some(Apart { computer: HERE.into(), root: "/Users/ada/Developer/orbit".into() })));
}

#[test]
fn the_very_same_repository_is_gone_to_and_a_second_copy_needs_a_folder_named() {
    let mut page = Page::new();
    page.find("github.com/Ada/Orbit");
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("You have it on This Mac.", Some("Switch to It")));
    let again = page.aim.clone();
    page.press();
    assert_eq!((page.named().as_str(), page.aim.want.clone()), ("orbit", None));
    page.aim = again;
    assert!(page.aim.put_at(&world(&page.computers), "~/is/orbit-2"));
    assert_eq!((page.tells().as_str(), page.way().as_str(), page.ready("Clone")), ("From Ada/Orbit", "~/is/orbit-2", true));
    page.aim.put_in("/Users/ada/Developer");
    page.aim.clone_in.leaf.clear();
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("Another folder has that name.", Some("Change the Folder…")));
    // With one computer none is named.
    let mut page = Page::of(one());
    page.find("github.com/ada/orbit");
    assert_eq!(page.tells(), "You have it already.");
}

#[test]
fn a_branch_or_a_pull_request_of_one_that_is_here_goes_along_and_not_to_another_project() {
    let mut page = Page::new();
    page.find("https://github.com/ada/orbit/tree/fix/login");
    page.press();
    assert_eq!((page.named().as_str(), page.aim.want.clone()), ("orbit", Some(Want { branch: "fix/login".into(), pull: None })));
    page.find("atlas");
    assert_eq!(page.aim.want, None);
    // It stands on that branch already.
    page.find("https://github.com/ada/atlas/tree/flight");
    page.press();
    assert_eq!((page.named().as_str(), page.aim.want.clone()), ("atlas", None));
    page.find("https://github.com/ada/atlas/pull/812");
    page.press();
    assert_eq!(page.aim.want, Some(Want { branch: String::new(), pull: Some(812) }));
}

#[test]
fn a_link_into_a_folder_of_a_branch_leads_to_that_branch() {
    let orders = |page: &Page| match page.aim.begins(&world(&page.computers), &page.asked) {
        Some(What::Clone(bring)) => (bring.branch, bring.address),
        other => panic!("{other:?}"),
    };
    // What was written goes to the computer until its server told the branch.
    let mut page = Page::new();
    page.find("https://github.com/charm/gum/tree/fix/login/docs/old");
    assert_eq!(orders(&page).0, "fix/login/docs/old");
    page.aim.leads_to("fix/login");
    let address = "https://github.com/charm/gum/tree/fix/login/docs/old".to_owned();
    assert_eq!(orders(&page), ("fix/login".into(), address));
    // A silent server and an answer about something else change nothing.
    page.aim.leads_to("");
    page.aim.leads_to("main");
    assert_eq!(orders(&page).0, "fix/login");
    // One that is here and stands on that branch has it already.
    page.find("https://github.com/ada/orbit/tree/main/examples");
    page.press();
    assert_eq!((page.named().as_str(), page.aim.want.clone()), ("orbit", None));
    // Another is asked for by its own name as soon as that is known.
    page.find("https://github.com/ada/orbit/tree/dev/docs");
    page.press();
    let asked = page.aim.asks_of(&world(&page.computers)).expect("a branch to be found");
    assert_eq!((asked.origin().as_str(), asked.site.branch.as_deref()), ("github.com/ada/orbit", Some("dev/docs")));
    page.aim.leads_to("dev");
    assert_eq!(orders(&page).0, "dev");
    assert_eq!(page.aim.asks_of(&world(&page.computers)), None);
}

#[test]
fn what_its_server_says_of_a_repository_is_said_before_the_start() {
    let mut page = Page::new();
    page.find("github.com/ada/super-zarta");
    page.does(Do::CloneTo(THERE.into()));
    let key = |page: &Page| match &page.aim.on {
        On::Repository(repo) => repository_key(repo),
        _ => panic!(),
    };
    let look = |page: &Page, more: &str| Some((THERE.to_owned(), key(page), told::Look::read(&format!(r#"{{"version":1,"folder":"/x"{more}}}"#)).unwrap()));
    page.asked.look = look(&page, r#","state":"refused","signIn":"github","why":"Not found.""#);
    assert_eq!((page.tells().as_str(), page.says().bad, page.step().as_deref()), ("workbench can’t read ada/super-zarta.", true, Some("Sign In There…")));
    // No sign-in is offered where there is none.
    page.asked.look = look(&page, r#","state":"missing","signIn":"""#);
    assert_eq!(page.step().as_deref(), Some("Try Again"));
    page.asked.look = look(&page, r#","state":"empty""#);
    assert_eq!((page.tells().as_str(), page.ready("Clone")), ("From ada/super-zarta. Nothing is in it yet.", true));
    // A slow or silent server stops nothing.
    page.asked.look = look(&page, r#","state":"silent""#);
    assert_eq!((page.tells().as_str(), page.ready("Clone")), ("From ada/super-zarta", true));
    // What was answered of another branch, or on another computer, is not
    // said of this one.
    page.asked.look = look(&page, r#","state":"refused""#);
    page.does(Do::CloneTo("attic".into()));
    assert_eq!(page.tells(), "From ada/super-zarta");
}

#[test]
fn a_clone_on_its_way_says_how_far_it_is_and_one_with_a_start_leads_to_that() {
    let mut page = Page::new();
    page.computers[0].arrives("c1", "super-zarta", "ada/super-zarta", "cloning", None);
    page.find("zarta");
    assert_eq!((page.aim.on.clone(), page.tells().as_str(), page.links()), (On::Arriving("c1".into()), "Cloning…", vec!["Stop".to_owned()]));
    page.write(true);
    assert!(page.ready("Start"));
    let progress = |page: &mut Page, more: &str| page.asked.progress = Some((HERE.into(), "c1".into(), told::Progress::read(&format!(r#"{{"version":1,"state":"cloning"{more}}}"#)).unwrap()));
    progress(&mut page, r#","percent":43"#);
    assert_eq!(page.says().percent, Some(43));
    // Nothing comes: whom it waits for stands in the number's place.
    progress(&mut page, r#","percent":43,"waits":"github.com""#);
    assert_eq!((page.tells().as_str(), page.says().percent), ("Waiting for github.com…", None));
    // Its address again is the one that is on its way.
    page.find("orbit");
    page.find("github.com/ada/super-zarta");
    assert_eq!(page.aim.on, On::Arriving("c1".into()));
    let mut page = Page::new();
    page.computers[0].arrives("c1", "super-zarta", "ada/super-zarta", "cloning", Some(9));
    page.find("zarta");
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("super-zarta is still being cloned.", Some("Go to It")));
    // Once it is there its chat asks, and that is what there is to do.
    page.computers[0].goes("c1");
    page.computers[0].arrives("c1", "super-zarta", "ada/super-zarta", "trust", Some(9));
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("Do you trust this folder?", Some("Go to It")));
    // On another computer it is to be cloned from the same server.
    page.does(Do::CloneTo(THERE.into()));
    assert_eq!((page.aim.at.as_str(), page.tells().as_str()), (THERE, "From ada/super-zarta"));
}

#[test]
fn what_was_on_its_way_and_what_was_added_is_a_project_as_soon_as_the_list_has_it() {
    let mut page = Page::new();
    page.computers[0].arrives("c1", "super-zarta", "ada/super-zarta", "cloning", None);
    page.find("zarta");
    page.aim.want = Some(Want { branch: "fix".into(), pull: None });
    assert!(!page.aim.settle(&world(&page.computers)));
    page.computers[0].came("c1", "super-zarta", "ada/super-zarta");
    assert!(page.aim.settle(&world(&page.computers)));
    assert_eq!((page.aim.on.clone(), page.tells().as_str()), (On::Project("/Users/ada/Developer/super-zarta".into()), "Cloned just now."));
    assert_eq!(page.aim.want.as_ref().map(|want| want.branch.as_str()), Some("fix"));
    assert!(!page.aim.settle(&world(&page.computers)));
    page.does(Do::Folder(HERE.into(), "/Users/ada/Developer/clipboard".into()));
    page.computers[0].add("clipboard", "", "", "");
    assert!(page.aim.settle(&world(&page.computers)));
    assert_eq!(page.aim.on, On::Project("/Users/ada/Developer/clipboard".into()));
}

#[test]
fn the_computers_menu_says_what_each_means() {
    let mut page = Page::new();
    assert_eq!((page.place(HERE).says.as_str(), page.place(HERE).tick), ("~/Developer/orbit", true));
    assert_eq!(page.place(THERE).says, "Not found there, will be cloned");
    page.computers[2].link = Link::Off;
    assert_eq!((page.place("attic").says.as_str(), page.place("attic").off), ("Not connected", true));
    page.find("harbor");
    assert_eq!((page.place(THERE).says.as_str(), page.place(THERE).does), ("~/Developer/harbor", Do::Project(THERE.into(), "/home/ada/Developer/harbor".into())));
    page.does(Do::Project(HERE.into(), "/Users/ada/Developer/recipes".into()));
    assert_eq!(page.place(THERE).says, "Not found there");
    page.does(Do::Kind(Kind::New));
    assert_eq!((page.place("mini").says.as_str(), page.place("mini").does), ("~/Projects", Do::Computer("mini".into())));
    // A repository that is to be cloned stands nowhere yet.
    page.find("github.com/charm/gum");
    assert_eq!((page.place(HERE).says.as_str(), page.place(HERE).tick), ("Will be cloned there", true));
}

#[test]
fn a_fork_says_whose_it_is_and_more_than_one_are_asked_about() {
    let mut page = Page::new();
    page.computers[1].add("orbit", "main", "bob/orbit", r#","remotes":["github.com/ada/orbit"]"#);
    assert_eq!((page.place(THERE).says.as_str(), page.place(THERE).does), ("~/Developer/orbit, from bob/orbit", Do::Project(THERE.into(), "/home/ada/Developer/orbit".into())));
    page.computers[1].add("orbit-2", "main", "eve/orbit", r#","remotes":["github.com/ada/orbit"]"#);
    let several = page.place(THERE).several;
    assert_eq!(several.iter().map(|(says, _)| says.as_str()).collect::<Vec<_>>(), ["~/Developer/orbit, from bob/orbit", "~/Developer/orbit-2, from eve/orbit", "Clone It There"]);
}

#[test]
fn what_stays_on_the_other_computer_is_said_with_a_way_to_one_that_is_there_already() {
    let mut page = Page::new();
    page.does(Do::CloneTo(THERE.into()));
    assert_eq!((page.tells().as_str(), page.ready("Clone")), ("From ada/orbit", true));
    page.asked.left = Some((Apart { computer: HERE.into(), root: "/Users/ada/Developer/orbit".into() }, told::Left { commits: 2, changed: 5, private: vec![(".env".into(), 9)] }));
    assert_eq!((page.tells().as_str(), page.links()), ("2 commits, 5 changed files and .env stay on This Mac.", vec!["It Is There Already…".to_owned()]));
    // From one that is off nobody can say what will be missing.
    let mut page = Page::new();
    page.computers[1].link = Link::Off;
    page.does(Do::Project(THERE.into(), "/home/ada/Developer/envelope".into()));
    assert_eq!((page.tells().as_str(), page.says().bad, page.step().as_deref()), ("Not connected.", true, Some("Connect")));
    page.does(Do::CloneTo(HERE.into()));
    assert_eq!((page.tells().as_str(), page.ready("Clone")), ("workbench is not connected. What was not pushed from there will be missing.", true));
}

#[test]
fn one_without_an_address_has_a_way_on_and_none_that_nobody_can_go() {
    let mut page = Page::new();
    page.computers[0].add("sera", "main", "", "");
    page.does(Do::Project(HERE.into(), "/Users/ada/Developer/sera".into()));
    page.does(Do::CloneTo(THERE.into()));
    assert_eq!((page.tells().as_str(), page.links(), page.step().as_deref()), ("Not found there, and it has no address to clone from.", vec!["Publish It…".to_owned()], Some("Find Folder…")));
    // Without Git there is nothing to publish.
    let lost = page.place(HERE).does;
    page.does(lost);
    assert_eq!((page.aim.at.as_str(), page.named().as_str()), (HERE, "sera"));
    page.does(Do::Project(HERE.into(), "/Users/ada/Developer/recipes".into()));
    page.does(Do::CloneTo(THERE.into()));
    assert!(page.links().is_empty());
    let mut page = Page::new();
    page.computers[1].add("sera", "main", "", "");
    page.does(Do::Project(THERE.into(), "/home/ada/Developer/sera".into()));
    page.does(Do::CloneTo(HERE.into()));
    page.computers[1].link = Link::Off;
    assert_eq!((page.tells().as_str(), page.links().len()), ("workbench is not connected, and sera has no address to clone from.", 0));
}

#[test]
fn a_computer_that_does_not_answer_is_connected_with_first_and_nothing_is_sent() {
    let mut page = Page::new();
    page.does(Do::Kind(Kind::New));
    page.does(Do::Computer(THERE.into()));
    page.name("sera");
    page.computers[1].link = Link::Off;
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("Not connected.", Some("Connect")));
    page.aim.trying = true;
    page.computers[1].link = Link::Connecting;
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("Connecting… Nothing is sent yet.", Some("Connecting…")));
    page.computers[1].link = Link::There;
    assert!(page.ready("Create"));
}

#[test]
fn an_older_computer_is_updated_first_for_all_but_its_own_projects() {
    let mut page = Page::new();
    page.computers[1] = Made::new("workbench", "workbench", "/home/ada", "/home/ada/Developer").project("envelope", "cloud", "").of_before();
    page.does(Do::Project(THERE.into(), "/home/ada/Developer/envelope".into()));
    assert!(page.ready("Start"));
    page.does(Do::Kind(Kind::New));
    page.does(Do::Computer(THERE.into()));
    page.name("sera");
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("workbench has an older Moonship.", Some("Update It")));
    page.does(Do::Kind(Kind::NoProject));
    page.does(Do::Computer(THERE.into()));
    assert_eq!(page.step().as_deref(), Some("Update It"));
    // A shell there needs nothing of now.
    page.who.shell = true;
    assert!(page.ready("Start"));
}

#[test]
fn the_first_day_offers_what_was_found_and_never_a_twin_of_it() {
    let mut page = Page::of(vec![Made::new("local", "This Mac", "/Users/ada", "/Users/ada/Developer").folder("openzip", "")]);
    assert_eq!((page.aim.kind, page.step().as_deref(), page.tells().as_str()), (Kind::Existing, Some("Choose a Project"), ""));
    page.press();
    assert_eq!(page.rows().iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), ["openzip"]);
    let does = page.rows()[0].does.clone();
    page.does(does);
    assert!(page.ready("Add"));
    // Nothing was found: that is said, and a new project is a way.
    let mut page = Page::of(vec![Made::new("local", "This Mac", "/Users/ada", "/Users/ada/Developer")]);
    assert_eq!(page.tells(), "Nothing found on This Mac yet.");
    page.press();
    assert_eq!(page.foot(), ["New Project…", "Open Folder…", "Clone Repository…"]);
    page.does(Do::Kind(Kind::New));
    assert_eq!(page.step().as_deref(), Some("Name It"));
}

#[test]
fn a_draft_is_kept_by_what_it_was_written_for() {
    let mut page = Page::new();
    assert_eq!(page.aim.kept_by(), (HERE.to_owned(), "/Users/ada/Developer/orbit".to_owned()));
    page.find("https://github.com/Ada/gum/tree/fix/login");
    let branch = page.aim.kept_by();
    assert_eq!(branch, (String::new(), "git:github.com/ada/gum/fix/login".to_owned()));
    // The same on another computer, and another branch is another one.
    page.does(Do::CloneTo(THERE.into()));
    assert_eq!(page.aim.kept_by(), branch);
    page.find("https://github.com/ada/gum");
    assert_ne!(page.aim.kept_by(), branch);
    page.does(Do::Kind(Kind::New));
    assert_eq!(page.aim.kept_by(), (String::new(), "new".to_owned()));
    page.aim.loose(THERE, "/home/ada/Downloads");
    assert_eq!(page.aim.kept_by(), (THERE.to_owned(), "none:/home/ada/Downloads".to_owned()));
    // What it was written for before that was what it is now: a project had
    // the id of its clone and was a folder, and a home folder may have been a
    // project.
    let before = |page: &Page| page.aim.kept_before(&world(&page.computers)).into_iter().map(|(at, key)| format!("{at} {key}")).collect::<Vec<_>>();
    assert!(before(&page).is_empty());
    page.aim.loose(THERE, "");
    assert_eq!(before(&page), ["workbench /home/ada"]);
    page.find("envelope");
    assert_eq!(before(&page), ["workbench coming:workbench-0", "workbench dir:/home/ada/Developer/envelope"]);
}

#[test]
fn a_clone_without_words_stays_on_the_page_and_gives_the_repository_back_where_it_ends() {
    let mut page = Page::new();
    page.find("https://github.com/charm/gum/tree/fix/login");
    let written = page.aim.kept_by();
    page.aim.put_in("/Users/ada/work");
    page.aim.began("c1");
    // Until the list has it, it is on its way all the same.
    assert_eq!((page.aim.on.clone(), page.aim.fell(&world(&page.computers))), (On::Arriving("c1".into()), None));
    page.computers[0].arrives("c1", "/Users/ada/work/gum", "charm/gum", "cloning", None);
    assert_eq!((page.aim.fell(&world(&page.computers)), page.tells().as_str()), (None, "Cloning…"));
    // Stopped, wherever that was pressed: everything is as it was.
    page.computers[0].goes("c1");
    assert_eq!(page.aim.fell(&world(&page.computers)), None);
    assert_eq!((page.aim.kept_by(), page.tells().as_str(), page.aim.parent(&world(&page.computers)).as_deref()), (written, "From charm/gum", Some("/Users/ada/work")));
    // As one its computer still tells of says it.
    page.aim.began("c3");
    page.computers[0].arrives("c3", "/Users/ada/work/gum", "charm/gum", "stopped", None);
    let fell = |id: &str, words: bool| Some(Fell { id: id.into(), words });
    assert_eq!((page.aim.fell(&world(&page.computers)), page.says().bad, page.tells().as_str()), (fell("c3", false), false, "From charm/gum"));
    page.computers[0].goes("c3");
    // It failed: why is said there, and its row can be forgotten.
    page.aim.began("c2");
    page.computers[0].arrives("c2", "/Users/ada/work/gum", "charm/gum", "failed", None);
    assert_eq!(page.aim.fell(&world(&page.computers)), fell("c2", false));
    assert_eq!((page.says().bad, page.tells().as_str(), page.links()), (true, "Couldn’t clone it: github.com did not answer.", vec!["Details".to_owned()]));
    page.computers[0].goes("c2");
    // One that failed elsewhere with words for it is found by its address:
    // they are its computer's until the page has them.
    page.computers[0].arrives("c4", "/Users/ada/work/gum", "charm/gum", "unsent", None);
    page.find("https://github.com/charm/gum");
    assert_eq!((page.aim.on.clone(), page.aim.fell(&world(&page.computers))), (On::Arriving("c4".into()), fell("c4", true)));
}

#[test]
fn a_clone_from_a_link_goes_on_from_its_branch_unless_it_stands_on_that() {
    let mut page = Page::new();
    page.find("https://github.com/charm/gum/tree/fix/login");
    page.aim.began("c1");
    page.computers[0].came("c1", "gum", "charm/gum");
    assert!(page.aim.settle(&world(&page.computers)));
    assert_eq!((page.tells().as_str(), page.aim.want.clone()), ("Cloned just now.", Some(Want { branch: "fix/login".into(), pull: None })));
    let mut page = Page::new();
    page.find("https://github.com/charm/gum/tree/main");
    page.aim.began("c1");
    page.computers[0].came("c1", "gum", "charm/gum");
    assert!(page.aim.settle(&world(&page.computers)));
    assert_eq!(page.aim.want, None);
}

#[test]
fn what_was_made_here_is_said_to_be_there_before_the_list_has_it() {
    let mut page = Page::new();
    page.does(Do::Kind(Kind::New));
    page.name("sera");
    page.aim.made("/Users/ada/Developer/sera", "Made just now, empty, with Git.");
    page.write(false);
    assert_eq!((page.aim.kind, page.tells().as_str(), page.ready("Start")), (Kind::Existing, "Made just now, empty, with Git.", true));
    page.computers[0].add("sera", "main", "", "");
    assert!(page.aim.settle(&world(&page.computers)));
    assert_eq!((page.aim.on.clone(), page.tells().as_str()), (On::Project("/Users/ada/Developer/sera".into()), "Made just now, empty, with Git."));
    // The next new project begins with nothing.
    page.does(Do::Kind(Kind::New));
    assert_eq!(page.named(), "");
}

/// A conversation in the home folder, with the folders its agent made.
fn made(folders: &[&str]) -> Look {
    let own = folders.iter().map(|name| Own { folder: format!("/Users/ada/Developer/{name}"), how: How::Made, git: true, goes: Goes::Whole }).collect();
    Look { agent: "Claude".into(), now: "/Users/ada".into(), own, ..Look::default() }
}

#[test]
fn a_conversation_becomes_the_project_of_the_very_folder_it_made() {
    let photos = "/Users/ada/Developer/photo-names";
    let mut page = Page::turning(four(), made(&["photo-names"]), Some(photos));
    assert_eq!((page.aim.kind, page.named().as_str(), page.way().as_str()), (Kind::New, "photo-names", "~/Developer/photo-names"));
    assert_eq!((page.tells().as_str(), page.ready("Turn into Project")), ("Made in this conversation. It becomes a project as it is.", true));
    assert_eq!(page.to().as_deref(), Some(r#"{"to":"own","folder":"/Users/ada/Developer/photo-names"}"#));
    assert_eq!(page.aim.turn_underway(), "Turning…");
    // Or a new one, which wants a name.
    page.own(None);
    assert_eq!((page.tells().as_str(), page.step().as_deref(), page.to()), ("A new folder, empty, with Git.", Some("Name It"), None));
    page.name("photos");
    assert_eq!((page.way().as_str(), page.ready("Turn into Project")), ("~/Developer/photos", true));
    assert_eq!(page.to().as_deref(), Some(r#"{"to":"new","folder":"/Users/ada/Developer/photos","title":"photos"}"#));
    // One that is taken: another name is next, and Return moves nothing.
    page.name("orbit");
    assert_eq!((page.tells().as_str(), page.step().as_deref(), page.links()), ("That name is taken on This Mac.", Some("Change the Name"), vec!["Switch to It".to_owned()]));
    page.link("Switch to It");
    assert_eq!((page.aim.kind, page.named().as_str(), page.tells().as_str(), page.ready("Move to It")), (Kind::Existing, "orbit", "The conversation goes on there.", true));
    assert_eq!((page.to().as_deref(), page.aim.turn_underway()), (Some(r#"{"to":"project","id":"local-0"}"#), "Moving…"));
    // And back to its own.
    page.does(Do::Kind(Kind::New));
    page.does(Do::Own(0));
    assert_eq!((page.named().as_str(), page.ready("Turn into Project")), ("photo-names", true));
    // The folder that was pressed is not among its own any more: nothing else
    // opens in its place.
    let turn = Turn::new(7, String::new(), None, made(&["photo-names"]));
    assert!(Aim::turning(&world(&four()), HERE, turn, Some("/Users/ada/Developer/gone")).is_none());
}

#[test]
fn only_talk_wants_a_name_and_nothing_is_brought_or_cloned_for_a_conversation() {
    let mut page = Page::turning(four(), made(&[]), None);
    assert_eq!((page.aim.kind, page.named().as_str(), page.step().as_deref()), (Kind::New, "", Some("Name It")));
    page.name("walks");
    assert_eq!((page.way().as_str(), page.ready("Turn into Project")), ("~/Developer/walks", true));
    // An address is no name, and one of that name elsewhere is not spoken of.
    page.name("https://github.com/ada/gum");
    assert_eq!((page.tells().as_str(), page.step().as_deref(), page.links()), ("That is an address, not a name.", Some("Name It"), vec![]));
    page.name("envelope");
    assert_eq!((page.tells().as_str(), page.links()), ("A new folder, empty, with Git.", vec![]));
    page.name("!!!");
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("Name it with a letter or a digit.", Some("Name It")));
    // A computer without Git says so.
    let page = Page::turning(vec![Made::new("local", "This Mac", "/Users/ada", "/Users/ada/Developer").without_git()], made(&[]), None);
    assert_eq!(page.tells(), "A new folder, empty, without Git: no branches, no checkpoints.");
}

#[test]
fn no_project_is_chosen_for_a_conversation_and_the_list_has_only_its_computers() {
    let mut page = Page::turning(four(), made(&[]), None);
    page.does(Do::Kind(Kind::Existing));
    assert_eq!((page.step().as_deref(), page.to()), (Some("Choose a Project"), None));
    page.press();
    let rows = page.rows();
    assert_eq!(rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), ["orbit", "atlas", "recipes", "harbor"]);
    assert!(rows.iter().all(|row| row.group == "Your projects on This Mac" && row.computer.is_empty()));
    assert_eq!(page.foot(), ["Open Folder…"]);
    let all = world(&page.computers);
    assert_eq!(Finder::stays(&page.aim, &all).as_deref(), Some("A conversation stays on its computer, so only This Mac is here."));
    let list = page.list.as_ref().unwrap();
    assert_eq!(list.hint(&page.aim, &all), "Find a project or a folder on This Mac");
    drop(all);
    // What is typed finds its folders too, and no repository.
    let typed = page.open(Within::All, "openzip");
    assert_eq!(typed.iter().map(|row| (row.name.as_str(), row.group.as_str())).collect::<Vec<_>>(), [("openzip", "Folders not in your projects")]);
    page.find("openzip");
    assert_eq!((page.tells().as_str(), page.ready("Turn into Project")), ("Not in your projects yet. It becomes one as it is.", true));
    assert_eq!(page.to().as_deref(), Some(r#"{"to":"own","folder":"/Users/ada/Developer/openzip"}"#));
    // A project: into its folder, or into a new branch of it.
    page.find("orbit");
    assert_eq!((page.tells().as_str(), page.ready("Move to It")), ("The conversation goes on there.", true));
    page.who.into = Into::Branch;
    assert_eq!((page.ready("Move to It"), page.to().as_deref()), (true, Some(r#"{"to":"branch","id":"local-0"}"#)));
    // One computer alone is not named.
    let mut page = Page::turning(one(), made(&[]), None);
    page.does(Do::Kind(Kind::Existing));
    let rows = page.open(Within::All, "");
    assert!(rows.iter().all(|row| row.group == "Your projects"));
    let all = world(&page.computers);
    assert_eq!((page.list.as_ref().unwrap().hint(&page.aim, &all), Finder::stays(&page.aim, &all)), ("Find a project or a folder".to_owned(), None));
}

#[test]
fn what_a_conversation_made_in_its_folder_stays_there_and_what_it_started_stops() {
    let mut page = Page::turning(four(), Look { loose: vec!["rename_photos.py".into(), "test_rename.py".into()], ..made(&[]) }, None);
    assert_eq!(page.tells(), "A new folder, with Git. rename_photos.py and test_rename.py stay in ~.");
    page.name("photos");
    assert_eq!((page.tells().as_str(), page.ready("Turn into Project")), ("A new folder, with Git. rename_photos.py and test_rename.py stay in ~.", true));
    // What its agent started ends with it, where it begins again.
    let look = |goes| Look { own: vec![Own { folder: "/Users/ada/work/site".into(), how: How::Works, git: true, goes }], now: "/Users/ada/work/site".into(), ends: vec!["npm run dev".into()], ..made(&[]) };
    let mut page = Page::turning(four(), look(Goes::Stays), None);
    assert_eq!((page.tells().as_str(), page.ready("Turn into Project")), ("The conversation works there now. It becomes a project as it is.", true));
    page.own(None);
    page.name("else");
    assert_eq!(page.tells(), "A new folder, empty, with Git. npm run dev stops with it.");
    let page = Page::turning(four(), Look { ends: vec!["npm run dev".into(), "vite".into(), "tsc".into()], ..look(Goes::Whole) }, None);
    assert_eq!(page.tells(), "The conversation works there now. It becomes a project as it is. npm run dev and 2 more stop with it.");
    // Its computer counted those that it cannot name.
    for (ends, says) in [("A command it started", "A command it started stops with it."), ("3 commands it started", "3 commands it started stop with it.")] {
        let page = Page::turning(four(), Look { ends: vec![ends.into()], ..look(Goes::Whole) }, None);
        assert_eq!(page.tells(), format!("The conversation works there now. It becomes a project as it is. {says}"));
    }
    // Words that stand unsent in its Terminal would be lost.
    let mut page = Page::turning(four(), Look { prompt: "And then".into(), ..look(Goes::Stays) }, None);
    assert!(page.ready("Turn into Project"));
    page.own(None);
    page.name("else");
    assert_eq!((page.says().bad, page.step().as_deref()), (false, Some("Show Terminal")));
    assert_eq!(page.tells(), "There is unsent text in the Terminal's own prompt.");
    // Where nobody can see whether any do, that is said beside what stops, and
    // its person decides.
    let mut page = Page::turning(four(), Look { unseen: true, ..look(Goes::Stays) }, None);
    assert_eq!(page.tells(), "The conversation works there now. It becomes a project as it is.");
    page.own(None);
    page.name("else");
    assert_eq!((page.tells().as_str(), page.ready("Turn into Project")), ("A new folder, empty, with Git. npm run dev stops with it. Moonship cannot see whether something is typed there and not sent.", true));
}

#[test]
fn of_several_folders_the_last_is_offered_and_another_can_be_chosen() {
    let mut page = Page::turning(four(), made(&["photo-gallery", "photo-names"]), None);
    let offered = |page: &Page| { let turn = page.aim.turn.as_ref().unwrap(); (leaf(&turn.offered().unwrap().0.folder).to_owned(), turn.offers()) };
    assert_eq!((page.named().as_str(), offered(&page)), ("photo-gallery", ("photo-gallery".to_owned(), "Made in this conversation, 1 more".to_owned())));
    page.does(Do::Own(1));
    assert_eq!((page.named().as_str(), page.ready("Turn into Project"), offered(&page).0), ("photo-names", true, "photo-names".to_owned()));
    assert_eq!(page.aim.owns(), [("/Users/ada/Developer/photo-gallery".to_owned(), false), ("/Users/ada/Developer/photo-names".to_owned(), true)]);
    // Beside a new one it is still the one that was chosen.
    page.own(None);
    assert_eq!(offered(&page).0, "photo-names");
}

#[test]
fn a_folder_that_is_in_the_projects_by_now_is_moved_to_and_none_is_made_of_it_again() {
    let mut there = four();
    there[0].add("photo-names", "main", "", "");
    let of = Of { id: "local-4".into(), name: "photo-names".into(), work: None };
    let page = Page::turning(there, Look { project: Some(of), ..made(&["photo-names"]) }, Some("/Users/ada/Developer/photo-names"));
    assert_eq!((page.aim.kind, page.named().as_str(), page.ready("Move to It")), (Kind::Existing, "photo-names", true));
    assert_eq!(page.to().as_deref(), Some(r#"{"to":"project","id":"local-4"}"#));
    // It works in a piece of work of a project: that very one is chosen.
    let of = Of { id: "local-0".into(), name: "orbit".into(), work: Some("local-9".into()) };
    let own = vec![Own { folder: "/Users/ada/work/orbit-login".into(), how: How::Works, git: true, goes: Goes::Stays }];
    let page = Page::turning(four(), Look { project: Some(of), own, now: "/Users/ada/work/orbit-login".into(), ..Look::default() }, None);
    assert_eq!((page.aim.kind, page.named().as_str(), page.aim.turn.as_ref().unwrap().work.as_deref()), (Kind::Existing, "orbit", Some("local-9")));
}

#[test]
fn a_conversation_of_a_project_goes_to_another_one_that_its_person_chooses() {
    let within = || Look { agent: "Claude".into(), now: "/Users/ada/Developer/orbit".into(), within: Some("orbit".into()), ..Look::default() };
    let mut page = Page::turning(four(), within(), None);
    assert_eq!((page.aim.kind, page.step().as_deref(), page.to()), (Kind::Existing, Some("Choose a Project"), None));
    page.aim.project(HERE, "/Users/ada/Developer/notes");
    assert!(page.ready("Move to It"));
    assert_eq!(page.tells(), "The conversation goes on there. What it changed stays in orbit.");
    page.aim.project(HERE, "/Users/ada/Developer/orbit");
    assert_eq!((page.tells().as_str(), page.step().as_deref()), ("The conversation works there now.", Some("Choose Another")));
}

#[test]
fn where_nothing_says_which_folder_it_works_in_neither_is_chosen_for_it() {
    let mut page = Page::turning(four(), Look { now: String::new(), ..made(&["photo-names"]) }, None);
    assert!(page.aim.turn.as_ref().unwrap().neither());
    assert_eq!((page.step().as_deref(), page.to()), (Some("Choose a Folder"), None));
    page.does(Do::Own(0));
    assert!(page.ready("Turn into Project"));
    // A name that is written is for a new one.
    let mut page = Page::turning(four(), Look { now: String::new(), ..made(&["photo-names"]) }, None);
    page.name("photos");
    assert_eq!((page.way().as_str(), page.ready("Turn into Project")), ("~/Developer/photos", true));
}

#[test]
fn how_a_conversation_goes_on_is_known_for_every_place_it_can_go_to() {
    let own = |goes| vec![Own { folder: "/Users/ada/Developer/orbit".into(), how: How::Works, git: true, goes }];
    let page = Page::turning(four(), Look { own: own(Goes::Stays), now: "/Users/ada/Developer/orbit".into(), goes: Goes::Summary, ..Look::default() }, None);
    let all = world(&page.computers);
    // In the folder it works in it is not touched, in a branch of that it is.
    assert_eq!([Into::Folder, Into::Branch].map(|into| page.aim.goes_on(&all, &into)), [Goes::Stays, Goes::Summary]);
    let mut page = Page::turning(four(), Look { goes: Goes::Summary, ..made(&["photo-names"]) }, None);
    assert_eq!(page.aim.goes_on(&world(&page.computers), &Into::Folder), Goes::Whole);
    page.own(None);
    assert_eq!(page.aim.goes_on(&world(&page.computers), &Into::Folder), Goes::Summary);
}
