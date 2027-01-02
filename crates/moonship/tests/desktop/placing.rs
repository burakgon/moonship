//! Moonship puts itself on another computer. The stand-in for ssh runs what
//! it is given as that computer would: in a home of its own, on a system
//! that says it is Linux, and where no other Moonship can be found.
use super::computers_card::{line, saved, says};
use super::*;

const VERSION: &str = version!();

/// The line to the other computer. Cut off, what runs there comes to the end
/// of its input, as it does when an SSH connection ends. A file `slow` there
/// makes it a slow one, a file `far` has each begin only after a while. The
/// Moonship that is sent there stands still on the
/// way for as long as there is a file `holds`, and gets no further than to a
/// file `cut`.
const LINE: &str = r#"
my $put = $ARGV[-1] =~ /echo writing/; my $slow = -e "$ENV{HOME}/slow"; select(undef, undef, undef, 0.7) if -e "$ENV{HOME}/far"; open(my $there, "|-", @ARGV) or exit 255; close STDOUT; close STDERR; binmode STDIN; binmode $there;
while (my $n = sysread(STDIN, my $bytes, 4096)) {
    my $at = 0;
    while ($at < $n) { $at += syswrite($there, $bytes, $n - $at, $at) // exit 255 }
    select(undef, undef, undef, 0.05) if $slow;
    select(undef, undef, undef, 0.02) while $put && -e "$ENV{HOME}/holds";
    last if $put && -e "$ENV{HOME}/cut";
}
close $there; exit($? >> 8);
"#;

struct Bare {
    here: Client,
    there: Client,
}

impl Bare {
    /// `system` is what its `uname -sm` says.
    fn new(system: &str) -> Self {
        let bare = Self::still(system);
        bare.here.ok(&["open", "--", "cat"]);
        bare
    }

    /// Where no Moonship runs here yet.
    fn still(system: &str) -> Self {
        let (here, there) = (Client::new(), Client::new());
        leads(&here.0.join("ssh"), &there, system);
        servers(&here);
        Self { here, there }
    }

    /// A Moonship here as a release has it, with the list of the programs
    /// written into it, and those fetched already.
    fn released(&self) -> PathBuf {
        let (servers, released) = (self.here.0.join("servers"), self.here.0.join("released"));
        std::fs::copy(env!("CARGO_BIN_EXE_moonship"), &released).unwrap();
        // Written once more, the later list stands in the place of the earlier one.
        for _ in 0..2 {
            let wrote = Command::new("/usr/bin/python3").arg("-I").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/stamp.py")).arg(servers.join("servers.txt")).arg(&released).output().unwrap();
            assert!(wrote.status.success(), "{}", String::from_utf8_lossy(&wrote.stderr));
        }
        // What was fetched before is taken from here, once it is the very one.
        let caches = if cfg!(target_os = "macos") { "Library/Caches/com.bgnresearch.moonship" } else { ".cache/moonship" };
        let fetched = self.here.0.join(caches).join("servers").join(VERSION);
        std::fs::create_dir_all(&fetched).unwrap();
        std::fs::copy(servers.join("moonship-server-linux-x86_64.gz"), fetched.join("moonship-server-linux-x86_64.gz")).unwrap();
        released
    }

    fn window(&self) -> App {
        window(&self.here)
    }

    /// An earlier Moonship there, with a program at work in a Terminal.
    fn earlier(&self) -> String {
        earlier(&self.there)
    }

    fn placed(&self) -> PathBuf {
        self.there.0.join(".local/lib/moonship/bin/moonship")
    }

    /// The files of a try that did not come to an end.
    fn left(&self) -> Vec<String> {
        left(&self.there)
    }
}

/// Has the stand-in for ssh at `path` lead to `there`, whose `uname -sm` says
/// `system`.
pub(super) fn leads(path: &std::path::Path, there: &Client, system: &str) {
    let bin = there.0.join("bin");
    std::fs::create_dir(&bin).unwrap();
    program(&bin.join("uname"), &format!("echo '{system}'"));
    // What is asked there comes last, as one word. A Moonship of this
    // very computer is none of that one's.
    let ssh = r#"for last; do :; done
last=$(printf %s "$last" | sed 's#/Applications/Moonship.app#/nowhere#g; s#/usr/local/bin/moonship#/nowhere#g; s#/usr/bin/moonship#/nowhere#g')
case "$last" in *'bridge serve'*) [ -e 'THERE/away' ] && echo 'ssh: connect to host bare port 22: Connection refused' >&2 && exit 255 ;; esac
exec /usr/bin/env -i SEALED SHELL='THERE.lab/shell/sh' PATH='THERE/bin:/usr/bin:/bin' MOONSHIP_RUNTIME_DIR='THERE/r' MOONSHIP_RESTORE='THERE/state/restore' MOONSHIP_SETTINGS='THERE/config/settings' MOONSHIP_AWAKE_TOOL= MOONSHIP_AGENT_RELEASES='THERE/releases' MOONSHIP_TEST_SYSTEM_BIN='THERE.lab/system-bin' https_proxy=http://127.0.0.1:9 /usr/bin/perl 'THERE/line' /bin/sh -c "$last""#;
    std::fs::write(there.0.join("line"), LINE).unwrap();
    program(path, &ssh.replace("SEALED", &crate::sealed::words(&there.lab(), &there.0)).replace("THERE", there.0.to_str().unwrap()));
}

