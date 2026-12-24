//! `moonship sleep` and `moonship wake`, and what a shell asks once an agent
//! that woke in it has ended.
use super::{Lost, NO_ROOM, NO_TIME, Told, memory, refusal, why_awake};
use crate::agents::Agent;
use crate::chat::js::J;
use crate::wire::{Reply, Request};
use crate::{bridge, cli, projects};
use std::time::{Duration, Instant};

const USE_SLEEP: &str = "use sleep <id>... [--anyway] or sleep --quiet";
const USE_WAKE: &str = "use wake <id>...";
const OLDER: &str = "The Moonship on that computer is older and puts no agent to sleep: update it, or reconnect it if you have.";

/// Asks the computer these commands are for.
fn ask(words: &[&str]) -> Result<String, String> {
    let there = bridge::selected().is_some();
    projects::run(cli::connect().map_err(|e| e.to_string())?, there, words).map_err(|reason| if there && reason == projects::UNKNOWN { OLDER.into() } else { reason })
}

/// The Terminals named, as the words between Moonship's parts have them.
fn list(ids: &[&str], usage: &str) -> Result<String, String> {
    if ids.is_empty() {
        return Err(usage.into());
    }
    let ids = ids.iter().map(|id| id.parse::<u32>().map(|id| id.to_string()).map_err(|_| format!("not a terminal id: {id}")));
    Ok(ids.collect::<Result<Vec<_>, _>>()?.join(","))
}

/// `moonship sleep <id>... [--anyway]` and `moonship sleep --quiet`: tells of
/// each what came of it. The code to leave with: 1 where one that was named
/// stays awake.
pub fn sleep(args: &[&str]) -> Result<u8, String> {
    let (anyway, ids): (Vec<&str>, Vec<&str>) = args.iter().partition(|arg| **arg == "--anyway");
    let quiet = ids == ["--quiet"];
    let text = if quiet && anyway.is_empty() {
        ask(&["sleep", "quiet"])?
    } else if anyway.is_empty() {
        ask(&["sleep", &list(&ids, USE_SLEEP)?])?
    } else {
        ask(&["sleep", &list(&ids, USE_SLEEP)?, "knowing", &Lost::KINDS.join(",")])?
    };
    let told = Told::read(&text).ok_or("Moonship answered oddly.")?;
    println!("{}", words(&told, quiet));
    Ok(u8::from(!quiet && !(told.asks.is_empty() && told.stays.is_empty())))
}

/// What is said of what came of it, a line for each.
fn words(told: &Told, quiet: bool) -> String {
    let mut lines: Vec<String> = told.slept.iter().map(|(id, _)| format!("Terminal {id} is asleep.")).collect();
    lines.extend(memory(told.slept.iter().map(|(_, freed)| freed).sum()).map(|memory| format!("About {memory} is free again.")));
    for (id, lost) in &told.asks {
        lines.push(format!("Terminal {id} stays awake, because something would be lost:"));
        lines.extend(lost.iter().map(|lost| format!("  {}", lost.line(&format!("Terminal {id}")))));
    }
    if !told.asks.is_empty() && !quiet {
        lines.push("With --anyway it is put to sleep all the same.".into());
    }
    // Of all of them, only what somebody has to do something about.
    let stays = told.stays.iter().filter(|(_, why)| !quiet || matches!(why.as_str(), NO_ROOM | NO_TIME));
    lines.extend(stays.map(|(id, why)| format!("Terminal {id} stays awake. {}", why_awake(why).trim_end_matches(" It stays awake."))));
    if lines.is_empty() {
        lines.push("No quiet agent here can be put to sleep.".into());
    }
    lines.join("\n")
}

/// `moonship wake <id>...`: fails for one that is not there.
pub fn wake(args: &[&str]) -> Result<(), String> {
    let ids = list(args, USE_WAKE)?;
    let told = J::parse(&ask(&["wake", &ids])?).unwrap_or_default();
    let wakes: Vec<String> = told.arr("waking").iter().filter_map(J::as_num).map(|id| (id as u32).to_string()).collect();
    match ids.split(',').find(|id| !wakes.iter().any(|woke| woke == id)) {
        Some(id) => Err(format!("no terminal {id}")),
        None => Ok(()),
    }
}

/// Whether text can be typed into Terminal `id`: where its agent sleeps, or
/// has not come back yet, it would reach nobody.
pub fn awake(id: u32) -> Result<(), String> {
    let Ok(Reply::Agents { agents }) = cli::ask(&Request::Status) else { return Ok(()) };
    let Some(agent) = agents.iter().find(|agent| agent.id == id && agent.status == "asleep") else { return Ok(()) };
    let why = refusal(Agent::offered(&agent.app).map_or("The agent", Agent::title), id);
    // What wakes it from here, where it is another computer's.
    Err(bridge::selected().map_or(why.clone(), |there| why.replace("moonship wake", &format!("moonship --on {} wake", there.name))))
}

/// How long the Core may be away, as while another version takes over, or not
/// know the question, as one of before.
const AWAY: Duration = Duration::from_secs(10);

/// `moonship after-wake ID CODE SHELL...`: what the sh does that started an
/// agent which slept, once that ended with `code`. The shell it was typed in
/// before follows it where it was back in its conversation; else the Terminal
/// ends with it, and its agent sleeps on.
pub fn after_wake(id: &str, code: &str, shell: &[&str]) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let [program, args @ ..] = shell else { return Err("no shell".into()) };
    let until = Instant::now() + AWAY;
    let back = loop {
        let asked = cli::local_connection(false).ok().flatten().map(|mut core| projects::access_with(&mut core, &["woke", id]));
        match asked {
            Some(Ok(told)) => break told != "no",
            _ if Instant::now() >= until => break true,
            _ => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    if !back {
        std::process::exit(code.parse().unwrap_or(1));
    }
    Err(format!("Could not start {program}. {}", std::process::Command::new(program).args(args).exec()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asleep::{NOT_ONE, WORKING};

    #[test]
    fn what_came_of_it_is_said_of_each_terminal_and_of_all_at_once_only_what_matters() {
        let told = Told { slept: vec![(7, 640 << 20), (9, 0)], asks: vec![(11, vec![Lost::Typed, Lost::Loop])], stays: vec![(12, WORKING.into()), (13, NO_ROOM.into())] };
        let slept = "Terminal 7 is asleep.\nTerminal 9 is asleep.\nAbout 640 MB is free again.\n";
        let asks = "Terminal 11 stays awake, because something would be lost:\n  What you typed in “Terminal 11” and did not send is lost.\n  Its loop ends. Type /loop again once it is awake.\n";
        let full = "Terminal 13 stays awake. There is no room to keep its screen.";
        assert_eq!(words(&told, false), format!("{slept}{asks}With --anyway it is put to sleep all the same.\nTerminal 12 stays awake. It is working.\n{full}"));
        assert_eq!(words(&told, true), format!("{slept}{asks}{full}"));
        assert_eq!(words(&Told::default(), true), "No quiet agent here can be put to sleep.");
        assert_eq!(words(&Told { stays: vec![(3, NOT_ONE.into())], ..Told::default() }, false), "Terminal 3 stays awake. There is no agent in it that can sleep.");
    }

    #[test]
    fn terminals_are_named_by_their_numbers() {
        assert_eq!(list(&["7", "9"], USE_WAKE), Ok("7,9".into()));
        assert_eq!(list(&["7", "--now"], USE_WAKE), Err("not a terminal id: --now".into()));
        assert_eq!(list(&[], USE_WAKE), Err(USE_WAKE.into()));
    }
}
