//! Codex tells its limits in answer to `account/rateLimits/read` on its
//! server: the one a person's Codex shares (from 0.156), asked as one more
//! client where it runs, else one of its own on stdio for this alone. The
//! shared one is never started here: it would stay.

use super::{Kind, Problem, Run, Usage, Window};
use crate::chat::Socket;
use crate::chat::js::J;
use std::collections::VecDeque;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const TITLE: &str = "Codex";

/// A server of Codex's, as Moonship speaks with it: JSON-RPC, a message at a
/// time.
pub(crate) enum Server {
    /// The one a person's Codex shares, on its socket, what it said that is
    /// not read yet, and how much of that there may be.
    Shared(Socket, VecDeque<String>, usize),
    /// One of its own, on stdio.
    Own(Run),
}

impl Server {
    /// The one that shares the home of `command`, a Codex, where that runs,
    /// else one that `command` starts in a folder made in `parent`: greeted.
    /// It may say `most` bytes: a server of its own in all, the shared one at
    /// a time.
    pub(crate) fn open(mut command: Command, parent: &Path, most: usize, until: Instant, limit: Duration) -> Result<Server, Problem> {
        let shared = crate::codex::home_of(&command).and_then(|home| crate::codex::socket(&home.join(crate::codex::SOCKET)));
        // A socket that no server holds any more is as none.
        let mut server = match shared.and_then(|path| Socket::connect(&path).ok()) {
            Some(socket) => Server::Shared(socket, VecDeque::new(), most),
            None => {
                command.arg("app-server");
                Server::Own(Run::start(command, parent, true)?.most(most))
            }
        };
        let info = J::obj().with("name", "moonship").with("title", "Moonship").with("version", env!("CARGO_PKG_VERSION"));
        let hello = J::obj().with("clientInfo", info).with("capabilities", J::obj().with("experimentalApi", true));
        if server.ask(1, "initialize", Some(hello), until, limit)?.is_err() {
            return Err(Problem::Failed(format!("{TITLE}'s server did not take Moonship as a client.")));
        }
        server.say(&J::obj().with("method", "initialized"));
        Ok(server)
    }

    /// The process of one of its own.
    pub(crate) fn program(&self) -> Option<crate::sys::Pid> {
        match self {
            Server::Shared(..) => None,
            Server::Own(run) => Some(run.pid()),
        }
    }

    fn say(&mut self, message: &J) {
        match self {
            Server::Shared(socket, ..) => {
                socket.say(&message.text());
            }
            Server::Own(run) => {
                run.say(&message.text());
            }
        }
    }

    /// The next message it says; none where it says none until `until`.
    pub(crate) fn heard(&mut self, until: Instant, limit: Duration) -> Result<Option<J>, Problem> {
        loop {
            let line = match self {
                Server::Shared(socket, heard, most) => {
                    // As much as from a server of its own, at most.
                    if socket.held() > *most || heard.iter().map(String::len).sum::<usize>() > *most {
                        return Err(super::stopped(TITLE, super::Stop::Much, limit));
                    }
                    if heard.is_empty() {
                        if socket.gone() {
                            return Err(Problem::Failed(format!("{TITLE}'s server went away before it answered.")));
                        }
                        // Waits a moment for something to read.
                        let mut lines = socket.whole();
                        if lines.is_empty() {
                            lines = socket.read();
                        }
                        heard.extend(lines);
                    }
                    match heard.pop_front() {
                        Some(line) => line,
                        None if Instant::now() >= until => return Ok(None),
                        None => continue,
                    }
                }
                Server::Own(run) => match run.line(until) {
                    Ok(line) => line,
                    Err(super::Stop::Late) => return Ok(None),
                    // One older than its server knows no such command.
                    Err(super::Stop::Ended) if run.errors().contains("unrecognized subcommand") => return Err(Problem::Unsupported),
                    Err(stop) => return Err(super::stopped(TITLE, stop, limit)),
                },
            };
            if let Some(message) = J::parse_agent(&line) {
                return Ok(Some(message));
            }
        }
    }

