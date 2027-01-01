//! Where a person writes to the agent: the field, the quotes and files
//! that go with the message, the queue over it, the menus of files ("@")
//! and of commands ("/"), and the draft, which stays with the chat also
//! when the window closes, is the same on every computer and phone that
//! shows the chat, and can be put aside.

use super::chips::{self, Quote};
use super::elsewhere::Elsewhere;
use super::mentions::{self, Names, Shut};
use super::named_on::{self, Search};
use super::others::{self, Others};
use super::pills::{Known, Opens, Paths};
use super::placed::Placed;
pub use super::menu::{Does, Menu, Row, Shows};
#[cfg(test)]
pub use super::menu::Sign;
use super::slash::Told;
use super::{sending, text};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    multiline::{Editor, pieces::Piece},
    renderer::{Align, Mark},
    text_field::TextField,
    sidebar::Rect,
    theme::Theme,
};
pub use crate::app::attached::{File, THUMB};
use crate::app::attached;
use crate::chat::js::J;
use std::path::PathBuf;

/// The field's rows: at least two, and at most as many as half of what it
/// stands in has room for before it scrolls, from eight to twenty.
const ROW: f64 = 21.;
const ROWS_LEAST: f64 = 2.;
const ROWS_MOST: std::ops::RangeInclusive<f64> = 8. ..=20.;
/// The card without its words, its quotes and its files.
const AROUND: f64 = 13. + 8. + 32. + 10.;
/// Words of more rows than these are a long text: at the top of the field
/// stands a corner that gives it nearly all of the chat's height, or takes
/// that back; and what of the words' width is the corner's.
const LONG: usize = 3;
const CORNER: f64 = 20.;

/// How many rows a field grows to in a chat, or on a page, `room` points
/// high before it scrolls: its card takes half of that.
pub fn rows_most(room: f64) -> f64 {
    crate::between(((room / 2. - AROUND) / ROW).floor(), *ROWS_MOST.start(), *ROWS_MOST.end())
}
/// A waiting message to change in the field: it stays where it waits, and
/// the chat's program is told of it (0.50), or it is taken out of the queue.
#[derive(Debug, Clone)]
pub struct Editing {
    /// Its id where the chat's program changes it where it waits, as before
    /// 0.29 and from 0.50 on; none where it went back into the field and goes
    /// back to its place in the queue once sent.
    pub id: Option<String>,
    pub place: usize,
    /// What stood in the field before, given back after.
    pub before: J,
    /// The key of the request that began it, or took it out of the queue; and
    /// the message as it was, which Esc puts back.
    pub dropping: Option<String>,
    pub was: Option<J>,
}

impl Editing {
    /// The message where it stays while it is changed, and nothing of the
    /// queue goes: no program of before 0.50 is told of that.
    pub fn stays(&self) -> Option<&str> {
        self.id.as_deref().filter(|_| self.was.is_some())
    }
}

/// A waiting message's card being dragged to another place: its id, and
/// where the pointer pressed and is now, in pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Drag {
    pub id: String,
    pub from: f64,
    pub y: f64,
    pub moved: bool,
}

#[derive(Debug)]
pub struct Composer {
    pub editor: Editor,
    pub files: Vec<File>,
    /// What was selected elsewhere and goes first, as quoted blocks.
    pub quotes: Vec<Quote>,
    /// The keys pasted in it, which stand in its words by their names.
    pub(super) keys: Vec<super::keyed::Key>,
    pub editing: Option<Editing>,
    /// What was chosen for that one, where it goes with choices of its own
    /// (0.52, `goes_with`).
    pub goes_with: Option<Vec<J>>,
    /// How many rows the field grows to before it scrolls.
    rows: std::cell::Cell<f64>,
    /// A long text was given nearly all of the chat's height, until it is sent;
    /// whether it has that now, for a card over the field takes it back; and
    /// whether the corner that does so stands beside the words.
    pub full: bool,
    pub(super) fills: std::cell::Cell<bool>,
    corner: std::cell::Cell<bool>,
    /// How far back ↑ went through what was said, and what was written
    /// before it did.
    pub recall: Option<(usize, String)>,
    /// The question to the clipboard for words to paste as they are.
    pub asked: Option<usize>,
    pub menu: Option<Menu>,
    /// The sign whose menu Esc closed.
    shut: Option<Shut>,
    /// The skill whose words are asked for: its file, and the word that stands
    /// for it, with where that was.
    pub saying: Option<(String, usize, String)>,
    /// The name after an "@" that is looked for, past its blanks too.
    search: Option<Search>,
    /// What an "@" names beside files, and whether one began since that was
    /// asked for.
    others: std::rc::Rc<Others>,
    pub asks_others: bool,
    /// What is known of the names in its words, which are drawn as one.
    pub(super) known: std::rc::Rc<Known>,
    /// What its words name outside of that folder, where they are for this
    /// computer.
    pub(in crate::app) elsewhere: Option<Elsewhere>,
    /// The files and quotes that were taken out of it, for Undo.
    pub(super) placed: Placed,
    /// The agent's commands, once asked.
    pub commands: Option<Vec<Told>>,
    pub asked_commands: bool,
    /// Where the draft is kept, and the draft as last kept.
    disk: Option<DraftFiles>,
    /// What was chosen and written for the agent's questions, as last kept
    /// beside the draft (0.31); whether the disk did not take it since, as the
    /// field said once; and what was sent, as last kept.
    pub asks_kept: Vec<J>,
    pub asks_unkept: bool,
    pub(super) sent_kept: Vec<J>,
    /// Something of an earlier window's is kept there and could not be read:
    /// when that is asked for again.
    pub(super) unread: Option<std::time::Instant>,
    /// So is the draft itself, in this file, which gets another name before one
    /// of this field takes its place.
    shut_out: Option<PathBuf>,
    kept: String,
    /// When the field last changed here, in milliseconds since 1970; and
    /// the draft as the chat's program last had it, whoever wrote it.
    pub at: f64,
    pub synced: Option<String>,
    /// What the program of the connection before had of the field, until
    /// this one's draft is weighed: the field's words are let go of, not
    /// put aside, where they are just that and a newer draft came (0.30.2).
    pub synced_before: Option<String>,
    /// Why the chat's program would not keep the last draft it was told:
    /// that draft stands on this computer only, and is never taken for an
    /// older one the program has.
    pub refused: Option<String>,
    /// Since when a change waits to be told to the chat's program.
    pub unsaid: Option<std::time::Instant>,
    /// The field holds what 0.28 left after a step back: the first draft
    /// the chat's program tells is weighed against it, and the one that
    /// loses is put aside. Here the words this window kept before 0.28
    /// changed or took them, which the program may still have.
    pub since: Option<String>,
    /// The last draft could not be written on this computer's disk, as the
    /// field said once.
    unkept: bool,
    /// When that was tried last; and whether what is written is on the disk for
    /// sure.
    pub(super) tried: Option<std::time::Instant>,
    sure: bool,
    /// Files of this computer a draft kept, to send on their way again: of
    /// the draft like its others until they are.
    pub restore: Vec<J>,
    pub drag: Option<Drag>,
    /// Why the last send did not go.
    pub warning: Option<String>,
    /// The button that helps, and the words over the field it stands beside.
    pub offer: Option<(crate::chat::open::Offer, String)>,
    /// What was sent and not yet answered: it comes back into the field if
    /// it did not go.
    pub in_flight: Vec<super::sent::Sent>,
    /// The computer the chat's project is on and its folder there, for ↑ and
    /// parked drafts.
    pub project: Option<(String, String)>,
    /// Return makes what is written wait its turn while the agent works,
    /// as the settings say.
    pub return_waits: bool,
    /// How many drafts the project has parked; `usize::MAX` until read.
    pub parked: usize,
    pub parked_seen: u64,
    /// Every waiting message shown, not the first few (Show All).
    pub queue_open: bool,
    /// A `!` was typed into the empty field: Return runs its line in the
    /// workspace while it is one (0.29, parity).
    pub bang: bool,
    /// Send was pressed while its files were on their way: it goes once they
    /// are there.
    pub(super) once: Option<super::once_ready::OnceReady>,
    /// The next message begins another conversation (0.51, `anew`).
    pub anew: bool,
}

/// Whether the field's draft is on the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Yes,
    /// The field has nowhere to be kept: it lives as long as the window.
    Nowhere,
    /// It could not be written: the field says so once.
    Failed,
}

/// What writing the draft came to, and why it failed.
enum Written {
    Yes,
    Nowhere,
    Failed(String),
}

/// So long until a disk that refused the draft is asked again, where something
/// waits for that; and until what could not be read is.
pub(super) const AGAIN: std::time::Duration = std::time::Duration::from_secs(2);

/// Writes a draft's file whole, or not at all.
pub(super) fn put(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(path.parent().ok_or(std::io::ErrorKind::InvalidInput)?)?;
    let partial = path.with_extension("partial");
    let written = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&partial).and_then(|mut f| {
        use std::io::Write;
        f.write_all(bytes)
    });
    written.and_then(|()| std::fs::rename(&partial, path))
}