/// The programs to put on other computers: this test's Moonship, by another
/// name.
pub(super) fn servers(here: &Client) {
    let servers = here.0.join("servers");
    std::fs::create_dir(&servers).unwrap();
    program(&servers.join("moonship"), &format!("exec '{}' \"$@\"", env!("CARGO_BIN_EXE_moonship")));
    // As long as it takes to be stopped on the way.
    let pack = "head -c 200000 /dev/urandom | od -An -tx1 | sed 's/^/#/' >> moonship; for n in linux-x86_64 macos-arm64; do f=moonship-server-$n.gz; (cat moonship; echo \"# $n\") | gzip -9 -n -c > $f; printf '%s %s %s\\n' $n $(wc -c < $f) $( (sha256sum $f 2>/dev/null || shasum -a 256 $f) | cut -d ' ' -f 1); done > servers.txt";
    assert!(Command::new("/bin/sh").args(["-ec", pack]).current_dir(&servers).status().unwrap().success());
}

/// A command here that finds the way to other computers and what to put there.
pub(super) fn reaches(here: &Client, args: &[&str]) -> Command {
    let mut command = here.command(args);
    command.env("PATH", format!("{}:/usr/bin:/bin", here.0.display())).env("MOONSHIP_SERVERS", here.0.join("servers"));
    command
}

pub(super) fn window(here: &Client) -> App {
    let mut app = App::launch(&mut reaches(here, &["app", "--control"]));
    until(|| app.scene().contains("\npane "));
    app
}

pub(super) fn earlier(there: &Client) -> String {
    program(&put_by_moonship(there), &format!("[ \"$1\" = --version ] && echo Moonship 0.5.0 && exit\nexec '{}' \"$@\"", env!("CARGO_BIN_EXE_moonship")));
    there.ok(&["open", "--", "sh", "-c", "read x; echo \"still here: $x\"; cat"]).trim().to_owned()
}

/// Where Moonship puts itself there, with the launcher that it makes: a link.
pub(super) fn put_by_moonship(there: &Client) -> PathBuf {
    let (own, launchers) = (there.0.join(".local/lib/moonship/bin"), there.0.join(".local/bin"));
    for folder in [&own, &launchers] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::os::unix::fs::symlink(own.join("moonship"), launchers.join("moonship")).unwrap();
    own.join("moonship")
}

/// What is in the folder of the program there, in the order of their names.
pub(super) fn left(there: &Client) -> Vec<String> {
    let folder = std::fs::read_dir(there.0.join(".local/lib/moonship/bin"));
    let mut left: Vec<String> = folder.into_iter().flatten().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    left
}

