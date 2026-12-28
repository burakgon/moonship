use super::super::feed::{Cache, Lay, Opened, lay, line_text};
use super::super::markdown;
use super::super::parts::Parts;
use super::*;
use crate::chat::js::J;

/// An answer that shows what `pictures` tells of.
pub(in crate::app::talk) fn answer(text: &str, pictures: &str) -> Item {
    let told = J::parse(&format!("[{pictures}]")).unwrap();
    Item::of(J::obj().with("id", "a").with("kind", "text").with("text", text).with("pictures", told), 1).unwrap()
}

/// One that is there, so wide and high, written as `as`.
pub(in crate::app::talk) fn there(target: &str, width: u32, height: u32) -> String {
    format!(r#"{{"type":"image/png","bytes":9,"w":{width},"h":{height},"file":"/w/orbit/{target}","as":"{target}"}}"#)
}

pub(in crate::app::talk) fn none(target: &str, why: &str) -> String {
    format!(r#"{{"as":"{target}","why":"{why}"}}"#)
}

/// What stands in an answer laid out so wide, as a chat keeps it: of each
/// picture its number, its place and what it is called; of one that is none
/// what is said of it.
fn stands(item: &Item, room: f64) -> Vec<String> {
    let laid = Cache::default().near(item, 0, Lay::Markdown(room), &Opened::default());
    let one = |one: &Placed| {
        let Chip { x, y, width, height, .. } = one.chip;
        match (&one.chip.of, one.not) {
            (Some((_, n)), None) => format!("{n} {x} {y} {width}×{height} {}", one.words),
            (None, Some(why)) => format!("{x} {y} {width}×{height} {} | {why}", one.words),
            _ => panic!("{one:?}"),
        }
    };
    laid.shown.iter().map(one).collect()
}

/// One alone in its paragraph stands there as large as it goes, never larger
/// than it is; several do side by side where there is room; one in a line of
/// words stays a link.
#[test]
fn a_picture_alone_in_its_paragraph_stands_there() {
    let item = answer("Look:\n\n![Before](a.png)\n\nand ![After](b.png) here", &[there("a.png", 1920, 1080), there("b.png", 100, 50)].join(","));
    let line = BODY.line;
    let after = stands(&item, 700.);
    assert_eq!(after.len(), 1);
    assert!(after[0].starts_with("0 0 ") && after[0].ends_with(" 480×270 Before"), "{after:?}");
    // In a narrow column as wide as that, a small one as large as it is.
    assert!(stands(&item, 240.)[0].ends_with(" 240×135 Before"));
    let small = answer("![Dot](b.png)", &there("b.png", 100, 50));
    assert_eq!(stands(&small, 700.), ["0 0 0 100×50 Dot"]);
    // Side by side, and on under them.
    let pair = |room: f64| stands(&answer("![Before](a.png) ![After](b.png)\n![Third](c.png)", &[there("a.png", 300, 200), there("b.png", 300, 100), there("c.png", 300, 90)].join(",")), room);
    assert_eq!(pair(700.), ["0 0 0 300×200 Before", "1 308 0 300×100 After", "2 0 208 300×90 Third"]);
    assert_eq!(pair(400.), ["0 0 0 300×200 Before", "1 0 208 300×100 After", "2 0 316 300×90 Third"]);
    // In a quote and in a list as well.
    let inside = answer("> ![Before](a.png)\n\n- ![After](b.png)", &[there("a.png", 100, 50), there("b.png", 100, 50)].join(","));
    assert_eq!(stands(&inside, 700.).len(), 2);
    // The words round it are lines of their own, and the room is as high.
    let laid = lay(&item, Lay::Markdown(700.), &Parts::default());
    let lines: Vec<String> = laid.lines.iter().map(line_text).collect();
    assert_eq!(lines, ["Look:", "Before", "and After here"]);
    assert!(laid.height > 270. + 2. * line && laid.lines[1].height == 270. && laid.lines[2].y >= laid.lines[1].y + 270.);
    assert_eq!(laid.stands, [0]);
}

/// It stands in what is set apart, too: in a remark, in a note and in a part
/// that folds, where it is seen once that is open, and is no tile under the
/// answer before. So does one that is written in HTML.
#[test]
fn a_picture_stands_in_what_is_set_apart_and_where_html_shows_it() {
    let two = [there("a.png", 100, 50), there("b.png", 100, 50)].join(",");
    let set_apart = answer("> [!TIP]\n> ![Before](a.png)\n\nAs said[^1].\n\n[^1]: ![After](b.png)", &two);
    let there = stands(&set_apart, 700.);
    assert!(there.len() == 2 && there[0].ends_with(" 100×50 Before") && there[1].ends_with(" 100×50 After"), "{there:?}");
    let folds = |open: &str| answer(&format!("<details{open}>\n<summary>Shots</summary>\n\n![Before](a.png)\n\n</details>\n\nAlso ![After](b.png)."), &two);
    for (open, seen) in [("", 0), (" open", 1)] {
        let laid = lay(&folds(open), Lay::Markdown(700.), &Parts::default());
        assert_eq!((laid.shown.len(), &laid.stands[..]), (seen, &[0][..]), "{open}");
    }
    // Its words are its `alt`, wherever that stands, and all of it is copied.
    for tag in [r#"<img src="a.png" alt="Before" width="400">"#, r#"<IMG alt="Before" src='a.png'/>"#] {
        let item = answer(&format!("Look:\n\n{tag} ![After](b.png)\n\nand so on"), &two);
        let laid = lay(&item, Lay::Markdown(700.), &Parts::default());
        assert_eq!(laid.shown.iter().map(|one| one.words.as_str()).collect::<Vec<_>>(), ["Before", "After"], "{tag}");
        let written = |n: usize| laid.lines[1].runs.iter().filter(|run| run.drawn.is_some()).nth(n).map(|run| &item.str("text")[run.src..run.drawn.as_ref().unwrap().end]);
        assert_eq!((written(0), written(1)), (Some(tag), Some("![After](b.png)")));
    }
    // In a link it is the words of that.
    assert!(stands(&answer(r#"<a href="https://ci.example"><img src="a.png" alt="Before"></a>"#, &two), 700.).is_empty());
}

/// What nothing is known of stays the link it was: a file that is no picture
/// by its name, one on the web, and all of a program that says less.
#[test]
fn what_is_not_known_stays_a_link() {
    for (text, pictures) in [("![Chart](chart.svg)", there("a.png", 9, 9)), ("And ![Web](https://example.com/a.png)", there("a.png", 9, 9)), ("![Before](a.png) ![Chart](chart.svg)", there("a.png", 9, 9)), ("`![Before](a.png)`", there("a.png", 9, 9)), ("![Before](a.png)", String::new())] {
        let item = answer(text, &pictures);
        assert!(stands(&item, 700.).is_empty(), "{text}");
    }
    // An older one tells the files alone: known by their paths.
    let older = |text: &str| stands(&answer(text, r#"{"type":"image/png","bytes":9,"w":90,"h":60,"file":"/w/orbit/shots/a.png"}"#), 700.);
    for target in ["/w/orbit/shots/a.png", "shots/a.png", "./shots/a.png", "file:///w/orbit/shots/a.png"] {
        assert_eq!(older(&format!("![Before]({target})")), ["0 0 0 90×60 Before"], "{target}");
    }
    for target in ["b.png", "ots/a.png", "/shots/a.png", "../a.png"] {
        assert!(older(&format!("![Before]({target})")).is_empty(), "{target}");
    }
}

/// One that is none says so where it would stand: its words, and why.
#[test]
fn a_picture_that_is_none_says_so_in_its_place() {
    let item = answer("![Before](a.png) ![After](gone.png)", &[there("a.png", 100, 50), none("gone.png", "gone")].join(","));
    let line = BODY.line;
    assert_eq!(stands(&item, 700.), ["0 0 0 100×50 Before".to_owned(), format!("0 58 700×{} After | There is no picture at this path.", line + SAYS)]);
    for (found, says) in [("gone", "There is no picture at this path."), ("large", "This picture is too large to show."), ("kind", "This picture cannot be shown here."), ("late", "This picture could not be read in time."), ("something newer", "This picture cannot be shown here.")] {
        assert!(stands(&answer("![After](gone.png)", &none("gone.png", found)), 700.)[0].ends_with(says), "{found}");
    }
    // Its words break where they are long, and what is said stands under them.
    let long = answer(&format!("![{}](gone.png)", "a word and ".repeat(20)), &none("gone.png", "gone"));
    let laid = lay(&long, Lay::Markdown(260.), &Parts::default());
    assert!(laid.lines.len() > 3 && laid.shown[0].chip.height == laid.lines.len() as f64 * line + SAYS && laid.height >= laid.shown[0].chip.height);
}

/// The tiles under an answer are those that do not stand in it: named in
/// other words, in a line, or in a table.
#[test]
fn a_picture_that_stands_in_its_answer_is_no_tile_under_it() {
    let item = answer("![Before](a.png)\n\n![Again](a.png)\n\nAlso ![After](b.png) and /w/orbit/c.png.", &[there("a.png", 100, 50), there("b.png", 100, 50), there("c.png", 100, 50)].join(","));
    let laid = lay(&item, Lay::Markdown(700.), &Parts::default());
    assert_eq!(laid.shown.len(), 2);
    let under: Vec<usize> = feed::pictures(&item).iter().map(|picture| picture.n).filter(|n| !laid.stands.contains(n)).collect();
    assert_eq!(under, [1, 2]);
}

/// An answer is folded for its words, not for the pictures in it.
#[test]
fn an_answer_is_as_long_as_its_words() {
    let item = answer("![Before](a.png)\n\n![After](b.png)\n\nThat is all.", &[there("a.png", 400, 400), there("b.png", 400, 400)].join(","));
    let laid = lay(&item, Lay::Markdown(700.), &Parts::default());
    assert!(laid.height > 800. && laid.height - laid.drawings.taller < 120., "{} {}", laid.height, laid.drawings.taller);
}

/// A press finds a picture anywhere on it, and nothing beside it.
#[test]
fn a_picture_is_pressed_where_it_stands() {
    let item = answer("![Before](a.png) ![After](gone.png)", &[there("a.png", 100, 50), none("gone.png", "gone")].join(","));
    let laid = lay(&item, Lay::Markdown(700.), &Parts::default());
    for (x, y, hit) in [(1., 1., true), (99., 49., true), (120., 20., false), (20., 54., false), (20., 70., false)] {
        assert_eq!(at(&laid, x, y).is_some(), hit, "{x} {y}");
        assert!(at(&laid, x, y).is_none_or(|on| matches!(on, Hit::Picture(id, 0) if id == "a")));
    }
}

/// While an answer is still written a picture stands there as soon as the
/// program tells of it; until then its words are a link.
#[test]
fn a_picture_stands_there_as_soon_as_it_is_told_while_the_answer_goes_on() {
    let half = |text: &str, pictures: &str| {
        let told = J::parse(&format!("[{pictures}]")).unwrap();
        Item::of(J::obj().with("id", "a").with("kind", "text").with("open", true).with("text", text).with("pictures", told), 1).unwrap()
    };
    assert_eq!(stands(&half("![Before](a.png)\n\n![Aft", &there("a.png", 100, 50)), 700.), ["0 0 0 100×50 Before"]);
    assert_eq!(stands(&half("![Before](a.png)\n\n![After](b.png)", &there("a.png", 100, 50)), 700.), ["0 0 0 100×50 Before"]);
    let mut blocks = markdown::parse("![Before](a.png)", true);
    place(&mut blocks, &half("![Before](a.png)", &there("a.png", 100, 50)));
    assert!(matches!(&blocks[..], [Block::Pictures(all)] if all.len() == 1));
}

/// One on the web says whose it is and waits for a press, whatever its chat
/// told of pictures; one that is not to be had over https leads to the browser.
#[test]
fn a_picture_on_the_web_says_whose_it_is_and_waits() {
    let item = Item::of(J::obj().with("id", "a").with("kind", "text").with("text", "![Plan](https://img.example.com/plan.png)\n\n![Old](http://img.example.com/old.png)"), 1).unwrap();
    for room in [700., 200.] {
        let laid = lay(&item, Lay::Markdown(room), &Parts::default());
        let all: Vec<_> = laid.shown.iter().map(|one| (one.words.as_str(), one.web.as_ref().unwrap().does.unwrap())).collect();
        assert_eq!(all.iter().map(|(words, (does, _))| (*words, *does)).collect::<Vec<_>>(), [("Plan", from_web::Does::Load), ("Old", from_web::Does::Browser)]);
        let at = |n: usize| {
            let (_, (_, [x, y, wide, high])) = all[n];
            assert!(x + wide <= room, "{room}");
            super::at(&laid, x + wide / 2., y + high / 2.)
        };
        assert_eq!(at(0), Some(Hit::Load("https://img.example.com/plan.png".into())));
        assert_eq!(at(1), Some(Hit::Link("http://img.example.com/old.png".into())));
    }
}
