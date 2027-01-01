//! `moonship chat show FILE`: a page that any agent wrote, wherever it lies,
//! taken over into the folder for the pages of its conversation, and the line
//! that shows it in an answer. Claude Code writes its own into that folder
//! by itself (`extensions/claude/skills/visuals`); the guide tells the others
//! of this command.
//!
//! An agent does not see its page. What will be missing in it, such as a
//! picture that is not there or a script from a place it may not load from,
//! is said with the line.
use super::super::js::J;
use super::super::{hello_as, reach};
use super::pictures::Pictures;
use super::{LONGEST, document, line, markup};
use crate::sys::document::{Sibling, read as opened_in};
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

const USAGE: &str = "usage: moonship chat show FILE|- [--title WORDS] [--json]";

const HOW: &str = r#"Shows an HTML page in your answer: a chart, a diagram, a table to sort, a mock-up
of a screen that the person can point at and press. Write the page as one file
outside the project, such as /tmp/latency.html, or give it on standard input
with -. Put the line this command prints into your answer, alone on its line and
outside any code block, list or quote, at most eight in one answer. Say in words
too what matters most in it.

  moonship chat show /tmp/latency.html --title "Latency by region"

The page is copied. To change what an answer shows, change your file, run this
again and write the new line.

What works in a page, and the colours of the person's theme:
"#;

const NOWHERE: &str = "No page can be shown here: this Terminal has no chat, and no conversation of Claude Code, Codex, Antigravity or Pi that is shown as one. Use words. If your commands run in a sandbox, this one has to run outside of it.";
const OFF: &str = "The user wants no pages in answers (Settings › Chat). Use words.";
const EARLIER: &str = "This chat was begun by a Moonship of before 0.51, which shows no pages. It takes up the new one once it has been quiet for ten minutes. Until then use words.";

/// What the skill for Claude Code says of what works in a page and of its
/// colours, which is so for every agent.
fn rules() -> &'static str {
    let skill = include_str!("../../../extensions/claude/skills/visuals/SKILL.md");
    let of = |said: &'static str| Some(&said[said.find("- Put its styles")?..said.find("## Show it")?]);
    of(skill).unwrap_or_default().trim_end()
}

/// A page as it was given.
struct Page {
    words: String,
    /// The path of its file, where it has one.
    file: Option<PathBuf>,
}

impl Page {
    fn read(name: &str) -> Result<Page, String> {
        let mut bytes = Vec::new();
        let mut take = |from: &mut dyn Read| from.take(LONGEST + 1).read_to_end(&mut bytes).map(drop).map_err(|e| format!("{name} cannot be read: {e}."));
        let file = if name == "-" {
            take(&mut std::io::stdin().lock())?;
            None
        } else {
            let path = std::path::absolute(name).map_err(|e| format!("{name} cannot be read: {e}."))?;
            // A pipe is not waited for.
            if !std::fs::metadata(&path).map_err(|e| if e.kind() == ErrorKind::NotFound { format!("There is no file {name}.") } else { format!("{name} cannot be read: {e}.") })?.is_file() {
                return Err(format!("{name} is not a file."));
            }
            take(&mut File::open(&path).map_err(|e| format!("{name} cannot be read: {e}."))?)?;
            Some(path)
        };
        let called = if file.is_some() { name } else { "The page" };
        if bytes.len() as u64 > LONGEST {
            return Err(format!("{called} is larger than 512 KB, the most a page may have. Leave out what nobody sees, and name pictures by their paths instead of writing them into it."));
        }
        let words = String::from_utf8(bytes).ok().filter(|words| !words.contains('\0')).ok_or_else(|| format!("{called} is not HTML: it is no text."))?;
        if words.trim().is_empty() {
            return Err(format!("{called} is empty."));
        }
        Ok(Page { words, file })
    }

