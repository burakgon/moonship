//! What the window keeps itself, damaged as a disk, a crash, another version
//! and a hand leave it: whatever stands in these files, the window opens, and
//! what its Core has is there.
use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;

/// The name of the file that is kept `of` something, as the window makes it.
fn named(of: &[&str]) -> String {
    let mut child = Command::new("sha256sum").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(of.join("\0").as_bytes()).unwrap();
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()[..32].to_owned()
}

/// Every file the window reads by its start or by the first page it shows,
/// each with what this version writes there.
fn seeds(root: &str, workspace: &str) -> Vec<(String, String)> {
    let row = |id: &str, project: &str, name: &str| {
        format!("row\t{id}\t/there/{project}\t{project}\t{name}\tmain\t\t#12\tOR\t3\t2\t7\t1798800000\t1798800000\t1798800001\t1798800000\t1798800001\tsnoozed 1798900000 1798800000 hand\t1000000\t2\tfix/it\nagent\t7\tclaude\tFix the scroll\t4\t2\t1798800000\t1798800001\t\t1000\nhelper\t7\t8\tcodex\tLook\t0\t\t0\t0\tdone 0 1798800000 hand\t1100\n")
    };
    let windows = format!(
        "[\"local\",\"everything\",\"\",\"list\",\"246\",\"panel\",\"320\",\"1\",\"\",\"7 1766600000000001\",\"{workspace}\",\"0\",\"0\"]\n[\"local\",\"workspace\",\"{workspace}\",\"away\",\"300\",\"away\",\"240\",\"\",\"Orbit\",\"\",\"\",\"\",\"\"]\n[\"studio\",\"project\",\"/there/orbit\",\"list\",\"246\",\"by width\",\"320\",\"7\",\"There\",\"7 1\",\"w-2\",\"3\",\"1\"]\n"
    );
    let browser = "moonship browser profiles 1\ndefault-folder\tDefault\nnew-pages\twork\nprofile\twork\t3\twork\tWork\nprofile\thome\t4\thome\tHome\nproject\tlocal\t/code/orbit\twork\ncomputer\tstudio\tstudio\nthere\tstudio.work\tstudio\twork\t2\tWork\nagents\twork\tsome\tclaude\nopens\tclaude\twork\nfrom\twork\t1798800000\tChrome\tDefault\ngone\told\n";
    [
        ("list-view".to_owned(), "filter = working\nhide-done = on\nhide-empty = on\n".to_owned()),
        ("drawers".to_owned(), format!("local\t{root}\tshut\t1798800000\nstudio\t/there/orbit\topened\t1798800000\n")),
        ("pages-used".to_owned(), "pull-requests\ntasks\n".to_owned()),
        ("welcome".to_owned(), "# What Moonship's Welcome page keeps of itself.\nshown = open\nchose = look agents\n".to_owned()),
        ("release-read".to_owned(), "0.60.0".to_owned()),
        ("computers-put-away".to_owned(), "0.60.0".to_owned()),
        ("browser-profiles".to_owned(), browser.to_owned()),
        ("list-kept".to_owned(), format!("moonship list 1\ncomputer\tstudio\t1798800000\t7 1\t00\nprojects\t{{\"version\":1,\"workspaces\":[{{\"id\":\"w-2\",\"project\":\"orbit\",\"root\":\"/there/orbit\",\"name\":\"orbit\",\"folder\":\"/there/orbit\",\"branch\":\"main\",\"terminals\":[7]}}]}}\n{}{}", row("w-2", "orbit", "Fix it"), row("w-3", "atlas", "Atlas"))),
        ("restore.pull-views".to_owned(), r#"{"version":1,"views":[{"name":"Sams","filter":"open","search":"renderer","project":null,"label":null,"author":"sam","sort":"ready"}]}"#.to_owned()),
        (format!("windows/{}", named(&["local"])), windows),
        (format!("pull-tabs/{}", named(&["tabs"])), format!("local\t{workspace}\t12\t5000\thttps://github.com/team/orbit/pull/12\nlocal\t{workspace}\t13\t\thttps://github.com/team/orbit/pull/13\t{workspace}/server\n")),
        (format!("file-view/{}", named(&["wrap"])), "1\nmd\nrs\n".to_owned()),
        (format!("models-used/{}", named(&["list"])), "1\nclaude\topus\ncodex\tgpt\n".to_owned()),
        (format!("chat/{}", named(&["to-dos"])), "open".to_owned()),
        (format!("forms/{}", named(&["local"])), "0a1b2c3d\n!9f8e7d6c\n".to_owned()),
        (format!("said/{}", named(&["local", root])), r#"["Fix the scroll","Measure it again"]"#.to_owned()),
        (format!("parked/{}", named(&["local", root])), r#"[{"text":"Later","at":1798800000000,"files":[{"path":"/a.png","name":"a.png","mark":"[a.png]"}]}]"#.to_owned()),
        (format!("drafts/{}", named(&["new work", "local", root])), "Fix the list\u{1e}And the other".to_owned()),
        (format!("drafts/{}", named(&["no project", "local"])), root.to_owned()),
        (format!("drafts/{}", named(&["new workspace"])), format!("local\n{root}\nWords of before")),
        (format!("commits/{}", named(&["local", workspace])), r#"{"message":"Fix it","body":"Why"}"#.to_owned()),
        (format!("line-notes/{}", named(&["local", root])), "\u{2}\u{1}\0\0\0\0\0\0\0".to_owned()),
    ]
    .into_iter()
    .collect()
}

/// Dice that fall the same way each time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 8) as usize % n.max(1)
    }
}

/// Opens the window `rounds` times, each time with every one of these files
/// as `damaged` leaves it, and tells each time it did not open.
fn opens_whatever_stands_there(rounds: usize, damaged: impl Fn(&mut Dice, usize, &std::path::Path, &str)) {
    let ms = Moonship::new();
    let project = ms.dir.join("orbit");
    fs::create_dir_all(&project).unwrap();
    let root = project.canonicalize().unwrap().display().to_string();
    ms.ok(&["projects", "add", &root]);
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    let listed = ms.ok(&["projects", "list"]);
    let workspace = listed.split("\"id\":\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap_or_else(|| panic!("no workspace: {listed}")).to_owned();
    let seeds = seeds(&root, &workspace);
    let (state, mut fell) = (ms.dir.join("state"), Vec::new());
    for round in 0..rounds {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15 ^ (round as u64 + 1).wrapping_mul(0x2545_f491_4f6c_dd1d));
        for (k, (name, text)) in seeds.iter().enumerate() {
            let path = state.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            let _ = fs::remove_dir(&path);
            damaged(&mut dice, round + k, &path, text);
        }
        let mut app = AppWindow::attend(ms.command(&["app", "--control"]).stderr(Stdio::piped()));
        // New work reads its drafts, and the list all that it has.
        let mut said = Vec::new();
        for (ask, has) in [("describe", "projects-ready"), ("command 81", "ok"), ("describe", "new-"), ("command 121", "ok"), ("describe", "pulls page")] {
            let until = Instant::now() + Duration::from_secs(15);
            loop {
                let sent = writeln!(app.child.stdin.as_mut().unwrap(), "{ask}");
                match sent.map_err(|e| e.to_string()).and_then(|()| app.replies.recv_timeout(Duration::from_secs(15)).map_err(|e| e.to_string())) {
                    Ok(answer) if answer.contains(has) => break,
                    Ok(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
                    answer => break said.push(format!("{ask}: {has:?} is not in {answer:?}")),
                }
            }
            if !said.is_empty() {
                break;
            }
        }
        let ended = app.child.try_wait().unwrap();
        let _ = app.child.kill();
        let _ = app.child.wait();
        let mut errors = String::new();
        app.child.stderr.take().unwrap().read_to_string(&mut errors).unwrap();
        if !said.is_empty() || errors.contains("panicked") {
            fell.push(format!("ROUND {round}: {said:?}, ended {ended:?}, stderr: {errors}"));
        }
    }
    for (name, _) in &seeds {
        let _ = fs::set_permissions(state.join(name), fs::Permissions::from_mode(0o700));
    }
    println!("{rounds} starts, {} did not open", fell.len());
    assert!(fell.is_empty(), "{}", fell.join("\n"));
}

/// As they are, which shows that the files are read at all; then each as
/// something else altogether.
#[test]
fn the_window_opens_with_kept_files_that_are_something_else() {
    opens_whatever_stands_there(13, |_, n, path, text| {
        let whole = match n % 13 {
            0 => text.as_bytes().to_vec(),
            1 => vec![],
            2 => vec![0; 4096],
            3 => vec![0xff; 300],
            4 => b"\n".repeat(50_000),
            5 => text.replacen('1', "2", 1).into_bytes(),
            6 => format!("{}\n{text}", text.lines().next().unwrap_or_default()).into_bytes(),
            7 => text.replace('\n', "\r\n").into_bytes(),
            8 => text.lines().rev().collect::<Vec<_>>().join("\n").into_bytes(),
            9 => "{".repeat(100_000).into_bytes(),
            10 => text.repeat(2000).into_bytes(),
            11 => return drop((fs::remove_file(path), fs::create_dir(path))),
            _ => {
                fs::write(path, text).unwrap();
                return fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
            }
        };
        fs::write(path, whole).unwrap();
    });
}

#[test]
fn the_window_opens_with_kept_files_that_end_too_soon() {
    opens_whatever_stands_there(14, |dice, _, path, text| {
        fs::write(path, &text.as_bytes()[..dice.below(text.len() + 1)]).unwrap();
    });
}

#[test]
fn the_window_opens_with_kept_files_that_have_other_bytes() {
    opens_whatever_stands_there(14, |dice, _, path, text| {
        let mut bytes = text.as_bytes().to_vec();
        for _ in 0..1 + dice.below(6) {
            let at = dice.below(bytes.len());
            match dice.below(4) {
                0 => bytes[at] = dice.below(256) as u8,
                1 => drop(bytes.remove(at)),
                2 => bytes.insert(at, *b"\t\n\0\xc3\"[{-9 ".get(dice.below(10)).unwrap()),
                _ => bytes[at] ^= 1 << dice.below(8),
            }
            if bytes.is_empty() {
                break;
            }
        }
        fs::write(path, bytes).unwrap();
    });
}

/// Numbers nobody would write, and words as long and as odd as they come.
#[test]
fn the_window_opens_with_kept_files_that_have_other_values() {
    const ODD: &[&str] = &["-1", "0", "18446744073709551615", "9223372036854775807", "4294967295", "1e300", "-1e300", "1e-300", "NaN", "inf", "", "65535", "0.5", "1798800000000"];
    const WORDS: &[&str] = &["", "\u{301}", "👩\u{200d}👩", "\u{202e}abc", "/", "..", "é", "\u{feff}", "local", "studio", "🇹🇷🇹", "\u{2028}"];
    opens_whatever_stands_there(14, |dice, _, path, text| {
        let mut out = String::new();
        let mut rest = text;
        while !rest.is_empty() {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            let letters = rest.chars().take_while(|c| c.is_alphabetic()).map(char::len_utf8).sum::<usize>();
            let take = digits.max(letters).max(rest.chars().next().unwrap().len_utf8());
            out += match () {
                () if digits > 0 && dice.below(3) == 0 => ODD[dice.below(ODD.len())],
                () if letters > 0 && dice.below(9) == 0 => WORDS[dice.below(WORDS.len())],
                () => &rest[..take],
            };
            rest = &rest[take..];
        }
        if dice.below(5) == 0 {
            out = out.replace("orbit", &"ü".repeat(3000));
        }
        fs::write(path, out).unwrap();
    });
}
