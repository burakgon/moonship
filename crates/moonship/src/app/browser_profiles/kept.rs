//! How the file of the browser's profiles is read, changed and written over.
use super::*;
use crate::alone::{alone, at_every_step};
use std::fs;
use std::os::unix::fs::PermissionsExt;

/// Its place in the folder of a test.
fn at(dir: &Path) -> PathBuf {
    let state = dir.join("state");
    fs::create_dir_all(&state).unwrap();
    state.join("browser-profiles")
}

/// One with everything that is written in it.
fn full() -> Profiles {
    let mut profiles = Profiles::read("");
    let (work, bank) = (profiles.add("Work").unwrap(), profiles.add("Büro").unwrap());
    profiles.set_agents(&work, Agents::Only(vec!["codex".into()]));
    profiles.set_agents(&bank, Agents::Only(Vec::new()));
    profiles.set_agents(DEFAULT, Agents::But(vec!["pi".into(), "claude@work".into()]));
    profiles.set_opens("codex", Some(&work));
    profiles.set_project("local", "/src/site", Some(&work));
    profiles.set_project("local", "/src/a\tb\n", Some(&bank));
    profiles.comes_from(&bank, "Chrome", "Profile 1");
    profiles.comes_from(&work, "Arc", "a\tb");
    profiles.new_pages.clone_from(&bank);
    profiles.computer("studio");
    profiles.jar("studio", "p7", "Shop", 3);
    profiles.clear(DEFAULT);
    let shut = profiles.add("Shut").unwrap();
    profiles.remove(&shut);
    profiles
}

/// Who may use what, for some accounts.
fn open(profiles: &Profiles) -> Vec<(String, &'static str)> {
    let keys = ["", "codex", "pi", "claude@work", "claude"];
    profiles.ids().into_iter().flat_map(|id| keys.into_iter().filter(|key| profiles.allows(&id, key)).map(|key| (id.clone(), key)).collect::<Vec<_>>()).collect()
}

#[test]
fn what_is_written_is_what_is_read() {
    let profiles = full();
    let back = Profiles::read(profiles.text());
    assert_eq!(back, profiles, "{}", profiles.text());
    assert!(back.was_removed(&back.removed[0]) && back.rest.is_empty());
}

#[test]
fn a_file_that_was_cut_short_or_has_a_wrong_byte_opens_nothing_more_to_an_agent_and_has_nothing_removed() {
    let profiles = full();
    let bytes = profiles.bytes();
    let (opened, gone) = (open(&profiles), profiles.gone.clone());
    // One that ends with a line says nothing of what came behind, but for the
    // first two, which are in every file.
    let first = bytes.split_inclusive(|byte| *byte == b'\n').take(3).map(<[u8]>::len).sum();
    let ends = |at: usize| at >= first && bytes[at - 1] == b'\n';
    let cuts = (1..bytes.len()).filter(|at| !ends(*at)).map(|at| (format!("cut at {at}"), bytes[..at].to_vec()));
    let with = |at: usize, byte: u8| (format!("{:?} at {at}", char::from(byte)), [&bytes[..at], &[byte], &bytes[at + 1..]].concat());
    let wrong = (0..bytes.len()).map(|at| with(at, 0xff));
    // A wrong letter is a word too: all up to who is kept out says so itself.
    let mut said = Vec::new();
    let mut from = 0;
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        if line.starts_with(b"agents\t") {
            let long: usize = line.split(|byte| *byte == b'\t').take(3).map(|word| word.len() + 1).sum();
            said.extend(from..from + long.min(line.len()));
        }
        from += line.len();
    }
    let letters = said.into_iter().filter(|at| bytes[*at] != b'x').map(|at| with(at, b'x'));
    for (how, left) in cuts.chain(wrong).chain(letters) {
        let read = Profiles::read(&left);
        let more: Vec<_> = open(&read).into_iter().filter(|one| !opened.contains(one)).collect();
        assert!(more.is_empty(), "{how}: {more:?} of {}", String::from_utf8_lossy(&left));
        assert!(read.gone.iter().all(|folder| gone.contains(folder)) && read.removed.iter().all(|id| profiles.was_removed(id)), "{how}");
        // The next that changes it has the same before it, and the one after.
        let kept = read.bytes();
        let mut again = Profiles::read(&kept);
        assert_eq!((again.bytes() == kept, open(&again)), (true, open(&read)), "{how}: {}", again.text());
        // What a person says from then on holds.
        if let Some(id) = again.list.first().map(|one| one.id.clone()) {
            again.set_agents(&id, Agents::default());
            assert!(Profiles::read(again.bytes()).allows(&id, "pi"), "{how}: {}", again.text());
        }
        // What was whole is all there.
        let whole = left.split_inclusive(|byte| *byte == b'\n').filter(|line| line.ends_with(b"\n") && line.starts_with(b"profile\t") && !line.contains(&0xff)).count();
        assert!(read.list.len() >= whole, "{how}");
    }
}