/// Takes a draft's file away; none there is as good.
pub(super) fn gone(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// A draft's file: none where it is not there, `Err` where it is and
/// could not be read.
fn read_kept(path: Option<PathBuf>) -> Result<Option<String>, ()> {
    match path.map(std::fs::read_to_string) {
        None => Ok(None),
        Some(Ok(text)) => Ok(Some(text)),
        Some(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Some(Err(_)) => Err(()),
    }
}

/// When a file was last written, in milliseconds since 1970.
fn written_at(path: &std::path::Path) -> Option<f64> {
    let since = std::fs::metadata(path).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(since.as_secs_f64() * 1000.)
}

/// Where a chat's draft is kept on this computer: whole, its words alone,
/// as 0.28 keeps them, and a note that its last change could not be kept,
/// which the field says when it opens again.
#[derive(Debug, Clone)]
struct DraftFiles {
    whole: PathBuf,
    words: PathBuf,
    unkept: PathBuf,
}

impl DraftFiles {
    /// Those of `chat` in `folder`.
    fn in_folder(folder: &std::path::Path, chat: &str) -> DraftFiles {
        let [whole, words, unkept] = ["json", "txt", "unkept"].map(|extension| folder.join(format!("{chat}.{extension}")));
        DraftFiles { whole, words, unkept }
    }

    /// Beside them, what was sent and is not answered yet.
    fn sent(&self) -> PathBuf {
        self.whole.with_extension("sent.json")
    }

    /// And what was chosen and written for the agent's questions.
    fn asks(&self) -> PathBuf {
        self.whole.with_extension("asks.json")
    }

    /// Those of `chat`: beside the restore file, a pair for each chat. A
    /// test keeps none but in its own folder.
    fn of(chat: &str) -> Option<DraftFiles> {
        if chat.is_empty() || !chat.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            return None;
        }
        #[cfg(test)]
        std::env::var_os("MOONSHIP_RESTORE")?;
        Some(Self::in_folder(&crate::restore::path()?.parent()?.join("drafts"), chat))
    }
}

impl Composer {
    /// The field with the draft kept for `chat`: whole, and its words
    /// alone, which a window of 0.28 after a step back shows, changes, and
    /// takes away once it sent or cleared them. Words there other than the
    /// draft's, or none where the draft says they were written, are what
    /// 0.28 left in the field since.
    pub fn new(chat: Option<&str>) -> Composer {
        Self::with_disk(chat.and_then(DraftFiles::of))
    }

    /// The same, with its files in a folder of a test's own.
    #[cfg(test)]
    pub(super) fn kept_in(folder: &std::path::Path, chat: &str) -> Composer {
        Self::with_disk(Some(DraftFiles::in_folder(folder, chat)))
    }

    /// The same, with the draft kept in `disk`.
    fn with_disk(disk: Option<DraftFiles>) -> Composer {
        let (whole_at, words_at) = (disk.as_ref().map(|d| d.whole.clone()), disk.as_ref().map(|d| d.words.clone()));
        // A file there that says nothing this one reads, empty or cut short
        // by a loss of power, is not known, and nothing is taken for gone.
        let whole = match read_kept(whole_at) {
            Ok(Some(text)) => J::parse(&text).filter(|j| matches!(j, J::Obj(_))).map(Some).ok_or(()),
            other => other.map(|_| None),
        };
        let written = words_at.as_deref().and_then(written_at);
        let words = read_kept(words_at);
        // Words alone are all there is of a draft of 0.28, and of one that the
        // disk did not take whole.
        let shut_out = match (&whole, &words) {
            (Err(()), _) => disk.as_ref().map(|d| d.whole.clone()),
            (Ok(None), Err(())) => disk.as_ref().map(|d| d.words.clone()),
            _ => None,
        };
        let words = match words {
            Ok(Some(text)) if text.is_empty() => Err(()),
            other => other,
        };
        // 0.28 wrote its words since where they differ beside a draft that
        // says its own were written, or had none: without the mark, the
        // words beside the draft could not be written then, and are older.
        let (kept, since) = match (whole, words) {
            (Ok(Some(whole)), Ok(Some(words))) if whole.str("text") == Some(words.as_str()) => (Some(whole), None),
            (Ok(Some(whole)), Ok(Some(words))) if whole.flag("words") || whole.str("text").is_none_or(str::is_empty) => {
                let was = whole.str("text").unwrap_or_default().to_owned();
                (Some(whole.with("text", words)), Some((was, written)))
            }
            // The words it wrote are gone: 0.28 sent or cleared them. What
            // stood before a waiting message was taken up to change is what
            // is left once 0.28 sent that one.
            (Ok(Some(whole)), Ok(None)) if whole.flag("words") && whole.str("text").is_some_and(|t| !t.is_empty()) => {
                let was = whole.str("text").unwrap_or_default().to_owned();
                (whole.get("editing").and_then(|e| e.get("before")).cloned(), Some((was, whole.num("at"))))
            }
            (Ok(None), Ok(Some(words))) => (Some(J::obj().with("text", words)), Some((String::new(), written))),
            // Where a file is there and could not be read, what could be is
            // shown, and nothing is taken for gone.
            (whole, words) => (whole.ok().flatten().or_else(|| words.ok().flatten().map(|text| J::obj().with("text", text))), None),
        };
        let mut composer = Composer {
            editor: Editor::chat(String::new()),
            files: vec![],
            quotes: vec![],
            keys: vec![],
            editing: None,
            goes_with: None,
            rows: std::cell::Cell::new(*ROWS_MOST.start()),
            recall: None,
            asked: None,
            menu: None,
            shut: None,
            saying: None,
            search: None,
            others: std::rc::Rc::default(),
            asks_others: false,
            known: std::rc::Rc::default(),
            elsewhere: None,
            placed: Placed::default(),
            commands: None,
            asked_commands: false,
            disk,
            asks_kept: vec![],
            asks_unkept: false,
            sent_kept: vec![],
            unread: None,
            shut_out,
            kept: String::new(),
            at: 0.,
            synced: None,
            synced_before: None,
            refused: None,
            unsaid: None,
            since: None,
            unkept: false,
            tried: None,
            sure: false,
            restore: vec![],
            drag: None,
            warning: None,
            offer: None,
            in_flight: vec![],
            project: None,
            return_waits: false,
            parked: usize::MAX,
            parked_seen: 0,
            queue_open: false,
            bang: false,
            once: None,
            full: false,
            fills: std::cell::Cell::new(false),
            corner: std::cell::Cell::new(false),
            anew: false,
        };
        if let Some(kept) = &kept {
            composer.take(kept);
            composer.at = kept.num("at").unwrap_or(0.);
        }
        composer.kept = composer.whole().text();
        // Its last change could not be kept on this disk (a disk nearly full
        // takes the words alone and refuses the draft): said once more.
        if let Some(why) = composer.disk.as_ref().and_then(|d| std::fs::read_to_string(&d.unkept).ok()) {
            let why = why.trim();
            composer.warning = Some(format!("This draft's last change could not be kept on this computer's disk ({}): what stands here may be older than it was.", if why.is_empty() { "it was full" } else { why }));
            composer.unkept = true;
        }
        // 0.28 tells the chat's program nothing: what it left is as old as
        // when it wrote it, and told; the first draft the program tells is
        // weighed against it.
        if let Some((was, at)) = since {
            composer.at = at.unwrap_or_else(crate::chat::js::now_ms);
            composer.unsaid = Some(std::time::Instant::now());
            composer.since = Some(was);
        }
        composer.read_sent();
        composer
    }

    pub fn text(&self) -> &str {
        &self.editor.field.value
    }

    pub fn empty(&self) -> bool {
        self.text().trim().is_empty() && self.count() == 0 && self.quotes.is_empty()
    }

    /// How many files go with what stands in the field.
    pub fn count(&self) -> usize {
        self.files.len() + self.restore.len()
    }

    /// What stands in the field, whole: its words, quotes and files, a
    /// file of this computer by `local`, one on the chat's computer by
    /// `path`, a long paste with its lines.
    pub fn draft(&self) -> J {
        let mut draft = J::obj().with("text", self.text());
        if !self.quotes.is_empty() {
            draft.set("quotes", J::Arr(self.quotes.iter().map(Quote::j).collect()));
        }
        if self.count() > 0 {
            draft.set("files", J::Arr(self.files.iter().map(File::j).chain(self.restore.iter().cloned()).collect()));
        }
        self.marked(self.with_keys(draft))
    }

    /// The draft and the one being changed out of the queue, as kept.
    pub(super) fn whole(&self) -> J {
        let mut whole = self.draft();
        if let Some(editing) = &self.editing {
            let mut kept = J::obj().with("place", editing.place).with("before", editing.before.clone());
            if let Some(was) = &editing.was {
                kept.set("was", was.clone());
            }
            if let Some(id) = editing.stays() {
                kept.set("id", id);
            }
            if let Some(options) = &self.goes_with {
                kept.set("options", J::Arr(options.clone()));
            }
            whole.set("editing", kept);
        }
        whole
    }

    /// The draft as the chat's other clients are told it: its words, its
    /// quotes, and the files already on the chat's computer.
    pub fn shared(&self) -> J {
        let mut draft = J::obj().with("text", self.text());
        if !self.quotes.is_empty() {
            draft.set("quotes", J::Arr(self.quotes.iter().map(Quote::j).collect()));
        }
        let there: Vec<J> = self.files.iter().filter(|f| f.there).map(File::j).collect();
        if !there.is_empty() {
            draft.set("files", J::Arr(there));
        }
        self.marked(self.with_keys(draft))
    }

    /// Where what was chosen and written for the agent's questions is kept
    /// beside the draft, for the window that opens next (0.31).
    pub fn asks_path(&self) -> Option<PathBuf> {
        self.disk.as_ref().map(DraftFiles::asks)
    }

    /// Where what was sent is kept until it is answered.
    pub(super) fn sent_path(&self) -> Option<PathBuf> {
        self.disk.as_ref().map(DraftFiles::sent)
    }

    /// Keeps them there, with what other windows of this chat have there.
    pub(super) fn keep_asks(&mut self, now: Vec<J>) -> Result<(), String> {
        let Some(path) = self.asks_path() else { return Ok(()) };
        super::listed::keep(&path, super::answers::LIST, &mut self.asks_kept, now, super::answers::same)
    }

    /// Takes away what is kept there, where it can be read: it is elsewhere by
    /// now.
    pub(super) fn forget_asks(&mut self) {
        let kept = self.asks_path().and_then(|path| super::listed::read(&path, super::answers::LIST).ok());
        self.asks_kept = kept.unwrap_or_default();
        let _ = self.keep_asks(vec![]);
    }

    /// Something of an earlier window's lies beside the draft and cannot be
    /// read, for `why`: it is left as it is, looked for again, and the field
    /// says so once.
    pub(super) fn stays_unread(&mut self, why: &str) {
        let said = format!("Something you wrote here before was not sent, and cannot be read now: {why}. Moonship looks for it again.");
        if self.unread.is_none() && !self.warning.as_ref().is_some_and(|warning| warning.contains(&said)) {
            self.say(said);
        }
        self.unread = Some(std::time::Instant::now() + AGAIN);
    }

    /// Puts a draft in the field in place of what stands there. Its files
    /// of this computer wait in `restore` to be sent on their way; those
    /// on the chat's computer are there.
    pub fn take(&mut self, draft: &J) {
        self.set(draft.str("text").unwrap_or_default());
        self.quotes = draft.arr("quotes").iter().filter_map(Quote::of).collect();
        self.files = draft.arr("files").iter().filter_map(File::there_of).collect();
        self.restore = draft.arr("files").iter().filter(|f| f.get("local").is_some()).cloned().collect();
        self.anew = draft.flag("anew");
        self.forget_places();
        self.forget_keys();
        self.takes_keys(draft);
        self.find_places();
        if let Some(e) = draft.get("editing") {
            let before = e.get("before").cloned().unwrap_or_else(J::obj);
            self.goes_with = e.get("options").map(|options| options.as_arr().to_vec());
            self.editing = Some(Editing { id: e.str("id").map(str::to_owned), place: e.num("place").unwrap_or(0.).max(0.) as usize, before, dropping: None, was: e.get("was").cloned() });
        }
    }

    /// Keeps the draft where it outlives the window, and says once over
    /// the field where it could not.
    pub fn keep(&mut self) -> Kept {
        self.settle_places();
        let whole = self.whole().text();
        if whole == self.kept {
            return Kept::Yes;
        }
        self.at = crate::chat::js::now_ms();
        self.unsaid.get_or_insert_with(std::time::Instant::now);
        let kept = self.puts_aside().map_or_else(Written::Failed, |()| self.write(&whole));
        (self.tried, self.sure) = (None, false);
        match kept {
            Written::Failed(why) => {
                self.tried = Some(std::time::Instant::now());
                if !self.unkept {
                    self.warning = Some(format!("This draft could not be kept on this computer's disk ({why}): it is in the field while the window is open."));
                    // Noted beside it where that can be, for the field to
                    // say so when it opens again.
                    if let Some(disk) = &self.disk {
                        use std::io::Write;
                        use std::os::unix::fs::OpenOptionsExt;
                        let note = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&disk.unkept);
                        let _ = note.and_then(|mut f| f.write_all(why.as_bytes()));
                    }
                }
                self.unkept = true;
                Kept::Failed
            }
            Written::Yes => {
                if self.unkept
                    && let Some(disk) = &self.disk
                {
                    let _ = gone(&disk.unkept);
                }
                self.unkept = false;
                self.kept = whole;
                Kept::Yes
            }
            Written::Nowhere => Kept::Nowhere,
        }
    }

    /// Whether the draft is on the disk as it stands, for sure: what was put in
    /// the field from elsewhere goes from there only then. A disk that refused
    /// it is asked again after a while. One that is kept nowhere has nothing to
    /// wait for.
    pub(super) fn is_sure(&mut self) -> bool {
        let Some(disk) = self.disk.clone() else { return true };
        if self.tried.is_some_and(|tried| tried.elapsed() < AGAIN) || self.keep() != Kept::Yes {
            return false;
        }
        if !self.sure {
            let flushed = [&disk.words, &disk.whole].into_iter().filter(|file| file.exists()).try_for_each(|file| crate::restore::flush_file(file));
            self.sure = flushed.and_then(|()| disk.whole.parent().filter(|folder| folder.exists()).map_or(Ok(()), |_| crate::restore::flush_folder(&disk.whole))).is_ok();
            self.tried = (!self.sure).then(std::time::Instant::now);
        }
        self.sure
    }

    /// Says `line` over the field, after what it says of a draft this disk
    /// could not keep while that stands.
    pub fn say(&mut self, line: String) {
        self.warning = Some(match self.warning.take() {
            Some(disk) if self.unkept => format!("{disk} {line}"),
            _ => line,
        });
    }

    /// Keeps the field's draft again, though it did not change: once what
    /// 0.28 left was weighed against the program's, it is written as this
    /// version keeps a draft.
    pub fn keep_anew(&mut self) -> Kept {
        self.kept.clear();
        self.keep()
    }

    /// What could not be read as the field opened is not written over: it has
    /// another name from now on, which the field says.
    fn puts_aside(&mut self) -> Result<(), String> {
        let Some(file) = self.shut_out.clone() else { return Ok(()) };
        let nothing = match file.metadata() {
            Ok(meta) => meta.len() == 0,
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        };
        if !nothing {
            let aside = crate::store::Store::new(&file).aside().map_err(|trouble| trouble.reason())?;
            self.say(format!("What stood here before could not be read. It is kept in {}.", crate::projects::tools::tilde(&aside)));
        }
        self.shut_out = None;
        Ok(())
    }

    /// Writes the draft: its words alone first, as 0.28 kept them, so
    /// that a window of 0.28 after a step back shows them; then the whole,
    /// which says the words beside it were written. Words gone from beside
    /// a draft that says so were sent or cleared by 0.28. Where the words
    /// cannot be written, the whole says it has none before they go; where
    /// that fails too, both stay as they were, an older pair.
    fn write(&self, whole: &str) -> Written {
        let Some(disk) = &self.disk else { return Written::Nowhere };
        let (path, words) = (&disk.whole, &disk.words);
        let failed = |e: std::io::Error| Written::Failed(e.to_string());
        // One notion of empty for both: words are kept only beside a draft.
        if self.empty() && self.editing.is_none() && !self.anew {
            // The words go first: a window that ends between leaves a draft
            // that says they were written, read as emptied. And with them
            // what a window that ended while it wrote them left half written.
            if let Err(e) = gone(words).and_then(|()| gone(path)) {
                return failed(e);
            }
            let _ = gone(&path.with_extension("partial"));
            return Written::Yes;
        }
        let mut draft = J::parse(whole).unwrap_or_else(J::obj).with("at", self.at);
        let text = self.text();
        if !text.is_empty() && put(words, text.as_bytes()).is_ok() {
            draft.set("words", true);
            return put(path, draft.text().as_bytes()).map_or_else(failed, |()| Written::Yes);
        }
        if let Err(e) = put(path, draft.text().as_bytes()) {
            return failed(e);
        }
        let _ = gone(words);
        Written::Yes
    }

    /// The chat's program would not keep what stands in the field: it is
    /// not taken for synced, and the field says once why it stays here.
    pub fn draft_refused(&mut self, why: &str) {
        self.synced = None;
        if self.refused.as_deref() != Some(why) {
            self.warning = Some(format!("This draft is kept on this computer only, not with your other windows and phones: {why}"));
            self.refused = Some(why.to_owned());
        }
    }

    /// Whether the draft the chat's program told takes the place of what
    /// stands here: where nothing was written here since the program last
    /// had this field's draft, or where theirs is the newer. Never in place
    /// of one it refused, nor of a waiting message being changed.
    pub fn takes_theirs(&self, theirs_at: f64) -> bool {
        let ours = self.shared().text();
        self.refused.is_none() && self.editing.is_none() && (self.synced.as_deref() == Some(ours.as_str()) || self.synced.is_none() && theirs_at > self.at)
    }

    /// The same field, kept as that of conversation `chat` from here on,
    /// with what was sent from it and is not answered; whether it is. Not
    /// where something is kept for that one already.
    pub fn goes_to(&mut self, chat: Option<&str>) -> bool {
        self.moves(chat.and_then(DraftFiles::of))
    }

    /// The same, in a folder of a test's own.
    #[cfg(test)]
    pub(super) fn goes_in(&mut self, folder: &std::path::Path, chat: &str) -> bool {
        self.moves(Some(DraftFiles::in_folder(folder, chat)))
    }

    fn moves(&mut self, disk: Option<DraftFiles>) -> bool {
        let there = Composer::with_disk(disk.clone());
        if !there.empty() || there.editing.is_some() || !there.in_flight.is_empty() || there.shut_out.is_some() || self.puts_aside().is_err() {
            return false;
        }
        let before = std::mem::replace(&mut self.disk, disk);
        let (mut sent, mut asks) = (std::mem::take(&mut self.sent_kept), std::mem::take(&mut self.asks_kept));
        let sent_there = self.keep_sent();
        let asks_there = self.keep_asks(asks.clone());
        // Only once it is kept there does it go here; and of what every window
        // with that chat keeps there, what is this one's.
        if self.keep_anew() == Kept::Yes
            && self.is_sure()
            && let Some(before) = before
        {
            for path in [&before.words, &before.whole, &before.unkept] {
                let _ = gone(path);
            }
            if sent_there.is_ok() {
                let _ = super::listed::keep(&before.sent(), super::sent::LIST, &mut sent, vec![], super::sent::same);
            }
            if asks_there.is_ok() {
                let _ = super::listed::keep(&before.asks(), super::answers::LIST, &mut asks, vec![], super::answers::same);
            }
        }
        true
    }

    /// Adds another draft to what stands in the field: its words after a
    /// blank line, its quotes, and its files; those of this computer wait
    /// in `restore`, as in `take`.
    pub fn add(&mut self, other: &J) {
        let words = other.str("text").unwrap_or_default().trim();
        if !words.is_empty() {
            let text = if self.text().trim().is_empty() { words.to_owned() } else { format!("{}\n\n{words}", self.text().trim_end()) };
            self.set(&text);
        }
        self.quotes.extend(other.arr("quotes").iter().filter_map(Quote::of));
        self.files.extend(other.arr("files").iter().filter_map(File::there_of));
        self.restore.extend(other.arr("files").iter().filter(|f| f.get("local").is_some()).cloned());
        self.anew |= other.flag("anew");
        self.find_places();
    }

    /// Puts other words in the field, the cursor at their end. A menu that
    /// was open over the ones before goes with them: its row would be put
    /// where they had stood.
    pub fn set(&mut self, text: &str) {
        self.bang = false;
        (self.menu, self.search) = (None, None);
        self.no_step_forth();
        self.editor = Editor::chat(text.to_owned());
        let end = self.editor.field.value.len();
        self.editor.field.set_cursor(end, false);
        self.editor.named_by(self.known.clone());
        self.editor.settle();
    }

    /// Tells the field what its words may name now: the files and folders of
    /// `paths`, by their ways from `folder`, and the commands the chat in
    /// front has, by `facts`, where there is one.
    pub fn knows(&mut self, paths: Option<Paths>, folder: &str, facts: Option<&super::slash::Facts<'_>>) {
        let facts = facts.filter(|_| self.text().contains(['/', ':']));
        let Some(known) = Known::anew(&self.known, paths, folder, self.commands.as_deref().unwrap_or_default(), facts, self.elsewhere.as_ref()) else { return };
        self.known = std::rc::Rc::new(known);
        self.editor.named_by(self.known.clone());
        // The word that is being written goes on, where its menu is open.
        if self.menu.is_none() {
            self.editor.settle();
        }
    }

    /// Whether more was found since of what its words name elsewhere on this
    /// computer.
    pub fn found_elsewhere(&self) -> bool {
        self.elsewhere.as_ref().is_some_and(|elsewhere| elsewhere.found() != self.known.found())
    }

    /// What a press on a thing in its words opens.
    pub fn opens(&self, thing: &Piece) -> Option<Opens> {
        self.known.opens(self.text().get(thing.at.clone())?)
    }

    /// The waiting message that is changed here and stays where it waits.
    pub fn changes(&self) -> Option<&str> {
        self.editing.as_ref().and_then(Editing::stays)
    }

    pub fn clear(&mut self) {
        self.set("");
        self.files.clear();
        self.quotes.clear();
        self.restore.clear();
        self.forget_places();
        self.forget_keys();
        self.elsewhere.iter().for_each(Elsewhere::look_again);
        (self.editing, self.goes_with) = (None, None);
        self.recall = None;
        self.full = false;
        (self.menu, self.shut) = (None, None);
        (self.warning, self.once) = (None, None);
    }

    /// What a press on the corner of a long text does.
    pub fn larger(&self) -> &'static str {
        if self.fills.get() { "Smaller Field" } else { "Larger Field" }
    }

    /// The words the message goes with: its quotes as quoted blocks, then
    /// what was written, where each says which one stands at its place.
    pub fn message(&self) -> String {
        chips::message(&self.quotes, &self.words_to_go())
    }

    /// What another part puts in the field: in place of what stands there,
    /// or after it. Files of this computer are given back to be sent on
    /// their way.
    pub fn fill(&mut self, fill: &chips::Fill) -> Vec<String> {
        if fill.replace {
            self.clear();
        }
        if !fill.text.is_empty() {
            let now = self.text().trim_end().to_owned();
            let both = if now.is_empty() { fill.text.clone() } else { format!("{now}\n\n{}", fill.text) };
            self.set(&both);
        }
        let before = self.quotes.len();
        self.quotes.extend(fill.quotes.iter().cloned());
        self.files.extend(fill.kept.iter().filter_map(File::there_of));
        self.find_places();
        if fill.text.is_empty() && !fill.over {
            self.place_quotes(before);
        }
        self.recall = None;
        self.menu = None;
        fill.local.clone()
    }

    /// What is being named at the cursor, if anything is: where its sign is,
    /// and what was written after that. Nothing is in a block of code, nor
    /// with a "/" in a line to run, nor where the name is whole.
    pub fn token(&self) -> Option<(Naming, usize, String)> {
        let field = &self.editor.field;
        let whole = |at: usize| self.editor.things().iter().any(|thing| thing.at.start == at || thing.at.end == field.cursor);
        // The name after an "@" goes on past a blank.
        let goes_on = || {
            let search = self.search.as_ref().filter(|_| field.composing.is_empty() && field.selection().is_none())?;
            Some((Naming::File, search.at, search.goes_on(&field.value, field.cursor)?))
        };
        let named = token_in(field).filter(|(naming, ..)| !(self.bang && *naming != Naming::File)).or_else(goes_on)?;
        (!self.editor.in_code() && !whole(named.1)).then_some(named)
    }

    /// The same, but not the word a person wants as it is: one whose menu
    /// Esc closed, however much more of it is written.
    pub fn being_named(&mut self) -> Option<(Naming, usize, String)> {
        self.shut = self.shut.take().and_then(|shut| shut.moved(&self.editor.field.value));
        let named = self.token().filter(|(_, at, _)| self.shut.as_ref().is_none_or(|shut| !shut.is_at(*at)));
        let field = &self.editor.field;
        let search = named.as_ref().filter(|(naming, ..)| *naming == Naming::File).map(|(_, at, _)| Search::new(*at, field.cursor, &field.value));
        self.asks_others |= search.as_ref().is_some_and(|now| self.search.as_ref().is_none_or(|before| before.at != now.at));
        self.search = search;
        named
    }

    /// Whether the name after an "@" is looked for, its menu open or not.
    pub fn searches(&self) -> bool {
        self.search.is_some()
    }

    /// Tells what an "@" names beside files.
    pub fn knows_others(&mut self, others: std::rc::Rc<Others>) {
        self.others = others;
    }

    /// The rows for what was `typed` after an "@", those of `lately` first of
    /// the files. None where no menu is open for it: past a blank only what
    /// has all of it is offered, and where nothing goes on so any more it is
    /// looked for no longer.
    pub fn named_by_at(&mut self, files: Result<&[String], Names>, typed: &str, lately: &[String]) -> Option<Vec<Row>> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        let rows = others::found(files, typed, lately, &self.others, now);
        if rows.is_empty() && typed.contains(char::is_whitespace) {
            if !others::goes_on(files, named_on::finished(typed), &self.others) {
                self.search = None;
            }
            return None;
        }
        Some(rows)
    }

    /// Esc closes the menu, and nothing opens again for that word; whether
    /// one was open.
    pub fn shut_menu(&mut self) -> bool {
        let Some(menu) = self.menu.take() else { return false };
        self.shut = Some(Shut::new(menu.at, &self.editor.field.value));
        true
    }

    /// The menu for what is written now, from the files of the workspace as
    /// far as they are read, those of `lately` first, Moonship's commands
    /// the chat has and the agent's own. Within a message a "/" names what
    /// the agent can be told of there, and nothing where it has none so.
    pub fn follow(&mut self, files: Result<&[String], Names>, lately: &[String], facts: &super::slash::Facts<'_>) {
        let Some((naming, at, query)) = self.being_named() else {
            self.menu = None;
            return;
        };
        let names = files.err().filter(|_| naming == Naming::File).unwrap_or_default();
        let agents = self.commands.as_deref().unwrap_or_default();
        let items = match naming {
            Naming::File => self.named_by_at(files, &query, lately),
            Naming::Command => Some(super::slash::offered(agents, facts, &query)),
            Naming::Within => Some(super::slash::within(agents, facts, &query)).filter(|rows| !rows.is_empty()),
            Naming::Skill => Some(super::slash::skills(agents, facts, &query)).filter(|rows| !rows.is_empty()),
        };
        let Some(items) = items else {
            self.menu = None;
            return;
        };
        // The same one stays chosen where the files were read anew, and the
        // rows where they were.
        let same = self.menu.as_ref().filter(|m| m.query == query && m.naming == naming && m.at == at);
        let shows = same.map_or_else(Shows::default, |m| m.shows.anew());
        let chosen = same.map_or(0, |m| {
            let was = m.lit().and_then(|was| items.iter().position(|item| item.puts == was.puts));
            was.unwrap_or(m.chosen).min(items.len().saturating_sub(1))
        });
        self.menu = Some(Menu { naming, at, query, items, chosen, shows, names });
    }

    /// Moves the menu's rows by `dy` points, down where that is more than
    /// nothing: whether they moved, or none where the wheel is not the
    /// menu's.
    pub fn scroll_menu(&mut self, x: f64, y: f64, dy: f64) -> Option<bool> {
        self.menu.as_mut()?.scroll(x, y, dy)
    }

    /// The file that says what the menu's lit row does.
    pub fn said_in(&self) -> Option<&str> {
        self.menu.as_ref()?.lit()?.file.as_deref()
    }

    /// Whether a menu is open with a row for Return to take.
    pub fn row_lit(&self) -> bool {
        self.menu.as_ref().is_some_and(Menu::takes_row)
    }

    /// Puts the chosen item of the menu in place of what was written for it;
    /// `on` where its name is to be written on: a folder's by what is in it, a
    /// command's by what it is told. What it was, for what is still to be done
    /// with it.
    pub fn accept(&mut self, on: bool) -> Option<Row> {
        let menu = self.menu.take()?;
        let row = menu.lit()?.clone();
        // Only where what it was opened for still stands.
        if !self.text().get(menu.at..self.editor.field.cursor).is_some_and(|named| named.starts_with(['@', '/', ':'])) {
            return None;
        }
        // Its word stays until what takes its place is read, and has no list
        // meanwhile.
        if row.does == Does::Say {
            self.shut = Some(Shut::new(menu.at, &self.editor.field.value));
            self.saying = row.file.clone().map(|file| (file, menu.at, self.text()[menu.at..self.editor.field.cursor].to_owned()));
            return Some(row);
        }
        let mut puts = row.puts.clone();
        if on && puts.ends_with("/ ") {
            puts.pop();
        } else if on && !puts.is_empty() && !puts.ends_with(' ') {
            puts.push(' ');
        }
        let end = self.editor.field.cursor;
        let mut from = menu.at;
        // What leaves no word behind takes one of the two blanks around it.
        if puts.is_empty() && self.text()[..from].ends_with(' ') && self.text()[end..].starts_with(' ') {
            from -= 1;
        }
        self.editor.put(from..end, &puts);
        Some(row)
    }

    /// What the file of a skill says has come: it stands where its word did,
    /// where that is there still. Whether it does.
    pub fn says_skill(&mut self, file: &str, text: &str) -> bool {
        let Some((_, at, word)) = self.saying.take_if(|(of, ..)| of == file) else { return false };
        let here = |at: usize| self.text().get(at..).is_some_and(|rest| rest.starts_with(&word));
        // What was written before it meanwhile moved it.
        let Some(at) = Some(at).filter(|at| here(*at)).or_else(|| self.text().find(&word)) else { return false };
        self.shut = None;
        self.editor.put(at..at + word.len(), text)
    }

    /// How many rows the field takes for `editor`'s words, `width` points
    /// wide.
    fn field_rows(&self, editor: &Editor, width: f64, scale: f64) -> f64 {
        let most = self.rows.get().max(ROWS_LEAST);
        let wide = self.words_wide(editor, width, scale);
        if self.fills.get() && self.owns(editor) {
            return most;
        }
        crate::between(editor.rows((wide * scale).max(1.) as i32, scale) as f64, ROWS_LEAST, most)
    }

    fn owns(&self, editor: &Editor) -> bool {
        std::ptr::eq(editor, &self.editor)
    }

    /// How wide `editor`'s words have it in a card `width` points wide: a long
    /// text of the field's own has the corner beside it. What the narrower
    /// words need is never less, so it does not come and go.
    fn words_wide(&self, editor: &Editor, width: f64, scale: f64) -> f64 {
        let wide = |corner: bool| width - 26. - if corner { CORNER } else { 0. };
        if !self.owns(editor) {
            return wide(false);
        }
        let long = |corner: bool| editor.rows((wide(corner) * scale).max(1.) as i32, scale) > LONG;
        self.corner.set(self.fills.get() || long(self.corner.get()));
        wide(self.corner.get())
    }

    /// Lets the field grow as a chat `room` points high has room for it,
    /// where `least` are to be left of that over it for what was said. Where
    /// it `fills` that, it has all of it.
    pub fn grows_in(&self, width: f64, room: f64, least: f64) {
        let around = AROUND + self.over_words(width);
        let most = if self.fills.get() { f64::INFINITY } else { rows_most(room) };
        self.rows.set(most.min(((room - least - around) / ROW).floor()).max(ROWS_LEAST));
    }

    /// How high the quotes and the files over the words are in the card.
    fn over_words(&self, width: f64) -> f64 {
        let quotes = super::queue::quotes_height(&self.quotes_over());
        (if quotes > 0. { quotes + 9. } else { 0. }) + if self.files.is_empty() { 0. } else { attached::height(&self.files, width - 24.) + 9. }
    }

    /// The composer's card, in points.
    pub fn card_height(&self, width: f64, scale: f64) -> f64 {
        self.card_height_with(width, scale, None)
    }

    /// The same, the field showing `field`'s words in place of its own.
    pub fn card_height_with(&self, width: f64, scale: f64, field: Option<&Editor>) -> f64 {
        // What goes along with a message is out of sight with its words.
        let over = if field.is_some() { 0. } else { self.over_words(width) };
        AROUND + over + self.field_rows(field.unwrap_or(&self.editor), width, scale) * ROW
    }
}

