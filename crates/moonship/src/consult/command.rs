//! The command answering an Agent and the interactive program in a Helper.
use super::{Call, Question, State, Turn, receipt};
use crate::json::quoted;
use crate::wire::{Reply, Request};
use std::io::{self, Read};
use std::time::{Duration, Instant};

/// Reissue a read or a keyed change lost during a Core restart. The
/// Keeper keeps the Terminal, the receipt and the outstanding question.
pub(super) fn exchange(call: Call) -> Result<Vec<Turn>, String> {
    let request = Request::Consult(call);
    for attempt in 0..50 {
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
            _ => (),
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    Err("lost the Moonship connection".into())
}

pub(super) fn one(call: Call) -> Result<Turn, String> {
    exchange(call)?.pop().ok_or_else(|| "the Core returned no receipt".to_owned())
}

fn get(id: &str) -> Result<Turn, String> {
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

fn json(t: &Turn) -> String {
    let q = &t.question;
    format!(
        r#"{{"id":{},"terminal":{},"parent":{},"agent":{},"model":{},"turn":{},"user":{},"task":{},"state":{},"message":{},"answer":{}}}"#,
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

pub(super) fn submit(question: Question) -> Result<Turn, String> {
    question.check()?;
    let env = match question.target()? {
        super::Target::Helper(_) => vec![],
        super::Target::Program(_) if crate::bridge::selected().is_some() => vec![],
        super::Target::Program(name) if crate::directory::program(name).is_none() => {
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
    one(Call::Ask { question, env })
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
    let send = matches!(cmd, "ask" | "assign");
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
            "--parent" if send => q.parent = crate::terminal_id(value()?)?,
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
        ("history", [id]) => {
            let turns = exchange(Call::Get { id: (*id).into(), history: true })?;
            if as_json {
                println!("[{}]", turns.iter().map(json).collect::<Vec<_>>().join(","));
            } else {
                for t in turns {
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
            submit(q)?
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
    } else if turn.pending() {
        eprintln!("still working, continue with moonship answer {}", turn.id);
    } else if turn.state == State::Answered {
        println!("{}", clean(&turn.answer));
    } else {
        eprintln!("{} @{}  ·  {}", turn.question.agent, turn.terminal, clean(&turn.answer));
    }
    Ok(match turn.state {
        State::Answered => 0,
        State::Running | State::Queued => 2,
        State::Failed | State::Cancelled => 1,
    })
}

/// A provider cannot print terminal control sequences, change the title,
/// forge Status or write to the clipboard through a reply.
pub(super) fn clean(text: &str) -> String {
    text.chars().filter(|&c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}
