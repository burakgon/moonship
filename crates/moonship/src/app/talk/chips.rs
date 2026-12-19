//! What goes into a chat's field besides words and files: quotes of what
//! was selected anywhere, each saying where it is from, and a long paste
//! kept as a file of its own; how what stands in the field is kept as a
//! draft, put aside (parked) and filled from outside.

use crate::chat::js::J;
use std::path::PathBuf;

/// What was selected somewhere and goes with the next message.
#[derive(Debug, Clone, PartialEq)]
pub struct Quote {
    /// Where it is from, as its chip says it: "src/render.rs:12-30",
    /// "Terminal 3", "github.com/rust-lang", "Claude Code's answer".
    pub from: String,
    pub text: String,
    /// Shown and sent as code (a terminal, a file, a diff), with the
    /// language of its fence where known ("rust", or "" for none); None
    /// for words.
    pub code: Option<String>,
}

impl Quote {
    pub fn j(&self) -> J {
        let mut j = J::obj().with("from", self.from.as_str()).with("text", self.text.as_str());
        if let Some(code) = &self.code {
            j.set("code", code.as_str());
        }
        j
    }

    pub fn of(j: &J) -> Option<Quote> {
        let text = j.str("text").filter(|t| !t.trim().is_empty())?.to_owned();
        Some(Quote { from: j.str("from").unwrap_or_default().to_owned(), text, code: j.str("code").map(str::to_owned) })
    }

    /// How many lines it has.
    pub fn lines(&self) -> usize {
        self.text.trim_end_matches('\n').lines().count().max(1)
    }

    /// Its first line that says something, for its chip.
    /// Its first line with words, as it reads: an answer's without the
    /// marks of its Markdown.
    pub fn first(&self) -> String {
        let line = self.text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
        if self.code.is_some() {
            return line.to_owned();
        }
        let line = line.trim_start_matches(['#', '>']).trim_start();
        line.replace("**", "").replace("__", "").replace('`', "")
    }

    /// The quote as Markdown, as the agent reads it: a quoted block whose
    /// first line says where it is from, code fenced inside it.
    pub fn markdown(&self) -> String {
        let mut out = String::new();
        if !self.from.is_empty() {
            out.push_str(&format!("> **{}**\n", self.from.replace('\n', " ")));
        }
        let body = self.text.trim_end_matches(['\n', '\r']);
        match &self.code {
            Some(language) => {
                let fence = "`".repeat(longest_run(body, '`').max(2) + 1);
                out.push_str(&format!("> {fence}{}\n", language.trim()));
                for line in split_lines(body) {
                    out.push_str(&format!("> {line}\n"));
                }
                out.push_str(&format!("> {fence}\n"));
            }
            None => {
                if !self.from.is_empty() {
                    out.push_str(">\n");
                }
                for line in split_lines(body) {
                    if line.trim().is_empty() {
                        out.push_str(">\n");
                    } else {
                        out.push_str(&format!("> {line}\n"));
                    }
                }
            }
        }
        out
    }
}

/// Every line break counts, so that no text gets out of its quote.
fn split_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\n', '\u{2028}', '\u{2029}']).map(|l| l.strip_suffix('\r').unwrap_or(l))
}

fn longest_run(text: &str, c: char) -> usize {
    let (mut most, mut now) = (0, 0);
    for d in text.chars() {
        now = if d == c { now + 1 } else { 0 };
        most = most.max(now);
    }
    most
}

/// The words a message goes with: its quotes first, each a quoted block,
/// then what was written.
pub fn message(quotes: &[Quote], text: &str) -> String {
    let mut out = String::new();
    for quote in quotes {
        out.push_str(&quote.markdown());
        out.push('\n');
    }
    out.push_str(text);
    if text.is_empty() {
        while out.ends_with('\n') {
            out.pop();
        }
    }
    out
}

/// What another part puts into a chat's field (FOR-NEIGHBOURS.md).
#[derive(Debug, Clone, Default)]
pub struct Fill {
    pub text: String,
    pub quotes: Vec<Quote>,
    /// Files already on the chat's computer, as a sent message's `files`
    /// name them: each with its `path`, `name`, `type` and `bytes`.
    pub kept: Vec<J>,
    /// Files of this computer, sent along as dropped ones are.
    pub local: Vec<String>,
    /// In place of what stands there, which is parked first; else after it.
    pub replace: bool,
}

impl Fill {
    /// A quote alone, added to what stands there.
    pub fn quote(quote: Quote) -> Fill {
        Fill { quotes: vec![quote], ..Fill::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.quotes.is_empty() && self.kept.is_empty() && self.local.is_empty()
    }
}

/// A paste this long is a file of its own over the field: more lines than
/// a field shows at once and then some, or a page of words.
pub const PASTE_LINES: usize = 40;
pub const PASTE_CHARS: usize = 5000;

pub fn long_paste(text: &str) -> bool {
    text.len() > PASTE_CHARS || text.lines().count() > PASTE_LINES
}

/// What a pasted text's chip is called, and what it says under that.
pub const PASTED: &str = "Pasted text";

pub fn pasted_lines(lines: usize) -> String {
    if lines == 1 { "1 line".to_owned() } else { format!("{lines} lines") }
}

/// The folder of what is put aside for later and of long pastes: beside
/// the drafts, this user's alone.
fn folder(kind: &str) -> Option<PathBuf> {
    #[cfg(test)]
    std::env::var_os("MOONSHIP_RESTORE")?;
    Some(crate::restore::path()?.parent()?.join("drafts").join(kind))
}

/// Writes a long paste to a file of its own among the drafts, where it
/// stays until it is sent and the draft let go: its path.
pub fn keep_pasted(text: &str) -> Option<PathBuf> {
    use std::io::Write;
    let path = kept_path("pasted", "txt")?;
    let mut file = std::fs::OpenOptions::new().append(true).open(&path).ok()?;
    file.write_all(text.as_bytes()).ok()?;
    Some(path)
}

/// A new file, empty, for what a draft keeps of its own among the drafts
/// (a long paste, a picture marked): this user's alone, those nobody came
/// back to for three months gone, as parked drafts go.
pub fn kept_path(kind: &str, extension: &str) -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let folder = folder(kind)?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).ok()?;
    for old in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        if old.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > std::time::Duration::from_secs(90 * 86_400))) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let mut mark = [0u8; 8];
    crate::sys::random(&mut mark).ok()?;
    let name: String = mark.iter().map(|b| format!("{b:02x}")).collect();
    let path = folder.join(format!("{name}.{extension}"));
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).ok()?;
    Some(path)
}

