//! Bots, the Board and GitHub Tasks left Moonship in 0.17. The files,
//! programs and devices of before still know them.
use super::*;
use std::os::unix::net::UnixListener;
use std::path::Path;

const LEFT: &str = "Bots, the Board and GitHub Tasks left Moonship in 0.17";
const FIND_LEFT: &str = "Find in Files left Moonship in 0.36. A device that still shows it needs an update.";
const ORBIT: &str = "0102030405060708090a0b0c0d0e0f10";
const ATLAS: &str = "1112131415161718191a1b1c1d1e1f20";
const READING: &str = "2122232425262728292a2b2c2d2e2f30";
const SCOUT: &str = "3132333435363738393a3b3c3d3e3f40";

/// A message or a file, field by field.
pub(super) struct Frame(Vec<u8>);

impl Frame {
    pub fn new(tag: u8) -> Self {
        Self(vec![tag])
    }

    pub fn n(mut self, n: u32) -> Self {
        self.0.extend(n.to_le_bytes());
        self
    }

    fn bytes(mut self, bytes: &[u8]) -> Self {
        self = self.n(bytes.len() as u32);
        self.0.extend(bytes);
        self
    }

    pub fn s(self, text: &str) -> Self {
        self.bytes(text.as_bytes())
    }

    fn workspace(self, id: &str, folder: &Path, stage: &str, issue: &str) -> Self {
        self.s(id).s(folder.to_str().unwrap()).s(stage).s(issue)
    }

    /// Hourly, with a reply due long ago.
    fn bot(self, id: &str, workspace: &str) -> Self {
        let bot = self.s(id).s(workspace).s("Scout").s("local").s("Read the local notes.");
        bot.n(0).n(60).n(1).n(0).bytes(&[7; 32])
    }

    fn terminals(self, ids: &[u32]) -> Self {
        ids.iter().fold(self.n(ids.len() as u32), |frame, &id| frame.n(id))
    }

    pub fn file(self) -> Vec<u8> {
        [(self.0.len() as u32).to_le_bytes().to_vec(), self.0].concat()
    }
}

pub(super) fn private(path: &Path, bytes: &[u8]) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let _ = std::fs::DirBuilder::new().mode(0o700).create(path.parent().unwrap());
    // A file of its own, as a rename puts it there: the copy that was flushed
    // last is the same one by another name.
    let _ = std::fs::remove_file(path);
    std::fs::write(path, bytes).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// The catalog and the names beside it as 0.16.0 wrote them, with a bot in
/// each. Two workspaces share the folder Orbit.
fn saved_before(host: &Host) -> [(PathBuf, Vec<u8>); 2] {
    let (orbit, atlas) = (host.0.join("Orbit"), host.0.join("Atlas"));
    for folder in [&orbit, &atlas] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let catalog = Frame::new(1).n(2).workspace(ORBIT, &orbit, "review", "team/Orbit#5").workspace(ATLAS, &atlas, "todo", "");
    let names = Frame::new(1).n(1).s(ATLAS).s("Maps").n(1).workspace(READING, &orbit, "done", "").s("Reading list");
    let files = [
        (host.0.join("state/restore.projects"), catalog.n(1).bot(SCOUT, ORBIT).file()),
        (host.0.join("state/restore.projects.names"), names.n(1).bot(&SCOUT.replace('3', "4"), READING).file()),
    ];
    for (path, bytes) in &files {
        private(path, bytes);
    }
    files
}

fn copy(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".before-0.17");
    name.into()
}

