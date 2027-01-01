//! The settings file as it lies on a disk, in a home of the test's own.
use super::*;
use crate::alone::{alone, at_every_step};
use std::fs;
use std::os::unix::fs::{PermissionsExt as _, symlink};

fn mode(file: &Path, mode: u32) {
    fs::set_permissions(file, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_file_that_can_only_be_read_or_leads_nowhere_now_stays_as_it_is() {
    alone(|dir| {
        let (file, target) = (dir.join("settings"), dir.join("dotfiles"));
        fs::write(&target, "sounds = on\n").unwrap();
        symlink(&target, &file).unwrap();
        mode(&target, 0o444);
        assert_eq!(write_setting(&file, "sounds", "off").unwrap_err(), "~/settings can only be read. Nothing was changed.");
        assert_eq!((fs::read_to_string(&target).unwrap().as_str(), target.metadata().unwrap().permissions().mode() & 0o777), ("sounds = on\n", 0o444));
        mode(&target, 0o644);
        write_setting(&file, "sounds", "off").unwrap();
        assert!(file.is_symlink());
        assert_eq!((fs::read_to_string(&target).unwrap().as_str(), target.metadata().unwrap().permissions().mode() & 0o777), ("sounds = off\n", 0o644));
        // A disk that is away comes back with what it has.
        fs::rename(&target, dir.join("away")).unwrap();
        for refused in [write_setting(&file, "sounds", "on").map(drop), rewrite_lines(&file, "keybind", |_| true, &[]).map(drop), make(&file, &Settings::default())] {
            assert_eq!(refused.unwrap_err(), "~/settings leads to a file that is not there now. Nothing was changed.");
        }
        assert!(file.is_symlink() && !target.exists());
    });
}

#[test]
fn a_change_leaves_the_bytes_of_every_other_line() {
    alone(|dir| {
        let file = dir.join("settings");
        let before = b"# caf\xe9\r\nfont = Caf\xe9\r\nsounds = on   # m\xfcte\nbar = on\r\n";
        fs::write(&file, before).unwrap();
        write_setting(&file, "bar", "off").unwrap();
        rewrite_lines(&file, "keybind", |_| true, &["ctrl+a=copy".to_owned()]).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"# caf\xe9\r\nfont = Caf\xe9\r\nsounds = on   # m\xfcte\nbar = off\nkeybind = ctrl+a=copy\n");
    });
}

#[test]
fn what_an_editor_saves_meanwhile_stays() {
    alone(|dir| {
        let (file, editor) = (dir.join("settings"), dir.join("saving"));
        fs::write(&file, "keybind = ctrl+a=copy\nsounds = on\n").unwrap();
        fs::write(&editor, "keybind = ctrl+a=copy\nsounds = off\n").unwrap();
        // It saves after Moonship read and before it writes.
        let gone = |_: &str| {
            if editor.exists() { fs::rename(&editor, &file).unwrap(); }
            true
        };
        rewrite_lines(&file, "keybind", gone, &["ctrl+b=copy".to_owned()]).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "sounds = off\nkeybind = ctrl+b=copy\n");
    });
}

#[test]
fn of_several_that_change_it_at_once_each_change_is_there() {
    alone(|dir| {
        let file = &dir.join("settings");
        let all = [("sounds", "off"), ("bar", "off"), ("awake", "always"), ("folder", "~"), ("command", "fish"), ("voice", "on"), ("writer", "claude"), ("pull-watch", "off")];
        std::thread::scope(|scope| all.iter().for_each(|(name, value)| drop(scope.spawn(move || write_setting(file, name, value).unwrap()))));
        let text = fs::read_to_string(file).unwrap();
        assert!(text.starts_with(HEADER) && all.iter().all(|(name, value)| text.contains(&format!("\n{name} = {value}\n"))), "{text}");
    });
}

#[test]
fn what_would_be_read_as_something_else_is_not_written() {
    alone(|dir| {
        let file = dir.join("settings");
        fs::write(&file, "command = fish\n").unwrap();
        for (name, value) in [("command", "tmux # mine"), ("command", "a\nb"), ("voice-words", "C# = see sharp"), ("voice-microphone", "usb#1")] {
            assert!(write_setting(&file, name, value).is_err(), "{name} = {value}");
        }
        assert!(rewrite_lines(&file, "keybind", |_| false, &["ctrl+#=copy".to_owned()]).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "command = fish\n");
    });
}

#[test]
fn while_it_cannot_be_read_the_settings_are_those_of_before() {
    alone(|dir| {
        let file = dir.join("settings");
        fs::write(&file, "awake = off\n").unwrap();
        assert_eq!(current().awake, Awake::Off);
        // As a folder that is in its place for a moment, which nobody reads.
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert_eq!(current().awake, Awake::Off);
        fs::remove_dir(&file).unwrap();
        assert_eq!(current().awake, Settings::default().awake);
    });
}

#[test]
fn a_change_that_ends_or_is_refused_at_any_step_leaves_the_old_file_or_the_new_one() {
    let old = "sounds = on\nkeybind = ctrl+a=copy\n";
    at_every_step(
        |dir| fs::write(dir.join("settings"), old).unwrap(),
        |dir| {
            let file = dir.join("settings");
            let came = write_setting(&file, "sounds", "off");
            assert_eq!(fs::read_to_string(&file).unwrap() == old, came.is_err(), "{came:?}");
        },
        |dir, how| {
            let text = fs::read_to_string(dir.join("settings")).unwrap();
            assert!(text == old || text == old.replace("on", "off"), "{how}: {text}");
            write_setting(&dir.join("settings"), "bar", "off").unwrap();
        },
    );
}
