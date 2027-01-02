//! A start whose folder is not there yet, as a person has it: its chat or its
//! Terminal is there from the press on and takes what is written meanwhile,
//! asks whether they trust the folder once that is there, and then becomes
//! what was ordered, with all of it as its first words. What an agent was
//! given is what its stand-in wrote down.
use super::begin::{RECORD, key, said_by_git};
use super::coming::{arrives, becomes, clone, coming, gated, opens, told};
use super::*;
use std::fs;
use std::io::{BufRead, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc;

/// Another number each time, for the key of a request.
fn next() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A window or a phone at the chat of a Terminal, called `by`.
pub struct Talker {
    relay: Child,
    input: Option<ChildStdin>,
    lines: mpsc::Receiver<String>,
}

impl Talker {
    #[track_caller]
    pub fn at(host: &Host, terminal: u64, by: &str) -> (Self, String) {
        begins(host, terminal);
        let mut relay = host.command(&["chat", "connect", &terminal.to_string()]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let out = std::io::BufReader::new(relay.stdout.take().unwrap());
        let (tell, lines) = mpsc::channel();
        std::thread::spawn(move || out.lines().map_while(Result::ok).try_for_each(|line| tell.send(line)));
        let mut talker = Self { input: relay.stdin.take(), relay, lines };
        writeln!(talker.input.as_mut().unwrap(), r#"{{"hello":1,"app":"test","by":"{by}","last":80}}"#).unwrap();
        let first = talker.until(|line| line.starts_with(r#"{"ready":true"#));
        (talker, first)
    }

    /// All it hears until a line that `wanted` takes, with that.
    #[track_caller]
    pub fn until(&mut self, wanted: impl Fn(&str) -> bool) -> String {
        let mut heard = String::new();
        loop {
            let Ok(line) = self.lines.recv_timeout(patience::PATIENCE) else { panic!("it was never told: {heard}") };
            let done = wanted(&line);
            heard = heard + &line + "\n";
            if done {
                return heard;
            }
        }
    }

    /// Asks `request`, and all it hears until a line that `wanted` takes: that
    /// may come before the answer.
    #[track_caller]
    pub fn until_after(&mut self, request: &str, wanted: impl Fn(&str) -> bool) -> String {
        writeln!(self.input.as_mut().unwrap(), r#"{{"key":"after-{}",{}"#, next(), &request[1..]).unwrap();
        self.until(wanted)
    }

    /// The answer to `request`.
    #[track_caller]
    pub fn ask(&mut self, request: &str) -> String {
        let key = format!("asked-{}", next());
        writeln!(self.input.as_mut().unwrap(), r#"{{"key":"{key}",{}"#, &request[1..]).unwrap();
        let re = format!(r#""re":"{key}""#);
        self.until(|line| line.contains(&re)).lines().last().unwrap().to_owned()
    }

    #[track_caller]
    pub fn does(&mut self, request: &str) -> String {
        let answer = self.ask(request);
        assert!(answer.contains(r#""ok":true"#), "{request}: {answer}");
        answer
    }

    /// A file `name` of `bytes`, which are `data`, as a phone or a window sends
    /// one: its id.
    #[track_caller]
    fn gives(&mut self, name: &str, bytes: usize, data: &str) -> String {
        let id = field(&self.does(&format!(r#"{{"do":"file","name":"{name}","type":"text/plain","bytes":{bytes}}}"#)), "file").to_owned();
        self.does(&format!(r#"{{"do":"part","file":"{id}","data":"{data}"}}"#));
        id
    }

    /// The id of the message `text`, sent now.
    #[track_caller]
    pub fn sends(&mut self, text: &str) -> String {
        field(&self.does(&format!(r#"{{"do":"send","text":"{text}","when":"after"}}"#)), "id").to_owned()
    }
}

impl Drop for Talker {
    fn drop(&mut self) {
        drop(self.input.take());
        let _ = self.relay.wait();
    }
}

/// What stands in `terminal`, for a test that fell.
fn screen(host: &Host, terminal: u64) -> String {
    let read = host.run(&["read", &terminal.to_string()]);
    String::from_utf8_lossy(&[read.stdout, read.stderr].concat()).into_owned()
}

/// Until `terminal`, whose stand-in is `RECORD`, has started: the folder it
/// did so in.
#[track_caller]
fn runs(host: &Host, terminal: u64) -> String {
    let ready = host.0.join(format!("{terminal}.ready"));
    assert!(comes(|| filled(&ready)), "it never started: {}", screen(host, terminal));
    fs::read_to_string(ready).unwrap().trim_end().to_owned()
}

/// What the chat of `terminal` shows to one that opens it now: its items and
/// its state.
#[track_caller]
pub fn shown(host: &Host, terminal: u64) -> String {
    Talker::at(host, terminal, "Another").1
}

/// Until the chat of `terminal` shows `words`: all it shows then.
#[track_caller]
pub fn shows(host: &Host, terminal: u64, words: &str) -> String {
    let mut last = String::new();
    // Its program begins anew in the middle of it.
    let found = comes(|| {
        last = String::from_utf8_lossy(&host.run(&["chat", "read", &terminal.to_string(), "--json"]).stdout).into_owned();
        last.contains(words)
    });
    assert!(found, "{words} never came: {last} {} {}", shown(host, terminal), screen(host, terminal));
    last
}

/// The state in what a chat shows.
pub fn state(shown: &str) -> &str {
    shown.rsplit_once(r#""state":{"#).unwrap_or_else(|| panic!("no state: {shown}")).1
}

/// The card that asks about the folder, by its id.
#[track_caller]
pub fn card(shown: &str) -> String {
    shown.split_once(r#""asks":["trust-"#).map(|(_, id)| format!("trust-{}", id.split('"').next().unwrap())).unwrap_or_else(|| panic!("nobody is asked: {shown}"))
}

/// `, "start": …` of an order: `agent` with `words`, and `more` beside them.
fn start(agent: &str, words: &str, more: &str) -> String {
    format!(r#","start":{{"agent":"{agent}","words":"{words}"{more}}}"#)
}

/// A computer that clones over the gate, with stand-ins for Claude Code and
/// Codex.
fn at_the_gate() -> Host {
    let host = gated();
    host.install("bin/claude", include_str!("../chat/claude.pl"));
    host.install("bin/codex", RECORD);
    host
}

#[test]
fn what_is_written_while_a_repository_is_cloned_waits_and_goes_as_one_once_its_folder_is_trusted() {
    let host = at_the_gate();
    let folder = host.0.join("Developer/gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &start("chat:claude", "Read the README", ""))]);
    let (id, terminal) = (field(&said, "id").to_owned(), integer(&said, "terminal"));
    assert!(said.contains(r#""state":"coming""#), "{said}");
    let row = coming(&host);
    assert!(row.contains(&format!(r#""id":"{id}""#)) && row.contains(&format!(r#""terminal":{terminal}"#)) && row.contains(r#""words":true"#), "{row}");
    // The chat is there at once, and says what goes on.
    let (mut mac, first) = Talker::at(&host, terminal, "This Mac");
    let now = state(&first);
    assert!(now.contains(r#""held":"clone""#) && now.contains(&format!(r#""clone":{{"address":"github.com/charm/gum","folder":"{}","percent":0"#, folder.display())), "{first}");
    assert!(now.contains(r#""stop""#) && now.contains(r#""change""#), "{first}");
    assert!(first.contains(r#""text":"Read the README""#) && first.contains(r#""state":"waiting""#), "{first}");
    // What comes after it waits behind it; one is changed on a phone.
    let (mut phone, _) = Talker::at(&host, terminal, "iPhone");
    let second = mac.sends("Then run the tests");
    mac.sends("And tell me what you think");
    phone.does(&format!(r#"{{"do":"change","id":"{second}","by":"iPhone"}}"#));
    assert!(shown(&host, terminal).contains(r#""changing":{"by":"iPhone"}"#));
    assert!(mac.ask(&format!(r#"{{"do":"change","id":"{second}","by":"This Mac"}}"#)).contains("It is being changed on iPhone."));
    let told_now = told(&host, &id);
    assert!(told_now.contains(r#""said":["Read the README","Then run the tests","And tell me what you think"]"#), "{told_now}");
    // It is there: the folder is asked about, and stands with its address.
    opens(&host, "gate");
    let asked = mac.until(|line| line.contains(r#""held":"trust""#));
    let ask = card(&asked);
    assert!(asked.contains(r#""title":"Do you trust this folder?""#) && asked.contains(&format!(r#""folder":"{}","address":"github.com/charm/gum""#, folder.display())), "{asked}");
    assert!(asked.contains(&format!(r#""text":"Cloned charm/gum to ~/Developer/gum","of":"clone","clone":{{"address":"github.com/charm/gum","folder":"{}"}}"#, folder.display())), "{asked}");
    assert!(coming(&host).contains(r#""state":"trust""#));
    assert!(!host.0.join("claude.log").exists(), "it started before anybody said yes");
    // Whoever says yes, nothing goes while one of them is being changed.
    let trusted = mac.does(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#));
    assert!(!trusted.is_empty());
    until(|| state(&shown(&host, terminal)).contains(r#""held":"edit""#));
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!host.0.join("claude.log").exists());
    phone.does(&format!(r#"{{"do":"edit","id":"{second}","text":"Then run all the tests"}}"#));
    let read = shows(&host, terminal, r#""end":"done""#);
    assert!(read.contains(r#"You said: Read the README\n\nThen run all the tests\n\nAnd tell me what you think"#), "{read}");
    // Once, in the folder, in the row of the project.
    let log = fs::read_to_string(host.0.join("claude.log")).unwrap();
    // What it is asked for its models alone is no start of it.
    assert_eq!(log.lines().filter(|line| line.starts_with("argv ") && !line.contains("--no-session")).count(), 1, "{log}");
    assert!(coming(&host).is_empty());
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(&format!(r#""id":"{id}""#)) && list.contains(r#""project":"gum""#), "{list}");
    assert!(shown(&host, terminal).contains(&format!(r#""folder":"{}""#, folder.display())));
    // The press is answered as before, by what became of it.
    let again = host.ok(&["projects", "begin", &key(1), "{}"]);
    assert!(again.contains(r#""state":"there""#) && integer(&again, "terminal") == terminal, "{again}");
    // The next chat there asks nobody again.
    let next = host.ok(&["projects", "share", &id, "", "--agent", "chat:claude", "--task", "Go on"]);
    let read = shows(&host, integer(&next, "terminal"), "You said: Go on");
    assert!(!read.contains("Do you trust this folder?"), "{read}");
}

#[test]
fn a_clone_that_does_not_end_gives_back_all_that_was_written_and_its_terminal_closes() {
    let host = at_the_gate();
    let folder = host.0.join("Developer/gum");
    for (n, stopped) in [(1, true), (2, false)] {
        let said = host.ok(&["projects", "begin", &key(n), &clone(&folder, &start("chat:claude", "Read the README", ""))]);
        let (id, terminal) = (field(&said, "id").to_owned(), integer(&said, "terminal"));
        let (mut mac, _) = Talker::at(&host, terminal, "This Mac");
        let second = mac.sends("Then run the tests");
        mac.sends("And tell me");
        mac.does(&format!(r#"{{"do":"drop","id":"{second}"}}"#));
        if stopped {
            mac.does(r#"{"do":"stop"}"#);
        } else {
            host.install("bin/ssh", "#!/bin/sh\necho 'ssh: connect to host github.com port 22: Connection refused' >&2\nexit 255\n");
            super::look::instead(&host, "https://github.com/", &super::look::web(super::look::SIGN_IN));
            opens(&host, "gate");
        }
        let failed = becomes(&host, &id, "failed");
        assert!(failed.contains(r#""said":["Read the README","And tell me"]"#), "{failed}");
        assert!(failed.contains(r#""address":"git@github.com:charm/gum.git""#) && failed.contains(r#""agent":"chat:claude""#), "{failed}");
        assert_eq!(failed.contains(r#""stopped":true"#), stopped, "{failed}");
        until(|| !host.ok(&["layout"]).lines().any(|line| line.split_whitespace().nth(1) == Some(&terminal.to_string())));
        assert!(!host.0.join("Developer").exists());
        assert!(!host.0.join("claude.log").exists());
        host.ok(&["projects", "coming-done", &id]);
        assert!(coming(&host).is_empty());
        // Nothing of it stays among the conversations.
        let chats = host.0.join(".local/state/moonship/chats");
        until(|| fs::read_dir(&chats).map_or(0, |all| all.flatten().filter(|one| one.path().extension().is_some_and(|e| e == "jsonl")).count()) == 0);
    }
}

/// The path of the file `name` in what is told.
#[track_caller]
fn path_of<'a>(told: &'a str, name: &str) -> &'a str {
    told.split(r#""path":""#).skip(1).filter_map(|rest| rest.split('"').next()).find(|path| path.ends_with(name)).unwrap_or_else(|| panic!("no {name}: {told}"))
}

/// What is sent to a start that waits lies with its conversation, and that goes
/// once whoever wrote there has all of it back.
#[test]
fn what_was_attached_to_a_start_that_came_to_nothing_is_there_when_it_is_begun_again() {
    let host = at_the_gate();
    let folder = host.0.join("Developer/gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &start("chat:claude", "Read the README", ""))]);
    let (id, terminal) = (field(&said, "id").to_owned(), integer(&said, "terminal"));
    let (mut mac, _) = Talker::at(&host, terminal, "This Mac");
    let files = [mac.gives("notes.txt", 6, "bm90ZXMK"), mac.gives("plan.txt", 5, "cGxhbgo=")];
    for file in &files {
        mac.does(&format!(r#"{{"do":"send","text":"And this","files":["{file}"],"when":"after"}}"#));
    }
    // One of them stands in somebody's field, too.
    let plan = path_of(&shown(&host, terminal), "plan.txt").to_owned();
    mac.does(&format!(r#"{{"do":"draft","text":"Or this","files":[{{"name":"plan.txt","path":"{plan}"}}]}}"#));
    mac.does(r#"{"do":"stop"}"#);
    drop(mac);
    let failed = becomes(&host, &id, "failed");
    let (attached, draft) = (failed.split_once(r#""attached":["#).unwrap().1, failed.split_once(r#""draft":{"#).unwrap().1);
    let (notes, plan) = (path_of(attached, "notes.txt"), path_of(draft, "plan.txt"));
    until(|| !host.ok(&["layout"]).lines().any(|line| line.split_whitespace().nth(1) == Some(&terminal.to_string())));
    host.ok(&["projects", "coming-done", &id]);
    let chats = host.0.join(".local/state/moonship/chats");
    assert_eq!(fs::read_dir(&chats).unwrap().flatten().filter(|one| one.path().extension().is_some_and(|e| e == "jsonl")).count(), 0);
    assert_eq!([notes, plan].map(|path| fs::read_to_string(path).unwrap_or_default()), ["notes\n", "plan\n"], "{failed}");
    let again = host.ok(&["projects", "begin", &key(2), &clone(&folder, &start("chat:claude", "And this", &format!(r#","files":["{notes}"]"#)))]);
    opens(&host, "gate");
    let terminal = integer(&again, "terminal");
    drop(trusts(&host, terminal));
    let read = shows(&host, terminal, r#""end":"done""#);
    assert!(read.contains("You said: And this") && read.contains(notes) && !read.contains("no longer there"), "{read}");
}

#[test]
fn in_a_terminal_the_agent_takes_the_place_of_what_waited_with_all_that_was_written() {
    let host = at_the_gate();
    let folder = host.0.join("Developer/gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &start("codex", "Read the README", r#","model":"gpt-5","effort":"high""#))]);
    let (id, terminal) = (field(&said, "id").to_owned(), integer(&said, "terminal"));
    let (mut mac, first) = Talker::at(&host, terminal, "This Mac");
    assert!(state(&first).contains(r#""then":"terminal""#) && state(&first).contains(r#""form":"chat""#), "{first}");
    mac.sends("Then run the tests");
    opens(&host, "gate");
    let asked = mac.until(|line| line.contains(r#""held":"trust""#));
    assert!(!host.0.join(format!("{terminal}.args")).exists());
    mac.does(&format!(r#"{{"do":"answer","ask":"{}","choice":"trust"}}"#, card(&asked)));
    assert_eq!(runs(&host, terminal), folder.to_str().unwrap());
    let args = fs::read_to_string(host.0.join(format!("{terminal}.args"))).unwrap();
    assert!(args.ends_with("--\0Read the README\n\nThen run the tests\0") && args.contains("gpt-5"), "{args:?}");
    // It is a Terminal as any other: no chat, and no word of one.
    let layout = host.ok(&["layout"]);
    assert!(!layout.lines().any(|line| line.starts_with("chat ")), "{layout}");
    until(|| !host.0.join(format!("r/chat/{terminal}.sock")).exists());
    assert!(coming(&host).is_empty() && host.ok(&["projects", "list"]).contains(&format!(r#""id":"{id}""#)));
    host.ok(&["write", &terminal.to_string(), "still here\r"]);
    until(|| host.ok(&["read", &terminal.to_string()]).contains("still here"));
}

#[test]
fn a_no_starts_nothing_and_the_next_message_asks_again() {
    let host = at_the_gate();
    let folder = host.0.join("gum");
    opens(&host, "gate");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &start("chat:claude", "Read the README", ""))]);
    let terminal = integer(&said, "terminal");
    let (mut mac, first) = Talker::at(&host, terminal, "This Mac");
    let asked = if first.contains(r#""asks":["trust-"#) { first } else { mac.until(|line| line.contains(r#""asks":["trust-"#)) };
    mac.does(&format!(r#"{{"do":"answer","ask":"{}","choice":"deny"}}"#, card(&asked)));
    let now = shown(&host, terminal);
    assert!(now.contains("Claude Code was not started. Its folder is not trusted.") && now.contains(r#""state":"failed""#) && !state(&now).contains(r#""held""#), "{now}");
    // The project is one all the same.
    arrives(&host);
    assert!(host.ok(&["projects", "list"]).contains(r#""project":"gum""#));
    mac.sends("Read it now");
    let asked = shown(&host, terminal);
    mac.does(&format!(r#"{{"do":"answer","ask":"{}","choice":"trust"}}"#, card(&asked)));
    let read = shows(&host, terminal, r#""end":"done""#);
    assert!(read.contains("You said: Read it now") && !read.contains("You said: Read the README"), "{read}");
}

#[test]
fn a_start_that_waits_goes_on_after_the_core_began_anew() {
    let host = at_the_gate();
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &start("chat:claude", "Read the README", ""))]);
    let (id, terminal) = (field(&said, "id").to_owned(), integer(&said, "terminal"));
    {
        let (mut mac, _) = Talker::at(&host, terminal, "This Mac");
        mac.sends("Then run the tests");
    }
    host.ok(&["handoff"]);
    assert!(state(&shown(&host, terminal)).contains(r#""held":"clone""#));
    // Its program ends with the Core, and the clone goes on, though nobody has
    // what waits for it meanwhile: it looks for that once a second.
    host.ok(&["shutdown"]);
    std::thread::sleep(std::time::Duration::from_secs(3));
    // Until its tab is back its number is that of any other.
    let comes = coming(&host);
    assert!(comes.contains(r#""state":"cloning""#) && !comes.contains(r#""terminal""#), "{comes}");
    opens(&host, "gate");
    host.ok(&["restore"]);
    let terminal = the_chat(&host);
    let (mut mac, first) = Talker::at(&host, terminal, "This Mac");
    let asked = if first.contains(r#""asks":["trust-"#) { first } else { mac.until(|line| line.contains(r#""asks":["trust-"#)) };
    mac.does(&format!(r#"{{"do":"answer","ask":"{}","choice":"trust"}}"#, card(&asked)));
    let read = shows(&host, terminal, r#""end":"done""#);
    assert!(read.contains(r"You said: Read the README\n\nThen run the tests"), "{read}");
    assert!(host.ok(&["projects", "list"]).contains(&format!(r#""id":"{id}""#)));
    assert_eq!(said_by_git(&folder, &["branch", "--show-current"]), "trunk");
}

/// Nobody has what it would be for.
#[test]
fn a_clone_stops_once_the_tab_of_its_start_is_closed() {
    let host = at_the_gate();
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &start("chat:claude", "Read the README", ""))]);
    let (id, terminal) = (field(&said, "id").to_owned(), integer(&said, "terminal"));
    assert!(state(&shown(&host, terminal)).contains(r#""held":"clone""#));
    host.ok(&["close", &terminal.to_string()]);
    let over = becomes(&host, &id, "failed");
    assert_eq!(field(&over, "why"), "Its tab was closed.", "{over}");
    assert!(over.contains("Read the README") && !folder.exists(), "{over}");
}

/// A program that was ended has its conversation until it is gone, and where
/// the disk is busy with what it wrote last that takes a while. The next one
/// waits for that, or its tab would be gone.
#[test]
fn a_start_that_waits_is_there_again_though_its_program_of_before_still_ends() {
    let host = at_the_gate();
    let said = host.ok(&["projects", "begin", &key(1), &clone(&host.0.join("gum"), &start("chat:claude", "Read the README", ""))]);
    assert!(state(&shown(&host, integer(&said, "terminal"))).contains(r#""held":"clone""#));
    host.ok(&["shutdown"]);
    let mut chats = fs::read_dir(host.0.join(super::made_up::CHATS)).unwrap().map(|one| one.unwrap().path());
    let held = fs::File::open(chats.find(|path| path.extension().is_some_and(|end| end == "jsonl")).unwrap()).unwrap();
    until(|| held.try_lock().is_ok());
    host.ok(&["restore"]);
    std::thread::sleep(std::time::Duration::from_secs(2));
    drop(held);
    assert!(state(&shown(&host, the_chat(&host))).contains(r#""held":"clone""#));
}

/// What was kept of its order is damaged, and never reads again. The conversation
/// is there all the same, with what was written in it, and nothing of that goes
/// to an agent without a word of its person.
#[test]
fn a_chat_is_there_again_though_the_order_of_its_start_is_damaged() {
    let host = at_the_gate();
    let said = host.ok(&["projects", "begin", &key(1), &clone(&host.0.join("gum"), &start("chat:claude", "Read the README", ""))]);
    Talker::at(&host, integer(&said, "terminal"), "This Mac").0.sends("Then run the tests");
    host.ok(&["shutdown"]);
    fs::write(host.0.join("state/restore.projects.begun").join(key(1)), "").unwrap();
    host.ok(&["restore"]);
    let shown = shown(&host, the_chat(&host));
    assert!(shown.contains("Read the README") && shown.contains("Then run the tests"), "{shown}");
    assert!(!host.0.join("claude.log").exists());
}

/// The Terminal of the one chat there is, whatever its number is by now.
#[track_caller]
fn the_chat(host: &Host) -> u64 {
    let chat = || host.ok(&["layout"]).lines().find_map(|line| line.strip_prefix("chat ")?.split_whitespace().next()?.parse::<u64>().ok());
    until(|| chat().is_some());
    chat().unwrap()
}

/// How many messages of what a chat shows are `state`.
fn how_many(shown: &str, state: &str) -> usize {
    shown.matches(&format!(r#""state":"{state}""#)).count()
}

/// Somebody looks at the code before they trust it, also for so long that
/// Moonship began anew meanwhile.
#[test]
fn after_a_no_try_again_has_all_that_was_written_wait_in_its_order_and_a_yes_gives_it_to_the_agent() {
    let host = at_the_gate();
    opens(&host, "gate");
    for (n, agent, anew) in [(1, "codex", true), (2, "codex", false), (3, "chat:claude", false)] {
        let folder = host.0.join(format!("gum-{n}"));
        let said = host.ok(&["projects", "begin", &key(n), &clone(&folder, &start(agent, "Read the README", ""))]);
        let mut terminal = integer(&said, "terminal");
        {
            let (mut mac, ask, _) = asks(&host, terminal);
            mac.sends("Then run the tests");
            mac.does(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"deny"}}"#));
        }
        assert_eq!(how_many(&shown(&host, terminal), "failed"), 2);
        if anew {
            arrives(&host);
            host.ok(&["shutdown"]);
            host.ok(&["restore"]);
            terminal = the_chat(&host);
        }
        // Nobody is asked once more before they ask themselves.
        let (mut mac, first) = Talker::at(&host, terminal, "This Mac");
        assert!(how_many(&first, "failed") == 2 && !state(&first).contains(r#""held""#), "{first}");
        let note = format!("note-untrusted-{}", first.split_once(r#""id":"note-untrusted-"#).unwrap_or_else(|| panic!("no note: {first}")).1.split('"').next().unwrap());
        mac.does(&format!(r#"{{"do":"act","id":"{note}","action":"start-again"}}"#));
        let now = shown(&host, terminal);
        assert!(how_many(&now, "waiting") == 2 && how_many(&now, "failed") == 0 && !now.contains("It was not sent."), "{now}");
        assert!(now.find("Read the README") < now.find("Then run the tests") && !now.contains("start-again"), "{now}");
        mac.does(&format!(r#"{{"do":"answer","ask":"{}","choice":"trust"}}"#, card(&now)));
        if agent == "codex" {
            assert_eq!(runs(&host, terminal), folder.to_str().unwrap());
            let args = fs::read_to_string(host.0.join(format!("{terminal}.args"))).unwrap();
            assert!(args.ends_with("--\0Read the README\n\nThen run the tests\0"), "{args:?}");
        } else {
            assert!(shows(&host, terminal, r#""end":"done""#).contains(r"You said: Read the README\n\nThen run the tests"));
        }
    }
}

/// A phone that is not updated yet has a field there still.
#[test]
fn a_message_after_a_no_brings_along_what_that_kept_from_an_agent_in_its_terminal() {
    let host = at_the_gate();
    opens(&host, "gate");
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &start("codex", "Read the README", ""))]);
    let terminal = integer(&said, "terminal");
    let (mut mac, ask, _) = asks(&host, terminal);
    mac.does(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"deny"}}"#));
    mac.sends("Then run the tests");
    // What goes is seen before anybody says yes to it.
    let now = shown(&host, terminal);
    assert!(how_many(&now, "waiting") == 2 && how_many(&now, "failed") == 0, "{now}");
    mac.does(&format!(r#"{{"do":"answer","ask":"{}","choice":"trust"}}"#, card(&now)));
    runs(&host, terminal);
    let args = fs::read_to_string(host.0.join(format!("{terminal}.args"))).unwrap();
    assert!(args.ends_with("--\0Read the README\n\nThen run the tests\0"), "{args:?}");
}

/// The computer itself is started again, and the clone ends with all that ran.
#[test]
fn what_was_written_comes_back_also_where_the_clone_ended_with_the_computer() {
    let host = at_the_gate();
    let folder = host.0.join("Developer/gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &start("chat:claude", "Read the README", ""))]);
    let (id, terminal) = (field(&said, "id").to_owned(), integer(&said, "terminal"));
    {
        let (mut mac, _) = Talker::at(&host, terminal, "This Mac");
        mac.sends("Then run the tests");
    }
    let job = host.0.join("state/restore.projects.clones").join(&id);
    let number = |of: &str| integer(&fs::read_to_string(&job).unwrap(), of);
    until(|| number("pid") > 1 && number("group") > 1);
    host.ok(&["shutdown"]);
    for process in [number("pid").to_string(), format!("-{}", number("group"))] {
        assert!(Command::new("kill").args(["-9", "--", &process]).status().unwrap().success(), "{process}");
    }
    host.ok(&["restore"]);
    // No conversation comes back that would wait for ever, and all of it is
    // in the list.
    until(|| !host.ok(&["layout"]).lines().any(|line| line.starts_with("chat ")));
    let failed = becomes(&host, &id, "failed");
    assert!(failed.contains(r#""said":["Read the README","Then run the tests"]"#) && failed.contains(r#""agent":"chat:claude""#), "{failed}");
    assert!(!host.0.join("claude.log").exists());
}

/// Until the program of a start in `terminal` can be told something.
#[track_caller]
fn begins(host: &Host, terminal: u64) {
    let socket = host.0.join(format!("r/chat/{terminal}.sock"));
    assert!(comes(|| std::os::unix::net::UnixStream::connect(&socket).is_ok()), "no chat in it: {}", screen(host, terminal));
}

/// Until the chat of `terminal` asks about its folder: whoever asked, and the
/// card's id.
#[track_caller]
fn asks(host: &Host, terminal: u64) -> (Talker, String, String) {
    let (mut mac, first) = Talker::at(host, terminal, "This Mac");
    let asked = if first.contains(r#""asks":["trust-"#) { first } else { mac.until(|line| line.contains(r#""asks":["trust-"#)) };
    let ask = card(&asked);
    (mac, ask, asked)
}

/// A yes to the folder that the chat of `terminal` asks about.
#[track_caller]
fn trusts(host: &Host, terminal: u64) -> Talker {
    let (mut mac, ask, _) = asks(host, terminal);
    mac.does(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#));
    mac
}

/// The folder of the one workspace of the list that is none of the project's
/// own.
fn workspace(host: &Host) -> PathBuf {
    let list = host.ok(&["projects", "list"]);
    let folders = list.match_indices(r#""folder":""#).map(|(at, key)| list[at + key.len()..].split('"').next().unwrap());
    PathBuf::from(folders.filter(|folder| folder.contains("Moonship Workspaces")).last().unwrap_or_else(|| panic!("no workspace: {list}")))
}

/// Has the server's repository say what is not committed, and what is.
fn ignores(host: &Host, text: &str) {
    let (work, bare) = (host.0.join("made/charm-gum.git"), host.0.join("srv/charm/gum.git"));
    fs::write(work.join(".gitignore"), text).unwrap();
    git(&work, &["add", "."]);
    git(&work, &["commit", "--quiet", "-m", "Ignore"]);
    git(&work, &["push", "--quiet", bare.to_str().unwrap(), "trunk"]);
}

const FROM: &str = r#","from":{"computer":"This Mac","root":"/w/gum","private":[{"path":".env","size":6},{"path":"config/local.env","size":4},{"path":"keep.env","size":3},{"path":"README","size":9}]}"#;

#[test]
fn what_stayed_behind_is_copied_after_the_yes_and_never_where_the_repository_would_commit_it() {
    use std::os::unix::fs::PermissionsExt;
    let host = at_the_gate();
    ignores(&host, "!keep.env\n");
    opens(&host, "gate");
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &(start("chat:claude", "Read the README", "") + FROM))]);
    let terminal = integer(&said, "terminal");
    let (mut mac, ask, asked) = asks(&host, terminal);
    // What the clone has is none of it.
    assert!(asked.contains(r#""private":[{"path":".env","size":6},{"path":"config/local.env","size":4},{"path":"keep.env","size":3}],"from":"This Mac","root":"/w/gum""#), "{asked}");
    let mut told = mac.until_after(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust","copy":[".env","config/local.env","keep.env","/etc/passwd"]}}"#), |line| line.contains(r#""wants":["#));
    assert!(told.contains(r#""wants":[{"path":".env"},{"path":"config/local.env"},{"path":"keep.env"}]"#) && told.contains(r#""setup":{"doing":"Copying 3 files from This Mac"}"#), "{told}");
    assert!(mac.ask(r#"{"do":"bring","path":"/etc/passwd","data":""}"#).contains("Nothing waits for that file here."));
    mac.does(r#"{"do":"bring","path":".env","data":"S0VZPTEK"}"#);
    mac.does(r#"{"do":"bring","path":"config/local.env","failed":"This Mac did not send it."}"#);
    assert!(!host.0.join("claude.log").exists());
    told = mac.until_after(r#"{"do":"bring","path":"keep.env","data":"QT0x"}"#, |line| line.contains("not-copied"));
    assert!(told.contains(r#""text":"config/local.env was not copied: This Mac did not send it.\nkeep.env was not copied: this repository would commit it.""#), "{told}");
    assert!(told.contains(r#""actions":[{"id":"copy-again","name":"Try Again"},{"id":"copy-without","name":"Go On Without Them"}]"#), "{told}");
    assert_eq!(fs::read_to_string(folder.join(".env")).unwrap(), "KEY=1\n");
    assert_eq!(fs::metadata(folder.join(".env")).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(!folder.join("keep.env").exists() && !folder.join("config").exists());
    // Once more, by whoever pressed it: one comes, the other never can.
    told = mac.until_after(r#"{"do":"act","id":"not-copied","action":"copy-again"}"#, |line| line.contains(r#""wants":["#));
    assert!(told.contains(r#""wants":[{"path":"config/local.env"},{"path":"keep.env"}]"#), "{told}");
    mac.does(r#"{"do":"bring","path":"config/local.env","data":"QT0x"}"#);
    mac.until_after(r#"{"do":"bring","path":"keep.env","data":"QT0x"}"#, |line| line.contains("not-copied"));
    assert!(!host.0.join("claude.log").exists(), "it started before it was said what is not there");
    mac.does(r#"{"do":"act","id":"not-copied","action":"copy-without"}"#);
    let read = shows(&host, terminal, r#""end":"done""#);
    assert!(read.contains("You said: Read the README") && read.contains(r#""of":"copied""#) && read.contains("Copied .env and config/local.env from This Mac"), "{read}");
    assert!(read.contains("keep.env was not copied: this repository would commit it.") && !read.contains("copy-without"), "{read}");
    assert_eq!(said_by_git(&folder, &["status", "--porcelain"]), "");
}

#[test]
fn a_new_branch_begins_where_the_link_was_about_and_has_what_was_copied() {
    let host = at_the_gate();
    opens(&host, "gate");
    // The branch of the link has something the usual one has not.
    let (work, bare) = (host.0.join("made/charm-gum.git"), host.0.join("srv/charm/gum.git"));
    git(&work, &["checkout", "--quiet", "fix/login"]);
    git(&work, &["commit", "--quiet", "--allow-empty", "-m", "Fix the login"]);
    git(&work, &["push", "--quiet", bare.to_str().unwrap(), "fix/login"]);
    let folder = host.0.join("gum");
    let order = clone(&folder, &(format!(r#","branch":"fix/login","place":"branch"{}"#, start("chat:claude", "Go on with the login", "")) + FROM));
    let said = host.ok(&["projects", "begin", &key(1), &order]);
    let terminal = integer(&said, "terminal");
    let (mut mac, ask, _) = asks(&host, terminal);
    mac.until_after(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust","copy":[".env"]}}"#), |line| line.contains(r#""wants":["#));
    mac.does(r#"{"do":"bring","path":".env","data":"S0VZPTEK"}"#);
    drop(mac);
    let read = shows(&host, terminal, r#""end":"done""#);
    assert!(read.contains("You said: Go on with the login"), "{read}");
    let place = workspace(&host);
    assert_eq!(said_by_git(&place, &["log", "-1", "--format=%s"]), "Fix the login");
    assert_eq!(said_by_git(&folder, &["branch", "--show-current"]), "trunk");
    assert!(said_by_git(&place, &["branch", "--show-current"]).contains("go-on-with-the-login"));
    for at in [&folder, &place] {
        assert_eq!(fs::read_to_string(at.join(".env")).unwrap(), "KEY=1\n", "{}", at.display());
        assert_eq!(said_by_git(at, &["status", "--porcelain"]), "");
    }
    // The chat stands in the row of the work it is for.
    let shown = shown(&host, terminal);
    assert!(shown.contains(&format!(r#""folder":"{}""#, place.display())), "{shown}");
}

#[test]
fn a_pull_request_begins_in_a_branch_of_its_own_from_what_it_has_also_where_the_project_is_there() {
    let host = at_the_gate();
    opens(&host, "gate");
    // It is of a fork: no branch of the repository has it.
    let (work, bare) = (host.0.join("made/charm-gum.git"), host.0.join("srv/charm/gum.git"));
    git(&work, &["checkout", "--quiet", "--detach", "fix/login"]);
    git(&work, &["commit", "--quiet", "--allow-empty", "-m", "From a fork"]);
    git(&work, &["push", "--quiet", bare.to_str().unwrap(), "+HEAD:refs/pull/812/head"]);
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &format!(r#","pull":812{}"#, start("codex", "Look at it", r#","name":"Pull 812""#)))]);
    let terminal = integer(&said, "terminal");
    drop(trusts(&host, terminal));
    let place = PathBuf::from(runs(&host, terminal));
    assert_eq!(said_by_git(&place, &["log", "-1", "--format=%s"]), "From a fork");
    assert!(place.ends_with("pull-812") && fs::read_to_string(host.0.join(format!("{terminal}.args"))).unwrap().ends_with("--\0Look at it\0"), "{}", place.display());
    arrives(&host);
    // The project is there now: nothing is cloned, and nobody asks again.
    let said = host.ok(&["projects", "begin", &key(2), &clone(&folder, &format!(r#","pull":812,"place":"branch"{}"#, start("codex", "And again", "")))]);
    assert!(said.contains(r#""state":"there""#), "{said}");
    let terminal = integer(&said, "terminal");
    let again = PathBuf::from(runs(&host, terminal));
    assert_eq!(said_by_git(&again, &["log", "-1", "--format=%s"]), "From a fork");
    assert_ne!(again, place);
    // A branch, in the same way, and one that is not there says so.
    let said = host.ok(&["projects", "begin", &key(3), &clone(&folder, &format!(r#","branch":"fix/login","place":"branch"{}"#, start("codex", "The login", "")))]);
    let terminal = integer(&said, "terminal");
    runs(&host, terminal);
    assert_eq!(host.fails(&["projects", "begin", &key(4), &clone(&folder, &format!(r#","branch":"fix/none","place":"branch"{}"#, start("codex", "The login", "")))]).trim_end(), "moonship: It has no branch fix/none.");
}

/// What Moonship says of the folder in the chat of `terminal` once its first
/// turn is over: before all that is said there, and nothing of it after.
#[track_caller]
fn says_first(host: &Host, terminal: u64) -> Vec<String> {
    let read = shows(host, terminal, r#""end":"done""#);
    let notes = |read: &str| read.split(r#""kind":"note""#).skip(1).map(|note| field(note, "text").to_owned()).collect::<Vec<_>>();
    let over = notes(read.split(r#""kind":"user""#).next().unwrap());
    assert_eq!(notes(&read), over, "{read}");
    over
}

#[test]
fn a_chat_says_before_all_else_what_was_made_for_it_and_nothing_in_a_project_that_was_there() {
    let host = at_the_gate();
    opens(&host, "gate");
    let chat = |more: &str| start("chat:claude", "Read it", more);
    let begins = |n: u32, order: String| integer(&host.ok(&["projects", "begin", &key(n), &order]), "terminal");
    let branch = || said_by_git(&workspace(&host), &["branch", "--show-current"]);
    let made = begins(1, format!(r#"{{"kind":"new","folder":"~/Developer/notes"{}}}"#, chat("")));
    assert_eq!(says_first(&host, made), ["Made ~/Developer/notes, with Git"]);
    // Its parts are beside the words, and it is not said again by a chat that
    // is begun there later.
    let read = shown(&host, made);
    assert!(read.contains(&format!(r#""of":"made","made":{{"folder":"{}","git":true}}"#, host.0.join("Developer/notes").display())), "{read}");
    let list = host.ok(&["projects", "list"]);
    let later = host.ok(&["projects", "share", field(&list, "id"), "Later", "--agent", "chat:claude", "--task", "Read it"]);
    assert_eq!(says_first(&host, integer(&later, "terminal")), Vec::<String>::new());
    // One that is there comes into the list with the first, and gets a branch
    // with the second.
    let orbit = host.repo();
    let adds = |more: &str| format!(r#"{{"kind":"add","folder":"{}"{more}}}"#, orbit.display());
    let added = begins(2, adds(&chat("")));
    drop(trusts(&host, added));
    assert_eq!(says_first(&host, added), ["Added ~/Orbit to your projects"]);
    let apart = begins(3, adds(&format!(r#","place":"branch"{}"#, chat(""))));
    assert_eq!(says_first(&host, apart), [format!("Made {} from main, in a folder of its own", branch())]);
    // Without a project it says where it is.
    let none = integer(&host.ok(&["projects", "temp", orbit.to_str().unwrap(), "--agent", "chat:claude", "--task", "Read it"]), "terminal");
    assert_eq!(says_first(&host, none), ["In ~/Orbit, without a project"]);
    // The Git of a home that is a project too is not that of a folder in it.
    fs::create_dir(host.0.join("letters")).unwrap();
    git(&host.0, &["init", "--quiet", "-b", "main"]);
    host.ok(&["projects", "add", "~"]);
    let added = begins(4, format!(r#"{{"kind":"add","folder":"~/letters"{}}}"#, chat("")));
    drop(trusts(&host, added));
    // That its files are not kept there, in the Git of a whole home, follows.
    let said = says_first(&host, added);
    assert_eq!(said.first().map(String::as_str), Some("Added ~/letters to your projects"), "{said:?}");
}

/// The same where the chat was there before its place.
#[test]
fn a_chat_that_waited_says_what_was_made_for_it_before_what_was_written_meanwhile() {
    let host = at_the_gate();
    opens(&host, "gate");
    let file = host.0.join("notes.txt");
    fs::write(&file, "notes").unwrap();
    let files = format!(r#","files":["{}"]"#, file.display());
    let new = format!(r#"{{"kind":"new","folder":"~/Developer/notes"{}}}"#, start("chat:claude", "Read it", &files));
    let made = integer(&host.ok(&["projects", "begin", &key(1), &new]), "terminal");
    assert_eq!(says_first(&host, made), ["Made ~/Developer/notes, with Git"]);
    // A clone says that it is one, and its branch what it began from.
    let work = host.0.join("made/charm-gum.git");
    git(&work, &["push", "--quiet", host.0.join("srv/charm/gum.git").to_str().unwrap(), "+fix/login:refs/pull/812/head"]);
    let folder = host.0.join("gum");
    let terminal = integer(&host.ok(&["projects", "begin", &key(2), &clone(&folder, &format!(r#","pull":812{}"#, start("chat:claude", "Look at it", "")))]), "terminal");
    drop(trusts(&host, terminal));
    let said = says_first(&host, terminal);
    let branch = said_by_git(&workspace(&host), &["branch", "--show-current"]);
    assert_eq!(said, ["Cloned charm/gum to ~/gum".to_owned(), format!("Made {branch} from pull request #812, in a folder of its own")]);
}

/// `tree/fix/login/src` in a link: a branch, and a folder in it. The page
/// orders what stands there where nobody told it yet which is which.
#[test]
fn a_link_to_a_folder_in_a_branch_begins_from_that_branch() {
    let host = at_the_gate();
    opens(&host, "gate");
    let (work, bare) = (host.0.join("made/charm-gum.git"), host.0.join("srv/charm/gum.git"));
    let says = |branch: &str, words: &str| {
        git(&work, &["checkout", "--quiet", "-B", branch]);
        git(&work, &["commit", "--quiet", "--allow-empty", "-m", words]);
        git(&work, &["push", "--quiet", "--force", bare.to_str().unwrap(), branch]);
    };
    says("fix/login", "Fix the login");
    let folder = host.0.join("gum");
    let apart = |n: u32, branch: &str| ["projects".to_owned(), "begin".into(), key(n), clone(&folder, &format!(r#","branch":"{branch}","place":"branch"{}"#, start("codex", &format!("Look at it, {n}"), "")))];
    let begun = |n: u32, branch: &str| integer(&host.ok(&apart(n, branch).each_ref().map(String::as_str)), "terminal");
    let last = |at: &str| said_by_git(Path::new(at), &["log", "-1", "--format=%s"]);
    let terminal = begun(1, "fix/login/src");
    drop(trusts(&host, terminal));
    assert_eq!(last(&runs(&host, terminal)), "Fix the login");
    arrives(&host);
    // The same where the repository is there, also of a branch that it does
    // not know yet.
    assert_eq!(last(&runs(&host, begun(2, "fix/login/src/app"))), "Fix the login");
    says("later", "Said later");
    assert_eq!(last(&runs(&host, begun(3, "later/docs"))), "Said later");
    assert_eq!(host.fails(&apart(4, "gone/docs").each_ref().map(String::as_str)).trim_end(), "moonship: It has no branch gone/docs.");
    // And for the project's own folder.
    let own = host.0.join("gum-too");
    let said = host.ok(&["projects", "begin", &key(5), &clone(&own, &format!(r#","branch":"fix/login/src"{}"#, start("codex", "Look at it", "")))]);
    let terminal = integer(&said, "terminal");
    let (mut mac, ask, asked) = asks(&host, terminal);
    assert!(!asked.contains("It has no branch"), "{asked}");
    mac.does(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#));
    assert_eq!(runs(&host, terminal), own.to_str().unwrap());
    assert_eq!(said_by_git(&own, &["branch", "--show-current"]), "fix/login");
}

#[test]
fn a_start_that_is_ordered_while_its_repository_is_cloned_goes_into_that_clone() {
    let host = at_the_gate();
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, "")]);
    let id = field(&said, "id").to_owned();
    assert!(coming(&host).contains(r#""words":false"#));
    let next = host.ok(&["projects", "begin", &key(2), &clone(&folder, &start("chat:claude", "Read the README", ""))]);
    let terminal = integer(&next, "terminal");
    assert!(next.contains(r#""state":"coming""#) && field(&next, "id") == id, "{next}");
    let row = coming(&host);
    assert!(row.contains(&format!(r#""key":"{}""#, key(2))) && row.contains(&format!(r#""terminal":{terminal}"#)) && row.contains(r#""words":true"#), "{row}");
    // Whoever asks by the first key hears of it, too; a third waits.
    assert_eq!(integer(&host.ok(&["projects", "begin", &key(1), "{}"]), "terminal"), terminal);
    assert_eq!(host.fails(&["projects", "begin", &key(3), &clone(&folder, &start("codex", "Me too", ""))]).trim_end(), "moonship: gum is still being cloned.");
    opens(&host, "gate");
    drop(trusts(&host, terminal));
    assert!(shows(&host, terminal, r#""end":"done""#).contains("You said: Read the README"));
    assert!(host.ok(&["projects", "list"]).contains(&format!(r#""id":"{id}""#)));
}

#[test]
fn the_first_agent_in_a_project_that_was_cloned_alone_asks_what_its_clone_would_have() {
    let host = at_the_gate();
    opens(&host, "gate");
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, FROM)]);
    let id = field(&said, "id").to_owned();
    // It begins as soon as the project is in the list.
    until(|| coming(&host).is_empty());
    let first = host.ok(&["projects", "create", &id, "", "--agent", "codex", "--task", "Read the README"]);
    let terminal = integer(&first, "terminal");
    let (mut mac, ask, asked) = asks(&host, terminal);
    assert!(asked.contains(&format!(r#""folder":"{}","address":"github.com/charm/gum","private":[{{"path":".env""#, folder.display())), "{asked}");
    // A Terminal alone starts nothing that reads it.
    let shell = host.ok(&["projects", "share", &id, "Terminal"]);
    assert!(!host.0.join(format!("r/chat/{}.sock", integer(&shell, "terminal"))).exists());
    mac.does(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#));
    let at = runs(&host, terminal);
    let place = workspace(&host);
    assert_eq!(at, place.to_str().unwrap());
    assert!(place.ends_with("read-the-readme"), "{}", place.display());
    // The next one there is a start as any other.
    let next = host.ok(&["projects", "share", &id, "Next", "--agent", "codex", "--task", "Go on"]);
    assert!(next.contains(r#""head":"#) || next.contains(r#""name":"Next""#), "{next}");
    runs(&host, integer(&next, "terminal"));
}

/// What was kept of its order is damaged, and nobody can tell any more whether
/// its person was asked: they are, once, and no start is refused for it.
#[test]
fn a_project_that_was_cloned_alone_asks_once_where_its_order_is_damaged() {
    let host = at_the_gate();
    opens(&host, "gate");
    let folder = host.0.join("gum");
    let id = field(&host.ok(&["projects", "begin", &key(1), &clone(&folder, "")]), "id").to_owned();
    until(|| coming(&host).is_empty());
    fs::write(host.0.join("state/restore.projects.begun").join(key(1)), [0; 40]).unwrap();
    let begins = |name: &str| integer(&host.ok(&["projects", "share", &id, name, "--agent", "codex", "--task", "Read the README"]), "terminal");
    let terminal = begins("First");
    let (mut mac, ask, asked) = asks(&host, terminal);
    assert!(asked.contains(&format!(r#""folder":"{}","address":"github.com/charm/gum""#, folder.display())), "{asked}");
    mac.does(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#));
    assert_eq!(runs(&host, terminal), folder.to_str().unwrap());
    runs(&host, begins("Next"));
}

#[test]
fn a_file_that_is_on_its_way_is_waited_for_by_its_name() {
    let host = Host::new();
    super::begin::named(&host);
    host.install("bin/claude", include_str!("../chat/claude.pl"));
    host.install("bin/codex", RECORD);
    let photo = host.0.join("came.jpg");
    fs::write(&photo, "a photo").unwrap();
    for (n, agent) in [(1, "chat:claude"), (2, "codex")] {
        let folder = host.0.join(format!("orbit-{n}"));
        let order = format!(r#"{{"kind":"new","folder":"{}"{}}}"#, folder.display(), start(agent, "Look at this", r#","awaits":[{"name":"photo.jpg","from":"iPhone"}]"#));
        let said = host.ok(&["projects", "begin", &key(n), &order]);
        assert!(said.contains(r#""state":"there""#), "{said}");
        let terminal = integer(&said, "terminal");
        until(|| state(&shown(&host, terminal)).contains(r#""held":"Waits for photo.jpg from iPhone.""#));
        assert!(host.fails(&["projects", "begin-file", &key(n), "other.jpg", photo.to_str().unwrap()]).contains("Nothing waits for other.jpg there."));
        assert!(!host.0.join("claude.log").exists() && !host.0.join(format!("{terminal}.args")).exists());
        host.ok(&["projects", "begin-file", &key(n), "photo.jpg", photo.to_str().unwrap()]);
        if n == 1 {
            // Moonship made the folder: nobody is asked about it.
            let read = shows(&host, terminal, r#""end":"done""#);
            assert!(read.contains("You said: Look at this") && read.contains(photo.to_str().unwrap()) && !read.contains("Do you trust"), "{read}");
            fs::remove_file(host.0.join("claude.log")).unwrap();
        } else {
            runs(&host, terminal);
            let args = fs::read_to_string(host.0.join(format!("{terminal}.args"))).unwrap();
            assert_eq!(args, format!("--\0Look at this\n\n[Attached file: {}]\0", photo.display()));
        }
    }
}

/// Whatever this computer keeps of its orders was written `days` ago.
fn passes(host: &Host, days: u64) {
    let at = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
    for one in fs::read_dir(host.0.join("state/restore.projects.begun")).unwrap().flatten() {
        fs::File::options().write(true).open(one.path()).unwrap().set_modified(at).unwrap();
    }
}

#[test]
fn a_start_that_waits_for_days_is_not_forgotten_when_something_else_begins() {
    let host = Host::new();
    super::begin::named(&host);
    host.install("bin/codex", RECORD);
    let photo = host.0.join("came.jpg");
    fs::write(&photo, "a photo").unwrap();
    let new = |n: u32, more: &str| host.ok(&["projects", "begin", &key(n), &format!(r#"{{"kind":"new","folder":"{}"{more}}}"#, host.0.join(format!("orbit-{n}")).display())]);
    let waits = start("codex", "Look at this", r#","awaits":[{"name":"photo.jpg","from":"iPhone"}]"#);
    let terminal = integer(&new(1, &waits), "terminal");
    begins(&host, terminal);
    new(2, "");
    passes(&host, 2);
    new(3, "");
    let kept = |n: u32| host.0.join("state/restore.projects.begun").join(key(n)).exists();
    assert_eq!([kept(1), kept(2), kept(3)], [true, false, true]);
    host.ok(&["projects", "begin-file", &key(1), "photo.jpg", photo.to_str().unwrap()]);
    runs(&host, terminal);
    assert_eq!(fs::read_to_string(host.0.join(format!("{terminal}.args"))).unwrap(), format!("--\0Look at this\n\n[Attached file: {}]\0", photo.display()));
    // It is as any other then, and one that waits still goes with its words.
    let terminal = integer(&new(4, &waits), "terminal");
    begins(&host, terminal);
    passes(&host, 2);
    new(5, "");
    assert_eq!([kept(1), kept(4)], [false, true]);
    // For as long as its tab is there, or comes back, and no longer.
    passes(&host, 31);
    new(6, "");
    assert!(kept(4));
    host.ok(&["shutdown"]);
    new(7, "");
    assert!(kept(4));
    host.ok(&["restore"]);
    host.ok(&["close", &the_chat(&host).to_string()]);
    let mut n = 7;
    until(|| {
        n += 1;
        passes(&host, 31);
        new(n, "");
        !kept(4)
    });
}

/// By a phone that is not updated yet, or from the command line: the others
/// show no field there.
#[test]
fn what_is_written_while_the_place_of_a_start_without_words_is_made_goes_to_its_agent() {
    let host = at_the_gate();
    opens(&host, "gate");
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, r#","place":"branch","start":{"agent":"codex","words":""}"#)]);
    let terminal = integer(&said, "terminal");
    let (mut mac, ask, _) = asks(&host, terminal);
    // Git reads this file as it fills the new folder, and waits there: it is a
    // pipe, and nobody writes to it yet.
    let (pipe, beside) = (folder.join(".git/info/attributes"), host.0.join("pipe"));
    fs::create_dir_all(pipe.parent().unwrap()).unwrap();
    assert!(Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    mac.does(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#));
    let all = |folder: &Path| fs::read_dir(folder).map_or_else(|_| Vec::new(), |all| all.flatten().map(|one| one.path()).collect());
    until(|| all(&host.0.join("Moonship Workspaces")).iter().any(|of| !all(of).is_empty()));
    mac.sends("Read the README");
    fs::rename(&pipe, &beside).unwrap();
    drop(fs::File::options().read(true).write(true).open(&beside).unwrap());
    assert_eq!(runs(&host, terminal), workspace(&host).to_str().unwrap());
    assert_eq!(fs::read_to_string(host.0.join(format!("{terminal}.args"))).unwrap(), "--\0Read the README\0");
}

#[test]
fn whoever_leaves_with_a_message_in_their_field_holds_nobody_up() {
    let host = at_the_gate();
    opens(&host, "gate");
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &start("chat:claude", "Read the README", ""))]);
    let terminal = integer(&said, "terminal");
    let (mut mac, ask, _) = asks(&host, terminal);
    let second = mac.sends("Then run the tests");
    let (mut phone, _) = Talker::at(&host, terminal, "iPhone");
    phone.does(&format!(r#"{{"do":"change","id":"{second}","by":"iPhone"}}"#));
    mac.does(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#));
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!host.0.join("claude.log").exists());
    drop(phone);
    let read = shows(&host, terminal, r#""end":"done""#);
    assert!(read.contains(r"You said: Read the README\n\nThen run the tests"), "{read}");
}

#[test]
fn a_start_that_got_no_place_says_why_and_is_tried_again() {
    let host = at_the_gate();
    opens(&host, "gate");
    let folder = host.0.join("gum");
    host.ok(&["projects", "begin", &key(1), &clone(&folder, "")]);
    arrives(&host);
    let id = field(&host.ok(&["projects", "list"]), "id").to_owned();
    host.ok(&["projects", "create", &id, "Login"]);
    // The name is taken meanwhile.
    let said = host.ok(&["projects", "begin", &key(2), &clone(&folder, &format!(r#","place":"branch"{}"#, start("codex", "The login", r#","name":"Login""#)))]);
    let terminal = integer(&said, "terminal");
    let mut mac = trusts(&host, terminal);
    until(|| shown(&host, terminal).contains("not-started"));
    let now = shown(&host, terminal);
    assert!(now.contains("Codex was not started: ") && now.contains(r#"{"id":"start-again","name":"Try Again"},{"id":"start-here","name":"Start in the Project Folder"}"#), "{now}");
    assert!(state(&now).contains(r#""setup":{"failed":"It was not started"}"#) && now.contains(r#""text":"The login""#) && now.contains(r#""state":"waiting""#), "{now}");
    // Its words are changed, and it goes into the folder instead.
    mac.does(r#"{"do":"act","id":"not-started","action":"start-here"}"#);
    assert_eq!(runs(&host, terminal), folder.to_str().unwrap());
}

#[test]
fn a_terminal_alone_is_a_shell_in_the_folder_once_that_is_there() {
    let host = at_the_gate();
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, r#","start":{"agent":""}"#)]);
    let terminal = integer(&said, "terminal").to_string();
    let (mut mac, first) = Talker::at(&host, integer(&said, "terminal"), "This Mac");
    assert!(state(&first).contains(r#""clone":"#) && state(&first).contains(r#""then":"terminal""#), "{first}");
    assert!(coming(&host).contains(r#""words":false"#));
    // Nobody is there who would read it.
    assert!(mac.ask(r#"{"do":"send","text":"Read the README"}"#).contains("A shell opens here once the folder is there."));
    drop(mac);
    opens(&host, "gate");
    let shell = format!("in {}.", folder.display());
    let there = comes(|| {
        host.ok(&["write", &terminal, "echo \"in $PWD.\"\r"]);
        host.ok(&["read", &terminal]).contains(&shell)
    });
    assert!(there, "no shell in it: {}", screen(&host, integer(&said, "terminal")));
    // It is in the row of the project itself, which nothing stands beside.
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(&format!(r#""terminals":[{terminal}]"#)) && list.matches(r#""folder":"#).count() == 1, "{list}");
    // The first agent there asks whether the folder is trusted.
    let first = host.ok(&["projects", "share", field(&said, "id"), "", "--agent", "codex", "--task", "Go"]);
    assert!(asks(&host, integer(&first, "terminal")).2.contains("Do you trust this folder?"));
}

/// No agent is named in what waits there, and its program goes on with it all
/// the same: where the clone still goes, and where it ended while nobody was
/// there.
#[test]
fn a_terminal_alone_waits_on_for_its_folder_after_a_restart() {
    for ended_before in [false, true] {
        let host = at_the_gate();
        let folder = host.0.join("gum");
        let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, r#","start":{"agent":""}"#)]);
        let id = field(&said, "id").to_owned();
        until(|| fs::read(host.0.join("state/restore")).is_ok_and(|tabs| tabs.windows(6).any(|word| word == b"--open")));
        host.ok(&["shutdown"]);
        if ended_before {
            opens(&host, "gate");
            let job = host.0.join("state/restore.projects.clones").join(&id);
            until(|| fs::read_to_string(&job).is_ok_and(|job| job.contains(r#""state":"done""#)));
        }
        host.ok(&["restore"]);
        let tab = || host.ok(&["layout"]).lines().find_map(|line| line.strip_prefix("tab ").map(str::to_owned));
        if !ended_before {
            until(|| coming(&host).contains(r#""terminal""#));
            opens(&host, "gate");
        }
        let shell = format!("in {}.", folder.display());
        let there = comes(|| {
            let Some(terminal) = tab() else { return false };
            host.ok(&["write", &terminal, "echo \"in $PWD.\"\r"]);
            host.ok(&["read", &terminal]).contains(&shell)
        });
        assert!(there, "no shell in it: {:?} {}", tab().map(|terminal| host.ok(&["read", &terminal])), coming(&host));
        let list = host.ok(&["projects", "list"]);
        assert!(list.contains(&format!(r#""id":"{id}""#)) && coming(&host).is_empty(), "{list}");
    }
}

#[test]
fn a_computer_stays_awake_for_as_long_as_a_start_waits_for_its_clone() {
    let host = at_the_gate();
    host.install("holds", "#!/bin/sh\necho $$ >> \"$HOME/held\"\nexec sleep 600\n");
    let core = host.command(&["layout"]).env("MOONSHIP_AWAKE_TOOL", host.0.join("holds")).env("MOONSHIP_AWAKE_AFTER_MS", "200").status();
    assert!(core.unwrap().success());
    let holds = || {
        let held = fs::read_to_string(host.0.join("held")).unwrap_or_default();
        held.lines().any(|pid| Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success())
    };
    let folder = host.0.join("gum");
    let said = host.ok(&["projects", "begin", &key(1), &clone(&folder, &start("chat:claude", "Read the README", ""))]);
    assert!(comes(holds), "nothing holds it");
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert!(holds());
    // It may sleep while it waits for a person.
    opens(&host, "gate");
    drop(asks(&host, integer(&said, "terminal")));
    assert!(comes(|| !holds()), "it is held for a question");
}

#[test]
fn a_start_on_another_computer_waits_there_and_is_written_to_from_here() {
    let (here, there) = (Host::new(), at_the_gate());
    here.bridge_to(&there);
    let folder = there.0.join("gum");
    let said = here.ok(&["--on", "studio", "projects", "begin", &key(1), &clone(&folder, &start("chat:claude", "Read the README", ""))]);
    let terminal = integer(&said, "terminal");
    assert!(here.ok(&["--on", "studio", "projects", "coming", field(&said, "id")]).contains(r#""state":"cloning""#));
    begins(&there, terminal);
    here.ok(&["--on", "studio", "chat", "send", &terminal.to_string(), "Then run the tests"]);
    opens(&there, "gate");
    drop(trusts(&there, terminal));
    let read = shows(&there, terminal, r#""end":"done""#);
    assert!(read.contains(r"You said: Read the README\n\nThen run the tests"), "{read}");
    assert!(here.ok(&["layout"]).is_empty() && here.ok(&["--on", "studio", "projects", "list"]).contains(r#""project":"gum""#));
}

/// Which project of the person's a file with a key in it comes from is theirs
/// to say: a program would name any of them, and the question about its own
/// clone would ask for that.
#[test]
fn what_a_program_orders_offers_nothing_that_is_private_on_another_computer_and_is_cloned_all_the_same() {
    let (here, there) = (Host::new(), at_the_gate());
    here.bridge_to(&there);
    opens(&there, "gate");
    // Where it runs, and from another computer through that one's Bridge.
    for (n, host, way) in [(1, &there, ""), (2, &here, "--on studio ")] {
        let folder = there.0.join(format!("gum-{n}"));
        let order = clone(&folder, &(start("chat:claude", "Read the README", "") + FROM));
        let said = who::gone_from_its_terminal(host, &format!("{} {way}projects begin {} '{order}' 2>&1", who::moonship(host), key(n)));
        assert!(said.contains(r#""state":"coming""#), "{said}");
        let (_mac, _, asked) = asks(&there, integer(&said, "terminal"));
        assert!(asked.contains(&format!(r#""folder":"{}","address":"github.com/charm/gum""#, folder.display())), "{asked}");
        assert!(!asked.contains(r#""private":"#) && !asked.contains("/w/gum"), "{asked}");
    }
}
