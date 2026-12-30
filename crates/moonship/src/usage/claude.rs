//! Claude Code tells its limits in answer to the control request `get_usage`,
//! which costs no message: its own program is started without settings or
//! servers of the person's, saves no session, is asked, and leaves.

use super::{Kind, Problem, Run, Usage, Window};
use crate::chat::js::J;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const TITLE: &str = "Claude Code";

/// How the account is signed in, as `initialize` tells it: these four
/// words, and nothing else of what it tells (the address and organisation
/// are there too).
#[derive(Debug, Default)]
struct Account {
    token: Option<String>,
    key: Option<String>,
    provider: Option<String>,
    plan: Option<String>,
}

impl Account {
    fn of(answer: &J) -> Account {
        let account = answer.get("response").and_then(|response| response.get("account"));
        let word = |name: &str| account.and_then(|account| account.str(name)).map(str::to_owned);
        Account { token: word("tokenSource"), key: word("apiKeySource"), provider: word("apiProvider"), plan: word("subscriptionType") }
    }

    /// Signed in neither to a plan nor with a key nor through a cloud: a
    /// signed-out Claude Code answers `get_usage` as one with a key does,
    /// without a plan or limits (tried on 2.1.352).
    fn out(&self) -> bool {
        self.token.as_deref().is_none_or(|token| token == "none") && self.key.is_none() && self.plan.is_none() && self.provider.as_deref().is_none_or(|provider| provider == "firstParty")
    }
}

/// Who is signed in, as `initialize` tells it: the account's address, and
/// nothing else of it.
fn address(answer: &J) -> String {
    answer.get("response").and_then(|response| response.get("account")).and_then(|account| account.str("email")).filter(|email| email.contains('@')).unwrap_or_default().to_owned()
}

pub(super) fn read(mut command: Command, parent: &Path, limit: Duration, who: &mut String, version: &mut String) -> Result<Usage, Problem> {
    command.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--no-session-persistence", "--setting-sources", "", "--strict-mcp-config"]);
    let mut run = Run::start(command, parent, true)?.most(super::ANSWER_MOST);
    let until = Instant::now() + limit;
    let ask = |id: &str, request: J| J::obj().with("type", "control_request").with("request_id", id).with("request", request).text();
    run.say(&ask("init", J::obj().with("subtype", "initialize").with("hooks", J::Null)));
    // Without what it makes of the week's conversations: it reads every
    // record of the account for that, half a minute where there are 25 GB
    // (2.1.358), and the limits wait for it. One that does not know the word
    // passes over it.
    run.say(&ask("usage", J::obj().with("subtype", "get_usage").with("skip_behaviors", true)));
    let mut account = Account::default();
    loop {
        let line = match run.line(until) {
            Ok(line) => line,
            // One older than its flags says so, and exits.
            Err(super::Stop::Ended) if run.errors().contains("unknown option") => return Err(Problem::Unsupported),
            Err(stop) => return Err(super::stopped(TITLE, stop, limit)),
        };
        let Some(message) = J::parse_agent(&line) else { continue };
        if message.str("type") != Some("control_response") {
            continue;
        }
        let answer = message.get("response").cloned().unwrap_or_default();
        match answer.str("request_id") {
            Some("init") => {
                account = Account::of(&answer);
                *who = address(&answer);
                *version = answer.get("response").and_then(|response| response.str("claude_code_version")).unwrap_or_default().to_owned();
            }
            Some("usage") => return answered(&answer, &account),
            _ => {}
        }
    }
}

/// What the answer to `get_usage` says, with how the account is signed in.
fn answered(answer: &J, account: &Account) -> Result<Usage, Problem> {
    if answer.str("subtype") == Some("error") {
        let error = answer.str("error").unwrap_or_default().to_lowercase();
        return Err(if error.contains("not logged in") || error.contains("/login") { Problem::SignedOut } else { Problem::Unsupported });
    }
    let usage = answer.get("response").cloned().unwrap_or_default();
    let plan = usage.str("subscription_type").or(account.plan.as_deref()).map(super::plan).unwrap_or_default();
    match usage.get("rate_limits").filter(|limits| matches!(limits, J::Obj(_))) {
        Some(limits) => {
            // What was bought beyond the plan, and banked resets, where it
            // tells them (AI Usage reads the same from the same answer).
            let extra = limits.get("extra_usage").or_else(|| usage.get("extra_usage")).and_then(super::Extra::of_claude);
            let banked = limits.get("cedar_ember").or_else(|| usage.get("cedar_ember")).and_then(grants);
            Ok(Usage { plan, windows: windows(limits), extra, credits: None, banked })
        }
        None if usage.flag("rate_limits_available") => Err(Problem::Failed(format!("{TITLE} did not get its limits."))),
        None if plan.is_empty() && account.out() => Err(Problem::SignedOut),
        // A key or a cloud: no plan, so no windows.
        None => Ok(Usage { plan, ..Usage::default() }),
    }
}

