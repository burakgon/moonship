//! What a run tells the person: a notification where it asks or went
//! wrong, and its conversation marked Done where it ended with nothing to
//! say. Both are the `sidebar` part's, through its `crate::notifications`
//! and `crate::rows`; until the two parts are joined they do nothing here,
//! and the page's history is where a run's end shows.

/// Posts a notification of the Tasks kind, kept once by `key`.
pub fn notify(title: &str, body: &str, terminal: u32, key: &str) {
    // Joined: let new = crate::notifications::New::new(crate::notifications::Kind::Tasks, title)
    //     .body(body).terminal(terminal).key(format!("task:{key}"));
    // let _ = crate::cli::ask_running(&crate::notifications::request(&new));
    let _ = (title, body, terminal, key);
}

/// Marks the conversation in Terminal `terminal` Done, as a quiet run ends.
pub fn done(terminal: u32) {
    // Joined: let _ = crate::cli::ask_running(&crate::rows::done(&crate::rows::Row::Terminal(terminal), crate::rows::Why::Task));
    let _ = terminal;
}