    /// The next message it says, until `until`.
    fn next(&mut self, until: Instant, limit: Duration) -> Result<J, Problem> {
        self.heard(until, limit)?.ok_or_else(|| super::stopped(TITLE, super::Stop::Late, limit))
    }

    /// Asks, and waits for the answer: its result, or its error.
    pub(crate) fn ask(&mut self, id: u64, method: &str, params: Option<J>, until: Instant, limit: Duration) -> Result<Result<J, J>, Problem> {
        self.ask_keeping(id, method, params, until, limit, None)
    }

    /// The same, keeping the result of the request `also` asked before it
    /// where it comes first: never waited for.
    fn ask_keeping(&mut self, id: u64, method: &str, params: Option<J>, until: Instant, limit: Duration, mut also: Option<(u64, &mut Option<J>)>) -> Result<Result<J, J>, Problem> {
        let mut request = J::obj().with("id", id).with("method", method);
        if let Some(params) = params {
            request.set("params", params);
        }
        self.say(&request);
        loop {
            let message = self.next(until, limit)?;
            if let Some((other, kept)) = also.as_mut()
                && message.get("method").is_none()
                && message.num("id") == Some(*other as f64)
            {
                **kept = message.get("result").cloned();
                continue;
            }
            if message.get("method").is_none() && message.num("id") == Some(id as f64) {
                return Ok(match message.get("error") {
                    Some(error) => Err(error.clone()),
                    None => Ok(message.get("result").cloned().unwrap_or_default()),
                });
            }
        }
    }
}

pub(super) fn read(command: Command, parent: &Path, limit: Duration, who: &mut String) -> Result<Usage, Problem> {
    let until = Instant::now() + limit;
    let mut server = Server::open(command, parent, super::ANSWER_MOST, until, limit)?;
    // Who is signed in, as its server tells it, without a refresh: asked
    // first, and kept only where it answers before the limits.
    server.say(&J::obj().with("id", 4u64).with("method", "account/read").with("params", J::obj().with("refreshToken", false)));
    let mut account = None;
    let error = match server.ask_keeping(2, "account/rateLimits/read", None, until, limit, Some((4, &mut account)))? {
        Ok(limits) => {
            *who = address(account.as_ref());
            return Ok(usage(&limits));
        }
        Err(error) => error,
    };
    // A version without the request (as 0.178 says of one it does not know).
    if error.str("message").is_some_and(|message| message.contains("unknown variant")) || error.num("code") == Some(-32601.0) {
        return Err(Problem::Unsupported);
    }
    // What the server knows of the sign-in, without its token.
    let auth = server.ask(3, "getAuthStatus", Some(J::obj().with("includeToken", false).with("refreshToken", false)), until, limit)?.unwrap_or_default();
    match auth.str("authMethod") {
        None if auth.flag("requiresOpenaiAuth") => Err(Problem::SignedOut),
        // A key, or a provider that needs no sign-in to OpenAI, has no plan,
        // so no windows (with a key 0.178 says "chatgpt authentication
        // required to read rate limits").
        None | Some("apikey" | "apiKey") => Ok(Usage::default()),
        _ => Err(Problem::Failed(format!("{TITLE} did not tell its limits (error {}).", error.num("code").unwrap_or_default()))),
    }
}

/// The address of the ChatGPT account `account/read` answered, where it
/// tells one.
fn address(answer: Option<&J>) -> String {
    let account = answer.and_then(|answer| answer.get("account")).filter(|account| account.str("type") == Some("chatgpt"));
    account.and_then(|account| account.str("email")).filter(|email| email.contains('@')).unwrap_or_default().to_owned()
}

