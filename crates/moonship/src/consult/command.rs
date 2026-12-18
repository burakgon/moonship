//! The command answering an Agent and the interactive program in a Helper.
use super::{Call, Question, State, Turn, receipt};
use crate::json::quoted;
use crate::wire::{Reply, Request};
use std::io::{self, Read};
use std::time::{Duration, Instant};

/// Reissue a read or a keyed change lost during a Core restart. The
/// Keeper keeps the Terminal, the receipt and the outstanding question.
pub(super) fn exchange(call: Call) -> Result<Vec<Turn>, String> {
    send(Request::Consult(call))
}

fn send(mut request: Request) -> Result<Vec<Turn>, String> {
    let deadline = match &request {
        Request::Consult(Call::WaitInbox { millis, .. }) => Some(Instant::now() + Duration::from_millis((*millis).into())),
        _ => None,
    };
    for attempt in 0..50 {
        if let Request::Consult(Call::WaitInbox { millis, .. }) = &mut request
            && let Some(deadline) = deadline
        {
            *millis = deadline.saturating_duration_since(Instant::now()).as_nanos().div_ceil(1_000_000) as u32;
        }
        match crate::cli::ask_running(&request) {
            Ok(Some(Reply::Turns(turns))) => return Ok(turns),
            Ok(Some(Reply::Done)) => continue,
            Ok(Some(Reply::Failed { reason })) if reason == "malformed request" => {
                return Err("update the running Moonship before asking another Agent".into());
            }
            Ok(Some(Reply::Failed { reason })) if reason == "no live Terminal owns that process" && attempt < 10 => (),
            Ok(Some(Reply::Failed { reason })) => return Err(reason),
            Ok(Some(_)) => return Err("unexpected reply from the Core".into()),
            Ok(None) if attempt == 0 => return Err("ask from a running Moonship Terminal".into()),
            // Through 0.2.1 a Bridge closes just this channel for a new
            // request number. Reuse the original key if the reply was lost.
            Err(e) if crate::bridge::selected().is_some()
                && matches!(e.kind(), io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset | io::ErrorKind::BrokenPipe) =>
            {
                if let Request::Consult(call @ (Call::Ask { .. } | Call::Get { .. })) = request {
                    request = Request::LegacyConsult(call);
                    continue;
                }
            }
            _ => (),
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    Err("lost the Moonship connection".into())
}

pub(super) fn one(call: Call) -> Result<Turn, String> {
    exchange(call)?.pop().ok_or_else(|| "the Core returned no receipt".to_owned())
}

pub(super) fn get(id: &str) -> Result<Turn, String> {
    one(Call::Get { id: id.into(), history: false })
}

fn message(text: &str) -> Result<String, String> {
    if text != "-" {
        return Ok(text.into());
    }
    let mut input = String::new();
    io::stdin().take(super::QUESTION as u64 + 1).read_to_string(&mut input).map_err(|e| e.to_string())?;
    Ok(input)
}

fn cli_prefix() -> String {
    crate::bridge::selected().map_or_else(|| "moonship".into(), |host| format!("moonship --on {}", host.name))
}

pub(crate) fn json(t: &Turn) -> String {
    let q = &t.question;
    let next = if t.state == State::NeedsInput {
        let command = format!("{} reply --parent {} {} <text>", cli_prefix(), q.parent, t.id);
        format!(r#","next":{}"#, quoted(&command))
    } else {
        String::new()
    };
    format!(
        r#"{{"id":{},"terminal":{},"parent":{},"agent":{},"model":{},"turn":{},"user":{},"task":{},"state":{},"message":{},"answer":{}{next}}}"#,
        quoted(&t.id),
        t.terminal,
        q.parent,
        quoted(&q.agent),
        quoted(&q.model),
        t.number,
        t.user,
        q.task,
        quoted(t.state.word()),
        quoted(&q.text),
        quoted(&t.answer)
    )
}

pub(super) fn submit(question: Question, tab: bool) -> Result<Turn, String> {
    one(submission(question, tab)?)
}

pub(crate) struct ToolClient {
    pub terminal: u32,
    pub turn: String,
}

impl ToolClient {
    pub fn exchange(&self, call: Call) -> Result<Vec<Turn>, String> {
        send(Request::ToolCall { terminal: self.terminal, turn: self.turn.clone(), call })
    }

    pub fn one(&self, call: Call) -> Result<Turn, String> {
        self.exchange(call)?.pop().ok_or_else(|| "the Core returned no receipt".to_owned())
    }

    pub fn submit(&self, question: Question, tab: bool) -> Result<Turn, String> {
        self.one(submission(question, tab)?)
    }
}

fn submission(question: Question, tab: bool) -> Result<Call, String> {
    question.check()?;
    let env = match question.target()? {
        super::Target::Helper(_) => vec![],
        super::Target::Program(_) if crate::bridge::selected().is_some() => vec![],
        // A profile is the Core's to look up: it reads the file it starts by.
        super::Target::Program(name) if question.profile().is_none() && crate::directory::program(name).is_none() => {
            return Err(format!("cannot start {name}, run moonship agents to see available programs"));
        }
        super::Target::Program(_) => std::env::vars_os()
            .filter_map(|(k, v)| {
                let name = k.into_string().ok()?;
                if name.starts_with("MOONSHIP_") || crate::core::foreign(&name) {
                    return None;
                }
                Some(format!("{name}={}", v.into_string().ok()?))
            })
            .collect(),
    };
    Ok(if tab { Call::AskTab { question, env } } else { Call::Ask { question, env } })
}

pub(super) fn wait(mut turn: Turn, seconds: u64) -> Result<Turn, String> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut pause = Duration::from_millis(20);
    while turn.pending() && Instant::now() < deadline {
        std::thread::sleep(pause.min(deadline.saturating_duration_since(Instant::now())));
        pause = (pause * 2).min(Duration::from_millis(300));
        turn = get(&turn.id)?;
    }
    Ok(turn)
}

pub fn run(cmd: &str, mut args: &[&str]) -> Result<u8, String> {
    let (mut as_json, mut background, mut seconds) = (false, false, 120u64);
    let mut q = Question::default();
    let (mut tab, mut wait_for_mail) = (false, 0u32);
    let send = matches!(cmd, "ask" | "assign" | "reply");
    let usage = "see moonship help for agent commands";
    let mut words = Vec::new();
    while let Some((&arg, rest)) = args.split_first() {
        args = rest;
        if send && !words.is_empty() {
            words.push(arg);
            words.extend_from_slice(rest);
            break;
        }
        let mut value = || {
            let (&value, rest) = args.split_first().ok_or(usage)?;
            args = rest;
            Ok::<_, String>(value)
        };
        match arg {
            "--json" => as_json = true,
            "--async" if send => background = true,
            "--tab" if matches!(cmd, "ask" | "assign") => tab = true,
            "--wait" if cmd == "inbox" => {
                wait_for_mail = value()?.parse::<u32>().ok().filter(|&s| s <= 86400).ok_or("use 0 to 86400 seconds")?
            }
            "--parent" if send || matches!(cmd, "cancel" | "unqueue" | "resume-queue" | "inbox") => {
                q.parent = crate::terminal_id(value()?)?
            }
            "--model" if send => q.model = value()?.into(),
            "--key" if send => q.key = value()?.into(),
            "--timeout" if cmd != "history" => {
                seconds = value()?.parse::<u64>().ok().filter(|&s| s <= 86400).ok_or("use 0 to 86400 seconds")?
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            word => words.push(word),
        }
    }
    let mut turn = match (cmd, words.as_slice()) {
        ("history", [_]) | ("inbox", []) => {
            let turns = exchange(if cmd == "history" {
                Call::Get { id: words[0].into(), history: true }
            } else if wait_for_mail > 0 {
                Call::WaitInbox { parent: q.parent, millis: wait_for_mail * 1000 }
            } else {
                Call::Inbox { parent: q.parent }
            })?;
            if as_json {
                println!("[{}]", turns.iter().map(json).collect::<Vec<_>>().join(","));
            } else {
                for t in turns {
                    if cmd == "inbox" {
                        println!("{} @{}  ·  {}", t.question.agent, t.terminal, t.id);
                    }
                    let who = if t.user { "You".into() } else { format!("@{}", t.question.parent) };
                    println!(
                        "{who} → {}  ·  {}  ·  {}\n{}\n{}\n",
                        t.question.agent,
                        t.number,
                        t.state.word(),
                        clean(&t.question.text),
                        clean(&t.answer)
                    );
                }
            }
            return Ok(0);
        }
        ("answer", [id]) => get(id)?,
        ("cancel" | "unqueue", [id]) => one(Call::Cancel { parent: q.parent, id: (*id).into(), queued_only: cmd == "unqueue" })?,
        ("reply", [id, text]) => {
            if !q.model.is_empty() {
                return Err(usage.into());
            }
            one(Call::Reply {
                parent: q.parent,
                id: (*id).into(),
                text: message(text)?,
                key: if q.key.is_empty() { receipt()? } else { q.key },
            })?
        }
        ("resume-queue", [id]) => {
            let resumed = one(Call::Resume { parent: q.parent, id: (*id).into() })?;
            println!("{}", if as_json { json(&resumed) } else { resumed.id });
            return Ok(0);
        }
        ("ask" | "assign", [name, text]) => {
            q.agent = (*name).into();
            q.text = message(text)?;
            q.task = cmd == "assign";
            q.cwd = if crate::bridge::selected().is_some() {
                if q.parent == 0 {
                    return Err("specify --parent with a Terminal on the other computer".into());
                }
                "/".into()
            } else {
                std::env::current_dir().map_err(|e| e.to_string())?.display().to_string()
            };
            if q.key.is_empty() {
                q.key = receipt()?;
            }
            submit(q, tab)?
        }
        _ => return Err(usage.into()),
    };
    if background {
        println!("{}", if as_json { json(&turn) } else { turn.id });
        return Ok(0);
    }
    if send && !as_json {
        eprintln!("{} @{}  ·  {}", turn.question.agent, turn.terminal, turn.id);
    }
    turn = wait(turn, seconds)?;
    if as_json {
        println!("{}", json(&turn));
    } else if matches!(cmd, "cancel" | "unqueue") && turn.state == State::Cancelled {
        println!("{}", clean(&turn.answer));
    } else if turn.pending() {
        eprintln!("still working, continue with {} answer {}", cli_prefix(), turn.id);
    } else if matches!(turn.state, State::Answered | State::NeedsInput | State::Clarified) {
        println!("{}", clean(&turn.answer));
        if turn.state == State::NeedsInput {
            if turn.question.task {
                eprintln!("Reply continues this Task with edits allowed in {}", clean(&turn.question.cwd));
            }
            eprintln!("reply with {} reply --parent {} {} <text>", cli_prefix(), turn.question.parent, turn.id);
        }
    } else if turn.state == State::Paused {
        eprintln!("queue paused, check {} history {}", cli_prefix(), turn.id);
    } else {
        eprintln!("{} @{}  ·  {}", turn.question.agent, turn.terminal, clean(&turn.answer));
    }
    // A history listing or status check never acknowledges other results.
    // A lost acknowledgement can only cause a duplicate in the inbox.
    if turn.unread && !turn.open() {
        let _ = exchange(Call::Collected { id: turn.id });
    }
    Ok(match turn.state {
        State::Answered => 0,
        State::Running | State::Queued | State::Stopping => 2,
        State::NeedsInput | State::Paused | State::Clarified => 3,
        State::Cancelled if matches!(cmd, "cancel" | "unqueue") => 0,
        State::Failed | State::Cancelled => 1,
    })
}

/// A provider cannot print terminal control sequences, change the title,
/// forge Status or write to the clipboard through a reply.
pub(super) fn clean(text: &str) -> String {
    text.chars().filter(|&c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}
