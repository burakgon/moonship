//! Why a turn failed (0.51): what kind of failure it is, one plain sentence,
//! the agent's own words where they say more, and what helps. One place
//! makes it, for the chats Moonship drives and the ones it follows in a
//! Terminal alike, so that the chat, its row in the list, the bell and the
//! phones say the same.
//!
//! It is read from what an agent tells by field: a code, a status, a reason.
//! `error` alone would not do: Claude Code calls a request its service
//! forbids a missing sign-in, and no connection a failure of the service
//! (2.1.358). That a plan is used up is never read from an agent's prose: a
//! chat that waits for a limit that is none waits for ever.

use super::js::{self, J};
use crate::agents::Agent;
use crate::plan_stop;

/// What the program does at a press (`talk/carry_on.rs`, `talk/going_on.rs`,
/// `talk/signing.rs`).
pub const GO: &str = "carry-on";
pub const COMPACT: &str = "compact";
/// It signs the agent in (0.57). A client of before sends the press here as it
/// is, and has the cards that come of it.
pub const SIGN_IN_HERE: &str = "sign-in-here";
pub const GO_ON: &str = "go-on";
/// `GO_ON` as clients of before 0.51 know it.
pub const AT_RESET: &str = "continue-at-reset";
/// What a client does by itself: it knows its accounts, its lists and the
/// Terminal. One of before that sends such a press here reads `pressed`.
pub const SIGN_IN: &str = "sign-in";
/// `SIGN_IN` as clients of before 0.51 know it.
pub const SIGNS_IN: &str = "signin";
pub const ACCOUNT: &str = "other-account";
pub const MODEL: &str = "other-model";
pub const TERMINAL: &str = "terminal";
pub const UPDATE: &str = "update-agent";

/// The most of an agent's own words that is kept, in letters.
const WORDS: usize = 4096;
/// The most of them that stands in the sentence itself.
const SHORT: usize = 200;
const HOUR: f64 = 3_600_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Not signed in, or no longer.
    SignIn,
    /// Its plan is used up until a reset.
    Limit,
    /// Only money helps.
    Credit,
    /// Its service takes no more just now: it passes by itself.
    Busy,
    /// Nothing answered.
    Network,
    /// The model is not there, or not for this account.
    Model,
    /// More than one request may hold.
    Long,
    /// The service or the model turned this request down.
    Refused,
    /// The service failed.
    Server,
    /// This account or its key may not do this.
    Access,
    /// This computer keeps something shut, or has no room.
    Files,
    /// The agent's own program is too old for what is asked of it (0.53).
    Old,
    Other,
}

impl Kind {
    /// As the note's `failure` tells it.
    pub fn word(self) -> &'static str {
        match self {
            Kind::SignIn => "signin",
            Kind::Limit => "limit",
            Kind::Credit => "credit",
            Kind::Busy => "busy",
            Kind::Network => "network",
            Kind::Model => "model",
            Kind::Long => "long",
            Kind::Refused => "refused",
            Kind::Server => "server",
            Kind::Access => "access",
            Kind::Files => "files",
            Kind::Old => "old",
            Kind::Other => "other",
        }
    }
}

/// A limit of a plan, as its agent tells it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Limit {
    /// What it is called: "5-hour limit".
    pub name: Option<String>,
    /// When it starts anew, in ms since 1970, and how long it lasts, in ms.
    pub until: Option<f64>,
    pub span: Option<f64>,
    /// It is one model's alone: another model goes on.
    pub one: bool,
}

impl Limit {
    /// Of Claude Code's `rate_limit_info`. None where no reset helps: what
    /// is asked for needs usage credits, which this account does not have.
    pub fn claude(info: &J) -> Option<Limit> {
        let of = info.str("rateLimitType").unwrap_or_default();
        let off = info.str("overageDisabledReason").is_some_and(|why| matches!(why, "overage_not_provisioned" | "no_limits_configured") || why.ends_with("_disabled") || why.ends_with("_zero_credit_limit"));
        if info.str("errorCode") == Some("credits_required") || of == "overage" && off {
            return None;
        }
        let (name, hours, one) = match of {
            "five_hour" => ("5-hour limit".to_owned(), 5.0, false),
            "seven_day" => ("weekly limit".to_owned(), 168.0, false),
            // A model that a plan has only for a part of the week.
            "seven_day_overage_included" => ("weekly limit of this model".to_owned(), 168.0, true),
            "overage" => ("extra usage limit".to_owned(), 0.0, false),
            _ => match of.strip_prefix("seven_day_").filter(|model| !model.is_empty() && model.bytes().all(|b| b.is_ascii_lowercase())) {
                Some(model) => (format!("weekly {}{} limit", model[..1].to_uppercase(), &model[1..]), 168.0, true),
                None => ("usage limit".to_owned(), 0.0, false),
            },
        };
        let until = info.num("resetsAt").filter(|at| at.is_finite() && *at > 0.0).map(|at| at * 1000.0);
        Some(Limit { name: Some(name), until, span: (hours > 0.0).then_some(hours * HOUR), one })
    }

    /// As a chat's state tells it, where its agent told when it starts anew.
    pub fn state(&self) -> Option<J> {
        let mut told = J::obj().with("until", self.until?);
        if let Some(name) = &self.name {
            told.set("name", name.as_str());
        }
        if let Some(span) = self.span {
            told.set("span", span);
        }
        Some(told)
    }
}

/// A turn that failed.
#[derive(Debug, Clone, PartialEq)]
pub struct Failed {
    pub kind: Kind,
    /// One plain sentence.
    pub text: String,
    /// The agent's own words, where they say more than the sentence.
    pub more: Option<String>,
    /// What the service answered: 529.
    pub status: Option<f64>,
    /// Of a limit: when it starts anew, in ms since 1970, and its name.
    pub until: Option<f64>,
    pub name: Option<String>,
    /// What helps, the most useful first: at most three.
    pub actions: Vec<(&'static str, String)>,
}

impl Failed {
    pub fn new(kind: Kind, text: impl Into<String>) -> Failed {
        let failed = Failed { kind, text: text.into(), more: None, status: None, until: None, name: None, actions: Vec::new() };
        failed.helps(match kind {
            Kind::SignIn => &[SIGN_IN, ACCOUNT],
            Kind::Limit => &[ACCOUNT],
            Kind::Credit | Kind::Access => &[ACCOUNT],
            Kind::Busy => &[GO, MODEL],
            Kind::Model => &[MODEL],
            Kind::Long => &[COMPACT],
            Kind::Files => &[],
            Kind::Old => &[UPDATE],
            Kind::Network | Kind::Refused | Kind::Server | Kind::Other => &[GO],
        })
    }

