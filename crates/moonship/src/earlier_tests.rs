//! Files as earlier versions wrote them, read by the readers of today. Each is
//! written out here from the writer of the version that it names, and not by the
//! one of today, which may have changed together with its reader.
//! `tools/old-versions.py` has the old programs themselves write what a server
//! writes; what only a window or a phone has written is here and nowhere else.
use crate::{layout::Layout, restore, wire::Writer};

/// The id of a work, as projects have them.
const WORK: &str = "0123456789abcdef0123456789abcdef";

/// What 0.25.0 kept of `tabs` Terminals for the time after a restart: a layout
/// of version 8, in which each is in a Split with the one before it, by turns
/// beside and below it, so that none of the Splits lies flat in another.
fn tabs_of_0_25(tabs: u32) -> Vec<u8> {
    let mut layout = Writer::default();
    layout.tag(8).u32(1);
    for id in 1..tabs {
        layout.u32(if id % 2 == 1 { 1 } else { 2 }).u32(2).u32(0).u32(id).u64(1);
    }
    layout.u32(0).u32(tabs);
    for _ in 1..tabs {
        layout.u64(1);
    }
    // Pinned, unseen, parents, judged, focus, marks, programs, inferred, fronts,
    // gone, folders, tokens and resumes: none of each.
    for _ in 0..13 {
        layout.u32(0);
    }
    layout.u32(1).u32(1).str("Saved name");
    let mut saved = Writer::default();
    saved.tag(1).u32(42).u64(123).bytes(&layout.finish());
    saved.finish()
}

#[test]
fn tabs_of_0_25_come_back_with_their_name_and_each_split() {
    for tabs in [1, 2, 65] {
        let saved = restore::decode(&tabs_of_0_25(tabs)).unwrap();
        assert_eq!(saved.owner, (42, 123));
        assert_eq!(saved.layout.name(1), "Saved name");
        assert_eq!(saved.layout.terminals(), (1..=tabs).collect::<Vec<_>>());
    }
}

/// A layout of version 15, with all that was added at its end until then.
#[test]
fn an_agent_of_0_25_comes_back_in_its_work_under_its_profile() {
    let mut layout = Writer::default();
    layout.tag(15).u32(1).u32(0).u32(7);
    for _ in 0..10 {
        layout.u32(0);
    }
    layout.u32(1).u32(7).str("/work/app").u32(0);
    let argv = ["claude".to_owned(), "--resume".into(), "00112233-4455-6677-8899-aabbccddeeff".into()];
    layout.u32(1).u32(7).u32(1).u32(87).u64(100).u32(1).u32(501).u64(5).strs(&argv).str("").str("/work/app");
    layout.u32(1).u32(7).str("Build");
    // Consultations, questions that are open and that are over, launches.
    layout.u32(0).u32(0).u32(0).u32(0);
    layout.u32(1).u32(7).str(WORK).u32(0).u32(1).u32(7).str("claude@work").str("");
    let mut saved = Writer::default();
    saved.tag(1).u32(42).u64(123).bytes(&layout.finish());
    let layout: Layout = restore::decode(&saved.finish()).unwrap().layout;
    assert_eq!((layout.name(7), layout.profile(7)), ("Build", "claude@work"));
    assert_eq!(layout.workspaces[&7], WORK);
    assert_eq!(layout.resumes(7).next().unwrap().argv, argv);
}

/// Before rows had the times at which they were put away, and before the bell
/// told of where something came from.
#[test]
fn what_was_put_away_and_the_notifications_of_0_29_read() {
    let mut list = Writer::default();
    list.tag(1).u32(42).u64(123).u32(1).u32(0).str(WORK).u32(2).u64(0).u64(14).u32(0);
    list.u32(1).str(WORK).u32(1).str(WORK).u64(12);
    let (rows, whole) = crate::rows::Rows::decode(&list.finish()).unwrap();
    let row = crate::rows::Row::Workspace(WORK.into());
    assert!(whole && rows.muted(&row) && rows.mark(&row).is_some());

    let mut bell = Writer::default();
    bell.tag(1).u32(42).u64(123).u64(1).u32(1);
    bell.u64(1).u32(0).str("Finished").str("Result").str(WORK).u32(7).str("").str("").str("").u64(12).u32(0);
    let (notices, owner, whole) = crate::notifications::Notices::decode(&bell.finish()).unwrap();
    assert!(whole && owner == (42, 123) && notices.unread() == 1);
    assert_eq!(notices.all().next().unwrap().title, "Finished");
}

