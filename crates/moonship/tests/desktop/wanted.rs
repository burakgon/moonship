//! A computer that a person connected stays connected until they disconnect
//! it (ADR-0068), whatever ends its link: its process is killed, a Mac ends
//! the window with all that it began, a network goes, or ssh refuses it.
use super::computers_card::{line, saved, says};
use super::*;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// The stand-in for ssh. It writes down whom it was asked for, and does what
/// the file `way-HOST` says of the way there, which a test changes meanwhile.
const SSH: &str = r#"#!/bin/sh
host=""; seen=""
for a in "$@"; do
  if [ -n "$seen" ] && [ -z "$host" ]; then host="$a"; fi
  [ "$a" = "--" ] && seen=1
done
echo "$host" >> '@here@/dialed'
case "$(cat "@here@/way-$host" 2>/dev/null)" in
  refused) echo "ssh: connect to host $host port 22: Connection refused" >&2; exit 255 ;;
  unrouted) echo "ssh: connect to host $host port 22: No route to host" >&2; exit 255 ;;
  denied) echo "dev@$host: Permission denied (publickey)." >&2; exit 255 ;;
  slow) sleep 20 ;;
  changed) echo "@    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @" >&2; echo "Host key verification failed." >&2; exit 255 ;;
esac
exec /usr/bin/env -i @sealed@ SHELL='@there@.lab/shell/sh' PATH=/usr/bin:/bin MOONSHIP_RUNTIME_DIR='@there@/r' MOONSHIP_RESTORE='@there@/state/restore' MOONSHIP_SETTINGS='@there@/config/settings' MOONSHIP_AWAKE_TOOL= MOONSHIP_TEST_SYSTEM_BIN='@there@.lab/system-bin' '@bin@' bridge serve
"#;

/// A computer here, and another that every address leads to.
pub(super) struct Lab {
    pub(super) here: Client,
    there: Client,
}

impl Lab {
    /// Connected to that computer under each of these names, which are its
    /// addresses too.
    pub(super) fn connected(names: &[&str]) -> Self {
        let lab = Self { here: Client::new(), there: Client::new() };
        let ssh = [
            ("@here@", lab.here.0.display().to_string()),
            ("@there@", lab.there.0.display().to_string()),
            ("@sealed@", crate::sealed::words(&lab.there.lab(), &lab.there.0)),
            ("@bin@", env!("CARGO_BIN_EXE_moonship").to_owned()),
        ];
        write_lab_program(&lab.here.0.join("ssh"), &ssh.iter().fold(SSH.to_owned(), |ssh, (word, is)| ssh.replace(word, is)));
        lab.there.ok(&["open", "--", "cat"]);
        lab.here.ok(&["open", "--", "cat"]);
        for name in names {
            lab.here.ok(&["bridge", "add", name, &format!("dev@{name}")]);
            assert_eq!(lab.run(&["bridge", "connect", name]), Ok(()));
        }
        lab
    }

    pub(super) fn command(&self, args: &[&str]) -> Command {
        let mut command = self.here.command(args);
        // One that ssh refuses is not tried again for minutes.
        command.env("PATH", format!("{}:/usr/bin:/bin", self.here.0.display())).env("MOONSHIP_LINK_REFUSED_MS", "600");
        command
    }

    /// A command here: what it says where it fails.
    pub(super) fn run(&self, args: &[&str]) -> Result<(), String> {
        let out = self.command(args).output().unwrap();
        if out.status.success() { Ok(()) } else { Err(String::from_utf8(out.stderr).unwrap()) }
    }

    fn window(&self) -> App {
        App::launch(&mut self.command(&["app", "--control"]))
    }

    fn state(&self, name: &str) -> String {
        self.here.ok(&["bridge", "status", name])
    }

    fn online(&self, name: &str) -> bool {
        self.state(name).contains("\tonline\t")
    }

    /// How often ssh was asked for this computer.
    fn dialed(&self, name: &str) -> usize {
        std::fs::read_to_string(self.here.0.join("dialed")).unwrap_or_default().lines().filter(|host| *host == name).count()
    }

