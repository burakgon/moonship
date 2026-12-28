//! A conversation in its agent's own program goes on in another folder, in the
//! same Terminal, and comes back. Claude Code is told to with its own command,
//! and is the same program all along. The others are put to sleep and woken
//! there, with all of the conversation where their program can take it up in
//! another folder, else with a summary of it as their first words. What such a
//! program asks as it begins, as whether it may work there, it asks in its
//! Terminal. The Core sees it there and tells its list, whether or not whoever
//! asked still waits.
use super::*;
use crate::agents::Agent;
use crate::asleep::{self, Lost};
use crate::chat::{self, Came};

/// How often it is looked at how far one is.
const LOOK: Duration = Duration::from_millis(150);
/// How long whoever asked waits for it: it goes on all the same.
const WAITS: Duration = Duration::from_secs(45);
/// How long one that sleeps has to be awake.
const WAKES: Duration = Duration::from_secs(30);
/// What may be lost as one begins again: what runs was named before, and the
/// rest is not of the conversation. That nobody can see what is typed there is
/// said first ([`unseen`]).
const KNOWING: [&str; 3] = ["runs", "words", "mode"];

/// It goes where `plan` says, which is made by now and goes again where it does
/// not get there.
pub(super) fn turn(core: &mut UnixStream, stands: &Stands, talks: &Talks, key: &str, plan: &Plan) -> Result<Turned, String> {
    let id = stands.terminal().to_string();
    if plan.stays {
        return gone(core, stands, key, plan);
    }
    let sets_out = || {
        if talks.agent != "claude" {
            let told = begins(core, stands, talks, plan)?;
            return exchange(core, false, &["turn-wakes", &id, key, &told.text()]).map(|_| None);
        }
        awake(core, stands)?;
        Ok(Some(chat::goes(stands.terminal(), &plan.folder)?))
    };
    match { sets_out } () {
        Ok(Some(Came::There)) => return gone(core, stands, key, plan),
        Ok(Some(Came::Asks)) => drop(exchange(core, false, &["turn-waits", &id, key, &J::obj().with("plan", plan.json()).text()])?),
        Ok(None) => {}
        Err(why) => {
            unmake(&plan.json());
            return Err(why);
        }
    }
    follow(core, &id, key)
}

/// How far the one is that went by `key`: there, or that it asks something
/// first; an error is why it is where it was.
pub(super) fn follow(core: &mut UnixStream, id: &str, key: &str) -> Result<Turned, String> {
    let until = Instant::now() + WAITS;
    loop {
        let stands = Stands::of(core, id)?;
        if let Some(turned) = stands.went_by(key) {
            return Ok(turned);
        }
        let way = stands.way(key).ok_or(crate::projects::CHECK)?;
        if let Some(why) = way.str("failed").filter(|why| !why.is_empty()) {
            return Err(why.to_owned());
        }
        if way.flag("asks") || Instant::now() >= until {
            return Ok(Turned { asks: true, terminal: stands.terminal(), id: String::new(), with: Vec::new(), warning: String::new() });
        }
        std::thread::sleep(LOOK);
    }
}

/// It comes back from where it went.
pub(super) fn undo(core: &mut UnixStream, stands: &Stands) -> Result<(), String> {
    let id = stands.terminal().to_string();
    let went = stands.told.get("went").cloned().ok_or(super::super::turn::NO_WAY_BACK)?;
    let from = went.get("moved").and_then(|moved| moved.str("from")).unwrap_or_default().to_owned();
    let key = chat::journal_id();
    let back = |core: &mut UnixStream| {
        let went = J::parse(&exchange(core, false, &["turn-back", &id])?).ok_or(super::super::CHECK)?;
        clean(core, &went);
        Ok(())
    };
    match went.get("again").filter(|again| again.get("command").is_some()) {
        // Its program was where it is all along.
        None if stands.went_nowhere() => return back(core),
        None => {
            awake(core, stands)?;
            // Until it is there nothing it does is a going on.
            exchange(core, false, &["turn-begins", &id, &key])?;
            match chat::goes(stands.terminal(), &from)? {
                Came::There => return back(core),
                Came::Asks => drop(exchange(core, false, &["turn-waits", &id, &key, "{}"])?),
            }
        }
        Some(again) => {
            sleeps(core, stands)?;
            drop(exchange(core, false, &["turn-wakes", &id, &key, &again.text()])?);
        }
    }
    let until = Instant::now() + WAITS;
    loop {
        let stands = Stands::of(core, &id)?;
        if stands.told.get("went").is_none() {
            return Ok(());
        }
        match stands.way(&key).map(|way| (way.str("failed").unwrap_or_default().to_owned(), way.flag("asks"))) {
            Some((why, _)) if !why.is_empty() => return Err(why),
            // The Terminal shows what it asks.
            Some((_, true)) | None => return Ok(()),
            _ if Instant::now() >= until => return Ok(()),
            _ => std::thread::sleep(LOOK),
        }
    }
}

