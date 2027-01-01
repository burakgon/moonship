//! Several Git repositories in one project and one piece of work, through
//! the real CLI, Core and worker: what is kept, what a list tells, which
//! words take a repository's id, and what an earlier Moonship makes of it.
use super::*;
use std::collections::BTreeMap;
use std::path::Path;

/// The list, a repository's changes and a deletion as they are told, which
/// the phones' own tests read too.
const TOLD: &str = include_str!("../repositories/told.json");

/// A folder with a repository of one commit in it.
pub(super) fn repository(host: &Host, path: &str, branch: &str) -> PathBuf {
    let folder = host.0.join(path);
    std::fs::create_dir_all(&folder).unwrap();
    git(&folder, &["init", "--quiet", "-b", branch]);
    git(&folder, &["commit", "--quiet", "--allow-empty", "-m", "Initial"]);
    folder
}

/// The rows of a list, each whole.
pub(super) fn rows(list: &str) -> Vec<String> {
    let (_, rows) = list.split_once(r#""workspaces":["#).unwrap_or_else(|| panic!("{list}"));
    let (rows, _) = rows.split_once(r#"],"bots":"#).unwrap_or_else(|| panic!("{list}"));
    let mut all = Vec::new();
    let (mut depth, mut text, mut from) = (0, false, 0);
    for (at, byte) in rows.bytes().enumerate() {
        match byte {
            b'"' => text = !text,
            b'{' if !text => {
                if depth == 0 {
                    from = at;
                }
                depth += 1;
            }
            b'}' if !text => {
                depth -= 1;
                if depth == 0 {
                    all.push(rows[from..=at].to_owned());
                }
            }
            _ => {}
        }
    }
    all
}

/// The row whose folder is `folder`.
#[track_caller]
pub(super) fn row(list: &str, folder: &Path) -> String {
    let wanted = format!(r#","folder":"{}","git":"#, folder.display());
    rows(list).into_iter().find(|row| row.contains(&wanted)).unwrap_or_else(|| panic!("no {} in {list}", folder.display()))
}

#[track_caller]
pub(super) fn id_of(list: &str, folder: &Path) -> String {
    field(&row(list, folder), "id").to_owned()
}

pub(super) fn add(host: &Host, folder: &Path) -> String {
    id_of(&host.ok(&["projects", "add", folder.to_str().unwrap()]), folder)
}

/// An id a test gives.
pub(super) fn id(of: u8) -> String {
    format!("{of:02x}").repeat(16)
}

/// A repository of a project: its id, its folder and its flags.
pub(super) type Listed<'a> = (String, &'a Path, u32);
/// One of a work: its id, its folder and its source.
pub(super) type Part<'a> = (String, &'a Path, &'a Path);

/// The private file of the repositories, written as every version writes
/// it: what a test keeps there stands for what Moonship kept.
#[derive(Default)]
pub(super) struct Kept<'a> {
    /// Each project by its folder.
    pub projects: Vec<(&'a Path, Vec<Listed<'a>>)>,
    /// Each work by the id of its row, its project's folder and its own.
    pub works: Vec<(&'a str, &'a Path, &'a Path, Vec<Part<'a>>)>,
}

fn number(bytes: &mut Vec<u8>, n: usize) {
    bytes.extend((n as u32).to_le_bytes());
}

fn word(bytes: &mut Vec<u8>, text: &str) {
    number(bytes, text.len());
    bytes.extend(text.bytes());
}

impl Kept<'_> {
    fn bytes(&self) -> Vec<u8> {
        let path = |bytes: &mut Vec<u8>, path: &Path| word(bytes, path.to_str().unwrap());
        let mut body = vec![1];
        number(&mut body, self.projects.len());
        for (root, listed) in &self.projects {
            path(&mut body, root);
            number(&mut body, listed.len());
            for (id, folder, flags) in listed {
                word(&mut body, id);
                path(&mut body, folder);
                number(&mut body, *flags as usize);
            }
        }
        number(&mut body, self.works.len());
        for (row, root, place, parts) in &self.works {
            word(&mut body, row);
            path(&mut body, root);
            path(&mut body, place);
            number(&mut body, parts.len());
            for (id, folder, source) in parts {
                word(&mut body, id);
                path(&mut body, folder);
                path(&mut body, source);
            }
        }
        let mut whole = Vec::new();
        number(&mut whole, body.len());
        whole.extend(body);
        whole
    }

    /// Kept while no Core runs: the next one reads it.
    pub fn keep(&self, host: &Host) {
        host.ok(&["shutdown"]);
        write(&file(host), &self.bytes());
    }
}

fn file(host: &Host) -> PathBuf {
    host.0.join("state/restore.projects.repositories")
}

fn write(file: &Path, bytes: &[u8]) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(file, bytes).unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// What the Core answers its worker: the text, or why not.
pub(super) fn asked(host: &Host, args: &[&str]) -> Result<String, String> {
    let frame = host.core(args);
    let text = String::from_utf8(frame[5..].to_vec()).unwrap();
    match frame[0] {
        18 => Ok(text),
        _ => Err(text),
    }
}

/// The ids and the folders of a test as any computer's: `/home/dev`, and
/// ids counted as they come.
fn as_told(host: &Host, text: &str) -> String {
    let text = text.replace(host.0.to_str().unwrap(), "/home/dev");
    let mut ids = BTreeMap::new();
    let mut parts: Vec<String> = text.split('"').map(str::to_owned).collect();
    for part in parts.iter_mut().filter(|part| part.len() == 32 && part.bytes().all(|b| b.is_ascii_hexdigit())) {
        let next = ids.len() + 1;
        *part = format!("{:032}", ids.entry(part.clone()).or_insert(next));
    }
    parts.join("\"")
}

/// The rows of one of the lists of [`TOLD`], each on a line of its own.
fn told(case: &str) -> Vec<String> {
    let (_, list) = TOLD.split_once(&format!("\"{case}\": {{\"version\":1,\"workspaces\":[\n")).unwrap_or_else(|| panic!("no {case}"));
    let (rows, _) = list.split_once("\n],\"bots\":").unwrap();
    rows.lines().map(|row| row.trim_end_matches(',').to_owned()).collect()
}

/// A project of each shape with a work of it, laid out as Moonship lays it
/// out. The names of the lists of [`TOLD`], each with what its host lists.
fn shapes() -> Vec<(&'static str, Host)> {
    let work = |host: &Host, source: &Path, folder: &str| {
        let folder = host.0.join(folder);
        std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
        git(source, &["worktree", "add", "--quiet", "-b", "ms/fix", folder.to_str().unwrap()]);
        folder
    };
    let mut all = Vec::new();

    // A repository, and one beside it that a person added.
    let host = Host::new();
    let (web, server) = (repository(&host, "web", "main"), repository(&host, "server", "develop"));
    let place = host.0.join("Moonship Workspaces/web-0000/fix");
    let (first, second) = (work(&host, &web, "Moonship Workspaces/web-0000/fix/web"), work(&host, &server, "Moonship Workspaces/web-0000/fix/server"));
    add(&host, &web);
    let row = add(&host, &first);
    Kept { projects: vec![(&web, vec![(id(0xa1), &server, 0)])], works: vec![(&row, &web, &place, vec![(id(0xa2), &second, &server)])] }.keep(&host);
    all.push(("beside", host));

    // A folder without Git, with those found in it.
    let host = Host::new();
    let (api, web) = (repository(&host, "acme/api", "main"), repository(&host, "acme/web", "main"));
    let (acme, place) = (host.0.join("acme"), host.0.join("Moonship Workspaces/acme-0000/fix"));
    let (first, second) = (work(&host, &api, "Moonship Workspaces/acme-0000/fix/api"), work(&host, &web, "Moonship Workspaces/acme-0000/fix/web"));
    add(&host, &acme);
    let row = add(&host, &place);
    Kept {
        projects: vec![(&acme, vec![(id(0xb1), &api, 4), (id(0xb2), &web, 4)])],
        works: vec![(&row, &acme, &place, vec![(id(0xb3), &first, &api), (id(0xb4), &second, &web)])],
    }
    .keep(&host);
    all.push(("inside a folder", host));

    // A repository with another in it, and one that is gone.
    let host = Host::new();
    let (app, engine) = (repository(&host, "app", "main"), repository(&host, "app/engine", "main"));
    let gone = host.0.join("site");
    add(&host, &app);
    Kept { projects: vec![(&app, vec![(id(0xc1), &engine, 0), (id(0xc2), &gone, 1)])], works: vec![] }.keep(&host);
    all.push(("inside a repository", host));

    // One repository, and a folder without any.
    let host = Host::new();
    let (orbit, notes) = (repository(&host, "orbit", "main"), host.0.join("notes"));
    std::fs::create_dir(&notes).unwrap();
    add(&host, &orbit);
    add(&host, &notes);
    all.push(("one", host));
    all
}