#[test]
fn a_row_that_does_not_read_keeps_what_was_said_of_it() {
    let text = "moonship browser profiles 1\ndefault-folder\tDefault\nnew-pages\tp2\nprofile\tp1\t0\t../out\tWork\nprofile\tp2\t1\tProfile-p2\tShop\nagents\tp1\tonly\tcodex\nproject\tlocal\t/site\tp1\nagents\tp2\tnobody\nshade\tp2\tdark\n";
    let (mut profiles, lines) = (Profiles::read(text), |profiles: &Profiles| profiles.text().lines().map(str::to_owned).collect::<Vec<_>>());
    for line in text.lines() {
        assert!(lines(&profiles).contains(&line.to_owned()), "{line}: {}", profiles.text());
    }
    // It costs no other one, and the one that is said in new words is the
    // person's alone until they say it anew.
    assert_eq!((profiles.list.len(), profiles.allows(DEFAULT, "codex"), profiles.allows("p2", "codex")), (1, true, false));
    assert_eq!(profiles.new_pages, "p2");
    profiles.set_agents("p2", Agents::Only(vec!["codex".into()]));
    assert!(Profiles::read(profiles.text()).allows("p2", "codex") && !profiles.text().contains("nobody"));
    // The same where the line after its row ran into it, and that said who may
    // use another: this one is closed once, and then as a person has it.
    let mut left = Profiles::read(b"moonship browser profiles 1\ndefault-folder\tDefault\nnew-pages\tdefault\nprofile\tp1\t0\tProfile-p1\tWork\xffagents\tdefault\tonly\nagents\tp1\tonly\tcodex\nproject\tlocal\t/site\tp1\n");
    for allowed in [false, true] {
        assert_eq!(left.allows(DEFAULT, "pi"), allowed);
        assert!(["agents\tp1\tonly\tcodex", "project\tlocal\t/site\tp1"].iter().all(|line| lines(&left).contains(&(*line).to_owned())), "{}", left.text());
        left.set_agents(DEFAULT, Agents::default());
        left = Profiles::read(left.bytes());
    }
}

#[test]
fn one_bad_byte_costs_no_other_profile_and_opens_none_to_agents() {
    alone(|dir| {
        fs::write(at(dir), b"moonship browser profiles 1\nprofile\tp1\t1\tProfile-p1\tOffice\nagents\tdefault\tonly\nprofile\tp2\t0\tProfile-p2\tCaf\xc3").unwrap();
        asked(&["add", "New"]).unwrap();
        let after = Profiles::load();
        assert_eq!(after.list.iter().map(|p| p.folder.as_str()).take(2).collect::<Vec<_>>(), ["Profile-p1", "Profile-p2"]);
        // Nobody knows what stood behind the end.
        assert!([DEFAULT, "p1", "p2"].iter().all(|id| !after.allows(id, "codex")), "{}", after.text());
    });
}

