use super::*;
use std::path::PathBuf;

/// A folder of its own, gone with the test.
struct Lab(PathBuf);

impl Lab {
    fn new(name: &str, files: &[&str]) -> Lab {
        let lab = std::env::temp_dir().join(format!("ms-paths-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lab);
        std::fs::create_dir_all(&lab).unwrap();
        let lab = Lab(lab.canonicalize().unwrap());
        files.iter().for_each(|file| lab.write(file));
        lab
    }

    fn write(&self, file: &str) {
        let file = self.0.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "x").unwrap();
    }

    fn git(&self, folder: &str) {
        for args in [&["init", "-q"][..], &["add", "."]] {
            assert!(std::process::Command::new(crate::review::ship::which::git()).arg("-C").arg(self.0.join(folder)).args(args).env("HOME", &self.0).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap().status.success(), "{args:?}");
        }
    }

    fn at(&self, file: &str) -> String {
        self.0.join(file).display().to_string()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn answer(id: &str, text: &str, folder: &str) -> Answer {
    Answer { id: id.into(), text: text.into(), folder: folder.into(), around: Around::default(), repositories: Box::new(Vec::new), pulls: Vec::new() }
}

/// Steps of a turn, the nearest first: a word for each, and what it did.
fn steps(steps: &[(&str, &str)]) -> Vec<Step> {
    steps.iter().map(|(verb, what)| Step::Known(std::sync::Arc::new(Did::of(&J::obj().with("verb", *verb).with("what", *what), None)))).collect()
}

/// What is told of one answer, `lab`'s folder left out: "words > path line",
/// and of several "words > [path, path +2]".
fn told_of(lab: &Lab, kept: &Kept, answer: Answer) -> String {
    let id = answer.id.clone();
    let told = told(&[answer], Steps::default(), kept);
    assert!(told.flag("names"));
    let short = |path: &str| path.strip_prefix(&format!("{}/", lab.0.display())).unwrap_or(path).to_owned();
    let one = |file: &J| {
        let several: Vec<String> = file.arr("several").iter().filter_map(J::as_str).map(short).collect();
        let more = file.num("more").map(|more| format!(" +{more}")).unwrap_or_default();
        let line = file.num("line").map(|line| format!(" {line}")).unwrap_or_default();
        let several = if several.is_empty() { String::new() } else { format!("[{}{more}]", several.join(", ")) };
        format!("{} > {}{several}{line}", file.str("words").unwrap(), file.str("path").map(short).unwrap_or_default())
    };
    told.get("paths").and_then(|paths| paths.get(&id)).unwrap().as_arr().iter().map(one).collect::<Vec<_>>().join(" ; ")
}

#[test]
fn words_that_are_the_path_of_a_file_are_found_with_their_line_and_no_others() {
    let lab = Lab::new("whole", &["src/app/feed.rs", "src/app/[id]/page.tsx", "My Notes/Plan of 2026 (new).md", "web/.env", "tools/run", "tools/Makefile", "notes/ğün.md"]);
    // A folder without Git, and nothing of it is searched by name here.
    std::fs::create_dir(lab.0.join(".git")).unwrap();
    let said = |text: &str| told_of(&lab, &Kept::default(), answer("i1", text, &lab.at("")));
    let feed = "src/app/feed.rs";
    for (text, wanted) in [
        ("I changed src/app/feed.rs:120.", format!("src/app/feed.rs:120 > {feed} 120")),
        ("(src/app/feed.rs), **src/app/feed.rs:12-18** and src/app/feed.rs#L7-L9", format!("src/app/feed.rs > {feed} ; src/app/feed.rs:12-18 > {feed} 12 ; src/app/feed.rs#L7-L9 > {feed} 7")),
        ("src/app/feed.rs'te, ./src/app/../app/feed.rs… and src/app/feed.rs", format!("src/app/feed.rs > {feed} ; ./src/app/../app/feed.rs > {feed}")),
        ("| src/app/[id]/page.tsx | web/.env |", "src/app/[id]/page.tsx > src/app/[id]/page.tsx ; web/.env > web/.env".into()),
        // The longest that is there.
        ("See My Notes/Plan of 2026 (new).md, and notes/ğün.md: read it", "My Notes/Plan of 2026 (new).md > My Notes/Plan of 2026 (new).md ; notes/ğün.md > notes/ğün.md".into()),
        // With a line, or a root, it needs no ending, nor in code, nor where
        // files of its name never have one.
        ("tools/run, tools/run:3, ./tools/run and tools/Makefile", "tools/run:3 > tools/run 3 ; ./tools/run > tools/run ; tools/Makefile > tools/Makefile".into()),
        ("`tools/run`, ``src/app/feed.rs:8`` and `My Notes/Plan of 2026 (new).md`", format!("tools/run > tools/run ; src/app/feed.rs:8 > {feed} 8 ; My Notes/Plan of 2026 (new).md > My Notes/Plan of 2026 (new).md")),
        // Code is a name whole or not at all, and a sign alone begins none.
        ("`cat src/app/feed.rs` and `x` then ` src/app/feed.rs", format!("src/app/feed.rs > {feed}")),
        ("\\`src/app/feed.rs and ```src/app/feed.rs:2```", format!("src/app/feed.rs:2 > {feed} 2")),
        // Not there, a folder, words, an address, a part of a longer path.
        ("src/app/gone.rs src/app/feed.rs2 src/app/feed and/or 1/2.5 src/app/ x/src/app/feed.rs `src/app`", String::new()),
        ("https://example.com/src/app/feed.rs //src/app/feed.rs /net/src/app/feed.rs `https://example.com/feed.rs`", String::new()),
        ("```sh\ncat src/app/feed.rs\n```\n~~~~\n~~~\nsrc/app/feed.rs\n~~~~\nweb/.env", "web/.env > web/.env".into()),
    ] {
        assert_eq!(said(text), wanted, "{text}");
    }
    let whole = lab.at(feed);
    assert_eq!(said(&format!("It is at {whole}:3")), format!("{whole}:3 > {feed} 3"));
    // Each place is looked at once.
    let mut looks = Looks::new(&lab.at(""));
    let mut looked = || {
        said_in("In src/app/feed.rs, src/app/gone.rs and tools/run:3", &mut looks, 10);
        looks.count
    };
    let count = looked();
    assert!(looked() == count && count < 40, "{count}");
    // Each from the folder it was said in: the chat may have gone on in
    // another since.
    let told = told(&[answer("i1", feed, &lab.at("")), answer("i2", "src/app/feed.rs and app/feed.rs", &lab.at("src")), answer("i3", "a/b", &lab.at(""))], Steps::default(), &Kept::default());
    let files = |id: &str| told.get("paths").and_then(|paths| paths.get(id)).map(|files| files.as_arr().iter().filter_map(|file| file.str("words")).collect::<Vec<_>>());
    assert_eq!((files("i1"), files("i2"), files("i3")), (Some(vec![feed]), Some(vec![feed, "app/feed.rs"]), Some(vec![])));
}

/// A line as long as all that is read of an answer, without a blank.
fn long(of: &str) -> String {
    of.repeat(MOST / of.len())
}

#[test]
fn a_line_as_long_as_a_book_without_a_blank_is_gone_through_at_once() {
    let lab = Lab::new("long", &["src/app/feed.rs", "orbit/web/src/draw.rs"]);
    lab.git("orbit");
    let all = ["12,34,", r#"{"a":"b","c":1},"#, "a/b,c/d,", "a/b.c,d/e.f,", "a/b.,c/d.,", "(a", "1.5(2.5(", "x//a.b(", "x$Makefile(", "a.rs:1:1", ".a(", "…/", "`a", "src/a.b,c.d,e.f,g.h,", "/aa,/ab.c,", "ğ(ü.", "a:1,"];
    for of in all {
        // Nothing is looked at on the disk: the words alone take no time.
        let (mut looks, text) = (Looks::new(&lab.at("")), long(of));
        looks.left = 0;
        let began = std::time::Instant::now();
        said_in(&text, &mut looks, WORDS);
        assert!(began.elapsed() < std::time::Duration::from_secs(4), "{of}: {:?}", began.elapsed());
    }
    // What stands before it, in it and after it is found.
    let text = format!("See src/app/feed.rs and draw.rs:3.\n{}src/app/feed.rs:7,{}draw.rs\nIn src/app/feed.rs:9", &long("12,34,")[..3000], &long("56,78,")[..3000]);
    let feed = "src/app/feed.rs";
    assert_eq!(told_of(&lab, &Kept::default(), answer("i1", &text, &lab.at("orbit"))), "draw.rs:3 > orbit/web/src/draw.rs 3 ; draw.rs > orbit/web/src/draw.rs");
    let drawn = "draw.rs > orbit/web/src/draw.rs";
    assert_eq!(told_of(&lab, &Kept::default(), answer("i1", &text, &lab.at(""))), format!("{feed} > {feed} ; draw.rs:3 > orbit/web/src/draw.rs 3 ; {feed}:7 > {feed} 7 ; {drawn} ; {feed}:9 > {feed} 9"));
    // One that names thousands of places is looked at so often and no more,
    // and leaves the looks of the next answer alone.
    let mut looks = Looks::new(&lab.at(""));
    looks.left = 25;
    let many: String = (0..5000).map(|n| format!("/aa{n},")).collect();
    assert!(said_in(&many, &mut looks, WORDS).is_empty() && looks.left == 0 && looks.count == 25);
    assert!(said_in(feed, &mut looks, WORDS)[0].there.is_none());
    looks.begin_at(&lab.at(""));
    assert!(said_in(feed, &mut looks, WORDS)[0].there.is_some());
    // Many of them that read as names are as many as are looked for.
    let names: String = (0..9000).map(|n| format!("n{n}.rs,")).collect();
    assert_eq!(said_in(&names, &mut looks, WORDS).len(), WORDS);
}

#[test]
fn a_file_named_in_part_is_found_by_its_turn_then_by_its_name_and_never_guessed() {
    let lab = Lab::new("part", &["orbit/crates/web/src/feed.rs", "orbit/crates/web/src/mod.rs", "orbit/crates/core/src/mod.rs", "orbit/crates/core/src/chat/mod.rs", "orbit/Notes.md", "orbit/package.json", "orbit/crates/web/package.json", "orbit/Makefile", "orbit/tools/README", "orbit/e.g"]);
    lab.git("orbit");
    lab.write("orbit/crates/web/src/fresh.rs");
    let kept = Kept::default();
    let folder = lab.at("orbit");
    let said = |text: &str, own: &[(&str, &str)], before: &[(&str, &str)]| {
        let mut answer = answer("i1", text, &folder);
        answer.around = Around { own: steps(own), before: steps(before), here: None };
        told_of(&lab, &kept, answer).replace("orbit/crates/", "…/")
    };
    let nothing: &[(&str, &str)] = &[];
    for (text, own, before, wanted) in [
        // By its name, or by the end of its path, in plain words and in code.
        ("Look at feed.rs:12, `feed.rs` and web/src/feed.rs.", nothing, nothing, "feed.rs:12 > …/web/src/feed.rs 12 ; feed.rs > …/web/src/feed.rs ; web/src/feed.rs > …/web/src/feed.rs"),
        ("…/src/feed.rs, .../src/feed.rs and `./src/feed.rs`", nothing, nothing, "…/src/feed.rs > …/web/src/feed.rs ; .../src/feed.rs > …/web/src/feed.rs ; ./src/feed.rs > …/web/src/feed.rs"),
        // One that Git does not follow yet.
        ("I made fresh.rs", nothing, nothing, "fresh.rs > …/web/src/fresh.rs"),
        // Several of one name: all of them, the shortest first.
        ("See mod.rs", nothing, nothing, "mod.rs > […/core/src/mod.rs, …/web/src/mod.rs, …/core/src/chat/mod.rs]"),
        ("`chat/mod.rs:7`", nothing, nothing, "chat/mod.rs:7 > …/core/src/chat/mod.rs 7"),
        // The one the turn touched, of several those; and what was touched
        // before stands first.
        ("mod.rs:40", &[("edit", "crates/web/src/mod.rs"), ("read", "crates/web/src/feed.rs")], nothing, "mod.rs:40 > …/web/src/mod.rs 40"),
        ("mod.rs", &[("edit", "crates/web/src/mod.rs"), ("run", "wc -l crates/core/src/chat/mod.rs")], nothing, "mod.rs > […/web/src/mod.rs, …/core/src/chat/mod.rs]"),
        ("mod.rs", nothing, &[("edit", "crates/core/src/chat/mod.rs")], "mod.rs > […/core/src/chat/mod.rs, …/core/src/mod.rs, …/web/src/mod.rs]"),
        // There as it is written: that one, but where the turn worked on
        // another alone it says so.
        ("package.json", nothing, nothing, "package.json > orbit/package.json"),
        ("package.json", &[("edit", "package.json"), ("read", "crates/web/package.json")], nothing, "package.json > orbit/package.json"),
        ("package.json", &[("edit", "crates/web/package.json")], nothing, "package.json > orbit/package.json[…/web/package.json, orbit/package.json]"),
        ("./package.json", &[("edit", "crates/web/package.json")], nothing, "./package.json > orbit/package.json"),
        // Another case is meant in code or with a line, not in plain words.
        ("`notes.md`, FEED.RS:3 and Feed.rs", nothing, nothing, "notes.md > orbit/Notes.md ; FEED.RS:3 > …/web/src/feed.rs 3"),
        // Without an ending: known names, and in code what has a folder.
        ("The Makefile, the README and `tools/README`", nothing, nothing, "Makefile > orbit/Makefile ; tools/README > orbit/tools/README"),
        // Words, folders, versions and what is no name of a file of it.
        ("Node.js 0.51.0, e.g. `cargo test`, `feed`, src/gone.rs, example.com, ../feed.rs, ~/feed.rs, /feed.rs, `src/`", nothing, nothing, "e.g > orbit/e.g"),
    ] {
        assert_eq!(said(text, own, before), wanted, "{text} {own:?} {before:?}");
    }
    // More than are told of one name.
    for n in 0..15 {
        lab.write(&format!("orbit/many/{n:02}/index.ts"));
    }
    let many = told_of(&lab, &Kept::default(), answer("i1", "index.ts", &folder));
    assert!(many.starts_with("index.ts > [orbit/many/00/index.ts, orbit/many/01/index.ts,") && many.ends_with("orbit/many/11/index.ts +3]"), "{many}");
}

#[test]
fn it_is_looked_for_where_its_agent_worked_in_the_other_repositories_and_in_the_copies_of_its_sub_agents() {
    let lab = Lab::new("beside", &["orbit/web/src/a.rs", "orbit/web/src/b.rs", "orbit/api/src/b.rs", "server/src/draw.rs", "server/web/src/a.rs", "docs/guide/draw.md", "loose/plan.md"]);
    for folder in ["orbit", "server", "docs"] {
        lab.git(folder);
    }
    lab.write("orbit/.claude/worktrees/agent-1/web/src/new.rs");
    lab.git("orbit/.claude/worktrees/agent-1");
    let kept = Kept::default();
    let said = |text: &str, folder: &str, own: &[(&str, &str)]| {
        let mut answer = answer("i1", text, &lab.at(folder));
        answer.around.own = steps(own);
        let others = ["orbit", "server", "docs"].map(|name| Place { id: String::new(), name: name.into(), folder: lab.0.join(name) });
        answer.repositories = Box::new(move || others.to_vec());
        told_of(&lab, &kept, answer)
    };
    // A chat in a folder of the repository: from there, by the path from the
    // top, and what is nearest to it of several.
    assert_eq!(said("src/b.rs, web/src/b.rs and b.rs", "orbit/web", &[]), "src/b.rs > orbit/web/src/b.rs ; web/src/b.rs > orbit/web/src/b.rs ; b.rs > orbit/web/src/b.rs");
    assert_eq!(said("api/src/b.rs", "orbit/web", &[]), "api/src/b.rs > orbit/api/src/b.rs");
    // Where its commands went, in the repository and beside it.
    assert_eq!(said("src/b.rs", "orbit", &[("run", "cd api && cargo test")]), "src/b.rs > orbit/api/src/b.rs");
    assert_eq!(said("plan.md", "orbit", &[("run", &format!("cat {}/other.md; cd {} && ls", lab.at("loose"), lab.at("loose")))]), "plan.md > loose/plan.md");
    // The project's other repositories.
    assert_eq!(said("draw.rs:4, guide/draw.md and server/src/draw.rs", "orbit", &[]), "draw.rs:4 > server/src/draw.rs 4 ; guide/draw.md > docs/guide/draw.md ; server/src/draw.rs > server/src/draw.rs");
    // What a sub-agent made in its own copy, only where one was asked.
    assert_eq!(said("web/src/new.rs", "orbit", &[]), "");
    assert_eq!(said("web/src/new.rs and new.rs", "orbit", &[("agent", "Draws the new part")]), "web/src/new.rs > orbit/.claude/worktrees/agent-1/web/src/new.rs ; new.rs > orbit/.claude/worktrees/agent-1/web/src/new.rs");
}

#[test]
fn the_pull_requests_and_issues_an_answer_names_are_told_beside_its_files() {
    let lab = Lab::new("pulls", &["src/a.rs"]);
    lab.git("");
    std::fs::write(lab.0.join(".git/config"), "[remote \"origin\"]\n\turl = git@github.com:team/orbit.git\n").unwrap();
    let folder = lab.at("src");
    let mut opened = answer("i1", "I opened #3 for #12, see a.rs.", &folder);
    opened.pulls.push((Pull::at("https://github.com/team/orbit/pull/3").unwrap(), true));
    let told = told(&[opened, answer("i2", "Nothing.", &folder)], Steps::new(None), &Kept::default());
    assert_eq!(told.get("paths").unwrap().arr("i1").len(), 1);
    assert_eq!(told.get("pulls").unwrap().text(), r##"{"i1":[{"words":"#3","url":"https://github.com/team/orbit/pull/3"},{"words":"#12","url":"https://github.com/team/orbit/issues/12"}]}"##);
    // An answer that names none adds nothing.
    assert_eq!(super::told(&[answer("i2", "Nothing.", &folder)], Steps::new(None), &Kept::default()).get("pulls"), None);
}