    /// What ssh does from now on where it is asked for this computer.
    pub(super) fn way(&self, name: &str, does: &str) {
        let new = self.here.0.join("way.new");
        std::fs::write(&new, does).unwrap();
        std::fs::rename(new, self.here.0.join(format!("way-{name}"))).unwrap();
    }

    /// The processes that hold its links, by the computer each leads to.
    fn held(&self) -> BTreeMap<String, u32> {
        let files = std::fs::read_dir(self.here.0.join("r")).unwrap().flatten().map(|entry| entry.path());
        let holder = |lock: std::path::PathBuf| {
            let pid: u32 = std::fs::read_to_string(lock).ok()?.split_whitespace().last()?.parse().ok()?;
            let runs = Command::new("ps").args(["-o", "args=", "-p", &pid.to_string()]).output().ok()?;
            let runs = String::from_utf8(runs.stdout).ok()?;
            Some((runs.split_once(" bridge supervise ")?.1.split_whitespace().next()?.to_owned(), pid))
        };
        files.filter(|file| file.extension().is_some_and(|end| end == "lock") && file.file_name().unwrap().to_string_lossy().starts_with('b')).filter_map(holder).collect()
    }

    /// Ends the processes of its links as the system ends them, all of them
    /// or this one, which can do nothing more: by their numbers, each begun
    /// by this test.
    pub(super) fn kill(&self, name: Option<&str>) {
        for (_, pid) in self.held().into_iter().filter(|(held, _)| name.is_none_or(|name| name == held)) {
            assert!(Command::new("kill").args(["-KILL", &pid.to_string()]).status().unwrap().success());
            until(|| !self.held().values().any(|held| *held == pid));
        }
    }

    /// What a window that looks every second would have begun by then.
    fn dials_no_more(&self, name: &str) {
        let tried = self.dialed(name);
        std::thread::sleep(Duration::from_millis(2500));
        assert_eq!(self.dialed(name), tried, "{name} was tried again: {}", self.state(name));
    }
}

#[test]
fn a_link_whose_process_is_killed_comes_back_by_itself_and_the_list_never_says_offline() {
    let lab = Lab::connected(&["studio"]);
    let mut app = lab.window();
    until(|| app.way("studio") == "online");
    for tried in 2..4 {
        lab.kill(None);
        until(|| {
            let says = app.way("studio");
            assert!(["online", "connecting", "retrying"].contains(&says.as_str()), "{says}");
            lab.online("studio") && says == "online"
        });
        assert_eq!((lab.dialed("studio"), lab.held().len()), (tried, 1));
    }
}

/// A press and the look of a window can begin one each for the same link, and
/// one of the two goes on.
#[test]
fn a_press_waits_for_the_link_that_another_began_a_moment_before() {
    let lab = Lab::connected(&["studio"]);
    lab.kill(None);
    let held = std::fs::read_dir(lab.here.0.join("r")).unwrap().map(|entry| entry.unwrap().path()).find(|file| {
        file.extension().is_some_and(|end| end == "lock") && file.file_name().unwrap().to_string_lossy().starts_with('b')
    });
    let held = std::fs::File::options().write(true).open(held.unwrap()).unwrap();
    held.lock().unwrap();
    let press = lab.command(&["bridge", "connect", "studio"]).stderr(std::process::Stdio::piped()).spawn().unwrap();
    // Its own process finds it held, and is gone by then.
    std::thread::sleep(Duration::from_millis(700));
    drop(held);
    let mut first = lab.command(&["bridge", "supervise", "studio", "wanted"]).spawn().unwrap();
    let press = press.wait_with_output().unwrap();
    assert!(press.status.success(), "{}", String::from_utf8_lossy(&press.stderr));
    assert!(lab.online("studio") && lab.dialed("studio") == 2);
    lab.kill(None);
    first.wait().unwrap();
}

