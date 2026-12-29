//! The box an alert travels in, from the Core that locks it to the phone
//! whose key opens it: what is in it, how long it is, and the mark by which
//! two alerts are of one conversation. The relay and the services of Apple
//! and Google carry it and cannot open it.
//!
//! A box is a byte that says which box this is (1), the twelve that make it
//! another than every box before under its key, and the cipher with its tag,
//! which proves that first byte too. Its text is a JSON object, filled with
//! spaces up to one of three lengths, so that its size tells little. The
//! phones' tests and this file's open the same boxes
//! (`tests/alerts/boxes.json`).

use super::cipher::{KEY, NONCE, seal};
use crate::chat::js::J;
use crate::notifications::{Kind, clip};

/// Which box this is.
const VERSION: u8 = 1;

/// How long the text of a box is: the first of these it fits in.
pub const SIZES: [usize; 3] = [512, 1024, 2048];

/// The most bytes of the title and of a row's name in it, of a project's
/// name, of a computer's or an agent's, and of the first line of what is
/// said. Without that line the rest always fits the largest size, whatever
/// is in the names.
const TITLE: usize = 200;
const PROJECT: usize = 100;
const NAME: usize = 60;
const WORDS: usize = 1000;

/// The key a phone made for this computer alone.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(pub [u8; KEY]);

impl std::fmt::Debug for Key {
    /// Never shown, wherever what has it is written out.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(…)")
    }
}

/// What makes the next box of a key another than all before it: the
/// microseconds of the clock, or one more than the last box had, whichever
/// is more, and four bytes by chance. The clock alone keeps a key's boxes
/// apart where what was kept of the last is an older copy of the file, and
/// the bytes by chance where two computers have the same copy.
pub fn nonce(last: &mut u64, micros: u64) -> [u8; NONCE] {
    *last = micros.max(last.saturating_add(1));
    let mut nonce = [0; NONCE];
    let _ = crate::sys::random(&mut nonce[8..]);
    nonce[..8].copy_from_slice(&last.to_be_bytes());
    nonce
}

/// `text` in a box: filled to its size, locked, and in base64, as the relay
/// takes it.
pub fn boxed(key: &Key, nonce: &[u8; NONCE], text: &str) -> String {
    let mut text = text.as_bytes().to_vec();
    text.resize(SIZES.into_iter().find(|size| text.len() <= *size).unwrap_or(text.len()), b' ');
    let sealed = seal(&key.0, nonce, &[VERSION], &text);
    crate::hearing::base64(&[&[VERSION], nonce.as_slice(), &sealed].concat())
}

/// The mark of what an alert is of, the same for every alert of it: a later
/// one takes an earlier one's place on the phone by it. It is made with the
/// phone's key, so that it tells whoever carries it nothing, and is another
/// on every phone.
pub fn mark(key: &Key, of: &str) -> String {
    hmac(&key.0, of.as_bytes())[..16].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The mark of the word that an address is about to end: the same from
/// every computer, so that a phone several of them tell shows it once.
pub const RENEW: &str = "00000000000000000000000000000000";

/// HMAC with SHA-256, RFC 2104.
fn hmac(key: &[u8; KEY], text: &[u8]) -> [u8; 32] {
    let pad = |with: u8| {
        let mut block = [with; 64];
        block.iter_mut().zip(key).for_each(|(byte, key)| *byte ^= key);
        block
    };
    let inner = crate::sys::sha256(&[pad(0x36).as_slice(), text].concat());
    crate::sys::sha256(&[pad(0x5c).as_slice(), &inner].concat())
}

/// What an alert is: the phone says it in its own language by these words,
/// and as the box says it where it does not know them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// A notification of this computer.
    Notice,
    /// The question an alert before told of waits no more.
    Answered,
    /// The person asked for one, to see whether they come.
    Test,
    /// The phone's address ends in a week.
    Renew,
}

impl What {
    pub fn word(self) -> &'static str {
        match self {
            What::Notice => "notice",
            What::Answered => "answered",
            What::Test => "test",
            What::Renew => "renew",
        }
    }

    fn named(word: &str) -> Option<What> {
        [What::Notice, What::Answered, What::Test, What::Renew].into_iter().find(|what| what.word() == word)
    }
}