    /// What it is called where nobody said: as it says itself, or as its file.
    fn title(&self) -> String {
        let named = || {
            let name = self.file.as_deref()?.file_stem()?.to_str()?.replace(['-', '_'], " ");
            let mut letters = name.trim().chars();
            letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>())
        };
        markup::title(&self.words).map(|title| line::title(&title)).filter(|title| !title.is_empty()).or_else(named).map_or_else(|| "Page".into(), |title| line::title(&title))
    }
}

/// A page in its conversation's folder.
#[derive(Debug)]
pub struct Taken {
    file: String,
    title: String,
    path: PathBuf,
    /// What will be missing in it.
    missing: Vec<String>,
}

impl Taken {
    pub fn json(&self) -> J {
        let missing = J::Arr(self.missing.iter().map(|said| J::from(said.as_str())).collect());
        J::obj().with("line", line::written(&self.file, &self.title)).with("file", self.file.as_str()).with("title", self.title.as_str()).with("path", self.path.to_string_lossy().into_owned()).with("missing", missing)
    }

    /// The line, and what is to be done with it. The path is said for the
    /// conversation's own sake: a copy that goes on from it finds the page by
    /// what stood here (`visuals::before`).
    fn words(&self) -> String {
        let mut words = format!("{}\n\nPut this line into your answer, alone on its line. The page is kept at {}\n", line::written(&self.file, &self.title), self.path.display());
        self.missing.iter().for_each(|said| words.extend([said, "\n"]));
        words
    }
}

/// `words` as a file's name begins: its letters and digits, and one hyphen
/// for all that stands between.
pub(super) fn stem(words: &str) -> String {
    let mut name = String::new();
    for c in words.trim().chars() {
        if c.is_alphanumeric() {
            name.push(c);
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    let name: String = name.chars().take(40).collect();
    match name.trim_end_matches('-') {
        "" => "page".into(),
        name => name.into(),
    }
}

/// Puts `bytes` into `folder` under a name that begins with `stem` and goes on
/// with what they are: the same are there once, and no other is replaced.
pub(super) fn put(folder: &File, stem: &str, kind: &str, bytes: &[u8]) -> std::io::Result<String> {
    let hash: String = crate::sys::sha256(bytes)[..8].iter().map(|b| format!("{b:02x}")).collect();
    for long in [4, 8, 16] {
        let name = format!("{stem}-{}.{kind}", &hash[..long]);
        let there = || {
            let mut held = Vec::new();
            opened_in(folder, &name)?.take(bytes.len() as u64 + 1).read_to_end(&mut held).map(|_| held == bytes)
        };
        match there() {
            Ok(true) => return Ok(name),
            Ok(false) => continue,
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            Err(_) => {}
        }
        let new = Sibling::new(folder)?;
        new.file().write_all(bytes)?;
        match new.publish(&name) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                if there()? {
                    return Ok(name);
                }
            }
            // A disk on which a file has one name alone.
            Err(_) => return new.over(&name).map(|()| name),
            Ok(()) => return Ok(name),
        }
    }
    Err(Error::from(ErrorKind::AlreadyExists))
}

/// Puts `bytes` into `folder` as `name`, which says what they are: one that is
/// there already is the same.
pub(super) fn add(folder: &File, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let new = Sibling::new(folder)?;
    new.file().write_all(bytes)?;
    new.over(name)
}