/// The plan and the windows of what `account/rateLimits/read` answered.
fn usage(limits: &J) -> Usage {
    let by_id = limits.get("rateLimitsByLimitId").map(J::members).unwrap_or_default();
    // Codex's own first: the one its program shows.
    let main = by_id.iter().find(|(id, _)| id == "codex").map(|(_, limit)| limit).or(limits.get("rateLimits")).filter(|limit| matches!(limit, J::Obj(_)));
    let Some(main) = main else { return Usage::default() };
    let mut windows = of(main, "");
    for (id, limit) in by_id.iter().filter(|(id, _)| id != "codex").take(super::WINDOWS_MOST) {
        windows.extend(of(limit, limit.str("limitName").unwrap_or(id)));
    }
    // Credits, where it has them and they are counted; banked resets, as
    // the same answer tells them (Codex 0.178 has `rateLimitResetCredits`).
    let credits = limits.get("rateLimits").and_then(|limit| limit.get("credits")).or(main.get("credits")).filter(|credits| credits.flag("hasCredits") && !credits.flag("unlimited")).and_then(|credits| {
        let balance = credits.get("balance")?;
        balance.as_num().or_else(|| balance.as_str()?.trim().parse::<f64>().ok()).filter(|n| n.is_finite() && *n >= 0.0)
    });
    let banked = limits.get("rateLimitResetCredits").and_then(reset_credits);
    Usage { plan: super::plan(main.str("planType").unwrap_or_default()), windows, extra: None, credits, banked }
}

/// Codex's banked resets: how many it says are there, and when those still
/// to use end, as AI Usage reads them (a list that disagrees with the count
/// gives no ends).
fn reset_credits(block: &J) -> Option<super::Banked> {
    let count = block.num("availableCount").filter(|n| n.is_finite() && *n >= 0.0 && *n <= f64::from(super::COUNT_MOST))? as u32;
    let now = super::now();
    // A list longer than the bound gives no ends: it cannot agree.
    let listed: Vec<&J> = block.arr("credits").iter().take(super::ENDS_MOST + 1).filter(|credit| credit.str("status").is_none_or(|status| status == "available")).collect();
    let mut ends: Vec<u64> = listed.iter().filter_map(|credit| super::seconds(credit.get("expiresAt").or_else(|| credit.get("expires_at")))).filter(|&at| at > now).collect();
    if listed.len() as u32 != count {
        ends.clear();
    }
    ends.sort_unstable();
    Some(super::Banked { count, ends })
}

/// Of an `account/rateLimits/updated`, whether Codex's own plan is used
/// up: `{"until": ms, "span": ms}` with the latest reset of its windows at
/// 100% and how long that window lasts, `{}` where none tells one; none
/// while something is left.
pub fn used_up(params: &J) -> Option<J> {
    let usage = usage(params);
    let full: Vec<&Window> = usage.windows.iter().filter(|window| window.scope.is_empty() && window.used >= 100.0).collect();
    if full.is_empty() {
        return None;
    }
    // The one that starts anew last, and how long it lasts.
    let Some(last) = full.iter().filter(|window| window.resets.is_some()).max_by_key(|window| window.resets) else { return Some(J::obj()) };
    let mut limit = J::obj().with("until", last.resets.unwrap_or_default() as f64 * 1000.0);
    let day = 86_400_000.0;
    match last.kind {
        Kind::FiveHours => limit.set("span", day * 5.0 / 24.0),
        Kind::Week => limit.set("span", day * 7.0),
        Kind::Month => limit.set("span", day * 31.0),
        Kind::Other => {}
    }
    Some(limit)
}

/// Whether a turn ended because its plan is used up, as T3 Code classes
/// Codex's errors (`apps/server/src/orchestration-v2/Adapters/CodexAdapter.ts`
/// `codexUsageLimitError`): `usageLimitExceeded` or `rateLimitExceeded`, or
/// too many attempts answered 429.
pub fn stopped_by_plan(turn: &J) -> bool {
    let Some(info) = turn.get("error").and_then(|error| error.get("codexErrorInfo")) else { return false };
    matches!(info.as_str(), Some("usageLimitExceeded" | "rateLimitExceeded"))
        || info.get("responseTooManyFailedAttempts").and_then(|failed| failed.num("httpStatusCode")) == Some(429.0)
}