#[test]
fn a_file_of_a_later_version_is_the_persons_alone_and_not_written_over() {
    alone(|dir| {
        let (file, before) = (at(dir), "moonship browser profiles 2\nprofile\tp1\t1\tProfile-p1\tOffice\nagents\tp1\tbut\n");
        fs::write(&file, before).unwrap();
        for words in [&["add", "New"][..], &["agents", "p1", "but"], &["remove", "p1"]] {
            assert_eq!(asked(words).unwrap_err(), NEWER);
        }
        let mut app = Profiles::load();
        app.rename("p1", "Bank").unwrap();
        assert_eq!(app.save().unwrap_err(), NEWER);
        assert_eq!((app.name("p1").as_str(), app.allows("p1", "codex"), app.stand()), ("Office", false, Ok(())));
        assert!(asked(&["list"]).unwrap().contains("Office"));
        assert_eq!(fs::read_to_string(file).unwrap(), before);
    });
}

/// A folder in its place, as no right that is taken away holds for everybody.
fn away(file: &Path, aside: &Path) {
    fs::rename(file, aside).unwrap();
    fs::create_dir(file).unwrap();
}

#[test]
fn as_long_as_it_cannot_be_read_nothing_is_changed_removed_or_open_to_an_agent() {
    alone(|dir| {
        let (file, aside) = (at(dir), dir.join("aside"));
        let (_, id) = Profiles::change(|p| p.add("Work")).unwrap();
        let (mut app, before) = (Profiles::load(), fs::read(&file).unwrap());
        // What this computer keeps for a profile of the other, whose file is the
        // one that cannot be read.
        let mut here = Profiles::read("");
        here.jar("studio", &id, "Work", 0);
        away(&file, &aside);
        let told = [asked(&["list"]).ok(), Some(Profiles::load().told().text())];
        for theirs in told.iter().flatten().filter_map(|told| Profiles::read_told(told)) {
            assert!(!here.hears("studio", &theirs, None));
        }
        assert!(told[0].is_none() && here.jar_of("studio", &id).is_some() && here.gone.is_empty());
        assert!(asked(&["add", "Next"]).is_err());
        // One that had read it goes on with that, for the person.
        let now = app.look_again().unwrap();
        assert_eq!((now.name(&id).as_str(), now.stand(), now.allows(&id, "codex"), now.closed_to_some()), ("Work", Ok(()), false, true));
        app = now;
        app.remove(&id);
        assert!(app.save().is_err() && app.known(&id) && app.gone.is_empty());
        // One that had not does not know where anything is, and says why.
        let first = Profiles::load();
        assert!(first.stand().is_err() && first.opens_in(None, "/site").is_none() && !first.allows(DEFAULT, "codex"));
        fs::remove_dir(&file).unwrap();
        fs::rename(&aside, &file).unwrap();
        let again = app.look_again().unwrap();
        assert!(again.allows(&id, "codex") && again.cannot().is_none());
        assert_eq!(fs::read(&file).unwrap(), before);
        // Taken away by somebody, it is written again with all that was known.
        fs::remove_file(&file).unwrap();
        assert!(app.known(&id) && app.look_again().is_none_or(|now| now.known(&id)));
        app = Profiles { looked: None, ..again };
        app.computer("studio");
        app.save().unwrap();
        assert!(Profiles::load().known(&id));
    });
}

#[test]
fn what_two_change_at_once_is_all_kept() {
    alone(|_| {
        let id = Profiles::change(|p| p.add("Study")).unwrap().1;
        let (mut one, mut two) = (Profiles::load(), Profiles::load());
        // A phone's change lands between the App's look and its save.
        asked(&["agents", DEFAULT, "only"]).unwrap();
        let added = Profiles::change(|p| p.add("Work")).unwrap().1;
        one.computer("studio");
        one.jar("studio", "p7", "Shop", 1);
        let mine = one.add("Work").unwrap();
        one.save().unwrap();
        two.set_project("local", "/site", Some(&id));
        two.rename(&id, "Office").unwrap();
        two.save().unwrap();
        for now in [&two, &Profiles::load()] {
            assert!(!now.allows(DEFAULT, "codex") && now.known(&added) && now.known(&mine) && now.jar_of("studio", "p7").is_some(), "{}", now.text());
            assert_eq!((now.of_project("local", "/site"), now.computers.len()), (Some(id.as_str()), 1));
            // Two of one name are told apart.
            assert_eq!([now.name(&added), now.name(&mine), now.name(&id)], ["Work", "Work 2", "Office"]);
        }
        // What one removed the other does not bring back by another change.
        asked(&["remove", &id]).unwrap();
        two.rename(&mine, "Home").unwrap();
        two.save().unwrap();
        assert!(!two.known(&id) && two.was_removed(&id) && two.of_project("local", "/site").is_none() && two.name(&mine) == "Home");
    });
}