/// macOS ends an app that is forced to quit with every process it began, and
/// the links with it, whoever began those.
#[test]
fn the_window_after_one_that_ended_with_all_it_began_connects_every_computer_again_but_those_disconnected() {
    let lab = Lab::connected(&["studio", "attic", "cellar"]);
    lab.here.ok(&["bridge", "add", "shed", "dev@shed"]);
    let mut app = lab.window();
    until(|| app.way("studio") == "online" && app.way("attic") == "online");
    assert_eq!(lab.run(&["bridge", "disconnect", "cellar"]), Ok(()));
    drop(app);
    assert_eq!(lab.held().into_keys().collect::<Vec<_>>(), ["attic", "studio"]);
    lab.kill(None);
    let mut app = lab.window();
    until(|| lab.online("studio") && lab.online("attic"));
    until(|| app.way("studio") == "online" && app.way("attic") == "online");
    lab.dials_no_more("cellar");
    assert_eq!(["studio", "attic", "cellar", "shed"].map(|name| lab.dialed(name)), [2, 2, 1, 0]);
    assert!(lab.state("cellar").contains("\toffline\t") && lab.state("shed").contains("\toffline\t"));
    // So it is once Moonship was ended whole, too.
    drop(app);
    lab.here.ok(&["shutdown"]);
    lab.kill(None);
    let _app = lab.window();
    until(|| lab.online("studio") && lab.online("attic"));
    lab.dials_no_more("cellar");
    assert_eq!((lab.dialed("cellar"), lab.dialed("shed")), (1, 0));
}

#[test]
fn a_computer_that_does_not_answer_is_tried_until_it_does_and_its_row_says_why_meanwhile() {
    for (way, says_why) in [
        ("refused", "Retrying… studio did not answer. Is it on, and can you reach it with ssh?"),
        ("unrouted", "Retrying… studio did not answer. Is it on, and can you reach it with ssh?"),
        ("denied", "Retrying… The key was refused. Check ~/.ssh/config."),
    ] {
        let lab = Lab::connected(&["studio"]);
        lab.way("studio", way);
        lab.kill(None);
        let mut app = lab.window();
        app.ask("computers");
        says(&mut app, "computers-row studio", &format!("retrying | studio | {says_why}"));
        assert!(line(&mut app, "computers-button studio").ends_with(" Try Again"), "{}", app.scene());
        assert_eq!(app.way("studio"), "retrying");
        assert!(saved(&lab.here).contains("\tretrying\t"), "{}", saved(&lab.here));
        // By itself, without a press, and by one process.
        let tried = lab.dialed("studio");
        until(|| lab.dialed("studio") > tried + 1);
        assert_eq!(lab.held().len(), 1);
        lab.way("studio", "");
        until(|| lab.online("studio"));
        says(&mut app, "computers-row studio", "online | studio | Online");
    }
}

/// Who asks for it does not wait for the next try.
#[test]
fn try_again_tries_at_once_a_computer_that_ssh_refused() {
    let lab = Lab::connected(&["studio"]);
    lab.way("studio", "denied");
    lab.kill(None);
    let mut app = App::launch(lab.command(&["app", "--control"]).env("MOONSHIP_LINK_REFUSED_MS", "600000"));
    app.ask("computers");
    says(&mut app, "computers-row studio", "retrying | studio | Retrying… The key was refused.");
    let tried = lab.dialed("studio");
    app.click("computers-button studio");
    until(|| lab.dialed("studio") == tried + 1);
    says(&mut app, "computers-row studio", "retrying | studio | Retrying… The key was refused.");
    lab.dials_no_more("studio");
    lab.way("studio", "");
    app.click("computers-button studio");
    until(|| lab.online("studio"));
    assert_eq!((lab.dialed("studio"), lab.held().len()), (tried + 2, 1));
}

#[test]
fn a_computer_that_shows_another_key_waits_for_the_person_and_says_so() {
    let lab = Lab::connected(&["studio"]);
    let mut app = lab.window();
    until(|| app.way("studio") == "online");
    lab.way("studio", "changed");
    lab.kill(None);
    until(|| lab.dialed("studio") == 2);
    app.ask("computers");
    says(&mut app, "computers-row studio", "failed | studio | Its host key changed. Check ~/.ssh/known_hosts, then try again.");
    lab.dials_no_more("studio");
    drop(app);
    let mut app = lab.window();
    app.ask("computers");
    says(&mut app, "computers-row studio", "failed | studio | ");
    lab.dials_no_more("studio");
    // It is theirs to say that it is well.
    lab.way("studio", "");
    app.click("computers-button studio");
    until(|| lab.online("studio"));
}