/// Takes `page` over into `folder`, with the pictures that lie beside it.
fn take(folder: &Path, page: &Page, title: Option<&str>, home: Option<&Path>) -> Result<Taken, String> {
    let title = title.map(line::title).filter(|title| !title.is_empty()).unwrap_or_else(|| page.title());
    let unkept = |e: Error| format!("The page cannot be kept in {}: {e}. If your commands run in a sandbox, this one has to run outside of it.", folder.display());
    let held = File::open(folder).map_err(unkept)?;
    // One that came without a file was written where this runs.
    let beside = page.file.as_deref().and_then(Path::parent).map(Path::to_path_buf).or_else(|| std::env::current_dir().ok());
    let pictures = Pictures::of(&page.words, beside.as_deref().unwrap_or(folder), home);
    let (words, not) = pictures.along(&page.words, |file, kind, bytes| {
        let ends = match kind.strip_prefix("image/")? {
            "jpeg" => "jpg",
            "svg+xml" => "svg",
            kind => kind,
        };
        put(&held, &stem(&file.file_stem()?.to_string_lossy()), ends, bytes).ok()
    });
    let mut missing: Vec<String> = not.into_iter().map(|(said, why)| format!("{said}: {why}.")).collect();
    missing.extend(document::kept_out(&words, pictures.any()));
    let name = page.file.as_deref().and_then(Path::file_stem).map_or_else(|| title.to_lowercase(), |name| name.to_string_lossy().into_owned());
    let file = put(&held, &stem(&name), "html", words.as_bytes()).map_err(unkept)?;
    Ok(Taken { path: folder.join(&file), file, title, missing })
}

/// Takes `page` over for the conversation that Terminal `terminal` has, whose
/// chat says where its pages lie.
fn given(terminal: u32, page: &Page, title: Option<&str>) -> Result<Taken, String> {
    if !crate::settings::current().chat_pages {
        return Err(OFF.into());
    }
    let mut chat = reach(terminal).and_then(|chat| hello_as(chat, 0, &format!("Terminal {terminal}"), true)).map_err(|_| NOWHERE)?;
    if !chat.hello.flag("visuals") {
        return Err(EARLIER.into());
    }
    let told = chat.ask(J::obj().with("do", "visual").with("folder", true))?;
    let folder = told.get("visual").and_then(|visual| visual.str("folder")).ok_or(NOWHERE)?;
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute());
    take(Path::new(folder), page, title, home.as_deref())
}

/// The page that `html` is, or that lies at `file`, for the conversation in
/// Terminal `terminal`: an MCP client's call.
pub fn shown(terminal: u32, file: Option<&str>, html: Option<&str>, title: Option<&str>) -> Result<Taken, String> {
    let page = match (file, html) {
        (Some(file), None) if file != "-" => Page::read(file)?,
        (None, Some(html)) if html.len() as u64 <= LONGEST => Page { words: html.to_owned(), file: None },
        (None, Some(_)) => return Err("The page is larger than 512 KB, the most one may have.".into()),
        _ => return Err("Give either file or html.".into()),
    };
    given(terminal, &page, title)
}

/// What stands behind `chat show`: the file, the title, and whether the answer
/// is to be JSON.
fn asked<'a>(args: &[&'a str]) -> Option<(&'a str, Option<&'a str>, bool)> {
    let (mut file, mut title, mut json) = (None, None, false);
    let mut args = args.iter();
    while let Some(&word) = args.next() {
        match word {
            "--title" if title.is_none() => title = Some(*args.next()?),
            "--json" => json = true,
            word if file.is_none() && (word == "-" || !word.starts_with('-') && !word.is_empty()) => file = Some(word),
            _ => return None,
        }
    }
    Some((file?, title, json))
}