/// The windows of `rate_limits`: its list, as Claude Code's own `/usage`
/// draws it, else the two it always had.
fn windows(limits: &J) -> Vec<Window> {
    let listed = limits.arr("limits");
    if !listed.is_empty() {
        return listed
            .iter()
            .take(super::WINDOWS_MOST)
            .filter_map(|limit| {
                let used = super::percent(limit.num("percent").or_else(|| limit.num("percent_precise"))?)?;
                let scope = limit.get("scope").and_then(|scope| scope.get("model").and_then(|model| model.str("display_name")).or_else(|| scope.str("display_name")));
                Some(Window { kind: kind(&[limit.str("group"), limit.str("kind")]), scope: scope.unwrap_or_default().to_owned(), used, resets: super::seconds(limit.get("resets_at")), binds: limit.flag("is_active") })
            })
            .collect();
    }
    let window = |window: Option<&J>, kind: Kind, scope: &str| {
        let window = window?;
        Some(Window { kind, scope: scope.to_owned(), used: super::percent(window.num("utilization")?)?, resets: super::seconds(window.get("resets_at")), binds: false })
    };
    let mut windows: Vec<Window> = [window(limits.get("five_hour"), Kind::FiveHours, ""), window(limits.get("seven_day"), Kind::Week, "")].into_iter().flatten().collect();
    for scoped in limits.arr("model_scoped").iter().take(super::WINDOWS_MOST) {
        windows.extend(window(Some(scoped), Kind::Week, scoped.str("display_name").unwrap_or_default()));
    }
    windows
}

/// Claude Code's banked resets (`cedar_ember`), as AI Usage reads them:
/// none where the block is not there, malformed, or withheld from this
/// client, so that what is not known is never told as none.
fn grants(block: &J) -> Option<super::Banked> {
    let reason = block.str("ineligible_reason");
    if !block.flag("eligible") && matches!(reason, Some("surface" | "cli_version")) {
        return None;
    }
    let Some(J::Arr(rows)) = block.get("grants") else {
        return (reason == Some("no_grant")).then(super::Banked::default);
    };
    let now = super::now();
    let mut banked = super::Banked::default();
    // Every number bounded before it counts or sizes anything: a count
    // past the bound is not told, and no more ends are kept than the bound.
    for row in rows.iter().take(super::ENDS_MOST) {
        row.str("id")?;
        let left = row.num("resets_left").filter(|n| n.is_finite() && *n <= f64::from(super::COUNT_MOST))?.max(0.0) as u32;
        let ends = super::seconds(row.get("ends_at"));
        if left == 0 || ends.is_some_and(|at| at <= now) {
            continue;
        }
        banked.count = banked.count.saturating_add(left).min(super::COUNT_MOST);
        let room = super::ENDS_MOST.saturating_sub(banked.ends.len());
        banked.ends.extend(ends.into_iter().flat_map(|at| std::iter::repeat_n(at, (left as usize).min(room))));
    }
    banked.ends.sort_unstable();
    Some(banked)
}