#[test]
fn two_windows_that_start_at_once_begin_one_link() {
    let lab = Lab::connected(&["studio"]);
    lab.kill(None);
    let _windows = std::thread::scope(|scope| [scope.spawn(|| lab.window()), scope.spawn(|| lab.window())].map(|window| window.join().unwrap()));
    until(|| lab.online("studio"));
    lab.dials_no_more("studio");
    assert_eq!((lab.dialed("studio"), lab.held().len()), (2, 1));
}

/// An earlier Moonship kept no word of what a person asked for. What it left
/// tells it, and it reads the same folder still.
#[test]
fn the_computers_an_earlier_moonship_connected_are_wanted_and_those_disconnected_there_are_not() {
    let lab = Lab::connected(&["studio", "attic", "cellar"]);
    lab.here.ok(&["bridge", "add", "shed", "dev@shed"]);
    assert_eq!(lab.run(&["bridge", "disconnect", "cellar"]), Ok(()));
    let folder = lab.here.0.join("config/bridges");
    let words = || {
        let mut words: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).filter(|name| name.ends_with(".link")).collect();
        words.sort();
        words
    };
    // Each begins with a dot, as nothing does that it takes for a computer.
    assert_eq!(words(), [".attic.link", ".cellar.link", ".studio.link"]);
    words().iter().for_each(|word| std::fs::remove_file(folder.join(word)).unwrap());
    lab.kill(None);
    let mut app = lab.window();
    until(|| app.way("studio") == "online" && app.way("attic") == "online");
    lab.dials_no_more("cellar");
    assert_eq!(["studio", "attic", "cellar", "shed"].map(|name| lab.dialed(name)), [2, 2, 1, 0]);
    // What it concluded is kept, as its link's own file goes with a restart.
    until(|| words().len() == 3);
    assert_eq!(std::fs::read_to_string(folder.join(".cellar.link")).unwrap().trim(), "disconnected");
    assert_eq!(std::fs::read_to_string(folder.join(".attic.link")).unwrap().trim(), "connected");
}

/// A command waits for no computer, and says that Moonship does.
#[test]
fn a_command_that_connects_in_vain_says_why_and_the_computer_is_connected_once_it_answers() {
    let lab = Lab::connected(&[]);
    lab.here.ok(&["bridge", "add", "studio", "dev@studio"]);
    lab.way("studio", "unrouted");
    let began = Instant::now();
    let said = lab.run(&["bridge", "connect", "studio"]).unwrap_err();
    assert!(said.contains("No route to host") && said.trim_end().ends_with("Moonship tries again by itself. To stop it: moonship bridge disconnect studio"), "{said}");
    // One it only waited for would take thirteen.
    assert!(began.elapsed() < Duration::from_secs(12), "{:?}", began.elapsed());
    lab.way("studio", "");
    until(|| lab.online("studio"));
    // Disconnected while it is away, it is left alone.
    lab.way("studio", "refused");
    lab.kill(None);
    assert!(lab.run(&["bridge", "connect", "studio"]).is_err());
    assert_eq!(lab.run(&["bridge", "disconnect", "studio"]), Ok(()));
    assert!(lab.held().is_empty() && lab.state("studio").contains("\toffline\t"));
    let _app = lab.window();
    lab.dials_no_more("studio");
}

/// A press on a row of a computer that is on its way back is a person's too.
#[test]
fn removing_a_computer_that_is_away_ends_its_link_and_it_never_comes_back() {
    let lab = Lab::connected(&["studio"]);
    lab.way("studio", "refused");
    lab.kill(None);
    let mut app = lab.window();
    until(|| app.way("studio") == "retrying");
    assert_eq!(lab.run(&["bridge", "remove", "studio"]), Ok(()));
    assert!(lab.held().is_empty());
    lab.dials_no_more("studio");
    until(|| app.way("studio").is_empty());
    assert!(std::fs::read_dir(lab.here.0.join("config/bridges")).unwrap().flatten().all(|entry| entry.file_name() != ".studio.link"));
}