/// What a word that is being written names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    /// A file, after an "@" that begins a word.
    File,
    /// A command, after a "/" that begins the field.
    Command,
    /// What the agent can be told of within a message, after a "/" that
    /// begins a word further on.
    Within,
    /// A skill whose words come into the field, after a ":" that begins a
    /// word.
    Skill,
}

/// What is being named at the cursor of a field, if anything is: where its
/// sign is, and what was written after that. A path is no name of a command,
/// and neither is what goes on behind the cursor.
pub fn token_in(f: &TextField) -> Option<(Naming, usize, String)> {
    if !f.composing.is_empty() || f.selection().is_some() {
        return None;
    }
    let (before, after) = f.value.split_at(f.cursor.min(f.value.len()));
    let start = before.rfind(|c: char| c.is_whitespace()).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
    let word = &before[start..];
    if let Some(query) = word.strip_prefix('@') {
        return Some((Naming::File, start, query.to_owned()));
    }
    if let Some(query) = word.strip_prefix(':') {
        let named = !query.contains(|c: char| !(c.is_alphanumeric() || "-_:.".contains(c))) && !query.starts_with([':', '.']) && after.chars().next().is_none_or(char::is_whitespace);
        return named.then(|| (Naming::Skill, start, query.to_owned()));
    }
    let query = word.strip_prefix('/')?;
    if start == 0 {
        return Some((Naming::Command, 0, query.to_owned()));
    }
    let named = !query.contains(|c: char| !(c.is_alphanumeric() || "-_:.".contains(c))) && after.chars().next().is_none_or(char::is_whitespace);
    named.then(|| (Naming::Within, start, query.to_owned()))
}

