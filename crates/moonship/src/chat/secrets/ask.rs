//! A key, a password or a token asked for by the agent of a Terminal: on a
//! card in the chat of its own conversation (`chat/talk/secret.rs`), never in
//! words. `moonship secret ask` waits for the person and says where the key
//! lies; an MCP tool (`mcp/secret.rs`) does the same.
//!
//! The card outlives whoever asked: many agents end a command after two
//! minutes. The same names asked for again go on waiting at the same card,
//! or have what was given meanwhile.

use crate::sys::Waits as _;
use super::super::js::J;
use super::super::{hello_as, journal, reach, talk};
use super::{name_of, valid_name};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

pub const USAGE: &str = r#"usage: moonship secret ask NAME --why WORDS [--url ADDRESS] [--name VARIABLE]
                           [--optional] [--plain] [--wait 20m] [--json]

The person is asked for a key, a password or a token on a card in this chat.
What they give goes into a file that only this account reads and that is gone
after a day; this command prints where that is.

NAME is what they are to give, as "npm token". Several stand on one card, each
with its own --name (as NPM_TOKEN, else made of NAME), --optional where you can
go on without it, and --plain for what is no secret, as a user name.

  moonship secret ask "npm token" --why "to publish orbit"
  moonship secret ask "database user" --plain "database password" --why "to read the tables"

It ends with 0 and the path, or a line NAME=PATH for each of several; with 3 and
"declined"; with 4 and "timed out"; with 5 and "closed", where the turn ended
first. Run it again with the same words where it was ended before that."#;

/// How the command ends where the person said no, where nobody answered, and
/// where the card closed.
const DECLINED: u8 = 3;
const TIMED_OUT: u8 = 4;
const CLOSED: u8 = 5;

/// How long it is tried to come back to a chat that ended the connection, as
/// one does that goes on as another version.
const COMES_BACK: Duration = Duration::from_secs(10);
/// How much later than the card a command gives up by itself.
const LATER: Duration = Duration::from_secs(5);

const NOWHERE: &str = "Nobody can be asked here: this Terminal holds no chat, and no conversation of Claude Code, Codex, Antigravity or Pi that is shown as one. Say what you need and why, and that they save it in a file and tell you where that is. Never ask for the key itself in words.";
const EARLIER: &str = "This chat was begun by a Moonship of before 0.52, which asks for no key; it takes up the new one once it has been quiet for ten minutes. Until then say what you need and why, and that they save it in a file and tell you where that is. Never ask for the key itself in words.";

/// What is asked for.
#[derive(Debug, Default, PartialEq)]
pub struct Wish {
    /// As a card has them: `name`, `id` where one was said, `secret` and
    /// `needed` where they are not so.
    pub fields: Vec<J>,
    pub why: String,
    pub url: String,
    /// For how long the card stands, in seconds.
    pub stands: Option<u64>,
}

/// What came of it.
#[derive(Debug, PartialEq)]
pub enum Came {
    /// The files, each by its key's name.
    Saved(Vec<(String, String)>),
    Declined,
    TimedOut,
    /// The card closed: its turn ended, or the conversation.
    Closed,
    /// Nobody has answered yet, and it stands.
    Waits,
}

impl Wish {
    fn request(&self, key: &str) -> J {
        let mut request = J::obj().with("key", key).with("do", "secret").with("fields", J::Arr(self.fields.clone()));
        for (name, said) in [("why", &self.why), ("url", &self.url)] {
            if !said.is_empty() {
                request.set(name, said.as_str());
            }
        }
        if let Some(stands) = self.stands {
            request.set("stands", stands);
        }
        request
    }
}

/// Asks in the chat of Terminal `terminal`, whose program this process is,
/// and waits: until the card is over, or for `wait` at most.
pub fn asks(terminal: u32, wish: &Wish, wait: Option<Duration>) -> Result<Came, String> {
    asked(terminal, wish, wait, &mut || reach(terminal))
}

fn asked(terminal: u32, wish: &Wish, wait: Option<Duration>, reaches: &mut dyn FnMut() -> Result<UnixStream, String>) -> Result<Came, String> {
    let ends = Instant::now() + wait.unwrap_or_else(|| Duration::from_secs(wish.stands.unwrap_or(talk::STANDS)) + LATER);
    let late = || if wait.is_some() { Came::Waits } else { Came::TimedOut };
    // When the chat ended the connection, and whether it had taken the
    // request before.
    let (mut lost, mut taken) = (None::<Instant>, false);
    loop {
        let line = reaches().and_then(|stream| hello_as(stream, 0, &format!("Terminal {terminal}"), true));
        let mut line = match line {
            Ok(line) => line,
            Err(_) if lost.is_some_and(|lost| lost.elapsed() < COMES_BACK) && Instant::now() < ends => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(_) if taken => return Ok(Came::Closed),
            Err(_) => return Err(NOWHERE.into()),
        };
        let key = journal::new_id()?;
        let answer = (|| {
            use std::io::Write;
            line.writer.write_all(format!("{}\n", wish.request(&key).text()).as_bytes()).ok()?;
            loop {
                let left = ends.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
                line.reader.get_ref().reads_within(Some(left)).ok()?;
                let said = line.next().ok()?;
                if said.str("re") == Some(&key) {
                    return Some(said);
                }
            }
        })();
        match answer {
            Some(answer) => return came(&answer),
            None if Instant::now() >= ends => return Ok(late()),
            None => (lost, taken) = (Some(Instant::now()), true),
        }
    }
}

