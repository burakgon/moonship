use super::super::Shelf;
use super::super::tests::png;
use super::*;
use crate::chat::paths::{Did, Step};
use std::sync::Arc;

/// A folder of a test, which goes with it.
struct Lab(PathBuf);

impl Lab {
    fn new(name: &str) -> Lab {
        let folder = std::env::temp_dir().join(format!("ms-shown-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Lab(folder.canonicalize().unwrap())
    }

    fn write(&self, file: &str, bytes: &[u8]) {
        let path = self.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn from(&self, folder: &str) -> Said {
        Said { folder: self.0.join(folder).display().to_string(), home: Some(self.0.join("home").display().to_string()), around: None }
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Each picture that is told, in few words: how it is written, and its size
/// with its file in `lab`, or why there is none.
fn short(lab: &Lab, told: &Told) -> Vec<String> {
    let one = |one: &J| match (one.str("file"), one.str(WHY)) {
        (Some(file), None) => format!("{} {}×{} {}", one.str(AS).unwrap_or("-"), one.num("w").unwrap(), one.num("h").unwrap(), file.strip_prefix(&format!("{}/", lab.0.display())).unwrap_or(file)),
        (None, Some(why)) => format!("{} {why}", one.str(AS).unwrap()),
        _ => panic!("{}", one.text()),
    };
    told.pictures.iter().map(one).collect()
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

/// What an answer shows is read as its Markdown is: wherever it stands, each
/// once and in its order, and never what is only written there.
#[test]
fn what_an_answer_shows_is_read_as_its_markdown_is() {
    let text = "![Before](shots/a.png) ![After](<shots/b c.PNG> \"The new one\")\n\n- in a list: ![x](~/c.gif)\n\n> ![](file:///tmp/d%20e.webp)\n\n| a |\n|---|\n| ![t](/tmp/f.jpeg) |\n\n![Before](shots/a.png)\n\n`![code](g.png)` and [link](h.png)\n\n```\n![fence](i.png)\n```\n\n![web](https://example.com/j.png) ![far](//example.com/k.png) ![drawing](l.svg) ![data](data:image/png;base64,aa) ![brackets](m\\(1\\).png)";
    assert_eq!(targets(text, false), words(&["shots/a.png", "shots/b c.PNG", "~/c.gif", "file:///tmp/d%20e.webp", "/tmp/f.jpeg", "m(1).png"]));
    // Of one that goes on, what is written to its end.
    for (text, told) in [("Look:\n\n![Before](shots/a.p", &[][..]), ("![Before](shots/a.png", &[]), ("![Before](shots/a.png)\n\n![Aft", &["shots/a.png"]), ("```\n![Before](shots/a.png)", &[])] {
        assert_eq!(targets(text, true), words(told), "{text}");
    }
    assert!(targets("no pictures at all: [a](b.png)", false).is_empty());
    // As HTML shows one, and in what is set apart, open or not.
    let html = "<img src=\"shots/a.png\" alt=\"Before\" width=\"400\">\n\n<details>\n<summary>More ![x](t.png)</summary>\n\n<IMG alt='After' src='b&amp;c.png'/>\n\n</details>\n\n> [!NOTE]\n> ![note](n.png)\n\nAs said[^1]. [<img src=\"no.png\">](https://example.com)\n\n[^1]: ![foot](f.png)";
    assert_eq!(targets(html, false), words(&["shots/a.png", "t.png", "b&c.png", "n.png", "f.png"]));
    // Never more than an item has.
    let many: String = (0..30).map(|n| format!("![{n}]({n}.png)\n\n")).collect();
    assert_eq!(targets(&many, false).len(), MOST);
}

/// A picture is told as its last sign comes, in however many parts it came,
/// and nothing is read again for every other bracket.
#[test]
fn an_answer_that_grows_is_read_again_only_where_a_picture_may_have_ended() {
    for (text, new, may) in [("![a](b.png)", 1, true), ("![a](b.png) and", 4, false), ("![a](b.png) and", 5, true), ("f(x) is none", 12, false), ("![a](b.png", 10, false), ("<img src=\"b.png\">", 1, true), ("<IMG src=\"b.png\">", 2, true), ("<b>b.png</b>", 4, false)] {
        assert_eq!(ended(text, new), may, "{text} {new}");
    }
    let far = format!("![a](b.png){}(x)", " ".repeat(5 << 10));
    assert!(!ended(&far, 1));
    // In the middle of a letter of several bytes, too.
    assert!(ended(&format!("![a](b.png)\n\n{})", "ğ".repeat(9)), 2));
}

/// Each is told by how it is written, with the file it is, or why there is
/// none: nothing there, no picture whatever it is called, or too large.
#[test]
fn each_picture_is_told_as_it_is_written_or_why_there_is_none() {
    let lab = Lab::new("each");
    for file in ["orbit/shots/a.png", "orbit/b c.png", "orbit/100%25.png", "other/d.png", "home/e.png", "orbit/100%.png"] {
        lab.write(file, &png(640, 480));
    }
    lab.write("orbit/words.png", b"not a picture");
    lab.write("orbit/wide.png", &png(40_000, 10));
    std::fs::create_dir_all(lab.0.join("orbit/folder.png")).unwrap();
    std::fs::File::create(lab.0.join("orbit/heavy.png")).unwrap().set_len(BYTES_MAX as u64 + 1).unwrap();
    let whole = format!("file://{}/orbit/b%20c.png", lab.0.display());
    let targets = words(&["./shots/a.png", "b c.png", "b%20c.png", "100%25.png", "../other/d.png", "~/e.png", "gone.png", "words.png", "wide.png", "folder.png", "heavy.png", &whole]);
    let all = told(targets, &[], lab.from("orbit"));
    let expected = [
        "./shots/a.png 640×480 orbit/shots/a.png",
        "b c.png 640×480 orbit/b c.png",
        "b%20c.png 640×480 orbit/b c.png",
        // As it is written where there is one, before what an address means.
        "100%25.png 640×480 orbit/100%25.png",
        "../other/d.png 640×480 other/d.png",
        "~/e.png 640×480 home/e.png",
        "gone.png gone",
        "words.png kind",
        "wide.png large",
        "folder.png gone",
        "heavy.png large",
        &format!("{whole} 640×480 orbit/b c.png"),
    ];
    assert_eq!(short(&lab, &all), expected);
    let seen = |file: &J| matches!(file, J::Obj(_));
    assert_eq!(all.files.iter().map(seen).collect::<Vec<_>>(), [true, true, true, true, true, true, false, false, false, false, false, true]);
    // What it names in other words comes after them, and none of them twice.
    lab.write("orbit/f.png", &png(3, 4));
    let mut also = told(words(&["b c.png", "gone.png"]), &[], lab.from("orbit"));
    also.also(&[lab.0.join("orbit/b c.png"), lab.0.join("orbit/f.png"), lab.0.join("orbit/words.png")]);
    assert_eq!(short(&lab, &also), ["b c.png 640×480 orbit/b c.png", "gone.png gone", "- 3×4 orbit/f.png"]);
}

/// One that begins at no root is in the folder that the agent worked in,
/// where it is not in the one the answer was said in.
#[test]
fn a_picture_is_looked_for_where_the_agent_worked() {
    let lab = Lab::new("worked");
    lab.write("orbit/web/shots/a.png", &png(7, 8));
    lab.write("orbit/b.png", &png(1, 1));
    lab.write("orbit/web/b.png", &png(2, 2));
    let step = |what: &str| Step::Known(Arc::new(Did::of(&J::obj().with("verb", "run").with("what", what), None)));
    let around = || Some((Around { own: vec![step("cd web && npm run shots")], ..Around::default() }, None));
    let all = told(words(&["shots/a.png", "b.png", "/shots/a.png"]), &[], Said { around: around(), ..lab.from("orbit") });
    assert_eq!(short(&lab, &all), ["shots/a.png 7×8 orbit/web/shots/a.png", "b.png 1×1 orbit/b.png", "/shots/a.png gone"]);
    assert!(seeks(&words(&["/a.png", "b.png"])) && !seeks(&words(&["/a.png", "~/b.png", "file:///c.png"])));
}

/// Its numbers stay the same as an answer goes on, and as one is there that
/// was not; those it had are not looked at again: their files may be others by
/// now.
#[test]
fn the_pictures_of_an_answer_keep_their_numbers_and_what_they_were() {
    let lab = Lab::new("numbers");
    lab.write("orbit/a.png", &png(10, 10));
    let first = told(words(&["a.png", "b.png"]), &[], lab.from("orbit"));
    assert_eq!(short(&lab, &first), ["a.png 10×10 orbit/a.png", "b.png gone"]);
    assert!(Told::lacks(&first.pictures));
    lab.write("orbit/a.png", &png(20, 20));
    lab.write("orbit/b.png", &png(30, 30));
    let then = told(words(&["a.png", "b.png"]), &first.pictures, lab.from("orbit"));
    assert_eq!(short(&lab, &then), ["a.png 10×10 orbit/a.png", "b.png 30×30 orbit/b.png"]);
    assert!(then.files[0] == J::Bool(true) && matches!(then.files[1], J::Obj(_)) && !Told::lacks(&then.pictures));
    // One that has another place by now is looked at.
    let other = told(words(&["b.png", "a.png"]), &then.pictures, lab.from("orbit"));
    assert_eq!(short(&lab, &other), ["b.png 30×30 orbit/b.png", "a.png 20×20 orbit/a.png"]);
}

/// The bytes go by those numbers: what an agent wrote over since is still
/// what it was, in a chat that keeps its pictures and in a Terminal's, as far
/// as it was of just then.
#[test]
fn a_picture_that_was_written_over_is_still_what_it_was() {
    let lab = Lab::new("over");
    let bytes = |shelf: &mut Shelf, n: usize| shelf.part("a", n, None, 0).map(|(bytes, _)| bytes);
    for (own, fresh, kept) in [(true, false, true), (false, true, true), (false, false, false)] {
        let _ = std::fs::remove_dir_all(lab.0.join("orbit"));
        let mut shelf = if own { Shelf::keeps(Some(lab.0.join("chat"))) } else { Shelf::loose(lab.0.join("loose")) };
        lab.write("orbit/shot.png", &png(1, 1));
        let first = told(words(&["gone.png", "shot.png"]), &[], lab.from("orbit"));
        let mut item = J::obj().with("id", "a");
        first.clone().give(&mut item, fresh);
        shelf.take("a", item.get(FROM).unwrap());
        assert_eq!(bytes(&mut shelf, 1), Ok(png(1, 1)));
        assert!(bytes(&mut shelf, 0).is_err() && bytes(&mut shelf, 2).is_err());
        // The next of the same name, which the answer that goes on shows by
        // another way to write it; and the first is there at last.
        lab.write("orbit/shot.png", &png(22, 22));
        lab.write("orbit/gone.png", &png(3, 3));
        let then = told(words(&["gone.png", "shot.png", "./shot.png"]), &first.pictures, lab.from("orbit"));
        then.give(&mut item, fresh);
        shelf.take("a", item.get(FROM).unwrap());
        assert_eq!((bytes(&mut shelf, 0), bytes(&mut shelf, 2)), (Ok(png(3, 3)), Ok(png(22, 22))));
        assert_eq!(bytes(&mut shelf, 1), if kept { Ok(png(1, 1)) } else { Err(super::super::GONE.into()) }, "{own} {fresh}");
        // Told once more with nothing new, as by a change of the item.
        let mut again = J::obj().with("id", "a");
        Told::had(item.arr("pictures")).give(&mut again, false);
        shelf.take("a", again.get(FROM).unwrap());
        assert_eq!((bytes(&mut shelf, 0), bytes(&mut shelf, 2)), (Ok(png(3, 3)), Ok(png(22, 22))));
    }
}