/// Where the parts of the dock are, in pixels.
#[derive(Debug, Clone, Copy, Default)]
pub struct Dock {
    pub card: Rect,
    pub field: Rect,
    pub model: Rect,
    pub mode: Rect,
    /// What the agent may do, the chip whose menu has Plan First.
    pub access: Rect,
    /// Whether the model's chip and what the agent may do are folded into
    /// "+", as on the phones, where the line under the field has no room
    /// for them.
    pub folded: bool,
    /// What Send and the button beside it say, where they say it in words.
    pub ways: [Option<&'static str>; 2],
}

/// What a press in the dock does.
#[derive(Debug, Clone, PartialEq)]
pub enum Press {
    Field,
    /// The corner of a long text: nearly all of the chat's height for it, or
    /// no longer.
    Larger,
    Plus,
    Model,
    Mode,
    /// What Return does: send, or while the agent works and words are
    /// written, into its turn or after it; the other way, as ⌘Return
    /// does, beside it; and Stop.
    Send,
    Other,
    /// Whether a long conversation Claude keeps nothing of is compacted before
    /// the message goes, or goes with it whole.
    Shorten,
    Stop,
    /// A waiting message: its card, to change it, or to drag it; its
    /// buttons.
    Queued(String),
    Unqueue(String),
    SendNow(String),
    Edit(String),
    /// All a long one says, or its first line again.
    Whole(String),
    /// Every waiting message into the turn that runs; every one taken back
    /// while they are held; all of them shown, or the first few.
    SendAll,
    ClearAll,
    MoreQueued,
    /// A file over the field, taken off; pressed, for what it offers.
    Unfile(usize),
    Filed(usize),
    /// A picture of the field, to mark up (0.29).
    MarkUp(usize),
    /// Any other file of the field, to look at before it goes.
    Look(usize),
    /// A file that did not get there, once more on its way; every such one;
    /// and what goes once its files are there, kept in the field.
    TryFile(usize),
    TryFiles,
    DontSend,
    /// A quote over the field, taken off; pressed, for what it offers.
    Unquote(usize),
    Quoted(usize),
    /// An item of the menu; and what the lit one says of itself under them,
    /// where the file that says it opens.
    Menu(usize),
    Said,
    /// What was just taken out of those that wait, or dismissed, brought
    /// back.
    Undo,
    /// The held queue, sent.
    Go,
    /// The button beside why something could not be done: Show Terminal, or
    /// Set Up….
    Offer,
    /// The button beside what stands unsent in the Terminal: Move Here, or
    /// Show Terminal.
    Unsent,
    /// The button beside what is said of the computer while it does not
    /// answer: Connect, or Start Again.
    Reach,
    /// Approve in Codex…, of Moonship's hook.
    Approve,
    /// End It, of an agent that does not hear Stop.
    End,
    /// Bring Back, beside that the next message begins another conversation.
    NotAnew,
    /// How full the conversation is: it only says so.
    Room,
    /// What the agent may do, and planning first in its menu.
    Access,
    /// The drafts put aside in the project.
    Parked,
    /// A conversation to go on with in the place of this untouched chat, by
    /// its row under the field; and all of them (0.55).
    Resume(usize),
    AllToResume,
    /// Put to Sleep, beside how much memory its agent uses; and what the agent
    /// says of itself, whole or as one line.
    Sleep,
    Says,
    /// End Goal, beside what the agent works on until it holds.
    EndGoal,
    /// The button beside what is said of a conversation put out of the list:
    /// it brings its row back.
    BringBack,
    /// Compare and Keep This One, beside how many others work on the same.
    Compare,
    KeepOne,
    /// Beside that another branch is checked out than before: to go back to
    /// it, or to stay.
    BranchBack,
    BranchStays,
    /// What the person is to do elsewhere, by its id: its page, and that it is
    /// done.
    WaitOpen(String),
    WaitDone(String),
    /// Show, beside what a Helper asks that the agent began: its card.
    Helper(String),
    /// A button of the bar of what is read aloud (0.52).
    Aloud(super::aloud::Bar),
    /// Of a conversation that goes on elsewhere: to there, or that it stays
    /// (0.52).
    Carried(super::carried::Does),
}

/// How full a conversation is, in words: `84K of 1M tokens · 8%`.
/// The tokens a conversation holds, and how many it may: as many as it
/// compacts by itself at, where that is less than all there is room for.
pub fn measured(context: &J) -> Option<(f64, f64)> {
    let of = [context.num("compacts"), context.num("of")].into_iter().flatten().filter(|of| *of > 0.).fold(f64::INFINITY, f64::min);
    Some((context.num("used")?, of)).filter(|(used, of)| *used > 0. && of.is_finite())
}

pub fn fullness(used: f64, of: f64) -> String {
    let short = |n: f64| match n {
        n if n >= 999_500. => format!("{}M", (n / 100_000.).round() / 10.),
        n if n >= 1000. => format!("{}K", (n / 1000.).round()),
        n => format!("{n}"),
    };
    format!("{} of {} tokens · {}%", short(used), short(of), (used / of * 100.).round())
}

/// Who a conversation is held by, as its model chip shows it: the agent,
/// the account's own name (none for the agent as it is installed), and
/// what the account's plan has left, from 0 to 100, in its tone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Who<'a> {
    pub agent: crate::agents::Agent,
    pub account: &'a str,
    pub left: Option<(f32, crate::app::marks::Tone)>,
}

/// Whether a plan has little left: a fifth or less, or none.
pub fn low(left: Option<(f32, crate::app::marks::Tone)>) -> bool {
    left.is_some_and(|(share, _)| share <= 20.)
}

/// Who holds a conversation, as the window knows it: `Who`, kept.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldBy {
    pub agent: crate::agents::Agent,
    /// Whose account it is, by its name or by who is signed in there.
    pub account: String,
    /// It is the only one of its agent, and has no name: its chip has nothing
    /// to tell apart, and says so nowhere (0.55).
    pub alone: bool,
    pub left: Option<(f32, crate::app::marks::Tone)>,
    /// What it has left in words, as every place says it: `19% left ·
    /// resets 18:44`; under the pointer at the chip's dot.
    pub said: String,
}

impl HeldBy {
    pub fn who(&self) -> Who<'_> {
        Who { agent: self.agent, account: if self.alone { "" } else { &self.account }, left: self.left }
    }
}