/// What macOS has these processes for, which is only read here: the
/// coalition each is in, which it ends as a whole with an app that is forced
/// to quit, and the process that answers for it where a program wants what is
/// the person's.
#[cfg(target_os = "macos")]
fn as_macos_has_them(pids: &[u32]) -> (Vec<u64>, Vec<u32>) {
    // `struct proc_pidcoalitioninfo`, by `PROC_PIDCOALITIONINFO`.
    const READS: &str = "import ctypes,sys\nlib=ctypes.CDLL(None)\nfor pid in map(int,sys.argv[1:]):\n  told=(ctypes.c_uint64*5)()\n  lib.proc_pidinfo(pid,20,ctypes.c_uint64(0),told,ctypes.sizeof(told))\n  print(told[0],lib.responsibility_get_pid_responsible_for_pid(pid))";
    let out = Command::new("/usr/bin/python3").args(["-I", "-c", READS]).args(pids.iter().map(u32::to_string)).output().unwrap();
    String::from_utf8(out.stdout).unwrap().lines().map(|line| line.split_once(' ').unwrap()).map(|(coalition, who)| (coalition.parse::<u64>().unwrap(), who.parse::<u32>().unwrap())).unzip()
}

/// Nothing is ended here by its coalition: this window is in that of whoever
/// runs the test. What the numbers say is enough, and that all of it outlives
/// its window. Moonship's own programs answer for all of it, before and after.
///
/// Out of reach of the network, as the whole suite runs on a Mac, this is in
/// a sandbox, and launchd takes no job from there. Then all of it is begun as
/// the window's own, which this shows; that launchd begins it outside shows
/// where this runs by itself, without one.
#[cfg(target_os = "macos")]
#[test]
fn a_mac_that_ends_the_window_with_all_it_began_leaves_the_terminals_and_the_links() {
    // No sandbox can be begun within one.
    let sealed = !Command::new("/usr/bin/sandbox-exec").args(["-p", "(version 1)(allow default)", "/usr/bin/true"]).output().unwrap().status.success();
    let lab = Lab::connected(&[]);
    // The window is to begin all of it.
    lab.here.ok(&["shutdown"]);
    std::fs::remove_dir_all(lab.here.0.join("state")).unwrap();
    lab.here.ok(&["bridge", "add", "studio", "dev@studio"]);
    let apart = |args: &[&str]| {
        let mut command = lab.command(args);
        command.env("MOONSHIP_TEST_APART", "on").env("OF_THE_WINDOW", "a b=c");
        command
    };
    let mut app = App::launch(&mut apart(&["app", "--control"]));
    app.ask("new-terminal");
    until(|| lab.here.ok(&["layout"]).contains("tab "));
    let id = lab.here.ok(&["layout"]).lines().find_map(|line| line.strip_prefix("tab ")?.split(' ').next().map(str::to_owned)).unwrap();
    app.ask("computers");
    app.click("computers-button studio");
    until(|| lab.online("studio"));
    let pid = |file: &str| std::fs::read_to_string(lab.here.0.join("r").join(file)).unwrap().trim().parse::<u32>().unwrap();
    lab.here.ok(&["write", &id, "echo $$ > \"$HOME/shell\"; echo \"$OF_THE_WINDOW\" > \"$HOME/told\"\r"]);
    until(|| std::fs::read_to_string(lab.here.0.join("told")).is_ok_and(|told| told.ends_with('\n')));
    let shell: u32 = std::fs::read_to_string(lab.here.0.join("shell")).unwrap().trim().parse().unwrap();
    let link = lab.held()["studio"];
    let below = Command::new("pgrep").args(["-P", &link.to_string()]).output().unwrap();
    let ssh: u32 = String::from_utf8(below.stdout).unwrap().lines().next().unwrap().parse().unwrap();
    let ours = [app.child.id(), pid("keeper.pid"), pid("core.pid"), shell, link, ssh];
    let (coalitions, answers) = as_macos_has_them(&ours);
    let [window, keeper, core, terminal, linked, dials] = coalitions[..] else { panic!("{ours:?}") };
    assert!(window != 0 && keeper != 0 && linked != 0, "{ours:?}");
    assert_eq!((window == keeper, window == linked), (sealed, sealed), "{window} {keeper} {linked}, in a sandbox: {sealed}");
    assert_eq!((core, terminal, dials), (keeper, keeper, linked));
    let own = [ours[1], ours[1], ours[1], link, link];
    assert_eq!(answers[1..], own, "{ours:?}");
    // Its programs have what the window was given, as when it began them.
    assert_eq!(std::fs::read_to_string(lab.here.0.join("told")).unwrap(), "a b=c\n");
    // The jobs that began them are over, and nothing of them is left.
    until(|| {
        let jobs = Command::new("/bin/launchctl").arg("list").output().unwrap();
        !String::from_utf8(jobs.stdout).unwrap().lines().any(|job| job.contains("com.bgnresearch.moonship.") && job.contains(&format!(".{}.", app.child.id())))
    });
    let left: Vec<_> = std::fs::read_dir(lab.here.0.join("r")).unwrap().flatten().map(|entry| entry.file_name().into_string().unwrap()).filter(|name| name.starts_with("com.bgnresearch.")).collect();
    assert!(left.is_empty(), "{left:?}");
    // The window ends as nothing can hold it up, and the rest goes on.
    app.child.kill().unwrap();
    app.child.wait().unwrap();
    lab.here.ok(&["write", &id, "echo still $((40+2))\r"]);
    until_written(&lab.here, &id, "still 42");
    assert!(lab.online("studio") && lab.held()["studio"] == link);
    assert_eq!(as_macos_has_them(&ours[1..]).1, own);
    // As after an update, which puts the new program in the place of theirs.
    lab.here.ok(&["handoff"]);
    lab.here.ok(&["open", "sh", "-c", "echo $$ > \"$HOME/later\"; exec sleep 60"]);
    until(|| std::fs::read_to_string(lab.here.0.join("later")).is_ok_and(|told| told.ends_with('\n')));
    let later: u32 = std::fs::read_to_string(lab.here.0.join("later")).unwrap().trim().parse().unwrap();
    assert_eq!(as_macos_has_them(&[ours[1], ours[2], later]).1, [ours[1], ours[2], ours[1]]);
}

