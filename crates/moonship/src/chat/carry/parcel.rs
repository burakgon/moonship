//! All of a conversation of Claude Code's in one file (0.52), on its way to
//! another computer: its record, what lies beside that, the files as they were,
//! its tasks, its plan and the pages it drew. No login and no setting is in it,
//! and none of it says where on this computer it lay.
//!
//! The file is packed by `gzip`, which every computer has. In it each file has
//! a line that says its name and how long it is, and then its bytes; the last
//! line says how many there were. A name begins with one of six words, and
//! what is unpacked lies as Claude Code has it, in a folder of its own: from
//! there it is copied as one of this computer's ([`super::claude::copy`]).
use super::claude::{Lies, plan};
use crate::chat::js::J;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where in a parcel the record is, the folders beside it as
/// [`Lies::beside`] has them, the plan and the pages.
const RECORD: &str = "record";
const BESIDE: [&str; 3] = ["beside", "files", "tasks"];
const PLAN: &str = "plan";
const PAGES: &str = "pages";
/// How much one is unpacked at most, and how many files it has.
const MOST: u64 = 8 << 30;
const FILES: usize = 200_000;
/// The longest line before a file.
const LINE: u64 = 16 << 10;

/// Packs the conversation `from` into the new file `into`, with the pages that
/// are in the folders `pages`. What it is of is only read.
pub fn pack(from: &Lies, pages: &[PathBuf], into: &Path) -> io::Result<()> {
    let file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(into)?;
    let mut gzip = Command::new("gzip").args(["-c", "-3"]).stdin(Stdio::piped()).stdout(file).stderr(Stdio::null()).spawn()?;
    let to = gzip.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let put = fill(BufWriter::with_capacity(1 << 20, to), from, pages);
    let ended = gzip.wait()?;
    put?;
    if ended.success() { Ok(()) } else { Err(io::Error::other("gzip did not pack it")) }
}

/// Writes all of it `to` there, which is shut with this.
fn fill(to: impl Write, from: &Lies, pages: &[PathBuf]) -> io::Result<()> {
    let mut parcel = Parcel { to, names: Default::default() };
    parcel.put(&from.record(), RECORD.to_owned())?;
    for (folder, name) in from.beside().iter().zip(BESIDE) {
        parcel.all(folder, name)?;
    }
    if let Some((plan, name)) = plan(from).and_then(|plan| Some((plan.clone(), plan.file_name()?.to_str()?.to_owned()))) {
        parcel.put(&plan, format!("{PLAN}/{name}"))?;
    }
    for folder in pages {
        parcel.all(folder, PAGES)?;
    }
    let count = parcel.names.len();
    parcel.to.write_all(format!("{}\n", J::obj().with("end", count).text()).as_bytes())?;
    parcel.to.flush()
}

struct Parcel<W> {
    to: W,
    names: std::collections::HashSet<String>,
}

impl<W: Write> Parcel<W> {
    /// The file at `path` under `name`, as long as it is now: one that is
    /// written to meanwhile has what it had. The first of a name counts.
    fn put(&mut self, path: &Path, name: String) -> io::Result<()> {
        if self.names.contains(&name) {
            return Ok(());
        }
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        self.to.write_all(format!("{}\n", J::obj().with("path", name.as_str()).with("size", size).text()).as_bytes())?;
        if io::copy(&mut file.take(size), &mut self.to)? != size {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "a file became shorter meanwhile"));
        }
        self.names.insert(name);
        Ok(())
    }

    /// All files in `folder`, under `name`; nothing where it is not there. A
    /// link, and a name that is no text, stay.
    fn all(&mut self, folder: &Path, name: &str) -> io::Result<()> {
        let Ok(files) = std::fs::read_dir(folder) else { return Ok(()) };
        for one in files {
            let one = one?;
            let Some(name) = one.file_name().to_str().map(|its| format!("{name}/{its}")).filter(|name| told(name).is_some()) else { continue };
            let kind = one.file_type()?;
            if kind.is_dir() {
                self.all(&one.path(), &name)?;
            } else if kind.is_file() {
                self.put(&one.path(), name)?;
            }
        }
        Ok(())
    }
}

/// The parts of a name in a parcel, where it leads nowhere else.
fn told(name: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = name.split('/').collect();
    let plain = |part: &&str| !part.is_empty() && !matches!(*part, "." | "..") && part.len() <= 255 && !part.chars().any(char::is_control);
    (parts.len() <= 32 && parts.iter().all(plain)).then_some(parts)
}

/// A conversation out of a parcel, which lies in a folder of its own.
#[derive(Debug)]
pub struct Unpacked {
    pub lies: Lies,
    /// The folder with its pages, where it has some.
    pub pages: Option<PathBuf>,
}

