//! A server's Moonship, which is one program alone, and a second copy on one
//! computer.
use super::*;
use std::os::unix::fs::MetadataExt as _;
use std::path::PathBuf;

#[cfg(target_os = "linux")]
fn candidate(ms: &Moonship, after_check: &str) {
    let real = ms.dir.join("moonship.real");
    program::place(&real, 1);
    ms.install(format!(
        "#!/bin/sh\nif [ \"$#\" = 1 ]; then\n{after_check}\nfi\nexec '{}' \"$@\"\n",
        real.display(),
    ).as_bytes());
}

#[cfg(target_os = "linux")]
fn job(ms: &Moonship) -> String {
    let id = ms.open(&["sh", "-c", "echo $$ > \"$HOME/job\"; echo ready; exec cat"]);
    ms.wait_for_screen(&id, |lines| lines.contains(&"ready"));
    let pid = std::fs::read_to_string(ms.dir.join("home/job")).unwrap().trim().to_owned();
    assert!(still_running(&pid));
    pid
}

/// A package of Linux.
#[cfg(target_os = "linux")]
#[test]
fn installing_one_copy_does_not_activate_a_different_one() {
    let ms = Moonship::new();
    let pid = job(&ms);
    // A was replaced on disk, for instance by a package manager. It
    // still works, and records any attempt to start its new Keeper.
    candidate(&ms, r#"if [ "$1" = keeper ]; then echo activated > "$HOME/other"; fi"#);

    // B is a normal extracted package in the same account. Only the
    // presence of the icon and browser files matters for this command.
    let folder = ms.dir.join("unpacked/moonship");
    for dir in ["bin", "lib/moonship", "share"] {
        std::fs::create_dir_all(folder.join(dir)).unwrap();
    }
    std::fs::write(folder.join("VERSION"), version!()).unwrap();
    std::fs::write(folder.join("lib/moonship/browser.so"), "").unwrap();
    std::fs::write(folder.join("share/moonship.svg"), "").unwrap();
    let exe = folder.join("bin/moonship");
    program::place(&exe, 3);
    let out = ms.command_from(&exe, &["install"]).env("XDG_CACHE_HOME", ms.dir.join("cache")).output().unwrap();
    assert!(ms.dir.join("home/.local/lib/moonship/bin/moonship").is_file(), "{out:?}");
    assert!(still_running(&pid));
    assert!(!ms.dir.join("home/other").exists(), "installing B executed A's new Keeper: {out:?}");
}

/// A server's Moonship, one program alone, and the release after it, in a list
/// signed with a key of this test's.
pub(super) struct Server {
    pub(super) ms: Moonship,
    program: PathBuf,
    pub(super) releases: Vec<(&'static str, String)>,
}

impl Server {
    /// Its next version is `next`, which is the program under test with that
    /// number.
    pub(super) fn new(next: &str) -> Server {
        let ms = Moonship::new();
        let (program, release) = (ms.dir.join("home/.local/lib/moonship/bin/moonship"), ms.dir.join("release"));
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&release).unwrap();
        program::place(&program, 0);
        let mut server = Server { ms, program, releases: Vec::new() };
        server.releases_as(next, |to| program::packed_as(to, next));
        let feed = format!("file://{}", release.join("servers.txt").display());
        let trust = std::fs::read_to_string(release.join("public.pem")).unwrap();
        server.releases = vec![("MOONSHIP_UPDATE_FEED", feed), ("MOONSHIP_UPDATE_TRUST", trust)];
        server
    }

    /// Puts out `next`, whose package `packs` writes, in place of what is there.
    pub(super) fn releases_as(&self, next: &str, packs: impl FnOnce(&std::path::Path)) {
        let release = self.ms.dir.join("release");
        let name = match (cfg!(target_os = "macos"), cfg!(target_arch = "aarch64")) {
            (true, _) => "macos-arm64",
            (false, true) => "linux-aarch64",
            (false, false) => "linux-x86_64",
        };
        let _ = std::fs::remove_file(release.join(format!("moonship-server-{name}.gz")));
        packs(&release.join(format!("moonship-server-{name}.gz")));
        // That of macOS itself knows no such key.
        let signs = format!(
            "PATH=/opt/homebrew/bin:/usr/local/bin:$PATH
            printf 'moonship-servers-v1 {next}\\n{name} %s %s\\n' $(wc -c < moonship-server-{name}.gz) $(openssl dgst -sha256 -r moonship-server-{name}.gz | cut -d ' ' -f 1) > servers.txt
            [ -e secret.pem ] || openssl genpkey -algorithm ed25519 -out secret.pem; openssl pkey -in secret.pem -pubout -out public.pem
            openssl pkeyutl -sign -rawin -inkey secret.pem -in servers.txt -out servers.txt.sig"
        );
        let signed = Command::new("/bin/sh").args(["-euc", &signs]).current_dir(&release).output().unwrap();
        assert!(signed.status.success(), "{}", String::from_utf8_lossy(&signed.stderr));
    }

    /// As `opens`, and the process of what goes on there.
    pub(super) fn opens_job(&self) -> (String, String) {
        let (opened, id) = self.run(&["open", "--", "sh", "-c", "echo $$ > \"$HOME/job\"; echo before; exec sleep 600"]);
        assert!(opened, "{id}");
        self.ms.wait_for_screen(id.trim(), |rows| rows.contains(&"before"));
        (id.trim().to_owned(), std::fs::read_to_string(self.ms.dir.join("home/job")).unwrap().trim().to_owned())
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.ms.command_from(&self.program, args);
        command.envs(self.releases.clone());
        command
    }

    /// Whether `args` went well there, and all it said.
    pub(super) fn run(&self, args: &[&str]) -> (bool, String) {
        let out = self.command(args).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
    }

    /// A Terminal with something that goes on in it.
    fn opens(&self) -> String {
        let (opened, id) = self.run(&["open", "--", "sh", "-c", "echo before; exec sleep 600"]);
        assert!(opened, "{id}");
        self.ms.wait_for_screen(id.trim(), |rows| rows.contains(&"before"));
        id.trim().to_owned()
    }

    pub(super) fn version(&self) -> String {
        self.run(&["--version"]).1.trim().trim_start_matches("Moonship ").to_owned()
    }

    /// Whether the Core runs what stands there. It runs a file by another name
    /// once that gave its place to a new one.
    pub(super) fn runs_it(&self) -> bool {
        executable_inode(self.ms.core_pid().trim()) == std::fs::metadata(&self.program).unwrap().ino()
    }

    /// The book of updates, as it is on the disk.
    fn book(&self) -> String {
        std::fs::read_to_string(self.ms.dir.join("state/updates")).unwrap_or_default()
    }

    /// What is beside the program, in the order of their names.
    pub(super) fn beside(&self) -> Vec<String> {
        let all = std::fs::read_dir(self.program.parent().unwrap()).unwrap();
        let mut names: Vec<String> = all.map(|entry| entry.unwrap().file_name().into_string().unwrap()).filter(|name| name != "moonship").collect();
        names.sort();
        names
    }
}

/// The name of this version where it was set aside.
fn set_aside() -> String {
    format!("moonship-{}", version!())
}

#[test]
fn a_program_alone_becomes_the_next_version_and_every_terminal_lives_on() {
    let server = Server::new("99.0.0");
    let id = server.opens();
    let keeper = std::fs::read_to_string(server.ms.dir.join("run/keeper.pid")).unwrap();
    let (ok, said) = server.run(&["update", "--check"]);
    assert!(ok && said.contains("99.0.0"), "{said}");
    let told = brought::brought(&server.ms.dir.join("run"), "");
    assert!(told.contains(r#""to":"99.0.0""#) && told.contains(r#""state":"done""#), "{told}");
    assert!(server.version() == "99.0.0" && server.runs_it());
    assert_eq!(std::fs::read_to_string(server.ms.dir.join("home/.local/lib/moonship/VERSION")).unwrap(), "99.0.0\n");
    assert_eq!(std::fs::read_to_string(server.ms.dir.join("run/keeper.pid")).unwrap(), keeper);
    server.ms.wait_for_screen(&id, |rows| rows.contains(&"before"));
    // The one before stays until the new one has served for a while, where the
    // Keeper finds it.
    assert_eq!(server.beside(), [set_aside()]);
    let before = format!("{}\n{}\n", version!(), server.program.with_file_name(set_aside()).display());
    assert_eq!(std::fs::read_to_string(server.ms.dir.join("state/before")).unwrap(), before);
}

/// Nobody is there: it does not ask. Told as done by itself, and nothing of it
/// is among the Terminals.
#[test]
fn a_moonship_that_nobody_looks_after_becomes_the_next_version_by_itself() {
    let mut server = Server::new("99.0.0");
    server.releases.extend([("MOONSHIP_TEST_PUBLIC", "0".into()), ("MOONSHIP_TEST_MINUTE", "1000".into())]);
    std::fs::write(server.ms.dir.join("looks-after"), "100").unwrap();
    let id = server.opens();
    let keeper = std::fs::read_to_string(server.ms.dir.join("run/keeper.pid")).unwrap();
    let deadline = patience();
    while !(server.book().contains(r#""state":"done""#) && server.book().contains(r#""by_itself":true"#)) {
        assert!(Instant::now() < deadline, "it stayed as it was: {}", server.book());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(server.version() == "99.0.0" && server.runs_it());
    assert_eq!(server.ms.ok(&["layout"]), format!("tab {id}\n"));
    assert_eq!(std::fs::read_to_string(server.ms.dir.join("run/keeper.pid")).unwrap(), keeper);
    // It has served for a while: nobody needs the one before any more.
    while !server.beside().is_empty() {
        assert!(Instant::now() < deadline, "what was set aside stays: {:?}", server.beside());
        std::thread::sleep(Duration::from_millis(50));
    }
    server.ms.wait_for_screen(&id, |rows| rows.contains(&"before"));
}

/// One that is broken for everybody is found in the first hours, and taken
/// back: so it comes by itself only after them, and at once where a person asks.
#[test]
fn what_came_out_just_now_does_not_come_by_itself_yet_and_does_with_a_press() {
    let server = Server::new("99.0.0");
    std::fs::write(server.ms.dir.join("looks-after"), "100").unwrap();
    server.opens();
    let cache = if cfg!(target_os = "macos") { "home/Library/Caches/com.bgnresearch.moonship/updates" } else { "home/.cache/moonship/updates" };
    let heard = server.ms.dir.join(cache).join("heard");
    let deadline = patience();
    while !(heard.exists() && server.book().contains(r#""looked":"#)) {
        assert!(Instant::now() < deadline, "it never looked: {} {}", heard.display(), server.book());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(server.version() == version!() && !server.book().contains("99.0.0"), "{}", server.book());
    let told = brought::brought(&server.ms.dir.join("run"), "");
    assert!(server.version() == "99.0.0" && server.runs_it(), "{told}");
}

/// But one that repairs what is worse than anything that may be wrong with it:
/// whoever made it says so, of that version alone.
#[test]
fn what_is_to_come_at_once_waits_for_no_hours() {
    for (says, comes) in [("99.0.0\n", true), ("98.9.9\n", false)] {
        let mut server = Server::new("99.0.0");
        let releases = server.ms.dir.join("releases");
        std::fs::create_dir_all(releases.join("v99.0.0")).unwrap();
        std::fs::write(releases.join("v99.0.0/at-once.txt"), says).unwrap();
        server.releases.push(("MOONSHIP_TEST_AT_ONCE", format!("file://{}", releases.display())));
        std::fs::write(server.ms.dir.join("looks-after"), "100").unwrap();
        server.opens();
        let deadline = patience();
        while !server.book().contains(if comes { r#""state":"done""# } else { r#""looked":"# }) {
            assert!(Instant::now() < deadline, "it stayed as it was: {}", server.book());
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(server.version() == "99.0.0" && server.book().contains(r#""by_itself":true"#), comes, "{}", server.book());
    }
}

/// The runtime folder is full, or the computer too busy to answer within five
/// seconds, as the new version is to take the Terminals over. It is asked for
/// once more when that is over.
#[test]
fn a_server_whose_handoff_was_refused_once_takes_the_update_on_with_the_next_press() {
    let server = Server::new("99.0.0");
    server.opens();
    let runtime = server.ms.dir.join("run");
    // What it hands on is written there first, and cannot be.
    let barred = runtime.join(format!("handoff-{}", server.ms.core_pid().trim()));
    std::fs::create_dir(&barred).unwrap();
    let first = brought::brought(&runtime, "");
    std::fs::remove_dir(barred).unwrap();
    assert!(server.version() == "99.0.0" && !server.runs_it(), "{first}");
    assert!(first.contains(r#""state":"failed""#) && first.contains("Moonship 99.0.0 is installed and waits to be taken on"), "{first}");

    let second = brought::brought(&runtime, "");
    let said = server.run(&["update"]);
    assert!(server.runs_it(), "the Terminals stay on the old version.\nThe press said {second}\nThe command said {said:?}");
}

/// It could not start here, and does not come by itself any more. Whoever asks
/// for all there is has it all the same.
#[test]
fn a_version_that_fell_comes_with_a_press_that_brings_everything() {
    let server = Server::new("99.0.0");
    server.opens();
    std::fs::write(server.ms.dir.join("state/fell"), "99.0.0\n").unwrap();
    let (ok, said) = server.run(&["updates", "all"]);
    assert!(ok && server.version() == "99.0.0" && server.runs_it(), "{said}");
}

/// The computer loses its power, or the command is ended, at any step of an
/// update: a Moonship is there that runs, and the next try comes to its end
/// with the one before beside it.
#[test]
fn an_update_that_is_cut_at_any_step_leaves_a_moonship_that_runs_and_is_done_again() {
    let server = Server::new("99.0.0");
    let (falls, whole) = (server.ms.dir.join("falls"), server.program.parent().unwrap().parent().unwrap());
    let update = || server.command(&["update"]).env("MOONSHIP_TEST_FALL", &falls).output().unwrap();
    for step in 1.. {
        for file in ["exchanged", "exchanged.flushed", "before", "fell"] {
            let _ = std::fs::remove_file(server.ms.dir.join("state").join(file));
        }
        std::fs::remove_dir_all(whole).unwrap();
        std::fs::create_dir_all(server.program.parent().unwrap()).unwrap();
        program::place(&server.program, 0);

        std::fs::write(&falls, format!("cli {step} end")).unwrap();
        let cut = update();
        // The file goes with the one that it ended.
        if falls.exists() {
            assert!(cut.status.success() && step > 10, "{step} steps: {cut:?}");
            break;
        }
        let said = String::from_utf8_lossy(&cut.stderr).into_owned();
        let there = server.version();
        assert!([version!(), "99.0.0"].contains(&there.as_str()), "{there:?} after step {step}: {said}");
        let again = update();
        assert!(again.status.success() && server.version() == "99.0.0", "{again:?} after step {step}: {said}");
        let before: Vec<String> = server.beside().into_iter().filter(|name| !name.starts_with("new.")).collect();
        let [before] = &before[..] else { panic!("{before:?} after step {step}: {said}") };
        let of = server.ms.command_from(&server.program.with_file_name(before), &["--version"]).output().unwrap();
        assert_eq!(String::from_utf8(of.stdout).unwrap().trim(), format!("Moonship {}", version!()), "after step {step}: {said}");
    }
}