#[test]
fn a_catalog_with_bots_keeps_its_workspaces_and_one_untouched_copy() {
    use std::os::unix::fs::PermissionsExt;
    let host = Host::new();
    let files = saved_before(&host);
    let history = host.0.join(format!("state/restore.projects.{SCOUT}.history"));
    private(&history, b"a conversation");
    let list = host.ok(&["projects", "list"]);
    for (id, name) in [(ORBIT, "Orbit"), (ATLAS, "Maps"), (READING, "Reading list")] {
        let row = list.split_once(id).unwrap_or_else(|| panic!("{name}: {list}")).1.split('}').next().unwrap();
        assert!(row.contains(&format!(r#""name":"{name}""#)), "{row}");
        assert!(row.contains(r#""stage":"doing","terminals":[],"issue":"""#), "{row}");
    }
    assert!(list.contains(r#"],"bots":[],"agents":["#) && !list.contains("Scout"), "{list}");
    for (path, bytes) in &files {
        assert_eq!(&std::fs::read(copy(path)).unwrap(), bytes);
        assert_eq!(std::fs::metadata(copy(path)).unwrap().permissions().mode() & 0o777, 0o600);
    }

    // The next change writes what every version since 0.15 reads.
    let (orbit, atlas) = (host.0.join("Orbit"), host.0.join("Atlas"));
    host.ok(&["projects", "forget", READING]);
    host.ok(&["projects", "share", ORBIT, "Second look"]);
    let list = host.ok(&["projects", "list"]);
    let second = list.split(r#"{"id":""#).find(|row| row.contains("Second look")).unwrap().split('"').next().unwrap();
    let catalog = Frame::new(1).n(2).workspace(ORBIT, &orbit, "doing", "").workspace(ATLAS, &atlas, "doing", "").n(0);
    assert_eq!(std::fs::read(&files[0].0).unwrap(), catalog.file());
    let names = Frame::new(1).n(1).s(ATLAS).s("Maps").n(1).workspace(second, &orbit, "doing", "").s("Second look").n(0);
    // Behind that, where none of them reads, whose names a person gave.
    let mut given = [ATLAS, second];
    given.sort();
    assert_eq!(std::fs::read(&files[1].0).unwrap(), given.iter().fold(names.n(2), |names, id| names.s(id)).file());
    assert_eq!(std::fs::read(&history).unwrap(), b"a conversation");

    // An earlier version can come back and save a bot again. The copy
    // stays the one of before the first update.
    host.ok(&["shutdown"]);
    let again = Frame::new(1).n(1).workspace(ATLAS, &atlas, "done", "").n(1).bot(SCOUT, ATLAS).file();
    std::fs::write(&files[0].0, again).unwrap();
    std::fs::remove_file(&files[1].0).unwrap();
    assert!(host.ok(&["projects", "list"]).contains(ATLAS));
    for (path, bytes) in &files {
        assert_eq!(&std::fs::read(copy(path)).unwrap(), bytes);
    }
}

#[test]
fn nothing_that_follows_the_workspaces_can_keep_a_catalog_from_loading() {
    let host = Host::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir(&folder).unwrap();
    let (path, beside) = (host.0.join("state/restore.projects"), host.0.join("state/restore.projects.names"));
    let catalog = || Frame::new(1).n(1).workspace(ORBIT, &folder, "doing", "");
    let names = || Frame::new(1).n(0).n(1).workspace(READING, &folder, "doing", "").s("Reading list");
    type Tail = fn(Frame) -> Frame;
    let tails: [(&str, Tail); 6] = [
        ("nothing", |f| f),
        ("half a count", |mut f| {
            f.0.extend([1, 0]);
            f
        }),
        ("something of a later version", |f| f.n(0).s("something new")),
        ("a bot of an unknown workspace", |f| f.n(1).bot(SCOUT, ATLAS)),
        ("half a bot", |f| f.n(1).s(SCOUT)),
        ("more bots than there ever were", |f| f.n(u32::MAX)),
    ];
    for (what, tail) in tails {
        private(&path, &tail(catalog()).file());
        private(&beside, &tail(names()).file());
        let list = host.run(&["projects", "list"]);
        let text = String::from_utf8_lossy(&list.stdout);
        assert!(text.contains(ORBIT) && text.contains(READING), "{what}: {list:?}");
        // Only a file with bots is copied.
        assert!([&path, &beside].iter().all(|file| copy(file).exists() == what.contains("bot")), "{what}");
        host.ok(&["shutdown"]);
    }
    // Where a row itself ends too early, the copy flushed last has it, and the
    // file as it was is kept.
    let mut cut = catalog().0;
    cut.truncate(cut.len() - 2);
    private(&path, &Frame(cut).file());
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(ORBIT) && list.contains(READING), "{list}");
    assert!(host.0.join("state/restore.projects.aside-1").exists());
}

/// Moonship was replaced, and the Core of before still runs.
fn core_of_before(host: &Host) -> UnixListener {
    host.ok(&["shutdown"]);
    let socket = host.0.join("r/core.sock");
    let _ = std::fs::remove_file(&socket);
    UnixListener::bind(&socket).unwrap()
}

/// What one worker asks it, in order, while it gives these answers.
fn asked(core: &UnixListener, answers: Vec<Frame>) -> std::thread::JoinHandle<Vec<Vec<u8>>> {
    use std::io::Write;
    let core = core.try_clone().unwrap();
    std::thread::spawn(move || {
        let mut worker = Client(core.accept().unwrap().0);
        let answer = |answer: Frame| {
            let request = worker.read();
            worker.0.write_all(&answer.file()).unwrap();
            request
        };
        answers.into_iter().map(answer).collect()
    })
}

fn request(args: &[&str]) -> Vec<u8> {
    args.iter().fold(Frame::new(56).n(args.len() as u32), |frame, arg| frame.s(arg)).0
}

/// A Core or a window from before the update reads and writes this private
/// form as well.
#[test]
fn the_private_list_is_read_and_written_as_before() {
    let host = Host::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir(&folder).unwrap();
    let main = field(&host.ok(&["projects", "add", folder.to_str().unwrap()]), "id").to_owned();
    host.ok(&["projects", "open", &main]);
    host.ok(&["projects", "share", &main, "Reading list"]);
    let list = host.ok(&["projects", "list"]);
    let reading = field(list.split_once(main.as_str()).unwrap().1, "id");
    let folded = Frame::new(25).n(1).workspace(&main, &folder, "doing", "").terminals(&[1, 2]).s("");
    assert_eq!(host.core(&["list"]), folded.0);
    let rows = |stage: &str, issue: &str| {
        let first = Frame::new(25).n(2).workspace(&main, &folder, stage, issue).terminals(&[1]);
        first.workspace(reading, &folder, stage, issue).terminals(&[2])
    };
    let titles = |frame: Frame| frame.n(1).n(0).s("").n(1).s("Reading list");
    assert_eq!(host.core(&["with-titles", "list"]), titles(rows("doing", "").s("")).0);

    let core = core_of_before(&host);
    let bots = format!(r#"{{"id":"{SCOUT}","name":"Scout","workspace":"{main}","agent":"local"}}"#);
    let old = titles(rows("review", "team/Orbit#5").s(&bots));
    // It knows neither work without a project nor a task: twice it says so.
    let asked = asked(&core, vec![Frame::new(4).s("Unknown Projects command."), Frame::new(4).s("Unknown Projects command."), old]);
    let seen = host.ok(&["projects", "list"]);
    assert_eq!(asked.join().unwrap(), [request(&["with-temps", "list"]), request(&["with-tasks", "list"]), request(&["with-titles", "list"])]);
    std::fs::remove_file(host.0.join("r/core.sock")).unwrap();
    assert_eq!(seen, list.replace(r#","named":true"#, "").replace(r#","workspaceTasks":true,"taskAgents":[],"chatAgents":[],"setups":true,"agentModels":true,"uploads":true,"startKeys":true,"conversations":true,"profiles":[],"profileProblems":[],"agentVersions":true,"profileSetup":true,"profileCarry":true,"profileSignIn":true,"agentUpdates":true,"moonshipUpdates":true,"mcpServers":true,"lastStart":{"place":"folder","always":""},"actions":true,"pullRequests":true,"begin":1,"abreast":1,"making":1,"turns":2,"ports":true,"projectRepositories":true,"tempProjects":true,"temps":[]"#, ""));
}

#[test]
fn a_core_of_before_gets_an_empty_link_and_no_command_that_left() {
    let host = Host::new();
    let (repo, id) = host.saved_repo();
    let core = core_of_before(&host);
    assert!(host.fails(&["projects", "move", &id, "review"]).contains(LEFT));
    let mut sent = Vec::new();
    std::io::Read::read_to_end(&mut core.accept().unwrap().0, &mut sent).unwrap();
    assert_eq!(sent, b"");

    let folder = repo.to_str().unwrap();
    // It knows no `repositories-of` and no `place`: the folder it tells of
    // is its one repository and that place.
    let known = |text: &str| Frame::new(18).s(text);
    let folder_alone = || [Frame::new(4).s("Unknown Projects command."), known(folder)];
    let answers = [folder_alone(), folder_alone(), folder_alone(), folder_alone(), [known("ready"), known("7")]].into_iter().flatten().collect();
    let asked = asked(&core, answers);
    let result = host.ok(&["projects", "create", &id, "Better search"]);
    assert_eq!(integer(&result, "version"), 1);
    assert_eq!(integer(&result, "terminal"), 7);
    let asked = asked.join().unwrap();
    std::fs::remove_file(host.0.join("r/core.sock")).unwrap();
    let project = std::fs::read_dir(host.0.join("Moonship Workspaces")).unwrap().next().unwrap().unwrap();
    let made = project.path().join("better-search");
    let made = made.to_str().unwrap();
    assert_eq!(asked[..8], ["repositories-of", "place", "place", "place"].map(|word| [request(&[word, &id]), request(&["folder", &id])]).concat());
    assert_eq!(asked[8], request(&["creation-slot", &id, made, "", "Better search"]));
    assert_eq!(asked[9], request(&["open-created", &id, made, "", "", "", "Better search"]));
}

/// A phone of before shows the Tasks it read before this computer was
/// updated, and starts a workspace for one of them.
#[test]
fn a_workspace_for_a_github_task_starts_without_the_link() {
    let (there, here) = (Host::new(), Host::new());
    let repo = there.repo();
    let id = field(&there.ok(&["projects", "add", repo.to_str().unwrap()]), "id").to_owned();
    here.bridge_to(&there);
    let key = field(&there.ok(&["projects", "bases", &id]), "key").to_owned();
    let hex = |text: &str| (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect::<Vec<_>>();
    let digest = Command::new(if cfg!(target_os = "linux") { "sha256sum" } else { "shasum" }).args(if cfg!(target_os = "linux") { &[][..] } else { &["-a", "256"] }).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn();
    let folder = {
        use std::io::Write;
        let mut digest = digest.unwrap();
        digest.stdin.take().unwrap().write_all(repo.to_str().unwrap().as_bytes()).unwrap();
        String::from_utf8(digest.wait_with_output().unwrap().stdout).unwrap()[..64].to_owned()
    };
    let call = |kind: u32| Frame::new(46).n(0).bytes(&hex(&folder)).n(kind).s(&id).s("team/Orbit#5");
    let preview = here.frame(&call(4).n(0).0).read();
    assert_eq!(preview[0], 1, "{preview:?}");
    let made = here.frame(&call(5).s("Keep the first").n(2).bytes(&hex(&key)).s("keep-the-first").s("").0).read();
    assert_eq!(made, Frame::new(2).n(1).0);
    let list = there.ok(&["projects", "list"]);
    assert!(list.contains(r#""branch":"ms/keep-the-first","stage":"doing","terminals":[1],"issue":"""#), "{list}");
    // The Bridge of before sends these two to this Core.
    let other = there.0.join("Elsewhere");
    let slot = there.core(&["creation-slot", &id, other.to_str().unwrap(), "team/Orbit#5", "Elsewhere"]);
    assert_eq!(slot, Frame::new(18).s("ready").0);
    let parallel = there.0.join("parallel");
    git(&repo, &["worktree", "add", "--quiet", "-b", "ms/parallel", parallel.to_str().unwrap()]);
    let opened = there.core(&["open-created", &id, parallel.to_str().unwrap(), "team/Orbit#5", "", "", "Parallel"]);
    assert_eq!(opened, Frame::new(18).s("2").0);
    let list = there.ok(&["projects", "list"]);
    assert!(list.contains(r#""name":"Parallel""#) && !list.contains("team/Orbit"), "{list}");
}

#[test]
fn a_command_that_left_says_so_to_every_device_and_changes_nothing() {
    let (there, here) = (Host::new(), Host::new());
    let repo = there.repo();
    git(&repo, &["remote", "add", "origin", "https://github.com/team/Orbit.git"]);
    let id = field(&there.ok(&["projects", "add", repo.to_str().unwrap()]), "id").to_owned();
    here.bridge_to(&there);
    let list = there.ok(&["projects", "list"]);
    let id = id.as_str();
    for args in [
        &["move", id, "review"][..],
        &["move"],
        &["link", id, "team/Orbit#5"],
        &["link", id, ""],
        &["github", id],
        &["github-state", id, "team/Orbit", "issue", "5", "closed", "confirm"],
        &["github-state"],
        &["bot-add", id, "Scout", "local", "Read the local notes."],
        &["bot-edit", SCOUT, "Scout", "local", "Read the local notes."],
        &["bot-run", SCOUT, ""],
        &["bot-run", SCOUT, "Continue", "revision"],
        &["bot-stop", SCOUT, "turn"],
        &["bot-history", SCOUT],
        &["bot-schedule", SCOUT, "60"],
        &["bot-remove", SCOUT],
    ] {
        let reason = there.fails(&[&["projects"], args].concat());
        assert!(reason.contains(LEFT), "{args:?} {reason}");
        let reason = here.fails(&[&["--on", "studio", "projects"], args].concat());
        assert!(reason.contains(LEFT), "{args:?} {reason}");
        // A phone asks over its Bridge, a window of before its own Core.
        for reply in [here.frame(&request(args)).read(), there.core(args), there.core(&[&["with-titles"], args].concat())] {
            let text = String::from_utf8_lossy(&reply);
            assert!(reply[0] == 4 && text.contains(LEFT), "{args:?} {text}");
        }
    }
    assert_eq!(there.ok(&["projects", "list"]), list);
    assert!(!there.0.join("Moonship Workspaces").exists());
    // It doesn't wait for a message to read either.
    let mut waiting = there.command(&["projects", "bot-run", SCOUT, "-"]);
    let mut waiting = waiting.stdin(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    let typing = waiting.stdin.take();
    until(|| waiting.try_wait().unwrap().is_some());
    drop(typing);
    assert!(String::from_utf8_lossy(&waiting.wait_with_output().unwrap().stderr).contains(LEFT));
}

/// A window of before has Find in Files still, and asks it of this computer.
#[test]
fn find_in_files_says_that_it_left_and_nothing_is_replaced() {
    let (there, here) = (Host::new(), Host::new());
    let (repo, id) = there.saved_repo();
    let notes = repo.join("notes.txt");
    std::fs::write(&notes, "the socket waits\n").unwrap();
    here.bridge_to(&there);
    let id = id.as_str();
    // The digest its search would have told of the file as it is.
    let digest = "177364657e0629aeaac609d026a0a48d0d87374b42368ace05acfb7b6a65f7fc";
    for args in [
        &["find", id, "socket"][..],
        &["find", id, "sock.t", "--case", "--word", "--regex", "--files", "*.txt, !tests"],
        &["find"],
        &["replace", id, "socket", "--with", "conn", "--", "notes.txt", digest, ""],
        &["replace-undo", id, "0123456789abcdef01234567"],
    ] {
        for reason in [there.fails(&[&["projects"], args].concat()), here.fails(&[&["--on", "studio", "projects"], args].concat())] {
            assert!(reason.contains(FIND_LEFT), "{args:?} {reason}");
        }
        for reply in [here.frame(&request(args)).read(), there.core(args)] {
            assert_eq!(reply, Frame::new(4).s(FIND_LEFT).0, "{args:?} {}", String::from_utf8_lossy(&reply));
        }
    }
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "the socket waits\n");
}

/// What a Replace kept of the files it changed, for its Undo, is of no use
/// to anyone any more.
#[test]
fn what_a_replace_kept_for_its_undo_goes_and_no_other_file_beside_it() {
    let host = Host::new();
    let kept = host.0.join("state/replaced");
    std::fs::create_dir_all(&kept).unwrap();
    let undos = ["0123456789abcdef01234567", "fedcba9876543210fedcba98"].map(|token| kept.join(token));
    for undo in &undos {
        private(undo, b"what a file held");
    }
    host.ok(&["projects", "list"]);
    until(|| !kept.exists());
    assert!(host.0.join("state/restore").exists());
    host.ok(&["shutdown"]);
    // A folder with something of the person's in it stays, with that.
    std::fs::create_dir(&kept).unwrap();
    let own = kept.join("notes.txt");
    private(&own, b"mine");
    private(&undos[0], b"what a file held");
    host.ok(&["projects", "list"]);
    until(|| !undos[0].exists());
    assert_eq!(std::fs::read(&own).unwrap(), b"mine");
}