/// Drafts put aside, of a project of a computer, the newest last: each
/// the whole of a field as `Composer::draft` gives it, with when it was
/// parked and the conversation it was written in.
pub struct Parked {
    path: Option<PathBuf>,
    pub drafts: Vec<J>,
}

/// No more are kept of a project: the oldest goes.
const PARKED_MOST: usize = 50;

/// Counts the changes to parked drafts in this window, for every chat of
/// a project to tell how many it has.
static PARKED_CHANGES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn parked_changes() -> u64 {
    PARKED_CHANGES.load(std::sync::atomic::Ordering::Relaxed)
}

impl Parked {
    pub fn of(computer: &str, project: &str) -> Parked {
        let path = crate::app::kept::path("parked", &[computer, project]);
        let drafts = path
            .as_deref()
            .and_then(crate::app::kept::get)
            .and_then(|bytes| J::parse(&String::from_utf8_lossy(&bytes)))
            .map(|j| j.as_arr().iter().filter(|d| matches!(d, J::Obj(_))).cloned().collect())
            .unwrap_or_default();
        Parked { path, drafts }
    }

    fn keep(&self) -> Result<(), String> {
        let Some(path) = &self.path else { return Err("There is nowhere to keep it.".into()) };
        let bytes = if self.drafts.is_empty() { Vec::new() } else { J::Arr(self.drafts.clone()).text().into_bytes() };
        PARKED_CHANGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::app::kept::put(path, &bytes).map_err(|e| format!("It could not be kept ({e})."))
    }

    /// Puts a draft aside; whether it was kept. A full list takes no more
    /// rather than let the oldest go: a draft is never lost.
    pub fn park(&mut self, draft: J, chat: &str) -> Result<(), String> {
        if self.drafts.len() >= PARKED_MOST {
            return Err(format!("{PARKED_MOST} drafts are put aside in this project: take one up or let one go first (/drafts)."));
        }
        self.drafts.push(draft.with("parked", crate::chat::js::now_ms()).with("chat", chat));
        if let Err(why) = self.keep() {
            self.drafts.pop();
            return Err(why);
        }
        Ok(())
    }

    /// Takes a draft up again, by its place in the list: it leaves the list.
    pub fn take(&mut self, at: usize) -> Option<J> {
        if at >= self.drafts.len() {
            return None;
        }
        let draft = self.drafts.remove(at);
        if self.keep().is_err() {
            self.drafts.insert(at, draft);
            return None;
        }
        Some(draft)
    }

    /// What a parked draft says in a list: its first words, or its quote's
    /// source, or its files.
    pub fn title(draft: &J) -> String {
        let text = draft.str("text").unwrap_or_default();
        let line = text.lines().map(str::trim).find(|l| !l.is_empty());
        let words = match line {
            Some(line) => line.to_owned(),
            None => match draft.arr("quotes").first().and_then(Quote::of) {
                Some(q) => format!("Quote of {}", q.from),
                None => match draft.arr("files").len() {
                    0 => "Nothing written".to_owned(),
                    1 => draft.arr("files")[0].str("name").unwrap_or("A file").to_owned(),
                    n => format!("{n} files"),
                },
            },
        };
        let mut cut: String = words.chars().take(60).collect();
        if cut.len() < words.len() {
            cut.push('…');
        }
        cut
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quote_goes_as_a_quoted_block_that_no_line_or_fence_of_its_own_can_leave() {
        let code = Quote { from: "src/render.rs:12-13".into(), text: "let a = 1;\n```\nlet b = 2;\n".into(), code: Some("rust".into()) };
        assert_eq!(code.markdown(), "> **src/render.rs:12-13**\n> ````rust\n> let a = 1;\n> ```\n> let b = 2;\n> ````\n");
        // A paragraph separator is a line break too.
        let words = Quote { from: "Claude Code's answer".into(), text: "One.\n\nTwo\u{2029}Three".into(), code: None };
        assert_eq!(words.markdown(), "> **Claude Code's answer**\n>\n> One.\n>\n> Two\n> Three\n");
        assert_eq!(message(std::slice::from_ref(&words), "Why?"), format!("{}\nWhy?", words.markdown()));
        assert_eq!(message(std::slice::from_ref(&words), ""), words.markdown().trim_end());
        // A waiting message's card shows what was written, and how many
        // quotes go before it.
        let both = message(&[code.clone(), words.clone()], "Why?\nAnd how?");
        assert_eq!(super::super::queue::unquoted(&both), ("Why?\nAnd how?".to_owned(), 2));
        assert_eq!(super::super::queue::unquoted(&message(std::slice::from_ref(&words), "")), (String::new(), 1));
        assert_eq!(super::super::queue::unquoted("> not a quote of ours\nbut said"), ("but said".to_owned(), 1));
        assert_eq!(Quote::of(&code.j()), Some(code));
    }
}