pub(super) fn program(path: &std::path::Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, format!("#!/bin/sh\n{script}\n")).unwrap();
    crate::stand_ins::ready_to_run(path);
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Puts a script in the place of the one at `path`, which may be starting just
/// then: Linux lets nobody write into one that is ("Text file busy").
pub(super) fn in_its_place(path: &std::path::Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let new = path.with_extension("new");
    std::fs::write(&new, script).unwrap();
    crate::stand_ins::ready_to_run(&new);
    std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::rename(&new, path).unwrap();
}

fn add(app: &mut App) {
    app.ask("computers");
    app.click("computers-add");
    app.ask("commit ada@bare");
    send_key(app, 0x24, 0);
}

#[test]
fn a_computer_without_moonship_gets_it_with_one_press_and_connects() {
    gets_it("Linux x86_64", "linux-x86_64");
}

#[test]
fn a_mac_without_moonship_gets_it_the_same_way() {
    gets_it("Darwin arm64", "macos-arm64");
}

fn gets_it(system: &str, program: &str) {
    let bare = Bare::new(system);
    let mut app = bare.window();
    add(&mut app);
    // It is no failure: it says what is missing and does it when asked to.
    says(&mut app, "computers-main", "Install and Connect");
    assert!(line(&mut app, "computers-hint").starts_with("computers-hint plain "));
    assert!(line(&mut app, "computers-hint").ends_with(" Moonship is not on bare yet. It is one program of 60 MB in ~/.local/bin, for your account there."));
    assert!(!bare.there.0.join(".local").exists(), "nothing is put there without a press");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("active-computer bare "));
    assert!(std::fs::read_to_string(bare.placed()).unwrap().ends_with(&format!("# {program}\n")), "the program for that system");
    assert!(!app.scene().contains("computers card "));
    assert_eq!(std::fs::read_link(bare.there.0.join(".local/bin/moonship")).unwrap(), bare.placed());
    assert_eq!(std::fs::read_to_string(bare.there.0.join(".local/lib/moonship/VERSION")).unwrap().trim(), VERSION);
    assert_eq!(bare.left(), ["moonship"]);
    assert!(saved(&bare.here).contains("bare\tada@bare\tonline"), "{}", saved(&bare.here));
    // It is this version: there is nothing to offer.
    app.ask("computers");
    says(&mut app, "computers-row bare", "Online · ada@bare");
    assert!(line(&mut app, "computers-button bare").ends_with(" Disconnect"));
}

/// As 0.38 and before left it on a computer that was cut off from its power
/// a moment later: its name, and nothing in it.
#[test]
fn an_empty_moonship_there_is_none() {
    use std::os::unix::fs::PermissionsExt;
    let bare = Bare::new("Linux x86_64");
    let link = bare.there.0.join(".local/bin/moonship");
    for file in [&link, &bare.placed()] {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    }
    std::fs::write(bare.placed(), "").unwrap();
    std::fs::set_permissions(bare.placed(), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(bare.placed(), link).unwrap();
    let mut app = bare.window();
    add(&mut app);
    says(&mut app, "computers-main", "Install and Connect");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("active-computer bare "));
    assert!(std::fs::metadata(bare.placed()).unwrap().len() > 0);
    assert_eq!(bare.left(), ["moonship"]);
}

