use super::*;
use desktop::window::{Key, Mouse, Scroll};

/// What a Core tells of its profiles, each by its id and its state.
fn told(said: &str, rows: &[(&str, &str)]) -> Told {
    let rows: Vec<J> = rows.iter().map(|(id, state)| J::obj().with("id", *id).with("state", *state)).collect();
    let told = J::obj().with("later", false).with("profiles", rows);
    Told::read(&if said.is_empty() { told } else { told.with("said", said) }.text()).unwrap()
}

fn machine(name: &str, reach: Reach, told: Option<Told>) -> Machine {
    let title = if name == "local" { "This Mac" } else { name };
    Machine { name: name.into(), title: title.into(), reach, told }
}

/// This Mac with three agents, one computer that is away and one with an
/// earlier Moonship.
fn three() -> Vec<Machine> {
    vec![
        machine("local", Reach::There, Some(told("", &[("claude", "never"), ("claude@work", "never"), ("codex", "never"), ("pi", "never")]))),
        machine("loft", Reach::Older, None),
        machine("studio", Reach::Away, None),
    ]
}

const SIZE: (usize, usize) = (1280, 800);

fn key(code: u16) -> Event {
    Event::Key(Key { kind: Some(KeyKind::Down), code, ..Default::default() })
}

fn click(card: &mut SettingUp, line: &str) -> Outcome {
    let scene = card.describe(SIZE, 1.);
    let of = scene.lines().find(|of| of.starts_with(line)).unwrap_or_else(|| panic!("no {line}: {scene}"));
    let r: Vec<f64> = of[line.len()..].split_whitespace().filter_map(|word| word.parse().ok()).take(4).collect();
    let (x, y) = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
    let mouse = |kind| Event::Mouse(Mouse { kind, button: 0, x, y, modifiers: 0, clicks: 1 });
    assert_eq!(card.input(&mouse(MouseKind::Down), SIZE, 1.), Outcome::Stay);
    card.input(&mouse(MouseKind::Up), SIZE, 1.)
}

#[test]
fn what_a_core_tells_is_read_and_a_word_of_a_later_one_asks_for_an_update() {
    let read = Told::read(r#"{"later":true,"said":"yes","profiles":[
        {"id":"claude","state":"set"},
        {"id":"claude@home","state":"never"},
        {"id":"claude@same","state":"never","shares":true},
        {"id":"codex","state":"renewing","part":"bell"},
        {"id":"pi","state":"changed","part":"extension","path":"/home/ada/.pi/agent/extensions/moonship.js","shown":"~/.pi/agent/extensions/moonship.js","anothers":true},
        {"id":"","state":"never"}, {"state":"never"}, 7]}"#).unwrap();
    assert_eq!(read.said, Some(true));
    assert_eq!(read.rows.iter().map(|row| (row.id.as_str(), row.state)).collect::<Vec<_>>(), [("claude", State::Set), ("claude@home", State::Never), ("claude@same", State::Never), ("codex", State::Later), ("pi", State::Changed)]);
    assert!(read.row("pi").unwrap().anothers && read.row("pi").unwrap().path.starts_with("/home/ada/"));
    // One that keeps its own where another does is no account more, and a
    // word that is not known counts for nothing.
    assert_eq!((read.lacks(), read.agents().as_str()), (1, "Claude Code (2 accounts), Codex, Pi"));
    assert!(read.offered());
    assert_eq!(Told::read("[]"), Some(Told::default()));
    assert_eq!(Told::read("{"), None);
    // Not where the person said no, nor where nothing is missing.
    assert!(!told("no", &[("claude", "never")]).offered());
    assert!(!told("", &[("claude", "gone"), ("codex", "asks"), ("pi", "changed")]).offered());
    // One whose settings cannot be read is offered until somebody said yes:
    // from then on the card and its page say it, and nothing by itself.
    let cannot = |said: &str| told(said, &[("claude", "cannot"), ("codex", "set")]);
    assert!(cannot("").offered() && !cannot("yes").offered() && cannot("yes").incomplete());
}

