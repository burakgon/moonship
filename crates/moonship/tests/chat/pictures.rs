//! The pictures of a conversation: told with its items, their bytes by item
//! and number, for each kind of agent and for one that runs in a Terminal.
use super::claude::{claude_chat, quiet, send};
use super::follow::{claude_terminal, records, say, tool, user};
use super::*;

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encoded(bytes: &[u8]) -> String {
    let digit = |chunk: &[u8], n: usize| {
        let bits = chunk.iter().chain([&0, &0]).take(3).fold(0, |bits, byte| bits << 8 | u32::from(*byte));
        if n > chunk.len() { '=' } else { DIGITS[(bits >> (18 - 6 * n) & 63) as usize] as char }
    };
    bytes.chunks(3).flat_map(|chunk| (0..4).map(move |n| digit(chunk, n))).collect()
}

fn decoded(text: &str) -> Vec<u8> {
    let digits: Vec<u32> = text.bytes().filter_map(|b| DIGITS.iter().position(|d| *d == b)).map(|d| d as u32).collect();
    digits.chunks(4).flat_map(|four| {
        let bits = four.iter().chain([&0, &0, &0]).take(4).fold(0, |bits, digit| bits << 6 | digit);
        bits.to_be_bytes()[1..four.len()].to_vec()
    }).collect()
}