#[test]
fn the_command_line_says_how_to_put_it_there_and_does_it() {
    let bare = Bare::new("Linux x86_64");
    let run = |args: &[&str]| {
        let path = format!("{}:/usr/bin:/bin", bare.here.0.display());
        let out = bare.here.command(args).env("PATH", path).env("MOONSHIP_SERVERS", bare.here.0.join("servers")).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    bare.here.ok(&["bridge", "add", "bare", "ada@bare"]);
    let (well, said) = run(&["bridge", "connect", "bare"]);
    assert!(!well && said.trim_end().ends_with("Moonship is not on bare yet. Put it there with: moonship bridge install bare"), "{said}");
    let (well, said) = run(&["bridge", "install", "bare"]);
    assert!(well, "{said}");
    assert!(run(&["--on", "bare", "open", "--", "cat"]).0);
    // Once more there is nothing to do.
    assert!(run(&["bridge", "install", "bare"]).0);
    assert_eq!(bare.left(), ["moonship"]);
}

/// A computer that starts its network anew just then, or a sshd that takes a
/// moment, is no reason to have a person connect it.
#[test]
fn one_that_does_not_answer_right_after_moonship_was_put_there_is_connected_once_it_does() {
    let bare = Bare::new("Linux x86_64");
    std::fs::write(bare.there.0.join("away"), "").unwrap();
    bare.here.ok(&["bridge", "add", "bare", "ada@bare"]);
    let path = format!("{}:/usr/bin:/bin", bare.here.0.display());
    let out = bare.here.command(&["bridge", "install", "bare"]).env("PATH", path).env("MOONSHIP_SERVERS", bare.here.0.join("servers")).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success() && said.contains("Moonship is on bare now, and it does not answer yet.") && said.contains("Moonship tries again by itself."), "{said}");
    assert_eq!(bare.left(), ["moonship"]);
    // No window and no command does it.
    std::fs::remove_file(bare.there.0.join("away")).unwrap();
    until(|| saved(&bare.here).contains("bare\tada@bare\tonline"));
}

/// The same from the window: its row says what goes on.
#[test]
fn a_window_says_of_one_that_does_not_answer_after_the_install_that_it_connects_again() {
    let bare = Bare::new("Linux x86_64");
    bare.earlier();
    bare.here.ok(&["bridge", "add", "bare", "ada@bare"]);
    let path = format!("{}:/usr/bin:/bin", bare.here.0.display());
    assert!(bare.here.command(&["bridge", "connect", "bare"]).env("PATH", path).status().unwrap().success());
    let mut app = bare.window();
    app.ask("computers");
    says(&mut app, "computers-button bare", "Update");
    std::fs::write(bare.there.0.join("away"), "").unwrap();
    app.click("computers-button bare");
    says(&mut app, "computers-row bare", "retrying | bare | Retrying… bare did not answer.");
    assert!(line(&mut app, "computers-button bare").ends_with(" Try Again"));
    std::fs::remove_file(bare.there.0.join("away")).unwrap();
    says(&mut app, "computers-row bare", "online | bare | Online · ada@bare");
}

#[test]
fn a_release_puts_there_what_the_list_written_into_it_names() {
    let bare = Bare::new("Linux x86_64");
    let released = bare.released();
    bare.here.ok(&["bridge", "add", "bare", "ada@bare"]);
    let path = format!("{}:/usr/bin:/bin", bare.here.0.display());
    let mut install = bare.here.command_of(&released, &["bridge", "install", "bare"]);
    let out = install.env("PATH", path).env_remove("MOONSHIP_SERVERS").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(bare.left(), ["moonship"]);
}

