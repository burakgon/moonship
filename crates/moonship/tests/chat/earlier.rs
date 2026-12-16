//! Windows and phones of before 0.18 against a Core with a chat's Terminal:
//! they see a Terminal with the plain transcript and a line to type in.
use super::*;

const SCRIPT: &str = r#"{"after":0,"set":[{"id":"i1","kind":"user","text":"Skip the frames","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-5000,"ms":4000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"Idle frames cost nothing now."}]}
"#;

/// The frames a follower of the Sidebar is sent, as they come.
fn followed(ms: &Moonship, until: impl Fn(&[Vec<u8>]) -> bool) -> Vec<Vec<u8>> {
    let mut core = UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
    core.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    core.write_all(&[1, 0, 0, 0, 19]).unwrap();
    let mut frames = Vec::new();
    while !until(&frames) {
        let mut len = [0u8; 4];
        core.read_exact(&mut len).unwrap();
        let mut frame = vec![0u8; u32::from_le_bytes(len) as usize];
        core.read_exact(&mut frame).unwrap();
        frames.push(frame);
    }
    frames
}

/// How the iPhone and Android apps since 0.15.8 read a Sidebar's end and
/// a Facts' (mobile/Bridge/Sources/MoonshipBridge/Protocol.swift at v0.16.0,
/// `sidebar()` and `case 14`; android Reply.kt the same): optional fields
/// while bytes are left, the questions only from 1 to 128 with a revision,
/// and whatever follows left unread. Rows and the rest are read as before.
fn earlier_phone_reads_the_end(after: &[u8], facts: bool) -> Result<(), &'static str> {
    let u64_at = |at: usize| after.get(at..at + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
    let u32_at = |at: usize| after.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    if facts {
        // inferred, folder, name, conversation as they come; then, if any
        // bytes are left, questions (1 to 128) and a revision not zero.
        if after.is_empty() {
            return Ok(());
        }
        let questions = u32_at(0).ok_or("short")?;
        let revision = u64_at(4).ok_or("short")?;
        return if (1..=128).contains(&questions) && revision != 0 { Ok(()) } else { Err("malformed") };
    }
    // inbox and projects revisions while bytes are left; the rest unread.
    if !after.is_empty() {
        u64_at(0).ok_or("short")?;
    }
    if after.len() > 8 {
        u64_at(8).ok_or("short")?;
    }
    Ok(())
}

#[test]
fn a_phone_of_before_reads_what_a_core_with_a_chat_tells_it() {
    let ms = Moonship::new();
    let id = super::play(&ms, SCRIPT);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ms.ok(&["layout"]).contains(&format!("chat {id} ")) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    let frames = followed(&ms, |frames| frames.iter().any(|f| f[0] == 13) && frames.iter().any(|f| f[0] == 14));
    for frame in &frames {
        match frame[0] {
            // The Sidebar: its rows, pins, unseen and helpers as an earlier
            // reader reads them, then its end. The new Core writes both
            // revisions and the chats there.
            13 => {
                let text = ms.ok(&["layout"]);
                assert!(text.contains(&format!("tab {id}")), "{text}");
                let end = frame.len() - (4 + 4 + 4 + 32) - 16;
                assert_eq!(earlier_phone_reads_the_end(&frame[end..], false), Ok(()));
            }
            // Facts carry nothing new: the same fields an earlier Core sent.
            14 => {
                let title = u32::from_le_bytes(frame[5..9].try_into().unwrap()) as usize;
                assert!(frame.len() > 9 + title);
            }
            _ => {}
        }
    }
    assert!(frames.iter().any(|f| f[0] == 13 && f.windows(32).any(|w| w.iter().all(u8::is_ascii_hexdigit))), "the Sidebar names no chat");
    // An earlier phone sees the Terminal as one: its screen is the transcript.
    let screen = ms.ok(&["read", &id]);
    assert!(screen.contains("› Skip the frames") && screen.contains("Idle frames cost nothing now."), "{screen}");
}

#[test]
#[ignore = "builds 0.17.0 the first time: cargo test --test e2e -- --ignored previous_version"]
fn a_window_and_commands_of_0_17_see_a_chats_terminal_as_a_terminal_previous_version() {
    let old = version_at("v0.17.0");
    let ms = Moonship::new();
    let id = super::play(&ms, SCRIPT);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ms.ok(&["layout"]).contains(&format!("chat {id} ")) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    let ok = |args: &[&str]| {
        let out = ms.command_from(&old, args).output().unwrap();
        assert!(out.status.success(), "0.17.0 {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    // The layout and the Sidebar read as before, the chat left unread.
    let layout = ok(&["layout"]);
    assert!(layout.contains(&format!("tab {id}")) && !layout.contains("chat "), "{layout}");
    let status = ok(&["status"]);
    assert!(status.contains(&id), "{status}");
    // The window shows the Terminal, and its line takes a message.
    let mut window = AppWindow::open_from(&ms, &old, &id);
    window.frame(&ms);
    let screen = ok(&["read", &id]);
    assert!(screen.contains("› Skip the frames") && screen.contains("Idle frames cost nothing now."), "{screen}");
    ok(&["write", &id, "from a window of before\r"]);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ms.ok(&["chat", "read", &id]).contains("› from a window of before") {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["chat", "read", &id]));
        std::thread::sleep(Duration::from_millis(50));
    }
    window.frame(&ms);
}