pub fn run(args: &[&str]) -> Result<(), String> {
    if args.iter().any(|word| matches!(*word, "--help" | "-h")) {
        println!("{USAGE}\n\n{HOW}\n{}", rules());
        return Ok(());
    }
    let (file, title, json) = asked(args).ok_or_else(|| format!("{USAGE}\n\nmoonship chat show --help tells what works in a page."))?;
    if crate::bridge::selected().is_some() {
        return Err("A page is kept on the computer where the agent runs: run this without --on.".into());
    }
    let page = Page::read(file)?;
    let taken = given(crate::cli::terminal_it_needs().ok_or(NOWHERE)?, &page, title)?;
    if json { println!("{}", taken.json().text()) } else { print!("{}", taken.words()) }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A conversation's folder for its pages, and one an agent works in, both
    /// gone with the test.
    struct Lab {
        root: PathBuf,
        folder: PathBuf,
    }

    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn lab(name: &str) -> Lab {
        let root = std::env::temp_dir().join(format!("ms-visual-taken-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("state/visuals/codex-a")).unwrap();
        // Hidden, as where a program keeps what is only for a while.
        std::fs::create_dir_all(root.join(".work/shots")).unwrap();
        let root = root.canonicalize().unwrap();
        Lab { folder: root.join("state/visuals/codex-a"), root }
    }

    impl Lab {
        fn has(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.root.join(".work").join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        }

        fn takes(&self, name: &str, page: &str, title: Option<&str>) -> Taken {
            let page = Page::read(self.has(name, page.as_bytes()).to_str().unwrap()).unwrap();
            take(&self.folder, &page, title, None).unwrap()
        }

        fn files(&self) -> Vec<String> {
            let mut all: Vec<String> = std::fs::read_dir(&self.folder).unwrap().flatten().map(|entry| entry.file_name().into_string().unwrap()).collect();
            all.sort();
            all
        }
    }

    /// What a PNG says of itself first.
    fn png(high: u32) -> Vec<u8> {
        [b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice(), &3u32.to_be_bytes(), &high.to_be_bytes(), &[8, 2, 0, 0, 0]].concat()
    }

    #[test]
    fn a_page_goes_into_its_conversations_folder_with_what_lies_beside_it_and_the_same_one_once() {
        let lab = lab("over");
        lab.has("shots/a b.png", &png(2));
        let elsewhere = lab.root.join("other.png");
        std::fs::write(&elsewhere, png(3)).unwrap();
        let words = format!("<title>Latency &amp; region</title><img src='shots/a b.png'><p style=\"background:url(&quot;shots/a%20b.png&quot;)\"></p><img src=\"{}\">", elsewhere.display());
        let taken = lab.takes("Latency by region.html", &words, None);
        assert!(taken.missing.is_empty() && taken.title == "Latency & region", "{taken:?}");
        assert!(taken.file.starts_with("Latency-by-region-") && taken.path == lab.folder.join(&taken.file), "{taken:?}");
        assert_eq!(line::named(&line::written(&taken.file, &taken.title)), Some(line::Page { file: taken.file.clone(), title: taken.title.clone() }));
        // What lay beside it lies there too, and the page names it so.
        let files = lab.files();
        let picture = files.iter().find(|name| name.ends_with(".png")).unwrap();
        assert!(files.len() == 2 && picture.starts_with("a-b-"), "{files:?}");
        assert_eq!(std::fs::read(lab.folder.join(picture)).unwrap(), png(2));
        let page = std::fs::read_to_string(&taken.path).unwrap();
        assert_eq!(page, words.replace("shots/a b.png", picture).replace("shots/a%20b.png", picture));
        // There it is drawn with all three, though what it was in is hidden.
        let drawn = document::whole(&page, &Pictures::of(&page, &lab.folder, None));
        assert!(drawn.matches("data:image/png;base64,").count() == 3 && !drawn.contains("not shown"), "{drawn}");
        // Given once more it is the same; changed it is another one.
        assert_eq!(lab.takes("Latency by region.html", &words, Some("Once more")).path, taken.path);
        assert_eq!(lab.files(), files);
        assert_ne!(lab.takes("Latency by region.html", &format!("{words}<p>2"), None).path, taken.path);
        assert_eq!(std::fs::read_to_string(&taken.path).unwrap(), page);
        // Nothing half written stays there.
        assert!(lab.files().iter().all(|name| !name.starts_with('.')));
    }

    #[test]
    fn who_wrote_a_page_hears_what_will_be_missing_in_it() {
        let lab = lab("missing");
        lab.has("words.png", b"-----BEGIN PRIVATE KEY-----");
        let taken = lab.takes("a.html", "<script src='https://cdn.plot.example/plot.js'></script><link rel=stylesheet href=style.css><img src=gone.png><img src='words.png'>", None);
        let not = "is not loaded: write it into the page, or take it from one of cdn.jsdelivr.net, unpkg.com, cdnjs.cloudflare.com, esm.sh, fonts.googleapis.com, fonts.gstatic.com.";
        let said = ["gone.png: Picture not found.", "words.png: Not a picture.", &format!("https://cdn.plot.example/plot.js {not}"), &format!("style.css {not}"), "A picture of this computer is in the page, so no script runs in it and nothing is loaded from the web."];
        assert_eq!(taken.missing, said);
        assert!(taken.words().starts_with(&format!("::moonship-visual{{file=\"{}\" title=\"A\"}}\n\nPut this line", taken.file)) && taken.words().ends_with(&format!("{}\n", said.join("\n"))), "{}", taken.words());
        assert_eq!(taken.json().arr("missing").len(), 5);
        // And of one that has all it needs, nothing.
        let whole = "<link rel=stylesheet href='https://cdn.jsdelivr.net/npm/x@1/x.css'><script src=\"https://unpkg.com/x\"></script><script>draw()</script><img src='data:image/png;base64,AA=='><a href='https://orbit.example'>o</a><link rel=icon href=x.ico>";
        assert_eq!(lab.takes("b.html", whole, None).missing, <[String; 0]>::default());
    }

    #[test]
    fn what_is_no_page_is_refused_in_words() {
        let lab = lab("refused");
        let read = |path: &Path| Page::read(path.to_str().unwrap()).map(|page| page.words).unwrap_err().replace(&lab.root.display().to_string(), "");
        assert_eq!(read(&lab.root.join("a.html")), "There is no file /a.html.");
        assert_eq!(read(&lab.root.join(".work")), "/.work is not a file.");
        assert_eq!(read(&lab.has("a.html", &png(1))), "/.work/a.html is not HTML: it is no text.");
        assert_eq!(read(&lab.has("a.html", b" \n")), "/.work/a.html is empty.");
        assert!(read(&lab.has("a.html", &vec![b'a'; LONGEST as usize + 1])).starts_with("/.work/a.html is larger than 512 KB, the most a page may have."));
        assert!(Page::read(lab.has("a.html", &vec![b'a'; LONGEST as usize]).to_str().unwrap()).is_ok());
    }

    #[test]
    fn it_is_called_as_was_said_or_as_it_says_or_as_its_file() {
        let page = |words: &str, file: Option<&str>| Page { words: words.into(), file: file.map(PathBuf::from) };
        assert_eq!(page("<title> The\n way </title>", Some("/a/map.html")).title(), "The way");
        assert_eq!(page("<title></title>", Some("/a/süre_by-region.html")).title(), "Süre by region");
        assert_eq!(page("<p>", None).title(), "Page");
        for (words, name) in [("Latency by region", "Latency-by-region"), ("--Süre / ülke!", "Süre-ülke"), ("…", "page"), ("", "page"), ("../../etc", "etc"), ("a.b", "a-b"), ("con", "con")] {
            assert_eq!(stem(words), name, "{words}");
        }
        assert_eq!(stem(&"ğ".repeat(60)).chars().count(), 40);
        // None of it but is a name a page may have.
        assert!(["con", "", "🚀", &"図".repeat(60)].iter().all(|words| line::is_file(&format!("{}-7c1e.html", stem(words)))));
    }

    #[test]
    fn it_takes_one_file_and_a_title_and_tells_the_rules_of_the_skill() {
        assert_eq!(asked(&["a.html"]), Some(("a.html", None, false)));
        assert_eq!(asked(&["--title", "The way", "-", "--json"]), Some(("-", Some("The way"), true)));
        for odd in [&[][..], &["a.html", "b.html"], &["a.html", "--title"], &["--open", "a.html"], &["--title", "x"], &[""]] {
            assert_eq!(asked(odd), None, "{odd:?}");
        }
        let rules = rules();
        assert!(rules.starts_with("- Put its styles") && rules.contains("`--chart-1` to `--chart-6`") && rules.contains("esm.sh") && rules.ends_with("inside its own element."), "{rules}");
        assert!(!rules.contains("MOONSHIP_VISUALS") && !rules.contains("Write tool"));
    }
}
