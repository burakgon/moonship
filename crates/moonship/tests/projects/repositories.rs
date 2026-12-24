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
fn repository(host: &Host, path: &str, branch: &str) -> PathBuf {
    let folder = host.0.join(path);
    std::fs::create_dir_all(&folder).unwrap();
    git(&folder, &["init", "--quiet", "-b", branch]);
    git(&folder, &["commit", "--quiet", "--allow-empty", "-m", "Initial"]);
    folder
}

/// The rows of a list, each whole.
fn rows(list: &str) -> Vec<String> {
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
fn row(list: &str, folder: &Path) -> String {
    let wanted = format!(r#","folder":"{}","git":"#, folder.display());
    rows(list).into_iter().find(|row| row.contains(&wanted)).unwrap_or_else(|| panic!("no {} in {list}", folder.display()))
}

#[track_caller]
fn id_of(list: &str, folder: &Path) -> String {
    field(&row(list, folder), "id").to_owned()
}

fn add(host: &Host, folder: &Path) -> String {
    id_of(&host.ok(&["projects", "add", folder.to_str().unwrap()]), folder)
}

/// An id a test gives.
fn id(of: u8) -> String {
    format!("{of:02x}").repeat(16)
}

/// A repository of a project: its id, its folder and its flags.
type Listed<'a> = (String, &'a Path, u32);
/// One of a work: its id, its folder and its source.
type Part<'a> = (String, &'a Path, &'a Path);

/// The private file of the repositories, written as every version writes
/// it: what a test keeps there stands for what Moonship kept.
#[derive(Default)]
struct Kept<'a> {
    /// Each project by its folder.
    projects: Vec<(&'a Path, Vec<Listed<'a>>)>,
    /// Each work by the id of its row, its project's folder and its own.
    works: Vec<(&'a str, &'a Path, &'a Path, Vec<Part<'a>>)>,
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
    fn keep(&self, host: &Host) {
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
fn asked(host: &Host, args: &[&str]) -> Result<String, String> {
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
    host.ok(&["projects", "create", &own, "Fix login"]);
    host.ok(&["projects", "open", &own]);
    host.ok(&["projects", "order", notes.to_str().unwrap(), "before", repo.to_str().unwrap()]);
    let list = host.ok(&["projects", "list"]);
    let made = list.split(r#"{"id":""#).find(|row| row.contains(r#""name":"Fix login""#)).unwrap();
    let (work, folder, port) = (&made[..32], field(made, "folder"), integer(made, "port"));
    let started = list.split_once(r#","lastStart":{"#).map_or(String::new(), |(_, rest)| format!(r#","lastStart":{{{}}}"#, rest.split_once('}').unwrap().0));
    let (home, branch) = (host.0.display(), field(made, "branch"));
    // To the byte, as Moonship told them before it kept repositories.
    assert_eq!(
        rows(&list),
        [
            format!(r#"{{"id":"{plain}","project":"Notes","root":"{home}/Notes","name":"Notes","folder":"{home}/Notes","git":false,"branch":"","stage":"doing","terminals":[],"issue":"","added":1}}"#),
            format!(r#"{{"id":"{own}","project":"Orbit","root":"{home}/Orbit","name":"main","folder":"{home}/Orbit","git":true,"branch":"main","stage":"doing","terminals":[2],"issue":""{started},"added":0}}"#),
            format!(r#"{{"id":"{work}","project":"Orbit","root":"{home}/Orbit","name":"Fix login","folder":"{folder}","git":true,"branch":"{branch}","stage":"doing","terminals":[1],"issue":"","deletable":true,"port":{port},"added":2}}"#),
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
            // The temp projects.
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
        assert_eq!((read, known), (listed, vec![1, 2, 3]), "{case}");
        // What it does not know is the last part, and as the file has it.
        let kept = std::fs::read(file(&host)).ok().map_or_else(|| vec![0; 8], |bytes| bytes[5..].to_vec());
        let mut last = Vec::new();
        number(&mut last, 4);
        number(&mut last, kept.len());
        last.extend(&kept);
        assert!(frame.ends_with(&last), "{case}");
        // And one from before temp projects is told nothing of it at all.
        for word in ["with-tasks", "with-titles"] {
            let (read, known) = read_by_0_39(&host.core(&[word, "list"]));
            assert_eq!((read.len(), known), (rows(&list).len(), vec![]), "{case}");
        }
    }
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
        // An earlier Moonship on this computer knows nothing of the file.
        host.ok(&["shutdown"]);
        let kept = std::fs::read(file(host)).unwrap();
        let away = host.0.join("state/away");
        std::fs::rename(file(host), &away).unwrap();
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
    let lines = [acme.to_str().unwrap(), work.to_str().unwrap(), &id(0xb3), work.join("api").to_str().unwrap(), acme.join("api").to_str().unwrap(), &id(0xb4), work.join("web").to_str().unwrap(), acme.join("web").to_str().unwrap()].join("\n");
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
    assert_eq!(asked(&one, &["repositories-of", &alone]), Ok(format!("{orbit}\n\n{alone}\n{orbit}\n{orbit}")));
    assert_eq!(asked(&one, &["repositories-of", &plain]), Ok(format!("{notes}\n")));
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
    assert_eq!(asked(&host, &["repositories-of", &id_of(&list, &web)]).unwrap().lines().count(), 5);
    // Whatever changes in the list meanwhile.
    host.ok(&["projects", "forget", &id_of(&list, &host.0.join("Moonship Workspaces/web-0000/fix/web"))]);
    repository(&host, "third", "main");
    add(&host, &host.0.join("third"));
    host.ok(&["shutdown"]);
    host.ok(&["projects", "list"]);
    assert_eq!(std::fs::read(file(&host)).unwrap(), bytes);
}