/// One that sleeps is awake before anything is typed there.
fn awake(core: &mut UnixStream, stands: &Stands) -> Result<(), String> {
    let id = stands.terminal();
    if stands.told.get("asleep").is_none() {
        return Ok(());
    }
    asleep::wake(core, &[id]);
    let until = Instant::now() + WAKES;
    while Instant::now() < until {
        std::thread::sleep(LOOK);
        let now = Stands::of(core, &id.to_string())?;
        if now.told.get("asleep").is_none() && now.told.flag("talks") {
            return Ok(());
        }
    }
    Err(format!("It did not wake in {} seconds.", WAKES.as_secs()))
}

/// Its program ends, as of one that sleeps: how it is woken where it was.
fn sleeps(core: &mut UnixStream, stands: &Stands) -> Result<J, String> {
    let id = stands.terminal();
    let knowing: Vec<&str> = KNOWING.into_iter().chain(stands.knows.then_some("unseen")).collect();
    let told = asleep::put(core, &[id], &knowing);
    if let Some((_, lost)) = told.asks.first() {
        return Err(match lost.first() {
            Some(Lost::Typed) => "There is unsent text in the Terminal's own prompt.".into(),
            Some(Lost::Unseen) => unseen(core, stands),
            _ => "It goes on by itself later.".into(),
        });
    }
    if let Some((_, why)) = told.stays.first() {
        return Err(asleep::why_awake(why).to_owned());
    }
    Stands::of(core, &id.to_string())?.told.get("again").cloned().ok_or_else(|| super::super::CHECK.into())
}

/// Has its program end, and says how it begins again where `plan` says: what
/// `turn-wakes` is told.
fn begins(core: &mut UnixStream, stands: &Stands, talks: &Talks, plan: &Plan) -> Result<J, String> {
    let pid = stands.told.num("pid").unwrap_or_default() as i32;
    let session = stands.told.str("session").unwrap_or_default();
    // While its program is there to say where it keeps its own.
    let file = (talks.agent == "pi").then(|| chat::pi_file(pid, session, &talks.root)).flatten();
    let again = sleeps(core, stands)?;
    let words = |name: &str| again.arr(name).iter().filter_map(J::as_str).map(str::to_owned).collect::<Vec<_>>();
    let (mut command, mut given) = (words("command"), words("words"));
    let list = |words: Vec<String>| J::Arr(words.into_iter().map(J::from).collect());
    let mut json = plan.json();
    let mut told = J::obj().with("folder", plan.folder.as_str());
    match talks.agent.as_str() {
        // It asks which of the two folders it is to work in, unless it is told.
        "codex" => {
            given = without_folder(given);
            given.extend(["-C".to_owned(), plan.folder.clone()]);
            told.set("there", again.flag("there"));
            told.set("session", session);
        }
        // It begins a copy of all of it, in a file beside the others there.
        "pi" => {
            let file = file.ok_or("Pi has no record of this conversation on this computer.")?;
            let new = chat::new_session();
            let kept = command.split_off(command.len().min(3));
            command = ["pi", "--session-id", &new, "--fork", &file.to_string_lossy()].map(str::to_owned).into_iter().chain(kept).collect();
            told.set("session", new);
        }
        name => {
            let agent = Agent::offered(name).or_else(|| (name == "antigravity").then_some(Agent::Antigravity)).ok_or(UNKNOWN)?;
            let summary = chat::moved_brief(&talks.name, &talks.root, &plan.folder, talks.items());
            command = vec![agent.name().to_owned(), format!("--prompt-interactive={summary}")];
            json.set("begins", true);
        }
    }
    Ok(told.with("command", list(command)).with("words", list(given)).with("plan", json))
}

/// The `words` a Codex was started with, without the folder it was to work in.
fn without_folder(words: Vec<String>) -> Vec<String> {
    let mut kept = Vec::new();
    let mut words = words.into_iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "-C" | "--cd" => drop(words.next()),
            _ if word.starts_with("--cd=") || word.starts_with("-C") => {}
            _ => kept.push(word),
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_codex_is_told_of_one_folder_alone() {
        let kept = |words: &[&str]| without_folder(words.iter().map(|word| (*word).to_owned()).collect());
        assert_eq!(kept(&["-m", "gpt-5.5", "-C", "/home/dev", "--search"]), ["-m", "gpt-5.5", "--search"]);
        assert_eq!(kept(&["--cd=/home/dev", "-C/home/dev", "--cd", "/x"]), Vec::<String>::new());
    }
}
