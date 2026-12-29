//! All of a conversation goes on on another computer, with its code (0.52):
//! what the program that has it does for whoever carries it there. Here that is
//! the test, over the chat's own socket; the whole way between two computers is
//! in `projects/carried.rs`.
use super::claude::{STAND_IN, quiet, send};
use super::follow::{claude_terminal, say};
use super::*;

/// What one going there is named by, and another.
const WAY: &str = "0123456789abcdef0123456789abcdef";
const OTHER: &str = "fedcba9876543210fedcba9876543210";
const HELLO: &str = r#"{"hello":1,"app":"test","last":40}"#;

/// A Moonship whose chats work in a repository where not all is committed: that
/// folder.
fn in_a_repository() -> (Moonship, PathBuf) {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = repository(&ms.dir.join("folder"));
    let write = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
    write("app.txt", "one\n");
    write(".gitignore", ".env\n");
    git_in(&folder, &["add", "."]);
    git_in(&folder, &["commit", "-q", "-m", "App"]);
    write("app.txt", "one\ntwo\n");
    write("new.txt", "new\n");
    write(".env", "KEY=made-up\n");
    (ms, folder)
}

/// A chat there in which something was said already.
fn chat_there() -> (Moonship, PathBuf, String, Client) {
    let (ms, folder) = in_a_repository();
    let id = ms.open(&["chat:claude"]);
    let (mut client, first) = Client::hello(&ms, &id, HELLO);
    client.told(&first, |l| l.contains(r#""id":"model""#));
    send(&mut client, "hello there");
    quiet(&mut client);
    (ms, folder, id, client)
}

fn carry(client: &mut Client, more: &str) -> String {
    client.ask(&format!(r#"{{"do":"carry",{more}}}"#))
}

/// Whoever carries it asks for all of it, and is answered later: by `key`.
fn goes(carrier: &mut Client, key: &str, way: &str) {
    carrier.say(&format!(r#"{{"key":"{key}","do":"carry","way":"{way}","to":"studio","has":[],"private":[".env"],"go":true}}"#));
}

fn answer(client: &mut Client, key: &str) -> String {
    let re = format!(r#""re":"{key}""#);
    client.until(|l| l.contains(&re)).pop().unwrap()
}

/// What the state says of it, but for the way's own name.
fn at(way: &str, at: &str) -> String {
    format!(r#""carry":{{"to":"studio","of":"computer","way":"{way}","at":"{at}""#)
}

fn decoded(text: &str) -> Vec<u8> {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bits = |four: &[u8]| four.iter().fold(0, |bits, c| (bits << 6) | LETTERS.iter().position(|one| one == c).unwrap() as u32) << (6 * (4 - four.len()));
    text.trim_end_matches('=').as_bytes().chunks(4).flat_map(|four| bits(four).to_be_bytes()[1..four.len()].to_vec()).collect()
}

/// The file `name` of what is packed, read as it is sent.
fn read(carrier: &mut Client, way: &str, name: &str, size: u64) -> Vec<u8> {
    let mut file = Vec::new();
    while (file.len() as u64) < size {
        let part = carry(carrier, &format!(r#""way":"{way}","read":"{name}","from":{}"#, file.len()));
        file.extend(decoded(&field(&part, "data").unwrap_or_else(|| panic!("{part}"))));
    }
    assert_eq!(file.len() as u64, size, "{name}");
    file
}

/// What Git says of `folder`: its branch, what is changed, and names that are
/// Moonship's own.
fn stands(folder: &std::path::Path) -> (String, String) {
    (git_in(folder, &["status", "--porcelain", "--branch"]), git_in(folder, &["for-each-ref", "refs/moonship/carried"]))
}

#[test]
fn a_chat_is_packed_once_its_turn_is_over_and_says_where_it_goes_on_once_it_is_open_there() {
    let (ms, folder, id, mut client) = chat_there();
    let before = stands(&folder);
    let look = carry(&mut client, r#""look":true"#);
    let head = git_in(&folder, &["rev-parse", "HEAD"]);
    assert!(look.contains(&format!(r#""look":{{"agent":"claude","folder":"{}","size":"#, folder.display())) && look.contains(r#""behind":[]"#), "{look}");
    assert!(look.contains(r#""name":"folder","inside":"","branch":"main""#) && look.contains(&format!(r#""head":"{}""#, head.trim())) && look.contains(r#""commits":2,"changed":2,"private":[{"path":".env","size":12}]"#), "{look}");
    // A turn runs: it waits for that, and says so to everybody.
    client.sends("approve", "sent");
    let card = card_id(&client.until(|l| l.contains(r#""kind":"ask""#)).join("\n"));
    // What waits here goes along, and is not sent in between.
    assert!(client.ask(r#"{"do":"send","text":"then the docs","when":"after"}"#).contains(r#""ok":true"#));
    let (mut carrier, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#);
    goes(&mut carrier, "packs", WAY);
    client.until(|l| l.contains(&at(WAY, "waits")));
    assert!(client.ask(&format!(r#"{{"do":"answer","ask":"{card}","choice":"allow"}}"#)).contains(r#""ok":true"#));
    let packed = answer(&mut carrier, "packs");
    let size = |name: &str| number(&packed, name).unwrap_or_else(|| panic!("no {name}: {packed}"));
    client.until(|l| l.contains(&at(WAY, "sends")));
    // Asked again, as by one whose way was lost, it is the same.
    goes(&mut carrier, "again", WAY);
    assert_eq!(answer(&mut carrier, "again").replace("again", "packs"), packed);
    let told = String::from_utf8(read(&mut carrier, WAY, "told", size("told"))).unwrap();
    assert!(told.contains(r#""version":1,"agent":"claude""#) && told.contains(r#""chat":true"#) && told.contains(r#""first":"continue""#) && told.contains(r#""text":"then the docs""#), "{told}");
    // The key that was said to go goes by its own bytes, for the other end
    // alone to read.
    let key = told.split_once(r#""keys":[{"path":".env","data":""#).unwrap_or_else(|| panic!("{told}")).1;
    assert_eq!(decoded(key.split('"').next().unwrap()), b"KEY=made-up\n");
    assert!(told.contains(r#""branch":"main""#) && told.contains(r#""stayed":[]"#), "{told}");
    let (talk, code) = (ms.dir.join("talk.gz"), ms.dir.join("code.bundle"));
    std::fs::write(&talk, read(&mut carrier, WAY, "talk", size("talk"))).unwrap();
    std::fs::write(&code, read(&mut carrier, WAY, "code", size("code"))).unwrap();
    let unpacked = Command::new("gzip").arg("-dc").arg(&talk).output().unwrap();
    assert!(unpacked.status.success() && String::from_utf8_lossy(&unpacked.stdout).contains("hello there"));
    assert!(git_in(&folder, &["bundle", "verify", code.to_str().unwrap()]).contains(WAY));
    // It opens there now: nothing is said here any more.
    assert!(carry(&mut carrier, &format!(r#""way":"{WAY}","opens":true"#)).contains(r#""ok":true"#));
    client.until(|l| l.contains(&at(WAY, "opens")));
    for late in [r#"{"do":"send","text":"one more","when":"now"}"#, r#"{"do":"carry","stay":true}"#] {
        let said = client.ask(late);
        assert!(said.contains("It continues on studio now: a moment."), "{said}");
    }
    let went = r#""went":{"to":"studio","profile":"claude","session":"306505f1-ed48-4685-bd9d-5cff75e4f1e3","said":".env stayed behind.","at":9e15}"#;
    for _ in 0..2 {
        assert!(carry(&mut carrier, &format!(r#""way":"{WAY}",{went}"#)).contains(r#""ok":true"#), "told twice, it is one");
    }
    let state = client.until(|l| l.contains(r#""carried":{"#)).pop().unwrap();
    assert!(state.contains(r#""carried":{"to":"studio","of":"computer","profile":"claude","session":"306505f1-ed48-4685-bd9d-5cff75e4f1e3""#) && state.contains(r#""said":".env stayed behind.""#) && !state.contains(r#""carry":{"#), "{state}");
    // What waited is there now, and the work stands as it stood.
    let (_, now) = Client::hello(&ms, &id, HELLO);
    assert!(!now.join("\n").contains("then the docs") && now.join("\n").contains(r#""carried":{"to":"studio""#), "{now:?}");
    assert_eq!(stands(&folder), before);
    assert!(std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats/across")).into_iter().flatten().next().is_none(), "what was packed is gone");
}

#[test]
fn whoever_has_it_stay_or_writes_in_it_keeps_it_here_with_nothing_of_it_left() {
    let (ms, folder, id, mut client) = chat_there();
    let before = stands(&folder);
    let (mut carrier, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#);
    assert!(carry(&mut client, r#""stay":true"#).contains("It is not on its way anywhere."));
    // Before it is packed, as its turn runs.
    client.sends("approve", "sent");
    let card = card_id(&client.until(|l| l.contains(r#""kind":"ask""#)).join("\n"));
    goes(&mut carrier, "first", WAY);
    client.until(|l| l.contains(&at(WAY, "waits")));
    goes(&mut carrier, "second", OTHER);
    assert!(answer(&mut carrier, "second").contains("It goes on elsewhere already: a moment."));
    assert!(carry(&mut client, r#""stay":true"#).contains(r#""ok":true"#));
    assert!(answer(&mut carrier, "first").contains("It stays here."));
    client.ask(&format!(r#"{{"do":"answer","ask":"{card}","choice":"allow"}}"#));
    quiet(&mut client);
    // While it is sent, by one more message.
    goes(&mut carrier, "third", OTHER);
    let packed = answer(&mut carrier, "third");
    assert!(packed.contains(r#""parts":{"told":"#), "{packed}");
    client.until(|l| l.contains(&at(OTHER, "sends")));
    send(&mut client, "one more here");
    let said = quiet(&mut client);
    assert!(said.contains("You said: one more here") && !said.lines().last().unwrap().contains(r#""carry":{"#), "{said}");
    assert!(carry(&mut carrier, &format!(r#""way":"{OTHER}","read":"told","from":0"#)).contains("It stays here."));
    // Why it did not go on stands there until its person has it tried again.
    goes(&mut carrier, "fourth", WAY);
    assert!(answer(&mut carrier, "fourth").contains(r#""ok":true"#));
    carrier.say(&format!(r#"{{"key":"failed","do":"carry","way":"{WAY}","failed":"The way to studio was lost."}}"#));
    client.until(|l| l.contains(r#""failed":"The way to studio was lost.","again":true"#));
    assert!(carry(&mut client, r#""again":true"#).contains(r#""ok":true"#));
    assert!(answer(&mut carrier, "failed").contains(r#""again":true"#));
    // Whoever carries it is gone for good: a new one begins.
    carrier.say(&format!(r#"{{"key":"lost","do":"carry","way":"{WAY}","failed":"The way to studio was lost."}}"#));
    client.until(|l| l.contains(r#""again":true"#));
    drop(carrier);
    client.until(|l| l.contains(r#""failed":"The way to studio was lost.""#) && !l.contains(r#""again":true"#));
    assert!(carry(&mut client, r#""again":true"#).contains("Have it go on there once more"));
    assert!(carry(&mut client, r#""stay":true"#).contains(r#""ok":true"#));
    assert_eq!(stands(&folder), before);
}

/// Its agent asks in its own Terminal, by a command there: that moves nothing,
/// stands in the state until its person said something to it, and is for its own
/// conversation alone.
#[test]
fn an_agent_asks_for_another_computer_and_its_person_says_no() {
    let (ms, _, id, mut client) = chat_there();
    const ASKED: &str = r#""carry":{"to":"studio","of":"computer","at":"asked","why":"this needs a Mac"}"#;
    send(&mut client, r#"runs "$MOONSHIP_EXE" chat carry --ask studio --why "this needs a Mac""#);
    let said = quiet(&mut client);
    assert!(said.contains("It said: Asked.") && said.lines().last().unwrap().contains(ASKED), "{said}");
    send(&mut client, "still here");
    let still = quiet(&mut client);
    assert!(still.contains("You said: still here") && still.lines().last().unwrap().contains(ASKED), "{still}");
    // Another program asks for a conversation that is not its own.
    let exe = ms.dir.join("moonship");
    let other = ms.open(&["/bin/sh", "-c", &format!("MOONSHIP_TERMINAL={id} '{}' chat carry --ask studio; echo exit $?; exec cat", exe.display())]);
    ms.wait_for_screen(&other, |rows| rows.iter().any(|r| r.starts_with("exit ")));
    let refused = ms.ok(&["read", &other]);
    assert!(refused.contains("A program can do this for its own Terminal alone.") && refused.contains("exit 1"), "{refused}");
    // A No: nothing of it stands there any more, for whoever comes, too.
    assert!(carry(&mut client, r#""stay":true"#).contains(r#""ok":true"#));
    let (_, now) = Client::hello(&ms, &id, HELLO);
    assert!(!now.join("\n").contains(r#""carry":{"#), "{now:?}");
}

#[test]
fn a_conversation_in_a_terminal_is_packed_from_beside_it() {
    let (ms, folder) = in_a_repository();
    let id = claude_terminal(&ms);
    let (mut client, first) = Client::reach(&ms, &id);
    assert!(first.join("\n").contains(r#""rules","name","agent","account","computer"]"#), "{first:?}");
    let (mut carrier, _) = Client::reach(&ms, &id);
    goes(&mut carrier, "packs", WAY);
    let packed = answer(&mut carrier, "packs");
    let told = String::from_utf8(read(&mut carrier, WAY, "told", number(&packed, "told").unwrap())).unwrap();
    assert!(told.contains(r#""chat":false"#) && told.contains(&format!(r#""folder":"{}""#, folder.display())), "{told}");
    // Something said in the Terminal meanwhile is in what goes: it is packed
    // anew.
    say(&ms, &id, "writes b.txt said there", "wrote said there", 1);
    client.until(|l| l.contains("writes b.txt said there"));
    assert!(carry(&mut carrier, &format!(r#""way":"{WAY}","read":"talk","from":0"#)).contains("It went on here since it was packed."));
    goes(&mut carrier, "anew", WAY);
    let anew = answer(&mut carrier, "anew");
    let talk = ms.dir.join("talk.gz");
    std::fs::write(&talk, read(&mut carrier, WAY, "talk", number(&anew, "talk").unwrap())).unwrap();
    let unpacked = Command::new("gzip").arg("-dc").arg(&talk).output().unwrap();
    assert!(String::from_utf8_lossy(&unpacked.stdout).contains("said there"));
    // Another conversation begins there in its place: that one goes nowhere.
    say(&ms, &id, "/clear", "cleared", 1);
    client.until(|l| l.contains(r#""state":{"#) && !l.contains(r#""carry":{"#));
    assert!(carry(&mut carrier, &format!(r#""way":"{WAY}","read":"talk","from":0"#)).contains("It stays here."));
}
