//! The settings file as it is watched, where the folders it lies in go and
//! come, or something there may not be read.
use super::*;
use crate::alone::alone;
use crate::patience::comes;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Watches the file as it is now, and counts how often it is told.
fn told(file: &Path) -> Arc<AtomicUsize> {
    let calls = Arc::new(AtomicUsize::new(0));
    let (count, file, seen) = (calls.clone(), file.to_owned(), snapshot(file));
    std::thread::spawn(move || watch(&file, seen, move || _ = count.fetch_add(1, Ordering::SeqCst)));
    calls
}

#[test]
fn a_folder_that_was_taken_away_empty_and_made_again_is_watched_again() {
    alone(|dir| {
        let folder = dir.join("config");
        let file = folder.join("settings");
        fs::create_dir(&folder).unwrap();
        fs::write(&file, "sounds = off\n").unwrap();
        let calls = told(&file);
        // Told of this, it watches the empty folder.
        fs::remove_file(&file).unwrap();
        assert!(comes(|| calls.load(Ordering::SeqCst) == 1), "the file that went was never told");
        // A folder that somebody holds open tells nothing on Linux as it goes.
        fs::remove_dir(&folder).unwrap();
        fs::create_dir(&folder).unwrap();
        fs::write(&file, "theme = oled\n").unwrap();
        assert!(comes(|| calls.load(Ordering::SeqCst) == 2), "the file in the folder made again was never told");
    });
}

#[test]
fn a_theme_that_nobody_may_read_leaves_the_settings_watched() {
    alone(|dir| {
        let (file, themes) = (dir.join("config").join("settings"), dir.join("config").join("themes"));
        fs::create_dir_all(&themes).unwrap();
        fs::write(&file, "sounds = off\n").unwrap();
        fs::write(themes.join("Secret"), "background = #1e1e2e\n").unwrap();
        fs::set_permissions(themes.join("Secret"), fs::Permissions::from_mode(0o000)).unwrap();
        let calls = told(&file);
        fs::write(&file, "sounds = on\n").unwrap();
        assert!(comes(|| calls.load(Ordering::SeqCst) == 1), "the settings were never told");
    });
}

#[test]
fn what_came_in_the_place_of_one_before_it_was_watched_is_looked_at_again() {
    alone(|dir| {
        let folder = dir.join("config");
        let (file, theme) = (folder.join("settings"), folder.join("themes").join("Mocha"));
        fs::create_dir_all(theme.parent().unwrap()).unwrap();
        fs::write(&file, "sounds = off\n").unwrap();
        fs::write(&theme, "background = #1e1e2e\n").unwrap();
        let whole = |between: &dyn Fn()| {
            let opened = opened(&file, places(&file)).unwrap();
            between();
            opened.watched().unwrap().whole
        };
        assert!(whole(&|| {}), "nothing came between");
        let other = |place: &Path| {
            fs::write(dir.join("other"), "theme = oled\n").unwrap();
            fs::rename(dir.join("other"), place).unwrap();
        };
        assert!(!whole(&|| other(&file)), "another file of settings");
        assert!(!whole(&|| other(&theme)), "another theme");
        assert!(!whole(&|| other(&folder.join("themes").join("Latte"))), "one theme more");
        assert!(!whole(&|| fs::remove_file(&file).unwrap()), "the file went");
        assert!(!whole(&|| other(&file)), "a file came");
        // Gone as it was to be opened, and there again by the time the
        // others are watched.
        let seen = places(&file);
        fs::remove_file(&file).unwrap();
        let opened = opened(&file, seen).unwrap();
        other(&file);
        assert!(!opened.watched().unwrap().whole, "a file that was away for a moment");
        assert!(
            !whole(&|| {
                fs::rename(&folder, dir.join("gone")).unwrap();
                fs::create_dir(&folder).unwrap();
            }),
            "another folder, with nothing in it"
        );
        assert!(whole(&|| {}), "and that one is watched");
    });
}