/// What the dock shows, as the chat knows it.
pub struct Shown<'a> {
    /// Each file's picture, where it is one and was made.
    pub thumbs: Vec<Option<u64>>,
    pub fresh: bool,
    pub can_send: bool,
    /// The agent works and can be stopped: Stop stands at the line's end,
    /// in Send's place while nothing is written, quiet beside it after.
    pub stop: bool,
    /// It was asked to stop and has not yet: how far the ring has turned.
    pub stops: Option<u8>,
    /// While it works with words written: what Return does and what ⌘Return
    /// does, by their names ("Send Now", "Queue"), where both can be done.
    pub ways: Option<[&'static str; 2]>,
    /// How many tokens of a long conversation are read again, as Claude keeps
    /// nothing of it, and whether it is compacted first.
    pub cold: Option<(String, bool)>,
    /// Words the field shows in place of its own: one's own answer to a
    /// question the card over it asks.
    pub field: Option<&'a Editor>,
    pub options: &'a J,
    /// The tokens the conversation holds, and how many it may.
    pub full: Option<(f64, f64)>,
    pub placeholder: &'a str,
    /// Who it is held by, where that is known: the model chip shows the
    /// agent's tile, and the account and what it has left.
    pub who: Option<Who<'a>>,
    /// The effort a key stepped to just now, in place of the one that holds,
    /// and whether it stands out still: it is seen then, whatever the room.
    pub level: Option<(&'a str, bool)>,
    /// What the line of the agent's panels takes over the field, in
    /// points: the words said over the field stand above it (0.30).
    pub over: f64,
}

impl Composer {
    /// Lays out and draws the dock; where its parts are and what can be
    /// pressed. `foot` is the bottom of the dock, `column` the column, and
    /// `parked` how many drafts are put aside in the project.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&self, p: &mut Paint<'_, '_>, t: &Theme, column: Rect, foot: i32, shown: &Shown<'_>, hover: Option<&Press>, focused: bool, parked: usize) -> (Dock, Vec<(Press, Rect)>, Option<Rect>) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = &t.chrome;
        let width = f64::from(column.width) / scale;
        let card_h = px(self.card_height_with(width, scale, shown.field));
        let mut card = Rect { x: column.x, y: foot - card_h, width: column.width, height: card_h };
        if shown.fresh {
            card.y = foot - (foot - column.y) / 2 - card_h / 2 + px(20.);
        }
        let mut hits = vec![];
        // Over the card: what is said over the field stands higher. What
        // waits stands at the conversation's end.
        let top = card.y - px(6.);
        // The field's words: its own, or one's own answer to a question.
        let editor = shown.field.unwrap_or(&self.editor);
        // The composer's card.
        let dark = t.is_dark();
        let round = 18.;
        p.marks.push(Mark::Shadow { x: card.x, y: card.y + px(6.), width: card.width as u16, height: card.height as u16, radius: px(round) as u16, soft: px(22.) as u16, color: if dark { [0, 0, 0, 0x26] } else { [0x1a, 0x26, 0x40, 0x14] } });
        let ring = px(0.5).max(1);
        // A line to run is marked as one, as the agent's own shell mode is.
        let runs = shown.field.is_none() && super::panels::runs(self, shown.options);
        let ring = if runs { px(1.5).max(2) } else { ring };
        let edge = if runs { tint(t.palette[5], 0xff) } else if dark { c.edge } else { [0, 0, 0, 0x12] };
        p.fill(Rect { x: card.x - ring, y: card.y - ring, width: card.width + 2 * ring, height: card.height + 2 * ring }, round + f64::from(ring) / scale, edge);
        p.fill(card, round, tint(super::view::composer_face(t), 0xff));
        let mut inner_y = card.y + px(13.);
        // Quotes over the files, the files over the field.
        let quotes = self.quotes_over();
        if !quotes.is_empty() && shown.field.is_none() {
            let (boxes, h) = super::queue::paint_quotes(p, t, &quotes, card.x + px(12.), inner_y, card.width - px(24.), hover);
            hits.extend(boxes);
            inner_y += h + px(9.);
        }
        if !self.files.is_empty() && shown.field.is_none() {
            let tiles = attached::tiles(&self.files, card.x + px(12.), inner_y, card.width - px(24.), scale);
            let boxes = attached::paint(p, t, &self.files, &shown.thumbs, card.x + px(12.), inner_y, card.width - px(24.));
            hits.extend(boxes.into_iter().map(|(n, x_box)| (Press::Unfile(n), x_box)));
            // One that did not get there is sent once more; a long paste
            // opens, and turns back into words; a picture of this computer is
            // marked up; any other is looked at.
            hits.extend(tiles.iter().enumerate().filter(|(n, _)| self.files.get(*n).is_some_and(|f| f.failed.is_some())).map(|(n, tile)| (Press::TryFile(n), *tile)));
            hits.extend(tiles.iter().enumerate().filter(|(n, _)| self.files.get(*n).is_some_and(|f| f.pasted.is_some())).map(|(n, tile)| (Press::Filed(n), *tile)));
            hits.extend(tiles.iter().enumerate().filter(|(n, _)| self.files.get(*n).is_some_and(|f| f.picture() && !f.there && f.pasted.is_none())).map(|(n, tile)| (Press::MarkUp(n), *tile)));
            hits.extend(tiles.into_iter().enumerate().filter(|(n, _)| self.files.get(*n).is_some_and(|f| (!f.picture() || f.there) && f.failed.is_none() && f.pasted.is_none())).map(|(n, tile)| (Press::Look(n), tile)));
            inner_y += px(attached::height(&self.files, f64::from(card.width - px(24.)) / scale) + 9.);
        }
        let rows = self.field_rows(editor, width, scale);
        let wide = self.words_wide(editor, width, scale);
        let field = Rect { x: card.x + px(16.), y: inner_y, width: card.width - px(width - wide), height: px(rows * ROW) };
        let caret = editor.draw_focused(p, field, t, "", focused);
        if editor.field.value.is_empty() && editor.field.composing.is_empty() && editor.heard.is_none() {
            // Behind the caret, not under it.
            p.text(Rect { x: field.x + px(4.), width: field.width - px(4.), height: px(ROW), ..field }, shown.placeholder, Style::Body, Align::Start, c.tertiary);
        }
        // Files held over it: how many come in once they are let go.
        let held = desktop::drag::held();
        if held > 0 && shown.field.is_none() {
            let r = Rect { x: card.x + card.width - px(56.), y: card.y + px(8.), width: px(46.), height: px(24.) };
            p.fill(r, 12., tint(t.blue(), 0xff));
            p.text(r, &format!("+{held}"), Style::Strong, Align::Center, [255; 3]);
        }
        // What was sent and waits for its files stands back.
        if self.once.is_some() && shown.field.is_none() {
            p.fill(field, 0., tint(super::view::composer_face(t), 0x66));
        }
        hits.push((Press::Field, field));
        if self.corner.get() && self.owns(editor) {
            let r = Rect { x: card.x + card.width - px(8. + 24.), y: inner_y - px(3.), width: px(24.), height: px(24.) };
            let over = hover == Some(&Press::Larger);
            if over {
                p.fill(r, 7., tint(c.label, 0x10));
            }
            p.sized(r, if self.fills.get() { Icon::Smaller } else { Icon::Larger }, 12., if over { c.label } else { c.tertiary });
            hits.push((Press::Larger, r));
        }
        // The line under the field: "+", the model with its effort, what
        // the agent may do and planning first, and Send or Stop.
        let low = Rect { x: card.x + px(10.), y: card.y + card.height - px(10. + 32.), width: card.width - px(20.), height: px(32.) };
        let chip = Rect { height: px(28.), y: low.y + px(2.), ..low };
        let mut x = low.x - px(6.) + px(6.);
        let plus = Rect { x, width: px(31.), ..chip };
        // Each is lit under the pointer, and while the menu it opened is.
        let lit = |press: Press, r: Rect| crate::app::look::lit(r, hover == Some(&press));
        let over = lit(Press::Plus, plus);
        if over {
            p.fill(plus, crate::app::theme::scale::CONTROL, t.over());
        }
        p.sized(plus, Icon::Plus, 15., if over { c.label } else { c.secondary });
        hits.push((Press::Plus, plus));
        x += plus.width + px(4.);
        let option = |id: &str| shown.options.arr("options").iter().find(|o| o.str("id") == Some(id)).cloned();
        let mut model = Rect::default();
        let mut mode = Rect::default();
        let mut access_r = Rect::default();
        // In a narrow column the effort goes first, then the mode keeps only
        // its icon, then the model's name is cut.
        // The model's chip is always there (0.30): an agent followed in its
        // Terminal changes it there, and the chip says so, dimmed; and one
        // that has not told of any model yet stands there by its name (0.54).
        let nameless = || shown.who.map(|who| who.agent.title()).or(shown.options.flag("follows").then_some("Model"));
        let model_o = option("model").or_else(|| nameless().map(|name| J::obj().with("id", "model").with("shown", name).with("locked", true)));
        // The agent's modes in Moonship's words, where it tells them: what
        // it may do, and planning first beside it.
        let access = super::access::Access::of(shown.options);
        let mode_o = option("mode").filter(|_| access.is_none());
        // An effort left as it is by default says nothing.
        let effort = option("effort").and_then(|e| shown.level.map(|(level, _)| level).or(e.str("shown")).filter(|s| !s.is_empty()).map(str::to_owned));
        let effort = super::panels::with_switches(effort, shown.options);
        let stands_out = effort.is_some() && shown.level.is_some_and(|(_, out)| out);
        // How full the conversation is, where the agent tells it and there
        // is room for it.
        let full = shown.full.filter(|_| width >= 340.);
        // The drafts put aside, counted in words (0.30).
        let parked_words = if parked == 1 { "1 draft".to_owned() } else { format!("{parked} drafts") };
        let parked_w = if parked > 0 && width >= 420. { 8. + 15. + 5. + text::wide(Style::Quiet, &parked_words) + 8. } else { 0. };
        // The ring, whole and faint with its filled part, and its number
        // beside it (0.30): never an arc alone that reads as loading.
        let percent = full.map(|(used, of)| format!("{}%", (used / of * 100.).round().clamp(0., 100.)));
        let full_w = percent.as_deref().map_or(0., |n| 22. + 4. + text::wide(Style::Note, n) + 4.);
        // While the agent works with words written: Stop, quiet, then both
        // ways by their names, the one Return takes in the accent; where
        // they have no room, the quiet Stop and Send's arrow.
        let typed_stop = shown.stop && shown.can_send;
        let room_left = |right: f64| f64::from(card.x + card.width - px(10. + right + 8. + full_w + crate::app::voice::room()) - x) / scale - parked_w;
        let by_command = typed_stop && sending::held_in(&self.editor);
        let ways = shown.ways.filter(|w| typed_stop && room_left(ways_width(w, by_command)) >= 0.);
        // One that goes once the conversation is compacted says so, and beside
        // it stands the other way, where there is room for both.
        let signs = ways_signs(sending::held_in(&self.editor)).0;
        let cold = shown.cold.as_ref().filter(|_| !shown.stop && shown.field.is_none()).map(|(holds, first)| {
            let other = format!("{} {holds}", if *first { "Keep" } else { "Compact" });
            let send = if *first && shown.can_send { super::asking::button_width(COMPACTS, signs, true) } else { 32. };
            (super::asking::button_width(&other, "", false), send, other)
        });
        let cold = cold.filter(|(other, send, _)| room_left(other + 12. + send) >= 0.);
        let right_w = match ways {
            Some(w) => ways_width(&w, by_command),
            None if typed_stop => 32. + 8. + 32.,
            None => cold.as_ref().map_or(32., |(other, send, _)| other + 12. + send),
        };
        let room = room_left(right_w);
        // What cannot be chosen here says what it is, with no arrow.
        let arrow = |o: &Option<J>| if o.as_ref().is_some_and(super::access::shut) { 0. } else { 6. + 11. };
        let (model_arrow, mode_arrow) = (arrow(&model_o), arrow(&mode_o));
        let chip_w = |name: &str, effort: Option<&str>, arrow: f64| 8. + text::wide(Style::Tab, name) + effort.map_or(0., |e| 6. + text::wide(Style::Entry, e)) + arrow + 8.;
        // The model's chip: the agent's tile, the model, its effort, and
        // who holds the conversation with what it has left, each 7 points
        // apart.
        let who = shown.who;
        let account = who.filter(|who| !who.account.is_empty()).map(|who| who.account);
        let left = who.and_then(|who| who.left);
        // A "·" goes before an account's name, and the dot of a plan with
        // little left after it, or after the name alone.
        let held = match (account, self::low(left)) {
            (None, false) => None,
            (None, true) => Some(7.),
            (Some(a), low) => Some(text::wide(Style::Quiet, "·") + 7. + text::wide(Style::Quiet, a) + if low { 7. + 7. } else { 0. }),
        };
        let model_chip_w = |name: &str, effort: Option<&str>, with_held: bool| {
            let arrow = if model_arrow > 0. { 7. + 10. } else { 0. };
            // A point to spare for the rounding of each word to pixels.
            9. + if who.is_some() { 16. + 7. } else { 0. } + text::wide(Style::Quiet, name) + effort.map_or(0., |e| 7. + text::wide(Style::Quiet, e)) + held.filter(|_| with_held).map_or(0., |w| 7. + w) + arrow + 8.
        };
        let model_name = model_o.as_ref().and_then(|o| o.str("shown")).unwrap_or_default().to_owned();
        let mode_name = super::access::named(mode_o.as_ref().and_then(|o| o.str("shown")).unwrap_or_default());
        let has_model = model_o.is_some();
        let has_mode = mode_o.is_some();
        let mode_full = if has_mode { chip_w(&mode_name, None, mode_arrow) } else { 0. } + access.as_ref().map_or(0., |a| a.width(false));
        let mode_icon = if has_mode { 8. + 15. + mode_arrow + 8. } else { 0. } + access.as_ref().map_or(0., |a| a.width(true));
        let mut show_effort = effort.is_some();
        let mut show_held = held.is_some();
        let mut icon_mode = false;
        let model_w = |with: bool, with_held: bool| if has_model { model_chip_w(&model_name, if with { effort.as_deref() } else { None }, with_held) } else { 0. };
        // In a narrow column the account goes first, then the effort.
        if model_w(true, true) + 4. + mode_full > room {
            show_held = false;
            if model_w(true, false) + 4. + mode_full > room {
                show_effort = stands_out;
                if model_w(stands_out, false) + 4. + mode_full > room {
                    icon_mode = true;
                }
            }
        }
        // Where even then the model's name is cut, the chips fold into "+"
        // as on the phones, and "+" offers them.
        let folded = (has_model || has_mode || access.is_some()) && model_w(false, false) + 4. + mode_icon > room;
        let model_room = (room - 4. - if icon_mode { mode_icon } else { mode_full }).max(40.);
        if folded {
            (model, mode, access_r) = (plus, plus, plus);
            // The level a key steps to stands beside it for the moment.
            if let Some(effort) = effort.as_deref().filter(|_| stands_out && room >= 40.) {
                let r = Rect { x, width: px((16. + text::wide(Style::Quiet, effort)).min(room)), ..chip };
                p.fill(r, 8., tint(c.label, 0x1c));
                p.text(Rect { x: r.x + px(8.), width: r.width - px(15.), ..r }, effort, Style::Quiet, Align::Start, c.label);
            }
        } else if let Some(o) = &model_o {
            let effort = effort.as_deref().filter(|_| show_effort);
            let r = Rect { x, width: px(model_chip_w(&model_name, effort, show_held).min(model_room)), ..chip };
            paint_model_chip(p, t, r, (&model_name, effort), who, show_held, super::access::shut(o), lit(Press::Model, r), stands_out);
            hits.push((Press::Model, r));
            model = r;
            x += r.width + px(4.);
        }
        if let Some(access) = access.as_ref().filter(|_| !folded) {
            let r = access.paint(p, t, Rect { x, ..chip }, icon_mode, hover);
            if r.width > 0 {
                hits.push((Press::Access, r));
                access_r = r;
                x = r.x + r.width + px(4.);
            }
        }
        if let Some(o) = mode_o.as_ref().filter(|_| !folded) {
            // In a narrow column the mode keeps only its icon.
            let nw = if icon_mode { 15. } else { text::wide(Style::Tab, &mode_name) };
            let r = Rect { x, width: px(8. + nw + mode_arrow + 8.), ..chip };
            let locked = super::access::shut(o);
            if lit(Press::Mode, r) && !locked {
                p.fill(r, 8., tint(c.label, 0x10));
            }
            let ink = if locked { c.tertiary } else { c.secondary };
            if icon_mode {
                p.sized(Rect { x: r.x + px(8.), width: px(15.), ..r }, Icon::Settings, 15., ink);
            } else {
                p.text(Rect { x: r.x + px(8.), width: px(nw) + 2, ..r }, &mode_name, Style::Tab, Align::Start, ink);
            }
            if !locked {
                p.sized(Rect { x: r.x + px(8. + nw + 6.), width: px(11.), ..r }, Icon::Down, 11., c.tertiary);
            }
            hits.push((Press::Mode, r));
            mode = r;
        }
        let send = Rect { x: card.x + card.width - px(10. + 32.), y: card.y + card.height - px(10. + 32.), width: px(32.), height: px(32.) };
        // Where the buttons at the line's end begin: the microphone and
        // what else stands there go left of them.
        let group = Rect { x: card.x + card.width - px(10. + right_w), ..send };
        // The microphone, left of Send; while it listens here, its strip
        // over the line of controls.
        let here = editor.heard.is_some();
        // While one talks the chips stay in sight where the strip has room
        // after them (0.30): it begins where they end.
        let chips_end = [plus, model, mode, access_r].iter().filter(|r| r.width > 0).map(|r| r.x + r.width).max().unwrap_or(card.x);
        let keeps = !folded && send.x - chips_end >= px(260.);
        let strip_from = if keeps { Rect { x: chips_end - px(2.), width: card.x + card.width - chips_end + px(2.), ..card } } else { card };
        // What is said over the field stands above the line of the agent's
        // panels, and a draft's warning above talking's word: none lies
        // over another.
        let lifted = top - px(shown.over);
        let right = crate::app::voice::dock(p, t, strip_from, lifted, group, here, tint(super::view::composer_face(t), 0xff));
        // The ring and the parked drafts go left of the microphone, and
        // none of them is drawn or pressed under its strip.
        let covered = crate::app::voice::covers(here);
        if covered && !keeps {
            hits.retain(|(press, _)| !matches!(press, Press::Plus | Press::Model | Press::Mode | Press::Access));
        }
        let mut right = right - px(6.);
        if let (Some((used, of)), Some(n)) = (full.filter(|_| !covered), percent.as_deref()) {
            let r = Rect { x: right - px(full_w), y: send.y + px(2.), width: px(full_w), height: px(28.) };
            let turn = crate::app::icons::TURN;
            let step = crate::between((used / of * f64::from(turn)).round(), 1., f64::from(turn)) as u8;
            let lit = hover == Some(&Press::Room);
            if lit {
                p.fill(r, 8., tint(c.label, 0x10));
            }
            let ink = if used >= of * 0.8 { c.status[2] } else if lit { c.label } else { c.secondary };
            let ring = Rect { x: r.x + px(4.), width: px(18.), ..r };
            let face = super::view::composer_face(t);
            let faint: [u8; 3] = std::array::from_fn(|i| ((u16::from(face[i]) * 3 + u16::from(c.tertiary[i]) * 2) / 5) as u8);
            p.sized(ring, Icon::Room(turn), 15., faint);
            p.sized(ring, Icon::Room(step), 15., ink);
            p.text(Rect { x: ring.x + ring.width + px(4.), width: r.x + r.width - ring.x - ring.width - px(4.), ..r }, n, Style::Note, Align::Start, if lit { c.label } else { c.tertiary });
            hits.push((Press::Room, r));
            right = r.x - px(4.);
        }
        if parked_w > 0. && !covered {
            let r = Rect { x: right - px(parked_w), width: px(parked_w), ..chip };
            if hover == Some(&Press::Parked) {
                p.fill(r, 8., tint(c.label, 0x10));
            }
            let ink = if hover == Some(&Press::Parked) { c.label } else { c.secondary };
            p.sized(Rect { x: r.x + px(8.), width: px(15.), ..r }, Icon::File, 14., ink);
            p.text(Rect { x: r.x + px(8. + 15. + 5.), width: r.width - px(8. + 15. + 5.), ..r }, &parked_words, Style::Quiet, Align::Start, ink);
            hits.push((Press::Parked, r));
        }
        let mut said = [None, None];
        if let Some([main, other]) = ways {
            // Stop, quiet; the other way; what the key that sends does, in
            // the accent.
            let (sign, other_sign) = ways_signs(by_command);
            let high = chip.height;
            let main_w = px(super::asking::button_width(main, sign, true));
            let main_r = Rect { x: card.x + card.width - px(10.) - main_w, y: chip.y, width: main_w, height: high };
            let other_w = px(super::asking::button_width(other, other_sign, false));
            let other_r = Rect { x: main_r.x - px(12.) - other_w, width: other_w, ..main_r };
            let stop = Rect { x: other_r.x - px(12. + 32.), width: px(32.), ..send };
            quiet_stop(p, t, stop, hover == Some(&Press::Stop), shown.stops);
            hits.push((Press::Stop, stop));
            super::asking::button(p, t, other_r, other, other_sign, crate::app::look::Kind::Plain, hover == Some(&Press::Other), false);
            hits.push((Press::Other, other_r));
            super::asking::button(p, t, main_r, main, sign, crate::app::look::Kind::Main, hover == Some(&Press::Send), false);
            hits.push((Press::Send, main_r));
            said = [Some(main), Some(other)];
        } else if typed_stop {
            // No room for their names: Stop, quiet, beside Send's arrow.
            let stop = Rect { x: send.x - px(8. + 32.), width: px(32.), ..send };
            quiet_stop(p, t, stop, hover == Some(&Press::Stop), shown.stops);
            hits.push((Press::Stop, stop));
            let accent = t.blue();
            let ink = if hover == Some(&Press::Send) { std::array::from_fn(|i| accent[i].saturating_add((0xff - accent[i]) / 8)) } else { accent };
            p.fill(send, 16., tint(ink, 0xff));
            p.sized(send, Icon::Send, 16., [0xff; 3]);
            hits.push((Press::Send, send));
        } else if shown.stop {
            p.fill(send, 16., tint(c.label, if hover == Some(&Press::Stop) { 0xdd } else { 0xff }));
            match shown.stops {
                Some(turn) => p.sized(send, Icon::Spinner(turn), 15., t.background),
                None => p.fill(Rect { x: send.x + px(12.), y: send.y + px(12.), width: px(8.), height: px(8.) }, 2., tint(t.background, 0xff)),
            }
            hits.push((Press::Stop, send));
        } else if let Some((other_w, send_w, other)) = cold {
            let send_r = Rect { x: card.x + card.width - px(10. + send_w), width: px(send_w), ..send };
            let other_r = Rect { x: send_r.x - px(12. + other_w), width: px(other_w), ..chip };
            super::asking::button(p, t, other_r, &other, "", crate::app::look::Kind::Plain, hover == Some(&Press::Shorten), false);
            hits.push((Press::Shorten, other_r));
            if send_w > 32. {
                super::asking::button(p, t, Rect { y: chip.y, height: chip.height, ..send_r }, COMPACTS, signs, crate::app::look::Kind::Main, hover == Some(&Press::Send), false);
                hits.push((Press::Send, send_r));
                said = [Some(COMPACTS), None];
            } else {
                hits.extend(paint_send(p, t, send_r, shown.can_send, hover == Some(&Press::Send)));
            }
        } else {
            hits.extend(paint_send(p, t, send, shown.can_send, hover == Some(&Press::Send)));
        }
        (Dock { card, field, model, mode, access: access_r, folded, ways: said }, hits, focused.then_some(caret))
    }

    /// The menu of files or commands floats over what stands there, so it
    /// is drawn after all of that. `top` is where the dock begins, and it
    /// stays under `roof`, the top of its Pane: over that it would be out
    /// of the window, or under the shade of a Pane that is not in front.
    /// Where it is, and its rows.
    pub fn paint_menu(&mut self, p: &mut Paint<'_, '_>, t: &Theme, column: Rect, top: i32, roof: i32, hover: Option<&Press>) -> Option<(Rect, Vec<(Press, Rect)>)> {
        let asking = self.commands.is_none();
        let menu = self.menu.as_mut()?;
        let none = match menu.naming {
            Naming::File => mentions::none(menu.names),
            _ if asking => "Asking the agent for its commands…",
            _ => "Neither the agent nor Moonship has such a command here.",
        };
        Some(menu.paint(p, t, Rect { y: roof, height: top - p.px(8.) - roof, ..column }, hover, none))
    }
}