#[test]
fn a_list_tells_the_repositories_of_every_shape_as_the_phones_tests_have_them() {
    for (case, host) in shapes() {
        let list = host.ok(&["projects", "list"]);
        assert_eq!(rows(&as_told(&host, &list)), told(case), "{case}");
        assert!(list.contains(r#""projectRepositories":true"#) && !list.contains("repositoriesUnread"), "{list}");
        // The same over a Bridge, as a phone asks it.
        let here = Host::new();
        here.bridge_to(&host);
        assert_eq!(here.ok(&["--on", "studio", "projects", "list"]), list);
    }
}

#[test]
fn a_project_with_one_repository_writes_no_file_and_its_rows_are_as_they_were() {
    let host = Host::new();
    let (repo, own) = host.saved_repo();
    let notes = host.0.join("Notes");
    std::fs::create_dir(&notes).unwrap();
    let plain = add(&host, &notes);
    // As it was once arranged by hand.
    super::order::arranged(&host, &[("", &[(notes.to_str().unwrap(), &[plain.as_str()])]), ("", &[(repo.to_str().unwrap(), &[own.as_str()])])]);
    host.ok(&["projects", "create", &own, "Fix login"]);
    host.ok(&["projects", "open", &own]);
    let list = host.ok(&["projects", "list"]);
    let made = list.split(r#"{"id":""#).find(|row| row.contains(r#""name":"Fix login""#)).unwrap();
    let (work, folder, port) = (&made[..32], field(made, "folder"), integer(made, "port"));
    let started = list.split_once(r#","lastStart":{"#).map_or(String::new(), |(_, rest)| format!(r#","lastStart":{{{}}}"#, rest.split_once('}').unwrap().0));
    let (home, branch) = (host.0.display(), field(made, "branch"));
    // To the byte, as Moonship told them before it kept repositories, but that
    // a person named the last one (0.50).
    assert_eq!(
        rows(&list),
        [
            format!(r#"{{"id":"{plain}","project":"Notes","root":"{home}/Notes","name":"Notes","folder":"{home}/Notes","git":false,"branch":"","stage":"doing","terminals":[],"issue":"","added":1}}"#),
            format!(r#"{{"id":"{own}","project":"Orbit","root":"{home}/Orbit","name":"main","folder":"{home}/Orbit","git":true,"branch":"main","stage":"doing","terminals":[2],"issue":""{started},"added":0}}"#),
            format!(r#"{{"id":"{work}","project":"Orbit","root":"{home}/Orbit","name":"Fix login","folder":"{folder}","git":true,"branch":"{branch}","stage":"doing","terminals":[1],"issue":"","deletable":true,"named":true,"port":{port},"added":2}}"#),
        ]
    );
    assert_eq!(list.matches("epositories").count(), 1, "{list}");
    // Nor does anything else of it write one.
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "list"]), list);
    host.ok(&["close", "1"]);
    host.ok(&["projects", "delete", work, field(&host.ok(&["projects", "delete", work]), "key")]);
    host.ok(&["projects", "forget", &plain]);
    host.ok(&["shutdown"]);
    host.ok(&["projects", "list"]);
    assert!(!file(&host).exists());
}

/// What Moonship 0.39 reads of the Core's private list, kept from it: the
/// saved rows by id and folder, with their titles, and which of the parts
/// after the names it found, each read as it read it then.
fn read_by_0_39(frame: &[u8]) -> (Vec<(String, String, String)>, Vec<u32>) {
    struct At<'a>(&'a [u8]);
    impl<'a> At<'a> {
        fn take(&mut self, n: usize) -> &'a [u8] {
            let (head, tail) = self.0.split_at(n);
            self.0 = tail;
            head
        }
        fn u32(&mut self) -> u32 {
            u32::from_le_bytes(self.take(4).try_into().unwrap())
        }
        fn bytes(&mut self) -> &'a [u8] {
            let n = self.u32() as usize;
            self.take(n)
        }
        fn str(&mut self) -> String {
            String::from_utf8(self.bytes().to_vec()).unwrap()
        }
    }
    assert_eq!(frame[0], 25);
    let mut at = At(&frame[1..]);
    let n = at.u32();
    let mut rows: Vec<_> = (0..n)
        .map(|_| {
            let (id, folder) = (at.str(), at.str());
            let _stage_and_issue = (at.str(), at.str());
            for _ in 0..at.u32() {
                at.u32();
            }
            (id, folder, String::new())
        })
        .collect();
    let _bots = at.str();
    assert_eq!(at.u32(), 1);
    for row in &mut rows {
        assert!(at.u32() <= 1);
        row.2 = at.str();
    }
    let mut known = Vec::new();
    while !at.0.is_empty() {
        let tag = at.u32();
        let mut part = At(at.bytes());
        match tag {
            // What is without a project.
            1 => {
                for _ in 0..part.u32() {
                    let _row = (part.str(), part.str(), part.str());
                    for _ in 0..part.u32() {
                        part.u32();
                    }
                }
            }
            // How the list is arranged.
            2 => {
                let added = part.u32();
                assert!(added == 0 || added == n);
                part.take(added as usize * 4);
                for _ in 0..part.u32() {
                    let _group = (part.str(), part.str(), part.str());
                    for _ in 0..part.u32() {
                        part.str();
                    }
                }
            }
            // The ports of its folders.
            3 => {
                for _ in 0..part.u32() {
                    let _ten = (part.str(), part.u32());
                }
            }
            _ => continue,
        }
        assert!(part.0.is_empty(), "more in part {tag} than 0.39 reads");
        known.push(tag);
    }
    (rows, known)
}

#[test]
fn a_list_with_section_four_is_read_by_a_window_from_before() {
    for (case, host) in shapes() {
        let list = host.ok(&["projects", "list"]);
        let frame = host.core(&["with-temps", "list"]);
        let (read, known) = read_by_0_39(&frame);
        let listed: Vec<_> = rows(&list).iter().map(|row| (field(row, "id").to_owned(), field(row, "folder").to_owned(), String::new())).collect();
        // How the list was arranged by hand is told no more.
        assert_eq!((read, known), (listed, vec![1, 3]), "{case}");
        // What it does not know comes last: this part, as the file has it,
        // and one with nothing in it for each thing the Core can: to keep the
        // updates of its agents, to sign one in for a window elsewhere, and to
        // bring Moonship up to date.
        let kept = std::fs::read(file(&host)).ok().map_or_else(|| vec![0; 8], |bytes| bytes[5..].to_vec());
        let mut last = Vec::new();
        number(&mut last, 4);
        number(&mut last, kept.len());
        last.extend(&kept);
        for can in [5, 6, 10] {
            number(&mut last, can);
            number(&mut last, 0);
        }
        // And after them, once the Core looked at its agents, how they are
        // set up.
        let told = br#"{"later":false,"profiles":[]}"#;
        let mut whole = last.clone();
        number(&mut whole, 8);
        number(&mut whole, told.len());
        whole.extend(told);
        // Last of all what went to a project, and what was made without one.
        let turns = br#"{"made":[],"moved":[]}"#;
        for part in [&mut last, &mut whole] {
            number(part, 14);
            number(part, turns.len());
            part.extend(turns);
        }
        // But for the one of which project each piece of work is that has a
        // folder of its own (0.61.1).
        let of_16 = |at: &usize| frame[*at..].starts_with(&[16, 0, 0, 0]) && frame[at + 4..].first_chunk().is_some_and(|len| at + 8 + u32::from_le_bytes(*len) as usize == frame.len());
        let frame = &frame[..(0..frame.len()).find(of_16).unwrap_or(frame.len())];
        assert!(frame.ends_with(&last) || frame.ends_with(&whole), "{case}");
        // And one that asks for no more than the saved is told nothing of it.
        for word in ["with-tasks", "with-titles"] {
            let (read, known) = read_by_0_39(&host.core(&[word, "list"]));
            assert_eq!((read.len(), known), (rows(&list).len(), vec![]), "{case}");
        }
    }
}

/// Whether the names in `folder` can be read; what stands in it can.
fn listing(folder: &Path, readable: bool) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(if readable { 0o755 } else { 0o311 })).unwrap();
}