/// The kind a limit's words name, the first that names one: "weekly",
/// "five_hour", "session", "monthly".
fn kind(words: &[Option<&str>]) -> Kind {
    for word in words.iter().flatten().map(|word| word.to_lowercase()) {
        if word.contains("five_hour") || word.contains("5h") || word.contains("session") {
            return Kind::FiveHours;
        }
        if word.contains("week") || word.contains("seven_day") {
            return Kind::Week;
        }
        if word.contains("month") {
            return Kind::Month;
        }
    }
    Kind::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `get_usage` answered on 2026-12-18, in its shape and with the
    /// numbers usage.md has.
    const MAX: &str = r#"{"subtype":"success","request_id":"usage","response":{"session":{"total_cost_usd":0,"model_usage":{}},"subscription_type":"max","rate_limits_available":true,
        "rate_limits":{"five_hour":null,"seven_day":{"utilization":76,"utilization_precise":75.3,"resets_at":"2026-12-18T21:00:00+00:00"},
        "limits":[{"kind":"weekly_all","group":"weekly","percent":76,"percent_precise":75.3,"severity":"warning","resets_at":"2026-12-18T21:00:00+00:00","scope":null,"is_active":true,"scope_key":"all"},
                  {"kind":"weekly_scoped","group":"weekly","percent":86,"percent_precise":85.9,"severity":"warning","resets_at":"2026-12-18T21:00:00+00:00","scope":{"model":{"display_name":"Fable"}},"is_active":false,"scope_key":"m"}],
        "meter":{"show_from":70,"warning":75,"critical":90},"extra_usage":{"is_enabled":false},"spend":{}}}}"#;

    fn signed_in() -> Account {
        Account { token: Some("claude.ai".into()), key: None, provider: Some("firstParty".into()), plan: Some("max".into()) }
    }

    fn answer(text: &str, account: &Account) -> Result<Usage, Problem> {
        answered(&J::parse(text).unwrap(), account)
    }

    #[test]
    fn the_list_of_limits_gives_each_window_with_its_scope_its_reset_and_the_one_that_binds() {
        let usage = answer(MAX, &signed_in()).unwrap();
        assert_eq!(usage.plan, "Max");
        let at = super::super::rfc3339("2026-12-18T21:00:00Z");
        assert_eq!(usage.windows, [
            Window { kind: Kind::Week, scope: String::new(), used: 76.0, resets: at, binds: true },
            Window { kind: Kind::Week, scope: "Fable".into(), used: 86.0, resets: at, binds: false },
        ]);
        assert_eq!(usage.tightest(), usage.windows.first());
    }

    #[test]
    fn the_window_of_a_model_binds_when_claude_code_says_so() {
        // As it said later that day: the model's week is the one it marks.
        let text = MAX.replace(r#""is_active":true"#, r#""is_active":"was""#).replace(r#""is_active":false"#, r#""is_active":true"#);
        let usage = answer(&text, &signed_in()).unwrap();
        assert_eq!(usage.tightest().map(|window| (window.scope.as_str(), window.used, window.binds)), Some(("Fable", 86.0, true)));
        assert_eq!(super::super::line(&usage, 1_797_595_200, 0), "Max  Fable week 14% left, resets 21:00  ·  week 24% left");
    }

    #[test]
    fn without_a_list_the_two_windows_and_those_of_a_model_are_read() {
        let text = r#"{"subtype":"success","request_id":"usage","response":{"subscription_type":"pro","rate_limits_available":true,"rate_limits":{
            "five_hour":{"utilization":12.5,"resets_at":"2026-12-18T16:00:00Z"},"seven_day":{"utilization":40,"resets_at":null},
            "model_scoped":[{"display_name":"Fable","utilization":55,"resets_at":"2026-12-20T00:00:00+03:00"},{"display_name":"Odd","utilization":null}]}}}"#;
        let usage = answer(text, &signed_in()).unwrap();
        assert_eq!(usage.plan, "Pro");
        assert_eq!(usage.windows, [
            Window { kind: Kind::FiveHours, scope: String::new(), used: 12.5, resets: super::super::rfc3339("2026-12-18T16:00:00Z"), binds: false },
            Window { kind: Kind::Week, scope: String::new(), used: 40.0, resets: None, binds: false },
            Window { kind: Kind::Week, scope: "Fable".into(), used: 55.0, resets: super::super::rfc3339("2026-12-19T21:00:00Z"), binds: false },
        ]);
        // The one with least left, none binding.
        assert_eq!(usage.tightest().map(|window| window.used), Some(55.0));
    }

    #[test]
    fn odd_limits_are_kept_as_well_as_they_can_be_read() {
        let text = r#"{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits":{"limits":[
            {"kind":"session","percent":101},
            {"kind":"something_new","group":"monthly","percent_precise":3.14159},
            {"kind":"another","group":null,"percent":5,"resets_at":1797627600},
            {"kind":"weekly_all","percent":"many"},
            {"kind":"weekly_all","percent":null},
            null, 7, "text"]}}}"#;
        let usage = answer(text, &signed_in()).unwrap();
        assert_eq!(usage.windows, [
            Window { kind: Kind::FiveHours, scope: String::new(), used: 100.0, resets: None, binds: false },
            Window { kind: Kind::Month, scope: String::new(), used: 3.1, resets: None, binds: false },
            Window { kind: Kind::Other, scope: String::new(), used: 5.0, resets: Some(1_797_627_600), binds: false },
        ]);
    }

    #[test]
    fn signed_out_a_key_a_cloud_and_a_refusal_are_told_apart() {
        // As 2.1.352 answered in a home without a login, and with a key.
        let none = r#"{"subtype":"success","request_id":"usage","response":{"session":{"total_cost_usd":0},"subscription_type":null,"rate_limits_available":false,"rate_limits":null,"behaviors":null}}"#;
        let out = Account::of(&J::parse(r#"{"response":{"account":{"tokenSource":"none","apiProvider":"firstParty"}}}"#).unwrap());
        assert_eq!(answer(none, &out), Err(Problem::SignedOut));
        let key = Account::of(&J::parse(r#"{"response":{"account":{"tokenSource":"none","apiKeySource":"ANTHROPIC_API_KEY","apiProvider":"firstParty"}}}"#).unwrap());
        assert_eq!(answer(none, &key), Ok(Usage::default()));
        let cloud = Account::of(&J::parse(r#"{"response":{"account":{"apiProvider":"bedrock"}}}"#).unwrap());
        assert_eq!(answer(none, &cloud), Ok(Usage::default()));
        // No answer to `initialize` at all: nothing says it is signed in.
        assert_eq!(answer(none, &Account::default()), Err(Problem::SignedOut));
        // Signed in, the plan without its limits: they did not come.
        let lost = r#"{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits_available":true,"rate_limits":null}}"#;
        assert!(matches!(answer(lost, &signed_in()), Err(Problem::Failed(_))));
        // The plan and no windows at all.
        let bare = r#"{"subtype":"success","request_id":"usage","response":{"subscription_type":"team","rate_limits":{"five_hour":null,"seven_day":null,"limits":[]}}}"#;
        assert_eq!(answer(bare, &signed_in()), Ok(Usage { plan: "Team".into(), windows: Vec::new(), ..Default::default() }));
        // A version that knows no such request, or refuses it here.
        let refused = r#"{"subtype":"error","request_id":"usage","error":"get_usage is not supported in this context"}"#;
        assert_eq!(answer(refused, &signed_in()), Err(Problem::Unsupported));
        let unknown = r#"{"subtype":"error","request_id":"usage","error":"Unsupported control request subtype: get_usage"}"#;
        assert_eq!(answer(unknown, &signed_in()), Err(Problem::Unsupported));
        let login = r#"{"subtype":"error","request_id":"usage","error":"Not logged in · Please run /login"}"#;
        assert_eq!(answer(login, &out), Err(Problem::SignedOut));
        // Nulls and wrong kinds everywhere.
        for odd in [r#"{"subtype":"success"}"#, r#"{"subtype":"success","response":null}"#, r#"{"subtype":"success","response":{"rate_limits":[1,2]}}"#, r#"{}"#] {
            assert_eq!(answer(odd, &out), Err(Problem::SignedOut), "{odd}");
            assert_eq!(answer(odd, &signed_in()), Ok(Usage { plan: "Max".into(), windows: Vec::new(), ..Default::default() }), "{odd}");
        }
    }

    #[test]
    fn of_the_account_only_how_it_is_signed_in_is_kept() {
        let init = r#"{"subtype":"success","request_id":"init","response":{"account":{"email":"someone@example.com","organization":"Example Org","subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"},"models":[]}}"#;
        let account = Account::of(&J::parse(init).unwrap());
        let kept = format!("{account:?}");
        assert!(!kept.contains("example") && !kept.contains("Example"), "{kept}");
        assert_eq!(account.plan.as_deref(), Some("max"));
        assert!(!account.out());
    }

    #[test]
    fn a_huge_answer_is_read_to_its_bound() {
        let many = (0..20_000).map(|n| format!(r#"{{"kind":"weekly_scoped","group":"weekly","percent":{},"scope":{{"model":{{"display_name":"M{n}"}}}}}}"#, n % 101)).collect::<Vec<_>>().join(",");
        let text = format!(r#"{{"subtype":"success","request_id":"usage","response":{{"subscription_type":"max","rate_limits":{{"limits":[{many}]}}}}}}"#);
        let usage = answer(&text, &signed_in()).unwrap();
        // Its first windows alone: never more than a plan has (0.31).
        assert_eq!(usage.windows.len(), super::super::WINDOWS_MOST);
        assert_eq!(usage.tightest().map(|window| window.scope.as_str()), Some("M31"));
    }

    #[test]
    fn a_count_of_banked_resets_past_its_bound_is_not_told_and_never_sizes_a_list() {
        let block = |left: &str| J::parse(&format!(r#"{{"eligible":true,"grants":[{{"id":"g","resets_left":{left},"ends_at":"2099-01-01T00:00:00Z"}}]}}"#)).unwrap();
        // 2^62: not told, nothing made of it.
        assert_eq!(grants(&block("4611686018427387904")), None);
        assert_eq!(grants(&block("1e300")), None);
        // Within the count's bound, no more ends than theirs.
        let many = grants(&block("5000")).unwrap();
        assert_eq!((many.count, many.ends.len()), (5000, super::super::ENDS_MOST));
        let few = grants(&block("3")).unwrap();
        assert_eq!((few.count, few.ends.len()), (3, 3));
    }
}