/// As a phone asks for it that has no way to that computer of its own, or
/// where the Moonship there cannot do it for itself yet.
#[test]
fn the_core_updates_another_computer_for_who_asks_from_elsewhere() {
    let bare = Bare::still("Linux x86_64");
    let released = bare.released();
    let path = format!("{}:/usr/bin:/bin", bare.here.0.display());
    let run = |args: &[&str]| assert!(bare.here.command_of(&released, args).env("PATH", &path).output().unwrap().status.success(), "{args:?}");
    let kept = bare.earlier();
    run(&["bridge", "add", "bare", "ada@bare"]);
    run(&["bridge", "connect", "bare"]);
    run(&["open", "--", "cat"]);
    let told = crate::brought::brought(&bare.here.0.join("r"), r#","on":"bare""#);
    assert!(told.contains(r#""on":"bare""#) && told.contains(&format!(r#""to":"{VERSION}""#)) && told.contains(r#""state":"done""#), "{told}");
    assert_eq!(bare.left(), ["moonship", "moonship-0.5.0"]);
    // The program at work there went on under it.
    bare.there.ok(&["write", &kept, "well\r"]);
    until(|| bare.there.ok(&["read", &kept]).contains("still here: well"));
}

#[test]
fn what_stands_in_the_way_is_said_and_nothing_is_left_there() {
    for (system, how, why) in [
        ("Darwin x86_64", "", "Moonship runs on Macs with Apple silicon. bare has an Intel processor."),
        ("FreeBSD amd64", "", "Moonship runs on Linux and macOS, on Intel, AMD and Arm processors. bare has FreeBSD amd64."),
        ("Linux x86_64", "echo busy > \"$HOME/.local\"", "~/.local cannot be written on bare. Check who owns it there, then try again."),
        ("Linux x86_64", "printf '#!/bin/sh\\nhead -c 10\\necho gzip: write error: No space left on device >&2\\nexit 1\\n' > \"$HOME/bin/gzip\"; chmod 755 \"$HOME/bin/gzip\"", "There is no room for Moonship on bare. It needs 60 MB."),
    ] {
        let bare = Bare::new(system);
        assert!(Command::new("/bin/sh").args(["-ec", how]).env("HOME", &bare.there.0).status().unwrap().success());
        let mut app = bare.window();
        add(&mut app);
        if system.starts_with("Linux") {
            says(&mut app, "computers-main", "Install and Connect");
            send_key(&mut app, 0x24, 0);
        }
        says(&mut app, "computers-hint", "wrong");
        assert!(line(&mut app, "computers-hint").ends_with(&format!(" {why}")), "{}", line(&mut app, "computers-hint"));
        assert!(line(&mut app, "computers-main").ends_with(" Try Again"));
        assert!(bare.left().is_empty(), "{:?}", bare.left());
        assert!(!saved(&bare.here).contains("bare"), "{}", saved(&bare.here));
    }
}

#[test]
fn an_earlier_moonship_there_is_updated_from_its_row_and_its_programs_live_on() {
    let bare = Bare::new("Linux x86_64");
    let id = bare.earlier();
    bare.here.ok(&["bridge", "add", "bare", "ada@bare"]);
    let mut app = bare.window();
    app.ask("computers");
    app.click("computers-button bare");
    says(&mut app, "computers-row bare", "Online · Moonship 0.5.0 · ada@bare");
    assert!(line(&mut app, "computers-button bare").ends_with(" Update"));
    app.click("computers-more bare");
    assert_eq!(app.menu(), ["Show", "Update Moonship", "Disconnect", "Edit…", "Remove…"]);
    app.choose("Update Moonship");
    says(&mut app, "computers-row bare", "Online · ada@bare");
    assert!(line(&mut app, "computers-button bare").ends_with(" Disconnect"));
    // The one before stays beside it until the new one has served for a while.
    assert_eq!(bare.left(), ["moonship", "moonship-0.5.0"]);
    bare.there.ok(&["write", &id, "yes\r"]);
    until(|| bare.there.ok(&["read", &id]).contains("still here: yes"));
}

#[test]
fn a_whole_moonship_there_updates_itself_and_nothing_is_put_over_it() {
    let bare = Bare::new("Linux x86_64");
    // The desktop package as 0.5.0 left it, and what its own updater does.
    let root = bare.there.0.join(".local/lib/moonship");
    for folder in ["bin", "share", "lib/moonship"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    std::fs::create_dir_all(bare.there.0.join(".local/bin")).unwrap();
    std::fs::write(root.join("share/moonship.svg"), "<svg/>").unwrap();
    let package = |version: &str| format!("[ \"$1\" = --version ] && echo Moonship {version} && exit\n[ \"$1\" = update ] && exec /bin/sh \"$HOME/update\"\nexec '{}' \"$@\"", env!("CARGO_BIN_EXE_moonship"));
    program(&root.join("bin/moonship"), &package("0.5.0"));
    std::os::unix::fs::symlink(bare.placed(), bare.there.0.join(".local/bin/moonship")).unwrap();
    std::fs::write(bare.there.0.join("update"), "echo moonship: the download failed >&2; exit 1\n").unwrap();
    bare.here.ok(&["bridge", "add", "bare", "ada@bare"]);
    let mut app = bare.window();
    app.ask("computers");
    app.click("computers-button bare");
    says(&mut app, "computers-row bare", "Online · Moonship 0.5.0 · ada@bare");
    app.click("computers-button bare");
    says(&mut app, "computers-row bare", "online | bare | bare said: the download failed");
    assert!(line(&mut app, "computers-button bare").ends_with(" Try Again"));
    assert!(std::fs::read_to_string(bare.placed()).unwrap().contains("0.5.0"));
    let new = format!("cat > \"$HOME/new\" <<'END'\n#!/bin/sh\n{}\nEND\nchmod 755 \"$HOME/new\"; mv \"$HOME/new\" \"$HOME/.local/lib/moonship/bin/moonship\"\n", package(VERSION));
    std::fs::write(bare.there.0.join("update"), new).unwrap();
    app.click("computers-button bare");
    says(&mut app, "computers-row bare", "Online · ada@bare");
    assert_eq!(bare.left(), ["moonship"]);
    assert!(root.join("share/moonship.svg").exists());
}

#[test]
fn one_named_by_its_path_is_updated_by_who_put_it_there_and_then_connected_anew() {
    let bare = Bare::new("Linux x86_64");
    let own = bare.there.0.join("own");
    std::fs::create_dir(&own).unwrap();
    let own = own.join("moonship");
    let is = |version: &str| program(&own, &format!("[ \"$1\" = --version ] && echo Moonship {version} && exit\nexec '{}' \"$@\"", env!("CARGO_BIN_EXE_moonship")));
    is("0.5.0");
    bare.here.ok(&["bridge", "add", "bare", "ada@bare", "--bin", own.to_str().unwrap()]);
    let mut app = bare.window();
    app.ask("computers");
    app.click("computers-button bare");
    says(&mut app, "computers-row bare", "Online · Moonship 0.5.0 · ada@bare");
    app.click("computers-button bare");
    says(&mut app, "computers-row bare", &format!("You gave {} as the Moonship on bare. Update it there.", own.display()));
    assert!(line(&mut app, "computers-button bare").ends_with(" Try Again"));
    is(VERSION);
    app.click("computers-button bare");
    says(&mut app, "computers-row bare", "Online · ada@bare");
    assert!(line(&mut app, "computers-button bare").ends_with(" Disconnect"));
    // Nothing of ours was put beside it.
    assert!(!bare.there.0.join(".local").exists());
}

#[test]
fn cancel_stops_it_on_the_way_and_leaves_nothing() {
    let bare = Bare::new("Linux x86_64");
    std::fs::write(bare.there.0.join("slow"), "").unwrap();
    let mut app = bare.window();
    add(&mut app);
    says(&mut app, "computers-main", "Install and Connect");
    send_key(&mut app, 0x24, 0);
    says(&mut app, "computers-main", "off Installing… ");
    // What it is about stays in sight while it goes on.
    assert!(line(&mut app, "computers-hint").contains("Moonship is not on bare yet."));
    app.click("computers-cancel");
    says(&mut app, "computers card", " list");
    until(|| !saved(&bare.here).contains("bare") && !app.scene().contains("computers-row bare "));
    until(|| bare.left().is_empty());
    // The form is there again with what it knew: one press goes on.
    std::fs::remove_file(bare.there.0.join("slow")).unwrap();
    app.click("computers-add");
    says(&mut app, "computers-main", "Install and Connect");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("active-computer bare "));
}

/// The program of `version` for this lab's other computers, as a Moonship of
/// that version would send it, with the real one in it.
fn serves_as(here: &Client, version: &str) {
    let servers = here.0.join("servers");
    for name in ["linux-x86_64", "macos-arm64"] {
        crate::program::packed_as(&servers.join(format!("moonship-server-{name}.gz")), version);
    }
    let list = "for n in linux-x86_64 macos-arm64; do f=moonship-server-$n.gz; printf '%s %s %s\\n' $n $(wc -c < $f) $(openssl dgst -sha256 -r $f | cut -d ' ' -f 1); done > servers.txt";
    assert!(Command::new("/bin/sh").args(["-ec", list]).current_dir(&servers).status().unwrap().success());
}

impl Bare {
    /// With the real program of `version` there, as Moonship put it there, and
    /// this version as the one that is sent.
    fn with(version: &str) -> Self {
        let bare = Self::still("Linux x86_64");
        serves_as(&bare.here, VERSION);
        crate::program::place_as(&put_by_moonship(&bare.there), version);
        bare.here.ok(&["bridge", "add", "bare", "ada@bare"]);
        bare
    }

    /// `moonship bridge install bare`: whether it went well, and what it said.
    fn installs(&self) -> (bool, String) {
        let out = reaches(&self.here, &["bridge", "install", "bare"]).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
    }

    /// A command of the Moonship that is there.
    fn there(&self, args: &[&str]) -> String {
        let out = self.there.command_of(&self.there.0.join(".local/bin/moonship"), args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// The program that the Core there runs, by its name.
    fn runs(&self) -> String {
        let pid = std::fs::read_to_string(self.there.0.join("r/core.pid")).unwrap();
        let file = if cfg!(target_os = "macos") {
            let out = Command::new("/usr/sbin/lsof").args(["-a", "-p", pid.trim(), "-d", "txt", "-F", "n"]).output().unwrap();
            // Its own text comes first, before the libraries.
            String::from_utf8(out.stdout).unwrap().lines().find_map(|line| Some(std::path::PathBuf::from(line.strip_prefix('n')?))).unwrap()
        } else {
            std::fs::read_link(format!("/proc/{}/exe", pid.trim())).unwrap()
        };
        file.file_name().unwrap().to_string_lossy().trim_end_matches(" (deleted)").to_owned()
    }
}

/// A handover that was refused is no update that went well: whoever asked for
/// it reads why, and the next press brings it, where only that is left.
#[test]
fn a_moonship_there_that_could_not_go_on_as_the_new_one_says_so_and_does_with_the_next_press() {
    let bare = Bare::with("0.60.9");
    let id = bare.there(&["open", "--", "sh", "-c", "read x; echo \"still here: $x\"; cat"]);
    // What it hands on is written first, and cannot be, as where its folder is
    // full.
    let runtime = bare.there.0.join("r");
    let barred = runtime.join(format!("handoff-{}", std::fs::read_to_string(runtime.join("core.pid")).unwrap().trim()));
    std::fs::create_dir(&barred).unwrap();
    let (well, said) = bare.installs();
    std::fs::remove_dir(barred).unwrap();
    assert!(!well && said.contains(&format!("Moonship {VERSION} is installed and waits to be taken on, as the one that runs could not go on as it: ")), "{said}");
    // What is there is the new one, and the one that runs is the one before,
    // which stays for as long.
    assert_eq!((bare.there(&["--version"]), bare.runs()), (format!("Moonship {VERSION}"), "moonship-0.60.9".into()));
    assert_eq!(bare.left(), ["moonship", "moonship-0.60.9"]);

    let (well, said) = bare.installs();
    assert!(well, "{said}");
    assert_eq!(bare.runs(), "moonship");
    bare.there(&["write", &id, "yes\r"]);
    until(|| bare.there(&["read", &id]).contains("still here: yes"));
}

/// Two computers bring one up to date at the same time, and the one that is
/// older comes to its end later: the newer one stays.
#[test]
fn a_slow_sender_puts_no_older_moonship_over_a_newer_one() {
    let bare = Bare::with("0.60.9");
    let holds = bare.there.0.join("holds");
    std::fs::write(&holds, "").unwrap();
    std::thread::scope(|all| {
        // It has looked, and is on its way.
        let slow = all.spawn(|| bare.installs());
        until(|| bare.left().iter().any(|file| file.starts_with("new.")));
        let sent = bare.there.0.join("sent");
        crate::program::place_as(&sent, "99.0.0");
        let out = bare.there.command_of(&sent, &["update", "--place", sent.to_str().unwrap()]).output().unwrap();
        assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).lines().any(|line| line == "placed"), "{out:?}");
        std::fs::remove_file(&holds).unwrap();
        let (well, said) = slow.join().unwrap();
        assert!(well, "{said}");
    });
    assert_eq!(bare.there(&["--version"]), "Moonship 99.0.0");
    assert_eq!(bare.left(), ["moonship", "moonship-0.60.9"]);
}

/// A person put the program among those of their account by hand: it goes to
/// where Moonship puts its own, and with it what runs.
#[test]
fn a_moonship_that_was_put_there_by_hand_becomes_the_new_one() {
    let bare = Bare::with("0.60.9");
    let launcher = bare.there.0.join(".local/bin/moonship");
    std::fs::rename(bare.placed(), &launcher).unwrap();
    std::fs::remove_dir_all(bare.there.0.join(".local/lib/moonship")).unwrap();
    let id = bare.there(&["open", "--", "sh", "-c", "read x; echo \"still here: $x\"; cat"]);
    let (well, said) = bare.installs();
    assert!(well, "{said}");
    assert_eq!(std::fs::read_link(&launcher).unwrap(), bare.placed());
    assert_eq!((bare.there(&["--version"]), bare.runs()), (format!("Moonship {VERSION}"), "moonship".into()));
    assert_eq!(bare.left(), ["moonship", "moonship-0.60.9"]);
    bare.there(&["write", &id, "yes\r"]);
    until(|| bare.there(&["read", &id]).contains("still here: yes"));
}

/// A person begins theirs by a script of their own, which says where its
/// settings are: it stays what begins it, whoever brings the program.
#[test]
fn a_launcher_that_a_person_wrote_stays() {
    use std::os::unix::fs::PermissionsExt;
    let bare = Bare::still("Linux x86_64");
    let own = put_by_moonship(&bare.there);
    let launcher = bare.there.0.join(".local/bin/moonship");
    std::fs::remove_file(&launcher).unwrap();
    let wrote = format!("#!/bin/sh\nexport KEPT=\"$HOME/mine\"\nexec '{}' \"$@\"\n", own.display());
    std::fs::write(&launcher, &wrote).unwrap();
    std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755)).unwrap();
    program(&own, &format!("[ \"$1\" = --version ] && echo Moonship 0.5.0 && exit\nexec '{}' \"$@\"", env!("CARGO_BIN_EXE_moonship")));
    bare.here.ok(&["bridge", "add", "bare", "ada@bare"]);
    let installs = || {
        let out = reaches(&bare.here, &["bridge", "install", "bare"]).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let (well, said) = installs();
    assert!(well, "{said}");
    assert!(!std::fs::read_to_string(&own).unwrap().contains("0.5.0"), "the program it begins is the new one");
    assert_eq!(std::fs::read_to_string(&launcher).unwrap(), wrote);
    // Where it begins one that is none of ours, whoever has it there updates
    // it, also where ours lies beside it.
    let theirs = wrote.replace(&format!("exec '{}'", own.display()), "[ \"$1\" = --version ] && echo Moonship 0.5.0 && exit\nexec false");
    std::fs::write(&launcher, &theirs).unwrap();
    let keeper = std::fs::read_to_string(bare.there.0.join("r/keeper.pid")).unwrap();
    assert!(Command::new("kill").arg(keeper.trim()).status().unwrap().success());
    until(|| !Command::new("kill").args(["-0", keeper.trim()]).stderr(std::process::Stdio::null()).status().unwrap().success());
    let (well, said) = installs();
    assert!(!well && said.contains(&format!("Moonship {VERSION} is on bare now, and the terminals there go on in another one, at {}. Update that one there.", launcher.display())), "{said}");
    std::fs::remove_dir_all(bare.there.0.join(".local/lib/moonship")).unwrap();
    let (well, said) = installs();
    assert!(!well && said.contains(&format!("The Moonship on bare is at {}. Update it there.", launcher.display())), "{said}");
    assert_eq!(std::fs::read_to_string(&launcher).unwrap(), theirs);
    assert!(!own.exists());
}
