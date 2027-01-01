//! Each test ends with another Core. What runs for weeks reads its own files
//! only as it begins, so a fault in one of them is seen by no test that does
//! not end it: a list that no Core could read again stood for a year behind
//! thousands of tests (ADR-0091). So what the next one says of the projects,
//! the rows and the tabs is what this one said, whatever the test did before.
use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

/// What each Core is asked.
const ASKED: [&[&str]; 3] = [&["projects", "list"], &["list", "rows"], &["layout"]];

/// A test that leaves something no Core is to read puts a file of this name in
/// its folder, and says in it why.
pub const NOT: &str = "ends-as-it-is";

/// What the next Core says otherwise than the one that `pid` names, if anything.
/// None where no Core runs any more, or the test failed by itself.
pub fn differs(own: &Path, pid: &Path, run: impl Fn(&[&str]) -> Output) -> Option<String> {
    if std::thread::panicking() || own.join(NOT).exists() {
        return None;
    }
    let of = || std::fs::read_to_string(pid).ok().filter(|pid| Command::new("kill").args(["-0", pid.trim()]).output().is_ok_and(|out| out.status.success()));
    let told = || {
        ASKED.map(|words| {
            let out = run(words);
            out.status.success().then(|| steady(&String::from_utf8_lossy(&out.stdout)))
        })
    };
    let mut last = None;
    // What goes on beside may change something in between: then once more.
    for _ in 0..3 {
        let now = of()?;
        let before = told();
        Command::new("kill").args(["-9", now.trim()]).output().ok()?;
        let until = Instant::now() + super::patience::PATIENCE;
        while of().is_none_or(|next| next == now) {
            if Instant::now() > until {
                return Some("no Core came after this test's last one".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // A worker may tell a moment later what it told before.
        let until = Instant::now() + Duration::from_secs(4);
        loop {
            let after = told();
            let wrong: Vec<String> = (0..ASKED.len())
                .filter(|&n| before[n].is_some() && before[n] != after[n])
                .map(|n| format!("{}\nbefore: {}\nafter:  {}", ASKED[n].join(" "), before[n].as_deref().unwrap_or_default(), after[n].as_deref().unwrap_or("(refused)")))
                .collect();
            if wrong.is_empty() {
                return None;
            }
            last = Some(wrong.join("\n"));
            if Instant::now() > until {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    last
}

/// What is told, without what each Core counts for itself.
fn steady(told: &str) -> String {
    told.to_owned()
}

/// Fails the test with what `differs`.
pub fn fail_on(differs: Option<String>) {
    if let Some(differs) = differs {
        panic!("the next Core does not read what this test left:\n{differs}");
    }
}