/// The keys the two ways are taken by, as their buttons say them: the one
/// that sends, and for the other way ⌘Return, or none where that sends.
fn ways_signs(held: bool) -> (&'static str, &'static str) {
    (sending::key_signed(held), if held { "" } else { sending::key_signed(true) })
}

/// How wide Stop and the two ways are together, in points.
fn ways_width(ways: &[&str; 2], held: bool) -> f64 {
    let (sign, other_sign) = ways_signs(held);
    32. + 12. + super::asking::button_width(ways[1], other_sign, false) + 12. + super::asking::button_width(ways[0], sign, true)
}

/// What sends a message once the conversation is compacted.
const COMPACTS: &str = "Compact and Send";

/// Send, by its arrow: the accent where Return sends, a little lighter under
/// the pointer; the quiet ground where it does nothing.
fn paint_send(p: &mut Paint<'_, '_>, t: &Theme, send: Rect, can: bool, lit: bool) -> Option<(Press, Rect)> {
    if !can {
        p.fill(send, 16., t.chrome.tile);
        p.sized(send, Icon::Send, 16., t.chrome.tertiary);
        return None;
    }
    let accent = t.blue();
    let ink = if lit { std::array::from_fn(|i| accent[i].saturating_add((0xff - accent[i]) / 8)) } else { accent };
    p.fill(send, 16., tint(ink, 0xff));
    p.sized(send, Icon::Send, 16., [0xff; 3]);
    Some((Press::Send, send))
}

/// Stop beside what is written: a quiet disc, its square in the label's
/// ink, a ring while the agent stops.
fn quiet_stop(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, lit: bool, stops: Option<u8>) {
    let c = &t.chrome;
    p.fill(r, 16., tint(c.label, if lit { 0x26 } else { 0x16 }));
    if let Some(turn) = stops {
        return p.sized(r, Icon::Spinner(turn), 15., c.label);
    }
    p.fill(Rect { x: r.x + p.px(12.), y: r.y + p.px(12.), width: p.px(8.), height: p.px(8.) }, 2., tint(c.label, 0xff));
}