/// What a PNG of that size says of itself, and `more` bytes of it.
fn picture(width: u32, height: u32, more: usize) -> Vec<u8> {
    let head = [b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice(), &width.to_be_bytes(), &height.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    head.into_iter().chain((0..more).map(|n| (n * 7 + width as usize) as u8)).collect()
}

/// Picture `n` of item `id`, part by part, as a client asks for it.
fn fetch(client: &mut Client, id: &str, n: usize) -> Result<Vec<u8>, String> {
    let mut all = Vec::new();
    loop {
        let answer = client.ask(&format!(r#"{{"do":"picture","id":"{id}","n":{n},"from":{}}}"#, all.len()));
        if let Some(why) = field(&answer, "error") {
            return Err(why);
        }
        let part = decoded(&field(&answer, "data").unwrap());
        assert!(!part.is_empty() && part.len() <= 192 << 10, "{} bytes", part.len());
        all.extend(part);
        if all.len() as u64 == number(&answer, "bytes").unwrap() {
            assert_eq!(field(&answer, "type").as_deref(), Some("image/png"));
            return Ok(all);
        }
    }
}

/// How an item says what `bytes` are.
fn said(bytes: &[u8]) -> String {
    let side = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    format!(r#"{{"type":"image/png","bytes":{},"w":{},"h":{}}}"#, bytes.len(), side(16), side(20))
}

#[test]
fn what_an_agent_looked_at_is_told_with_its_steps_and_kept_with_the_chat() {
    let (ms, id, mut client) = claude_chat();
    let all = [picture(1600, 1000, 500_000), picture(640, 480, 10), picture(480, 640, 20)];
    std::fs::create_dir_all(ms.dir.join("home/pictures")).unwrap();
    for (n, bytes) in all.iter().enumerate() {
        std::fs::write(ms.dir.join(format!("home/pictures/{n}.png")), bytes).unwrap();
    }
    send(&mut client, "look");
    let turn = quiet(&mut client);
    assert!(turn.contains(&format!(r#""pictures":[{}]"#, said(&all[0]))) && turn.contains(&format!(r#""pictures":[{},{}]"#, said(&all[1]), said(&all[2]))), "{turn}");
    // Their bytes go only to who asks for them, and where they are to none.
    assert!(turn.len() < 60_000 && !turn.contains(r#""from":["#), "{} bytes", turn.len());
    assert_eq!([fetch(&mut client, "toolu_look", 0), fetch(&mut client, "toolu_shots", 0), fetch(&mut client, "toolu_shots", 1)], all.clone().map(Ok));
    // Asked twice under one key, it is read twice: it is no change.
    let ask = |client: &mut Client, n: usize| {
        client.say(&format!(r#"{{"key":"same","do":"picture","id":"toolu_shots","n":{n}}}"#));
        client.until(|l| l.contains(r#""re":"same""#)).pop().unwrap()
    };
    assert!(ask(&mut client, 0).contains(r#""bytes":39"#) && ask(&mut client, 1).contains(r#""bytes":49"#));
    // Where there is none it says so.
    for (item, n) in [("toolu_look", 1), ("toolu_shots", 2), ("toolu_shots", 99)] {
        assert_eq!(fetch(&mut client, item, n), Err("The picture is no longer there.".into()), "{item} {n}");
    }
    assert_eq!(fetch(&mut client, "none", 0), Err("There is no such item.".into()));
    // What the person sent is told and asked for the same way, and only
    // what is a picture.
    let mut file = |name: &str, bytes: &[u8]| {
        let file = field(&client.ask(&format!(r#"{{"do":"file","name":"{name}","type":"image/png","bytes":{}}}"#, bytes.len())), "file").unwrap();
        client.ask(&format!(r#"{{"do":"part","file":"{file}","data":"{}"}}"#, encoded(bytes)));
        file
    };
    let (shot, fake) = (file("shot.png", &all[1]), file("fake.png", b"no picture"));
    let sent = field(&client.ask(&format!(r#"{{"do":"send","text":"And these?","files":["{shot}","{fake}"]}}"#)), "id").unwrap();
    let turn = quiet(&mut client);
    assert!(turn.contains(r#""name":"shot.png","type":"image/png","bytes":39,"path":""#) && turn.contains(r#","w":640,"h":480},{"name":"fake.png","type":"image/png","bytes":10,"path":""#) && !turn.contains(r#"fake.png","type":"image/png","bytes":10,"w""#), "{turn}");
    assert_eq!(fetch(&mut client, &sent, 0), Ok(all[1].clone()));
    assert_eq!(fetch(&mut client, &sent, 1), Err("The picture is no longer there.".into()));
    // The chat's program ends, its Terminal closes: opened again, the
    // conversation has them still, though the agent's own files are gone.
    let chat = field(&Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#).1[0], "chat").unwrap();
    ms.ok(&["close", &id]);
    std::fs::remove_dir_all(ms.dir.join("home/pictures")).unwrap();
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--open", &chat]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    assert!(first.join("\n").contains(&format!(r#""pictures":[{}]"#, said(&all[0]))), "{first:?}");
    assert_eq!([fetch(&mut client, "toolu_look", 0), fetch(&mut client, "toolu_shots", 1), fetch(&mut client, &sent, 0)], [&all[0], &all[2], &all[1]].map(|b| Ok(b.clone())));
}

#[test]
fn the_pictures_of_a_conversation_in_a_terminal_are_read_where_claude_code_wrote_them_and_go_along_into_a_chat() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let all = [picture(1200, 800, 400_000), picture(300, 200, 5), picture(30, 20, 6), picture(60, 40, 7)];
    let image = |n: usize| format!(r#"{{"type":"image","source":{{"type":"base64","media_type":"image/png","data":"{}"}}}}"#, encoded(&all[n]));
    let line = |uuid: &str, content: &str, at: &str| user(uuid, "@", at).replace(r#""content":"@""#, &format!(r#""content":[{content}]"#));
    records(&ms, "seen", &[
        line("typed", &format!(r#"{{"type":"text","text":"[Image #1] What is this, ü?"}},{}"#, image(1)), "02:01"),
        tool("a1", "toolu_seen", "Read", r#"{"file_path":"/tmp/shot.png"}"#, "02:02"),
        line("r1", &format!(r#"{{"type":"tool_result","tool_use_id":"toolu_seen","content":[{}]}}"#, image(0)), "02:03"),
    ]);
    // Typed while it worked: its words come first, its pictures once Claude
    // Code has taken it.
    records(&ms, "queued", &[r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-12-16T15:02:04.000Z","content":"[Image #2] [Image #3] And these"}"#.into()]);
    records(&ms, "taken", &[
        r#"{"type":"queue-operation","operation":"remove","timestamp":"2026-12-16T15:02:05.000Z","content":"[Image #2] [Image #3] And these"}"#.into(),
        format!(r#"{{"parentUuid":"r1","isSidechain":false,"attachment":{{"type":"queued_command","prompt":[{{"type":"text","text":"[Image #2] [Image #3] And these"}},{},{}],"source_uuid":"q1","inlinedImagePaths":["/tmp/a b/first.png","/tmp/second.png"]}},"type":"attachment","uuid":"x1","timestamp":"2026-12-16T15:02:05.000Z"}}"#, image(2), image(3)),
    ]);
    let (mut client, _) = Client::reach(&ms, &id);
    say(&ms, &id, "append seen", "appended", 1);
    let told = client.until(|l| l.contains(r#""id":"toolu_seen""#) && l.contains(r#""pictures""#)).join("\n");
    assert!(told.contains(&format!(r#""pictures":[{}]"#, said(&all[0]))), "{told}");
    // As they are seen there: the mark of a picture is the picture.
    assert!(told.contains(r#""id":"u-typed","kind":"user""#) && told.contains(r#""text":"What is this, ü?","files":[{"name":"Picture","type":"image/png""#), "{told}");
    say(&ms, &id, "append queued", "appended", 2);
    let queued = client.until(|l| l.contains("And these")).pop().unwrap();
    assert!(queued.contains(r#""text":"[Image #2] [Image #3] And these","files":[]"#), "{queued}");
    say(&ms, &id, "append taken", "appended", 3);
    let taken = client.until(|l| l.contains("second.png")).pop().unwrap();
    assert!(taken.contains(r#""text":"And these","files":[{"name":"first.png","type":"image/png","#), "{taken}");
    let waited = queued.split('"').find(|s| s.starts_with("q-")).unwrap().to_owned();
    assert!(taken.contains(&format!(r#""id":"{waited}""#)), "told again as another: {taken}");
    let every = [("toolu_seen", 0, 0), ("u-typed", 0, 1), (waited.as_str(), 0, 2), (waited.as_str(), 1, 3)];
    for (item, n, which) in every {
        assert_eq!(fetch(&mut client, item, n), Ok(all[which].clone()), "{item} {n}");
    }
    // Another that comes meanwhile has the same, also in parts of its own.
    let (mut other, first) = Client::reach(&ms, &id);
    assert!(first.join("\n").contains(r#""pictures":[{"type":"image/png","bytes":400029,"#));
    let half = |client: &mut Client, from: usize| number(&client.ask(&format!(r#"{{"do":"picture","id":"toolu_seen","n":0,"from":{from}}}"#)), "from").unwrap();
    assert_eq!((half(&mut client, 0), half(&mut other, 200_000), half(&mut client, 196_608)), (0, 200_000, 196_608));
    assert_eq!(fetch(&mut other, "toolu_seen", 0), Ok(all[0].clone()));
    // Gone on as a chat it keeps them, though the Terminal's records go.
    drop((client, other));
    let new = ms.ok(&["chat", "continue", &id]).trim().to_owned();
    let (mut client, first) = Client::hello(&ms, &new, r#"{"hello":1,"app":"test","last":40}"#);
    assert!(first.join("\n").contains(&format!(r#""pictures":[{}]"#, said(&all[0]))), "{first:?}");
    let kept = || std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats")).unwrap().flatten().filter(|e| e.path().is_dir()).flat_map(|e| std::fs::read_dir(e.path()).unwrap().flatten()).filter(|e| e.file_name().to_string_lossy().starts_with("picture-") && e.path().extension().is_none()).count();
    let deadline = Instant::now() + Duration::from_secs(10);
    while kept() < 4 {
        assert!(Instant::now() < deadline, "{} were kept", kept());
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::remove_dir_all(ms.dir.join("home/.claude/projects/stand-in")).unwrap();
    let items = first.join("\n");
    let waited = items.split('"').find(|s| s.starts_with("q-")).unwrap();
    for (item, n, which) in [("toolu_seen", 0, 0), ("u-typed", 0, 1), (waited, 0, 2), (waited, 1, 3)] {
        assert_eq!(fetch(&mut client, item, n), Ok(all[which].clone()), "{item} {n}");
    }
}

#[test]
fn a_picture_an_acp_agent_s_tool_gave_is_told_and_kept_as_claude_code_s_are() {
    let (_ms, mut client) = super::acp::acp_chat();
    let shot = picture(800, 600, 90);
    send(&mut client, &format!("look {}", encoded(&shot)));
    let turn = quiet(&mut client);
    assert!(turn.contains(&format!(r#""pictures":[{}]"#, said(&shot))) && turn.contains(r#""out":"The page""#) && !turn.contains(r#""from":["#), "{turn}");
    let step = turn.lines().rev().find(|l| l.contains(r#""pictures":["#)).and_then(|l| l.split(r#"{"id":""#).skip(1).find(|s| s.contains(r#""pictures":["#))).and_then(|s| s.split('"').next()).unwrap().to_owned();
    assert_eq!(fetch(&mut client, &step, 0), Ok(shot));
}