    /// A plan used up: a limit that is never told as a failure to mend.
    pub fn limit(limit: &Limit) -> Failed {
        let name = plan_stop::called(limit.name.as_deref(), limit.span);
        let until = limit.until.map(clock);
        let text = match &until {
            Some(until) => format!("Your {name} is used up until {until}."),
            None => format!("Your {name} is used up."),
        };
        let mut failed = Failed::new(Kind::Limit, text).helps(if limit.one { &[MODEL, ACCOUNT] } else { &[ACCOUNT] });
        if let Some(until) = until {
            failed.actions.insert(usize::from(limit.one), (GO_ON, format!("Go On at {until}")));
        }
        (failed.until, failed.name) = (limit.until, Some(name));
        failed
    }

    /// With these to do about it in place of its kind's own.
    pub fn helps(mut self, actions: &[&'static str]) -> Failed {
        let named = |action: &'static str| match action {
            GO => "Continue",
            COMPACT => "Compact",
            SIGN_IN | SIGN_IN_HERE => "Sign In",
            ACCOUNT => "Continue with Another Agent…",
            MODEL => "Choose Model…",
            UPDATE => "Update",
            _ => "Show Terminal",
        };
        self.actions = actions.iter().take(3).map(|action| (*action, named(action).to_owned())).collect();
        self
    }

    pub fn answered(mut self, status: Option<f64>) -> Failed {
        self.status = status;
        self
    }

    /// With the agent's own words, where they say more than the sentence.
    pub fn saying(mut self, words: &str) -> Failed {
        let words = quoted(words);
        let bare = |text: &str| text.trim().trim_end_matches('.').to_lowercase();
        self.more = (!words.is_empty() && !bare(&self.text).contains(&bare(&words))).then_some(words);
        self
    }

    /// With the agent's own words in the sentence, as far as they are one
    /// short line: for a failure whose kind says little.
    pub fn quoting(mut self, words: &str) -> Failed {
        let said = quoted(words);
        if said.is_empty() || said.contains('\n') || said.chars().count() > SHORT {
            return self.saying(words);
        }
        let end = if said.ends_with(['.', '!', '?', '…']) { "" } else { "." };
        self.text = format!("{}: {said}{end}", self.text.trim_end_matches('.'));
        self
    }

    /// The sentence and the agent's own words under it, for a step.
    pub fn whole(&self) -> String {
        self.more.as_ref().map_or_else(|| self.text.clone(), |more| format!("{}\n{more}", self.text))
    }

