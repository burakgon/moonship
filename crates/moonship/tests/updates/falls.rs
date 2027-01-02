//! A next version whose Core falls as often as it begins: its Keeper begins the
//! one before from where it was set aside (ADR-0092), which takes its place
//! again (ADR-0095).
use super::*;
use std::path::Path;

/// Writes a program to `at` that is version 99.0.0, does `core` as it begins as
/// the Core, and else what Moonship does, which lies at `real`. Each such start
/// is noted in `falls`.
fn falling(at: &Path, real: &Path, falls: &Path, core: &str) {
    let text = format!(
        "#!/bin/sh\ncase \"$*\" in\n  --version) echo 'Moonship 99.0.0'; exit ;;\n  core) echo \"$MOONSHIP_CORE_FALLS\" >> '{}'; {core} ;;\nesac\nexec '{}' \"$@\"\n",
        falls.display(),
        real.display()
    );
    write_program(at, text.as_bytes());
}

fn lines(file: &Path) -> Vec<String> {
    std::fs::read_to_string(file).unwrap_or_default().lines().map(str::to_owned).collect()
}

/// An App in the folder of its person, on both systems.
#[test]
fn an_app_whose_next_core_falls_or_hangs_is_the_one_before_again_with_every_terminal() {
    const PROGRAM: &str = if cfg!(target_os = "macos") { "Contents/MacOS/moonship" } else { "bin/moonship" };
    for core in ["exit 9", "exec sleep 600"] {
        let ms = Moonship::new();
        let folder = ms.dir.canonicalize().unwrap().join("programs");
        let (name, aside) = if cfg!(target_os = "macos") { ("Moonship.app", format!("Moonship {} (before the update).bundle", version!())) } else { ("moonship", format!("moonship-{}", version!())) };
        let (place, aside, real) = (folder.join(name), folder.join(aside), ms.dir.join("real"));
        std::fs::create_dir_all(place.join(PROGRAM).parent().unwrap()).unwrap();
        program::place(&place.join(PROGRAM), 0);
        program::place(&real, 1);
        let run = |args: &[&str]| {
            let out = ms.command_from(&place.join(PROGRAM), args).env("MOONSHIP_TEST_RISE", "3000 60000 600000").output().unwrap();
            (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
        };
        let (opened, id) = run(&["open", "--", "sh", "-c", "echo $$ > \"$HOME/job\"; echo before; exec sleep 600"]);
        assert!(opened, "{id}");
        ms.wait_for_screen(id.trim(), |rows| rows.contains(&"before"));
        let (pid, keeper) = (std::fs::read_to_string(ms.dir.join("home/job")).unwrap(), std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap());

        // As an update leaves it.
        std::fs::rename(&place, &aside).unwrap();
        std::fs::create_dir_all(place.join(PROGRAM).parent().unwrap()).unwrap();
        falling(&place.join(PROGRAM), &real, &ms.dir.join("falls"), core);
        let notes = format!(r#"{{"places":[{{"place":"{}","version":"99.0.0","before":"{}","aside":"{}"}}]}}"#, place.display(), version!(), aside.display());
        std::fs::write(ms.dir.join("state/exchanged"), notes).unwrap();
        let handed = run(&["handoff"]);

        let deadline = patience();
        let again = format!("Moonship {}", version!());
        while run(&["--version"]).1.trim() != again || run(&["layout"]).1 != format!("tab {}\n", id.trim()) {
            assert!(Instant::now() < deadline, "the one before is not in its place: {handed:?} {:?} {:?}", lines(&ms.dir.join("falls")), run(&["layout"]));
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!aside.exists(), "{handed:?}");
        assert_eq!(lines(&ms.dir.join("state/fell")), ["99.0.0"]);
        assert_eq!(lines(&ms.dir.join("falls")), ["", "", "", "3", "4", "5"], "{core}");
        assert!(still_running(pid.trim()), "the program in the Terminal ended");
        assert_eq!(std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap(), keeper);
        ms.wait_for_screen(id.trim(), |rows| rows.contains(&"before"));

        // It is the Moonship of this place from then on: one Core that ends is
        // begun from there again.
        let first = ms.core_pid();
        assert!(Command::new("kill").args(["-9", first.trim()]).status().unwrap().success());
        while ms.core_pid() == first || run(&["layout"]).1 != format!("tab {}\n", id.trim()) {
            assert!(Instant::now() < deadline, "no Core comes after it: {:?}", run(&["layout"]));
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(lines(&ms.dir.join("falls")).len(), 6, "the one that fell was begun again");
        assert!(still_running(pid.trim()));
    }
}

mod server {
    use super::*;
    use crate::updates::servers::Server;
    use std::os::unix::fs::MetadataExt as _;
    use std::path::PathBuf;

    #[test]
    fn a_release_whose_core_falls_or_hangs_gives_its_place_back_and_a_later_one_is_taken_on() {
        for core in ["exit 9", "exec sleep 600"] {
            let mut server = Server::new("99.0.0");
            server.releases.push(("MOONSHIP_TEST_RISE", "3000 60000 600000".into()));
            let (real, falls) = (server.ms.dir.join("real"), server.ms.dir.join("falls"));
            program::place(&real, 1);
            server.releases_as("99.0.0", |to| {
                let plain = server.ms.dir.join("plain");
                falling(&plain, &real, &falls, core);
                assert!(Command::new("/bin/sh").args(["-c", r#"gzip -1 -n -c "$0" > "$1""#]).args([&plain, &PathBuf::from(to)]).status().unwrap().success());
            });
            let (id, pid) = server.opens_job();
            let keeper = std::fs::read_to_string(server.ms.dir.join("run/keeper.pid")).unwrap();

            let (went, said) = server.run(&["update"]);
            let again = format!("Moonship 99.0.0 could not start on this computer, so this is Moonship {} again.", version!());
            assert!(!went && said.contains(&again), "{core}: {said}");
            assert!(server.version() == version!() && server.runs_it(), "{core}: {said}");
            assert_eq!((server.beside(), lines(&server.ms.dir.join("state/fell"))), (Vec::new(), vec!["99.0.0".to_owned()]), "{core}: {said}");
            assert_eq!(lines(&falls), ["", "", "", "3", "4", "5"], "{core}: {said}");
            assert!(still_running(&pid), "{core}: {said}");
            assert_eq!(server.run(&["layout"]).1, format!("tab {id}\n"));
            assert_eq!(std::fs::read_to_string(server.ms.dir.join("run/keeper.pid")).unwrap(), keeper);

            // A later one that is as it should be.
            server.releases_as("99.0.1", |to| program::packed_as(to, "99.0.1"));
            let (went, said) = server.run(&["update"]);
            assert!(went && server.version() == "99.0.1" && server.runs_it(), "{core}: {said}");
            assert_eq!(server.beside(), [format!("moonship-{}", version!())], "{core}: {said}");
            assert!(still_running(&pid), "{core}: {said}");
            assert_eq!(server.run(&["layout"]).1, format!("tab {id}\n"));
            assert_eq!(std::fs::read_to_string(server.ms.dir.join("run/keeper.pid")).unwrap(), keeper);
            assert_eq!(lines(&server.ms.dir.join("state/fell")), Vec::<String>::new());
        }
    }

    /// Its person moved it after it began, and the next version is put where it
    /// is by now.
    #[test]
    fn a_moonship_that_was_moved_since_it_began_goes_on_as_what_is_put_in_its_new_place() {
        let ms = Moonship::new();
        let (first, place) = (ms.dir.join("downloads/moonship"), ms.dir.join("programs/moonship"));
        for at in [&first, &place] {
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        }
        program::place(&first, 0);
        let run = |from: &Path, args: &[&str]| {
            let out = ms.command_from(from, args).output().unwrap();
            (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
        };
        let (opened, id) = run(&first, &["open", "--", "sh", "-c", "echo $$ > \"$HOME/job\"; echo before; exec sleep 600"]);
        assert!(opened, "{id}");
        ms.wait_for_screen(id.trim(), |rows| rows.contains(&"before"));
        let pid = std::fs::read_to_string(ms.dir.join("home/job")).unwrap();
        std::fs::rename(&first, &place).unwrap();
        // The Keeper looks once a second.
        let deadline = patience();
        while std::fs::read(ms.dir.join("run/program")).unwrap() != place.as_os_str().as_encoded_bytes() {
            assert!(Instant::now() < deadline, "the Keeper does not follow its file");
            std::thread::sleep(Duration::from_millis(50));
        }
        let new = ms.dir.join("programs/new");
        program::place_as(&new, "99.0.0");
        std::fs::rename(&place, place.with_file_name(format!("moonship-{}", version!()))).unwrap();
        std::fs::rename(&new, &place).unwrap();
        let (went, said) = run(&place, &["update", "--place"]);
        assert!(went && said.contains("placed"), "{said}");
        assert_eq!(executable_inode(ms.core_pid().trim()), std::fs::metadata(&place).unwrap().ino(), "{said}");
        assert!(still_running(pid.trim()) && run(&place, &["layout"]).1 == format!("tab {}\n", id.trim()), "{said}");
    }
}
