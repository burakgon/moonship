//! A deletion Claude Code cannot check. With everything allowed, and in Auto,
//! it still asks a person whether to run a command that may remove more than
//! it should, such as `rm -rf "$DIR"/*`, and in its own terminal says no by
//! itself after two minutes without an answer. Where the settings say so
//! (`unchecked-deletions = refuse`) it is refused at once, with words that let
//! Claude go on with the rest and tell the person what it left.
//!
//! A chat does it as the question comes (`asking.rs`). For Claude Code's own
//! terminal Moonship's mod asks `moonship hook unchecked` before anything is
//! asked there. What a rule or a hook of the person's wants them asked about
//! is asked as before. The third way, that it deletes without asking, is the
//! person's own variable in Claude Code alone and is never set here.
//!
//! What Claude is told, and by which of its words the question is known, are
//! those of T3 Code's Claude adapter, under the MIT License: see
//! LICENSE-T3CODE.

use crate::chat::js::J;

/// What Claude is told begins with this, and by it a step is known that was
/// refused so.
const DENIED: &str = "Claude Code's removal safety check denied this command; the user did not reject it.";

/// The same to the person, on the step.
pub(in crate::chat::drive) const WHY: &str = "Claude Code could not check what this would delete, so it was refused, as your settings say.";

/// The modes in which nobody is asked before a command runs. In the others
/// this is one question of many.
const UNASKED: [&str; 2] = ["bypassPermissions", "auto"];

/// Whether Claude Code asks for `reason` because it could not check what a
/// command removes: `Dangerous rm operation on …` to a program that answers
/// for the person, `Dangerous rm operation detected …` to a mod.
fn could_not_check(reason: &str) -> bool {
    let reason = reason.to_ascii_lowercase();
    let begins = |word: &str| reason.strip_prefix(word).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
    begins("dangerous rm")
        || begins("dangerous rmdir")
        || reason.contains("dangerous removal")
        || matches!(reason.as_str(), "this shell -c script runs rm and could not be checked" | "a permission rule denies a command in this shell -c script")
}

/// What Claude is told in place of an answer, where `reason` is one of these
/// and Claude Code is in `mode`.
fn refusal(mode: &str, reason: &str) -> Option<String> {
    let reason = crate::chat::printed::words(reason);
    let reason = reason.trim();
    (UNASKED.contains(&mode) && could_not_check(reason)).then(|| {
        format!(
            "{DENIED} The command did not run. Do not bypass the check by splitting the removal, putting it in a script, or using another tool or shell. If the warning below supplies a safe rewrite, use it and let the same check evaluate it. Otherwise continue the rest of the task without the removal and tell the user what you needed to delete and why. Warning: {reason}"
        )
    })
}

/// The same for the `request` of a chat's Claude Code, but for one that a
/// rule or a hook of the person's wants them asked about.
pub(super) fn refuses(mode: &str, request: &J) -> Option<String> {
    let theirs = request.get("matched_ask_rule").is_some_and(|rule| *rule != J::Null) || request.flag("hook_asked") || matches!(request.str("decision_reason_type"), Some("hook" | "rule"));
    // A mod that asks suggests no rule, not even none.
    let of_a_mod = request.get("permission_suggestions").is_none();
    if theirs || of_a_mod || !matches!(request.str("tool_name"), Some("Bash" | "Monitor")) {
        return None;
    }
    refusal(mode, request.str("decision_reason").unwrap_or_default())
}

/// Whether what came of a tool call is that it was refused so.
pub(super) fn was_refused(result: &str) -> bool {
    result.starts_with(DENIED)
}

/// `moonship hook unchecked MODE REASON`, asked by the mod: prints what Claude
/// is told where it is to be refused, and nothing else.
pub fn hook(args: &[&str]) {
    if let [mode, reason] = args
        && crate::settings::current().refuses_unchecked
        && let Some(words) = refusal(mode, reason)
    {
        println!("{words}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Claude Code 2.1.358 said in the lab on 28 December 2026 to a mod,
    /// whole but for the folders: about removals it cannot check, and about
    /// commands it asks for otherwise.
    const UNCHECKED: [&str; 5] = [
        "Dangerous rm operation detected in `rm -rf \"$DIR\"/*`. The target '\"$DIR\"/*' is a shell variable expansion: when $DIR is unset or empty it becomes `/`, `/*` or a top-level path. This requires explicit approval and cannot be auto-allowed by permission rules.\n\nThis check does not fire on a target that cannot expand to the filesystem root: rewrite it as `\"${DIR:?}\"/*`, which makes the shell stop with an error instead of running rm when $DIR is unset or empty, or use a literal absolute path.",
        "Dangerous rm operation detected: '/home/lab'\n\nThis command would remove a critical system directory. This requires explicit approval and cannot be auto-allowed by permission rules.",
        "Dangerous rmdir operation detected in `rmdir \"$DIR\"/*`. The target '\"$DIR\"/*' is a shell variable expansion: when $DIR is unset or empty it becomes `/`, `/*` or a top-level path.",
        "Dangerous rm operation detected: the target is the output of a command substitution (`$(...)` or backticks) and cannot be checked before the command runs. This requires explicit approval and cannot be auto-allowed by permission rules.\n\nRun the substitution on its own first, then remove the literal paths it prints.",
        "Claude Code can't be sure it read this command the way the shell will, so it can't rule out a dangerous removal. Read the command, and don't go ahead if you can't tell what it does.",
    ];
    const OTHERS: [&str; 7] = [
        "",
        "This command requires approval",
        "A variable in this command can't be checked before it runs",
        "rm in '/home/lab/orbit/gone' needs approval. The path is inside the working directories for this session ('/home/lab/orbit'), and Claude Code asks before a shell command deletes files there.",
        "find with '-exec' can run commands or change or delete files, so a general rule for find doesn't cover it",
        "Suspicious rm operation on critical path: /",
        "Dangerous rmall is what this is called",
    ];

    #[test]
    fn only_what_could_not_be_checked_is_refused_and_only_where_nobody_is_asked() {
        for reason in UNCHECKED {
            for mode in UNASKED {
                let words = refusal(mode, reason).unwrap_or_else(|| panic!("{mode}: {reason}"));
                assert!(was_refused(&words) && words.ends_with(&format!(" Warning: {reason}")), "{words}");
            }
            for mode in ["default", "acceptEdits", "plan", "dontAsk", ""] {
                assert_eq!(refusal(mode, reason), None, "{mode}");
            }
        }
        for reason in OTHERS {
            assert_eq!(refusal("bypassPermissions", reason), None, "{reason}");
        }
        // Without a terminal's signs, as anything printed there may have.
        assert!(refusal("auto", "\u{1b}[33mDangerous rm on a path built from a variable\u{1b}[0m ").unwrap().ends_with("Warning: Dangerous rm on a path built from a variable"));
        assert!(!was_refused("The user declined this tool call."));
    }
}