    /// Laid on a chat's note, which has its id, and its turn where it is not
    /// the one that runs.
    pub fn on(&self, note: J) -> J {
        let tone = if self.kind == Kind::Limit { "warn" } else { "bad" };
        let mut note = note.with("kind", "note").with("tone", tone).with("text", self.text.as_str());
        if let Some(more) = &self.more {
            note.set("more", more.as_str());
        }
        let mut failure = J::obj().with("kind", self.kind.word());
        for (key, value) in [("status", self.status), ("until", self.until)] {
            if let Some(value) = value {
                failure.set(key, value);
            }
        }
        if let Some(name) = &self.name {
            failure.set("name", name.as_str());
        }
        note.set("failure", failure);
        let action = |id: &str, name: &str| J::obj().with("id", id).with("name", name);
        let Some((first, name)) = self.actions.first() else { return note };
        // The one that clients of before know, where they know one.
        let before = match *first {
            GO_ON => AT_RESET,
            SIGN_IN | SIGN_IN_HERE => SIGNS_IN,
            first => first,
        };
        note.set("action", action(before, name));
        note.set("actions", J::Arr(self.actions.iter().map(|(id, name)| action(id, name)).collect()));
        note
    }
}

/// What to do instead, for a client that sends here what a client does: a
/// chat of `agent`, by the name its journal has.
pub fn pressed(action: &str, agent: &str) -> Option<String> {
    let title = || Agent::offered(agent).map_or("the agent", Agent::title);
    Some(match action {
        SIGN_IN | SIGNS_IN if agent == "pi" => "Type /login in Pi’s Terminal, then send again.".to_owned(),
        SIGN_IN | SIGNS_IN => format!("Sign in to {} in a Terminal, then send again.", title()),
        ACCOUNT => "Choose another agent for this conversation in its menu.".to_owned(),
        MODEL => "Choose another model beside the field, then send again.".to_owned(),
        UPDATE => format!("Update {} on its computer, then send again.", title()),
        TERMINAL => "Open its Terminal to see what stands there.".to_owned(),
        _ => return None,
    })
}

/// That the program of `agent` does not know what a chat asks of it, by what
/// it `said` as it ended.
pub fn too_old(agent: &str, said: &str) -> Failed {
    let mut failed = Failed::new(Kind::Old, format!("This {agent} is too old for this chat. Update it, then send again.")).saying(said);
    failed.actions = vec![(UPDATE, format!("Update {agent}"))];
    failed
}

/// The note, laid on `note` with its id, that a conversation was not compacted
/// and is as it was, by what its agent `said` of that (0.53).
pub fn not_compacted(agent: &str, said: &str, note: J) -> J {
    let said = quoted(said);
    let bare = ["Error during compaction:", "Compaction failed ·", "Compaction failed:"].iter().find_map(|begins| said.strip_prefix(begins)).unwrap_or(&said).trim();
    let little = ["No messages to compact", "Not enough messages to compact"].iter().any(|words| bare.starts_with(words));
    let stopped = ["Compaction canceled", "Compaction cancelled"].iter().any(|words| bare.starts_with(words));
    let (tone, text) = match (little, stopped) {
        (true, _) => ("plain", "There is too little said here to compact.".to_owned()),
        (_, true) => ("plain", "Compacting was stopped. The conversation is as it was.".to_owned()),
        _ if bare.is_empty() => ("warn", format!("{agent} could not compact the conversation. It is as it was.")),
        _ => ("warn", format!("{agent} could not compact the conversation. It is as it was. It said: {bare}")),
    };
    note.with("kind", "note").with("tone", tone).with("text", text)
}

/// When a limit starts anew, as this computer's clock shows it: "14:00",
/// "Tue 14:00".
fn clock(ms: f64) -> String {
    plan_stop::clock((js::now_ms() / 1000.0) as u64)((ms / 1000.0).max(0.0) as u64)
}

/// What Claude Code tells of a turn that failed: the assistant's or the
/// result's line of its stream, the assistant's line of its record, which
/// spells the same names another way, or what its hook of a failed turn is
/// given.
pub fn claude(line: &J) -> Failed {
    let get = |stream: &str, record: &str| line.get(stream).or_else(|| line.get(record)).filter(|told| **told != J::Null);
    let word = |stream: &str, record: &str| get(stream, record).and_then(J::as_str).unwrap_or_default();
    let error = word("error", "error");
    let (api, of, ended) = (word("api_error", "apiError"), word("api_error_type", "apiErrorType"), word("terminal_reason", "terminalReason"));
    let status = get("api_error_status", "apiErrorStatus").and_then(J::as_num);
    let params = get("api_error_params", "apiErrorParams").cloned().unwrap_or_default();
    let said = claude_words(line);
    let own = params.str("server_message").map_or_else(|| said.clone(), str::to_owned);

    // Its plan, as it says itself.
    let plan = params.get("rate_limit_info").or_else(|| line.get("quotaLimits")).filter(|info| info.str("status") == Some("rejected"));
    let credit = |what: &str| Failed::new(Kind::Credit, format!("{what} needs usage credits, which this account does not have."));
    if api == "usage_limit_reached" || plan.is_some() {
        return match plan.map_or_else(|| Some(Limit::default()), Limit::claude) {
            Some(limit) => Failed::limit(&limit).answered(status),
            None => credit("This").answered(status).saying(&own),
        };
    }
    let n = status.map(|status| status as i64);
    let refusal = line.str("stop_reason").or_else(|| line.get("message").and_then(|m| m.str("stop_reason"))) == Some("refusal");
    let failed = match (error, api, of, n) {
        // Only money helps.
        (_, "long_context_credits_required", ..) => credit("A conversation this long").helps(&[COMPACT, MODEL, ACCOUNT]),
        (_, "model_requires_usage_credits", ..) => credit("This model").helps(&[MODEL, ACCOUNT]),
        ("billing_error", ..) | (_, _, "billing_error", _) | (.., Some(402)) => Failed::new(Kind::Credit, "This account has no credit left."),
        // Nothing answered: said as a failure of the service, with no status.
        (_, "connection_failed", ..) => Failed::new(Kind::Network, "Claude could not be reached from this computer."),
        (_, "unexpected_response", ..) => Failed::new(Kind::Network, "The answer of Claude’s service broke off or could not be read."),
        // The account, or its key.
        ("oauth_org_not_allowed", ..) => Failed::new(Kind::Access, "This account’s plan cannot be used now: it may have ended, or a payment is due."),
        ("account_on_hold", ..) => Failed::new(Kind::Access, "Anthropic has put this account on hold."),
        ("verification_required", ..) => Failed::new(Kind::Access, "Anthropic wants this account to be verified first.").helps(&[TERMINAL, ACCOUNT]),
        ("cloud_credential_error", ..) => Failed::new(Kind::Access, "The cloud account Claude Code uses here gave no valid sign-in."),
        (_, "provider_credentials", ..) => Failed::new(Kind::Access, "The service Claude Code goes through here did not take its key."),
        (_, "token_revoked" | "api_key_auth_disabled" | "no_credential", ..) => signed_out(Agent::Claude),
        // A 403 says `authentication_failed` too, where signing in again
        // mends nothing.
        (_, "request_forbidden", ..) | (.., Some(403)) => Failed::new(Kind::Access, "Claude’s service did not allow this request."),
        ("authentication_failed", ..) if said.contains("external API key") => Failed::new(Kind::Access, "The API key Claude Code uses here is not valid."),
        ("authentication_failed", ..) | (.., Some(401)) => signed_out(Agent::Claude),
        ("model_not_found", ..) | (.., Some(404)) => Failed::new(Kind::Model, "Claude does not have this model, or this account may not use it."),
        // Too much for one request.
        (_, "request_too_large", ..) | (.., Some(413)) => Failed::new(Kind::Long, "The pictures and files of this conversation are too much for one request."),
        _ if params.str("context_full") == Some("single_exchange") => Failed::new(Kind::Long, "What was sent last is too long for one request.").helps(&[MODEL]),
        _ if params.get("context_full").is_some() || params.str("cut") == Some("context_window") || matches!(ended, "prompt_too_long" | "blocking_limit") => claude_full(),
        ("invalid_request", ..) if said.to_lowercase().starts_with("prompt is too long") => claude_full(),
        ("max_output_tokens", ..) => Failed::new(Kind::Other, "The answer reached the greatest length it may have."),
        // It passes by itself.
        ("overloaded", ..) | (_, _, "overloaded_error", _) | (.., Some(529)) => Failed::new(Kind::Busy, "Claude is overloaded at the moment."),
        ("rate_limit", ..) | (.., Some(429)) => Failed::new(Kind::Busy, "Claude takes fewer requests at the moment. It is not your plan’s limit."),
        (.., Some(status @ 500..)) => Failed::new(Kind::Server, format!("Claude’s service failed ({status}).")),
        // The model's own no.
        _ if refusal => Failed::new(Kind::Refused, "Claude’s safeguards stopped this answer.").helps(&[MODEL, GO]),
        _ if ended == "image_error" => Failed::new(Kind::Refused, "A picture in this conversation could not be used."),
        (.., Some(400..)) | ("invalid_request", ..) => return Failed::new(Kind::Refused, "Claude’s service refused this request.").answered(status).quoting(&own),
        ("server_error", ..) => Failed::new(Kind::Server, "Claude’s service failed."),
        _ => return claude_ended(ended, line.str("subtype").unwrap_or_default()).quoting(&own),
    };
    // Its number and its advice stand behind what it says of a refusal.
    let own = if refusal { own.split("\n\n").next().unwrap_or_default().to_owned() } else { own };
    failed.answered(status).saying(&own)
}

/// The limit of its plan that a failed turn of Claude Code's names itself.
pub fn limit_in(line: &J) -> Option<Limit> {
    let params = line.get("api_error_params").or_else(|| line.get("apiErrorParams"));
    params.and_then(|params| params.get("rate_limit_info")).or_else(|| line.get("quotaLimits")).filter(|info| info.str("status") == Some("rejected")).and_then(Limit::claude)
}

/// That nobody is signed in for Claude Code or Codex, which sign in from
/// their chat.
pub fn signed_out(agent: Agent) -> Failed {
    let text = if agent == Agent::Codex { CODEX_SIGNED_OUT.to_owned() } else { format!("{} is not signed in on this computer.", agent.title()) };
    Failed::new(Kind::SignIn, text).helps(&[SIGN_IN_HERE, ACCOUNT])
}

/// Why Codex was given no message then, as the note under it says, and the
/// name such a message has the kind of that failure by.
pub const CODEX_SIGNED_OUT: &str = "Codex is not signed in on this computer.";
pub const REFUSED: &str = "refused";

fn claude_full() -> Failed {
    Failed::new(Kind::Long, "The conversation is too long for one request.")
}

/// A turn that ended with none of its service's errors, by the reason or the
/// kind of its result.
fn claude_ended(reason: &str, subtype: &str) -> Failed {
    let other = |text: &str| Failed::new(Kind::Other, text);
    match (reason, subtype) {
        ("malformed_tool_use_exhausted", _) => other("Claude called its tools in a way that could not be read, several times.").helps(&[GO, MODEL]),
        ("budget_exhausted", _) | (_, "error_max_budget_usd") => other("What this turn may use is used up."),
        ("max_turns", _) | (_, "error_max_turns") => other("The turn reached the greatest number of steps it may have."),
        ("structured_output_retry_exhausted", _) | (_, "error_max_structured_output_retries") => other("Claude could not give its answer in the form it was asked for."),
        ("tool_deferred_unavailable", _) => other("A tool this turn waited for is no longer there."),
        ("turn_setup_failed", _) => other("Claude Code could not begin this turn."),
        ("rapid_refill_breaker", _) => Failed::new(Kind::Long, "The conversation was full again right after it was compacted.").helps(&[MODEL]),
        ("model_error", _) => other("The model ended this turn with an error.").helps(&[GO, MODEL]),
        _ => other("Claude Code could not finish this turn."),
    }
}

/// Claude Code's own words of a failed turn, without the number before them
/// and the answer of its service in JSON around them.
fn claude_words(line: &J) -> String {
    let content: Vec<&str> = line.get("message").map(|message| message.arr("content")).unwrap_or_default().iter().filter_map(|part| part.str("text")).collect();
    let errors = || line.arr("errors").iter().filter_map(J::as_str).filter(|error| !error.starts_with("[ede_diagnostic]")).collect::<Vec<_>>().join("\n");
    let said = match content.is_empty() {
        false => content.join("\n"),
        true => ["result", "last_assistant_message"].iter().find_map(|key| line.str(key)).filter(|said| !said.trim().is_empty()).map_or_else(errors, str::to_owned),
    };
    let said = said.trim();
    let said = said.strip_prefix("API Error:").map_or(said, str::trim_start);
    let said = said.split_once(' ').filter(|(number, _)| number.len() == 3 && number.bytes().all(|b| b.is_ascii_digit())).map_or(said, |(_, rest)| rest.trim_start());
    super::drive::pi::file::sentence(said, None)
}

/// Why a turn of Codex failed (`TurnError`), with the limit it waits for
/// where its plan stopped it (`usage::codex::stopped_by_plan`).
pub fn codex(error: &J, limit: Option<&Limit>) -> Failed {
    let words = error.str("message").unwrap_or_default();
    if let Some(limit) = limit {
        return Failed::limit(limit).saying(words);
    }
    let info = error.get("codexErrorInfo").cloned().unwrap_or_default();
    // A word, or one name with what is known of it.
    let (code, status) = match &info {
        J::Str(code) => (code.as_str(), None),
        J::Obj(all) => all.first().map_or(("", None), |(code, of)| (code.as_str(), of.num("httpStatusCode"))),
        _ => ("", None),
    };
    let failed = match (code, status.map(|status| status as i64)) {
        ("unauthorized", _) | (_, Some(401)) => signed_out(Agent::Codex),
        ("contextWindowExceeded", _) | (_, Some(413)) => Failed::new(Kind::Long, "The conversation is too long for one request."),
        ("serverOverloaded", _) | (_, Some(429 | 503 | 529)) => Failed::new(Kind::Busy, "Codex’s service takes no more requests at the moment."),
        (_, Some(402)) => Failed::new(Kind::Credit, "This account has no credit left."),
        (_, Some(403)) => Failed::new(Kind::Access, "Codex’s service did not allow this request."),
        (_, Some(404)) => Failed::new(Kind::Model, "Codex does not have this model, or this account may not use it."),
        ("httpConnectionFailed" | "responseStreamConnectionFailed", None) => Failed::new(Kind::Network, "Codex’s service could not be reached from this computer."),
        ("responseStreamDisconnected" | "responseTooManyFailedAttempts", None) => Failed::new(Kind::Network, "The connection to Codex’s service broke off."),
        (_, Some(status @ 500..)) => Failed::new(Kind::Server, format!("Codex’s service failed ({status}).")),
        ("internalServerError", _) => Failed::new(Kind::Server, "Codex’s service failed."),
        ("cyberPolicy" | "misalignmentPolicyViolation", _) => Failed::new(Kind::Refused, "OpenAI’s safeguards stopped this turn.").helps(&[MODEL, GO]),
        ("badRequest", _) | (_, Some(400..)) => return Failed::new(Kind::Refused, "Codex’s service refused this request.").answered(status).quoting(words),
        ("sandboxError", _) => return Failed::new(Kind::Files, "Codex could not shut a command into its sandbox on this computer.").saying(words).helps(&[GO]),
        _ => return Failed::new(Kind::Other, "Codex could not finish this turn.").quoting(words),
    };
    // What went wrong underneath, where it is told apart.
    let more = error.str("additionalDetails").filter(|details| !details.trim().is_empty() && !words.contains(*details));
    failed.answered(status).saying(&more.map_or_else(|| words.to_owned(), |more| format!("{words}\n{more}")))
}

/// A failure of an agent that tells a status of its model's provider at
/// most: `agent` as people name it, `service` the provider where it is
/// known, `words` as the agent says it.
pub fn by_status(agent: &str, service: Option<&str>, status: Option<f64>, words: &str) -> Failed {
    let of = service.map_or_else(|| "The model’s service".to_owned(), |service| format!("{service}’s service"));
    // The number is in the sentence, or says no more than that.
    let number = status.map(|status| (status as i64).to_string()).unwrap_or_default();
    let words = words.trim().strip_prefix(&number).map_or(words, |rest| rest.trim_start_matches([':', ' ']));
    let failed = match status.map(|status| status as i64) {
        Some(402) => Failed::new(Kind::Credit, "This account has no credit left."),
        Some(403) => Failed::new(Kind::Access, format!("{of} did not allow this request.")),
        Some(404) => Failed::new(Kind::Model, format!("{of} does not have this model, or this account may not use it.")),
        Some(413) => Failed::new(Kind::Long, "The conversation is too long for one request."),
        Some(429 | 529) => Failed::new(Kind::Busy, format!("{of} takes no more requests at the moment.")),
        Some(status @ 500..) => Failed::new(Kind::Server, format!("{of} failed ({status}).")),
        Some(400..) => return Failed::new(Kind::Refused, format!("{of} refused this request.")).answered(status).quoting(words),
        _ => return Failed::new(Kind::Other, format!("{agent} could not finish this turn.")).quoting(words),
    };
    failed.answered(status).saying(words)
}

/// An agent's own words as a chat may keep and show them: no key, no
/// password, nothing an address was asked with, no letters that steer a
/// screen, and so many letters at most.
pub fn quoted(words: &str) -> String {
    let plain: Vec<char> = words.chars().map(|c| if matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}') { ' ' } else { c }).collect();
    let mut out = String::with_capacity(words.len());
    let mut at = 0;
    while at < plain.len() {
        let begins = at == 0 || !named(plain[at - 1]);
        match begins.then(|| hidden(&plain[at..])).flatten() {
            Some((took, shown)) => {
                out.push_str(&shown);
                at += took;
            }
            // To the end of the word: nothing begins in the middle of one.
            None => {
                let word = if begins { plain[at..].iter().take_while(|c| named(**c)).count().max(1) } else { 1 };
                out.extend(&plain[at..at + word]);
                at += word;
            }
        }
    }
    let out = out.trim();
    match out.char_indices().nth(WORDS) {
        Some(_) => out.chars().take(WORDS - 1).chain(['…']).collect(),
        None => out.to_owned(),
    }
}

/// What a name or a key is written with.
fn named(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-')
}

const HIDDEN: &str = "[hidden]";

/// What begins here and must not be shown: how many letters it has, and
/// what stands in its place.
fn hidden(rest: &[char]) -> Option<(usize, String)> {
    let begins = |with: &str| with.chars().enumerate().all(|(k, c)| rest.get(k).is_some_and(|r| r.eq_ignore_ascii_case(&c)));
    let run = |from: usize, takes: &dyn Fn(char) -> bool| rest[from..].iter().take_while(|c| takes(**c)).count();
    let text = |from: usize, to: usize| rest[from..to].iter().collect::<String>();
    // An address keeps where it leads, not who asked it for what.
    if begins("http://") || begins("https://") {
        let mut end = run(0, &|c| !c.is_whitespace() && !matches!(c, '<' | '>' | '"' | '\''));
        while end > 0 && matches!(rest[end - 1], ')' | ',' | '.' | ';' | '!' | '?') {
            end -= 1;
        }
        let whole = text(0, end);
        let asked = whole.find(['?', '#']).unwrap_or(whole.len());
        let (scheme, place) = whole[..asked].split_once("://")?;
        let host = place.find('/').unwrap_or(place.len());
        let place = place[..host].rfind('@').map_or(place, |at| &place[at + 1..]);
        return Some((end, format!("{scheme}://{place}")));
    }
    let word = run(0, &named);
    if word == 0 {
        return None;
    }
    let name = text(0, word);
    let lower = name.to_ascii_lowercase();
    // A key by how it begins.
    const KEYS: [&str; 9] = ["sk-", "ghp_", "gho_", "ghs_", "github_pat_", "xoxb-", "gsk_", "xai-", "AIza"];
    if KEYS.iter().any(|key| name.starts_with(key) && word >= key.len() + 16) {
        return Some((word, HIDDEN.to_owned()));
    }
    // "Bearer eyJ…", in a header or by itself.
    let bare = |c: char| !c.is_whitespace() && !matches!(c, ',' | ';' | '"' | '\'');
    if matches!(lower.as_str(), "bearer" | "basic") {
        let gap = run(word, &char::is_whitespace);
        let key = if gap > 0 { run(word + gap, &bare) } else { 0 };
        return (key > 0).then(|| (word + gap + key, format!("{name} {HIDDEN}")));
    }
    // `api_key=…`, `"password": "…"`, and that inside of a text in quotes.
    const SECRET: [&str; 11] = ["accesstoken", "access_token", "access-token", "apikey", "api_key", "api-key", "authorization", "credential", "password", "secret", "token"];
    if !SECRET.iter().any(|secret| lower.ends_with(secret)) {
        return None;
    }
    let quote = |from: usize| {
        let slash = usize::from(rest.get(from) == Some(&'\\'));
        rest.get(from + slash).filter(|c| matches!(c, '"' | '\'')).map(|c| (slash + 1, *c))
    };
    let mut to = word + quote(word).map_or(0, |(long, _)| long);
    to += run(to, &char::is_whitespace);
    if !matches!(rest.get(to), Some(':' | '=')) {
        return None;
    }
    to += 1;
    to += run(to, &char::is_whitespace);
    let (from, value) = match quote(to) {
        Some((long, mark)) => (to + long, run(to + long, &|c| c != mark && c != '\\')),
        None => {
            let first = run(to, &bare);
            // "Invalid token: expired" tells what is wrong with it.
            if !lower.ends_with("password") && !lower.ends_with("secret") && rest[to..to + first].iter().all(|c| c.is_lowercase() || *c == '.') {
                return None;
            }
            // `Authorization: Bearer …` has it in its second word.
            let way = matches!(text(to, to + first).to_ascii_lowercase().as_str(), "bearer" | "basic");
            let gap = if way { run(to + first, &char::is_whitespace) } else { 0 };
            (to, first + if gap > 0 { gap + run(to + first + gap, &bare) } else { 0 })
        }
    };
    (value > 0).then(|| (from + value, format!("{}{HIDDEN}", text(0, from))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(line: &str) -> Failed {
        claude(&J::parse(line).unwrap_or_else(|| panic!("{line}")))
    }

    fn ids(failed: &Failed) -> Vec<&str> {
        failed.actions.iter().map(|(id, _)| *id).collect()
    }

    #[test]
    fn an_agent_that_does_not_know_what_it_was_started_with_is_to_be_updated() {
        let failed = too_old("Claude Code", "error: unknown option '--x'");
        assert_eq!((failed.kind, ids(&failed)), (Kind::Old, vec![UPDATE]));
        assert_eq!(failed.actions[0].1, "Update Claude Code");
    }

    /// Each kind as Claude Code 2.1.358 told it in a conversation of its
    /// own, the words of its service made up.
    #[test]
    fn a_compaction_that_failed_says_why_and_that_nothing_is_lost() {
        let says = |said: &str| {
            let note = not_compacted("Claude Code", said, J::obj());
            format!("{} {}", note.str("tone").unwrap(), note.str("text").unwrap())
        };
        assert_eq!(says("Error during compaction: API Error: Connection refused"), "warn Claude Code could not compact the conversation. It is as it was. It said: API Error: Connection refused");
        assert_eq!(says(""), "warn Claude Code could not compact the conversation. It is as it was.");
        assert_eq!(says("Error during compaction: Not enough messages to compact."), "plain There is too little said here to compact.");
        assert_eq!(says("Compaction canceled."), "plain Compacting was stopped. The conversation is as it was.");
    }

    #[test]
    fn each_failure_of_claude_code_has_its_kind_its_sentence_and_what_helps() {
        let said = |text: &str| format!(r#""message":{{"content":[{{"type":"text","text":"{text}"}}]}}"#);
        for (line, kind, text, more, actions) in [
            (
                format!(r#"{{"error":"server_error","api_error_status":500,"api_error_type":"api_error","api_error_params":{{"server_message":"The service failed."}},{}}}"#, said("API Error: 500 The service failed. This is a server-side issue.")),
                "server",
                "Claude’s service failed (500).",
                Some("The service failed."),
                vec![GO],
            ),
            (
                format!(r#"{{"error":"server_error","api_error_status":529,"api_error_type":"overloaded_error","api_error_params":{{"server_message":"Overloaded"}},{}}}"#, said("API Error: 529 Overloaded.")),
                "busy",
                "Claude is overloaded at the moment.",
                None,
                vec![GO, MODEL],
            ),
            (
                format!(
                    r#"{{"error":"rate_limit","api_error_status":429,"api_error_type":"rate_limit_error","api_error_params":{{"own_words":"API Error: Server is temporarily limiting requests (not your usage limit)","server_message":"More than 50 requests in a minute."}},{}}}"#,
                    said("API Error: Server is temporarily limiting requests (not your usage limit) · More than 50 requests in a minute.")
                ),
                "busy",
                "Claude takes fewer requests at the moment. It is not your plan’s limit.",
                Some("More than 50 requests in a minute."),
                vec![GO, MODEL],
            ),
            (
                format!(r#"{{"error":"authentication_failed","api_error_status":401,"api_error_type":"authentication_error",{}}}"#, said("Not logged in · Please run /login")),
                "signin",
                "Claude Code is not signed in on this computer.",
                Some("Not logged in · Please run /login"),
                vec![SIGN_IN_HERE, ACCOUNT],
            ),
            (
                format!(r#"{{"error":"authentication_failed","api_error_status":401,"api_error_type":"authentication_error",{}}}"#, said("Invalid API key · Fix external API key")),
                "access",
                "The API key Claude Code uses here is not valid.",
                Some("Invalid API key · Fix external API key"),
                vec![ACCOUNT],
            ),
            // Signing in again would mend nothing here.
            (
                format!(r#"{{"error":"authentication_failed","api_error":"request_forbidden","api_error_status":403,"api_error_type":"permission_error","api_error_params":{{"server_message":"Not for this organization."}},{}}}"#, said("API Error: 403 Not for this organization.")),
                "access",
                "Claude’s service did not allow this request.",
                Some("Not for this organization."),
                vec![ACCOUNT],
            ),
            (format!(r#"{{"error":"oauth_org_not_allowed","api_error_status":403,{}}}"#, said("x")), "access", "This account’s plan cannot be used now: it may have ended, or a payment is due.", Some("x"), vec![ACCOUNT]),
            (r#"{"error":"authentication_failed","api_error":"token_revoked","api_error_status":403}"#.to_owned(), "signin", "Claude Code is not signed in on this computer.", None, vec![SIGN_IN_HERE, ACCOUNT]),
            (r#"{"error":"model_not_found","api_error_status":404}"#.to_owned(), "model", "Claude does not have this model, or this account may not use it.", None, vec![MODEL]),
            (r#"{"error":"billing_error","api_error_status":400}"#.to_owned(), "credit", "This account has no credit left.", None, vec![ACCOUNT]),
            (r#"{"error":"unknown","api_error_status":402,"api_error_type":"billing_error"}"#.to_owned(), "credit", "This account has no credit left.", None, vec![ACCOUNT]),
            (
                r#"{"error":"rate_limit","api_error":"long_context_credits_required","api_error_status":429}"#.to_owned(),
                "credit",
                "A conversation this long needs usage credits, which this account does not have.",
                None,
                vec![COMPACT, MODEL, ACCOUNT],
            ),
            // No connection: as a failure of the service, with no status.
            (
                format!(r#"{{"error":"server_error","api_error":"connection_failed","api_error_status":null,"api_error_params":{{"connection":"network","connection_code":"ECONNREFUSED"}},{}}}"#, said("API Error: Connection refused (ECONNREFUSED)")),
                "network",
                "Claude could not be reached from this computer.",
                Some("Connection refused (ECONNREFUSED)"),
                vec![GO],
            ),
            (r#"{"error":"invalid_request","api_error":"request_too_large","api_error_status":413}"#.to_owned(), "long", "The pictures and files of this conversation are too much for one request.", None, vec![COMPACT]),
            // One message alone cannot be compacted.
            (r#"{"error":"invalid_request","api_error_status":400,"api_error_params":{"context_full":"single_exchange"}}"#.to_owned(), "long", "What was sent last is too long for one request.", None, vec![MODEL]),
            (r#"{"terminal_reason":"prompt_too_long","api_error_status":400}"#.to_owned(), "long", "The conversation is too long for one request.", None, vec![COMPACT]),
            (r#"{"error":"max_output_tokens","api_error":"max_output_tokens","api_error_params":{"cut":"output_limit"}}"#.to_owned(), "other", "The answer reached the greatest length it may have.", None, vec![GO]),
            (r#"{"error":"max_output_tokens","api_error":"max_output_tokens","api_error_params":{"cut":"context_window"}}"#.to_owned(), "long", "The conversation is too long for one request.", None, vec![COMPACT]),
            (
                r#"{"error":"invalid_request","message":{"stop_reason":"refusal","content":[{"type":"text","text":"API Error: The safeguards flagged this message.\n\nDetails: `[x]`\n\nMessage ID: msg_1"}]}}"#.to_owned(),
                "refused",
                "Claude’s safeguards stopped this answer.",
                Some("The safeguards flagged this message."),
                vec![MODEL, GO],
            ),
            (
                format!(r#"{{"error":"unknown","api_error_status":400,"api_error_params":{{"server_message":"messages.3: the picture is broken"}},{}}}"#, said("API Error: 400 messages.3: the picture is broken")),
                "refused",
                "Claude’s service refused this request: messages.3: the picture is broken.",
                None,
                vec![GO],
            ),
            (r#"{"subtype":"error_max_turns","is_error":true}"#.to_owned(), "other", "The turn reached the greatest number of steps it may have.", None, vec![GO]),
            (r#"{"subtype":"error_during_execution","is_error":true,"errors":["[ede_diagnostic] x","The hook is broken"]}"#.to_owned(), "other", "Claude Code could not finish this turn: The hook is broken.", None, vec![GO]),
        ] {
            let failed = of(&line);
            assert_eq!((failed.kind.word(), failed.text.as_str(), failed.more.as_deref()), (kind, text, more), "{line}");
            assert_eq!(ids(&failed), actions, "{line}");
        }
    }

    /// A chat that follows reads the record, its mod the hook: each spells
    /// it another way and must say the same.
    #[test]
    fn the_stream_the_record_and_the_hook_say_the_same_of_the_same() {
        let stream = r#"{"type":"assistant","is_api_error_message":true,"error":"authentication_failed","api_error":"request_forbidden","api_error_status":403,"api_error_type":"permission_error","api_error_params":{"server_message":"No."},"message":{"content":[{"type":"text","text":"API Error: 403 No."}]}}"#;
        let record = r#"{"type":"assistant","isApiErrorMessage":true,"error":"authentication_failed","apiError":"request_forbidden","apiErrorStatus":403,"apiErrorType":"permission_error","apiErrorParams":{"server_message":"No."},"message":{"content":[{"type":"text","text":"API Error: 403 No."}]}}"#;
        assert_eq!(of(stream), of(record));
        assert_eq!(of(r#"{"hook_event_name":"StopFailure","error":"model_not_found","last_assistant_message":"There is no such model."}"#).more.as_deref(), Some("There is no such model."));
        // As versions of before write it: the answer of the service in JSON.
        let old = of(r#"{"isApiErrorMessage":true,"error":"server_error","apiErrorStatus":500,"message":{"content":[{"type":"text","text":"API Error: 500 {\"type\":\"error\",\"error\":{\"type\":\"api_error\",\"message\":\"Internal server error\"}}"}]}}"#);
        assert_eq!(old.more.as_deref(), Some("Internal server error"));
    }

    #[test]
    fn a_plans_limit_is_told_by_its_name_and_its_reset_and_never_read_from_prose() {
        let at = (js::now_ms() / 1000.0).floor() + 60.0;
        let info = |of: &str, more: &str| format!(r#"{{"error":"rate_limit","apiError":"usage_limit_reached","apiErrorStatus":429,"apiErrorParams":{{"rate_limit_info":{{"status":"rejected","resetsAt":{at},"rateLimitType":"{of}"{more}}}}}}}"#);
        let limit = of(&info("five_hour", ""));
        let until = clock(at * 1000.0);
        assert_eq!(limit.text, format!("Your 5-hour limit is used up until {until}."));
        assert_eq!((limit.kind, limit.until, limit.name.as_deref()), (Kind::Limit, Some(at * 1000.0), Some("5-hour limit")));
        assert_eq!(limit.actions, [(GO_ON, format!("Go On at {until}")), (ACCOUNT, "Continue with Another Agent…".to_owned())]);
        // Of one model's limit another model is the first way on.
        let one = of(&info("seven_day_opus", ""));
        assert_eq!((one.name.as_deref(), ids(&one)), (Some("weekly Opus limit"), vec![MODEL, GO_ON, ACCOUNT]));
        // No reset brings back what only money buys.
        for more in [r#","errorCode":"credits_required""#, r#","overageDisabledReason":"org_level_disabled""#] {
            let of = of(&info("overage", more));
            assert_eq!((of.kind, of.until, ids(&of)), (Kind::Credit, None, vec![ACCOUNT]), "{more}");
        }
        // Where extra usage is off, the plan's own limit is still a limit.
        assert_eq!(of(&info("five_hour", r#","overageDisabledReason":"org_level_disabled""#)).kind, Kind::Limit);
        // Words that sound like one are none.
        let words = of(r#"{"error":"rate_limit","api_error_status":429,"message":{"content":[{"type":"text","text":"You've hit your 5-hour limit · resets 9:27am"}]}}"#);
        assert_eq!((words.kind, words.until), (Kind::Busy, None));
    }

    #[test]
    fn a_note_has_its_kind_and_what_helps_and_for_older_clients_the_first_of_it() {
        let at = js::now_ms() + 60_000.0;
        let note = Failed::limit(&Limit { name: Some("weekly limit".into()), until: Some(at), ..Limit::default() }).answered(Some(429.0)).on(J::obj().with("id", "n1"));
        assert_eq!((note.str("id"), note.str("kind"), note.str("tone")), (Some("n1"), Some("note"), Some("warn")));
        assert_eq!(note.get("failure").unwrap().text(), format!(r#"{{"kind":"limit","status":429,"until":{at},"name":"weekly limit"}}"#));
        assert_eq!(note.get("action").unwrap().str("id"), Some(AT_RESET));
        assert_eq!(note.arr("actions").iter().filter_map(|action| action.str("id")).collect::<Vec<_>>(), [GO_ON, ACCOUNT]);
        let plain = Failed::new(Kind::Files, "x").on(J::obj());
        assert_eq!((plain.str("tone"), plain.get("action"), plain.get("actions"), plain.get("more")), (Some("bad"), None, None, None));
    }

    #[test]
    fn codex_tells_a_failure_by_its_code_and_what_its_service_answered() {
        let of = |line: &str| codex(&J::parse(line).unwrap(), None);
        for (line, kind, text, more) in [
            (r#"{"message":"Unauthorized","codexErrorInfo":"unauthorized"}"#, "signin", "Codex is not signed in on this computer.", Some("Unauthorized")),
            (r#"{"message":"Out of room","codexErrorInfo":"contextWindowExceeded"}"#, "long", "The conversation is too long for one request.", Some("Out of room")),
            (r#"{"message":"Busy","codexErrorInfo":"serverOverloaded"}"#, "busy", "Codex’s service takes no more requests at the moment.", Some("Busy")),
            (r#"{"message":"Gone","codexErrorInfo":{"responseStreamDisconnected":{"httpStatusCode":null}}}"#, "network", "The connection to Codex’s service broke off.", Some("Gone")),
            (r#"{"message":"Bad gateway","codexErrorInfo":{"httpConnectionFailed":{"httpStatusCode":502}}}"#, "server", "Codex’s service failed (502).", Some("Bad gateway")),
            (r#"{"message":"No such file","codexErrorInfo":"other"}"#, "other", "Codex could not finish this turn: No such file.", None),
            (r#"{"message":"No such file"}"#, "other", "Codex could not finish this turn: No such file.", None),
        ] {
            let failed = of(line);
            assert_eq!((failed.kind.word(), failed.text.as_str(), failed.more.as_deref()), (kind, text, more), "{line}");
        }
        let limit = codex(&J::parse(r#"{"message":"You have hit your limit.","codexErrorInfo":"usageLimitExceeded"}"#).unwrap(), Some(&Limit { span: Some(168.0 * HOUR), ..Limit::default() }));
        assert_eq!((limit.kind, limit.text.as_str(), limit.more.as_deref()), (Kind::Limit, "Your weekly limit is used up.", Some("You have hit your limit.")));
    }

    #[test]
    fn no_key_no_password_and_no_question_of_an_address_is_kept() {
        for (words, kept) in [
            ("Fetch https://ada:pw@example.com/a/b?key=1#x), then stop.", "Fetch https://example.com/a/b), then stop."),
            ("Authorization: Bearer abc.def-1, and more", "Authorization: [hidden], and more"),
            ("header Bearer abc.def-1; next", "header Bearer [hidden]; next"),
            (r#"{"api_key": "abc", "max_tokens": 5}"#, r#"{"api_key": "[hidden]", "max_tokens": 5}"#),
            (r#"{\"access_token\":\"abc\"}"#, r#"{\"access_token\":\"[hidden]\"}"#),
            ("MY_PASSWORD=hunter2 cargo test", "MY_PASSWORD=[hidden] cargo test"),
            ("The key sk-ant-api03-0123456789abcdef is not valid", "The key [hidden] is not valid"),
            // Nothing of this is a secret.
            ("prompt is too long: 1210000 tokens > 1000000", "prompt is too long: 1210000 tokens > 1000000"),
            ("Invalid token: expired. Sign in again.", "Invalid token: expired. Sign in again."),
            ("password: swordfish", "password: [hidden]"),
            ("task-sk-1 failed", "task-sk-1 failed"),
            ("one\u{1b}[31m two\u{7}", "one [31m two"),
        ] {
            assert_eq!(quoted(words), kept, "{words}");
        }
        let long = quoted(&"é".repeat(5000));
        assert_eq!((long.chars().count(), long.ends_with('…')), (WORDS, true));
    }
}
