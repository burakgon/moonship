//! The pictures of this computer that a page names by their paths. A page
//! reaches nothing on the disk: whoever draws it has them in it, as their
//! bytes, written there in the place of their paths. So a page that names
//! one, also one that is not there, can send nothing anywhere (`document`
//! seals it): what it was given it cannot tell.
use super::markup::{self, Part};
use std::io::Read;
use std::ops::Range;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

/// The largest picture, and the most of all in a page, each as often as it
/// stands there.
const EACH: u64 = 8 << 20;
const ALL: u64 = 16 << 20;
/// How many different ones a page may have, and in how many places.
const MOST: usize = 32;
const PLACES: usize = 256;
/// The longest path looked at.
const LONG: usize = 1024;

const KINDS: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "svg"];

/// Why one is not in the page, as it says in its place.
const MISSING: &str = "Picture not found";
const OTHER: &str = "Not a picture";
const LARGE: &str = "Picture too large";
const UNSHOWN: &str = "Picture not shown";

/// A path in a page, and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    at: Range<usize>,
    said: String,
}

#[derive(Debug)]
enum Look {
    /// It is there, so large, and was last changed then.
    There { path: PathBuf, size: u64, changed: (i64, i64) },
    Not(&'static str),
}

/// The pictures of a page, as they are on the disk now. None was read yet.
#[derive(Debug, Default)]
pub struct Pictures {
    places: Vec<Place>,
    /// Each once, and in how many places it stands.
    all: Vec<(String, usize, Look)>,
}

impl Pictures {
    /// Those `page` names, which lies in `folder`.
    pub fn of(page: &str, folder: &Path, home: Option<&Path>) -> Pictures {
        let places = places(page);
        let mut all: Vec<(String, usize, Look)> = Vec::new();
        for place in &places {
            match all.iter().position(|(said, ..)| *said == place.said) {
                Some(known) => all[known].1 += 1,
                None if all.len() < MOST => all.push((place.said.clone(), 1, look(&place.said, folder, home))),
                None => {}
            }
        }
        Pictures { places, all }
    }

    pub fn any(&self) -> bool {
        !self.places.is_empty()
    }

    /// What is another where one of them changed, came or went.
    pub fn mark(&self) -> String {
        let one = |(said, _, look): &(String, usize, Look)| match look {
            Look::There { path, size, changed: (s, ns) } => format!("{said}\0{}\0{size}\0{s}.{ns}\n", path.display()),
            Look::Not(why) => format!("{said}\0{why}\n"),
        };
        self.all.iter().map(one).collect()
    }