/// The model's chip: the agent's tile where who holds the conversation is
/// known, the model, its effort in the secondary colour, the account and
/// what it has left where `held`, and the chevron, each 7 points apart, on
/// the face of a control. Where it is too narrow, the model's name is cut.
/// An effort that was just stepped to `stands_out`, as bright as the name.
#[allow(clippy::too_many_arguments)]
fn paint_model_chip(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, (name, effort): (&str, Option<&str>), who: Option<Who<'_>>, held: bool, locked: bool, lit: bool, stands_out: bool) {
    let c = &t.chrome;
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    // As wide as the chip's width counts them, so that a name that fits is
    // not cut; each drawn a pixel wider, so that no letter is.
    let wide = |style: Style, words: &str| px(text::wide(style, words));
    p.fill(r, 8., if lit && !locked || stands_out { tint(c.label, 0x1c) } else { c.tile });
    let mut x = r.x + px(8.);
    if let Some(who) = who {
        let side = px(16.);
        crate::app::marks::tile(p, Rect { x, y: r.y + (r.height - side) / 2, width: side, height: side }, Some(who.agent), t);
        x += side + px(7.);
    }
    let account = who.filter(|who| held && !who.account.is_empty()).map(|who| who.account);
    let left = who.filter(|_| held).and_then(|who| who.left);
    // What follows the name, so that what is cut is the name.
    let after = effort.map_or(0, |e| px(7.) + wide(Style::Quiet, e))
        + if account.is_some() { px(7.) + wide(Style::Quiet, "·") } else { 0 }
        + account.map_or(0, |a| px(7.) + wide(Style::Quiet, a))
        + if low(left) { px(7. + 7.) } else { 0 }
        + if locked { 0 } else { px(7. + 10.) };
    let name_w = wide(Style::Quiet, name).min(r.x + r.width - px(8.) - after - x).max(px(10.));
    p.text(Rect { x, width: name_w + 1, ..r }, name, Style::Quiet, Align::Start, if locked { c.secondary } else { c.label });
    x += name_w;
    let word = |p: &mut Paint<'_, '_>, words: &str, ink: [u8; 3], x: &mut i32| {
        *x += px(7.);
        let w = wide(Style::Quiet, words);
        p.text(Rect { x: *x, width: w + 1, ..r }, words, Style::Quiet, Align::Start, ink);
        *x += w;
    };
    if let Some(effort) = effort {
        word(p, effort, if stands_out { c.label } else { c.secondary }, &mut x);
    }
    if account.is_some() {
        word(p, "·", c.tertiary, &mut x);
    }
    if let Some(account) = account {
        word(p, account, c.secondary, &mut x);
    }
    // No ring of its own (0.30): what a plan has left is said in the
    // picker and the bar. From a fifth left down, a dot in the waiting
    // colour, whose words are under the pointer.
    if low(left) {
        x += px(7.);
        let side = px(7.);
        p.fill(Rect { x, y: r.y + (r.height - side) / 2, width: side, height: side }, 3.5, crate::app::card::tint(t.status_label("blocked"), 0xff));
        x += side;
    }
    if !locked {
        p.sized(Rect { x: x + px(7.), width: px(10.), ..r }, Icon::Down, 10., c.tertiary);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_goes_with_the_words_it_was_opened_over() {
        let facts = super::super::slash::Facts { agent: "claude", state: &J::Null };
        let files = vec!["src/render.rs".to_owned(), "README.md".to_owned()];
        let mut c = Composer::new(None);
        // Another device sends or shortens the draft while the menu is open
        // here, or writes on in it: a row is put nowhere in its words.
        for theirs in ["", "Yes", "şu işi bırak", "Look at the whole of it, please"] {
            c.set("");
            c.editor.insert("Look at @re");
            c.follow(Ok(&files), &[], &facts);
            assert!(c.row_lit() && c.searches());
            c.take(&J::obj().with("text", J::from(theirs)));
            assert!(!c.row_lit() && !c.searches());
            assert!(c.accept(false).is_none());
            assert_eq!(c.text(), theirs);
        }
        // Nor where the words were changed under it in another way.
        c.set("");
        c.editor.insert("Look at @re");
        c.follow(Ok(&files), &[], &facts);
        let menu = c.menu.clone();
        for theirs in ["", "Yes", "şu işi bırak", "Look at the whole of it, please"] {
            c.set(theirs);
            c.menu = menu.clone();
            assert!(c.accept(true).is_none());
            assert_eq!(c.text(), theirs);
        }
    }

    #[test]
    fn an_at_or_a_slash_opens_its_menu_and_a_choice_takes_its_place() {
        let state = J::obj().with("can", J::Arr(vec![J::from("compact")]));
        let facts = super::super::slash::Facts { agent: "claude", state: &state };
        let mut c = Composer::new(None);
        c.editor.insert("Look at @ren");
        let files = vec!["src/render.rs".to_owned(), "tests/render_test.rs".to_owned(), "README.md".to_owned()];
        c.follow(Ok(&files), &[], &facts);
        let menu = c.menu.clone().unwrap();
        assert_eq!(menu.naming, Naming::File);
        assert_eq!(names(&c), ["render.rs", "render_test.rs"]);
        assert_eq!(c.accept(false).map(|row| row.does), Some(Does::Write));
        assert_eq!(c.text(), "Look at @src/render.rs ");
        // One Undo gives back what was written for it.
        c.editor.undo(false);
        assert_eq!(c.text(), "Look at @ren");
        // A command is one only at the start.
        c.set("not /com");
        c.follow(Err(Names::Coming), &[], &facts);
        assert!(c.menu.is_none());
        // Moonship's /compact, where the chat can, once: the agent's own of
        // that name is not listed again. One that takes words after it is
        // put with a space; one that takes none, as it is, to run.
        c.set("/re");
        c.commands = Some(vec![told("/compact", "Keep a summary", "", ""), told("/review", "Review", "pull request", "")]);
        c.follow(Err(Names::Coming), &[], &facts);
        assert_eq!(names(&c), ["/resume", "/review"]);
        assert_eq!(c.menu.as_ref().unwrap().items.iter().map(|row| row.hint.as_str()).collect::<Vec<_>>(), ["", "pull request"]);
        c.set("/rev");
        c.follow(Err(Names::Coming), &[], &facts);
        assert_eq!(c.accept(false).map(|row| row.does), Some(Does::Write));
        assert_eq!(c.text(), "/review ");
        c.set("/com");
        c.follow(Err(Names::Coming), &[], &facts);
        assert_eq!(names(&c)[0], "/compact");
        assert_eq!(c.menu.as_ref().unwrap().items[0].aside, "Sum the conversation up to free its room");
        assert_eq!(c.accept(false).map(|row| row.does), Some(Does::Send));
        assert_eq!(c.text(), "/compact");
    }

    /// Code has signs of its own: "@media", a decorator and a comment name no
    /// file and no command, and the Return after one is a line of code. Under
    /// the block they name again.
    #[test]
    fn an_at_in_a_block_of_code_names_nothing() {
        let state = J::parse(r#"{"can":["compact","clear"]}"#).unwrap();
        let facts = super::super::slash::Facts { agent: "claude", state: &state };
        let files = vec!["src/media.css".to_owned(), "src/app.py".to_owned()];
        let mut c = Composer::new(None);
        let mut offers = |text: &str| {
            c.set(text);
            c.follow(Ok(&files), &[], &facts);
            names(&c)
        };
        assert_eq!(offers("Look at @me"), ["media.css"]);
        for code in ["```css\n@me", "```\n@app", "```\n@", "~~~py\ndef go():\n    @app"] {
            assert_eq!(offers(code), Vec::<String>::new(), "{code}");
        }
        assert_eq!(offers("```css\n@media print\n```\n@me"), ["media.css"]);
    }

    fn told(name: &str, about: &str, hint: &str, from: &str) -> Told {
        Told { name: name.into(), about: about.into(), hint: hint.into(), short: String::new(), from: from.into(), file: None }
    }

    /// What the menu offers, by the names of its rows.
    fn names(c: &Composer) -> Vec<String> {
        c.menu.as_ref().map_or(vec![], |menu| menu.items.iter().map(|row| row.name.clone()).collect())
    }

    /// Within a message a "/" names what the agent was given by files, and
    /// what of Moonship's is done at once and takes its word away. A path is
    /// no name, nor is anything in a line to run or in a block of code.
    #[test]
    fn a_slash_within_a_message_names_a_skill_or_does_what_leaves_the_message_as_it_is() {
        let state = J::parse(r#"{"can":["compact","clear"],"options":[{"id":"model","value":"opus"},{"id":"mode","value":"default","choices":[{"id":"default"},{"id":"plan"}]}]}"#).unwrap();
        let facts = super::super::slash::Facts { agent: "claude", state: &state };
        let mut c = Composer::new(None);
        c.commands = Some(vec![told("/clear-cache", "", "", "agent"), told("/release-notes", "", "version", "project"), told("/tidy", "", "", "you"), told("/lab:run", "", "", "plugin lab")]);
        let mut offers = |text: &str| {
            c.set(text);
            c.follow(Err(Names::Coming), &[], &facts);
            names(&c)
        };
        assert_eq!(offers("Then /"), ["/release-notes", "/tidy", "/lab:run", "/plan", "/model"]);
        assert_eq!(offers("Then\n/no"), ["/release-notes"]);
        assert_eq!(offers("Then /run"), ["/lab:run"]);
        for none in ["Look into /usr/bin", "Look into /tmp", "1/2", "and/or", "Then /c", "```\n /", "Then /tidy up"] {
            assert_eq!(offers(none), Vec::<String>::new(), "{none}");
        }
        // Return takes a name that is begun, and sends a whole one.
        c.set("Then /ti");
        c.follow(Err(Names::Coming), &[], &facts);
        assert!(c.row_lit());
        c.set("Then /tidy");
        c.follow(Err(Names::Coming), &[], &facts);
        assert!(!c.row_lit() && c.menu.as_ref().is_some_and(Menu::offers));
        assert_eq!(c.accept(false).map(|row| row.does), Some(Does::Write));
        assert_eq!(c.text(), "Then /tidy ");
        // One that is done takes its word along, and one of its blanks.
        c.set("Use /mod for this");
        c.editor.field.set_cursor(8, false);
        c.follow(Err(Names::Coming), &[], &facts);
        assert_eq!((names(&c), c.row_lit()), (vec!["/model".to_owned()], true));
        assert_eq!(c.accept(false).map(|row| row.does), Some(Does::Run("/model")));
        assert_eq!((c.text(), c.editor.field.cursor), ("Use for this", 3));
        // Before what goes on behind it, it is no word that is being written.
        c.set("Use /model");
        c.editor.field.set_cursor(7, false);
        c.follow(Err(Names::Coming), &[], &facts);
        assert!(c.menu.is_none());
        c.bang = true;
        c.editor.field.set_cursor(10, false);
        c.follow(Err(Names::Coming), &[], &facts);
        assert!(c.menu.is_none());
    }

    #[test]
    fn a_colon_and_a_name_bring_what_a_skill_says_into_the_field() {
        let state = J::parse(r#"{"can":[]}"#).unwrap();
        let facts = super::super::slash::Facts { agent: "claude", state: &state };
        let of = |name: &str, path: Option<&str>| super::super::slash::Told { file: path.map(str::to_owned), ..told(name, "", "", "project") };
        let mut c = Composer::new(None);
        c.commands = Some(vec![of("/tidy", Some("/p/tidy/SKILL.md")), of("/tides", None), of("/review", Some("/p/review/SKILL.md"))]);
        for (words, offers) in [(":", 2), ("Do :ti", 1), ("Do :", 2), (":)", 0), ("a:ti", 0), ("at 12:30", 0), ("::ti", 0), ("```\n:ti", 0)] {
            c.set(words);
            c.follow(Err(Names::Coming), &[], &facts);
            assert_eq!(names(&c).len(), offers, "{words}");
        }
        c.set("Do :ti");
        c.follow(Err(Names::Coming), &[], &facts);
        assert!(c.row_lit());
        assert_eq!(c.accept(false).map(|row| row.does), Some(Does::Say));
        assert_eq!(c.text(), "Do :ti");
        // It stands where its word is by then, and only once.
        c.editor.field.set_cursor(0, false);
        c.editor.insert("Then ");
        assert!(!c.says_skill("/p/other", "No") && c.says_skill("/p/tidy/SKILL.md", "Sort the list."));
        assert_eq!(c.text(), "Then Do Sort the list.");
        assert!(!c.says_skill("/p/tidy/SKILL.md", "Sort the list."));
        // A face is no name: Return sends it.
        c.set("Thanks :r");
        c.follow(Err(Names::Coming), &[], &facts);
        assert!(!c.row_lit() && c.menu.is_some());
    }

    /// Before the files are read Return is the list's, and sends no half of
    /// a name. A word whose list Esc closed stays closed as it is written
    /// on; and a folder can be gone into.
    #[test]
    fn return_waits_for_the_files_and_esc_leaves_a_word_alone() {
        let state = J::obj();
        let facts = super::super::slash::Facts { agent: "claude", state: &state };
        let files = mentions::with_folders(vec!["src/app/media.rs".to_owned(), "src/main.rs".to_owned()]);
        let offers = |c: &Composer| c.menu.as_ref().map(|menu| (menu.takes_return(), menu.items.iter().map(|item| item.name.clone()).collect::<Vec<_>>()));
        let mut c = Composer::new(None);
        c.editor.insert("Use @med");
        c.follow(Err(Names::Coming), &[], &facts);
        assert_eq!(offers(&c), Some((true, vec![])));
        c.follow(Err(Names::Failed), &[], &facts);
        assert_eq!(offers(&c), Some((false, vec![])));
        c.follow(Ok(&files), &[], &facts);
        assert_eq!(offers(&c), Some((true, vec!["media.rs".to_owned()])));
        assert!(c.shut_menu() && !c.shut_menu());
        c.editor.insert("ia");
        c.follow(Ok(&files), &[], &facts);
        assert_eq!((offers(&c), c.text()), (None, "Use @media"));
        c.editor.insert(" in @ap");
        c.follow(Ok(&files), &[], &facts);
        assert_eq!(offers(&c), Some((true, vec!["app/".to_owned(), "media.rs".to_owned()])));
        assert!(c.accept(true).is_some());
        assert_eq!(c.text(), "Use @media in @src/app/");
        c.follow(Ok(&files), &[], &facts);
        assert_eq!(offers(&c), Some((true, vec!["app/".to_owned(), "media.rs".to_owned()])));
        assert!(c.accept(false).is_some());
        assert_eq!(c.text(), "Use @media in @src/app/ ");
    }

    /// A conversation that goes on under another name takes its field with
    /// it, and never into one that has something kept of its own.
    #[test]
    fn the_field_goes_with_its_conversation_to_another_name_and_never_over_what_is_kept_there() {
        let folder = std::env::temp_dir().join(format!("ms-write-goes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let disk = |chat: &str| Some(DraftFiles::in_folder(&folder, chat));
        let kept = |chat: &str| {
            let there = Composer::with_disk(disk(chat));
            (there.text().to_owned(), there.quotes.len(), there.in_flight.len())
        };
        // One that is on its way, and has no answer yet, goes along.
        std::fs::write(disk("old").unwrap().sent(), r#"{"sent":[{"key":"k1","do":"send","draft":{"text":"on its way"}}]}"#).unwrap();
        let mut c = Composer::with_disk(disk("old"));
        c.set("half a thought");
        c.quotes.push(Quote { from: "Terminal 2".into(), text: "error: boom".into(), ..Quote::default() });
        assert_eq!(c.keep(), Kept::Yes);
        assert!(c.moves(disk("new")));
        // All of it there, and nothing here.
        assert_eq!(kept("new"), ("half a thought".into(), 1, 1));
        assert_eq!(kept("old"), (String::new(), 0, 0));
        // What is written on is kept there.
        c.set("half a thought, and more");
        assert_eq!(c.keep(), Kept::Yes);
        assert_eq!(kept("new").0, "half a thought, and more");
        // Another one has words of its own: each stays where it is.
        let mut other = Composer::with_disk(disk("other"));
        other.set("its own");
        assert_eq!(other.keep(), Kept::Yes);
        assert!(!c.moves(disk("other")));
        assert_eq!((kept("other").0.as_str(), kept("new").0.as_str()), ("its own", "half a thought, and more"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A window that ends while it writes a draft leaves half of it in a file
    /// beside it: that goes with the words, once they are sent or cleared.
    #[test]
    fn what_a_window_left_half_written_goes_with_the_words_of_its_field() {
        let folder = std::env::temp_dir().join(format!("ms-half-written-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let field = || Composer::kept_in(&folder, "c0ffee");
        let mut c = field();
        c.set("private words");
        assert_eq!(c.keep(), Kept::Yes);
        // Ended while it wrote the draft again.
        std::fs::write(folder.join("c0ffee.partial"), "private wo").unwrap();
        let mut c = field();
        assert_eq!(c.text(), "private words");
        c.clear();
        assert_eq!(c.keep(), Kept::Yes);
        let left: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().map(|entry| entry.file_name()).collect();
        let _ = std::fs::remove_dir_all(&folder);
        assert!(left.is_empty(), "{left:?}");
    }

    /// As 0.25 to 0.28 kept a draft, and as it is where the disk took the words
    /// and not the whole.
    #[test]
    fn words_alone_that_could_not_be_read_are_kept_by_another_name_too() {
        let folder = std::env::temp_dir().join(format!("ms-words-alone-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (words, aside) = (folder.join("ab12.txt"), folder.join("ab12.txt.aside-1"));
        let odd = b"Fix the scroll of the list, and then \xc5";
        std::fs::write(&words, odd).unwrap();
        let mut composer = Composer::kept_in(&folder, "ab12");
        assert!(composer.empty());
        composer.set("Something else");
        assert_eq!(composer.keep(), Kept::Yes);
        assert_eq!(std::fs::read(&aside).unwrap_or_default(), odd);
        assert!(composer.warning.as_ref().is_some_and(|said| said.contains("ab12.txt.aside-1")), "{:?}", composer.warning);
        assert_eq!(std::fs::read_to_string(&words).unwrap(), "Something else");
        // Nothing is no draft, and is put nowhere.
        for file in [&words, &aside, &folder.join("ab12.json")] {
            std::fs::remove_file(file).unwrap();
        }
        std::fs::write(&words, "").unwrap();
        let mut composer = Composer::kept_in(&folder, "ab12");
        composer.set("Again");
        assert_eq!((composer.keep(), aside.exists(), composer.warning), (Kept::Yes, false, None));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Nothing that is typed takes the place of what could not be read, by a
    /// loss of power or for a moment: that is there by another name, once.
    #[test]
    fn a_draft_that_could_not_be_read_is_kept_by_another_name_once_something_is_typed() {
        let folder = std::env::temp_dir().join(format!("ms-write-unread-draft-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let (path, half) = (folder.join("c0ffee.json"), r#"{"text":"a long thought that took an ho"#);
        std::fs::write(&path, half).unwrap();
        let mut c = Composer::kept_in(&folder, "c0ffee");
        assert_eq!((c.text().to_owned(), c.keep(), c.warning.is_none()), (String::new(), Kept::Yes, true));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), half);
        for words in ["n", "new", ""] {
            c.set(words);
            assert_eq!(c.keep(), Kept::Yes);
            assert_eq!(Composer::kept_in(&folder, "c0ffee").text(), words);
        }
        let mut left: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().map(|entry| entry.path()).collect();
        assert_eq!((left.len(), std::fs::read_to_string(&left[0]).unwrap().as_str()), (1, half), "{left:?}");
        assert_eq!(c.warning, Some(format!("What stood here before could not be read. It is kept in {}.", crate::projects::tools::tilde(&left.remove(0)))));
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A disk nearly full takes the small file of words and refuses the
    /// draft beside it: the next open shows the newer words, and says the
    /// draft could not be kept on this computer's disk.
    #[test]
    fn words_whose_draft_the_disk_refused_come_up_newest_with_the_line_about_the_disk() {
        let folder = std::env::temp_dir().join(format!("ms-write-nearly-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let disk = || DraftFiles::in_folder(&folder, "c0ffee");
        let mut c = Composer::with_disk(Some(disk()));
        c.set("first words");
        c.quotes.push(Quote { from: "Terminal 2".into(), text: "error: boom".into(), ..Quote::default() });
        assert_eq!(c.keep(), Kept::Yes);
        // The draft alone cannot be written: its folder is a file.
        std::fs::write(folder.join("full"), "").unwrap();
        c.disk.as_mut().unwrap().whole = folder.join("full/c0ffee.json");
        c.set("newer words");
        assert_eq!(c.keep(), Kept::Failed);
        let again = Composer::with_disk(Some(disk()));
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(again.text(), "newer words");
        assert!(again.warning.as_deref().is_some_and(|w| w.contains("could not be kept on this computer's disk")), "{:?}", again.warning);
    }

    #[test]
    fn a_draft_with_quotes_and_files_comes_back_whole_and_a_message_quotes_first() {
        let mut c = Composer::new(None);
        c.set("Why does this fail?");
        c.quotes.push(Quote { from: "Terminal 2".into(), text: "error: boom".into(), code: Some(String::new()), ..Quote::default() });
        let draft = c.draft();
        let mut back = Composer::new(None);
        back.take(&draft);
        assert_eq!(back.text(), "Why does this fail?");
        assert_eq!(back.quotes.len(), 1);
        assert_eq!(back.message(), "> **Terminal 2**\n> ```\n> error: boom\n> ```\n\nWhy does this fail?");
        // What is shared with other clients has no file of this computer.
        assert!(back.shared().get("files").is_none());
        back.clear();
        assert!(back.empty() && back.quotes.is_empty());
    }

    /// A file of this computer a draft kept is of it until it is on its way
    /// again too: the draft is not empty with nothing else in it, and is kept,
    /// put aside and handed on with it.
    #[test]
    fn a_kept_file_is_of_its_draft_before_it_is_on_its_way_again() {
        let local = J::obj().with("local", "/w/notes.txt").with("name", "notes.txt").with("type", "text/plain").with("bytes", 13u64);
        let there = J::obj().with("path", "/up/shot.png").with("name", "shot.png").with("type", "image/png").with("bytes", 9u64);
        let kept = J::obj().with("text", "").with("files", J::Arr(vec![there.clone(), local.clone()]));
        let mut c = Composer::new(None);
        c.take(&J::obj().with("text", "").with("files", J::Arr(vec![local.clone()])));
        assert!(!c.empty() && c.files.is_empty());
        c.take(&kept);
        assert_eq!((c.count(), c.draft().text()), (2, kept.text()));
        // Only what is on the chat's computer is told to others.
        assert_eq!(c.shared().text(), J::obj().with("text", "").with("files", J::Arr(vec![there.clone()])).text());
        c.add(&J::obj().with("text", "Look").with("files", J::Arr(vec![local.clone()])));
        assert_eq!(c.draft().text(), J::obj().with("text", "Look").with("files", J::Arr(vec![there, local.clone(), local])).text());
        c.clear();
        assert!(c.empty() && c.count() == 0);
    }

    #[test]
    fn the_models_chip_ends_after_its_arrow_with_an_account_or_none_and_with_little_left_or_much() {
        let options = J::obj().with("options", J::Arr(vec![J::obj().with("id", "model").with("shown", "Claude Code")]));
        let c = Composer::new(None);
        // The words drawn in the model's chip, and how far it goes on after
        // its arrow, in pixels.
        let chip = |account: &str, left: f32| {
            let mut marks = Vec::new();
            let mut p = Paint { marks: &mut marks, scale: 2. };
            let who = Who { agent: crate::agents::Agent::Claude, account, left: Some((left, crate::app::marks::Tone::Plain)) };
            let shown = Shown { thumbs: vec![], fresh: true, can_send: false, stop: false, stops: None, ways: None, cold: None, field: None, options: &options, full: None, placeholder: "", who: Some(who), level: None, over: 0. };
            let column = Rect { x: 0, y: 0, width: 1280, height: 1000 };
            let (_, hits, _) = c.paint(&mut p, &crate::app::theme::DARK, column, 1000, &shown, None, false, 0);
            let r = hits.iter().find(|(press, _)| *press == Press::Model).unwrap().1;
            let inside = |x: i32| x >= r.x && x < r.x + r.width;
            let words: Vec<String> = marks.iter().filter_map(|m| if let Mark::Label { text, x, .. } = m { inside(*x).then(|| text.to_string()) } else { None }).collect();
            let arrow = marks.iter().filter_map(|m| if let Mark::Icon { icon: Icon::Down, x, side, .. } = m { inside(*x).then(|| x + i32::from(*side)) } else { None }).next_back().unwrap();
            (words, r.x + r.width - arrow)
        };
        // Nothing is kept free after the arrow but the chip's own edge.
        for left in [40., 12.] {
            let (words, after) = chip("Work", left);
            assert_eq!(words, ["Claude Code", "·", "Work"]);
            assert!((16..=24).contains(&after), "{after} at {left}");
            let (words, after) = chip("", left);
            assert_eq!(words, ["Claude Code"]);
            assert!((16..=24).contains(&after), "{after} at {left}");
        }
    }

    /// In the upper half of a split the first two of ten commands were out
    /// of the window, the chosen one with them, and Return ran it.
    #[test]
    fn the_menu_stays_in_its_pane_with_the_chosen_row_in_sight() {
        let state = J::obj();
        let facts = super::super::slash::Facts { agent: "none", state: &state };
        let mut c = Composer::new(None);
        c.commands = Some((0..10).map(|n| told(&format!("/do-{n}"), "About it", "words", "")).collect());
        c.set("/do-");
        c.follow(Err(Names::Coming), &[], &facts);
        assert_eq!(c.menu.as_ref().unwrap().items.len(), 10);
        // Which rows are in sight, each with how high it is, under a Pane's
        // top at `roof`, at a scale of 2.
        let rows = |c: &mut Composer, roof: i32| {
            let (r, rows) = c.paint_menu(&mut Paint { marks: &mut Vec::new(), scale: 2. }, &crate::app::theme::DARK, Rect { x: 40, y: 0, width: 1200, height: 800 }, 700, roof, None).unwrap();
            assert!(r.y >= roof && r.y + r.height == 684, "{r:?} under {roof}");
            assert!(rows.iter().all(|(_, row)| row.y >= r.y && row.y + row.height <= r.y + r.height), "{rows:?} in {r:?}");
            rows.into_iter().map(|(press, row)| if let Press::Menu(n) = press { (n, row.height) } else { unreachable!("{press:?}") }).collect::<Vec<_>>()
        };
        let whole = (0..10).map(|n| (n, 60)).collect::<Vec<_>>();
        assert_eq!(rows(&mut c, 20), whole);
        assert_eq!(c.scroll_menu(100., 600., -24.), None, "nothing to scroll");
        // Half a row says that there are more.
        let first = [(0, 60), (1, 60), (2, 60), (3, 60), (4, 60), (5, 28)];
        assert_eq!(rows(&mut c, 300), first);
        // Down to one that is out of sight, and to the last.
        c.menu.as_mut().unwrap().chosen = 6;
        assert_eq!(rows(&mut c, 300).last_chunk(), Some(&[(6, 60), (7, 28)]));
        c.menu.as_mut().unwrap().chosen = 9;
        assert_eq!(rows(&mut c, 300).last_chunk(), Some(&[(8, 60), (9, 60)]));
        // The wheel over it, and only there; the names read anew leave it.
        assert_eq!((c.scroll_menu(100., 200., 24.), c.scroll_menu(100., 600., 24.)), (None, Some(true)));
        assert_eq!(c.scroll_menu(100., 600., 1000.), Some(true));
        c.follow(Err(Names::Coming), &[], &facts);
        assert_eq!((rows(&mut c, 300).as_slice(), c.menu.as_ref().unwrap().chosen), (&first[..], 9));
        assert_eq!(c.scroll_menu(100., 600., 24.), Some(false));
        // Other words begin at the first row again.
        c.set("/do");
        c.follow(Err(Names::Coming), &[], &facts);
        assert_eq!((rows(&mut c, 300).as_slice(), c.menu.as_ref().unwrap().chosen), (&first[..], 0));
        // The row under the pointer is lit too, and stays another's choice.
        let mut lit = |hover: Option<Press>| {
            let mut marks = Vec::new();
            c.paint_menu(&mut Paint { marks: &mut marks, scale: 2. }, &crate::app::theme::DARK, Rect { x: 40, y: 0, width: 1200, height: 800 }, 700, 20, hover.as_ref()).unwrap();
            (marks.iter().filter(|mark| matches!(mark, Mark::Rect { height: 60, .. })).count(), c.menu.as_ref().unwrap().chosen)
        };
        assert_eq!([lit(None), lit(Some(Press::Menu(0))), lit(Some(Press::Menu(3))), lit(Some(Press::Field))], [(1, 0), (1, 0), (2, 0), (1, 0)]);
    }

    /// However many fit, all are there: ten in sight and half of the next,
    /// and the others as one scrolls. Under them stands all that the lit one
    /// says of itself, in as much room for each, and its file opens there.
    #[test]
    fn every_command_that_fits_is_listed_and_the_lit_one_says_all_it_does_under_them() {
        let state = J::obj();
        let facts = super::super::slash::Facts { agent: "none", state: &state };
        let mut c = Composer::new(None);
        let long = "Reads what changed since the last release, asks for what it cannot tell from that, and writes the notes for it as they stand in the changelog, in the words of its people and not of its code.";
        let mut list: Vec<Told> = (0..40).map(|n| told(&format!("/do-{n}"), "About it", "", "you")).collect();
        list[1] = Told { file: Some("/home/ada/.claude/skills/do-1/SKILL.md".into()), ..told("/do-1", long, "", "you") };
        c.commands = Some(list);
        c.set("/do-");
        c.follow(Err(Names::Coming), &[], &facts);
        assert_eq!(c.menu.as_ref().unwrap().items.len(), 40);
        let column = Rect { x: 40, y: 0, width: 1400, height: 1600 };
        let drawn = |c: &mut Composer, roof: i32| {
            let mut marks = Vec::new();
            let (r, hits) = c.paint_menu(&mut Paint { marks: &mut marks, scale: 2. }, &crate::app::theme::DARK, column, 1500, roof, None).unwrap();
            assert!(r.y >= roof && r.y + r.height == 1484, "{r:?}");
            let said = hits.iter().find(|(press, _)| *press == Press::Said).map(|(_, r)| *r);
            // What is drawn after the rows, which stay within their part.
            let after = marks.iter().rposition(|mark| matches!(mark, Mark::Clip(_))).unwrap();
            let words: Vec<String> = marks[after..].iter().filter_map(|mark| if let Mark::Label { text, y, .. } = mark { said.is_some_and(|r| *y >= r.y).then(|| text.to_string()) } else { None }).collect();
            let opens = marks.iter().any(|mark| matches!(mark, Mark::Icon { icon: Icon::OpenOut, .. }));
            (r, hits.iter().filter(|(press, _)| matches!(press, Press::Menu(_))).count(), words.join(" "), opens)
        };
        let (first, rows, words, opens) = drawn(&mut c, 20);
        assert_eq!((rows, words.as_str(), opens), (11, "About it", false));
        c.menu.as_mut().unwrap().chosen = 1;
        let (second, _, words, opens) = drawn(&mut c, 20);
        assert_eq!((second, words.as_str(), opens), (first, long, true));
        // The last is come to by going up from the first.
        c.menu.as_mut().unwrap().chosen = 39;
        assert_eq!(drawn(&mut c, 20).0, first);
        assert_eq!(c.scroll_menu(100., f64::from(first.y + 20), 24.), Some(true));
        // In a low Pane the rows go first.
        c.menu.as_mut().unwrap().chosen = 0;
        let (low, rows, words, _) = drawn(&mut c, 1200);
        assert_eq!((rows, words.as_str()), (5, ""), "{low:?}");
    }

    /// 0.25.0 kept them as plain words, 0.29.0 with what goes with them.
    #[test]
    fn the_words_of_a_chat_that_0_25_or_0_29_kept_are_there_again() {
        let folder = std::env::temp_dir().join(format!("moonship-words-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let words = "first line\nsecond line";
        std::fs::write(folder.join("abc.txt"), words).unwrap();
        assert_eq!(Composer::kept_in(&folder, "abc").text(), words);
        std::fs::write(folder.join("abc.json"), r#"{"text":"first line\nsecond line","words":true}"#).unwrap();
        assert_eq!(Composer::kept_in(&folder, "abc").text(), words);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_narrow_chat_folds_its_chips_into_plus() {
        let options = J::obj().with("options", J::Arr(vec![J::obj().with("id", "model").with("shown", "Claude Code")]));
        // Where the parts of a dock are in a column `width` pixels wide, at
        // a scale of 2.
        let dock = |width: i32| {
            let mut marks = Vec::new();
            let mut p = Paint { marks: &mut marks, scale: 2. };
            let who = Who { agent: crate::agents::Agent::Claude, account: "", left: None };
            let shown = Shown { thumbs: vec![], fresh: true, can_send: false, stop: false, stops: None, ways: None, cold: None, field: None, options: &options, full: None, placeholder: "", who: Some(who), level: None, over: 0. };
            Composer::new(None).paint(&mut p, &crate::app::theme::DARK, Rect { x: 0, y: 0, width, height: 1000 }, 1000, &shown, None, false, 0).0
        };
        // Its model's chip stands where there is room and folds into "+"
        // where there is none.
        let (wide, narrow) = (dock(1280), dock(360));
        assert!(!wide.folded && wide.model.width > 0, "{wide:?}");
        assert!(narrow.folded && (narrow.model.x, narrow.model.width) == (narrow.mode.x, narrow.mode.width), "{narrow:?}");
    }
}