/// What is in a box: what the phone shows, and where a press on it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    pub what: What,
    /// The notification's number on its computer, as its list has it.
    pub number: u64,
    /// The second it came, by the clock of its computer.
    pub at: u64,
    /// The computer, as it calls itself.
    pub computer: String,
    pub kind: Option<Kind>,
    /// What an agent that asks waits for, as its Status says it:
    /// permission, question or auth.
    pub why: String,
    /// The agent it is of, by its name: with the kind, all a phone needs to
    /// say the title in its own language.
    pub agent: String,
    pub title: String,
    pub project: String,
    /// Its row in the list: a workspace, or an agent's tab.
    pub row: String,
    /// The first line of what is said or asked.
    pub words: String,
    /// Its Terminal, and the Keeper whose number that is: after a restart
    /// of the computer the number is another's.
    pub terminal: u32,
    pub keeper: crate::restore::Owner,
    pub workspace: String,
    /// How many other conversations of this computer wait for an answer.
    pub more: usize,
}

impl News {
    pub fn new(what: What, at: u64, title: impl Into<String>) -> News {
        News {
            what,
            number: 0,
            at,
            computer: String::new(),
            kind: None,
            why: String::new(),
            agent: String::new(),
            title: title.into(),
            project: String::new(),
            row: String::new(),
            words: String::new(),
            terminal: 0,
            keeper: (0, 0),
            workspace: String::new(),
            more: 0,
        }
    }

    /// The text of its box: what is empty is left out, and of what is said
    /// only as much as the largest box takes.
    pub fn text(&self) -> String {
        let mut words = clip(self.words.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default(), WORDS);
        loop {
            let text = self.json(&words);
            if text.len() <= SIZES[2] || words.is_empty() {
                return text;
            }
            // A quote or a backslash takes two bytes there: less by what is
            // too much, and once more where that was not enough.
            let most = words.len().saturating_sub((text.len() - SIZES[2]).max("…".len()) + "…".len());
            words = clip(&words, most);
            if !words.is_empty() {
                words.push('…');
            }
        }
    }

    fn json(&self, words: &str) -> String {
        let name = |text: &str, most: usize| clip(&text.replace('\n', " "), most);
        let short = News {
            computer: name(&self.computer, NAME),
            agent: name(&self.agent, NAME),
            title: name(&self.title, TITLE),
            project: name(&self.project, PROJECT),
            row: name(&self.row, TITLE),
            words: words.to_owned(),
            ..self.clone()
        };
        short.whole().text()
    }

    /// All of it, as the Core keeps what waits; what is empty is left out.
    pub fn whole(&self) -> J {
        let mut all = J::obj().with("what", self.what.word());
        if self.number > 0 {
            all.set("number", self.number);
        }
        all.set("at", self.at);
        let kind = self.kind.map(Kind::word).unwrap_or_default();
        for (member, text) in [
            ("computer", self.computer.as_str()),
            ("kind", kind),
            ("why", &self.why),
            ("agent", &self.agent),
            ("title", &self.title),
            ("project", &self.project),
            ("row", &self.row),
            ("words", &self.words),
        ] {
            if !text.is_empty() {
                all.set(member, text);
            }
        }
        if self.terminal != 0 {
            all.set("terminal", u64::from(self.terminal));
            all.set("keeper", keeper_word(self.keeper));
        }
        if !self.workspace.is_empty() {
            all.set("workspace", self.workspace.as_str());
        }
        if self.more > 0 {
            all.set("more", self.more);
        }
        all
    }

    /// What was kept of one, its Terminal of the Keeper `keeper`.
    pub fn read(all: &J, keeper: crate::restore::Owner) -> Option<News> {
        let text = |member: &str| all.str(member).unwrap_or_default().to_owned();
        let number = |member: &str| all.num(member).unwrap_or(0.) as u64;
        Some(News {
            what: What::named(all.str("what")?)?,
            number: number("number"),
            at: number("at"),
            computer: text("computer"),
            kind: all.str("kind").and_then(Kind::named),
            why: text("why"),
            agent: text("agent"),
            title: text("title"),
            project: text("project"),
            row: text("row"),
            words: text("words"),
            terminal: number("terminal") as u32,
            keeper,
            workspace: text("workspace"),
            more: number("more") as usize,
        })
    }
}