/// What the chat says came of it.
fn came(answer: &J) -> Result<Came, String> {
    match (answer.str("error"), answer.str("ended")) {
        (Some(talk::A_PERSONS), _) => Err(EARLIER.into()),
        (Some(why), _) => Err(why.to_owned()),
        (None, Some("declined")) => Ok(Came::Declined),
        (None, Some("time")) => Ok(Came::TimedOut),
        (None, Some(_)) => Ok(Came::Closed),
        (None, None) => {
            let saved = answer.get("saved").map(J::members).unwrap_or_default();
            let saved: Vec<(String, String)> = saved.iter().filter_map(|(name, path)| Some((name.clone(), path.as_str()?.to_owned()))).collect();
            if saved.is_empty() { Ok(Came::Closed) } else { Ok(Came::Saved(saved)) }
        }
    }
}

impl Came {
    /// It as JSON, for a program.
    pub fn json(&self) -> J {
        match self {
            Came::Saved(saved) => J::obj().with("status", "saved").with("files", saved.iter().fold(J::obj(), |files, (name, path)| files.with(name, path.as_str()))),
            Came::Declined => J::obj().with("status", "declined"),
            Came::TimedOut => J::obj().with("status", "timed out"),
            Came::Closed => J::obj().with("status", "closed"),
            Came::Waits => J::obj().with("status", "waiting"),
        }
    }

    /// What the agent does now, in words.
    pub fn advice(&self) -> String {
        match self {
            Came::Saved(saved) => {
                let (name, path) = saved.first().map_or(("KEY", ""), |(name, path)| (name.as_str(), path.as_str()));
                format!("Read it inside a command, as {name}=\"$(cat '{path}')\", and never print it. The file is gone after a day.")
            }
            Came::Declined => "The person said no. Do not ask for it again, here or in words: say what cannot be done without it, and go on with the rest.".into(),
            Came::TimedOut => "Nobody gave it in that time. Ask again only once you need it and they are there.".into(),
            Came::Closed => "The card closed as its turn ended. Ask again only if you still need it.".into(),
            Came::Waits => "Nobody has answered yet, and the card stands. Ask again with the same words to go on waiting.".into(),
        }
    }

    fn code(&self) -> u8 {
        match self {
            Came::Saved(_) => 0,
            Came::Declined => DECLINED,
            Came::TimedOut | Came::Waits => TIMED_OUT,
            Came::Closed => CLOSED,
        }
    }
}

/// `90`, `90s`, `20m`, `1h` in seconds.
fn seconds(said: &str) -> Option<u64> {
    let (number, times) = match said.strip_suffix(['s', 'm', 'h']) {
        Some(number) => (number, match said.as_bytes().last()? {
            b's' => 1,
            b'm' => 60,
            _ => 3600,
        }),
        None => (said, 1),
    };
    number.parse::<u64>().ok()?.checked_mul(times).filter(|seconds| (1..=talk::LONGEST).contains(seconds))
}

