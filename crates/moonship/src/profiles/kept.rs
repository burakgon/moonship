//! The file of profiles as it lies on a disk, in a home of the test's own.
use super::*;
use crate::alone::{alone, at_every_step};
use std::fs;
use std::os::unix::fs::{PermissionsExt as _, symlink};

const TWO: &str = "[claude@work]\nname = Work\nhome = /work\n\n[codex@study]\nhome = /study\n";

fn mode(file: &Path, mode: u32) {
    fs::set_permissions(file, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_file_that_cannot_be_read_stays_as_it_is_and_starts_nobody() {
    alone(|dir| {
        let file = dir.join("profiles");
        fs::write(&file, TWO).unwrap();
        mode(&file, 0);
        if fs::read(&file).is_ok() { return } // A privileged account.
        let why = "Cannot read ~/profiles: Permission denied. It says which accounts are yours, and no agent starts without it.";
        let added = add("codex", "New", &[]);
        let all = [added.map(drop), set("claude@work", "model", "opus"), remove("claude@work"), rename("claude@work", "A", "B")];
        assert!(all.iter().all(|one| one.as_ref().is_err_and(|e| e == "Cannot read ~/profiles: Permission denied. Nothing was changed.")), "{all:?}");
        let (read, sure) = (read(), certain());
        let word = |word: &str| vec![word.to_owned()];
        for (words, through, opener) in [
            (word("claude@work"), None, ""), (word("claude"), None, ""), (word("/usr/bin/codex"), None, ""), (word("chat:codex@none"), None, ""), (word("agent:pi"), None, ""),
            (word("/bin/sh"), Some(Through::plain("claude@work")), ""), (word("/bin/sh"), Some(Through::plain("claude")), ""), (word("claude"), None, "claude@work"),
        ] {
            assert_eq!(read.start(&words, through, opener), Err(why.to_owned()), "{words:?}");
        }
        // A shell is nobody's.
        assert_eq!(read.start(&word("/bin/zsh"), None, "claude@work"), Ok(None));
        assert_eq!((read.known("claude@work").unwrap().whole(), sure), (Err(why.to_owned()), Err(why.to_owned())));
        assert!(read.json(&[Agent::Claude], Can::ALL).contains(&format!(r#""profileProblems":[{{"problem":"{why}"}}]"#)));
        mode(&file, 0o600);
        assert_eq!(fs::read_to_string(&file).unwrap(), TWO);
        assert!(super::read().start(&word("claude@work"), None, "").unwrap().is_some());
    });
}

#[test]
fn a_change_leaves_the_bytes_of_every_other_line() {
    alone(|dir| {
        let file = dir.join("profiles");
        let before = b"# caf\xe9\r\n[claude@work]\r\nname = caf\xe9\r\nhome = /work\r\n\r\n[codex@study]\nhome = /study\n";
        fs::write(&file, before).unwrap();
        set("codex@study", "colour", "green").unwrap();
        assert_eq!(fs::read(&file).unwrap(), [&before[..], b"colour = green\n"].concat());
        // Said anew, the line is as it was said.
        set("claude@work", "name", "Cafe").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"# caf\xe9\r\n[claude@work]\r\nname = Cafe\nhome = /work\r\n\r\n[codex@study]\nhome = /study\ncolour = green\n");
        assert_eq!(read().problems, []);
    });
}

#[test]
fn a_file_kept_elsewhere_is_changed_there_and_stays_a_link() {
    alone(|dir| {
        let (file, target) = (dir.join("profiles"), dir.join("dotfiles"));
        fs::write(&target, TWO).unwrap();
        mode(&target, 0o644);
        symlink(&target, &file).unwrap();
        assert_eq!(add("codex", "New", &[]).unwrap(), "codex@new");
        assert_eq!(fs::read_to_string(&target).unwrap(), format!("{TWO}\n[codex@new]\nname = New\n"));
        for id in ["codex@new", "claude@work", "codex@study"] {
            remove(id).unwrap();
        }
        assert!(file.is_symlink() && target.exists() && read().list.is_empty());
        assert_eq!(target.metadata().unwrap().permissions().mode() & 0o777, 0o644);
        // On a disk that is away, it is not made anew here.
        fs::rename(&target, dir.join("away")).unwrap();
        assert!(add("codex", "New", &[]).unwrap_err().contains("leads to a file that is not there now"));
        assert!(file.is_symlink() && !file.exists() && super::read().unread.is_some());
    });
}

#[test]
fn a_sign_in_of_its_own_never_takes_a_folder_that_is_there() {
    alone(|dir| {
        // Each may be signed in still, as whom a profile removed had it.
        let homes = dir.join(".config/moonship/homes");
        let home = |n: usize| if n == 1 { "codex-work".to_owned() } else { format!("codex-work-{n}") };
        (1..=70).filter(|n| *n != 66).for_each(|n| fs::create_dir_all(homes.join(home(n))).unwrap());
        add("codex", "Work", &[]).unwrap();
        set("codex@work", "sign-in", "own").unwrap();
        assert_eq!(read().of("codex@work").unwrap().home, format!("~/.config/moonship/homes/{}", home(66)));
        // It has one now, and keeps it.
        set("codex@work", "sign-in", "own").unwrap();
        assert_eq!(read().of("codex@work").unwrap().home, format!("~/.config/moonship/homes/{}", home(66)));
        // On a disk that is away nobody knows which are there.
        fs::rename(&homes, dir.join("away")).unwrap();
        symlink(dir.join("unmounted"), &homes).unwrap();
        let before = fs::read(dir.join("profiles")).unwrap();
        add("codex", "Next", &[("sign-in".to_owned()), "own".to_owned()]).unwrap_err();
        assert_eq!(fs::read(dir.join("profiles")).unwrap(), before);
    });
}

#[test]
fn two_that_change_it_at_once_lose_nothing() {
    alone(|dir| {
        std::thread::scope(|all| (0..12).for_each(|n| drop(all.spawn(move || add("codex", &format!("N{n}"), &[]).unwrap()))));
        let read = read();
        assert_eq!((read.list.len(), read.problems.len()), (12, 0), "{}", fs::read_to_string(dir.join("profiles")).unwrap());
        assert!(fs::read_to_string(dir.join("profiles")).unwrap().starts_with(HEADER));
        assert_eq!(dir.join("profiles").metadata().unwrap().permissions().mode() & 0o777, 0o600);
    });
}

#[test]
fn a_change_that_ends_or_is_refused_at_any_step_leaves_the_old_file_or_the_new_one() {
    at_every_step(
        |dir| fs::write(dir.join("profiles"), TWO).unwrap(),
        |_| {
            let before = text().unwrap();
            let came = add("claude", "New", &["model".to_owned(), "opus".to_owned()]);
            assert_eq!(text().unwrap() == before, came.is_err(), "{came:?}");
        },
        |dir, how| {
            let (text, new) = (fs::read_to_string(dir.join("profiles")).unwrap(), format!("{TWO}\n[claude@new]\nname = New\nmodel = opus\n"));
            assert!(text == TWO || text == new, "{how}: {text}");
            // And it can be changed from then on.
            set("codex@study", "colour", "green").unwrap();
            assert_eq!(read().of("codex@study").unwrap().colour, "green");
        },
    );
}

#[test]
fn the_last_profile_goes_at_any_step_or_is_there() {
    at_every_step(
        |dir| fs::write(dir.join("profiles"), "[claude@work]\nhome = /work\n").unwrap(),
        |dir| {
            let came = remove("claude@work");
            assert_eq!(dir.join("profiles").exists(), came.is_err(), "{came:?}");
        },
        |dir, how| {
            let left = fs::read_to_string(dir.join("profiles")).ok();
            assert!(left.as_deref().is_none_or(|text| text == "[claude@work]\nhome = /work\n"), "{how}: {left:?}");
            add("claude", "Next", &[]).unwrap();
            assert!(read().of("claude@next").is_some());
        },
    );
}
