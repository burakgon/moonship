//! What goes into a chat's field besides words and files: quotes of what
//! was selected anywhere, each saying where it is from, and a long paste
//! kept as a file of its own; how what stands in the field is kept as a
//! draft, put aside (parked) and filled from outside.

use crate::app::attached::File;
use crate::chat::js::J;
use std::path::PathBuf;

/// What was selected somewhere and goes with the next message.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Quote {
    /// Where it is from, as its chip says it: "src/render.rs:12-30",
    /// "Terminal 3", "github.com/rust-lang", "Claude Code's answer".
    pub from: String,
    pub text: String,
    /// Shown and sent as code (a terminal, a file, a diff), with the
    /// language of its fence where known ("rust", or "" for none); None
    /// for words.
    pub code: Option<String>,
    /// The words of its place in the message, "[parser.rs, lines 12 to 30]",
    /// where it has one there (0.52).
    pub mark: Option<String>,
}

/// The quotes a message begins with, as the field sends them (`markdown`),
/// and where its own words begin. None where it has no such quotes, or
/// nothing beside them.
pub fn quoted(message: &str) -> Option<(Vec<Quote>, usize)> {
    let (mut quotes, mut at, mut quoting): (Vec<Quote>, _, _) = (vec![], 0, false);
    for line in message.split_inclusive('\n') {
        if let Some(said) = line.trim_end_matches('\n').strip_prefix('>') {
            let said = said.strip_prefix(' ').unwrap_or(said);
            if quoting {
                let text = &mut quotes.last_mut()?.text;
                text.push_str(said);
                text.push('\n');
            } else {
                let from = said.strip_prefix("**")?.strip_suffix("**")?.to_owned();
                quotes.push(Quote { from, ..Quote::default() });
                quoting = true;
            }
        } else if line.trim().is_empty() {
            quoting = false;
        } else {
            break;
        }
        at += line.len();
    }
    for quote in &mut quotes {
        let mut lines: Vec<&str> = quote.text.trim_matches('\n').lines().collect();
        if let [first, .., last] = lines.as_slice()
            && let Some(kind) = first.strip_prefix("```").filter(|_| last.starts_with("```"))
        {
            quote.code = Some(kind.trim_start_matches('`').to_owned());
            lines = lines[1..lines.len() - 1].to_vec();
        }
        quote.text = lines.join("\n");
        // Its place in the words, where it stands there.
        let place = match quote.from.strip_prefix('[').and_then(|rest| rest.split_once("]: ")) {
            Some((name, from)) => Some((format!("[{name}]"), from.to_owned())),
            None => quote.from.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')).map(|name| (quote.from.clone(), name.to_owned())),
        };
        if let Some((mark, from)) = place.filter(|(mark, _)| message[at..].contains(mark.as_str())) {
            (quote.mark, quote.from) = (Some(mark), from);
        }
    }
    (!quotes.is_empty() && at < message.len()).then_some((quotes, at))
}

impl Quote {
    pub fn j(&self) -> J {
        let mut j = J::obj().with("from", self.from.as_str()).with("text", self.text.as_str());
        if let Some(code) = &self.code {
            j.set("code", code.as_str());
        }
        if let Some(mark) = &self.mark {
            j.set("mark", mark.as_str());
        }
        j
    }

    pub fn of(j: &J) -> Option<Quote> {
        let text = j.str("text").filter(|t| !t.trim().is_empty())?.to_owned();
        Some(Quote { from: j.str("from").unwrap_or_default().to_owned(), text, code: j.str("code").map(str::to_owned), mark: super::placed::told(j) })
    }