#[test]
fn the_card_asks_of_every_computer_and_says_what_comes_of_those_that_are_not_there() {
    let card = SettingUp::new(three());
    let read = card.read(SIZE, 1.).replace('\n', " ");
    for says in [
        "Set up your agents on 3 computers?",
        "Your agents can ask each other, use the browser and run servers in tabs.",
        "Claude Code goes on with its conversation after a restart.",
        "You see how full a conversation in a Terminal is, with Claude Code and Pi.",
        "This Mac Claude Code (2 accounts), Codex, Pi",
        "loft Moonship is updated there first.",
        "studio Not connected. It is set up when it comes back.",
        "Also agents, accounts and computers that I add later",
    ] {
        assert!(read.contains(says), "{says}: {read}");
    }
    assert!(read.ends_with("Set Up Not Now"), "{read}");
    assert_eq!(card.chosen(), (vec!["local".to_owned(), "loft".into(), "studio".into()], vec![]));
    assert!(card.later() && card.asks());
    // Only what is true of the agents that were found.
    for (agent, says) in [("codex", None), ("claude", Some("You see how full a conversation in a Terminal is, with Claude Code.")), ("pi", Some("Edit from Here also works in the chat of Pi in a Terminal."))] {
        let card = SettingUp::new(vec![machine("local", Reach::There, Some(told("", &[(agent, "never")])))]);
        let read = card.read(SIZE, 1.);
        assert!(read.starts_with("Set up your agents?\n") && read.contains("after a restart") == (agent == "claude"), "{read}");
        assert_eq!(read.lines().find(|line| line.contains("Terminal")), says, "{read}");
    }
    let card = SettingUp::new(vec![machine("local", Reach::There, Some(told("yes", &[("claude", "set")]))), machine("studio", Reach::There, Some(told("", &[("pi", "never")])))]);
    assert!(card.read(SIZE, 1.).starts_with("Set up your agents on studio?\n"));
    assert_eq!(card.chosen(), (vec!["studio".to_owned()], vec![]));
    // What the person took away since their yes is not asked for again.
    let taken = |said: &str| SettingUp::new(vec![machine("local", Reach::There, Some(told(said, &[("claude", "gone"), ("codex", "set")])))]);
    assert!(!taken("yes").asks() && taken("").asks());
    // All of it is there, or no agent is.
    let card = SettingUp::new(vec![machine("local", Reach::There, Some(told("yes", &[("claude", "set")])))]);
    assert!(!card.asks() && card.read(SIZE, 1.).starts_with("Your agents are set up\n") && card.read(SIZE, 1.).ends_with("\nDone"));
    let card = SettingUp::new(vec![machine("local", Reach::There, Some(Told::default()))]);
    assert!(card.read(SIZE, 1.).starts_with("No agent was found\n") && !card.asks());
}

