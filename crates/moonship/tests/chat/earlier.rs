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

/// The iPhone's reader of 0.16.0, transcribed line for line from
/// mobile/Bridge/Sources/MoonshipBridge/Protocol.swift at that tag
/// (`Reader`, `sidebar()`, `pane()` and `case 14`); Android's Reply.kt reads
/// the same. Only the Sidebar's last guard, on the order of its rows, is
/// left out.
struct Earlier<'a> {
    data: &'a [u8],
    at: usize,
}

type Got<T> = Result<T, &'static str>;

impl Earlier<'_> {
    fn available(&self) -> usize {
        self.data.len() - self.at
    }
    fn take(&mut self, n: usize) -> Got<&[u8]> {
        if self.available() < n {
            return Err("malformed");
        }
        self.at += n;
        Ok(&self.data[self.at - n..self.at])
    }
    fn u32(&mut self) -> Got<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Got<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn flag(&mut self) -> Got<bool> {
        Ok(self.u32()? != 0)
    }
    fn count(&mut self, limit: usize, stride: usize) -> Got<usize> {
        let n = self.u32()? as usize;
        if n > limit || n > self.available() / stride { Err("malformed") } else { Ok(n) }
    }
    fn ids(&mut self) -> Got<Vec<u32>> {
        let n = self.count(65536, 4)?;
        (0..n).map(|_| self.u32()).collect()
    }
    fn string(&mut self) -> Got<String> {
        let n = self.count(64 << 20, 1)?;
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| "malformed")
    }
    /// The Terminals of a pane.
    fn pane(&mut self, depth: usize, ids: &mut Vec<u32>) -> Got<()> {
        if depth > 64 {
            return Err("malformed");
        }
        let kind = self.u32()?;
        if kind == 0 {
            ids.push(self.u32()?);
            return Ok(());
        }
        let n = self.count(65536, 16)?;
        if kind > 2 || n < 2 {
            return Err("malformed");
        }
        for _ in 0..n {
            self.pane(depth + 1, ids)?;
            if self.u64()? == 0 {
                return Err("malformed");
            }
        }
        Ok(())
    }
    /// A Sidebar (tag 13): the Terminals of its rows, and its inbox and
    /// projects revisions.
    fn sidebar(frame: &[u8]) -> Got<(Vec<u32>, u64, u64)> {
        let mut r = Earlier { data: frame, at: 1 };
        let mut all = Vec::new();
        for _ in 0..r.count(65536, 8)? {
            r.pane(0, &mut all)?;
        }
        let ids: std::collections::HashSet<u32> = all.iter().copied().collect();
        if ids.len() != all.len() {
            return Err("malformed");
        }
        r.ids()?;
        r.ids()?;
        let mut parents = std::collections::HashMap::new();
        for _ in 0..r.count(65536, 8)? {
            let (child, parent) = (r.u32()?, r.u32()?);
            if child <= parent || !ids.contains(&child) || !ids.contains(&parent) || parents.insert(child, parent).is_some() {
                return Err("malformed");
            }
        }
        r.u32()?;
        let inbox = if r.available() > 0 { r.u64()? } else { 0 };
        let projects = if r.available() > 0 { r.u64()? } else { 0 };
        Ok((all, inbox, projects))
    }
    /// Facts (tag 14): the Terminal they are of.
    fn facts(frame: &[u8]) -> Got<u32> {
        let mut r = Earlier { data: frame, at: 1 };
        let id = r.u32()?;
        r.string()?;
        r.string()?;
        r.flag()?;
        r.u32()?;
        for _ in 0..4 {
            r.string()?;
        }
        r.u64()?;
        if r.available() > 0 {
            r.flag()?;
        }
        if r.available() > 0 {
            r.string()?;
        }
        if r.available() > 0 {
            r.string()?;
        }
        if r.available() > 0 {
            r.flag()?;
        }
        if r.available() > 0 {
            let (questions, revision) = (r.u32()?, r.u64()?);
            if !(1..=128).contains(&questions) || revision == 0 {
                return Err("malformed");
            }
        }
        Ok(id)
    }
}

#[test]
fn a_phone_of_before_reads_what_a_core_with_a_chat_tells_it() {
    let ms = Moonship::new();
    let shell = ms.open(&["sh", "-c", "read x"]);
    let id = super::play(&ms, SCRIPT);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ms.ok(&["layout"]).contains(&format!("chat {id} ")) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    let chat: u32 = id.parse().unwrap();
    let frames = followed(&ms, |frames| frames.iter().any(|f| f[0] == 13) && frames.iter().filter(|f| f[0] == 14).count() >= 2);
    let sidebar = frames.iter().find(|f| f[0] == 13).unwrap();
    // The new Core names the chat at the Sidebar's end; a phone of before
    // reads every row and leaves that unread.
    assert!(sidebar.windows(32).any(|w| w.iter().all(u8::is_ascii_hexdigit)), "the Sidebar names no chat");
    let (rows, inbox, projects) = Earlier::sidebar(sidebar).unwrap();
    assert!(rows.contains(&chat) && rows.contains(&shell.parse().unwrap()), "{rows:?}");
    // Its revisions are the Core's, not the chats taken for them: nothing
    // is in the inbox yet, and the projects' is the one a newer reader reads.
    assert_eq!(inbox, 0);
    assert_ne!(projects, 0);
    for facts in frames.iter().filter(|f| f[0] == 14) {
        assert!(Earlier::facts(facts).is_ok(), "{facts:?}");
    }
    // Why the chat is not told in Facts: such a phone takes Facts with no
    // questions and bytes after them for broken.
    let string = |frame: &mut Vec<u8>, text: &str| {
        frame.extend((text.len() as u32).to_le_bytes());
        frame.extend(text.as_bytes());
    };
    let mut facts = vec![14];
    facts.extend(chat.to_le_bytes());
    for text in ["Claude Code", "moonship"] {
        string(&mut facts, text);
    }
    facts.extend([0u8; 8]);
    for text in ["done", "", "claude", "Done"] {
        string(&mut facts, text);
    }
    facts.extend(0u64.to_le_bytes());
    facts.extend(0u32.to_le_bytes());
    for text in ["/orbit", "Orbit"] {
        string(&mut facts, text);
    }
    facts.extend(1u32.to_le_bytes());
    assert_eq!(Earlier::facts(&facts), Ok(chat));
    let mut told_in_facts = facts;
    told_in_facts.extend(0u32.to_le_bytes());
    told_in_facts.extend(0u64.to_le_bytes());
    string(&mut told_in_facts, "0123456789abcdef0123456789abcdef");
    assert_eq!(Earlier::facts(&told_in_facts), Err("malformed"));
    // An earlier phone sees the Terminal as one: its screen is the transcript,
    // which the chat draws after the Core knows of it.
    ms.wait_for_screen(&id, |rows| ["› Skip the frames", "Idle frames cost nothing now."].iter().all(|said| rows.iter().any(|row| row.contains(said))));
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