    /// How many lines it has.
    pub fn lines(&self) -> usize {
        self.text.trim_end_matches('\n').lines().count().max(1)
    }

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
    /// first line says where it is from, after the words of its place in the
    /// message where it has one, and code fenced inside it.
    pub fn markdown(&self) -> String {
        let mut out = String::new();
        if !self.from.is_empty() {
            let from = self.from.replace('\n', " ");
            let from = match &self.mark {
                Some(mark) if mark[1..mark.len() - 1] == from => mark.clone(),
                Some(mark) => format!("{mark}: {from}"),
                None => from,
            };
            out.push_str(&format!("> **{from}**\n"));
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
    /// Its quotes stand over the words, and have no place among them: as an
    /// answer that the whole message is about.
    pub over: bool,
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

/// The name of the file a quote too long for a draft goes as: where it
/// is from, the last part of a path or an address.
pub fn quote_file_name(from: &str) -> String {
    let short = from.rsplit('/').map(str::trim).find(|s| !s.is_empty()).unwrap_or("a selection");
    let short: String = short.chars().filter(|c| !c.is_control()).take(60).collect();
    format!("Quote of {short}.txt")
}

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
    // The draft says from now on that it is there: all of it, or none of it.
    let written = std::fs::OpenOptions::new().append(true).open(&path).and_then(|mut file| file.write_all(text.as_bytes()).and_then(|()| file.sync_data()));
    if written.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    written.ok().map(|()| path)
}

/// A new file, empty, for what a draft keeps of its own among the drafts
/// (a long paste, a picture marked): this user's alone. Those nobody came
/// back to for three months go, where no draft names them.
pub fn kept_path(kind: &str, extension: &str) -> Option<PathBuf> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = new_place(kind)?.with_extension(extension);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).ok()?;
    Some(path)
}

/// A new folder among the drafts, for a file a draft keeps under a name that
/// says what it is, as the picture of a window: this user's alone, and gone
/// as those of `kept_path` are.
pub fn kept_folder(kind: &str) -> Option<PathBuf> {
    let path = new_place(kind)?;
    alone(&path, false).ok()?;
    Some(path)
}

