use super::super::asking::tests::heard::hears;
use super::super::parts::{Does, Press};
use super::super::view::laid_of;
use super::*;
use crate::app::theme::DARK;
use crate::chat::js::J;

const HELLO: &str = r#"{"hello":1,"epoch":"e1","chat":"c","visuals":true}"#;
const FULL: &str = r#"{"options":[{"id":"mode","value":"full","choices":[{"id":"ask","access":"ask"},{"id":"full","access":"full"}]}]}"#;
const ASKS: &str = r#"{"options":[{"id":"mode","value":"ask","choices":[{"id":"ask","access":"ask"},{"id":"full","access":"full"}]}]}"#;
const PAGE: &str = "a.html";

fn view() -> Frame {
    let all = Rect { x: 0, y: 0, width: 700, height: 400 };
    Frame { area: all, room: all, head: Rect::default(), column: all, feed: all, dock: Rect { y: 400, height: 100, ..all }, strip: Rect::default(), scale: 1., window: 1., line: false, kept: None }
}

fn draw(talk: &mut Talk) {
    let frame = view();
    talk.paint(&frame, &mut Paint { marks: &mut Vec::new(), scale: frame.scale }, &DARK, 0);
}

/// A chat whose one answer shows a page over thirty lines, its agent done.
fn chat(state: &str) -> Talk {
    chat_with(&format!(r#"::moonship-visual{{file=\"{PAGE}\" title=\"Latency\"}}"#), state)
}

/// The same with `shows` there, as it is written on the wire.
fn chat_with(shows: &str, state: &str) -> Talk {
    webs::stand_in();
    let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("c"), true);
    let lines: String = (1..=30).map(|n| format!("\\n\\nLine {n}.")).collect();
    let items = format!(
        r#"{{"id":"t","kind":"turn","at":1,"began":1,"ms":5,"end":"done"}},{{"id":"x","kind":"text","at":2,"turn":"t","text":"Look:\n\n{shows}{lines}"}}"#
    );
    hears(&mut talk, &[HELLO.into(), format!(r#"{{"n":1,"set":[{items}]}}"#), format!(r#"{{"n":2,"ready":true,"state":{state}}}"#)]);
    talk.top = 0.;
    talk.follow = false;
    draw(&mut talk);
    talk
}

/// What was asked for a page and not answered yet.
fn asked(talk: &Talk) -> Vec<(String, J)> {
    talk.asked.iter().filter(|(_, request)| request.str("do") == Some("visual")).cloned().collect()
}

/// Its program answers the one request for a page there is.
fn told(talk: &mut Talk, visual: &str) {
    let all = asked(talk);
    let [(key, _)] = &all[..] else { panic!("asked {all:?}") };
    hears(talk, &[format!(r#"{{"re":"{key}","ok":true,"visual":{visual}}}"#)]);
    draw(talk);
}

fn page(stamp: &str, runs: bool) -> String {
    format!(r#"{{"file":"{PAGE}","stamp":"{stamp}","runs":{runs},"html":"<p>{stamp}"}}"#)
}

/// How wide and how high the page stands in its place; none where its card
/// does.
fn place(talk: &Talk) -> Option<(f64, f64)> {
    let rows = &talk.built.as_ref().unwrap().1.rows;
    rows.iter().filter_map(laid_of).flat_map(|laid| &laid.decos).find_map(|deco| if let Deco::Drawn { width, high, .. } = deco { Some((*width, *high)) } else { None })
}

fn stands(talk: &Talk) -> Option<f64> {
    place(talk).map(|(_, high)| high)
}

/// Where the line that reads `words` is in the view.
fn line(talk: &Talk, words: &str) -> f64 {
    let rows = &talk.built.as_ref().unwrap().1.rows;
    let found = rows.iter().find_map(|row| {
        let line = laid_of(row)?.lines.iter().find(|line| super::super::feed::line_text(line) == words)?;
        Some(row.y + text_top(row) + line.y)
    });
    found.unwrap_or_else(|| panic!("no {words:?}")) - talk.top
}

fn grows(talk: &mut Talk, stamp: &str, high: f64) {
    let (wide, _) = place(talk).unwrap();
    talk.pages.places.spot("x", at(talk)).unwrap().says(stamp, webs::across(wide.round() as i32, 1.), high);
    draw(talk);
}

/// Where the page is written in the answer.
fn at(talk: &Talk) -> usize {
    talk.conv.get("x").unwrap().str("text").find("Latency").unwrap()
}

#[test]
fn a_page_comes_by_itself_and_stands_in_its_place_as_high_as_it_says() {
    let mut talk = chat(ASKS);
    assert_eq!((stands(&talk), asked(&talk).len()), (None, 1));
    // Once is enough.
    draw(&mut talk);
    assert_eq!(asked(&talk).len(), 1);
    told(&mut talk, &page("one", false));
    assert_eq!(stands(&talk), Some(160.));
    let _ = webs::wanted();
    draw(&mut talk);
    let wants = webs::wanted();
    let [want] = &wants[..] else { panic!("{wants:?}") };
    assert_eq!((want.sheet.stamp.as_str(), f64::from(want.at.width), want.at.height, want.seen, want.terminal), ("one", place(&talk).unwrap().0.round(), 160, true, 1));
    grows(&mut talk, "one", 300.);
    assert_eq!(stands(&talk), Some(300.));
}

#[test]
fn what_is_read_stays_where_it_is_as_a_page_over_it_grows() {
    let mut talk = chat(ASKS);
    told(&mut talk, &page("one", false));
    let frame = view();
    talk.scroll(&frame, -350.);
    draw(&mut talk);
    let read = line(&talk, "Line 12.");
    assert!((0. ..400.).contains(&read), "{read}");
    grows(&mut talk, "one", 620.);
    assert_eq!((stands(&talk), line(&talk, "Line 12.").round()), (Some(620.), read.round()));
    // Where somebody is at the page itself its title stays.
    talk.scroll(&frame, 5000.);
    draw(&mut talk);
    let title = line(&talk, "Latency");
    talk.pages.places.spot("x", at(&talk)).unwrap().is_used();
    grows(&mut talk, "one", 200.);
    assert_eq!((stands(&talk), line(&talk, "Latency").round()), (Some(200.), title.round()));
}

/// A page is as high as it is and has nothing to scroll: a link in it to a part
/// of it takes the chat there.
#[test]
fn a_link_to_a_part_of_a_page_takes_the_chat_there() {
    let mut talk = chat(ASKS);
    told(&mut talk, &page("one", false));
    grows(&mut talk, "one", 900.);
    let number = talk.pages.places.spot("x", at(&talk)).unwrap().number();
    talk.page_leads(number, 500.);
    draw(&mut talk);
    let rows = &talk.built.as_ref().unwrap().1.rows;
    let top = rows.iter().find_map(|row| laid_of(row)?.decos.iter().find_map(|deco| if let Deco::Drawn { page, .. } = deco { Some(row.y + text_top(row) + page) } else { None })).unwrap();
    assert_eq!((talk.top.round(), talk.follow), ((top + 500. - 12.).round(), false));
    // Of a page that is not there any more nothing moves.
    talk.page_leads(number + 1000, 0.);
    assert_eq!(talk.top.round(), (top + 500. - 12.).round());
}

/// A script can tell any place what stands in its page: by itself one runs
/// only where its agent does everything unasked anyway.
#[test]
fn a_page_with_a_script_waits_for_somebody_unless_its_agent_has_full_access() {
    let mut talk = chat(ASKS);
    told(&mut talk, &page("one", true));
    assert_eq!((stands(&talk), asked(&talk).len()), (None, 0));
    let _ = webs::wanted();
    draw(&mut talk);
    assert!(webs::wanted().is_empty());
    let shown = Shown { file: PAGE.into(), title: "Latency".into(), at: at(&talk) };
    talk.open_drawn("x", &shown);
    draw(&mut talk);
    assert!(stands(&talk) == Some(160.) && talk.wants.is_empty());
    let mut talk = chat(FULL);
    told(&mut talk, &page("one", true));
    assert_eq!(stands(&talk), Some(160.));
    // It is a card again as that is taken back.
    hears(&mut talk, &[format!(r#"{{"state":{ASKS}}}"#)]);
    draw(&mut talk);
    assert_eq!(stands(&talk), None);
}

#[test]
fn after_a_turn_it_is_asked_whether_a_page_is_another_and_the_one_there_stays_meanwhile() {
    let mut talk = chat(ASKS);
    told(&mut talk, &page("one", false));
    hears(&mut talk, &[r#"{"set":[{"id":"t2","kind":"turn","at":3,"began":3}]}"#.into()]);
    draw(&mut talk);
    assert!(asked(&talk).is_empty());
    hears(&mut talk, &[r#"{"set":[{"id":"t2","kind":"turn","at":3,"began":3,"ms":5,"end":"done"}]}"#.into()]);
    talk.scroll(&view(), 5000.);
    draw(&mut talk);
    let all = asked(&talk);
    assert_eq!(all.iter().map(|(_, request)| request.str("have")).collect::<Vec<_>>(), [Some("one")]);
    assert_eq!(stands(&talk), Some(160.));
    // It is not to be had now, or is the same: nothing changes.
    told(&mut talk, &format!(r#"{{"file":"{PAGE}","why":"gone"}}"#));
    assert_eq!((stands(&talk), asked(&talk).len()), (Some(160.), 0));
}

#[test]
fn one_that_ended_twice_is_opened_again_when_somebody_says_so() {
    let mut talk = chat(ASKS);
    told(&mut talk, &page("one", false));
    let shown = Shown { file: PAGE.into(), title: "Latency".into(), at: at(&talk) };
    assert!(talk.page_pressed("x", &shown).is_some());
    talk.pages.places.spot("x", shown.at).unwrap().ends();
    assert!(talk.page_ended("x", &shown) && talk.page_pressed("x", &shown).is_none());
    talk.page_again("x", &shown);
    assert!(!talk.page_ended("x", &shown));
}

#[test]
fn a_page_written_as_code_stands_in_its_block_where_somebody_has_it_shown() {
    let mut talk = chat_with("```html\\n<!doctype html>\\n<script>1</script><p>Prices\\n```", ASKS);
    let at = talk.conv.get("x").unwrap().str("text").find("<!doctype").unwrap();
    assert_eq!((stands(&talk), asked(&talk).len()), (None, 0));
    let _ = webs::wanted();
    talk.part_pressed("x", &Press::new(Does::Preview, at, ""));
    draw(&mut talk);
    // Nobody is asked for it, and nothing in it runs, whatever its agent may.
    let wants = webs::wanted();
    let [want] = &wants[..] else { panic!("{wants:?}") };
    assert!(!want.sheet.runs && want.sheet.html.contains("script-src 'none'"), "{}", want.sheet.html);
    assert_eq!((stands(&talk), asked(&talk).len()), (Some(160.), 0));
    let (wide, _) = place(&talk).unwrap();
    talk.pages.places.spot("x", at).unwrap().says(&want.sheet.stamp, webs::across(wide.round() as i32, 1.), 240.);
    draw(&mut talk);
    assert_eq!(stands(&talk), Some(240.));
    talk.part_pressed("x", &Press::new(Does::Source, at, ""));
    draw(&mut talk);
    assert_eq!(stands(&talk), None);
}