/// The windows of one limit: by how long each is, never by whether Codex
/// calls it primary or secondary.
fn of(limit: &J, scope: &str) -> Vec<Window> {
    let mut windows: Vec<Window> = ["primary", "secondary"]
        .into_iter()
        .filter_map(|which| {
            let window = limit.get(which)?;
            let kind = match window.num("windowDurationMins").map(|minutes| minutes.round() as i64) {
                Some(300) => Kind::FiveHours,
                Some(10_080) => Kind::Week,
                // From 28 to 31 days.
                Some(40_320..=44_640) => Kind::Month,
                _ => Kind::Other,
            };
            Some(Window { kind, scope: scope.to_owned(), used: super::percent(window.num("usedPercent")?)?, resets: super::seconds(window.get("resetsAt")), binds: false })
        })
        .collect();
    // A month's credits that a workspace gives one person; none where they
    // are unlimited (its schema says to ignore the percent then).
    if let Some(credits) = limit.get("individualLimit").filter(|credits| credits.str("limit") != Some("unlimited")) {
        let used = credits.num("remainingPercent").and_then(|left| super::percent(100.0 - left));
        windows.extend(used.map(|used| Window { kind: Kind::Month, scope: scope.to_owned(), used, resets: super::seconds(credits.get("resetsAt")), binds: false }));
    }
    windows
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What 0.178 answered on 2026-12-18, as usage.md has it, without the
    /// ids.
    const PRO: &str = r#"{"ordinaryUsageAllowed":false,
        "rateLimits":{"limitId":"codex","primary":{"usedPercent":100,"windowDurationMins":10080,"resetsAt":1797887892},"secondary":null,
                      "credits":{"hasCredits":true,"unlimited":false,"balance":"0"},"planType":"pro","rateLimitReachedType":"rate_limit_reached"},
        "rateLimitsByLimitId":{"codex":{"limitId":"codex","primary":{"usedPercent":100,"windowDurationMins":10080,"resetsAt":1797887892},"secondary":null,"planType":"pro"}},
        "rateLimitResetCredits":{"availableCount":0,"credits":[]},"accountId":"x"}"#;

    #[test]
    fn a_window_is_known_by_how_long_it_is_and_the_plan_by_its_type() {
        let read = usage(&J::parse(PRO).unwrap());
        assert_eq!(read, Usage { plan: "Pro".into(), windows: vec![Window { kind: Kind::Week, scope: String::new(), used: 100.0, resets: Some(1_797_887_892), binds: false }], credits: Some(0.0), banked: Some(super::super::Banked { count: 0, ends: vec![] }), ..Default::default() });
        // The five hours may come second, and a month or an odd length first.
        let text = r#"{"rateLimits":{"planType":"plus","primary":{"usedPercent":12.25,"windowDurationMins":10080,"resetsAt":null},"secondary":{"usedPercent":3,"windowDurationMins":300,"resetsAt":1797600000}},
            "rateLimitsByLimitId":null}"#;
        let read = usage(&J::parse(text).unwrap());
        assert_eq!(read.plan, "Plus");
        assert_eq!(read.windows.iter().map(|window| (window.kind, window.used, window.resets)).collect::<Vec<_>>(), [(Kind::Week, 12.3, None), (Kind::FiveHours, 3.0, Some(1_797_600_000))]);
        let odd = r#"{"rateLimits":{"planType":"free","primary":{"usedPercent":50,"windowDurationMins":43200},"secondary":{"usedPercent":-5,"windowDurationMins":60},"individualLimit":{"limit":"500","used":"350","remainingPercent":30,"resetsAt":1797600000}}}"#;
        let read = usage(&J::parse(odd).unwrap());
        assert_eq!(read.windows.iter().map(|window| (window.kind, window.used)).collect::<Vec<_>>(), [(Kind::Month, 50.0), (Kind::Other, 0.0), (Kind::Month, 70.0)]);
        let unlimited = r#"{"rateLimits":{"planType":"self_serve_business_prolite","individualLimit":{"limit":"unlimited","used":"3","remainingPercent":100,"resetsAt":1797600000}}}"#;
        assert_eq!(usage(&J::parse(unlimited).unwrap()), Usage { plan: "Self serve business prolite".into(), windows: Vec::new(), ..Default::default() });
        assert_eq!(usage(&J::parse(r#"{"rateLimits":{"planType":"unknown"}}"#).unwrap()), Usage::default());
    }

    #[test]
    fn another_limit_than_codexs_own_is_a_window_of_its_name() {
        let text = r#"{"rateLimits":{"limitId":"codex","planType":"pro","primary":{"usedPercent":10,"windowDurationMins":300}},
            "rateLimitsByLimitId":{"codex_other":{"limitId":"codex_other","limitName":"GPT-6 Spark","primary":{"usedPercent":40,"windowDurationMins":10080}},
                                   "codex":{"limitId":"codex","planType":"pro","primary":{"usedPercent":20,"windowDurationMins":300}},
                                   "unnamed":{"primary":{"usedPercent":1,"windowDurationMins":10080}}}}"#;
        let read = usage(&J::parse(text).unwrap());
        assert_eq!(read.windows.iter().map(|window| (window.scope.as_str(), window.used)).collect::<Vec<_>>(), [("", 20.0), ("GPT-6 Spark", 40.0), ("unnamed", 1.0)]);
    }

    #[test]
    fn nothing_or_junk_where_the_limits_should_be_is_a_plan_without_windows() {
        for text in [r#"{}"#, r#"{"rateLimits":null}"#, r#"{"rateLimits":7,"rateLimitsByLimitId":[]}"#, r#"{"rateLimits":{"primary":{"usedPercent":"full"},"secondary":{}}}"#, "null"] {
            assert_eq!(usage(&J::parse(text).unwrap()), Usage::default(), "{text}");
        }
    }

    #[test]
    fn credits_and_banked_resets_are_read_from_the_same_answer_and_a_list_that_disagrees_gives_no_ends() {
        let text = r#"{"rateLimits":{"limitId":"codex","planType":"pro","primary":{"usedPercent":10,"windowDurationMins":300},"credits":{"hasCredits":true,"unlimited":false,"balance":"820"}},
            "rateLimitResetCredits":{"availableCount":2,"credits":[{"status":"available","expiresAt":"2099-01-02T00:00:00Z"},{"status":"available","expiresAt":"2099-01-01T00:00:00Z"},{"status":"used","expiresAt":"2099-01-03T00:00:00Z"}]}}"#;
        let read = usage(&J::parse(text).unwrap());
        assert_eq!(read.credits, Some(820.0));
        assert_eq!(read.banked, Some(super::super::Banked { count: 2, ends: vec![4_070_908_800, 4_070_995_200] }));
        let text = r#"{"rateLimits":{"planType":"pro","credits":{"hasCredits":true,"unlimited":true,"balance":"5"}},"rateLimitResetCredits":{"availableCount":3,"credits":[{"expiresAt":"2099-01-01T00:00:00Z"}]}}"#;
        let read = usage(&J::parse(text).unwrap());
        assert_eq!((read.credits, read.banked), (None, Some(super::super::Banked { count: 3, ends: vec![] })));
        // Not there, or not as written: none.
        for text in [r#"{"rateLimits":{"planType":"pro"}}"#, r#"{"rateLimits":{"planType":"pro","credits":{"hasCredits":true,"balance":"many"}},"rateLimitResetCredits":{"availableCount":-1}}"#] {
            let read = usage(&J::parse(text).unwrap());
            assert_eq!((read.credits, read.banked), (None, None), "{text}");
        }
    }
}
