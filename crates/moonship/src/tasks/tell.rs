//! What a run tells the person: a notification where it asks or went
//! wrong, and its conversation marked Done where it ended with nothing to
//! say, through the bell's `crate::notifications` and the list's
//! `crate::rows`. Each is asked of this computer's Moonship as a request,
//! as a program would: the clock is a thread of the Core and a run a
//! process of its own, so neither waits on the Core's loop.

/// Posts a notification of the Tasks kind, kept once by `key`.
pub fn notify(title: &str, body: &str, terminal: u32, key: &str) {
    let new = crate::notifications::New::new(crate::notifications::Kind::Tasks, title).body(body).terminal(terminal).key(format!("task:{key}"));
    let _ = crate::cli::ask_running(&crate::notifications::request(&new));
}

/// Marks the conversation in Terminal `terminal` Done, as a quiet run ends.
pub fn done(terminal: u32) {
    if terminal == 0 {
        return;
    }
    let _ = crate::cli::ask_running(&crate::rows::done(&crate::rows::Row::Terminal(terminal), crate::rows::Why::Task));
}