#[test]
fn nothing_is_told_as_changed_where_another_has_the_lock_or_the_disk_takes_nothing() {
    alone(|dir| {
        let lock = fs::File::create(at(dir).with_file_name("browser-profiles.lock")).unwrap();
        assert!(crate::sys::try_lock(&lock).unwrap());
        assert!(Profiles::change(|p| p.add("Work")).is_err() && !at(dir).exists());
        drop(lock);
        let id = Profiles::change(|p| p.add("Work")).unwrap().1;
        let state = at(dir).parent().unwrap().to_owned();
        fs::set_permissions(&state, fs::Permissions::from_mode(0o500)).unwrap();
        let changed = asked(&["rename", &id, "Office"]);
        fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Profiles::load().name(&id) == "Office", changed.is_ok(), "{changed:?}");
    });
}

#[test]
fn an_account_that_is_kept_out_stays_out_however_many_there_are() {
    let mut profiles = Profiles::read("");
    for n in 1..=65 {
        profiles.set_agents(DEFAULT, profiles.agents_of(DEFAULT).with(&format!("codex@work-{n}"), false));
    }
    assert!(!profiles.allows(DEFAULT, "codex@work-65"));
    assert!(!Profiles::read(profiles.text()).allows(DEFAULT, "codex@work-65"));
    assert!(!Profiles::read_told(&profiles.told().text()).unwrap().allows(DEFAULT, "codex@work-65"));
}

#[test]
fn a_computer_gives_up_what_its_browser_kept_as_it_is_removed() {
    alone(|dir| {
        computer_goes("studio").unwrap();
        assert!(!at(dir).exists(), "nothing was to be written down");
        let (_, kept) = Profiles::change(|p| {
            p.jar("studio", "p7", "Shop", 1);
            p.jar("attic", "p7", "Shop", 1);
            Ok([p.computer("studio").folder, p.jar_of("studio", "p7").unwrap().folder.clone()])
        })
        .unwrap();
        computer_goes("studio").unwrap();
        let now = Profiles::load();
        assert!(kept.iter().all(|folder| now.gone.contains(folder)) && now.gone.len() == 2 && now.computers.is_empty() && now.jars.len() == 1);
        // Where that cannot be written down the computer stays, too.
        away(&at(dir), &dir.join("aside"));
        assert!(crate::bridge::change("remove", "attic", "").unwrap_err().contains("browser-profiles"));
    });
}

#[test]
fn a_change_that_ends_or_is_refused_at_any_step_leaves_the_old_profiles_or_the_new_ones() {
    let before = "moonship browser profiles 1\ndefault-folder\tDefault\nnew-pages\tdefault\nprofile\tp1\t0\tProfile-p1\tWork\nagents\tp1\tonly\tcodex\n";
    at_every_step(
        |dir| fs::write(at(dir), before).unwrap(),
        |_| {
            let came = asked(&["agents", "p1", "only"]);
            assert_eq!(Profiles::load().allows("p1", "codex"), came.is_err(), "{came:?}");
        },
        |dir, how| {
            let text = fs::read_to_string(at(dir)).unwrap();
            assert!(text == before || text == before.replace("only\tcodex", "only"), "{how}: {text}");
            // And it can be changed from then on.
            asked(&["rename", "p1", "Office"]).unwrap();
            assert_eq!(Profiles::load().name("p1"), "Office");
        },
    );
}