/// What the words behind `secret ask` ask for, and whether the answer is to
/// be JSON.
fn read(args: &[&str]) -> Result<(Wish, bool), String> {
    let (mut wish, mut json) = (Wish::default(), false);
    let mut args = args.iter();
    while let Some(&word) = args.next() {
        let mut value = || args.next().copied().filter(|value| !value.trim().is_empty()).ok_or_else(|| format!("Say something behind {word}."));
        match word {
            "--why" => value()?.clone_into(&mut wish.why),
            "--url" => value()?.clone_into(&mut wish.url),
            "--wait" => wish.stands = Some(seconds(value()?).ok_or("--wait takes a time up to an hour, as 90s, 20m or 1h.")?),
            "--json" => json = true,
            "--name" | "--optional" | "--plain" => {
                let name = if word == "--name" { Some(value()?) } else { None };
                let field = wish.fields.last_mut().ok_or_else(|| format!("{word} goes behind what it is for: moonship secret ask \"npm token\" {word} …"))?;
                match name {
                    Some(name) if valid_name(name) => field.set("id", name),
                    Some(_) => return Err("--name is letters, digits and underscores, and begins with a letter, as NPM_TOKEN.".into()),
                    None => field.set(if word == "--plain" { "secret" } else { "needed" }, false),
                }
            }
            _ if word.starts_with("--") => return Err(USAGE.into()),
            _ if word.trim().is_empty() => return Err("Say what the person is to give, as \"npm token\".".into()),
            _ => wish.fields.push(J::obj().with("name", word)),
        }
    }
    if wish.fields.is_empty() {
        return Err(USAGE.into());
    }
    if let Some(field) = wish.fields.iter().find(|field| field.get("id").is_none() && field.str("name").and_then(name_of).is_none()) {
        return Err(format!("Give \"{}\" a name of letters and digits too: --name NPM_TOKEN.", field.str("name").unwrap_or_default()));
    }
    if wish.why.is_empty() {
        return Err("Say with --why what it is for, as \"to publish orbit\": the person reads it on the card.".into());
    }
    Ok((wish, json))
}

