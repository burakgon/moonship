use super::super::tests::{Taker, Tried, person, request, talk};
use super::*;
use std::path::PathBuf;

/// A picture of so many pixels, by its header.
fn png(width: u32, height: u32) -> Vec<u8> {
    [b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice(), &width.to_be_bytes(), &height.to_be_bytes(), &[8, 2, 0, 0, 0]].concat()
}

/// A chat that works in a folder of its own.
struct Lab(Tried, PathBuf);

impl Lab {
    fn new(name: &str) -> Lab {
        let folder = std::env::temp_dir().join(format!("ms-shows-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        let mut talk = talk(name);
        talk.head.set("folder", folder.display().to_string());
        // Its pictures go with the folder of its test.
        talk.pictures = Shelf::keeps(Some(folder.join("kept")));
        Lab(talk, folder)
    }

    fn write(&self, file: &str, bytes: &[u8]) {
        std::fs::create_dir_all(self.1.join(file).parent().unwrap()).unwrap();
        std::fs::write(self.1.join(file), bytes).unwrap();
    }

    fn put(&mut self, item: &str) {
        self.0.put(request(item));
    }

    /// What clients are told since the last time: of each line what it is,
    /// and of an item its pictures, each as it is written with its width, or
    /// why there is none.
    fn told(&mut self) -> Vec<String> {
        let pictures = |item: &J| item.arr("pictures").iter().map(|one| format!("{} {}", one.str("as").unwrap_or("-"), one.num("w").map_or_else(|| one.str("why").unwrap().to_owned(), |w| w.to_string()))).collect::<Vec<_>>().join(", ");
        let line = |line: String| {
            let line = J::parse(&line).unwrap();
            let sets = line.arr("set").iter().filter(|item| item.str("kind") == Some("text")).map(|item| format!("{}{}: {}", item.str("id").unwrap(), if item.flag("open") { " open" } else { "" }, pictures(item)));
            let grows = line.get("grow").map(|grow| format!("grow {:?}", grow.str("text").unwrap()));
            sets.chain(grows).collect::<Vec<_>>()
        };
        self.0.take_out().into_iter().flat_map(line).collect()
    }

    fn grow(&mut self, text: &str) -> Vec<String> {
        self.0.grow("a", "text", text);
        self.0.flush_growth();
        self.told()
    }

    /// How wide picture `n` of item `id` is by its bytes, as a client gets
    /// them.
    fn bytes(&mut self, id: &str, n: usize) -> Option<u32> {
        let key = format!("k{id}{n}{}", self.0.n());
        let answer = self.0.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"picture","id":"{id}","n":{n}}}"#)), &mut Taker::default());
        let data = crate::resume::base64(J::parse(&answer)?.str("data")?.as_bytes())?;
        pictures::facts(&data).map(|facts| facts.width)
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

/// An answer that is still written tells of a picture with the line that
/// ends it, once, and those before it are as they were; what it names in
/// other words comes last, as it is whole.
#[test]
fn a_picture_is_told_as_soon_as_it_is_written_to_its_end() {
    let mut lab = Lab::new("shows-grows");
    lab.write("shots/one.png", &png(1, 1));
    lab.write("two.png", &png(2, 2));
    lab.write("three.png", &png(3, 3));
    lab.put(r#"{"id":"t","kind":"turn","began":1}"#);
    lab.put(r#"{"id":"a","kind":"text","text":"","open":true}"#);
    assert_eq!(lab.told(), ["a open: "]);
    assert_eq!(lab.grow("Look (here):\n\n![Before](shots/on"), [r#"grow "Look (here):\n\n![Before](shots/on""#]);
    assert_eq!(lab.grow("e.png)"), [r#"grow "e.png)""#, "a open: shots/one.png 1"]);
    // Nothing is told anew for the brackets of other words.
    assert_eq!(lab.grow(" (so)\n\n![Now](two.png)"), [r#"grow " (so)\n\n![Now](two.png)""#, "a open: shots/one.png 1, two.png 2"]);
    assert_eq!(lab.grow(" and (more)"), [r#"grow " and (more)""#]);
    // What was there stays what it was, whatever is written over it.
    lab.write("shots/one.png", &png(11, 11));
    let whole = lab.0.item("a").unwrap().str("text").unwrap().to_owned();
    let three = lab.1.join("three.png").display().to_string();
    lab.0.put(J::obj().with("id", "a").with("kind", "text").with("text", format!("{whole}\n\n![None](none.png) and [the third]({three})")));
    assert_eq!(lab.told(), ["a: shots/one.png 1, two.png 2, none.png gone, - 3"]);
    assert_eq!((0..5).map(|n| lab.bytes("a", n)).collect::<Vec<_>>(), [Some(1), Some(2), None, Some(3), None]);
    // One shown by its tag alone is told while its answer goes on, too.
    lab.put(r#"{"id":"c","kind":"text","text":"","open":true}"#);
    lab.told();
    lab.0.grow("c", "text", "<img src='two.png' alt=Now>");
    lab.0.flush_growth();
    assert_eq!(lab.told().last().unwrap(), "c open: two.png 2");
    // An item that comes again as it was has what it had.
    let mut again = lab.0.item("a").unwrap();
    again.remove("pictures");
    lab.0.put(again.with("when", 5.0));
    lab.0.take_out();
    assert_eq!(lab.bytes("a", 0), Some(1));
}

/// One that its turn made after it was said is there once the turn ends, in
/// the place it has; and where nothing came nothing is told again.
#[test]
fn a_picture_made_after_it_was_said_is_there_as_the_turn_ends() {
    let mut lab = Lab::new("shows-later");
    lab.put(r#"{"id":"t","kind":"turn","began":1}"#);
    lab.put(r#"{"id":"a","kind":"text","text":"It will be ![here](late.png), not ![there](never.png)."}"#);
    lab.put(r#"{"id":"b","kind":"text","text":"Nor ![here](never.png)."}"#);
    assert_eq!(lab.told(), ["a: late.png gone, never.png gone", "b: never.png gone"]);
    lab.write("late.png", &png(5, 5));
    lab.put(r#"{"id":"t","kind":"turn","began":1,"end":"done"}"#);
    assert_eq!(lab.told(), ["a: late.png 5, never.png gone"]);
    assert_eq!((lab.bytes("a", 0), lab.bytes("a", 1)), (Some(5), None));
}

/// A turn that ends with an answer still open, as after Stop, has its
/// pictures too, and those it names.
#[test]
fn an_answer_that_was_cut_off_has_the_pictures_it_came_to() {
    let mut lab = Lab::new("shows-cut");
    lab.write("one.png", &png(1, 1));
    lab.write("two.png", &png(2, 2));
    lab.put(r#"{"id":"t","kind":"turn","began":1}"#);
    lab.put(r#"{"id":"a","kind":"text","text":"","open":true}"#);
    let two = lab.1.join("two.png").display().to_string();
    lab.grow(&format!("See {two}: ![One](one.png) ![Half](tw"));
    lab.put(r#"{"id":"t","kind":"turn","began":1,"end":"stopped"}"#);
    assert_eq!(lab.told(), ["a: one.png 1, - 2"]);
    assert_eq!((lab.bytes("a", 0), lab.bytes("a", 1)), (Some(1), Some(2)));
}

/// What a sub-agent shows is in the folder it was sent to, and what the
/// agent shows where its commands went.
#[test]
fn a_picture_is_looked_for_where_it_was_said_and_where_was_worked() {
    let mut lab = Lab::new("shows-where");
    lab.write("copy/shot.png", &png(7, 7));
    lab.write("web/out/page.png", &png(8, 8));
    let copy = lab.1.join("copy").display().to_string();
    lab.put(r#"{"id":"t","kind":"turn","began":1}"#);
    lab.put(&format!(r#"{{"id":"g","kind":"step","verb":"agent","what":"Look","state":"doing","here":"{copy}"}}"#));
    lab.put(r#"{"id":"i","kind":"text","in":"g","text":"![Mine](shot.png)"}"#);
    lab.put(r#"{"id":"r","kind":"step","verb":"run","what":"cd web && npm run shots","state":"done"}"#);
    lab.put(r#"{"id":"a","kind":"text","text":"![Page](out/page.png) ![Mine](shot.png)"}"#);
    assert_eq!(lab.told(), ["i: shot.png 7", "a: out/page.png 8, shot.png 7"]);
}
