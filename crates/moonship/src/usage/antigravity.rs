//! Antigravity tells its limits with a command of its own, `agy usage
//! --json`: a group of buckets for each family of models.

use super::{Kind, Problem, Run, Usage, Window};
use crate::chat::js::J;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const TITLE: &str = "Antigravity";

pub(super) fn read(mut command: Command, parent: &Path, limit: Duration) -> Result<Usage, Problem> {
    // Asked, not updated: an update would take this moment for itself.
    command.args(["usage", "--json"]).env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
    let mut run = Run::start(command, parent, false)?.most(super::ANSWER_MOST);
    let (out, code) = run.end(Instant::now() + limit).map_err(|stop| super::stopped(TITLE, stop, limit))?;
    answered(&out, code, &run.errors())
}

/// What it wrote, how it ended and the end of what it said on its errors.
fn answered(out: &str, code: Option<i32>, errors: &str) -> Result<Usage, Problem> {
    let errors = errors.to_lowercase();
    if code != Some(0) {
        // As 1.6.0 says it: "Please sign in to view account usage."
        return Err(if errors.contains("sign in") || errors.contains("signed in") || errors.contains("log in") {
            Problem::SignedOut
        } else if errors.contains("unexpected argument \"usage\"") || errors.contains("unknown command") {
            Problem::Unsupported
        } else {
            Problem::Failed(match code {
                Some(code) => format!("{TITLE} ended with exit {code}."),
                None => format!("{TITLE} was ended by a signal."),
            })
        });
    }
    let unread = || Problem::Failed(format!("{TITLE} told its usage in a way Moonship does not read."));
    let told = J::parse_agent(out.trim()).ok_or_else(unread)?;
    let data = told.get("command").and_then(|command| command.get("data")).or(told.get("data")).unwrap_or(&told);
    let groups = data.get("groups").filter(|groups| matches!(groups, J::Arr(_))).ok_or_else(unread)?;
    let mut windows = Vec::new();
    for group in groups.as_arr().iter().take(super::WINDOWS_MOST) {
        let scope = group.str("name").unwrap_or_default();
        for bucket in group.arr("buckets").iter().take(super::WINDOWS_MOST) {
            let Some(left) = bucket.num("remaining_fraction") else { continue };
            let Some(used) = super::percent(100.0 - 100.0 * left) else { continue };
            let words = [bucket.str("window"), bucket.str("id")];
            let kind = words.iter().flatten().map(|word| word.to_lowercase()).find_map(|word| match word.as_str() {
                "5h" => Some(Kind::FiveHours),
                "weekly" | "week" => Some(Kind::Week),
                "monthly" | "month" => Some(Kind::Month),
                _ if word.contains("5h") => Some(Kind::FiveHours),
                _ if word.contains("week") => Some(Kind::Week),
                _ if word.contains("month") => Some(Kind::Month),
                _ => None,
            });
            windows.push(Window { kind: kind.unwrap_or(Kind::Other), scope: scope.to_owned(), used, resets: super::seconds(bucket.get("reset_time")), binds: false });
        }
    }
    Ok(Usage { plan: String::new(), windows, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What 1.6.0 answered on 2026-12-18, in its shape.
    const TOLD: &str = r#"{"command":{"name":"usage","data":{"groups":[
        {"name":"Gemini Models","buckets":[
            {"id":"gemini-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.98,"reset_time":"2026-12-20T03:37:45Z"},
            {"id":"gemini-5h","name":"5 Hour Limit Remaining","window":"5h","remaining_fraction":1}]},
        {"name":"Claude and GPT models","buckets":[
            {"id":"third-party-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.99,"reset_time":"2026-12-21T10:00:00.5Z"}]}]}}}"#;

    #[test]
    fn each_bucket_is_a_window_of_its_groups_name() {
        let usage = answered(TOLD, Some(0), "").unwrap();
        assert_eq!(usage, Usage { plan: String::new(), windows: vec![
            Window { kind: Kind::Week, scope: "Gemini Models".into(), used: 2.0, resets: super::super::rfc3339("2026-12-20T03:37:45Z"), binds: false },
            Window { kind: Kind::FiveHours, scope: "Gemini Models".into(), used: 0.0, resets: None, binds: false },
            Window { kind: Kind::Week, scope: "Claude and GPT models".into(), used: 1.0, resets: super::super::rfc3339("2026-12-21T10:00:00Z"), binds: false },
        ], ..Default::default() });
        // 100 − 100·0.98 in floating point is not 2: it is written as 2.
        assert!(usage.json().contains(r#""used":2,"#), "{}", usage.json());
    }

    #[test]
    fn signed_out_an_old_version_and_junk_are_told_apart() {
        // As 1.6.0 said in a home without a login, with nothing on its output.
        let out = "Error: Please sign in to view account usage. Launch the CLI without arguments to sign in.\n";
        assert_eq!(answered("", Some(1), out), Err(Problem::SignedOut));
        let old = "Error: unexpected argument \"usage\".\nPrompts are read only from -p/--print";
        assert_eq!(answered("", Some(1), old), Err(Problem::Unsupported));
        assert_eq!(answered("", Some(2), "panic: something"), Err(Problem::Failed("Antigravity ended with exit 2.".into())));
        assert_eq!(answered("", None, ""), Err(Problem::Failed("Antigravity was ended by a signal.".into())));
        for junk in ["", "not json", "[1,2]", r#"{"command":{"data":{}}}"#, r#"{"command":{"data":{"groups":"many"}}}"#] {
            assert!(matches!(answered(junk, Some(0), ""), Err(Problem::Failed(_))), "{junk}");
        }
        // Groups without buckets, buckets without fractions, and unknown windows.
        let odd = r#"{"data":{"groups":[{"name":"A"},{"buckets":[{"remaining_fraction":null},{"remaining_fraction":0.25,"window":"daily","reset_time":"soon"},{"remaining_fraction":-1,"id":"x-monthly"}]}]}}"#;
        assert_eq!(answered(odd, Some(0), "").unwrap().windows, [
            Window { kind: Kind::Other, scope: String::new(), used: 75.0, resets: None, binds: false },
            Window { kind: Kind::Month, scope: String::new(), used: 100.0, resets: None, binds: false },
        ]);
        assert_eq!(answered(r#"{"groups":[]}"#, Some(0), ""), Ok(Usage::default()));
    }
}