#[test]
fn settings_profiles_and_a_chat_of_0_25_read() {
    let font = if cfg!(target_os = "macos") { "Menlo" } else { "monospace" };
    let file = format!("theme = light/dark\nfont = {font}\nfont-size = 14\nsounds = off\nupdates = check\noption = automatic\nfolder = ~\nagents-open-as = chat\n");
    let (settings, problems) = crate::settings::Settings::parse_in(&file, &Default::default(), None);
    assert!(problems.is_empty(), "{problems:?}");
    assert!(settings.chat && !settings.sounds && settings.updates.name() == "check");

    let profiles = crate::profiles::Profiles::parse("[pi@quick]\nmodel = small\n\n[agy@fast]\narguments = --mode auto\n");
    assert!(profiles.problems.is_empty(), "{:?}", profiles.problems);
    assert_eq!((profiles.list.len(), profiles.list[0].model.as_str()), (2, "small"));

    // The same message once more is the same one, as it stands by then.
    let chat = br#"{"agent":"claude","session":"a"}
{"id":"i1","kind":"user","at":1,"text":"hi","state":"sending"}
{"session":"b"}
{"id":"i1","kind":"user","at":1,"text":"hi","state":"sent"}
"#;
    let (head, items) = crate::chat::journal::read(&chat[..]).unwrap();
    assert_eq!((head.str("session"), items.len(), items[0].str("state")), (Some("b"), 1, Some("sent")));
}