/// A Keeper as a Bridge's greeting names it, its number and when it
/// started, in base64.
pub fn keeper_word((pid, started): crate::restore::Owner) -> String {
    crate::hearing::base64(&[pid.to_le_bytes().as_slice(), &started.to_le_bytes()].concat())
}

#[cfg(test)]
pub mod tests {
    use super::super::cipher::{TAG, open};
    use super::*;

    /// Opens a box as a phone does: its text without what fills it.
    pub fn opened(key: &Key, boxed: &str) -> Option<String> {
        let sealed = crate::resume::base64(boxed.as_bytes())?;
        let (first, rest) = sealed.split_first_chunk::<1>()?;
        let (nonce, rest) = rest.split_first_chunk::<NONCE>()?;
        let text = (first == &[VERSION]).then(|| open(&key.0, nonce, first, rest))??;
        Some(String::from_utf8(text).ok()?.trim_end_matches(' ').to_owned())
    }

    fn key(of: &J) -> Key {
        Key(crate::resume::base64(of.str("key").unwrap().as_bytes()).unwrap().try_into().unwrap())
    }

    /// The boxes the phones' tests open too, made with another program's
    /// cipher: a Core that locked them another way, or a phone that read
    /// them another way, would show "News from an agent" for every alert.
    #[test]
    fn the_boxes_the_phones_open_open_here_and_are_locked_the_same() {
        let all = J::parse(include_str!("../../tests/alerts/boxes.json")).unwrap();
        assert!(all.arr("boxes").len() >= 12 && all.arr("refused").len() >= 11 && all.arr("marks").len() >= 6);
        for case in all.arr("boxes") {
            let (name, text) = (case.str("name").unwrap(), case.str("text").unwrap());
            assert_eq!(opened(&key(case), case.str("box").unwrap()).as_deref(), Some(text), "{name}");
            // Locked here with the same twelve bytes, it is the same box.
            let bytes = crate::resume::base64(case.str("box").unwrap().as_bytes()).unwrap();
            assert!(SIZES.contains(&(bytes.len() - 1 - NONCE - TAG)), "{name}");
            assert_eq!(boxed(&key(case), &bytes[1..13].try_into().unwrap(), text), case.str("box").unwrap(), "{name}");
        }
        for case in all.arr("refused") {
            assert_eq!(opened(&key(case), case.str("box").unwrap()), None, "{}", case.str("name").unwrap());
        }
        for case in all.arr("marks") {
            assert_eq!(mark(&key(case), case.str("of").unwrap()), case.str("mark").unwrap());
        }
    }

