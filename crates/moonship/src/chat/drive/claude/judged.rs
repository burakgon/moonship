//! What automatic mode did not let run, and why (0.53). Claude Code has another
//! model judge what it does unasked there; what that turned down comes back as
//! the tool's result, in words for Claude with the reason among them. The
//! person reads the reason alone.

/// How long a reason may be, in letters.
const MOST: usize = 600;

/// Where the reason ends and what Claude is to do about it begins.
const THEN: [&str; 6] = [" If you have other tasks", " Don't try to do the same", " Don't issue", " That is not a judgment", " IMPORTANT:", " You *should not*"];

/// Why it did not run, where the result `said` is that automatic mode did not
/// let it.
pub(super) fn refused(said: &str) -> Option<String> {
    let why = |words: &str| Some(format!("Auto mode: {words}"));
    if let Some((_, rest)) = said.split_once("denied by the Claude Code auto mode classifier.") {
        let rest = rest.trim_start().strip_prefix("Reason:").unwrap_or_default().trim_end();
        let end = THEN.iter().filter_map(|then| rest.find(then)).chain(rest.find('\n')).min().unwrap_or(rest.len());
        let reason = rest[..end].trim();
        // "[Mass deletion] It would empty the folder."
        let reason = match reason.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
            Some((kind, more)) if more.trim().is_empty() => kind.to_owned(),
            Some((_, more)) => more.trim().to_owned(),
            None => reason.to_owned(),
        };
        return why(&if reason.is_empty() { "it was not allowed.".to_owned() } else { reason.chars().take(MOST).collect() });
    }
    if said.contains("auto mode's safety check gave no result") {
        return why("its safety check gave no result, so it was not run.");
    }
    if said.contains("auto mode flagged it, and a new message ended the turn") {
        return why("it had doubts, and the next message came before anybody settled it.");
    }
    if said.starts_with("This action hasn't run, because earlier actions were blocked or weren't approved.") {
        return why("earlier actions were not allowed, so this one was not tried.");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_automatic_mode_turned_down_says_why_in_a_sentence() {
        let says = |reason: &str| refused(&format!("Permission for this action was denied by the Claude Code auto mode classifier. Reason: {reason} If you have other tasks that don't depend on this action, continue working on those.")).unwrap();
        assert_eq!(says("[Mass Deletion] It would empty the folder of the backups."), "Auto mode: It would empty the folder of the backups.");
        assert_eq!(says("It writes to main."), "Auto mode: It writes to main.");
        assert_eq!(says("[Mass Deletion]"), "Auto mode: Mass Deletion");
        assert_eq!(says(""), "Auto mode: it was not allowed.");
        assert!(refused("Bash was not run: auto mode's safety check gave no result, and no person approved it in the check's place.").is_some());
        assert!(refused("The user doesn't want to proceed with this tool use.").is_none() && refused("Exit code 1").is_none());
    }
}
