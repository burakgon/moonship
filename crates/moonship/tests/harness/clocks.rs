//! Every test waits with one patience ([`crate::patience`]): a time of its own
//! is over on a busy computer before what it waits for is there, and the
//! whole run falls for nothing.
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

/// How many lines of a file have a time of their own, and may: for what is
/// not to come, for a clock that Moonship has itself, or for a time that is
/// measured. Whoever adds one says beside it what for.
const THEIRS: &[(&str, usize)] = &[
    // What is not to come from a voice that was stopped.
    ("src/app/aloud/linux/tests.rs", 1),
    // For how long a race of two is run again and again, and not for what.
    ("src/app/connection/not_yet.rs", 1),
    // How long a chat's line has been lost, as its clock tells it.
    ("src/app/talk/earlier.rs", 1),
    ("src/app/talk/turns.rs", 1),
    ("src/app/talk/view.rs", 1),
    ("src/bridge/preview.rs", 1),
    ("src/chat/asked.rs", 1),
    ("src/chat/drive/acp/helpers/tests.rs", 2),
    ("src/chat/drive/antigravity/joined/helpers/tests.rs", 2),
    ("src/chat/drive/claude/steered/tests.rs", 1),
    ("src/chat/drive/codex/joined/helpers/tests.rs", 2),
    ("src/chat/drive/coming.rs", 2),
    ("src/chat/drive/follow.rs", 2),
    // How long the servers of a conversation stand as they are.
    ("src/chat/drive/follow/served.rs", 1),
    ("src/chat/drive/pi/line.rs", 1),
    ("src/chat/drive/socket.rs", 1),
    ("src/chat/host/opening/tests.rs", 1),
    // How long a word is waited for, as its caller says.
    ("src/chat/spoken.rs", 1),
    ("src/chat/talk.rs", 3),
    // The clock of what is told of agents, and of a message that waits.
    ("src/chat/talk/agents.rs", 1),
    // How long compacting has to begin.
    ("src/chat/talk/cold.rs", 1),
    ("src/chat/talk/goes_with.rs", 3),
    ("src/chat/talk/within.rs", 1),
    // When a wheel over a device rests, as the clock of its hands tells it.
    ("src/devices/keep.rs", 1),
    ("tests/asleep/drive.rs", 1),
    ("tests/bridges.rs", 2),
    ("tests/chat/asleep.rs", 1),
    ("tests/chat/care.rs", 1),
    ("tests/chat/follow.rs", 3),
    ("tests/chat/review.rs", 2),
    ("tests/chat/second.rs", 1),
    // What is done beside comes a moment later, or not at all.
    ("tests/chat/survives.rs", 1),
    ("tests/chat/tasks.rs", 1),
    ("tests/desktop/handing.rs", 1),
    ("tests/desktop/keys.rs", 1),
    ("tests/desktop/onward.rs", 1),
    ("tests/desktop/own_window.rs", 2),
    ("tests/desktop/servers.rs", 1),
    ("tests/desktop/talking.rs", 1),
    ("tests/desktop/versions.rs", 1),
    ("tests/e2e.rs", 13),
    // What is done beside comes a moment later, or not at all.
    ("tests/e2e/every_step.rs", 1),
    // How long a program is not to end with its Keeper.
    ("tests/keeper/mod.rs", 1),
    ("tests/network/flows.rs", 1),
    ("tests/projects/together.rs", 1),
    ("tests/usage/mod.rs", 1),
    ("tests/versions/mod.rs", 1),
    ("tests/who/mod.rs", 2),
    // How long a Core that is only slow, and one that ended once, are not to
    // be called more than that.
    ("tests/window/starts.rs", 1),
    ("tests/window/stays.rs", 1),
];

fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            found.push(path);
        }
    }
}

/// A deadline that is counted here, or a limit written out where it waits.
fn has_its_own(line: &str) -> bool {
    let limit = |after: &str| ["", "Some("].iter().any(|some| ["", "std::time::"].iter().any(|of| after.starts_with(&format!("{some}{of}Duration::from_"))));
    line.contains("Instant::now() + ") || line.split("_timeout(").skip(1).any(limit)
}

#[test]
fn a_test_waits_with_the_patience_of_all_and_with_no_clock_of_its_own() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    ["src", "tests"].iter().for_each(|folder| sources(&root.join(folder), &mut files));
    files.sort();
    let mut new = String::new();
    for file in files {
        let name = file.strip_prefix(root).unwrap().to_str().unwrap();
        let text = fs::read_to_string(&file).unwrap();
        // Of a file of Moonship's own the tests at its end.
        let tests = |line: &str| line.trim_start().starts_with("mod ") && line.ends_with("tests {");
        let from = if name.starts_with("tests/harness/") {
            None
        } else if name.starts_with("tests/") || name.ends_with("tests.rs") || name.contains("/tests/") {
            Some(0)
        } else {
            text.lines().position(tests)
        };
        let Some(from) = from else { continue };
        let own: Vec<_> = text.lines().enumerate().skip(from).filter(|(_, line)| has_its_own(line)).collect();
        if own.len() > THEIRS.iter().find(|(of, _)| *of == name).map_or(0, |(_, count)| *count) {
            own.iter().for_each(|(at, line)| writeln!(new, "{name}:{}: {}", at + 1, line.trim()).unwrap());
        }
    }
    assert!(
        new.is_empty(),
        "One of these has a new clock of its own. Wait with `until`, `comes`, `found` or `patience()`, which have one time for all tests \
         (tests/harness/patience.rs). Where the time must be the test's, say beside it what for, and count it in tests/harness/clocks.rs:\n{new}"
    );
}