    /// RFC 4231's first two examples, the second's key shorter than a block.
    #[test]
    fn the_marks_hash_is_the_rfcs() {
        let filled = |key: &[u8]| std::array::from_fn(|i| key.get(i).copied().unwrap_or(0));
        let hex = |bytes: [u8; 32]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(hmac(&filled(&[0x0b; 20]), b"Hi There")), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
        assert_eq!(hex(hmac(&filled(b"Jefe"), b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    /// The security kind: two boxes of a key with the same nonce tell what
    /// is in both and let anyone make a third. Never the same, whatever the
    /// clock does: it stands still, goes back, or the file is an old copy.
    #[test]
    fn no_two_boxes_of_a_key_ever_have_the_same_nonce() {
        let mut seen = std::collections::BTreeSet::new();
        let mut last = 0;
        for micros in [1_000, 1_000, 1_000, 999, 0, 1_001, 5_000, 4_000, 4_001, u64::MAX / 2, 7] {
            let before = last;
            let nonce = nonce(&mut last, micros);
            assert!(last > before, "it only rises");
            assert!(seen.insert(nonce[..8].to_vec()), "{micros}");
        }
        // An older copy of what was kept, while the clock went on.
        let (mut kept, mut copy) = (1_000, 1_000);
        assert_ne!(nonce(&mut kept, 2_000)[..8], nonce(&mut copy, 2_001)[..8]);
        // Two computers with the same copy, in the same microsecond: apart
        // by chance.
        let (mut one, mut other) = (1_000, 1_000);
        assert_ne!(nonce(&mut one, 2_000), nonce(&mut other, 2_000));
    }

    fn news() -> News {
        News {
            number: 412,
            computer: "studio".into(),
            kind: Some(Kind::Asks),
            why: "permission".into(),
            agent: "Claude Code".into(),
            project: "orbit".into(),
            row: "Fix the flaky retry test".into(),
            words: "Run cargo bench --bench retry?".into(),
            terminal: 12,
            keeper: (4711, 1_766_480_400_123_456),
            workspace: "7f3a90c1d2e4f506".into(),
            ..News::new(What::Notice, 1_766_500_000, "Claude Code needs your approval")
        }
    }

    /// Word for word what the phones' tests read.
    #[test]
    fn what_is_in_a_box_is_what_the_phones_read() {
        let all = J::parse(include_str!("../../tests/alerts/boxes.json")).unwrap();
        let text = |name: &str| all.arr("boxes").iter().find(|case| case.str("name") == Some(name)).and_then(|case| case.str("text")).unwrap().to_owned();
        assert_eq!(news().text(), text("a question for approval"));
        let more = News {
            number: 415,
            at: 1_766_500_040,
            why: "question".into(),
            agent: "Codex".into(),
            title: "Codex asks you".into(),
            row: "skip-idle-frames".into(),
            words: "Which of the two should stay?".into(),
            terminal: 15,
            workspace: "0c11aa77be920d3f".into(),
            more: 3,
            ..news()
        };
        assert_eq!(more.text(), text("a question, while three other conversations wait"));
        // What is not there is left out, and what is of no Terminal names none.
        let checks = News { number: 433, kind: Some(Kind::Checks), project: "orbit".into(), row: "Fix the flaky retry test".into(), computer: "studio".into(), words: "\n  unit (ubuntu-latest)  \nand more".into(), workspace: "7f3a90c1d2e4f506".into(), ..News::new(What::Notice, 1_766_503_700, "Checks failed on #42") };
        assert_eq!(checks.text(), text("of no agent and no Terminal"));
        let test = News { computer: "workshop".into(), words: "Alerts from workshop arrive here.".into(), ..News::new(What::Test, 1_766_500_200, "Moonship") };
        assert_eq!(test.text(), text("a test"));
    }

    /// However long what is said and the names are, and whatever is in
    /// them, the box is one of three sizes and its text whole JSON.
    #[test]
    fn whatever_is_said_fits_the_largest_box() {
        for piece in ["\"", "\\", "ş", "🌙", "a", "\t", "\u{7}", "日本語 ", "\"\\"] {
            for many in [0, 1, 10, 100, 333, 1000, 5000] {
                let long = piece.repeat(many);
                let all = News { title: long.clone(), project: long.clone(), row: long.clone(), computer: long.clone(), agent: long.clone(), words: format!("{long}\nsecond line"), more: 299, number: u64::from(u32::MAX), ..news() };
                let text = all.text();
                assert!(text.len() <= SIZES[2], "{piece:?} {many}: {}", text.len());
                let read = J::parse(&text).unwrap_or_else(|| panic!("{piece:?} {many}: {text}"));
                assert_eq!(read.num("terminal"), Some(12.));
                assert!(long.trim().is_empty() || !read.str("words").unwrap_or_default().contains("second"));
                let sealed = boxed(&Key([3; 32]), &[many as u8; NONCE], &text);
                assert!(SIZES.contains(&(crate::resume::base64(sealed.as_bytes()).unwrap().len() - 29)));
                // What the services take at most, with what stands around it.
                assert!(sealed.len() < 2800, "{}", sealed.len());
            }
        }
        // What had to go is said to be missing.
        let cut = News { words: "\"".repeat(1000), title: "\\".repeat(200), ..news() };
        assert!(J::parse(&cut.text()).unwrap().str("words").unwrap().ends_with('…'));
        // A key never shows where a value is written out.
        assert_eq!(format!("{:?}", Key([9; 32])), "Key(…)");
    }
}
