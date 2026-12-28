//! A server that the pages it brings for its tools (`mcp_list::apps`) call
//! tools of: begun as a try of it begins it, with the first call, and kept
//! for the next ones, as what one call did may stand only in it. It ends once
//! nobody called for a while. Each has a thread of its own, on which its
//! calls go one after another.
//!
//! Whether one may be called at all is asked before (`chat::talk`). Here is
//! only looked whether the server has such a tool for its pages: one that is
//! there for the agent alone is none of theirs.

use super::super::apps::called;
use super::{Around, No, Over, Secrets, Server, WITHIN, Way, Within, given_to, greet, home, variable, with};
use crate::chat::js::J;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long a call may take, and how long a server waits for the next one.
const CALL: Duration = Duration::from_secs(120);
const IDLE: Duration = Duration::from_secs(10 * 60);
const MOST_PAGES: usize = 20;

struct Asked {
    tool: String,
    given: J,
    tell: Sender<Result<J, String>>,
}

/// One that is there: the server as it was begun, and the way to it.
struct Serves {
    server: Server,
    calls: Sender<Asked>,
}

static SERVING: Mutex<Vec<Serves>> = Mutex::new(Vec::new());

/// Calls `tool` of `server`, as an agent names both, with what it is `given`:
/// what it gave comes later, or why it gave nothing.
pub fn call(server: &str, tool: &str, given: J) -> Receiver<Result<J, String>> {
    let (tell, told) = channel();
    let list = super::super::path().and_then(|path| super::super::read_at(&path).ok()).unwrap_or_default();
    let Some(of) = list.servers.into_iter().find(|of| called(&of.name) == called(server)) else {
        let _ = tell.send(Err(format!("{server} is no longer among the MCP servers here.")));
        return told;
    };
    let mut asked = Asked { tool: tool.to_owned(), given, tell };
    let mut serving = SERVING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(at) = serving.iter().position(|one| one.server.name == of.name) {
        // One that was changed since is begun anew.
        let same = serving[at].server.runs == of.runs && serving[at].server.values == of.values;
        match if same { serving[at].calls.send(asked) } else { Err(std::sync::mpsc::SendError(asked)) } {
            Ok(()) => return told,
            Err(back) => {
                asked = back.0;
                serving.remove(at);
            }
        }
    }
    let (calls, comes) = channel();
    let _ = calls.send(asked);
    let server = of.clone();
    let begun = std::thread::Builder::new().name("mcp-pages".into()).spawn(move || match home() {
        Ok(home) => serve(&server, &Around { has: &|server| given_to(server, &home), variable: &variable }, WITHIN, IDLE, &comes),
        Err(why) => comes.try_iter().for_each(|asked| drop(asked.tell.send(Err(why.clone())))),
    });
    // Where no thread was to be had the caller hears that nobody answers.
    if begun.is_ok() {
        serving.push(Serves { server: of, calls });
    }
    told
}

/// Does the `calls` there are of `server`, and those that come, until none
/// does for as long as `idle`.
fn serve(server: &Server, around: &Around, within: Within, idle: Duration, calls: &Receiver<Asked>) {
    let mut first = None;
    while let Some(asked) = first.take().or_else(|| calls.recv_timeout(idle).ok()) {
        // Who waits for the call that is under way.
        let mut waits = asked.tell.clone();
        let began = with(server, around, within, |way, secrets| {
            let until = Instant::now() + within.all;
            let greeted = greet(way, until, until.min(Instant::now() + within.discover))?;
            let theirs = tools(way, &greeted, until)?;
            let mut next = Some(asked);
            loop {
                let asked = match next.take() {
                    Some(asked) => asked,
                    None => match calls.recv_timeout(idle) {
                        Ok(asked) => asked,
                        Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return Ok(()),
                    },
                };
                waits = asked.tell.clone();
                if !theirs.iter().any(|tool| *tool == asked.tool) {
                    let _ = asked.tell.send(Err(format!("{} has no tool {} for its pages.", server.name, asked.tool)));
                    continue;
                }
                let params = J::obj().with("name", asked.tool.as_str()).with("arguments", asked.given);
                match way.ask("tools/call", greeted.params(params), Instant::now() + CALL) {
                    Ok(result) => drop(asked.tell.send(Ok(result))),
                    // Its own words of what is wrong with the call: it goes on.
                    Err(No::Error(_, words, _)) if !words.trim().is_empty() => drop(asked.tell.send(Err(secrets.dotted(&super::line(&words))))),
                    // What comes of a call that took too long would be taken
                    // for the next one's: it is begun anew for that.
                    Err(no) => return Err(no),
                }
            }
        });
        match began {
            Ok(()) => return,
            Err(over) => {
                let _ = waits.send(Err(why(server, over, around)));
            }
        }
        // Those that came meanwhile have it begun anew.
        first = calls.try_recv().ok();
    }
}

fn why(server: &Server, over: Over, around: &Around) -> String {
    match over {
        Over::SignIn => format!("{} asks for a sign-in that only the agent has: ask the agent.", server.name),
        Over::Failed { why, .. } => format!("{}: {}", server.name, super::super::cut(&Secrets::of(server, around.variable).dotted(&why), super::MOST_WHY)),
    }
}

/// The names of the tools a page of the server may call.
fn tools(way: &mut dyn Way, greeted: &super::Greeted, until: Instant) -> Result<Vec<String>, No> {
    let (mut all, mut cursor) = (Vec::new(), None::<String>);
    for _ in 0..MOST_PAGES {
        let asks = cursor.take().map_or_else(J::obj, |cursor| J::obj().with("cursor", cursor));
        let page = way.ask("tools/list", greeted.params(asks), until)?;
        all.extend(page.arr("tools").iter().filter(|tool| super::super::apps::is_open_to_pages(tool)).filter_map(|tool| tool.str("name").map(str::to_owned)));
        match page.str("nextCursor").filter(|next| !next.is_empty()) {
            Some(next) => cursor = Some(next.to_owned()),
            None => break,
        }
    }
    Ok(all)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Asks `server` for each of `calls` one after another, as pages do.
    pub fn each(server: &Server, around: &Around, within: Within, calls: &[(&str, J)]) -> Vec<Result<J, String>> {
        let (ask, comes) = channel();
        let told: Vec<_> = calls
            .iter()
            .map(|(tool, given)| {
                let (tell, told) = channel();
                ask.send(Asked { tool: (*tool).to_owned(), given: given.clone(), tell }).unwrap();
                told
            })
            .collect();
        drop(ask);
        serve(server, around, within, Duration::from_secs(5), &comes);
        told.into_iter().map(|told| told.recv().unwrap()).collect()
    }
}