/// On Linux it is the app's unit that is ended whole: systemd begins what is
/// to outlive the window in one beside it, and where it makes none, all goes
/// on as before. The stand-in for its command does what comes after `--`.
#[cfg(target_os = "linux")]
#[test]
fn on_linux_the_terminals_and_the_links_are_begun_in_units_of_their_own_where_systemd_makes_them() {
    const SYSTEMD_RUN: &str = "#!/bin/sh\necho \"$*\" >> \"$HOME/units\"\n[ -e \"$HOME/makes-none\" ] && exit 1\nwhile [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n";
    let lab = Lab::connected(&[]);
    lab.here.ok(&["shutdown"]);
    lab.here.ok(&["bridge", "add", "studio", "dev@studio"]);
    write_lab_program(&lab.here.0.join("systemd-run"), SYSTEMD_RUN);
    let units = || std::fs::read_to_string(lab.here.0.join("units")).unwrap_or_default();
    for makes in [true, false] {
        if !makes {
            std::fs::write(lab.here.0.join("makes-none"), "").unwrap();
        }
        for args in [&["open", "--", "cat"][..], &["bridge", "connect", "studio"]] {
            let out = lab.command(args).env("MOONSHIP_TEST_APART", "on").output().unwrap();
            assert!(out.status.success(), "{args:?} {makes}: {out:?}");
        }
        assert!(lab.online("studio") && lab.held().len() == 1);
        let asked = units();
        let asked: Vec<&str> = asked.lines().collect();
        let [keeper, link] = asked[..] else { panic!("{asked:?}") };
        for (unit, name, runs) in [(keeper, "keeper", " apart keeper"), (link, "bridge", " apart bridge supervise studio")] {
            assert!(unit.starts_with(&format!("--user --scope --quiet --collect --slice=app.slice --unit=moonship-{name}.")) && unit.ends_with(runs), "{unit}");
        }
        std::fs::remove_file(lab.here.0.join("units")).unwrap();
        assert_eq!(lab.run(&["bridge", "disconnect", "studio"]), Ok(()));
        lab.here.ok(&["shutdown"]);
    }
    // One whose runtime folder is given, as every test's, asks for none.
    lab.here.ok(&["open", "--", "cat"]);
    assert_eq!(units(), "");
}