    /// What each is by its bytes and all of them, or why it is not shown.
    fn read(&self) -> impl Iterator<Item = (&str, Result<(&'static str, Vec<u8>), &'static str>)> {
        let mut left = ALL;
        self.all.iter().map(move |(said, times, look)| {
            let read = match look {
                Look::There { path, size, .. } => match size.checked_mul(*times as u64).and_then(|all| left.checked_sub(all)) {
                    Some(rest) => {
                        left = rest;
                        bytes(path)
                    }
                    None => Err(LARGE),
                },
                Look::Not(why) => Err(*why),
            };
            (said.as_str(), read)
        })
    }

    /// What stands in the page in the place of each path.
    pub fn filled(&self) -> Vec<(Range<usize>, String)> {
        let written = |(said, read): (_, Result<(&str, Vec<u8>), &str>)| (said, read.map_or_else(|why| stand_in(said, why), |(kind, bytes)| format!("data:{kind};base64,{}", crate::resume::encoded(&bytes))));
        let written: Vec<(&str, String)> = self.read().map(written).collect();
        let written_for = |place: &Place| written.iter().find(|(said, _)| *said == place.said).map_or_else(|| stand_in(&place.said, UNSHOWN), |(_, bytes)| bytes.clone());
        self.places.iter().map(|place| (place.at.clone(), written_for(place))).collect()
    }

    /// `page` as it goes into another folder, with those of them that lie
    /// beside it under the names `take` gives them there, by their files,
    /// what they are and their bytes; and which of all it names are not
    /// shown, each with why.
    pub fn along(&self, page: &str, mut take: impl FnMut(&Path, &str, &[u8]) -> Option<String>) -> (String, Vec<(String, &'static str)>) {
        let (mut names, mut not) = (Vec::new(), Vec::new());
        for ((said, read), (.., look)) in self.read().zip(&self.all) {
            let taken = read.and_then(|(kind, bytes)| match look {
                Look::There { path, .. } if is_beside(said) => take(path, kind, &bytes).map(Some).ok_or(UNSHOWN),
                _ => Ok(None),
            });
            match taken {
                Ok(name) => names.extend(name.map(|name| (said, name))),
                Err(why) => not.push((said.to_owned(), why)),
            }
        }
        for place in &self.places {
            let known = self.all.iter().map(|(said, ..)| said).chain(not.iter().map(|(said, _)| said)).any(|said| *said == place.said);
            if !known {
                not.push((place.said.clone(), UNSHOWN));
            }
        }
        let (mut all, mut from) = (String::with_capacity(page.len()), 0);
        for place in self.places.iter().filter(|place| names.iter().any(|(said, _)| *said == place.said)) {
            all.push_str(&page[from..place.at.start]);
            names.iter().filter(|(said, _)| *said == place.said).for_each(|(_, name)| all.push_str(name));
            from = place.at.end;
        }
        all.push_str(&page[from..]);
        (all, not)
    }
}

/// Every place of `page` that draws a picture and names a file for it.
fn places(page: &str) -> Vec<Place> {
    let mut all = Vec::new();
    for part in markup::parts(page) {
        match part {
            Part::Style(at) => in_style(page, at, false, &mut all),
            Part::Tag(tag) => {
                for of in tag.attributes {
                    match of.name.as_str() {
                        "style" => in_style(page, of.value, true, &mut all),
                        "srcset" => in_set(page, of.value, &mut all),
                        // Where these lead is no picture of the page.
                        "href" | "xlink:href" if matches!(tag.name.as_str(), "a" | "link" | "area" | "base" | "use") => {}
                        "src" | "href" | "xlink:href" | "poster" | "background" | "data-src" => add(page, trimmed(page, of.value), true, &mut all),
                        _ => {}
                    }
                }
            }
        }
        if all.len() >= PLACES {
            break;
        }
    }
    all.truncate(PLACES);
    all
}

/// Adds what stands at `at` of `page`, where it names a picture's file: with
/// its `signs` written out, as in an attribute.
fn add(page: &str, at: Range<usize>, signs: bool, all: &mut Vec<Place>) {
    let raw = &page[at.clone()];
    if raw.len() > LONG {
        return;
    }
    let said = if signs { markup::said(raw) } else { raw.to_owned() };
    if is_local(&said) || is_local(bare(&said)) {
        all.push(Place { at, said });
    }
}

fn trimmed(page: &str, at: Range<usize>) -> Range<usize> {
    let raw = &page[at.clone()];
    let begins = at.start + raw.len() - raw.trim_start().len();
    begins..begins + raw.trim().len()
}

/// The pictures of a style: what stands in `url(…)`, not in its comments. In
/// an attribute its quotes may be written as signs.
fn in_style(page: &str, at: Range<usize>, signs: bool, all: &mut Vec<Place>) {
    let style = &page[at.clone()];
    let mut from = 0;
    while let Some(next) = style[from..].find(['/', 'u', 'U']).map(|next| from + next) {
        let rest = &style[next..];
        if let Some(note) = rest.strip_prefix("/*") {
            let Some(ends) = note.find("*/") else { return };
            from = next + 2 + ends + 2;
        } else if rest.as_bytes().get(..4).is_some_and(|word| word.eq_ignore_ascii_case(b"url(")) {
            let begins = next + 4 + rest[4..].len() - rest[4..].trim_start().len();
            let quotes: &[&str] = if signs { &["\"", "'", "&quot;", "&#34;", "&apos;", "&#39;"] } else { &["\"", "'"] };
            let quote = quotes.iter().find(|quote| style[begins..].starts_with(**quote));
            let begins = begins + quote.map_or(0, |quote| quote.len());
            let ends = match quote {
                Some(quote) => style[begins..].find(quote),
                None => style[begins..].find(|c: char| c.is_whitespace() || c == ')'),
            };
            let Some(ends) = ends.map(|ends| begins + ends) else { return };
            add(page, at.start + begins..at.start + ends, signs, all);
            from = ends;
        } else {
            from = next + 1;
        }
    }
}

/// Those of a `srcset`: each up to a blank, and after what is said of its
/// size the next.
fn in_set(page: &str, at: Range<usize>, all: &mut Vec<Place>) {
    let set = &page[at.clone()];
    let mut from = 0;
    while let Some(begins) = set[from..].find(|c: char| !c.is_whitespace() && c != ',').map(|begins| from + begins) {
        let long = set[begins..].find(char::is_whitespace).unwrap_or(set.len() - begins);
        let one = set[begins..begins + long].trim_end_matches(',');
        add(page, at.start + begins..at.start + begins + one.len(), true, all);
        from = begins + long;
        if one.len() == long {
            from = set[from..].find(',').map_or(set.len(), |comma| from + comma);
        }
    }
}

/// Whether `path` is that of a picture's file on this computer: from the
/// root, from the home folder or a disk's letter, or beside the page and
/// below it; never upwards, and none that is hidden.
pub fn is_local(path: &str) -> bool {
    let kind = path.rsplit_once('.').is_some_and(|(_, kind)| KINDS.iter().any(|known| known.eq_ignore_ascii_case(kind)));
    if !kind || path.contains(['?', '\0']) || path.split(['/', '\\']).any(|part| part == "..") {
        return false;
    }
    let beside = path.strip_prefix("./").unwrap_or(path);
    let part = |part: &str| !part.is_empty() && !part.starts_with(|c: char| c == '.' || c.is_whitespace()) && !part.contains([':', '\\']);
    of_a_file(path).is_some() || on_a_letter(path) || path.starts_with("~/") || path.starts_with('/') && !path.starts_with("//") || !beside.starts_with('#') && beside.split('/').all(part)
}

/// What an address of a file says behind `file://`.
fn of_a_file(path: &str) -> Option<&str> {
    path.get(..7).filter(|scheme| scheme.eq_ignore_ascii_case("file://")).map(|_| &path[7..])
}

/// Whether `path`, that of a picture, says where it is from the page's own
/// folder on.
fn is_beside(path: &str) -> bool {
    !path.starts_with('/') && !path.starts_with("~/") && of_a_file(path).is_none() && !on_a_letter(path)
}

/// Whether `path` begins with a disk's letter, as on Windows.
fn on_a_letter(path: &str) -> bool {
    matches!(path.as_bytes(), [letter, b':', b'/' | b'\\', ..] if letter.is_ascii_alphabetic())
}

/// `said` without a question or a part of the picture behind it. A `#` that
/// is a folder's or the file's own stays: `C#/plot.png?v=1`.
fn bare(said: &str) -> &str {
    let base = said.split('?').next().unwrap_or(said);
    if base.len() < said.len() && is_local(base) {
        return base;
    }
    base.rmatch_indices('#').map(|(at, _)| &base[..at]).find(|cut| is_local(cut)).unwrap_or(base)
}

/// The picture `said` names, as it is on the disk: by the very path first,
/// then without what stands behind it, or with its percent signs read.
fn look(said: &str, folder: &Path, home: Option<&Path>) -> Look {
    let read = |path: &str| crate::chat::path_of(&format!("file://{path}"));
    let spelled = [said.to_owned(), read(said), bare(said).to_owned(), read(bare(said))];
    for (n, path) in spelled.iter().enumerate() {
        if !is_local(path) || spelled[..n].contains(path) {
            continue;
        }
        let path = if let Some(path) = of_a_file(path) {
            let path = path.strip_prefix("localhost").unwrap_or(path);
            if !path.starts_with('/') || path.starts_with("//") {
                return Look::Not(UNSHOWN);
            }
            PathBuf::from(path)
        } else if on_a_letter(path) {
            continue;
        } else if let Some(rest) = path.strip_prefix("~/") {
            let Some(home) = home else { return Look::Not(MISSING) };
            home.join(rest)
        } else {
            folder.join(path)
        };
        if on_a_network(&path) {
            return Look::Not(UNSHOWN);
        }
        let real = match path.canonicalize() {
            Ok(real) => real,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => continue,
            Err(_) => return Look::Not(UNSHOWN),
        };
        if on_a_network(&real) || hidden(&real, folder) {
            return Look::Not(UNSHOWN);
        }
        return match std::fs::metadata(&real) {
            Ok(it) if !it.is_file() => Look::Not(OTHER),
            Ok(it) if it.len() > EACH => Look::Not(LARGE),
            Ok(it) => Look::There { path: real, size: it.len(), changed: (it.mtime(), it.mtime_nsec()) },
            Err(_) => Look::Not(UNSHOWN),
        };
    }
    Look::Not(MISSING)
}

/// Whether reaching `path` asks another computer by its name alone.
fn on_a_network(path: &Path) -> bool {
    ["/net", "/Network"].iter().any(|net| path.starts_with(net))
}

/// Whether a part of `path` is hidden, but for those that lead to `folder`,
/// which is the conversation's own.
fn hidden(path: &Path, folder: &Path) -> bool {
    path.strip_prefix(folder).unwrap_or(path).components().any(|part| matches!(part, Component::Normal(name) if name.as_encoded_bytes().starts_with(b".")))
}

/// The picture at `path`, which leads through no link: all of it, and what it
/// is, which its bytes say, never its name.
fn bytes(path: &Path) -> Result<(&'static str, Vec<u8>), &'static str> {
    let file = crate::sys::open_regular(path).map_err(|_| UNSHOWN)?;
    // Opened, it is still what was looked at: no link was put in its way.
    let same = |opened: std::fs::Metadata, there: std::fs::Metadata| (opened.dev(), opened.ino()) == (there.dev(), there.ino());
    if !file.metadata().and_then(|opened| Ok(same(opened, std::fs::symlink_metadata(path)?))).unwrap_or(false) || !path.canonicalize().is_ok_and(|now| now == path) {
        return Err(UNSHOWN);
    }
    let mut bytes = Vec::new();
    file.take(EACH + 1).read_to_end(&mut bytes).map_err(|_| UNSHOWN)?;
    if bytes.len() as u64 > EACH {
        return Err(LARGE);
    }
    let kind = kind(&bytes).ok_or(OTHER)?;
    Ok((kind, bytes))
}

/// What a picture is by its own beginning, of those a page can show.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    use crate::chat::pictures;
    let known = pictures::facts(bytes).map(|facts| facts.kind).or_else(|| pictures::unshown(bytes).filter(|kind| matches!(*kind, "image/avif" | "image/bmp")));
    known.or_else(|| is_drawing(bytes).then_some("image/svg+xml"))
}

/// Whether `bytes` are a drawing in words: an `<svg>`, after what may stand
/// before it.
fn is_drawing(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else { return false };
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    loop {
        let ends = match rest {
            _ if rest.starts_with("<!--") => "-->",
            _ if rest.starts_with("<?") => "?>",
            _ if rest.get(..9).is_some_and(|word| word.eq_ignore_ascii_case("<!doctype")) => ">",
            _ => break,
        };
        let Some(end) = rest.find(ends) else { return false };
        rest = rest[end + ends.len()..].trim_start();
    }
    rest.strip_prefix("<svg").is_some_and(|after| after.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/'))
}

/// What stands in the place of a picture that is not shown: a frame that says
/// why, and which it is.
fn stand_in(said: &str, why: &str) -> String {
    let name = if is_local(said) { said } else { bare(said) }.rsplit(['/', '\\']).next().unwrap_or(said);
    let letters: Vec<char> = name.chars().filter(|c| !c.is_control()).collect();
    let part = |letters: &[char]| letters.iter().collect::<String>();
    let name = if letters.len() > 40 { format!("{}…{}", part(&letters[..18]), part(&letters[letters.len() - 18..])) } else { part(&letters) };
    let name = name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let drawing = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="120" viewBox="0 0 320 120" font-family="system-ui,-apple-system,sans-serif" font-size="13" text-anchor="middle"><rect x=".5" y=".5" width="319" height="119" rx="9.5" fill="#8881" stroke="#8888" stroke-dasharray="4 3"/><g fill="none" stroke="#888" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" transform="translate(148 24)"><path d="M5 2h14a3 3 0 0 1 3 3v14m-1 2.2a3 3 0 0 1-2 .8H5a3 3 0 0 1-3-3V5a3 3 0 0 1 .8-2M22 15l-4-4-3 3M2 2l20 20M7 7l-5 9"/></g><text x="160" y="74" fill="#888" font-weight="600">{why}</text><text x="160" y="94" fill="#888">{name}</text></svg>"##
    );
    format!("data:image/svg+xml;base64,{}", crate::resume::encoded(drawing.as_bytes()))
}

#[cfg(test)]
mod tests;