/// Before projects had the list of those opened lately.
#[test]
fn what_was_set_for_a_project_in_0_29_reads() {
    let file = r#"{"version":1,"all":{"projects":"","byOwner":false,"workspaces":"/work/trees","cleanup":{},"user":""},"projects":{"/work/app":{"name":"App","color":"blue","mark":"","workspaces":"","start":"","shared":[],"variables":[["LANG","C"]],"cleanup":{},"first":"","remote":"","device":0,"inode":0,"tips":"","formerly":[]}}}
"#;
    let store = crate::projects::settings::Store::parse(file);
    assert_eq!(store.workspaces_of("/work/app").0, "/work/trees");
    assert_eq!(store.projects["/work/app"].name, "App");
    assert!(store.text().contains(r#"["LANG","C"]"#));
}

/// Its owner is the Keeper 42, begun at 123.
#[test]
fn when_a_person_was_last_here_by_0_54_is_known_to_the_same_keeper_alone() {
    let file = br#"{"version":1,"owner":"KgAAAHsAAAAAAAAA","phones":[],"ended":[],"used":555}"#;
    let read = |owner| String::from_utf8(crate::alerts::Alerts::decode(file, owner).unwrap().encode(owner)).unwrap();
    assert_eq!(read((42, 123)).as_bytes(), file);
    assert!(!read((43, 124)).contains("used"));
}

#[test]
fn browser_profiles_and_the_welcome_page_of_0_29_read() {
    let file = "moonship browser profiles 1\ndefault-folder\tDefault\nnew-pages\tp12345678\nprofile\tp12345678\t2\tProfile1\tWork\nproject\tlocal\t/work/app\tp12345678\n";
    assert_eq!(crate::app::browser_profiles::Profiles::read(file).text(), file);

    use crate::app::welcome::state::{Shown, State, Step};
    let state = State::parse("# What Moonship's Welcome page keeps of itself.\nshown = closed\nchose = agents look\n");
    assert_eq!(state, State { shown: Shown::Closed, chose: vec![Step::Agents, Step::Look] });
}

#[test]
fn the_mcp_servers_of_0_40_read_and_are_written_as_they_were() {
    let file = r#"{
  "mcp": 1,
  "servers": [
    {
      "name": "files",
      "command": [
        "/bin/echo"
      ],
      "variables": {},
      "hidden": [],
      "off": [],
      "revision": 1
    }
  ],
  "own": {},
  "written": []
}
"#;
    assert_eq!(crate::mcp_list::List::parse(file).unwrap().text(), file);
}

#[test]
fn the_way_to_a_computer_of_0_58_reads_and_is_written_as_it_was() {
    let file = r#"{"id":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","at":["192.0.2.7:47762"],"names":["box.local:47762"],"relay":""}"#;
    let told = crate::chat::js::J::parse(file).unwrap();
    assert_eq!(crate::road::way::Way::read(&told).unwrap().json().text(), file);
}

/// Their readers find these by the folders of the process: so they are read in a
/// process of its own, with folders of its own.
#[test]
fn what_lies_beside_the_list_of_projects_is_found_and_read() {
    use std::{fs, process::Command};
    const ROOT: &str = "/work/app";
    const LAB: &str = "MOONSHIP_TEST_LAB";
    if std::env::var_os(LAB).is_some() {
        let setup = crate::projects::setup::load();
        assert!(setup[ROOT].on && setup[ROOT].command == "echo build");
        let started = crate::projects::started::load().row(ROOT);
        assert!(started.contains("pi@quick") && started.contains("branch"), "{started}");
        assert_eq!(crate::projects::actions::load()[ROOT].actions[0].command, "echo test");
        assert_eq!(crate::hearing::keys::get("openai").as_deref(), Some("dummy"));
        assert!(crate::app::theme::available_names().iter().any(|name| name == "DuskLab"));
        return;
    }
    let lab = std::env::temp_dir().join(format!("moonship-earlier-{}", std::process::id()));
    for folder in ["home", "tmp", "run", "state", "config/themes"] {
        fs::create_dir_all(lab.join(folder)).unwrap();
    }
    let put = |name: &str, text: &str| restore::write(&lab.join(name), text.as_bytes()).unwrap();
    // 0.25.0: what runs in new work, and a theme that was brought in from Ghostty.
    put("state/restore.setup", "{\"version\":1,\"projects\":{\"/work/app\":{\"command\":\"echo build\",\"on\":true,\"from\":\"\"}}}\n");
    put("config/themes/DuskLab", "background = #101010\nforeground = #eeeeee\n");
    // 0.27.0: with what work was begun the last time.
    put("state/restore.started", "{\"version\":1,\"computer\":\"pi@quick\",\"projects\":{\"/work/app\":{\"profile\":\"pi@quick\",\"place\":\"branch\"}}}\n");
    // 0.29.0: the actions of a project.
    put("state/restore.actions", "{\"version\":1,\"projects\":{\"/work/app\":{\"actions\":[{\"name\":\"Check\",\"command\":\"echo test\",\"icon\":\"test\"}],\"allowed\":[],\"last\":\"\",\"seen\":[]}}}\n");
    // 0.30.0: the keys of what hears, where a computer has no keychain.
    put("config/voice-keys", "# Keys for the services that hear what you say. Kept for you alone.\nopenai = dummy\n");
    let said = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "earlier_tests::what_lies_beside_the_list_of_projects_is_found_and_read"])
        .env_clear()
        .envs([(LAB, lab.clone()), ("HOME", lab.join("home")), ("TMPDIR", lab.join("tmp")), ("MOONSHIP_RUNTIME_DIR", lab.join("run"))])
        .envs([("MOONSHIP_RESTORE", lab.join("state/restore")), ("MOONSHIP_SETTINGS", lab.join("config/settings"))])
        .output()
        .unwrap();
    fs::remove_dir_all(&lab).unwrap();
    assert!(said.status.success() && String::from_utf8_lossy(&said.stdout).contains("1 passed"), "{said:?}");
}
