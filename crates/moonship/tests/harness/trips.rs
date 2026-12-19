//! What a test build's chats write down each time a chat's loop turned for
//! nothing (`chat-guard.log` in a runtime folder, from `chat/host.rs`): a
//! test whose lab holds such a line fails at its end, with the lines.
use std::path::Path;

/// The lines under each of `folders`, and under the temporary folder the
/// harness gave the test whose own folder is `own`, wherever that is.
pub fn read(folders: &[&Path], own: &Path) -> String {
    let temporary = super::sealed::temporary(own);
    let mut left: Vec<_> = folders.iter().map(|folder| folder.to_path_buf()).collect();
    if !temporary.starts_with(own) {
        left.push(temporary);
    }
    let mut trips = String::new();
    while let Some(folder) = left.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                left.push(entry.path());
            } else if entry.file_name() == "chat-guard.log" {
                trips.push_str(&std::fs::read_to_string(entry.path()).unwrap_or_default());
            }
        }
    }
    trips
}

/// Fails the test with `trips`, or only tells them if it failed already.
pub fn fail_on(trips: &str) {
    if trips.is_empty() {
        return;
    }
    if std::thread::panicking() {
        eprintln!("a chat's loop turned for nothing in this test:\n{trips}");
    } else {
        panic!("a chat's loop turned for nothing in this test:\n{trips}");
    }
}
