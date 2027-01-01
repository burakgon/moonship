use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;

#[test]
fn unreadable_settings_do_not_enable_installers() {
    let ms = updatables();
    let settings = ms.dir.join("config/settings");
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(&settings, "updates = off\nagent-updates = off\n").unwrap();
    fs::write(ms.dir.join("looks-after"), "100").unwrap();
    assert!(ok(&ms, &["updates", "by-itself"]).contains("not looked for"));
    let log = ms.dir.join("home/versions.log");
    let changed = || fs::read_to_string(&log).unwrap_or_default().lines()
        .filter(|s| s.contains(" update ") || s.starts_with("npm install ")).map(str::to_owned).collect::<Vec<_>>();
    assert!(changed().is_empty());
    fs::set_permissions(&settings, fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(fs::read(&settings).unwrap_err().kind(), std::io::ErrorKind::PermissionDenied);
    ms.crash_core();
    // It looks a tenth of a second after it began: by then an installer would
    // have run.
    std::thread::sleep(Duration::from_secs(3));
    fs::set_permissions(&settings, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(changed().is_empty(), "ran despite both switches being off: {:?}", changed());
}

/// What the file tells of the updates of this computer.
fn book(ms: &Moonship) -> String {
    fs::read_to_string(ms.dir.join("state/updates")).unwrap_or_default()
}

/// An update of Codex that goes on until its `waits` is gone.
struct Held {
    waits: PathBuf,
    said: Said,
}

impl Held {
    fn begun(ms: &Moonship) -> Held {
        let waits = ms.dir.join("home/update-waits");
        fs::write(&waits, "").unwrap();
        let mut said = Said::by(ms, &["codex"]);
        assert_eq!(said.next(), "Codex 0.178.0 → 0.179.0: updating…");
        assert!(comes(|| fs::read_to_string(ms.dir.join("home/versions.log")).unwrap_or_default().contains(" update ")));
        assert_eq!(sidebar_rows(ms), Vec::<String>::new());
        Held { waits, said }
    }

    /// The one who asked for it hears how it went, which the Core has to know.
    fn ends_well(mut self, ms: &Moonship) {
        fs::remove_file(&self.waits).unwrap();
        let mut last = self.said.next();
        while last.ends_with(": updating…") {
            last = self.said.next();
        }
        assert_eq!(last, "Codex is updated to 0.179.0");
        assert!(self.said.child.wait().unwrap().success());
        let log = fs::read_to_string(ms.dir.join("home/versions.log")).unwrap();
        assert_eq!(log.lines().filter(|line| line.contains(" update ")).count(), 1, "{log}");
    }
}

/// Stands where the next state of the file is written, before it gets its name.
fn in_the_way(ms: &Moonship) -> PathBuf {
    let partial = ms.dir.join("state/.updates.partial");
    fs::create_dir_all(&partial).unwrap();
    partial
}

#[test]
fn an_update_whose_file_could_not_be_written_is_written_once_the_disk_takes_it() {
    let ms = updatables();
    let partial = in_the_way(&ms);
    let held = Held::begun(&ms);
    assert!(!book(&ms).contains("codex"), "{}", book(&ms));
    fs::remove_dir(&partial).unwrap();
    // Nothing else happens meanwhile.
    assert!(comes(|| book(&ms).contains("codex")));
    ms.install_update();
    ms.ok(&["handoff"]);
    assert!(sidebar_rows(&ms).is_empty() && book(&ms).contains("codex"), "untracked updater, tabs {:?}, book {:?}", sidebar_rows(&ms), book(&ms));
    held.ends_well(&ms);
}

#[test]
fn an_update_that_the_disk_did_not_take_goes_to_the_next_core_all_the_same() {
    let ms = updatables();
    let partial = in_the_way(&ms);
    let held = Held::begun(&ms);
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(sidebar_rows(&ms), Vec::<String>::new());
    // It is under way for whoever asks for it again, and is written there.
    let mut again = Said::by(&ms, &["codex"]);
    assert_eq!(again.next(), "Codex 0.178.0 → 0.179.0: updating…");
    assert!(!book(&ms).contains("codex"), "{}", book(&ms));
    fs::remove_dir(&partial).unwrap();
    assert!(comes(|| book(&ms).contains("codex")));
    held.ends_well(&ms);
    assert_eq!(again.next(), "Codex is updated to 0.179.0");
    assert!(again.child.wait().unwrap().success());
}

/// Nothing was handed down here, as the Core ended by itself.
#[test]
fn updates_that_cannot_be_read_as_a_core_begins_are_not_begun_anew_and_not_forgotten() {
    let ms = updatables();
    let held = Held::begun(&ms);
    let file = ms.dir.join("state/updates");
    assert!(comes(|| book(&ms).contains("codex")));
    let was = fs::read(&file).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let core = ms.core_pid();
    assert!(Command::new("kill").args(["-9", core.trim()]).status().unwrap().success());
    assert!(comes(|| ms.core_pid() != core && ms.command(&["layout"]).output().unwrap().status.success()));
    let (_, why, well) = update(&ms, &["codex"]);
    assert!(!well && why.contains("Cannot read ") && why.contains("Nothing was changed."), "{why}");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(fs::read(&file).unwrap(), was);
    // Asked for again, it knows the one that is under way: its Terminal was
    // taken for a tab, and stays one.
    let mut again = Said::by(&ms, &["codex"]);
    assert_eq!(again.next(), "Codex 0.178.0 → 0.179.0: updating…");
    assert_eq!(sidebar_rows(&ms).len(), 1);
    held.ends_well(&ms);
    assert_eq!(again.next(), "Codex is updated to 0.179.0");
    assert!(again.child.wait().unwrap().success());
}