/// `moonship secret …`: how the command ends.
pub fn run(args: &[&str]) -> Result<u8, String> {
    let rest = match args {
        ["ask", rest @ ..] if !rest.iter().any(|word| matches!(*word, "--help" | "-h")) => rest,
        ["ask", ..] | ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            return Ok(0);
        }
        _ => return Err(USAGE.into()),
    };
    if crate::bridge::selected().is_some() {
        return Err("A key is kept on the computer where the agent runs: run this without --on.".into());
    }
    let (wish, json) = read(rest)?;
    let terminal = crate::cli::terminal_it_needs().ok_or("An agent asks for a key from its own Moonship Terminal.")?;
    // Said first: an agent whose shell ends this reads no more than that.
    eprintln!("The person is asked on a card in this chat. If this command is ended before they answer, run it again with the same words to go on waiting.");
    let came = asks(terminal, &wish, None)?;
    if json {
        println!("{}", came.json().text());
    } else {
        match &came {
            Came::Saved(saved) if saved.len() == 1 && wish.fields.len() == 1 => println!("{}", saved[0].1),
            Came::Saved(saved) => saved.iter().for_each(|(name, path)| println!("{name}={path}")),
            came => println!("{}", came.json().str("status").unwrap_or_default()),
        }
    }
    eprintln!("{}", came.advice());
    Ok(came.code())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    /// Chats one after the other, each on a connection of its own: what each
    /// is asked, and what it says to that; nothing where it ends instead.
    fn chats(said: Vec<Option<&'static str>>) -> (impl FnMut() -> Result<UnixStream, String>, std::sync::mpsc::Receiver<J>) {
        let (tells, heard) = std::sync::mpsc::channel();
        let mut said = said.into_iter();
        let reaches = move || {
            let answer = said.next().ok_or("none")?;
            let (here, there) = UnixStream::pair().unwrap();
            let tells = tells.clone();
            std::thread::spawn(move || {
                let mut lines = BufReader::new(there.try_clone().unwrap()).lines().map_while(Result::ok).filter_map(|line| J::parse(&line));
                let mut there = there;
                assert!(lines.next().unwrap().flag("inside"), "it says first that it is a program");
                assert_eq!(lines.next().unwrap().str("by"), Some("Terminal 7"));
                there.write_all(b"{\"hello\":1,\"version\":\"0.51.0\"}\n{\"state\":{\"phase\":\"working\"}}\n{\"ready\":true}\n").unwrap();
                let request = lines.next().unwrap();
                let key = request.str("key").unwrap().to_owned();
                tells.send(request).unwrap();
                let Some(answer) = answer else { return };
                // Lines for others go by before its own.
                there.write_all(format!("{{\"set\":[]}}\n{{\"re\":\"another\",\"error\":\"no\"}}\n{}\n", answer.replace("KEY", &key)).as_bytes()).unwrap();
                let _ = lines.next();
            });
            Ok(here)
        };
        (reaches, heard)
    }

    fn wish() -> Wish {
        read(&["npm token", "--why", "to publish orbit"]).unwrap().0
    }

    #[test]
    fn it_waits_for_what_became_of_the_card() {
        let path = "/run/user/1000/moonship/secrets/7/0a1b2c3d4e5f/NPM_TOKEN";
        for (says, expected) in [
            (r#"{"re":"KEY","ok":true,"saved":{"NPM_TOKEN":"/run/user/1000/moonship/secrets/7/0a1b2c3d4e5f/NPM_TOKEN"}}"#, Ok(Came::Saved(vec![("NPM_TOKEN".into(), path.into())]))),
            (r#"{"re":"KEY","ok":true,"ended":"declined"}"#, Ok(Came::Declined)),
            (r#"{"re":"KEY","ok":true,"ended":"time"}"#, Ok(Came::TimedOut)),
            (r#"{"re":"KEY","ok":true,"ended":"over"}"#, Ok(Came::Closed)),
            (r#"{"re":"KEY","error":"4 cards wait for the person already."}"#, Err("4 cards wait for the person already.".to_owned())),
        ] {
            let (mut reaches, heard) = chats(vec![Some(says)]);
            assert_eq!(asked(7, &wish(), None, &mut reaches), expected, "{says}");
            let mut request = heard.recv().unwrap();
            request.remove("key");
            assert_eq!(request.text(), r#"{"do":"secret","fields":[{"name":"npm token"}],"why":"to publish orbit"}"#);
        }
    }

    #[test]
    fn it_comes_back_to_a_chat_that_went_on_as_another_program() {
        let (mut reaches, heard) = chats(vec![None, None, Some(r#"{"re":"KEY","ok":true,"ended":"declined"}"#)]);
        assert_eq!(asked(7, &wish(), None, &mut reaches), Ok(Came::Declined));
        assert_eq!(heard.try_iter().count(), 3);
        // Nobody answers for as long as it waits: the card stands on.
        let (mut reaches, _heard) = chats(vec![Some(r#"{"n":1}"#)]);
        assert_eq!(asked(7, &wish(), Some(Duration::from_millis(80)), &mut reaches), Ok(Came::Waits));
    }

    #[test]
    fn where_nobody_can_be_asked_the_agent_is_told_what_to_do_instead() {
        let (mut reaches, _heard) = chats(vec![]);
        assert_eq!(asked(7, &wish(), None, &mut reaches), Err(NOWHERE.into()));
        // A chat of before takes from a program what it always took.
        let refused = format!(r#"{{"re":"KEY","error":"{}"}}"#, talk::A_PERSONS);
        let (mut reaches, _heard) = chats(vec![Some(Box::leak(refused.into_boxed_str()))]);
        assert_eq!(asked(7, &wish(), None, &mut reaches), Err(EARLIER.into()));
    }

    #[test]
    fn what_is_asked_for_is_read_with_what_belongs_to_each() {
        let (wish, json) = read(&["database user", "--plain", "--name", "PG_USER", "database password", "--why", "to read the tables", "certificate", "--optional", "--url", "https://db.example.com", "--wait", "5m", "--json"]).unwrap();
        assert!(json && wish.stands == Some(300) && wish.url == "https://db.example.com" && wish.why == "to read the tables");
        assert_eq!(J::Arr(wish.fields).text(), r#"[{"name":"database user","secret":false,"id":"PG_USER"},{"name":"database password"},{"name":"certificate","needed":false}]"#);
        for (args, says) in [
            (&["--why", "x"][..], "usage:"),
            (&["npm token"], "Say with --why"),
            (&["--name", "A", "npm token", "--why", "x"], "--name goes behind"),
            (&["npm token", "--name", "npm-token", "--why", "x"], "--name is letters"),
            (&["npm token", "--why"], "Say something behind --why."),
            (&["密码", "--why", "x"], "Give \"密码\" a name"),
            (&["npm token", "--why", "x", "--wait", "2h"], "--wait takes a time"),
            (&["npm token", "--why", "x", "--value", "x"], "usage:"),
            (&[" ", "--why", "x"], "Say what the person is to give"),
        ] {
            assert!(read(args).unwrap_err().starts_with(says), "{args:?}: {:?}", read(args));
        }
        for (said, is) in [("90", Some(90)), ("90s", Some(90)), ("20m", Some(1200)), ("1h", Some(3600)), ("61m", None), ("0", None), ("m", None), ("", None), ("-5", None), ("99999999999999999999h", None)] {
            assert_eq!(seconds(said), is, "{said}");
        }
    }

    #[test]
    fn what_it_says_leads_to_no_key_in_words() {
        let saved = Came::Saved(vec![("NPM_TOKEN".into(), "/s/NPM_TOKEN".into())]);
        assert_eq!(saved.advice(), "Read it inside a command, as NPM_TOKEN=\"$(cat '/s/NPM_TOKEN')\", and never print it. The file is gone after a day.");
        assert_eq!(saved.json().text(), r#"{"status":"saved","files":{"NPM_TOKEN":"/s/NPM_TOKEN"}}"#);
        let codes: Vec<u8> = [saved, Came::Declined, Came::TimedOut, Came::Closed].iter().map(Came::code).collect();
        assert_eq!(codes, [0, 3, 4, 5]);
        assert!(Came::Declined.advice().contains("Do not ask for it again, here or in words"));
    }
}
