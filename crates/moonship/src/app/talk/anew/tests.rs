use super::super::asking::tests::heard::hears;
use super::super::composer::Press;
use super::super::feed::Row;
use super::super::view::Frame;
use super::super::{Act, chips};
use super::*;
use crate::app::sidebar::Rect;

/// The program of a chat that begins a new conversation with a message, and
/// one of an older version, which can only be asked for one.
const CAN: &str = r#"{"can":["clear","draft","anew"]}"#;
const COULD: &str = r#"{"can":["clear","draft"]}"#;

/// A chat in which `said` was said and answered.
fn chat(can: &str, said: &[&str]) -> Talk {
    let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("old"), true);
    let items: Vec<String> = said.iter().enumerate().map(|(n, words)| turn(&format!("i{n}"), n as f64 * 10. + 1., words)).collect();
    hears(&mut talk, &[r#"{"hello":1,"epoch":"e1","chat":"c","name":"Claude Code"}"#.into(), format!(r#"{{"n":1,"set":[{}]}}"#, items.join(",")), format!(r#"{{"n":2,"ready":true,"state":{can}}}"#)]);
    talk
}

/// What was said as `words` and its answer.
fn turn(id: &str, at: f64, words: &str) -> String {
    format!(r#"{{"id":"{id}","kind":"user","at":{at},"text":"{words}","state":"sent"}},{{"id":"{id}t","kind":"text","at":{},"text":"You said: {words}"}}"#, at + 1.)
}

/// The line under which another conversation begins.
fn line_at(id: &str, at: f64, of: &str) -> String {
    format!(r#"{{"id":"{id}","kind":"note","at":{at},"tone":"plain","of":"{of}","text":"A new conversation began in the Terminal."}}"#)
}

fn sets(talk: &mut Talk, items: &[String]) {
    hears(talk, &[format!(r#"{{"set":[{}]}}"#, items.join(","))]);
}

/// What was asked of its program, without the keys, the conversation it is
/// for, and what a draft says.
fn asked(talk: &Talk) -> Vec<String> {
    let said = |request: &J| {
        let mut request = request.clone();
        ["key", "for"].iter().for_each(|name| drop(request.remove(name)));
        request.text()
    };
    talk.asked.iter().filter(|(_, request)| request.str("do") != Some("draft")).map(|(_, request)| said(request)).collect()
}

/// What was told last of the field to whoever has this chat elsewhere.
fn told(talk: &Talk) -> J {
    talk.asked.iter().rev().find(|(_, request)| request.str("do") == Some("draft")).map(|(_, request)| request.clone()).unwrap_or_default()
}

fn press_return(talk: &mut Talk) -> bool {
    talk.send(false)
}

const NEXT: &str = "New conversation · Claude Code no longer sees what is above.";

/// `/clear` and New Conversation change nothing by themselves: a line over
/// the field says that the next message begins one, with the way back, and
/// that message asks for both.
#[test]
fn a_new_conversation_waits_for_the_message_that_begins_it() {
    let begins: [fn(&mut Talk); 2] = [
        |talk| {
            talk.composer.set("/clear");
            assert!(!press_return(talk));
        },
        |talk| talk.act(Act::Clear),
    ];
    for begin in begins {
        let mut talk = chat(CAN, &["one"]);
        assert_eq!(talk.anew_words(), None);
        begin(&mut talk);
        assert_eq!((asked(&talk), talk.anew_words().as_deref(), talk.composer.text()), (vec![], Some(NEXT), ""));
        assert!(told(&talk).flag("anew") && talk.notices_height(720., 1.) > 0.);
        // Bring Back: as if it had not been asked for.
        talk.dock_press(Press::NotAnew);
        assert_eq!((asked(&talk), talk.anew_words(), told(&talk).flag("anew")), (vec![], None, false));
        assert_eq!(talk.notices_height(720., 1.), 0.);
        talk.composer.set("and two");
        assert!(press_return(&mut talk));
        assert_eq!(asked(&talk), [r#"{"do":"send","text":"and two","files":[],"when":"now"}"#]);

        // Taken up again, the message begins it.
        talk.asked.clear();
        begin(&mut talk);
        talk.composer.set("first of the new one");
        assert!(press_return(&mut talk));
        assert_eq!(asked(&talk), [r#"{"do":"send","text":"first of the new one","files":[],"when":"now","anew":true}"#]);
        assert_eq!((talk.composer.text(), talk.anew_words()), ("", None));
        // The one after it goes on there.
        talk.composer.set("second of it");
        assert!(press_return(&mut talk));
        assert_eq!(asked(&talk)[1], r#"{"do":"send","text":"second of it","files":[],"when":"now"}"#);
    }
}

/// What stands in the field is the new conversation's, words after the
/// command too: nobody loses them, whichever they do next.
#[test]
fn the_words_in_the_field_are_kept_for_the_new_conversation() {
    let mut talk = chat(CAN, &["one"]);
    talk.composer.set("half a thought");
    talk.act(Act::Clear);
    assert_eq!((talk.composer.text(), talk.anew_words().is_some()), ("half a thought", true));
    talk.dock_press(Press::NotAnew);
    assert_eq!((talk.composer.text(), talk.anew_words()), ("half a thought", None));

    talk.composer.set("/clear and look at the tests");
    assert!(!press_return(&mut talk));
    assert_eq!((asked(&talk), talk.composer.text(), talk.anew_words().is_some()), (vec![], "and look at the tests", true));
}

/// Where nothing was said there is nothing to part from, and one that began
/// a moment ago is as new as another.
#[test]
fn where_nothing_was_said_there_is_no_new_conversation_to_begin() {
    let mut talk = chat(CAN, &[]);
    talk.act(Act::Clear);
    assert_eq!((asked(&talk), talk.anew_words()), (vec![], None));
    let mut talk = chat(CAN, &["one"]);
    sets(&mut talk, &[line_at("note-1", 20., "new")]);
    talk.act(Act::Clear);
    assert_eq!((asked(&talk), talk.anew_words()), (vec![], None));
}

/// An older chat's program begins one only when it is asked for that alone.
#[test]
fn an_older_program_is_asked_for_a_new_conversation_at_once() {
    let mut talk = chat(COULD, &["one"]);
    talk.act(Act::Clear);
    talk.composer.set("/clear");
    assert!(!press_return(&mut talk));
    assert_eq!((asked(&talk), talk.anew_words()), (vec![r#"{"do":"clear"}"#.to_owned(); 2], None));
}

/// It was not begun: the words are back, and they still begin one, so that
/// nobody sends them into the conversation above unawares.
#[test]
fn a_message_that_could_not_begin_one_is_in_the_field_again_and_still_would() {
    let mut talk = chat(CAN, &["one"]);
    talk.act(Act::Clear);
    talk.composer.set("first of the new one");
    assert!(press_return(&mut talk));
    let key = talk.asked.iter().find(|(_, request)| request.str("do") == Some("send")).unwrap().0.clone();
    hears(&mut talk, &[format!(r#"{{"re":"{key}","error":"There is unsent text in the Terminal's own prompt.","offer":"terminal"}}"#)]);
    assert_eq!((talk.composer.text(), talk.anew_words().as_deref()), ("first of the new one", Some(NEXT)));
    assert_eq!(talk.composer.warning.as_deref(), Some("There is unsent text in the Terminal's own prompt."));
}

/// Why it cannot begin now is said before the words leave the field.
#[test]
fn what_forbids_a_new_conversation_is_said_with_the_words_still_in_the_field() {
    let works = r#"{"state":{"can":["clear","draft","anew","queue"],"phase":"working"}}"#;
    let waits = r#"{"state":{"can":["clear","draft","anew","queue"],"queue":["w1"]}}"#;
    let cannot = r#"{"state":{"can":["draft"]}}"#;
    let waiting = r#"{"set":[{"id":"w1","kind":"user","at":40,"text":"later","state":"waiting"}]}"#;
    for (state, why) in [
        (works, &*open::works().why),
        (waits, "A message still waits for the conversation above: send it or take it out first."),
        (cannot, "Claude Code cannot begin a new conversation now."),
    ] {
        let mut talk = chat(CAN, &["one"]);
        talk.act(Act::Clear);
        talk.composer.set("first of the new one");
        hears(&mut talk, &[waiting.into(), state.into()]);
        assert!(!press_return(&mut talk), "{why}");
        assert_eq!((asked(&talk), talk.composer.text(), talk.composer.warning.as_deref()), (vec![], "first of the new one", Some(why)));
        assert_eq!(talk.anew_words().as_deref(), Some(NEXT), "{why}");
        // Back to the one there is, it goes as any message.
        talk.dock_press(Press::NotAnew);
        assert!(press_return(&mut talk), "{why}");
    }
}

/// Begun in the Terminal meanwhile, at the person's own hand: the words that
/// were for a new conversation are for this one, and no second one begins.
#[test]
fn a_new_conversation_begun_in_the_terminal_meanwhile_is_the_one_the_words_go_to() {
    let mut talk = chat(CAN, &["one"]);
    talk.act(Act::Clear);
    talk.composer.set("half a thought");
    sets(&mut talk, &[line_at("note-1", 20., "new")]);
    assert_eq!((talk.composer.text(), talk.anew_words()), ("half a thought", None));
    talk.shows_there("new");
    assert_eq!((talk.composer.text(), talk.session.as_deref()), ("half a thought", Some("new")));

    // The computer named it first.
    let mut talk = chat(CAN, &["one"]);
    talk.act(Act::Clear);
    talk.composer.set("half a thought");
    talk.shows_there("new");
    assert_eq!(talk.composer.text(), "half a thought");
    sets(&mut talk, &[line_at("note-1", 20., "new")]);
    assert_eq!((talk.composer.text(), talk.anew_words()), ("half a thought", None));
}

/// A draft put aside is words; that the next message begins a new
/// conversation is the field's, and stays there.
#[test]
fn a_draft_put_aside_leaves_the_new_conversation_with_the_field() {
    let draft = J::parse(r#"{"text":"later","files":[],"anew":true}"#).unwrap();
    assert!(chips::together(&draft, &J::parse(r#"{"text":"and more"}"#).unwrap()).flag("anew"));
    assert!(!chips::together(&J::parse(r#"{"text":"later"}"#).unwrap(), &J::parse(r#"{"text":"and more"}"#).unwrap()).flag("anew"));
}

/// Begun on a phone and gone on with here, as every draft.
#[test]
fn a_draft_of_another_device_says_that_it_begins_a_new_conversation() {
    let mut talk = chat(CAN, &["one"]);
    let mut told = |more: &str| {
        hears(&mut talk, &[format!(r#"{{"draft":{{"text":"half a thought","files":[],{more}}}}}"#)]);
        talk.heard_draft();
        (talk.composer.text().to_owned(), talk.anew_words())
    };
    assert_eq!(told(r#""at":5,"anew":true"#), ("half a thought".into(), Some(NEXT.into())));
    // Taken back there.
    assert_eq!(told(r#""at":6"#), ("half a thought".into(), None));
}

/// The rows of a feed that say another conversation begins, by their words.
fn drawn(talk: &mut Talk) -> Vec<String> {
    talk.rows(700.).rows.iter().filter_map(|row| if let Body::Divider { label, .. } = &row.body { Some(label.clone()) } else { None }).collect()
}

/// One break where the conversation changed, by what it changed to: none
/// with nothing said over it, and one for several with nothing between.
#[test]
fn a_break_stands_only_between_what_was_said_in_two_conversations() {
    let mut talk = chat(CAN, &[]);
    sets(&mut talk, &[line_at("note-1", 20., "new")]);
    assert!(drawn(&mut talk).is_empty(), "{:?}", drawn(&mut talk));
    let mut talk = chat(CAN, &["one"]);
    sets(&mut talk, &[line_at("note-1", 20., "new")]);
    assert_eq!(drawn(&mut talk), ["New conversation"]);
    sets(&mut talk, &[line_at("note-2", 30., "other")]);
    assert_eq!(drawn(&mut talk), ["Another conversation"]);
    sets(&mut talk, &[turn("j1", 40., "two"), line_at("note-3", 50., "new")]);
    assert_eq!(drawn(&mut talk), ["Another conversation", "New conversation"]);
    // Work that was left going comes back in the new one: what the agent does
    // with it is said under the line, and not with the turn that began it.
    let mut talk = chat(CAN, &["one"]);
    let turn = |id: &str, at: f64, more: &str| format!(r#"{{"id":"{id}","kind":"turn","at":{at},"began":{at},"ms":5,"end":"done"{more}}},{{"id":"{id}t","kind":"text","at":{},"turn":"{id}","text":"Said in {id}."}}"#, at + 1.);
    sets(&mut talk, &[turn("t1", 20., ""), line_at("note-1", 30., "new"), turn("t2", 40., r#","joins":"t1""#)]);
    let rows: Vec<String> = talk.rows(700.).rows.iter().map(|row| row.id.clone()).collect();
    let at = |id: &str| rows.iter().position(|row| row == id).unwrap_or_else(|| panic!("no {id}: {rows:?}"));
    assert!(at("t1t") < at("note-1") && at("note-1") < at("t2t"), "{rows:?}");
}

/// A window with a feed `height` high.
fn frame(height: i32) -> Frame {
    let all = Rect { x: 0, y: 0, width: 700, height };
    Frame { area: all, room: all, head: Rect::default(), column: all, feed: all, dock: Rect { y: height, height: 100, ..all }, strip: Rect::default(), scale: 1., window: 1., line: false, kept: None }
}

/// Where the row of `id` stands in the view.
fn stands(talk: &mut Talk, view: &Frame, id: &str) -> f64 {
    talk.settle(view);
    let top = talk.top;
    talk.rows(700.).rows.iter().find(|row: &&Row| row.id == id).unwrap().y - top
}

/// What was said before is over the view from the first moment: the line is
/// at its top, what is said after it under it, until that fills the view and
/// goes on as in every chat.
#[test]
fn the_new_conversation_has_the_view_to_itself_and_the_one_before_is_over_it() {
    let said: Vec<String> = (0..30).map(|n| format!("words {n}")).collect();
    let said: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut talk = chat(CAN, &said);
    let view = frame(500);
    talk.settle(&view);
    let ends = talk.rows(700.).height;
    assert!(talk.follow && ends > 1000., "{ends}");
    // Begun in the Terminal, with nothing said yet.
    sets(&mut talk, &[line_at("note-1", 1000., "new")]);
    assert_eq!(stands(&mut talk, &view, "note-1"), 0.);
    sets(&mut talk, &[turn("j0", 1001., "first of the new one")]);
    assert_eq!(stands(&mut talk, &view, "note-1"), 0.);
    assert!(stands(&mut talk, &view, "j0") > 0.);
    // A window of another size has it there too.
    let low = frame(260);
    assert_eq!(stands(&mut talk, &low, "note-1"), 0.);
    assert_eq!(stands(&mut talk, &view, "note-1"), 0.);
    // Scrolled up, what was said before is there, and nothing pulls the view
    // back.
    talk.scroll(&view, 300.);
    assert!(!talk.follow);
    assert_eq!(stands(&mut talk, &view, "note-1"), 300.);
    sets(&mut talk, &[turn("j1", 1010., "second of it")]);
    assert_eq!(stands(&mut talk, &view, "note-1"), 300.);
    talk.follow_end();
    assert_eq!(stands(&mut talk, &view, "note-1"), 0.);
    // Long enough, it ends as every conversation does.
    let more: Vec<String> = (2..30).map(|n| turn(&format!("j{n}"), 1010. + f64::from(n) * 10., &format!("more {n}"))).collect();
    sets(&mut talk, &more);
    talk.settle(&view);
    let (height, foot) = (talk.rows(700.).height, talk.rows(700.).foot);
    assert_eq!((talk.top, foot), (height - 500., 0.));
}

/// The first conversation of a chat stands at its foot, as ever.
#[test]
fn a_chat_with_one_conversation_leaves_no_room_under_it() {
    let mut talk = chat(CAN, &["one"]);
    let view = frame(500);
    talk.settle(&view);
    assert_eq!(talk.rows(700.).foot, 0.);
}