/// Unpacks `file` into the new folder `folder`. Whole or not at all: where any
/// of it is missing or leads elsewhere, that folder is gone again.
pub fn unpack(file: &Path, folder: &Path) -> io::Result<Unpacked> {
    DirBuilder::new().mode(0o700).create(folder)?;
    let unpacked = take(file, folder);
    if unpacked.is_err() {
        let _ = std::fs::remove_dir_all(folder);
    }
    unpacked
}

fn take(file: &Path, folder: &Path) -> io::Result<Unpacked> {
    let mut gzip = Command::new("gzip").arg("-dc").stdin(File::open(file)?).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let from = gzip.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let taken = empty(BufReader::with_capacity(1 << 20, from), folder);
    // One that is given up is not read to its end.
    if taken.is_err() {
        let _ = gzip.kill();
    }
    let ended = gzip.wait()?;
    let unpacked = taken?;
    if ended.success() { Ok(unpacked) } else { Err(io::Error::new(io::ErrorKind::UnexpectedEof, "it is not whole")) }
}

fn empty(mut from: impl BufRead, folder: &Path) -> io::Result<Unpacked> {
    let bad = |why: &'static str| io::Error::new(io::ErrorKind::InvalidData, why);
    let lies = Lies { home: folder.to_owned(), place: "-".into(), id: "00000000-0000-4000-8000-000000000000".into() };
    let pages = folder.join(PAGES);
    let (mut count, mut whole) = (0, 0);
    loop {
        let mut line = String::new();
        from.by_ref().take(LINE).read_line(&mut line)?;
        let said = J::parse(line.trim_end()).ok_or_else(|| bad("it is not whole"))?;
        if let Some(end) = said.num("end") {
            let shut = from.fill_buf()?.is_empty();
            let all = end as usize == count && shut && lies.record().is_file();
            return if all { Ok(Unpacked { pages: Some(pages).filter(|pages| pages.is_dir()), lies }) } else { Err(bad("it is not whole")) };
        }
        let (name, size) = said.str("path").zip(said.num("size")).ok_or_else(|| bad("it is not whole"))?;
        let parts = told(name).ok_or_else(|| bad("a name in it leads elsewhere"))?;
        let beside = |word: &str| BESIDE.iter().position(|one| *one == word).map(|at| lies.beside()[at].clone());
        let at = match parts.as_slice() {
            [RECORD] => lies.record(),
            [PLAN, name] => name.strip_suffix(".md").map(|slug| lies.plan(slug)).ok_or_else(|| bad("a name in it leads elsewhere"))?,
            [PAGES, below @ ..] if !below.is_empty() => pages.join(below.join("/")),
            [word, below @ ..] if !below.is_empty() => beside(word).map(|folder| folder.join(below.join("/"))).ok_or_else(|| bad("a name in it leads elsewhere"))?,
            _ => return Err(bad("a name in it leads elsewhere")),
        };
        (count, whole) = (count + 1, whole + size as u64);
        if count > FILES || whole > MOST {
            return Err(bad("it is too large"));
        }
        DirBuilder::new().recursive(true).mode(0o700).create(at.parent().unwrap_or(folder))?;
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(at)?;
        if io::copy(&mut from.by_ref().take(size as u64), &mut file)? != size as u64 {
            return Err(bad("it is not whole"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "ff23b1e0-d7dd-4d69-8522-9e47431abb38";

    struct Lab(PathBuf);

    impl Lab {
        fn new(name: &str) -> Lab {
            let folder = std::env::temp_dir().join(format!("moonship-parcel-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Lab(folder)
        }

        fn put(&self, path: &str, bytes: &[u8]) {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }

        /// A parcel with just these lines and bytes in it.
        fn parcel(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let plain = self.0.join(name);
            std::fs::write(&plain, bytes).unwrap();
            let packed = plain.with_extension("gz");
            let to = File::create(&packed).unwrap();
            assert!(Command::new("gzip").arg("-c").arg(&plain).stdout(to).status().unwrap().success());
            packed
        }
    }

    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// All that is its own is there to the byte, and nothing else of that
    /// computer's.
    #[test]
    fn a_whole_conversation_is_in_one_file_and_out_of_it_again_as_it_was() {
        let lab = Lab::new("whole");
        let record = format!("{{\"type\":\"user\",\"sessionId\":\"{ID}\",\"slug\":\"calm-otter\"}}\n{{\"type\":\"assistant\"}}\n");
        let picture: Vec<u8> = (0..70_000u32).map(|n| (n * 7) as u8).collect();
        lab.put(&format!("home/projects/-dev-orbit/{ID}.jsonl"), record.as_bytes());
        lab.put(&format!("home/projects/-dev-orbit/{ID}/subagents/agent-a1.jsonl"), b"{}\n");
        lab.put(&format!("home/projects/-dev-orbit/{ID}/tool-results/b 1.txt"), &picture);
        lab.put(&format!("home/file-history/{ID}/ab@v1"), b"");
        lab.put(&format!("home/tasks/{ID}/1.json"), b"{}");
        lab.put("home/plans/calm-otter.md", b"# The plan");
        lab.put("home/plans/other.md", b"# Another");
        lab.put("home/.credentials.json", b"secret");
        lab.put("pages/latency-7c1e.html", b"<p>new</p>");
        lab.put("before/latency-7c1e.html", b"<p>old</p>");
        lab.put("before/first.html", b"<p>first</p>");
        std::os::unix::fs::symlink(lab.0.join("home/.credentials.json"), lab.0.join(format!("home/tasks/{ID}/link"))).unwrap();
        let from = Lies { home: lab.0.join("home"), place: "-dev-orbit".into(), id: ID.into() };
        let (parcel, there) = (lab.0.join("talk"), lab.0.join("there"));
        pack(&from, &[lab.0.join("pages"), lab.0.join("before"), lab.0.join("none")], &parcel).unwrap();
        assert!(pack(&from, &[], &parcel).is_err(), "nothing is written over");
        let Unpacked { lies, pages } = unpack(&parcel, &there).unwrap();
        let read = |path: PathBuf| std::fs::read(path).unwrap();
        assert_eq!(read(lies.record()), record.as_bytes());
        let [beside, files, tasks] = lies.beside();
        assert_eq!((read(beside.join("subagents/agent-a1.jsonl")), read(beside.join("tool-results/b 1.txt"))), (b"{}\n".to_vec(), picture));
        assert_eq!((read(files.join("ab@v1")), read(tasks.join("1.json")), tasks.join("link").symlink_metadata().is_err()), (Vec::new(), b"{}".to_vec(), true));
        assert_eq!(std::fs::read_dir(there.join("plans")).unwrap().count(), 1);
        assert_eq!(read(lies.plan("calm-otter")), b"# The plan");
        let pages = pages.unwrap();
        assert_eq!((read(pages.join("latency-7c1e.html")), read(pages.join("first.html"))), (b"<p>new</p>".to_vec(), b"<p>first</p>".to_vec()));
        assert!(!there.join(".credentials.json").exists());
    }

    /// Nothing is unpacked anywhere but in its own folder, and of what is not
    /// whole nothing is left.
    #[test]
    fn what_leads_elsewhere_or_is_not_whole_is_not_unpacked() {
        let lab = Lab::new("not");
        let there = lab.0.join("there");
        let root = format!("{{\"path\":\"{}\",\"size\":1}}\nx{{\"end\":1}}\n", lab.0.join("x").display());
        for (name, lines) in [
            ("up", "{\"path\":\"record\",\"size\":2}\n{}{\"path\":\"tasks/../../x\",\"size\":1}\nx{\"end\":2}\n"),
            ("root", root.as_str()),
            ("other", "{\"path\":\"settings/x\",\"size\":1}\nx{\"end\":1}\n"),
            ("twice", "{\"path\":\"record\",\"size\":2}\n{}{\"path\":\"record\",\"size\":2}\n{}{\"end\":2}\n"),
            ("short", "{\"path\":\"record\",\"size\":20}\n{}"),
            ("no-end", "{\"path\":\"record\",\"size\":2}\n{}"),
            ("count", "{\"path\":\"record\",\"size\":2}\n{}{\"end\":2}\n"),
            ("more", "{\"path\":\"record\",\"size\":2}\n{}{\"end\":1}\nand more"),
            ("none", "{\"end\":0}\n"),
        ] {
            let parcel = lab.parcel(name, lines.as_bytes());
            assert!(unpack(&parcel, &there).is_err(), "{name}");
            assert!(!there.exists(), "{name}");
        }
        assert!(!lab.0.join("x").exists());
        // Cut off on its way.
        let whole = lab.parcel("whole", "{\"path\":\"record\",\"size\":2}\n{}{\"end\":1}\n".as_bytes());
        let bytes = std::fs::read(&whole).unwrap();
        std::fs::write(&whole, &bytes[..bytes.len() - 5]).unwrap();
        assert!(unpack(&whole, &there).is_err() && !there.exists());
        std::fs::write(&whole, bytes).unwrap();
        assert!(unpack(&whole, &there).is_ok());
    }
}