/// It has no tick: Set Up is the yes of all of it, whatever was said before.
#[test]
fn one_computer_alone_is_told_by_its_agents() {
    let agents = [("claude", "never"), ("claude@work", "never"), ("codex", "set"), ("pi", "gone")];
    for said in ["", "no"] {
        let mut card = SettingUp::new(vec![machine("local", Reach::There, Some(told(said, &agents)))]);
        let read = card.read(SIZE, 1.);
        assert!(read.starts_with("Set up your agents?\n") && !read.contains("This Mac"), "{read}");
        assert!(read.contains("\nClaude Code\n2 accounts\nCodex\nSet up\nPi\nAlso agents"), "{read}");
        let scene = card.describe(SIZE, 1.);
        assert!(!scene.contains("setup-tick ") && scene.contains("\nsetup-row local ") && scene.contains(" none | This Mac | Claude Code (2 accounts), Codex, Pi\n"), "{scene}");
        for (agent, says) in [("claude", " lacks | Claude Code | 2 accounts"), ("codex", " set | Codex | "), ("pi", " lacks | Pi | ")] {
            assert!(scene.lines().any(|line| line.starts_with(&format!("setup-agent {agent} ")) && line.ends_with(says)), "{agent}: {scene}");
        }
        assert_eq!(card.chosen(), (vec!["local".to_owned()], vec![]));
        card.files("local", r#"{"files":[{"part":"skill","shown":"~/.claude/skills/moonship/SKILL.md","stands":"never"}]}"#);
        assert_eq!(card.files_told(), [("This Mac".to_owned(), vec![("skill".to_owned(), "~/.claude/skills/moonship/SKILL.md".to_owned())])]);
        assert_eq!(click(&mut card, "setup go "), Outcome::Go);
        // How it goes is told beside each that lacks it.
        card.goes("local", Goes::Runs);
        let turning = |card: &SettingUp| card.lay_out(SIZE, 1.).rows.iter().filter(|(piece, _)| matches!(piece, Piece::Sign(Mark_::Turns))).count();
        assert_eq!(turning(&card), 2);
        // What could not be put is told under all of them.
        card.goes("local", Goes::Failed("Cannot change ~/.claude/settings.json: it is not valid JSON.".into()));
        let read = card.read(SIZE, 1.);
        assert!(turning(&card) == 0 && read.contains("\nPi\nTry Again\nThis Mac\nCannot change ~/.claude/settings.json"), "{read}");
        assert_eq!(click(&mut card, "setup-again local "), Outcome::Again("local".into()));
    }
    // What was taken away since a yes is not told as set up.
    let agents = [("claude", "set"), ("claude@work", "gone"), ("codex", "asks"), ("pi", "gone")];
    let read = SettingUp::new(vec![machine("local", Reach::There, Some(told("yes", &agents)))]).read(SIZE, 1.);
    assert_eq!(read, "Your agents are set up\nClaude Code\n2 accounts\nSet up for 1 of 2\nCodex\nSet up\nPi\nTaken away\nDone");
    // One more joins: each is a row, and this one has a tick again.
    let mut card = SettingUp::new(vec![machine("local", Reach::There, Some(told("", &agents)))]);
    card.take(three());
    assert!(card.describe(SIZE, 1.).contains("\nsetup-tick local ") && card.read(SIZE, 1.).contains("\nThis Mac\n"));
}

/// Why a person says yes is read in a glance: a line each, over the whole
/// card, where the window has the room.
#[test]
fn what_it_is_good_for_is_a_line_each() {
    let card = SettingUp::new(three());
    let laid = card.lay_out(SIZE, 1.);
    let marks = laid.rows.iter().filter(|(piece, _)| matches!(piece, Piece::Good)).count();
    let lines: Vec<(&str, Rect)> = laid.rows.iter().filter_map(|(piece, r)| if let Piece::Words(words, Ink::Plain, Style::Quiet, _) = piece { Some((words.as_str(), *r)) } else { None }).take(card.good_for().len()).collect();
    assert_eq!(marks, 3);
    if cfg!(target_os = "macos") {
        assert_eq!(lines.iter().map(|(words, _)| *words).collect::<Vec<_>>(), card.good_for());
    }
    assert!(lines.iter().all(|(_, r)| r.x + r.width == laid.card.x + laid.card.width - 20));
    // Where it has not, each line has all the words that fit.
    let low = card.lay_out((480, 760), 1.);
    let words: Vec<&str> = low.rows.iter().filter_map(|(piece, _)| if let Piece::Words(words, Ink::Plain, Style::Quiet, _) = piece { Some(words.as_str()) } else { None }).collect();
    assert!(words[0].starts_with("Your agents can ask each other, use the browser") && words[..2].join(" ").ends_with("run servers in tabs."), "{words:?}");
}

#[test]
fn a_computer_that_said_no_is_asked_only_where_the_person_ticks_it() {
    let no = machine("studio", Reach::There, Some(told("no", &[("codex", "never")])));
    let mut card = SettingUp::new(vec![machine("local", Reach::There, Some(told("", &[("claude", "never")]))), no]);
    assert_eq!(card.chosen(), (vec!["local".to_owned()], vec!["studio".to_owned()]));
    click(&mut card, "setup-tick studio ");
    click(&mut card, "setup-tick local ");
    click(&mut card, "setup later ");
    assert_eq!((card.chosen(), card.later()), ((vec!["studio".to_owned()], vec!["local".to_owned()]), false));
    // Nothing ticked, nothing to set up.
    click(&mut card, "setup-tick studio ");
    let scene = card.describe(SIZE, 1.);
    assert!(scene.lines().any(|line| line.starts_with("setup go ") && line.contains(" dim") && line.ends_with(" | Set Up")), "{scene}");
    assert_eq!(card.input(&key(0x24), SIZE, 1.), Outcome::Stay);
    assert_eq!(click(&mut card, "setup close "), Outcome::Close);
}

#[test]
fn return_says_yes_escape_puts_it_away_and_tab_goes_through_all_of_it() {
    let mut card = SettingUp::new(three());
    assert!(card.describe(SIZE, 1.).contains(" focused | Set Up\n"));
    let mut seen = Vec::new();
    for _ in 0..7 {
        assert_eq!(card.input(&key(0x30), SIZE, 1.), Outcome::Stay);
        let scene = card.describe(SIZE, 1.);
        seen.push(scene.lines().find(|line| line.contains(" focused")).unwrap().split(' ').take(3).filter(|word| word.parse::<i32>().is_err()).collect::<Vec<_>>().join(" "));
    }
    assert_eq!(seen, ["setup close", "setup-tick local", "setup-tick loft", "setup-tick studio", "setup later", "setup details", "setup go"]);
    // The space bar ticks; Return says yes from there too.
    card.input(&key(0x30), SIZE, 1.);
    card.input(&key(0x30), SIZE, 1.);
    card.input(&key(0x31), SIZE, 1.);
    assert_eq!(card.chosen().1, ["local"]);
    assert_eq!(card.input(&key(0x24), SIZE, 1.), Outcome::Go);
    assert_eq!(card.input(&key(0x35), SIZE, 1.), Outcome::Close);
}

#[test]
fn it_tells_how_each_goes_and_is_over_once_the_rest_only_waits_to_come_back() {
    let mut card = SettingUp::new(three());
    for name in ["local", "loft", "studio"] {
        card.goes(name, Goes::Wanted);
    }
    assert_eq!(card.wanted(), [("local".to_owned(), Reach::There), ("loft".into(), Reach::Older), ("studio".into(), Reach::Away)]);
    card.goes("local", Goes::Runs);
    assert!(card.turns() && card.over().is_none() && card.read(SIZE, 1.).starts_with("Setting up your agents…\n"));
    // Moonship is updated there first, and its Core tells of its agents.
    let mut now = three();
    now[1].reach = Reach::Updates("Checking it there…".into());
    assert!(card.take(now.clone()) && !card.take(now.clone()));
    assert!(card.read(SIZE, 1.).contains("\nMoonship · Checking it there…\n"));
    now[1] = machine("loft", Reach::There, Some(told("", &[("codex", "never")])));
    card.take(now.clone());
    assert_eq!(card.wanted()[0], ("loft".to_owned(), Reach::There));
    card.goes("loft", Goes::Failed("Cannot change ~/.codex/hooks.json: it is not valid JSON.".into()));
    // While another still goes, what failed is said in its own row alone.
    assert!(card.read(SIZE, 1.).starts_with("Setting up your agents…\n"));
    card.goes("local", Goes::Done);
    assert_eq!(card.over(), None);
    let read = card.read(SIZE, 1.).replace('\n', " ");
    assert!(read.starts_with("Not all of your agents are set up ") && read.contains("Cannot change ~/.codex/hooks.json") && read.contains("Try Again"), "{read}");
    assert_eq!(click(&mut card, "setup-again loft "), Outcome::Again("loft".into()));
    card.goes("loft", Goes::Done);
    // The one that is away is owed it, and nothing waits for it here.
    assert_eq!(card.over(), Some(2));
}

#[test]
fn the_files_are_named_once_for_computers_that_have_the_same() {
    let mut card = SettingUp::new(vec![
        machine("local", Reach::There, Some(told("", &[("claude", "never")]))),
        machine("loft", Reach::There, Some(told("", &[("claude", "never")]))),
        machine("studio", Reach::There, Some(told("", &[("codex", "never")]))),
    ]);
    let files = |rows: &[(&str, &str, &str)]| J::obj().with("files", rows.iter().map(|(part, shown, stands)| J::obj().with("part", *part).with("shown", *shown).with("stands", *stands)).collect::<Vec<_>>()).text();
    let claudes = files(&[("skill", "~/.claude/skills/moonship/SKILL.md", "never"), ("hook", "~/.claude/settings.json", "never"), ("mod", "~/.local/state/moonship/claude-mod", "there")]);
    card.files("local", &claudes);
    card.files("loft", &claudes);
    card.files("studio", &files(&[("hook", "~/.codex/hooks.json", "never")]));
    assert!(!card.read(SIZE, 1.).contains("settings.json"));
    click(&mut card, "setup details ");
    let read = card.read(SIZE, 1.);
    assert!(read.contains("\nThis Mac and loft\nskill\n~/.claude/skills/moonship/SKILL.md\nhook\n~/.claude/settings.json\nstudio\nhook\n~/.codex/hooks.json\n"), "{read}");
    assert!(!read.contains("claude-mod") && read.contains("What you changed yourself stays as it is."), "{read}");
}

#[test]
fn its_answers_stay_in_sight_and_nothing_overlaps_in_any_window_with_one_computer_or_eight() {
    let eight: Vec<Machine> = (0..8).map(|n| {
        let agents: &[(&str, &str)] = &[("claude", "never"), ("claude@work", "never"), ("codex", "never"), ("opencode", "never"), ("pi", "never")];
        machine(["local", "loft", "studio", "a-computer-with-a-name-that-is-much-longer-than-any-row", "attic", "cellar", "shed", "barn"][n], [Reach::There, Reach::Older, Reach::Away][n % 3].clone(), (n % 3 == 0).then(|| told("", agents)))
    }).collect();
    for machines in [vec![three().remove(0)], three(), eight] {
        for scale in [1., 1.5, 2.] {
            for (width, height) in [(480., 320.), (480., 700.), (760., 600.), (1280., 800.)] {
                let size = ((width * scale) as usize, (height * scale) as usize);
                let mut card = SettingUp::new(machines.clone());
                card.details = true;
                card.files("local", r#"{"files":[{"part":"extension","shown":"~/a/folder/whose/name/is/long/enough/to/be/cut/in/the/middle/of/it/extensions/moonship.js","stands":"never"}]}"#);
                let laid = card.lay_out(size, scale);
                let said = format!("{} computers in {width}×{height}@{scale}", machines.len());
                let within = |r: Rect, of: Rect| r.x >= of.x && r.x + r.width <= of.x + of.width && r.y >= of.y && r.y + r.height <= of.y + of.height;
                assert!(within(laid.card, Rect { x: 0, y: 0, width: size.0 as i32, height: size.1 as i32 }), "{said}: {:?}", laid.card);
                for (_, r) in laid.head.iter().chain(&laid.foot) {
                    assert!(within(*r, laid.card), "{said}: {r:?} in {:?}", laid.card);
                }
                assert!(laid.foot.iter().all(|(_, r)| r.y >= laid.view.y + laid.view.height), "{said}");
                let words: Vec<(&str, Rect)> = laid.rows.iter().filter_map(|(piece, r)| if let Piece::Words(words, ..) = piece { Some((words.as_str(), *r)) } else { None }).collect();
                for (at, (one, r)) in words.iter().enumerate() {
                    assert!(r.x >= laid.card.x && r.x + r.width <= laid.card.x + laid.card.width, "{said}: {one} {r:?}");
                    for (other, of) in &words[at + 1..] {
                        let apart = r.x + r.width <= of.x || of.x + of.width <= r.x || r.y + r.height <= of.y || of.y + of.height <= r.y;
                        assert!(apart, "{said}: {one} {r:?} and {other} {of:?}");
                    }
                }
                // Nor do the words of one that failed reach under its button.
                let mut failed = SettingUp::new(machines.clone());
                failed.goes("local", Goes::Failed("Cannot change ~/.claude/settings.json: it is not valid JSON. Nor two more files.".into()));
                let rows = failed.lay_out(size, scale).rows;
                let button = rows.iter().find_map(|(piece, r)| matches!(piece, Piece::Button(..)).then_some(*r)).unwrap();
                for (piece, r) in &rows {
                    let Piece::Words(words, ..) = piece else { continue };
                    assert!(r.x + r.width <= button.x || r.y >= button.y + button.height || r.y + r.height <= button.y, "{said}: {words} {r:?} and {button:?}");
                }
                // What does not fit scrolls, and Tab brings each into sight.
                for _ in 0..20 {
                    card.input(&key(0x30), size, scale);
                    let laid = card.lay_out(size, scale);
                    let (at, r, _) = card.controls(&laid).into_iter().find(|(at, ..)| Some(at) == card.focus.as_ref()).unwrap();
                    assert!(matches!(at, At::Close | At::Go) || r.height > laid.view.height || within(Rect { width: 0, ..r }, laid.view), "{said}: {at:?} {r:?} in {:?}", laid.view);
                }
                card.input(&Event::Scroll(Scroll { dx: 0., dy: -10_000., precise: true, glide: Default::default(), x: f64::from(laid.view.x + 5), y: f64::from(laid.view.y + 5), modifiers: 0 }), size, scale);
                let end = card.lay_out(size, scale);
                let last = end.rows.iter().map(|(_, r)| r.y + r.height).max().unwrap();
                assert!(last <= end.view.y + end.view.height, "{said}: {last} {:?}", end.view);
            }
        }
    }
}

#[test]
fn one_line_tells_of_all_computers_together() {
    let set = |name: &str| machine(name, Reach::There, Some(told("yes", &[("claude", "set"), ("codex", "asks")])));
    let lacks = |name: &str| machine(name, Reach::There, Some(told("", &[("claude", "set"), ("pi", "never")])));
    // Something was taken away there: after a yes, or before one.
    let taken = |said: &str| machine("shed", Reach::There, Some(told(said, &[("claude", "set"), ("pi", "gone")])));
    let away = |name: &str| machine(name, Reach::Away, None);
    let said = |machines: &[Machine]| summed(machines).map(|(words, _)| words);
    for (machines, words) in [
        (vec![set("local")], "✓ Set up"),
        (vec![set("local"), set("loft")], "✓ On both computers"),
        (vec![set("local"), set("loft"), set("studio"), set("shed")], "✓ On all 4 computers"),
        (vec![set("local"), away("studio")], if cfg!(target_os = "macos") { "✓ On this Mac" } else { "✓ On this computer" }),
        (vec![set("local"), set("loft"), taken("yes")], "✓ On all 3 computers"),
        (vec![set("local"), set("loft"), away("studio")], "✓ On 2 computers"),
        (vec![lacks("local")], "Not set up for Pi"),
        (vec![machine("local", Reach::There, Some(told("", &[("claude", "never"), ("claude@work", "never")])))], "Not set up"),
        (vec![set("local"), lacks("studio")], "Missing on studio"),
        (vec![set("local"), taken("")], "Missing on shed"),
        (vec![machine("local", Reach::There, Some(told("yes", &[("claude", "cannot"), ("codex", "set")])))], "Not set up for Claude Code"),
        (vec![lacks("local"), lacks("loft"), lacks("studio")], "Missing on 3 computers"),
    ] {
        assert_eq!(said(&machines).as_deref(), Some(words));
        assert_eq!(summed(&machines).unwrap().1, words.starts_with('✓'));
    }
    assert_eq!(said(&[machine("local", Reach::There, None), away("studio")]), None);
    assert_eq!(said(&[machine("local", Reach::There, Some(Told::default()))]), None);
}

/// Where its Core found a note that does not read, or cannot read it now.
#[test]
fn why_it_asks_once_more_and_why_nothing_is_known_stand_on_the_card() {
    let why = "Moonship cannot read any more what you said of this, so it asks again.";
    let asks = |rows: &[(&str, &str)]| Told { why: why.into(), ..told("", rows) };
    let first = why.split(" of this").next().unwrap();
    for machines in [
        vec![machine("local", Reach::There, Some(asks(&[("claude", "never")])))],
        vec![machine("local", Reach::There, Some(asks(&[]))), machine("studio", Reach::Away, None)],
    ] {
        let card = SettingUp::new(machines);
        assert!(card.describe(SIZE, 1.).contains(first), "{}", card.describe(SIZE, 1.));
    }
    assert_eq!(Told::read(r#"{"profiles":[],"why":"It is away."}"#).unwrap().why, "It is away.");
}