#[test]
fn an_earlier_version_sees_one_repository_and_its_removal_leaves_every_folder() {
    let mut all = shapes();
    let (_, above) = all.remove(1);
    let (_, beside) = all.remove(0);
    for (host, work) in [(&beside, "Moonship Workspaces/web-0000/fix/web"), (&above, "Moonship Workspaces/acme-0000/fix")] {
        let folder = host.0.join(work);
        let list = host.ok(&["projects", "list"]);
        let told = row(&list, &folder);
        assert!(told.contains(r#""deletable":true"#) && told.contains(r#""place":"#), "{told}");
        // An earlier Moonship on this computer knows nothing of the file,
        // and looks for no repository in a folder: this one finds none in
        // one whose names it cannot read.
        host.ok(&["shutdown"]);
        let kept = std::fs::read(file(host)).unwrap();
        let away = host.0.join("state/away");
        std::fs::rename(file(host), &away).unwrap();
        // Its copy would be taken in its place.
        std::fs::remove_file(file(host).with_extension("repositories.flushed")).unwrap();
        let acme = host.0.join("acme");
        if acme.exists() {
            listing(&acme, false);
        }
        let list = host.ok(&["projects", "list"]);
        let id = id_of(&list, &folder);
        let told = row(&list, &folder);
        // The work is a worktree of its first repository, or a folder as
        // it is; neither is one it made.
        assert_eq!(told.contains(r#""git":true,"branch":"ms/fix""#), host.0.join("web").exists(), "{told}");
        assert!(!told.contains("deletable") && !told.contains("place") && !list.contains(r#""repositories":"#), "{list}");
        let plan = host.ok(&["projects", "delete", &id]);
        assert!(plan.contains(r#""folder":"kept""#) && plan.contains(r#""lost":[]"#), "{plan}");
        host.ok(&["projects", "delete", &id, field(&plan, "key")]);
        assert!(folder.is_dir() && !file(host).exists());
        // Back on this version all is there but the row it took out.
        host.ok(&["shutdown"]);
        if acme.exists() {
            listing(&acme, true);
        }
        std::fs::rename(&away, file(host)).unwrap();
        assert_eq!(std::fs::read(file(host)).unwrap(), kept);
        let list = host.ok(&["projects", "list"]);
        assert_eq!((rows(&list).len(), list.matches(r#""repositories":"#).count()), (1, 1), "{list}");
        assert!(!list.contains(r#""place":"/"#), "{list}");
        for part in std::fs::read_dir(folder.parent().unwrap().join(if work.ends_with("web") { "" } else { "fix" })).unwrap().flatten() {
            assert!(part.path().join(".git").is_file(), "{}", part.path().display());
        }
    }
}

#[test]
fn a_repository_is_asked_for_by_its_id_as_a_workspace_is() {
    let mut all = shapes();
    let (_, host) = all.remove(1);
    let list = host.ok(&["projects", "list"]);
    let (acme, work) = (host.0.join("acme"), host.0.join("Moonship Workspaces/acme-0000/fix"));
    let (own, row) = (id_of(&list, &acme), id_of(&list, &work));
    let path = |path: &Path| Ok(path.to_str().unwrap().to_owned());
    // Who knows of no other repository is shown the first; Files reads the
    // folder itself, with what stands beside them.
    assert_eq!((asked(&host, &["folder", &own]), asked(&host, &["place", &own])), (path(&acme.join("api")), path(&acme)));
    assert_eq!((asked(&host, &["folder", &row]), asked(&host, &["place", &row])), (path(&work.join("api")), path(&work)));
    for word in ["folder", "place"] {
        assert_eq!(asked(&host, &[word, &id(0xb2)]), path(&acme.join("web")));
        assert_eq!(asked(&host, &[word, &id(0xb4)]), path(&work.join("web")));
    }
    // It is told with its row: by name, and all of them together.
    host.ok(&["projects", "rename", &row, "Fix login"]);
    assert_eq!((asked(&host, &["ship-name", &id(0xb4)]), asked(&host, &["ship-name", &id(0xb2)])), (Ok("Fix login".into()), Ok(String::new())));
    let lines = [&row, work.to_str().unwrap(), acme.to_str().unwrap(), work.to_str().unwrap(), &id(0xb3), work.join("api").to_str().unwrap(), acme.join("api").to_str().unwrap(), &id(0xb4), work.join("web").to_str().unwrap(), acme.join("web").to_str().unwrap()].join("\n");
    assert_eq!((asked(&host, &["repositories-of", &row]), asked(&host, &["repositories-of", &id(0xb4)])), (Ok(lines.clone()), Ok(lines)));
    // Git's words take it too, each in its own folder.
    std::fs::write(work.join("web/new"), "one\n").unwrap();
    let ship = |id: &str| host.ok(&["projects", "ship", id]);
    assert!(ship(&id(0xb4)).contains(r#""git":true,"branch":"ms/fix""#) && ship(&id(0xb4)).contains(r#""files":1,"added":1"#), "{}", ship(&id(0xb4)));
    assert!(ship(&row).contains(r#""git":true,"branch":"ms/fix""#) && ship(&row).contains(r#""files":0"#), "{}", ship(&row));
    // Of a project with one repository it is that one, by its row's id.
    let (_, one) = all.remove(2);
    let list = one.ok(&["projects", "list"]);
    let (orbit, notes) = (one.0.join("orbit"), one.0.join("notes"));
    let (orbit, notes, alone, plain) = (orbit.to_str().unwrap(), notes.to_str().unwrap(), id_of(&list, &orbit), id_of(&list, &notes));
    assert_eq!(asked(&one, &["repositories-of", &alone]), Ok(format!("{alone}\n{orbit}\n\n")));
    assert_eq!(asked(&one, &["repositories-of", &plain]), Ok(format!("{plain}\n{notes}\n\n")));
    assert_eq!((asked(&one, &["folder", &plain]), asked(&one, &["place", &alone])), (Ok(notes.into()), Ok(orbit.into())));
    // None of it is a command of a person's, and an id of nobody is none.
    for word in ["folder", "place", "repositories-of"] {
        assert_eq!(asked(&host, &[word, &id(0xee)]), Err("This workspace is no longer saved. Refresh Projects.".into()));
        assert_eq!(host.fails(&["projects", word, &row]).trim_end(), "moonship: Unknown Projects command.");
    }
    // One whose folder is gone says so, and the others go on.
    std::fs::rename(acme.join("web"), host.0.join("elsewhere")).unwrap();
    assert!(asked(&host, &["folder", &id(0xb2)]).unwrap_err().contains("moved or is unavailable"));
    assert_eq!(asked(&host, &["folder", &own]), path(&acme.join("api")));
    assert!(row_has(&host, &acme, r#""source":"/home/dev/acme/web","branch":"","missing":true}"#));
}

fn row_has(host: &Host, folder: &Path, text: &str) -> bool {
    row(&host.ok(&["projects", "list"]), folder).replace(host.0.to_str().unwrap(), "/home/dev").contains(text)
}

#[test]
fn a_list_of_repositories_that_does_not_read_is_left_as_it_is_and_projects_go_on_with_one() {
    let (_, host) = shapes().remove(0);
    host.ok(&["shutdown"]);
    let mut bytes = std::fs::read(file(&host)).unwrap();
    bytes[4] = 9;
    write(&file(&host), &bytes);
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""projectRepositories":true,"repositoriesUnread":true"#) && !list.contains(r#""repositories":"#), "{list}");
    let web = host.0.join("web");
    assert_eq!(asked(&host, &["repositories-of", &id_of(&list, &web)]), Ok(format!("{}\n{}\n\n", id_of(&list, &web), web.display())));
    // Whatever changes in the list meanwhile.
    host.ok(&["projects", "forget", &id_of(&list, &host.0.join("Moonship Workspaces/web-0000/fix/web"))]);
    repository(&host, "third", "main");
    add(&host, &host.0.join("third"));
    host.ok(&["shutdown"]);
    host.ok(&["projects", "list"]);
    assert_eq!(std::fs::read(file(&host)).unwrap(), bytes);
}

/// What `projects repositories FOLDER` answers: the names of those the
/// project has, and the folders of those that are only offered.
#[track_caller]
fn names(told: &str) -> (Vec<&str>, Vec<&str>) {
    let (_, own) = told.split_once(r#""repositories":["#).unwrap_or_else(|| panic!("{told}"));
    let (own, found) = own.split_once(r#"],"found":["#).unwrap_or_else(|| panic!("{told}"));
    let named = own.split(r#""name":""#).skip(1).map(|rest| rest.split_once('"').unwrap().0).collect();
    (named, found.split_once(']').unwrap().0.split(',').map(|path| path.trim_matches('"')).filter(|path| !path.is_empty()).collect())
}

/// The names a row of the list has.
fn listed(row: &str) -> Vec<String> {
    row.split_once(r#""repositories":["#).map_or_else(Vec::new, |(_, all)| all.split(r#""name":""#).skip(1).map(|rest| rest.split_once('"').unwrap().0.to_owned()).collect())
}

fn of(host: &Host, root: &Path, change: &[&str]) -> String {
    host.ok(&[&["projects", "repositories", root.to_str().unwrap()], change].concat())
}

#[track_caller]
fn refused(host: &Host, root: &Path, change: &[&str]) -> String {
    let said = host.fails(&[&["projects", "repositories", root.to_str().unwrap()], change].concat());
    said.trim_end().strip_prefix("moonship: ").unwrap_or(&said).to_owned()
}

/// Until 0.55 New Project's list of one's repositories on GitHub had the name
/// of this file: every program but the Core took the project for one of a
/// single repository, and each start of the Core told of damage that was none.
#[test]
fn the_list_of_github_takes_nothing_from_a_project_and_is_told_as_no_damage() {
    let host = Host::new();
    let (web, server) = (repository(&host, "web", "main"), repository(&host, "server", "main"));
    add(&host, &web);
    Kept { projects: vec![(&web, vec![(id(0xa1), &server, 0)])], works: vec![] }.keep(&host);
    let two = of(&host, &web, &[]);
    assert!(two.contains(server.to_str().unwrap()), "{two}");
    let kept = std::fs::read(file(&host)).unwrap();
    host.install("bin/gh", "#!/bin/sh\ncase \"$*\" in \"config get user\"*) echo ada;; *user/repos*) echo '[{\"name\":\"ada/orbit\",\"private\":true,\"about\":\"\",\"pushed\":\"\"}]';; *) exit 1;; esac\n");
    assert!(host.ok(&["projects", "repositories", "--all"]).contains("ada/orbit"));
    let github = host.0.join("state/restore.projects.github");
    assert!(github.exists() && std::fs::read(file(&host)).unwrap() == kept);
    // As a Moonship of before left it, and what that put aside.
    host.ok(&["shutdown"]);
    std::fs::copy(&github, file(&host).with_extension("repositories.aside-1")).unwrap();
    std::fs::rename(&github, file(&host)).unwrap();
    host.ok(&["projects", "list"]);
    assert_eq!(of(&host, &web, &[]), two);
    assert!(!host.ok(&["list", "notifications", "--json"]).contains("damaged"));
    let left: Vec<_> = std::fs::read_dir(host.0.join("state")).unwrap().flatten().filter(|file| file.file_name().to_string_lossy().contains(".aside-")).collect();
    assert!(std::fs::read(file(&host)).unwrap() == kept && left.is_empty(), "{left:?}");
}

#[test]
fn repositories_one_level_down_are_found_and_a_ninth_only_offers_them() {
    let host = Host::new();
    let acme = host.0.join("acme");
    for path in ["acme/web", "acme/api", "acme/old/deeper"] {
        repository(&host, path, "main");
    }
    std::fs::create_dir(acme.join("notes")).unwrap();
    // Adding the folder finds what is right beneath it.
    let list = host.ok(&["projects", "add", acme.to_str().unwrap()]);
    assert_eq!(listed(&row(&list, &acme)), ["api", "web"], "{list}");
    let told = of(&host, &acme, &[]);
    assert_eq!(names(&told), (vec!["api", "web"], vec![]));
    assert!(told.contains(r#""ticked":true"#) && told.starts_with(&format!(r#"{{"version":1,"root":"{}","repositories":["#, acme.display())), "{told}");
    // One that is cloned into it later is there once the folder is looked
    // at again, as Settings do and the next look at its changes.
    repository(&host, "acme/docs", "main");
    assert_eq!(names(&of(&host, &acme, &[])).0, ["api", "web", "docs"]);
    // Eight stay when a ninth comes: that one is offered.
    for n in 0..5 {
        repository(&host, &format!("acme/part-{n}"), "main");
    }
    assert_eq!(names(&of(&host, &acme, &[])).0.len(), 8);
    let ninth = repository(&host, "acme/zoo", "main");
    let told = of(&host, &acme, &[]);
    assert_eq!((names(&told).0.len(), names(&told).1), (8, vec![ninth.to_str().unwrap()]));
    // A folder that has nine when it is added has none by itself.
    for n in 0..9 {
        repository(&host, &format!("many/r{n}"), "main");
    }
    let many = host.0.join("many");
    let list = host.ok(&["projects", "add", many.to_str().unwrap()]);
    assert_eq!(listed(&row(&list, &many)), Vec::<String>::new());
    let told = of(&host, &many, &[]);
    assert_eq!((names(&told).0, names(&told).1.len()), (vec![], 9));
    let told = of(&host, &many, &["add", many.join("r3").to_str().unwrap()]);
    assert_eq!((names(&told).0, names(&told).1.len()), (vec!["r3"], 8));
    assert_eq!(listed(&row(&host.ok(&["projects", "list"]), &many)), ["r3"]);
    // Inside a repository others are never taken by themselves.
    let app = repository(&host, "app", "main");
    let engine = repository(&host, "app/engine", "main");
    let list = host.ok(&["projects", "add", app.to_str().unwrap()]);
    assert_eq!(listed(&row(&list, &app)), Vec::<String>::new());
    assert_eq!(names(&of(&host, &app, &[])), (vec!["app"], vec![engine.to_str().unwrap()]));
}

#[test]
fn a_project_of_an_earlier_version_gets_its_repositories_when_moonship_starts() {
    let host = Host::new();
    let acme = host.0.join("acme");
    std::fs::create_dir(&acme).unwrap();
    add(&host, &acme);
    host.ok(&["shutdown"]);
    for path in ["acme/web", "acme/api"] {
        repository(&host, path, "main");
    }
    // Nobody asks for them: the list tells them a moment after the start.
    until(|| listed(&row(&host.ok(&["projects", "list"]), &acme)) == ["api", "web"]);
}

#[test]
fn one_that_was_found_leaves_with_its_folder_and_one_a_person_added_is_told_as_gone() {
    let host = Host::new();
    let (_api, web, server) = (repository(&host, "acme/api", "main"), repository(&host, "acme/web", "main"), repository(&host, "server", "main"));
    let acme = host.0.join("acme");
    let told = || row(&host.ok(&["projects", "list"]), &acme);
    host.ok(&["projects", "add", acme.to_str().unwrap()]);
    of(&host, &acme, &["add", server.to_str().unwrap()]);
    assert_eq!(listed(&told()), ["api", "web", "server"]);
    host.ok(&["shutdown"]);
    for gone in [&web, &server] {
        std::fs::remove_dir_all(gone).unwrap();
    }
    // Looked at once Moonship has started, and not before.
    until(|| listed(&told()) == ["api", "server"]);
    assert!(told().contains(r#","missing":true}"#), "{}", told());
    // Nothing is said of what is in a folder that is away itself.
    host.ok(&["shutdown"]);
    let away = host.0.join("away");
    std::fs::rename(&acme, &away).unwrap();
    host.ok(&["projects", "list"]);
    std::thread::sleep(std::time::Duration::from_millis(1500));
    std::fs::rename(&away, &acme).unwrap();
    assert_eq!(listed(&told()), ["api", "server"]);
}

/// The project is in the list by a workspace alone, and its own folder is on
/// a drive that is away for a moment.
#[test]
fn a_drive_that_is_away_for_a_moment_costs_no_project_its_repositories() {
    let host = Host::new();
    let (web, server) = (repository(&host, "web", "main"), repository(&host, "server", "main"));
    let project = add(&host, &web);
    host.ok(&["projects", "create", &project, "Fix login"]);
    of(&host, &web, &["add", server.to_str().unwrap()]);
    host.ok(&["projects", "forget", &project]);
    let has = || names(&of(&host, &web, &[])).0 == ["web", "server"];
    let away = host.0.join("away");
    assert!(has());
    std::fs::rename(&web, &away).unwrap();
    add(&host, &repository(&host, "other", "main"));
    std::fs::rename(&away, &web).unwrap();
    assert!(has(), "{}", of(&host, &web, &[]));
    // Nor where Moonship starts meanwhile.
    std::fs::rename(&web, &away).unwrap();
    host.ok(&["shutdown"]);
    let list = host.ok(&["projects", "list"]);
    std::thread::sleep(std::time::Duration::from_millis(1500));
    add(&host, &repository(&host, "third", "main"));
    std::fs::rename(&away, &web).unwrap();
    assert!(has(), "{}", of(&host, &web, &[]));
    // Once no row is of it any more, what was kept of it is gone.
    host.ok(&["shutdown"]);
    let work = rows(&list).into_iter().find(|row| row.contains(r#""name":"Fix login""#)).unwrap()[7..39].to_owned();
    host.ok(&["projects", "forget", &work]);
    let kept = || String::from_utf8_lossy(&std::fs::read(file(&host)).unwrap()).contains(server.to_str().unwrap());
    until(|| !kept());
    assert_eq!(refused(&host, &web, &["add", server.to_str().unwrap()]), "Add this folder as a project first.");
    add(&host, &web);
    assert_eq!(names(&of(&host, &web, &[])).0, ["web"]);
}

#[test]
fn one_taken_out_is_not_found_again() {
    let host = Host::new();
    let (api, web) = (repository(&host, "acme/api", "main"), repository(&host, "acme/web", "main"));
    let acme = host.0.join("acme");
    let list = host.ok(&["projects", "add", acme.to_str().unwrap()]);
    let id = row(&list, &acme).split(r#"{"id":""#).nth(3).unwrap()[..32].to_owned();
    let told = of(&host, &acme, &["remove", web.to_str().unwrap()]);
    assert_eq!(names(&told), (vec!["api"], vec![web.to_str().unwrap()]));
    assert!(web.join(".git").is_dir());
    // Not by another look, nor by the one after a start.
    assert_eq!(names(&of(&host, &acme, &[])).0, ["api"]);
    host.ok(&["shutdown"]);
    host.ok(&["projects", "list"]);
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert_eq!(names(&of(&host, &acme, &[])), (vec!["api"], vec![web.to_str().unwrap()]));
    // A person puts it back, as the one it was.
    let told = of(&host, &acme, &["add", web.to_str().unwrap()]);
    assert_eq!((names(&told).0, field(&told, "added")), (vec!["api", "web"], id.as_str()));
    // By its id too, and so does one that stands elsewhere: Undo brings it
    // back with what was written for it.
    let elsewhere = repository(&host, "server", "main");
    let told = of(&host, &acme, &["add", elsewhere.to_str().unwrap()]);
    let server = field(&told, "added").to_owned();
    assert_eq!(names(&of(&host, &acme, &["remove", &server])), (vec!["api", "web"], vec![]));
    assert_eq!(refused(&host, &acme, &["remove", &server]), "This repository is not in the project any more. Refresh Projects.");
    let told = of(&host, &acme, &["add", elsewhere.to_str().unwrap()]);
    assert_eq!((names(&told).0, field(&told, "added")), (vec!["api", "web", "server"], server.as_str()));
    // And where it stood in the list.
    of(&host, &acme, &["remove", &id]);
    assert_eq!(names(&of(&host, &acme, &["add", web.to_str().unwrap()])).0, ["api", "web", "server"]);
    // With its last one out a project is as it was before it had any.
    let web = repository(&host, "web", "main");
    add(&host, &web);
    let before = row(&host.ok(&["projects", "list"]), &web);
    let told = of(&host, &web, &["add", api.to_str().unwrap()]);
    let other = field(&told, "added").to_owned();
    assert_eq!(listed(&row(&host.ok(&["projects", "list"]), &web)), ["web", "api"]);
    of(&host, &web, &["remove", api.to_str().unwrap()]);
    assert_eq!(row(&host.ok(&["projects", "list"]), &web), before);
    assert_eq!(field(&of(&host, &web, &["add", api.to_str().unwrap()]), "added"), other);
}

#[test]
fn each_refusal_says_why() {
    let host = Host::new();
    let (web, server) = (repository(&host, "web", "main"), repository(&host, "server", "main"));
    git(&server, &["worktree", "add", "--quiet", "-b", "fix", host.0.join("server-fix").to_str().unwrap()]);
    git(&web, &["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", server.to_str().unwrap(), "engine"]);
    std::fs::create_dir(host.0.join("notes")).unwrap();
    let at = |name: &str| host.0.join(name).to_str().unwrap().to_owned();
    // The project comes first.
    assert_eq!(refused(&host, &web, &["add", &at("server")]), "Add this folder as a project first.");
    add(&host, &web);
    for (path, why) in [
        (at("web/engine"), "engine is a submodule of web: it comes with web."),
        (at("server-fix"), "This is a worktree of server. Add server’s own folder."),
        (at("notes"), "There is no Git repository in this folder."),
        (at("nothing"), "Choose an existing folder on this computer."),
        (at("web"), "web is in this project already."),
        ("studio:/work/server".to_owned(), "All repositories of a project are on one computer."),
    ] {
        assert_eq!(refused(&host, &web, &["add", &path]), why, "{path}");
    }
    assert_eq!(refused(&host, &web, &["add"]), "Use projects repositories FOLDER, projects repositories FOLDER add PATH or projects repositories FOLDER remove PATH.");
    assert!(!file(&host).exists());
    of(&host, &web, &["add", &at("server")]);
    assert_eq!(refused(&host, &web, &["add", &at("server")]), "server is in this project already.");
    let own = id_of(&host.ok(&["projects", "list"]), &web);
    assert_eq!(refused(&host, &web, &["remove", &own]), "This is the project’s own repository.");
    assert_eq!(refused(&host, &web, &["remove", &at("notes")]), "This repository is not in the project any more. Refresh Projects.");
    // Its own and 31 others are as many as a project holds.
    let folders: Vec<PathBuf> = (0..31).map(|n| host.0.join(format!("gone-{n}"))).collect();
    Kept { projects: vec![(&web, folders.iter().enumerate().map(|(n, folder)| (id(n as u8), folder.as_path(), 0)).collect())], works: vec![] }.keep(&host);
    assert_eq!(refused(&host, &web, &["add", &at("server")]), "A project holds up to 32 repositories.");
    of(&host, &web, &["remove", folders[4].to_str().unwrap()]);
    of(&host, &web, &["add", &at("server")]);
    // A home folder that is one itself, as some keep their dotfiles.
    git(&host.0, &["init", "--quiet", "-b", "main"]);
    git(&host.0, &["commit", "--quiet", "--allow-empty", "-m", "Dotfiles"]);
    assert_eq!(refused(&host, &web, &["add", host.0.to_str().unwrap()]), "Your home folder cannot be a repository of a project.");
}

/// A program in a Terminal asks a person for it.
#[test]
fn which_repositories_a_project_has_is_a_persons_to_say_and_anyone_may_read_it() {
    let host = Host::new();
    let (web, server) = (repository(&host, "web", "main"), repository(&host, "server", "main"));
    add(&host, &web);
    let said = in_a_terminal(&host, &web, &format!("\"$MOONSHIP_EXE\" projects repositories '{}' add '{}'", web.display(), server.display()));
    assert!(said.contains("change which repositories a project has") && !file(&host).exists(), "{said}");
    let told = in_a_terminal(&host, &web, &format!("\"$MOONSHIP_EXE\" projects repositories '{}'", web.display()));
    assert_eq!(names(&told).0, ["web"], "{told}");
    // Of a repository elsewhere the computer that has the project says it.
    let here = Host::new();
    here.bridge_to(&host);
    let folder = web.to_str().unwrap();
    let told = here.ok(&["--on", "studio", "projects", "repositories", folder, "add", server.to_str().unwrap()]);
    assert_eq!(names(&told).0, ["web", "server"]);
    assert_eq!(names(&here.ok(&["--on", "studio", "projects", "repositories", folder])).0, ["web", "server"]);
    assert_eq!(names(&here.ok(&["--on", "studio", "projects", "repositories", folder, "remove", server.to_str().unwrap()])).0, ["web"]);
}

/// What `script` prints in a Terminal in `folder`. A Terminal is not told
/// where this test's Moonship keeps its files.
pub(super) fn in_a_terminal(host: &Host, folder: &Path, script: &str) -> String {
    let out = host.0.join("said");
    let _ = std::fs::remove_file(&out);
    let script = format!("export MOONSHIP_RESTORE='{1}/state/restore'; {{ {script}; }} > '{0}.part' 2>&1; mv '{0}.part' '{0}'", out.display(), host.0.display());
    let opened = host.command(&["open", "--", "/bin/sh", "-c", &script]).current_dir(folder).output().unwrap();
    assert!(opened.status.success(), "{}", String::from_utf8_lossy(&opened.stderr));
    until(|| out.exists());
    std::fs::read_to_string(&out).unwrap()
}

#[test]
fn a_moved_project_keeps_its_repositories() {
    let mut all = shapes();
    let (_, above) = all.remove(1);
    let (_, beside) = all.remove(0);
    // A repository that moved: the one beside it stands where it stood.
    let (web, moved) = (beside.0.join("web"), beside.0.join("site"));
    std::fs::rename(&web, &moved).unwrap();
    let said = beside.ok(&["projects", "relocate", web.to_str().unwrap(), moved.to_str().unwrap(), "--anyway"]);
    assert!(said.contains(r#""joined":1"#) && field(&said, "note").is_empty(), "{said}");
    let list = beside.ok(&["projects", "list"]);
    let work = beside.0.join("Moonship Workspaces/web-0000/fix/web");
    assert_eq!((listed(&row(&list, &moved)), listed(&row(&list, &work))), (vec!["site".to_owned(), "server".into()], vec!["site".into(), "server".into()]), "{list}");
    assert_eq!(field(&row(&list, &work), "root"), moved.to_str().unwrap());
    git(&work, &["status"]);
    // A folder without Git that moved, with all that is in it.
    let (acme, moved) = (above.0.join("acme"), above.0.join("company"));
    std::fs::rename(&acme, &moved).unwrap();
    let to = |folder: &Path, more: &[&str]| [&["projects", "relocate", acme.to_str().unwrap(), folder.to_str().unwrap()], more].concat().into_iter().map(str::to_owned).collect::<Vec<_>>();
    let run = |args: Vec<String>| above.run(&args.iter().map(String::as_str).collect::<Vec<_>>());
    let elsewhere = above.0.join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    let none = run(to(&elsewhere, &[]));
    assert!(String::from_utf8_lossy(&none.stderr).contains("That folder holds none of the project’s repositories."), "{none:?}");
    // One of them alone may be another folder: a person says so.
    std::fs::rename(moved.join("web"), above.0.join("web")).unwrap();
    let asks = String::from_utf8(run(to(&moved, &[])).stdout).unwrap();
    assert_eq!(field(&asks, "differs"), "Not in that folder: web.");
    std::fs::rename(above.0.join("web"), moved.join("web")).unwrap();
    let said = String::from_utf8(run(to(&moved, &[])).stdout).unwrap();
    assert!(said.contains(r#""joined":2"#) && field(&said, "note").is_empty(), "{said}");
    let list = above.ok(&["projects", "list"]);
    let work = above.0.join("Moonship Workspaces/acme-0000/fix");
    assert_eq!((listed(&row(&list, &moved)), listed(&row(&list, &work))), (vec!["api".to_owned(), "web".into()], vec!["api".into(), "web".into()]), "{list}");
    assert_eq!((field(&row(&list, &work), "root"), rows(&list).len()), (moved.to_str().unwrap(), 2));
    for name in ["api", "web"] {
        git(&work.join(name), &["status"]);
        // Nothing went that Git keeps of them.
        assert!(told_by(&moved.join(name), &["worktree", "list"]).contains(work.join(name).to_str().unwrap()));
    }
}

/// What Git prints in `folder`.
fn told_by(folder: &Path, args: &[&str]) -> String {
    let out = Command::new(crate::which::git()).env_clear().env("HOME", folder).env("PATH", "/usr/bin:/bin").env("GIT_CONFIG_NOSYSTEM", "1").current_dir(folder).args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
}

/// Gives a repository somebody to commit as.
fn signs(folder: &Path) {
    git(folder, &["config", "user.name", "Test"]);
    git(folder, &["config", "user.email", "test@example.invalid"]);
}

#[test]
fn every_git_verb_takes_a_repositorys_id() {
    let host = Host::new();
    let (web, server) = (repository(&host, "web", "main"), repository(&host, "server", "develop"));
    signs(&web);
    signs(&server);
    let row = add(&host, &web);
    let told = of(&host, &web, &["add", server.to_str().unwrap()]);
    let id = field(&told, "added").to_owned();
    std::fs::write(web.join("page"), "one\n").unwrap();
    for name in ["draw.rs", "sound.rs"] {
        std::fs::write(server.join(name), "one\n").unwrap();
    }
    let before = (told_by(&web, &["rev-parse", "HEAD"]), told_by(&web, &["status", "--porcelain"]));
    let run = |args: &[&str]| host.ok(&[&["projects", args[0], &id], &args[1..]].concat());
    // Each is of server, and the row's own id stays web's.
    let step = run(&["ship"]);
    assert_eq!((field(&step, "workspace"), field(&step, "branch"), integer(&step, "files"), field(&step, "next")), (id.as_str(), "develop", 2, "commit"));
    assert_eq!(field(&host.ok(&["projects", "ship", &row]), "branch"), "main");
    run(&["stage", "--", "draw.rs"]);
    assert_eq!(told_by(&server, &["diff", "--cached", "--name-only"]), "draw.rs");
    run(&["unstage", "--", "draw.rs"]);
    run(&["stage-all"]);
    assert_eq!(told_by(&server, &["diff", "--cached", "--name-only"]), "draw.rs\nsound.rs");
    run(&["unstage-all"]);
    let plan = run(&["commit"]);
    run(&["commit", field(&plan, "key"), "Draw it", "--", "draw.rs"]);
    assert_eq!(told_by(&server, &["log", "-1", "--format=%s", "--name-only"]), "Draw it\n\ndraw.rs");
    let plan = run(&["amend"]);
    run(&["amend", field(&plan, "key"), "Draw it better", "--"]);
    assert_eq!(told_by(&server, &["log", "-1", "--format=%s"]), "Draw it better");
    assert!(run(&["log", "0", "5"]).contains("Draw it better"));
    let plan = run(&["discard"]);
    run(&["discard", field(&plan, "key"), "--", "sound.rs"]);
    assert!(!server.join("sound.rs").exists());
    std::fs::write(server.join("draw.rs"), "two\n").unwrap();
    run(&["stash", "Half done"]);
    assert_eq!(std::fs::read_to_string(server.join("draw.rs")).unwrap(), "one\n");
    let stashes = run(&["stashes"]);
    run(&["stash-apply", field(&stashes, "hash")]);
    assert_eq!(std::fs::read_to_string(server.join("draw.rs")).unwrap(), "two\n");
    let plan = run(&["branches"]);
    run(&["switch", field(&plan, "key"), "sound", "new", "carry"]);
    assert_eq!(told_by(&server, &["branch", "--show-current"]), "sound");
    assert!(run(&["fetch"]).contains(r#""version":1"#));
    assert!(run(&["files"]).lines().any(|name| name == "draw.rs"));
    // None of it touched the other.
    assert_eq!((told_by(&web, &["rev-parse", "HEAD"]), told_by(&web, &["status", "--porcelain"])), before);
    // One that was taken out has none of them any more.
    of(&host, &web, &["remove", &id]);
    assert!(host.fails(&["projects", "ship", &id]).contains("no longer saved"));
}

/// Notes what the watcher saw of the pull request of `branch`, as it keeps
/// it for the repository of this id.
fn seen(host: &Host, id: &str, repo: &str, branch: &str, number: u32, state: &str, head: &str) {
    let note = format!(
        r#"{{"version":1,"repo":"{repo}","branch":"{branch}","number":{number},"title":"Fix","url":"https://github.com/{repo}/pull/{number}","state":"{state}","checks":"running","failed":[],"conflict":false,"review":"","open":0,"head":"{head}","said":[],"seen":1,"watch":true,"told":[],"event":1,"what":"","news":"","streak":0}}"#
    );
    write(&host.0.join(format!("state/restore.projects.{id}.pull")), note.as_bytes());
}

/// The light read of a row, each repository by its name.
fn light(host: &Host, row: &str) -> BTreeMap<String, String> {
    let told = host.ok(&["projects", "ship", row, "--repositories"]);
    let (_, all) = told.split_once(r#""repositories":["#).unwrap_or_else(|| panic!("{told}"));
    let (all, _) = all.split_once(r#"],"found":["#).unwrap_or_else(|| panic!("{told}"));
    all.split(r#"{"id":""#).skip(1).map(|one| (field(one, "name").to_owned(), format!(r#"{{"id":"{one}"#).trim_end_matches(',').to_owned())).collect()
}

/// It says of each what `ship` with its id says, and asks nobody but Git.
#[test]
fn one_light_read_tells_every_repository_and_asks_no_server() {
    let host = Host::new();
    for program in ["gh", "ssh"] {
        host.install(&format!("bin/{program}"), "#!/bin/sh\necho \"$0 $*\" >> \"$HOME/asked-a-server\"\nexit 1\n");
    }
    let web = repository(&host, "web", "main");
    let row = add(&host, &web);
    let mut ids = BTreeMap::new();
    for name in ["clean", "edited", "ahead", "merging", "unborn", "gone", "local"] {
        let folder = if name == "unborn" {
            let folder = host.0.join(name);
            std::fs::create_dir(&folder).unwrap();
            git(&folder, &["init", "--quiet", "-b", "main"]);
            folder
        } else {
            repository(&host, name, "main")
        };
        ids.insert(name, field(&of(&host, &web, &["add", folder.to_str().unwrap()]), "added").to_owned());
    }
    let at = |name: &str| host.0.join(name);
    std::fs::write(at("edited").join("notes"), "one\ntwo\n").unwrap();
    std::fs::write(at("edited").join("taken"), "one\n").unwrap();
    git(&at("edited"), &["add", "taken"]);
    git(&at("ahead"), &["remote", "add", "origin", "git@github.com:acme/ahead.git"]);
    git(&at("ahead"), &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&at("ahead"), &["switch", "--quiet", "-c", "fix"]);
    git(&at("ahead"), &["commit", "--quiet", "--allow-empty", "-m", "Fix"]);
    seen(&host, &ids["ahead"], "acme/ahead", "fix", 8, "open", "0123456789abcdef");
    // One commit of a branch, and no remote to push it to.
    git(&at("local"), &["switch", "--quiet", "-c", "fix"]);
    git(&at("local"), &["commit", "--quiet", "--allow-empty", "-m", "Fix"]);
    // A merge that waits for a file to be settled.
    std::fs::write(at("merging").join("one"), "main\n").unwrap();
    git(&at("merging"), &["add", "."]);
    git(&at("merging"), &["commit", "--quiet", "-m", "Main"]);
    git(&at("merging"), &["switch", "--quiet", "-c", "other", "HEAD~1"]);
    std::fs::write(at("merging").join("one"), "other\n").unwrap();
    git(&at("merging"), &["add", "."]);
    git(&at("merging"), &["commit", "--quiet", "-m", "Other"]);
    assert!(!Command::new(crate::which::git()).env_clear().env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").current_dir(at("merging")).args(["-c", "user.name=T", "-c", "user.email=t@example.invalid", "merge", "--quiet", "main"]).output().unwrap().status.success());
    std::fs::remove_dir_all(at("gone")).unwrap();
    let told = light(&host, &row);
    assert_eq!(told.len(), 8);
    let is = |name: &str, words: &str| assert!(told[name].contains(words), "{name}: {}", told[name]);
    is("web", &format!(r#""id":"{row}","name":"web","at":".","#));
    is("clean", r#""branch":"main","files":0,"staged":0,"added":0,"removed":0,"complete":true,"ahead":0,"behind":0,"conflicts":0,"paused":"","pull":null,"left":false,"problem":"""#);
    is("edited", r#""at":"../edited""#);
    is("edited", r#""files":2,"staged":1,"added":3,"removed":0"#);
    is("edited", r#""left":true"#);
    is("ahead", r#""branch":"fix","files":0"#);
    is("ahead", r#""ahead":1,"behind":0,"conflicts":0,"paused":"","pull":{"number":8,"state":"open","checks":"running","url":"https://github.com/acme/ahead/pull/8"},"left":true"#);
    // A file in conflict is staged as little as it is committed.
    is("merging", r#""files":1,"staged":0"#);
    is("merging", r#""conflicts":1,"paused":"merge","pull":null,"left":true"#);
    is("unborn", r#""branch":"main","files":0"#);
    is("unborn", r#""left":false"#);
    is("gone", r#""left":false,"problem":"Its folder is not there."}"#);
    is("local", r#""ahead":0,"behind":0,"conflicts":0,"paused":"","pull":null,"left":true,"problem":"Only on this computer"}"#);
    // With changes those are what is said of it, as of "edited".
    is("edited", r#""problem":"""#);
    // The same numbers as each tells whole.
    for (name, id) in ids.iter().filter(|(name, _)| **name != "gone") {
        let whole = host.ok(&["projects", "ship", id]);
        for key in ["files", "added", "removed", "ahead", "behind"] {
            // Without a remote nothing waits to be pushed.
            let there = if key == "ahead" && whole.contains(r#""remoteless":true"#) { 0 } else { integer(&whole, key) };
            assert_eq!(integer(&told[*name], key), there, "{name} {key}: {whole}");
        }
        assert_eq!(field(&told[*name], "branch"), field(&whole, "branch"), "{name}");
    }
    assert!(!host.0.join("asked-a-server").exists(), "{}", std::fs::read_to_string(host.0.join("asked-a-server")).unwrap_or_default());
    // Of a project with one it is that one, by its row's id.
    let alone = repository(&host, "alone", "main");
    let id = add(&host, &alone);
    let told = host.ok(&["projects", "ship", &id, "--repositories"]);
    assert_eq!((told.matches(r#""name":"#).count(), field(&told, "id")), (1, id.as_str()), "{told}");
    // What else stands in the project's folder is told with its own row.
    let engine = repository(&host, "alone/engine", "main");
    let told = host.ok(&["projects", "ship", &id, "--repositories"]);
    assert!(told.ends_with(&format!(r#""found":["{}"]}}"#, engine.display())), "{told}");
}

/// The three shapes' light reads, as the phones' tests have them.
#[test]
fn a_light_read_is_in_the_form_the_phones_tests_have() {
    let (_, changes) = TOLD.split_once("\"changes\": {").unwrap();
    let keys = |text: &str| {
        let mut all: Vec<String> = text.split(r#"":"#).filter_map(|part| part.rsplit_once('"').map(|(_, key)| key.to_owned())).collect();
        all.dedup();
        all
    };
    let (_, host) = shapes().remove(0);
    let list = host.ok(&["projects", "list"]);
    let told = host.ok(&["projects", "ship", &id_of(&list, &host.0.join("web")), "--repositories"]);
    let one = changes.split(r#"{"id":""#).find(|one| one.contains(r#""pull":null"#)).unwrap();
    let ours = told.split(r#"{"id":""#).nth(1).unwrap();
    let until_end = |one: &str| keys(one.split_once('}').unwrap().0);
    assert_eq!(until_end(ours), until_end(one), "{told}");
}

#[test]
fn a_step_to_delete_waits_for_every_repository() {
    let host = Host::new();
    let (web, server, ui) = (repository(&host, "web", "main"), repository(&host, "server", "main"), repository(&host, "ui", "main"));
    let place = host.0.join("Moonship Workspaces/web-0000/fix");
    std::fs::create_dir_all(&place).unwrap();
    for (source, name) in [(&web, "web"), (&server, "server"), (&ui, "ui")] {
        git(source, &["remote", "add", "origin", &format!("git@github.com:team/{name}.git")]);
        git(source, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(source, &["worktree", "add", "--quiet", "-b", "ms/fix", place.join(name).to_str().unwrap()]);
        git(source, &["config", "branch.ms/fix.moonshipStart", &told_by(source, &["rev-parse", "main"])]);
        git(source, &["config", "branch.ms/fix.moonshipBase", "main"]);
    }
    let at = |name: &str| place.join(name);
    add(&host, &web);
    let row = add(&host, &at("web"));
    Kept {
        projects: vec![(&web, vec![(id(1), &server, 0), (id(2), &ui, 0)])],
        works: vec![(&row, &web, &place, vec![(id(3), &at("server"), &server), (id(4), &at("ui"), &ui)])],
    }
    .keep(&host);
    // The first one's pull request is merged, as GitHub says.
    git(&at("web"), &["commit", "--quiet", "--allow-empty", "-m", "Fix"]);
    let (tip, base) = (told_by(&at("web"), &["rev-parse", "HEAD"]), told_by(&web, &["rev-parse", "main"]));
    git(&at("web"), &["update-ref", "refs/remotes/origin/ms/fix", "HEAD"]);
    host.install("bin/gh", include_str!("ship-gh"));
    std::fs::write(
        host.0.join("reply"),
        format!(
            r#"{{"data":{{"repository":{{"id":"R_1","nameWithOwner":"team/web","viewerPermission":"WRITE","defaultBranchRef":{{"name":"main","target":{{"oid":"{base}"}}}},"base":{{"name":"main","target":{{"oid":"{base}"}}}},"head":{{"name":"ms/fix","target":{{"oid":"{tip}"}}}},"pullRequestTemplates":[],"pullRequests":{{"nodes":[{{"number":12,"url":"https://github.com/team/web/pull/12","title":"Fix","isCrossRepository":false,"headRefName":"ms/fix","headRefOid":"{tip}","baseRefName":"main","state":"MERGED","isDraft":false,"commits":{{"nodes":[{{"commit":{{"oid":"{tip}","statusCheckRollup":{{"state":"SUCCESS"}}}}}}]}}}}],"pageInfo":{{"hasNextPage":false}}}}}}}}}}"#
        ),
    )
    .unwrap();
    let step = || {
        let told = host.ok(&["projects", "ship", &row, "--refresh"]);
        (field(&told, "next").to_owned(), field(&told, "step").to_owned(), field(&told, "why").to_owned())
    };
    let is = |next: &str, why: &str| (next.to_owned(), next.to_owned(), why.to_owned());
    // The others were not touched: nothing waits in them.
    assert_eq!(step(), is("delete", ""));
    std::fs::write(at("server").join("new"), "one\n").unwrap();
    assert_eq!(step(), is("view", "server is still open."));
    git(&at("ui"), &["commit", "--quiet", "--allow-empty", "-m", "Ui"]);
    assert_eq!(step(), is("view", "server and ui are still open."));
    // Committed, then merged with its pull request: it is done.
    git(&at("server"), &["add", "."]);
    git(&at("server"), &["commit", "--quiet", "-m", "New"]);
    assert_eq!(step(), is("view", "server and ui are still open."));
    seen(&host, &id(3), "team/server", "ms/fix", 8, "merged", &told_by(&at("server"), &["rev-parse", "HEAD"]));
    assert_eq!(step(), is("view", "ui is still open."));
    // In the branch it began from, without one.
    git(&ui, &["merge", "--quiet", "ms/fix"]);
    git(&ui, &["update-ref", "refs/remotes/origin/main", "main"]);
    assert_eq!(step(), is("delete", ""));
}

#[test]
fn make_it_a_git_repository_is_refused_around_others() {
    let host = Host::new();
    let acme = host.0.join("acme");
    std::fs::create_dir(&acme).unwrap();
    std::fs::write(acme.join("README"), "Acme\n").unwrap();
    let row = add(&host, &acme);
    repository(&host, "acme/web", "main");
    let why = |host: &Host| host.fails(&["projects", "init", &row]).trim_end().to_owned();
    assert_eq!(why(&host), "moonship: web in this folder is a Git repository already.");
    repository(&host, "acme/server", "main");
    assert_eq!(why(&host), "moonship: server and web in this folder are Git repositories already.");
    for n in 0..3 {
        repository(&host, &format!("acme/part-{n}"), "main");
    }
    assert_eq!(why(&host), "moonship: part-0, part-1 and 3 more in this folder are Git repositories already.");
    assert!(!acme.join(".git").exists());
    // One further down stays one of its own, out of the first commit.
    let notes = host.0.join("notes");
    std::fs::create_dir(&notes).unwrap();
    std::fs::write(notes.join("README"), "Notes\n").unwrap();
    std::fs::write(host.0.join(".gitconfig"), "[user]\n\tname = Test\n\temail = test@example.invalid\n").unwrap();
    let engine = repository(&host, "notes/vendor/engine", "main");
    let row = add(&host, &notes);
    let said = host.ok(&["projects", "init", &row]);
    assert_eq!(field(&said, "message"), "Made a Git repository here, with a first commit of its files. vendor/engine is a Git repository of its own and was left out.");
    assert_eq!((told_by(&notes, &["ls-files"]), told_by(&engine, &["branch", "--show-current"])), ("README".to_owned(), "main".to_owned()));
}

/// A repository inside another is no file of that one's: what takes all of
/// the outer one's leaves it as it is.
#[test]
fn stage_all_a_commit_and_a_discard_leave_an_inner_repository_alone() {
    let host = Host::new();
    let app = repository(&host, "app", "main");
    let engine = repository(&host, "app/engine", "main");
    signs(&app);
    signs(&engine);
    let row = add(&host, &app);
    let inner = field(&of(&host, &app, &["add", engine.to_str().unwrap()]), "added").to_owned();
    let write = || {
        std::fs::write(app.join("main.rs"), "one\n").unwrap();
        std::fs::write(engine.join("run.rs"), "one\n").unwrap();
    };
    write();
    let run = |args: &[&str]| host.ok(&[&["projects", args[0], &row], &args[1..]].concat());
    let status = || told_by(&engine, &["status", "--porcelain"]);
    let told = run(&["ship"]);
    assert!(told.contains(r#""files":1,"added":1"#) && !told.contains("engine"), "{told}");
    assert_eq!(integer(&host.ok(&["projects", "ship", &inner]), "files"), 1);
    run(&["stage-all"]);
    assert_eq!((told_by(&app, &["diff", "--cached", "--name-only"]), status()), ("main.rs".to_owned(), "?? run.rs".to_owned()));
    let plan = run(&["commit"]);
    assert!(!plan.contains("engine"), "{plan}");
    run(&["commit", field(&plan, "key"), "Main"]);
    assert_eq!(told_by(&app, &["ls-files"]), "main.rs");
    // All of it thrown away, and brought back.
    std::fs::write(app.join("main.rs"), "two\n").unwrap();
    std::fs::write(app.join("other.rs"), "two\n").unwrap();
    let plan = run(&["discard"]);
    assert!(!plan.contains("engine"), "{plan}");
    let undone = run(&["discard", field(&plan, "key"), "--", "main.rs", "other.rs"]);
    assert_eq!((std::fs::read_to_string(app.join("main.rs")).unwrap().as_str(), app.join("other.rs").exists(), status().as_str()), ("one\n", false, "?? run.rs"));
    run(&["restore", field(&undone, "kept")]);
    assert!(app.join("other.rs").exists() && engine.join(".git").is_dir());
    assert_eq!((status().as_str(), told_by(&engine, &["log", "--format=%s"]).as_str()), ("?? run.rs", "Initial"));
}

/// What an agent starts beside its own repository has the variables of the
/// project it works for, not those of the project that folder is as well.
#[test]
fn a_terminal_in_another_repository_of_its_workspace_has_the_projects_variables() {
    let host = Host::new();
    let (web, server) = (repository(&host, "web", "main"), repository(&host, "server", "main"));
    for (folder, value) in [(&web, "of-web"), (&server, "of-server")] {
        add(&host, folder);
        host.ok(&["projects", "settings", folder.to_str().unwrap(), "variable", &format!("API_URL={value}")]);
    }
    of(&host, &web, &["add", server.to_str().unwrap()]);
    let acme = host.0.join("acme");
    let (api, _) = (repository(&host, "acme/api", "main"), repository(&host, "acme/ui", "main"));
    add(&host, &acme);
    host.ok(&["projects", "settings", acme.to_str().unwrap(), "variable", "API_URL=of-acme"]);
    host.install("bin/tells", "#!/bin/sh\nprintf '%s' \"${API_URL--}\" > \"$1.p\"\nmv \"$1.p\" \"$1\"\n");
    let out = host.0.join("tells-out");
    let told = |from: &Path, folder: &Path| {
        let script = format!("cd '{}' && exec \"$MOONSHIP_EXE\" open -- tells '{}'", folder.display(), out.display());
        let opened = host.command(&["open", "--", "/bin/sh", "-c", &script]).current_dir(from).output().unwrap();
        assert!(opened.status.success(), "{}", String::from_utf8_lossy(&opened.stderr));
        until(|| out.exists());
        let said = std::fs::read_to_string(&out).unwrap();
        std::fs::remove_file(&out).unwrap();
        said
    };
    assert_eq!((told(&web, &web), told(&web, &server), told(&server, &server)), ("of-web".to_owned(), "of-web".to_owned(), "of-server".to_owned()));
    // So has one in a folder without Git, until it is a project itself,
    // as a Terminal opened there from outside makes it.
    assert_eq!((told(&acme, &acme), told(&acme, &api), told(&api, &api)), ("of-acme".to_owned(), "of-acme".to_owned(), "-".to_owned()));
}

/// The four words of `moonship review` read any repository of the project.
#[test]
fn an_agent_reads_any_repository_of_its_project_by_name() {
    let host = Host::new();
    let (web, server) = (repository(&host, "web", "main"), repository(&host, "server", "main"));
    add(&host, &web);
    std::fs::write(web.join("page"), "one\n").unwrap();
    std::fs::write(server.join("draw"), "two\n").unwrap();
    let asks = |words: &str| in_a_terminal(&host, &web, &format!("\"$MOONSHIP_EXE\" review {words}")).trim_end().to_owned();
    // With one there is nothing to choose, and nothing is said of it.
    let alone = asks("changes");
    assert!(alone.contains(r#""path":"page""#) && !alone.contains("repository"), "{alone}");
    of(&host, &web, &["add", server.to_str().unwrap()]);
    let first = asks("changes");
    assert!(first.starts_with(r#"{"repository":"web","others":["server"],"#) && first.contains(r#""path":"page""#) && !first.contains("draw"), "{first}");
    let second = asks("changes --repository server");
    assert!(second.starts_with(r#"{"repository":"server","others":["web"],"#) && second.contains(r#""path":"draw""#) && !second.contains("page"), "{second}");
    let patch = asks(&format!("patch {} --repository server", field(&second, "change")));
    assert!(patch.contains("+two"), "{patch}");
    // A key is of its repository alone.
    assert!(asks(&format!("patch {}", field(&second, "change"))).contains("moonship: "));
    git(&server, &["branch", "topic"]);
    assert!(asks("revisions --repository server").contains(r#""name":"topic""#) && !asks("revisions").contains("topic"));
    assert!(asks("changes --repository docs").contains("This project has no repository of that name."));
    // In the folder above them all it is the first one.
    let acme = host.0.join("acme");
    for name in ["acme/api", "acme/ui"] {
        std::fs::write(repository(&host, name, "main").join("new"), "one\n").unwrap();
    }
    add(&host, &acme);
    let above = in_a_terminal(&host, &acme, "\"$MOONSHIP_EXE\" review changes");
    assert!(above.starts_with(r#"{"repository":"api","others":["ui"],"#) && above.contains(r#""path":"new""#), "{above}");
    // A worktree somebody made of one of them has itself alone.
    let fix = host.0.join("api-fix");
    git(&acme.join("api"), &["worktree", "add", "-q", "-b", "fix", fix.to_str().unwrap()]);
    std::fs::write(fix.join("mended"), "one\n").unwrap();
    let apart = in_a_terminal(&host, &fix, "\"$MOONSHIP_EXE\" review changes");
    assert!(apart.contains(r#""path":"mended""#) && !apart.contains("repository") && !apart.contains(r#""path":"new""#), "{apart}");
}

/// GitHub CLI that answers for the pull request of `team/server`: a check
/// failed, and it is open or as the file `stands` says. How often it was
/// asked for the page is written down.
const FAILING: &str = r#"#!/bin/sh
[ "$1 $2" = "auth status" ] && exit 0
stands=$(cat "$HOME/stands" 2> /dev/null || echo OPEN)
case "$*" in
    *graphql*) cat > /dev/null; echo page >> "$HOME/calls"; sed "s/\"OPEN\"/\"$stands\"/" << 'PAGE' ;;
{"data":{"viewer":{"login":"alex"},"repository":{"nameWithOwner":"team/server","pullRequest":{"id":"PR_1","number":8,"title":"Session","url":"https://github.com/team/server/pull/8","state":"OPEN","isDraft":false,"headRefName":"topic","headRefOid":"0123456789abcdef0123456789abcdef01234567","baseRefName":"main","mergeable":"MERGEABLE","commits":{"nodes":[{"commit":{"oid":"0123456789abcdef0123456789abcdef01234567","statusCheckRollup":{"state":"FAILURE","contexts":{"nodes":[{"__typename":"CheckRun","databaseId":4711,"name":"test","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-12-19T10:00:00Z","completedAt":"2026-12-19T10:01:40Z","detailsUrl":null,"isRequired":true,"checkSuite":null}]}}}}]}}}}}
PAGE
    *jobs/4711/logs*) echo 'error: the test failed' ;;
    *) echo '{}' ;;
esac
"#;

/// A project of two repositories, web and server, the second on a branch
/// whose pull request [`FAILING`] tells of: its folder, that of the second,
/// and the ids of its row and of the second. A test looks by itself: the
/// Core's clock does not.
fn with_a_pull_request_in_the_second(host: &Host) -> (PathBuf, PathBuf, String, String) {
    let (web, server) = (repository(host, "web", "main"), repository(host, "server", "main"));
    git(&server, &["remote", "add", "origin", "git@github.com:team/server.git"]);
    git(&server, &["switch", "--quiet", "-c", "topic"]);
    host.install("bin/gh", FAILING);
    let added = host.command(&["projects", "add", web.to_str().unwrap()]).env("MOONSHIP_PULL_WATCH", "off").output().unwrap();
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    let row = id_of(std::str::from_utf8(&added.stdout).unwrap(), &web);
    let id = field(&of(host, &web, &["add", server.to_str().unwrap()]), "added").to_owned();
    (web, server, row, id)
}

/// Notes for the repository of this id that the checks of server's pull
/// request passed as it was looked at last.
fn passed_before(host: &Host, id: &str) {
    seen(host, id, "team/server", "topic", 8, "open", "0123456789abcdef0123456789abcdef01234567");
    let note = host.0.join(format!("state/restore.projects.{id}.pull"));
    write(&note, std::fs::read_to_string(&note).unwrap().replace("running", "passing").as_bytes());
}

/// Looks once, as the Core's clock has it done.
#[track_caller]
fn look(host: &Host) {
    assert!(host.run(&["projects", "pull-watch", "--once"]).status.success());
}

/// The titles and the words in the bell's list, the newest first.
fn rung(bell: &str) -> Vec<(&str, &str)> {
    bell.split(r#"{"number":"#).skip(1).map(|one| (field(one, "title"), field(one, "body"))).collect()
}

/// The pull request of a second repository rings once, with its name before
/// the words, and is noted by its own id, also where that repository is a
/// project itself.
#[test]
fn a_pull_request_of_a_second_repository_rings_by_its_name_and_once() {
    let host = Host::new();
    let (web, server, row, id) = with_a_pull_request_in_the_second(&host);
    passed_before(&host, &id);
    look(&host);
    let bell = host.ok(&["notifications", "--json"]);
    assert_eq!((rung(&bell), field(&bell, "workspace"), field(&bell, "row")), (vec![("Checks failed", "server: test failed.")], id.as_str(), row.as_str()), "{bell}");
    let pulls = host.ok(&["projects", "pulls"]);
    assert!(pulls.contains(&format!(r#""workspace":"{id}","number":8"#)) && pulls.contains(r#""checks":"failing""#), "{pulls}");
    let light = light(&host, &row);
    assert!(light["server"].contains(r#""pull":{"number":8,"state":"open","checks":"failing","url":"https://github.com/team/server/pull/8"}"#), "{light:?}");
    // It is a project too: GitHub is asked once for both, one of them rings.
    let own = add(&host, &server);
    passed_before(&host, &id);
    passed_before(&host, &own);
    let calls = || std::fs::read_to_string(host.0.join("calls")).unwrap_or_default().matches("page").count();
    let asked = calls();
    look(&host);
    assert_eq!(calls(), asked + 1);
    // The newer takes the place of the one before: it is the second there
    // was, of a project with one repository, which goes without its name.
    let bell = host.ok(&["notifications", "--json"]);
    assert_eq!((rung(&bell), integer(&bell, "number"), field(&bell, "workspace")), (vec![("Checks failed", "test failed.")], 2, own.as_str()), "{bell}");
    // A repository that left the project takes the note along.
    of(&host, &web, &["remove", &id]);
    look(&host);
    let pulls = host.ok(&["projects", "pulls"]);
    assert!(!pulls.contains(&id) && pulls.contains(&own), "{pulls}");
}

/// So it is said of the second one as well that it was merged, and that the
/// agent was not told: by the titles every repository has.
#[test]
fn a_merge_of_a_second_repository_and_what_its_agent_was_not_told_name_it_too() {
    let host = Host::new();
    let (_, _, row, id) = with_a_pull_request_in_the_second(&host);
    // A Terminal with no agent in it.
    host.ok(&["projects", "open", &row]);
    passed_before(&host, &id);
    look(&host);
    let bell = host.ok(&["notifications", "--json"]);
    let [(untold, why), failed] = rung(&bell)[..] else { panic!("{bell}") };
    assert_eq!((untold, failed), ("Checks failed, and the agent was not told", ("Checks failed", "server: test failed.")), "{bell}");
    assert!(why.starts_with("server: The agent was not told"), "{bell}");
    std::fs::write(host.0.join("stands"), "MERGED").unwrap();
    look(&host);
    let bell = host.ok(&["notifications", "--json"]);
    assert_eq!(rung(&bell)[0], ("Merged", "server: Merged into main."), "{bell}");
}

/// GitHub for web and server: the branch `topic` of each has no pull request
/// until one is opened, and a check of that one failed by the time the watcher
/// looks.
const OPENING: &str = r#"#!/bin/sh
[ "$1 $2" = "auth status" ] && exit 0
input=$(cat)
case "$input" in *'"name":"server"'* | *'"R_server"'*) of=server ;; *) of=web ;; esac
case "$input" in
    *'createPullRequest('*) cat "$HOME/$of.opened" ;;
    *viewerDefaultMergeMethod*) cat "$HOME/$of.page" ;;
    *) cat "$HOME/$of.reply" ;;
esac
"#;

/// One that is opened here is noted at once, by the id of its repository: the
/// light read and the list of a window have it, and the text of the next one
/// names it, before the computer looked at GitHub. What it finds at its first
/// look is news, and rings once.
#[test]
fn a_pull_request_opened_here_is_known_at_once_and_named_in_the_text_of_the_next() {
    let host = Host::new();
    host.install("bin/gh", OPENING);
    for (name, number) in [("web", 12), ("server", 8)] {
        let folder = repository(&host, name, "main");
        git(&folder, &["remote", "add", "origin", &format!("git@github.com:team/{name}.git")]);
        git(&folder, &["switch", "--quiet", "-c", "topic"]);
        git(&folder, &["commit", "--quiet", "--allow-empty", "-m", "Sign in once"]);
        let tip = |branch: &str| std::fs::read_to_string(folder.join(".git/refs/heads").join(branch)).unwrap().trim().to_owned();
        let (base, head) = (tip("main"), tip("topic"));
        let at = |oid: &str| format!(r#"{{"oid":"{oid}"}}"#);
        let reply = format!(
            r#"{{"data":{{"repository":{{"id":"R_{name}","nameWithOwner":"team/{name}","viewerPermission":"WRITE","defaultBranchRef":{{"name":"main","target":{main}}},"base":{{"name":"main","target":{main}}},"head":{{"name":"topic","target":{topic}}},"pullRequestTemplates":[],"pullRequests":{{"nodes":[],"pageInfo":{{"hasNextPage":false}}}}}}}}}}"#,
            main = at(&base), topic = at(&head),
        );
        let pull = format!(r#""number":{number},"title":"Sign in once","url":"https://github.com/team/{name}/pull/{number}","state":"OPEN","isDraft":false,"headRefName":"topic","headRefOid":"{head}","baseRefName":"main""#);
        let opened = format!(r#"{{"data":{{"createPullRequest":{{"pullRequest":{{{pull},"isCrossRepository":false,"commits":{{"nodes":[{{"commit":{{"oid":"{head}","statusCheckRollup":{{"state":"PENDING"}}}}}}]}}}}}}}}}}"#);
        let page = format!(
            r#"{{"data":{{"viewer":{{"login":"alex"}},"repository":{{"nameWithOwner":"team/{name}","pullRequest":{{"id":"PR_{number}",{pull},"mergeable":"MERGEABLE","commits":{{"nodes":[{{"commit":{{"oid":"{head}","statusCheckRollup":{{"state":"FAILURE","contexts":{{"nodes":[{{"__typename":"CheckRun","databaseId":4711,"name":"test","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-12-19T10:00:00Z","completedAt":"2026-12-19T10:01:40Z","detailsUrl":null,"isRequired":true,"checkSuite":null}}]}}}}}}}}]}}}}}}}}}}"#
        );
        for (what, text) in [("reply", reply), ("opened", opened), ("page", page)] {
            std::fs::write(host.0.join(format!("{name}.{what}")), text).unwrap();
        }
    }
    let (web, server) = (host.0.join("web"), host.0.join("server"));
    let added = host.command(&["projects", "add", web.to_str().unwrap()]).env("MOONSHIP_PULL_WATCH", "off").output().unwrap();
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    let row = id_of(std::str::from_utf8(&added.stdout).unwrap(), &web);
    let id = field(&of(&host, &web, &["add", server.to_str().unwrap()]), "added").to_owned();
    // Until one is open neither names the other.
    let form = host.ok(&["projects", "pr", &row]);
    assert!(!host.ok(&["projects", "pr", &id]).contains("Goes with") && !form.contains("Goes with"), "{form}");
    let opened = host.ok(&["projects", "pr", &row, field(&form, "key"), "ready", "Sign in once", field(&form, "body")]);
    assert!(opened.contains(r#""created":true"#), "{opened}");
    let pulls = host.ok(&["projects", "pulls"]);
    assert!(pulls.contains(&format!(r#""workspace":"{row}","number":12,"title":"Sign in once","url":"https://github.com/team/web/pull/12","state":"open","checks":"running""#)), "{pulls}");
    let told = light(&host, &row);
    assert!(told["web"].contains(r#""pull":{"number":12,"state":"open","checks":"running","url":"https://github.com/team/web/pull/12"}"#) && told["server"].contains(r#""pull":null"#), "{told:?}");
    let form = host.ok(&["projects", "pr", &id]);
    assert!(field(&form, "body").ends_with("Goes with team/web#12."), "{form}");
    // What the computer finds there afterwards rings, and no second time.
    for _ in 0..2 {
        look(&host);
        let bell = host.ok(&["notifications", "--json"]);
        assert_eq!((rung(&bell), field(&bell, "workspace")), (vec![("Checks failed", "web: test failed.")], row.as_str()), "{bell}");
    }
}

/// `acme` has no Git and holds web and api. web is a project by itself too,
/// with a server that stands elsewhere. Then `acme` gets another name.
#[test]
fn a_project_inside_a_folder_that_moved_keeps_its_repositories() {
    let host = Host::new();
    let web = repository(&host, "acme/web", "main");
    repository(&host, "acme/api", "main");
    let server = repository(&host, "server", "main");
    let (acme, company) = (host.0.join("acme"), host.0.join("company"));
    add(&host, &acme);
    add(&host, &web);
    of(&host, &web, &["add", server.to_str().unwrap()]);
    assert_eq!(listed(&row(&host.ok(&["projects", "list"]), &web)), ["web", "server"]);
    std::fs::rename(&acme, &company).unwrap();
    let said = host.ok(&["projects", "relocate", acme.to_str().unwrap(), company.to_str().unwrap()]);
    let moved = company.join("web");
    let then = host.run(&["projects", "relocate", web.to_str().unwrap(), moved.to_str().unwrap(), "--anyway"]);
    let list = host.ok(&["projects", "list"]);
    assert_eq!(listed(&row(&list, &moved)), ["web", "server"], "{said}\n{then:?}\n{list}");
}

/// GitHub CLI that answers for a pull request of any number, open or as the
/// file `stands` says, in every repository of `team`: from the branch topic,
/// and #8 of web from another. What was asked for is written down.
const EACH: &str = r#"#!/bin/sh
[ "$1 $2" = "auth status" ] && exit 0
stands=$(cat "$HOME/stands" 2> /dev/null || echo OPEN)
case "$*" in
    *graphql*)
        ask=$(cat)
        case "$ask" in *mutation*) echo '{"data":{}}'; exit 0 ;; esac
        name=$(printf '%s' "$ask" | sed -n 's/.*"name":"\([a-z]*\)".*/\1/p' | tail -1)
        number=$(printf '%s' "$ask" | sed -n 's/.*"number":\([0-9]*\)}}.*/\1/p' | tail -1)
        echo "$name $number" >> "$HOME/asked"
        branch=topic
        [ "$name $number" = "web 8" ] && branch=other
        sed -e "s/REPOSITORY/$name/g" -e "s/NUMBER/$number/g" -e "s/BRANCH/$branch/" -e "s/STANDS/$stands/" << 'PAGE' ;;
{"data":{"viewer":{"login":"alex"},"repository":{"nameWithOwner":"team/REPOSITORY","pullRequest":{"id":"PR_1","number":NUMBER,"title":"Of REPOSITORY","url":"https://github.com/team/REPOSITORY/pull/NUMBER","state":"STANDS","isDraft":false,"isCrossRepository":false,"headRefName":"BRANCH","headRefOid":"0123456789abcdef0123456789abcdef01234567","baseRefName":"main","mergeable":"MERGEABLE","commits":{"nodes":[{"commit":{"oid":"0123456789abcdef0123456789abcdef01234567","statusCheckRollup":{"state":"FAILURE","contexts":{"nodes":[{"__typename":"CheckRun","databaseId":4711,"name":"test","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-12-19T10:00:00Z","completedAt":"2026-12-19T10:01:40Z","detailsUrl":null,"isRequired":true,"checkSuite":null}]}}}}]}}}}}
PAGE
    *jobs/4711/logs*) echo 'error: the test failed' ;;
    *) echo '{}' ;;
esac
"#;

/// A repository `name` of `team` on GitHub, on the branch topic.
fn at_github(host: &Host, name: &str) -> PathBuf {
    let folder = repository(host, name, "main");
    git(&folder, &["remote", "add", "origin", &format!("git@github.com:team/{}.git", folder.file_name().unwrap().to_str().unwrap())]);
    git(&folder, &["switch", "--quiet", "-c", "topic"]);
    folder
}

/// Saves the project in `folder`, with no clock that looks at its pull
/// requests: the id of its row.
fn saved(host: &Host, folder: &Path) -> String {
    let added = host.command(&["projects", "add", folder.to_str().unwrap()]).env("MOONSHIP_PULL_WATCH", "off").output().unwrap();
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    id_of(std::str::from_utf8(&added.stdout).unwrap(), folder)
}

/// The news in the bell's list whose words begin with `name`.
#[track_caller]
fn news_of<'a>(bell: &'a str, name: &str) -> &'a str {
    bell.split(r#"{"number":"#).skip(1).find(|one| field(one, "body").starts_with(&format!("{name}: "))).unwrap_or_else(|| panic!("no news of {name} in {bell}"))
}

/// The news of a second repository goes by that one's own id: whoever knows
/// one repository to a workspace asks the workspace for the pull request of
/// the number it was told of, and would open the first repository's, with
/// Merge and Close on it. What shows the news finds its row beside it.
#[test]
fn news_of_a_second_repository_leads_to_its_own_pull_request_and_goes_with_its_row() {
    let host = Host::new();
    host.install("bin/gh", EACH);
    let (web, server) = (at_github(&host, "web"), at_github(&host, "server"));
    let row = saved(&host, &web);
    let id = field(&of(&host, &web, &["add", server.to_str().unwrap()]), "added").to_owned();
    // Two Terminals, the second in front.
    for _ in 0..2 {
        assert!(host.command(&["open", "--", "cat"]).current_dir(&web).output().unwrap().status.success());
    }
    host.ok(&["focus", "2"]);
    let news = || {
        seen(&host, &row, "team/web", "topic", 12, "open", "0123456789abcdef0123456789abcdef01234567");
        passed_before(&host, &id);
        look(&host);
        host.ok(&["notifications", "--json"])
    };
    let bell = news();
    let (first, second) = (news_of(&bell, "web"), news_of(&bell, "server"));
    assert!(first.contains(&format!(r#""workspace":"{row}","terminal":1,"#)), "{first}");
    assert!(second.contains(&format!(r#""workspace":"{id}","row":"{row}","terminal":1,"link":"https://github.com/team/server/pull/8","#)), "{second}");
    assert_eq!(field(first, "about"), field(second, "about"));
    let page = host.ok(&["projects", "pull-page", field(second, "workspace"), "8"]);
    assert!(page.contains("https://github.com/team/server/pull/8"), "{page}");
    // Each watches its own.
    let pulls = host.ok(&["projects", "pulls"]);
    assert!(pulls.contains(&format!(r#""workspace":"{row}","number":12"#)) && pulls.contains(&format!(r#""workspace":"{id}","number":8"#)), "{pulls}");
    // What takes a row takes that id.
    host.ok(&["list", "mute", &id, "on"]);
    assert!(host.ok(&["list", "rows"]).contains(&format!(r#""muted":["{row}"]"#)));
    // A look at the row reads the news of each, and so does putting it away.
    let unread = || integer(&host.ok(&["notifications", "--json"]), "unread");
    assert_eq!(unread(), 4, "{bell}");
    host.ok(&["focus", "1"]);
    until(|| unread() == 0);
    news();
    assert!(unread() > 0);
    host.ok(&["list", "done", &row]);
    assert_eq!(unread(), 0);
}

/// Also in a folder without Git, whose first repository has an id of its own:
/// its news goes by the row's, and what is asked of the row is noted for it.
#[test]
fn a_folder_without_git_has_the_pull_request_of_its_first_repository() {
    let host = Host::new();
    host.install("bin/gh", EACH);
    let acme = host.0.join("acme");
    for name in ["acme/api", "acme/web"] {
        at_github(&host, name);
    }
    let row = saved(&host, &acme);
    let id = field(host.ok(&["projects", "list"]).split_once(r#""repositories":[{"#).unwrap().1, "id").to_owned();
    assert_ne!(row, id);
    seen(&host, &id, "team/api", "topic", 8, "open", "0123456789abcdef0123456789abcdef01234567");
    look(&host);
    let bell = host.ok(&["notifications", "--json"]);
    let first = news_of(&bell, "api");
    assert!(first.contains(&format!(r#""workspace":"{row}","terminal":0,"link":"https://github.com/team/api/pull/8""#)), "{first}");
    let page = host.ok(&["projects", "pull-page", &row, "8"]);
    assert!(page.contains("https://github.com/team/api/pull/8") && page.contains(r#""tell":"failures","own":false"#), "{page}");
    assert!(host.ok(&["projects", "pull-watch", &row, "off"]).contains(r#""tell":"off","own":true"#));
    look(&host);
    let page = host.ok(&["projects", "pull-page", &id, "8"]);
    assert!(page.contains(r#""tell":"off","own":true"#), "{page}");
    assert!(!host.0.join(format!("state/restore.projects.{row}.pull")).exists());
}

/// Any pull request can be asked for by its number: only the workspace's
/// own goes on to be watched.
#[test]
fn a_look_at_another_branchs_pull_request_leaves_the_workspaces_own_watched() {
    let host = Host::new();
    host.install("bin/gh", EACH);
    let web = at_github(&host, "web");
    let row = saved(&host, &web);
    seen(&host, &row, "team/web", "topic", 12, "open", "0123456789abcdef0123456789abcdef01234567");
    let path = host.0.join(format!("state/restore.projects.{row}.pull"));
    let note = || std::fs::read_to_string(&path).unwrap();
    let before = note();
    let page = host.ok(&["projects", "pull-page", &row, "8"]);
    assert!(page.contains("https://github.com/team/web/pull/8") && !["watch", "untold", "tell", "own"].iter().any(|word| page.contains(&format!(r#""{word}":"#))), "{page}");
    assert!(host.ok(&["projects", "pull-ask", &row, "8", "news"]).contains("#8"));
    assert!(host.ok(&["projects", "pull-do", &row, "8", "comment", "Hello"]).contains("https://github.com/team/web/pull/8"));
    assert_eq!(note(), before);
    let asked = host.0.join("asked");
    std::fs::remove_file(&asked).unwrap();
    look(&host);
    assert_eq!(std::fs::read_to_string(&asked).unwrap(), "web 12\n");
    assert!(host.ok(&["projects", "pull-page", &row, "12"]).contains(r#""watch":true,"untold":"","outside":0,"tell":"failures","own":false"#));
    // The checkout goes on to another branch, and the one it is of is merged
    // from its page.
    git(&web, &["switch", "--quiet", "main"]);
    std::fs::write(host.0.join("stands"), "MERGED").unwrap();
    host.ok(&["projects", "pull-page", &row, "12"]);
    let pulls = host.ok(&["projects", "pulls"]);
    assert!(pulls.contains(r#""number":12"#) && pulls.contains(r#""state":"merged""#), "{pulls}");
}

/// The drive of one that a person took out is away as Moonship starts.
#[test]
fn one_taken_out_whose_drive_is_away_at_a_start_comes_back_as_the_one_it_was() {
    let host = Host::new();
    let (web, server) = (repository(&host, "web", "main"), repository(&host, "server", "main"));
    add(&host, &web);
    let id = field(&of(&host, &web, &["add", server.to_str().unwrap()]), "added").to_owned();
    of(&host, &web, &["remove", &id]);
    let away = host.0.join("away");
    std::fs::rename(&server, &away).unwrap();
    host.ok(&["shutdown"]);
    host.ok(&["projects", "list"]);
    std::thread::sleep(std::time::Duration::from_millis(2000));
    std::fs::rename(&away, &server).unwrap();
    assert_eq!(field(&of(&host, &web, &["add", server.to_str().unwrap()]), "added"), id);
}

/// `acme` is the place a drive is at, as `~/dev` of one in the network: it is
/// an empty folder while that is away, as when the computer has just started.
/// A person had taken web out, and wants no new work in api.
#[test]
fn what_a_person_said_of_those_in_a_folder_that_is_empty_at_a_start_holds() {
    let host = Host::new();
    let all = ["api", "docs", "web"].map(|name| repository(&host, &format!("acme/{name}"), "main"));
    let acme = host.0.join("acme");
    let id = add(&host, &acme);
    of(&host, &acme, &["remove", all[2].to_str().unwrap()]);
    let docs = of(&host, &acme, &[]).split(r#"{"id":""#).nth(2).unwrap()[..32].to_owned();
    host.ok(&["projects", "create", &id, "Only docs", "--repositories", &docs]);
    let before = of(&host, &acme, &[]);
    assert_eq!((names(&before), before.matches(r#""ticked":false"#).count()), ((vec!["api", "docs"], vec![all[2].to_str().unwrap()]), 1), "{before}");
    let away = host.0.join("away");
    std::fs::rename(&acme, &away).unwrap();
    std::fs::create_dir(&acme).unwrap();
    host.ok(&["shutdown"]);
    host.ok(&["projects", "list"]);
    std::thread::sleep(std::time::Duration::from_millis(2000));
    std::fs::remove_dir(&acme).unwrap();
    std::fs::rename(&away, &acme).unwrap();
    assert_eq!(of(&host, &acme, &[]), before);
}