/// A place no draft has yet among those of a kind.
fn new_place(kind: &str) -> Option<PathBuf> {
    let folder = folder(kind)?;
    alone(&folder, true).ok()?;
    sweep(&folder);
    let mut mark = [0u8; 8];
    crate::sys::random(&mut mark).ok()?;
    Some(folder.join(mark.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

/// Makes a folder that nobody else on this computer looks into.
fn alone(folder: &std::path::Path, whole: bool) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(whole).mode(0o700).create(folder)
}

/// Takes away what nobody came back to for three months in `folder`, a file
/// or a folder with one, and no field kept and no draft put aside names.
/// Where one of those cannot be read, nothing goes.
fn sweep(folder: &std::path::Path) {
    let old = |path: &std::path::Path| std::fs::symlink_metadata(path).and_then(|meta| meta.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > std::time::Duration::from_secs(90 * 86_400)));
    let within = |path: &std::path::Path| std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let gone: Vec<PathBuf> = within(folder).into_iter().filter(|path| old(path) && within(path).iter().all(|file| old(file))).collect();
    if gone.is_empty() {
        return;
    }
    let Some(named) = drafts_kept() else { return };
    for path in gone {
        if let Some(name) = path.file_name().and_then(|n| n.to_str())
            && !named.iter().any(|draft| draft.contains(name))
        {
            let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        }
    }
}

/// Every draft kept on this computer, as written: each chat's field and
/// every list put aside. None where one of them cannot be read.
fn drafts_kept() -> Option<Vec<String>> {
    let mut drafts = Vec::new();
    let fields = crate::restore::path()?.parent()?.join("drafts");
    let entries = match std::fs::read_dir(&fields) {
        Ok(entries) => entries.collect::<Result<Vec<_>, _>>().ok()?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(_) => return None,
    };
    for entry in entries {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "json") && entry.metadata().ok()?.is_file() {
            drafts.push(String::from_utf8_lossy(&std::fs::read(&path).ok()?).into_owned());
        }
    }
    for path in crate::app::kept::all("parked").ok()? {
        if let Some(bytes) = crate::app::kept::read(&path).ok()? {
            drafts.push(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    Some(drafts)
}

/// A file a draft kept of its own, taken up again: it counts as come back
/// to. Files of the person's own, dropped in, are never touched.
pub fn come_back_to(path: &std::path::Path) {
    let ours = ["pasted", "marked", "window"].iter().filter_map(|kind| folder(kind)).any(|folder| path.starts_with(folder));
    if ours && let Ok(file) = std::fs::File::options().write(true).open(path) {
        let _ = file.set_modified(std::time::SystemTime::now());
    }
}

/// Drafts put aside, of a project of a computer, the newest last: each
/// the whole of a field as `Composer::draft` gives it, with when it was
/// parked and the conversation it was written in.
pub struct Parked {
    path: Option<PathBuf>,
    pub drafts: Vec<J>,
    /// Why the list on the disk could not be read: it is never written
    /// over, and nothing is put aside or let go until it can be.
    pub unreadable: Option<String>,
}

/// Two drafts as one: the words, quotes and files of the first, then those
/// of the other.
pub fn together(first: &J, then: &J) -> J {
    let words = |draft: &J| draft.str("text").unwrap_or_default().to_owned();
    let text = match (words(first), words(then)) {
        (first, then) if then.trim().is_empty() => first,
        (first, then) if first.trim().is_empty() => then,
        (first, then) => format!("{}\n\n{}", first.trim_end(), then.trim()),
    };
    let mut both = J::obj().with("text", text);
    for part in ["quotes", "files", "secrets"] {
        let all: Vec<J> = first.arr(part).iter().chain(then.arr(part)).cloned().collect();
        if !all.is_empty() {
            both.set(part, J::Arr(all));
        }
    }
    if first.flag("anew") || then.flag("anew") {
        both.set("anew", true);
    }
    both
}

/// The files of a message or a draft as the chat's program tells them: those
/// on the chat's computer. `local` is this window's own word for a file of
/// this computer that is to go there. Told by another it is left out: who
/// writes in the chat, there or on a phone, would have any file of this
/// computer read and sent.
pub fn files_told(told: &J) -> Vec<J> {
    told.arr("files").iter().filter(|file| file.get("local").is_none()).cloned().collect()
}

/// The files of a message on the chat's computer, as a request names them.
pub fn by_path(message: &J) -> Vec<J> {
    let named = |file: &J| file.str("path").map(|path| J::obj().with("path", path).with("name", file.str("name").unwrap_or_default()).with("type", file.str("type").unwrap_or_default()).with("bytes", file.num("bytes").unwrap_or(0.)));
    message.arr("files").iter().filter_map(named).collect()
}

/// What the menu of the message's file `n` offers: a long paste is read, or
/// put in the field as words, where it is on this computer.
pub fn file_menu(file: &File, n: usize) -> Vec<(String, bool, String)> {
    let mut lines = vec![];
    if file.pasted_here() {
        lines.push(("Read It".to_owned(), false, format!("read:{n}")));
        lines.push(("Paste as Words".to_owned(), false, format!("unpaste:{n}")));
        lines.push((String::new(), false, String::new()));
    }
    lines.push(("Remove".to_owned(), false, format!("unfile:{n}")));
    lines
}

/// What the menu of the message's quote `n` offers.
pub fn quote_menu(n: usize) -> Vec<(String, bool, String)> {
    vec![("Edit as Words".to_owned(), false, format!("quote-words:{n}")), (String::new(), false, String::new()), ("Remove".to_owned(), false, format!("unquote:{n}"))]
}

/// Whether a draft says nothing: no words but spaces, no quote, no file.
pub fn says_nothing(draft: &J) -> bool {
    draft.str("text").is_none_or(|t| t.trim().is_empty()) && draft.arr("quotes").is_empty() && draft.arr("files").is_empty()
}

/// `draft` as one put aside, of the field of `chat`: that the field's next
/// message begins another conversation stays with the field.
fn aside(mut draft: J, chat: &str) -> J {
    draft.remove("anew");
    draft.with("parked", crate::chat::js::now_ms()).with("chat", chat)
}

/// No more are kept of a project: the oldest goes.
const PARKED_MOST: usize = 50;

/// Counts the changes to parked drafts in this window, for every chat of
/// a project to tell how many it has.
static PARKED_CHANGES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn parked_changes() -> u64 {
    PARKED_CHANGES.load(std::sync::atomic::Ordering::Relaxed)
}

/// Up to 0.36 what is kept of a project was filed under its name, and one
/// called otherwise since had none of it: what is there under `name` goes to
/// each of `roots`, the folders of the projects called so, before what is
/// there already.
pub fn by_folder(computer: &str, name: &str, roots: &[&str]) {
    use crate::app::kept;
    let list = |path: &PathBuf| match kept::read(path).ok()?.map(String::from_utf8) {
        None => Some(Vec::new()),
        Some(Ok(text)) => match J::parse(&text) {
            Some(J::Arr(list)) => Some(list),
            _ => None,
        },
        Some(Err(_)) => None,
    };
    for kind in [PARKED, super::writing::SAID] {
        let Some(old) = kept::path(kind, &[computer, name]).filter(|path| path.exists()) else { continue };
        let Some(before) = list(&old) else { continue };
        let went = roots.iter().all(|root| {
            let Some(path) = kept::path(kind, &[computer, root]) else { return false };
            let Some(there) = list(&path) else { return false };
            let new: Vec<J> = before.iter().filter(|one| there.iter().all(|other| other.text() != one.text())).cloned().collect();
            new.is_empty() || kept::put(&path, J::Arr(new.into_iter().chain(there).collect()).text().as_bytes()).is_ok()
        });
        // Not before all of them have it.
        if went && !roots.is_empty() {
            let _ = kept::put(&old, &[]);
            PARKED_CHANGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// The kind the lists of drafts are kept as.
const PARKED: &str = "parked";

impl Parked {
    /// The list of the project at `root` on a computer.
    pub fn of(computer: &str, root: &str) -> Parked {
        Parked::at(crate::app::kept::path(PARKED, &[computer, root]))
    }

    /// The list kept at `path`. A file that is there and cannot be read,
    /// or is no list, is not taken for an empty list.
    pub fn at(path: Option<PathBuf>) -> Parked {
        let read = path.as_deref().map_or(Ok(None), crate::app::kept::read);
        let (drafts, unreadable) = match read {
            Ok(None) => (Vec::new(), None),
            Ok(Some(bytes)) => match String::from_utf8(bytes).ok().and_then(|text| J::parse(&text)) {
                Some(J::Arr(list)) => (list.into_iter().filter(|d| matches!(d, J::Obj(_))).collect(), None),
                _ => (Vec::new(), Some("it is not a list this Moonship reads".to_owned())),
            },
            Err(why) => (Vec::new(), Some(why)),
        };
        Parked { path, drafts, unreadable }
    }

    /// What the field says where the list could not be read.
    pub fn unreadable_words(why: &str) -> String {
        format!("The drafts put aside here could not be read ({why}): none is put aside or let go until they can be.")
    }

    /// Writes the list; `too_large` says why where it would pass what is
    /// read back.
    fn keep_saying(&self, too_large: &str) -> Result<(), String> {
        if let Some(why) = &self.unreadable {
            return Err(Self::unreadable_words(why));
        }
        let Some(path) = &self.path else { return Err("There is nowhere to keep it.".into()) };
        let bytes = if self.drafts.is_empty() { Vec::new() } else { J::Arr(self.drafts.clone()).text().into_bytes() };
        PARKED_CHANGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::app::kept::put(path, &bytes).map_err(|e| match e.kind() {
            std::io::ErrorKind::FileTooLarge => too_large.to_owned(),
            _ => format!("It could not be kept ({e})."),
        })
    }

    fn keep(&self) -> Result<(), String> {
        self.keep_saying(&format!("The drafts put aside in this project would pass {} MB with this one: let one go first (/drafts).", crate::app::kept::MOST >> 20))
    }

    /// Puts a draft aside; whether it was kept. A full list takes no more
    /// rather than let the oldest go: a draft is never lost.
    pub fn park(&mut self, draft: J, chat: &str) -> Result<(), String> {
        if self.drafts.len() >= PARKED_MOST {
            return Err(format!("{PARKED_MOST} drafts are put aside in this project: take one up or let one go first (/drafts)."));
        }
        self.drafts.push(aside(draft, chat));
        if let Err(why) = self.keep() {
            self.drafts.pop();
            return Err(why);
        }
        Ok(())
    }

    /// Takes a draft up again, by its place in the list, and puts `field`
    /// (what stood in the field) aside, with the draft still in the list:
    /// where that write fails, both are where they were. The draft is let
    /// go (`take`) once the field kept it, so that a window that ends
    /// between leaves it put aside as well, never lost.
    pub fn take_up(&mut self, at: usize, field: Option<J>, chat: &str) -> Result<J, String> {
        if let Some(why) = &self.unreadable {
            return Err(Self::unreadable_words(why));
        }
        let draft = self.drafts.get(at).cloned().ok_or("That draft is put aside no more.")?;
        if let Some(field) = field {
            self.drafts.push(aside(field, chat));
            let too_large = format!("Taking it up puts the field aside too, and the list would pass {} MB: empty the field or let a draft go first.", crate::app::kept::MOST >> 20);
            if let Err(why) = self.keep_saying(&too_large) {
                self.drafts.pop();
                return Err(why);
            }
        }
        Ok(draft)
    }

    /// Lets these drafts go, as the list has them, in one write; whether
    /// it was written. One the list no longer has is gone already.
    pub fn let_go(&mut self, drafts: &[J]) -> bool {
        let before = self.drafts.clone();
        self.drafts.retain(|d| !drafts.iter().any(|gone| gone.text() == d.text()));
        if self.drafts.len() == before.len() {
            return true;
        }
        if self.keep().is_err() {
            self.drafts = before;
            return false;
        }
        true
    }

    /// Lets a draft go, by its place in the list.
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

    /// What came back stands before what was written since, a blank line
    /// between; its quotes and files go before the others, and nothing is
    /// there twice or gone.
    #[test]
    fn two_drafts_made_one_hold_the_words_quotes_and_files_of_both() {
        let quote = |from: &str| J::obj().with("from", from).with("text", "x");
        let draft = |text: &str, quotes: Vec<J>, files: Vec<J>| {
            let mut draft = J::obj().with("text", text);
            if !quotes.is_empty() {
                draft.set("quotes", J::Arr(quotes));
            }
            if !files.is_empty() {
                draft.set("files", J::Arr(files));
            }
            draft
        };
        let pasted = J::obj().with("local", "/tmp/Pasted text.txt").with("pasted", 80.);
        let sent = draft("/compact keep the numbers\n", vec![quote("a.rs:1")], vec![pasted.clone()]);
        let there = J::obj().with("path", "/work/b.png").with("name", "b.png");
        let since = draft("  And then the bench. ", vec![quote("b.rs:2")], vec![there.clone()]);
        let both = together(&sent, &since);
        assert_eq!(both.str("text"), Some("/compact keep the numbers\n\nAnd then the bench."));
        assert_eq!(both.arr("quotes").iter().map(|q| q.str("from").unwrap()).collect::<Vec<_>>(), ["a.rs:1", "b.rs:2"]);
        assert_eq!(both.arr("files").iter().map(J::text).collect::<Vec<_>>(), [pasted.text(), there.text()]);
        // Nothing written since: as it was, to the letter.
        assert_eq!(together(&sent, &draft(" ", vec![], vec![])).text(), sent.text());
        assert_eq!(together(&draft("", vec![], vec![]), &since).text(), since.text());
    }

    #[test]
    fn what_the_chats_program_tells_names_no_file_of_this_computer() {
        let there = J::obj().with("path", "/up/f1-notes.txt").with("name", "notes.txt");
        let asked = J::obj().with("local", "/Users/ada/.ssh/id_ed25519").with("name", "id_ed25519");
        // Nor where it says both.
        let both = there.clone().with("local", "/Users/ada/.ssh/id_ed25519");
        let told = J::obj().with("text", "Look").with("files", J::Arr(vec![asked, there.clone(), both]));
        assert_eq!(files_told(&told).iter().map(J::text).collect::<Vec<_>>(), [there.text()]);
        assert!(files_told(&J::obj()).is_empty());
    }

    /// A long paste is read, or put in the field as words, on the computer it
    /// was pasted on. What another device calls a paste is a file of the
    /// chat's computer: its place here is another file's.
    #[test]
    fn only_a_paste_kept_on_this_computer_is_offered_to_be_read() {
        let offers = |there, pasted| {
            let file = File { name: "Pasted text.txt".into(), kind: "text/plain".into(), bytes: 3, path: "/w/pasted.txt".into(), id: None, sent: 0, failed: None, asking: None, there, pasted, jpeg: None, mark: None, changed: None };
            file_menu(&file, 2).into_iter().map(|(words, _, key)| format!("{words} {key}")).collect::<Vec<_>>()
        };
        assert_eq!(offers(false, Some(40)), ["Read It read:2", "Paste as Words unpaste:2", " ", "Remove unfile:2"]);
        for (there, pasted) in [(true, Some(40)), (true, None), (false, None)] {
            assert_eq!(offers(there, pasted), ["Remove unfile:2"]);
        }
    }

    #[test]
    fn a_quote_goes_as_a_quoted_block_that_no_line_or_fence_of_its_own_can_leave() {
        let code = Quote { from: "src/render.rs:12-13".into(), text: "let a = 1;\n```\nlet b = 2;\n".into(), code: Some("rust".into()), mark: None };
        assert_eq!(code.markdown(), "> **src/render.rs:12-13**\n> ````rust\n> let a = 1;\n> ```\n> let b = 2;\n> ````\n");
        // A paragraph separator is a line break too.
        let words = Quote { from: "Claude Code's answer".into(), text: "One.\n\nTwo\u{2029}Three".into(), ..Quote::default() };
        let read = Quote { text: "One.\n\nTwo\nThree".into(), ..words.clone() };
        assert_eq!(words.markdown(), "> **Claude Code's answer**\n>\n> One.\n>\n> Two\n> Three\n");
        assert_eq!(message(std::slice::from_ref(&words), "Why?"), format!("{}\nWhy?", words.markdown()));
        assert_eq!(message(std::slice::from_ref(&words), ""), words.markdown().trim_end());
        // A waiting message's card shows what was written, and how many
        // quotes go before it.
        let both = message(&[code.clone(), words.clone()], "Why?\nAnd how?");
        assert_eq!(super::super::queue::unquoted(&both), ("Why?\nAnd how?".to_owned(), 2));
        let (apart, at) = quoted(&both).unwrap();
        assert_eq!((apart.len(), &both[at..]), (2, "Why?\nAnd how?"));
        for (apart, whole) in apart.iter().zip([&code, &read]) {
            assert_eq!((&apart.from, apart.text.trim_end(), &apart.code), (&whole.from, whole.text.trim_end(), &whole.code));
        }
        // Without words of its own, or with another's quote.
        assert_eq!((quoted(&message(std::slice::from_ref(&words), "")), quoted("> so\nyes")), (None, None));
        assert_eq!(super::super::queue::unquoted(&message(std::slice::from_ref(&words), "")), (String::new(), 1));
        assert_eq!(super::super::queue::unquoted("> not a quote of ours\nbut said"), ("but said".to_owned(), 1));
        assert_eq!(Quote::of(&code.j()), Some(code));
    }

    /// A folder of the test's own under the temporary folder.
    fn folder_of(test: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ms-write-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn texts(parked: &Parked) -> Vec<String> {
        parked.drafts.iter().map(|d| d.str("text").unwrap_or_default().to_owned()).collect()
    }

    #[test]
    fn what_was_filed_under_a_projects_name_goes_to_its_folder_once() {
        let folder = folder_of("names");
        crate::app::kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
        // As 0.36 left it: under the name two projects have.
        Parked::of("studio", "web").park(J::obj().with("text", "old"), "c1").unwrap();
        crate::app::talk::writing::remember_said("studio", "web", "Go on");
        Parked::of("studio", "/a/web").park(J::obj().with("text", "new"), "c2").unwrap();
        crate::app::talk::writing::remember_said("studio", "/a/web", "Stop");
        let there = |root: &str| (texts(&Parked::of("studio", root)), crate::app::talk::writing::project_said("studio", root));
        let all = |list: &[&str]| list.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
        by_folder("studio", "web", &["/a/web", "/b/web"]);
        assert_eq!(there("/a/web"), (all(&["old", "new"]), all(&["Go on", "Stop"])));
        assert_eq!(there("/b/web"), (all(&["old"]), all(&["Go on"])));
        assert_eq!(there("web"), (vec![], vec![]));
        // One let go since does not come back.
        Parked::of("studio", "/a/web").take(0).unwrap();
        by_folder("studio", "web", &["/a/web", "/b/web"]);
        assert_eq!(there("/a/web").0, ["new"]);
        // A list that cannot be read keeps the other where it is.
        Parked::of("studio", "web").park(J::obj().with("text", "older"), "c1").unwrap();
        std::fs::write(crate::app::kept::path(PARKED, &["studio", "/b/web"]).unwrap(), "no list").unwrap();
        by_folder("studio", "web", &["/a/web", "/b/web"]);
        by_folder("studio", "web", &["/a/web", "/b/web"]);
        assert_eq!((there("web").0, there("/a/web").0), (all(&["older"]), all(&["older", "new"])));
        crate::app::kept::TESTS.with(|t| *t.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_list_put_aside_that_cannot_be_read_back_is_never_written_over() {
        let folder = folder_of("unread");
        let path = folder.join("list");
        // A list of 5 MB on the disk: more than is ever read back.
        let big = J::Arr(vec![J::obj().with("text", "x".repeat(5 << 20)), J::obj().with("text", "the second")]).text();
        std::fs::write(&path, &big).unwrap();
        let mut parked = Parked::at(Some(path.clone()));
        let refused = parked.park(J::obj().with("text", "a new thought"), "c1");
        assert!(std::fs::read(&path).unwrap() == big.as_bytes(), "the list was written over");
        assert!(refused.as_ref().is_err_and(|why| why.contains("could not be read")), "{refused:?}");
        assert!(parked.unreadable.is_some() && parked.drafts.is_empty());
        // Nor is one taken up or let go.
        assert!(parked.take_up(0, Some(J::obj().with("text", "field")), "c1").is_err() && parked.take(0).is_none());
        assert!(std::fs::read(&path).unwrap() == big.as_bytes(), "the list was written over");
        // A park that would take a list past what is read back is refused,
        // the list as it was.
        let small = folder.join("small");
        let mut parked = Parked::at(Some(small.clone()));
        parked.park(J::obj().with("text", "first"), "c1").unwrap();
        let before = std::fs::read(&small).unwrap();
        let refused = parked.park(J::obj().with("text", "y".repeat(4 << 20)), "c1");
        assert!(refused.as_ref().is_err_and(|why| why.contains("would pass 4 MB")), "{refused:?}");
        assert_eq!(std::fs::read(&small).unwrap(), before);
        assert_eq!(texts(&parked), ["first"]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_draft_taken_up_and_the_field_put_aside_in_its_place_go_together_or_not_at_all() {
        let folder = folder_of("swap");
        let path = folder.join("list");
        let mut parked = Parked::at(Some(path.clone()));
        parked.park(J::obj().with("text", "a"), "c1").unwrap();
        parked.park(J::obj().with("text", "b"), "c1").unwrap();
        let before = std::fs::read(&path).unwrap();
        // What stands in the field cannot be put aside: the draft stays
        // put aside, and the field keeps what it holds.
        let field = J::obj().with("text", "z".repeat(4 << 20));
        assert!(parked.take_up(0, Some(field), "c2").is_err());
        assert!(std::fs::read(&path).unwrap() == before, "the list changed");
        assert_eq!(texts(&parked), ["a", "b"]);
        assert_eq!(texts(&Parked::at(Some(path.clone()))), ["a", "b"]);
        // Within the room: the field is put aside while the draft taken
        // up is still there, and it goes once the field kept it.
        let taken = parked.take_up(0, Some(J::obj().with("text", "c")), "c2").unwrap();
        assert_eq!(taken.str("text"), Some("a"));
        assert_eq!(texts(&Parked::at(Some(path.clone()))), ["a", "b", "c"]);
        assert!(parked.take(0).is_some());
        assert_eq!(texts(&Parked::at(Some(path.clone()))), ["b", "c"]);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
