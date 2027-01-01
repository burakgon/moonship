//! Conversations as long as one wishes, for the tests that hold a chat to
//! cost as little however much of it is loaded: they count what is done, and
//! time nothing.

use super::model::Conversation;
use crate::chat::js::{J, LOOKED};

const WORDS: &str = "Boştaki kareler artık **hiçbir şeye** mal olmuyor: each pane keeps a `dirty` flag, set by the parser when a cell changes and cleared once the frame is on the screen, so that a window nothing happens in draws nothing at all.";

/// Step `k` of a turn, in one of four kinds.
pub(super) fn step(id: &str, turn: &str, at: usize, k: usize, state: &str) -> String {
    let out = |n: usize| (0..n).map(|l| format!("src/render.rs:{l}: let dirty = self.panes.iter().any(Pane::dirty);")).collect::<Vec<_>>().join("\\n");
    let does = match k % 4 {
        0 => format!(r#""verb":"read","title":"Read","what":"src/part{k}/render.rs""#),
        1 => format!(r#""verb":"run","title":"Ran","what":"cargo test --offline render::part{k}","ms":4200,"out":"{}""#, out(30)),
        2 => format!(r#""verb":"edit","title":"Edited","what":"src/part{k}/render.rs","add":3,"del":1,"diff":"@@ -1,3 +1,5 @@\n-old line\n+new line\n+another\n+third\n same\n""#),
        _ => format!(r#""verb":"search","title":"Searched","what":"dirty","out":"{}""#, out(12)),
    };
    format!(r#"{{"id":"{id}","kind":"step","turn":"{turn}","at":{at},"state":"{state}",{does}}}"#)
}

/// What the program of a chat says as a window joins it: `said` items in
/// turns that are over, then one that runs, with `live` items and an answer
/// that is written, "x", "It is" so far.
pub(super) fn told(said: usize, live: usize) -> Vec<String> {
    let mut items = Vec::new();
    let mut one = |item: &dyn Fn(usize) -> String| items.push(item(items.len() + 1));
    let now = crate::chat::js::now_ms();
    let turns = said.div_ceil(17);
    for turn in 1..=turns {
        let t = format!("t{turn}");
        one(&|at| format!(r#"{{"id":"u{turn}","kind":"user","at":{at},"text":"Look at part {turn} of it, and mend what is slow there","state":"sent"}}"#));
        one(&|at| format!(r#"{{"id":"{t}","kind":"turn","at":{at},"began":{},"ms":61000,"end":"done","files":2,"add":14,"del":3}}"#, now - 9e6));
        one(&|at| format!(r#"{{"id":"h{turn}","kind":"thought","turn":"{t}","at":{at},"text":"What is slow here? The pane is drawn whole each time.","ms":7000}}"#));
        for k in 0..12 {
            one(&|at| step(&format!("s{turn}-{k}"), &t, at, turn * 12 + k, "done"));
            if k == 5 {
                one(&|at| format!(r#"{{"id":"m{turn}","kind":"text","turn":"{t}","at":{at},"text":"The parser is where it begins. {WORDS}"}}"#));
            }
        }
        one(&|at| format!(r#"{{"id":"a{turn}","kind":"text","turn":"{t}","at":{at},"text":"{WORDS}\n\n- first it reads\n- then it draws `src/render.rs`\n\n```rust\nlet dirty = self.panes.iter().any(Pane::dirty);\n```\n\n{WORDS}"}}"#));
    }
    one(&|at| format!(r#"{{"id":"u","kind":"user","at":{at},"text":"And the last part","state":"sent"}}"#));
    one(&|at| format!(r#"{{"id":"t","kind":"turn","at":{at},"began":{}}}"#, now - 65_000.));
    for k in 0..live {
        if k % 9 == 8 {
            one(&|at| format!(r#"{{"id":"lx{k}","kind":"text","turn":"t","at":{at},"text":"Now the next one, {k}. {WORDS}"}}"#));
        } else {
            one(&|at| step(&format!("l{k}"), "t", at, k, "done"));
        }
    }
    one(&|at| format!(r#"{{"id":"x","kind":"text","turn":"t","at":{at},"text":"It is","open":true}}"#));
    vec![
        r#"{"hello":1,"epoch":"e1","chat":"c","name":"Claude Code","agent":"claude","part":{"from":1,"more":false,"left":{}}}"#.into(),
        format!(r#"{{"n":1,"set":[{}],"state":{{"phase":"working","can":["rewind"],"now":{{"text":"Writing","since":{}}}}}}}"#, items.join(","), now - 3000.),
        r#"{"n":1,"ready":true}"#.into(),
    ]
}

/// The same, as a window holds it.
pub(super) fn held(said: usize, live: usize) -> Conversation {
    let mut held = Conversation::default();
    for line in told(said, live) {
        held.apply(&J::parse(&line).unwrap());
    }
    held
}

/// How often something was looked for in an item, or in what is told, while
/// `does` was done.
pub(super) fn looks(does: impl FnOnce()) -> usize {
    let before = LOOKED.get();
    does();
    LOOKED.get() - before
}

/// The chat of a Terminal can be made by itself on Linux alone.
#[cfg(target_os = "linux")]
pub(super) mod drawn {
    use super::super::asking::tests::heard::hears;
    use super::super::feed::{Act, ROWS, words};
    use super::super::view::{Frame, Point, Talk};
    use super::*;
    use crate::app::card::Paint;
    use crate::app::sidebar::{Rect, Shown};
    use crate::app::theme::DARK;

    /// A pane 1200 x 900 points large with the chat, on a screen twice as dense.
    pub fn frame(talk: &Talk) -> Frame {
        let part = Rect { x: 0, y: 0, width: 2400, height: 1800 };
        let shown = Shown { id: 1, header: Rect { height: 0, ..part }, notice: Rect::default(), room: part, part };
        let (grown, _size) = crate::app::talk::size::grown(2.);
        Frame::of(&shown, (2., grown), |width, room| talk.dock_height(width, grown, room), |_| talk.line_height())
    }

    /// Draws the chat as the window does.
    pub fn draw(talk: &mut Talk) {
        let _size = crate::app::talk::size::held();
        let frame = frame(talk);
        talk.show_found(&frame);
        talk.paint(&frame, &mut Paint { marks: &mut Vec::new(), scale: frame.scale }, &DARK, 0);
        talk.older(&frame);
        // It looks again at once where what was just asked for says so.
        if talk.turns_stand() | talk.earlier_stands() {
            talk.paint(&frame, &mut Paint { marks: &mut Vec::new(), scale: frame.scale }, &DARK, 0);
        }
    }

    pub fn chat(lines: &[String]) -> Talk {
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, None, false);
        hears(&mut talk, lines);
        draw(&mut talk);
        talk
    }

    /// How many rows were built, and how often something was looked for, while
    /// it heard `lines` and was drawn.
    fn costs(talk: &mut Talk, lines: &[String]) -> (usize, usize) {
        let rows = ROWS.get();
        let looks = looks(|| {
            hears(talk, lines);
            draw(talk);
        });
        (ROWS.get() - rows, looks)
    }

    #[test]
    fn a_word_a_second_and_a_step_cost_the_same_however_much_of_a_chat_is_loaded() {
        let all = |said: usize| {
            let mut talk = chat(&told(said, 12));
            talk.conv.later(0.);
            let word = |n: u32, from: usize| format!(r#"{{"n":{n},"grow":{{"id":"x","from":{from},"text":" a word"}}}}"#);
            // Its first word may be the first of it that is built alone.
            costs(&mut talk, &[word(2, 5)]);
            let word = costs(&mut talk, &[word(3, 12)]);
            let begins = costs(&mut talk, &[format!(r#"{{"n":4,"set":[{}]}}"#, step("s", "t", 900_000, 1, "doing"))]);
            talk.conv.later(1000.);
            let second = costs(&mut talk, &[]);
            let still = costs(&mut talk, &[]);
            let far = {
                let frame = frame(&talk);
                talk.scroll(&frame, 700.);
                draw(&mut talk);
                costs(&mut talk, &[r#"{"n":5,"grow":{"id":"x","from":19,"text":" more"}}"#.into()])
            };
            [word, begins, second, still, far]
        };
        let (few, many) = (all(200), all(8_000));
        assert_eq!(few, many);
        let [word, begins, second, still, far] = many;
        // The answer that is written, and nothing else.
        assert_eq!((word.0, far.0, still.0), (1, 1, 0));
        // The turn that runs, and none of those before it.
        assert!(begins.0 < 40 && second.0 < 40, "{begins:?} {second:?}");
    }

    /// What a server answered is one word as long as thousands of lines. It
    /// costs by its length: where each of its lines had all that was left of
    /// it measured, 64 KB held the window up for most of a minute, at each
    /// start and at each other width. Names that lose their middle the same.
    #[test]
    fn a_line_without_a_blank_costs_what_it_is_long() {
        use crate::app::{glyphs::{LONG, Style}, sidebar::list::cut_middle, talk::text::folder};
        let one = |long: usize| (0..).map(|k| format!(r#"{{"id":{},"name":"orbit","tags":["a","b"]}},"#, long + k)).scan(0, |at, one| (*at < long).then(|| (*at += one.len(), one).1)).collect::<String>();
        let message = |kind: &str, long: usize| {
            let item = J::obj().with("id", "x").with("kind", kind).with("at", 3.).with("ms", 9000.).with("text", one(long));
            let item = if kind == "user" { item.with("state", "sent") } else { item.with("turn", "t") };
            let asked = [r#"{"id":"u","kind":"user","text":"Ask it","at":1}"#, r#"{"id":"t","kind":"turn","at":2}"#].map(|line| J::parse(line).unwrap());
            let mut talk = chat(&[r#"{"hello":1,"epoch":"e1","chat":"c","agent":"claude"}"#.into(), J::obj().with("n", 1.).with("set", J::Arr(asked.into_iter().chain([item]).collect())).text(), r#"{"ready":true}"#.into()]);
            // A thought shows its words once it is open.
            talk.opened.toggle(&Act::Thought("x".into()));
            draw(&mut talk);
        };
        let name = |long: usize| format!("/work/{long}/{}", "ab-".repeat(long / 3));
        let ways: [(&str, &dyn Fn(usize)); 5] = [
            ("a message", &|long| message("user", long)),
            ("an answer", &|long| message("text", long)),
            ("a thought", &|long| message("thought", long)),
            ("a folder", &|long| drop(folder(&name(long), Style::Message, 300.))),
            ("a branch", &|long| drop(cut_middle(Style::Note, &name(long), 300, 2.))),
        ];
        for (what, shows) in ways {
            let costs = |long: usize| {
                let before = LONG.get();
                shows(long);
                LONG.get() - before
            };
            let (short, long) = (costs(4 << 10), costs(32 << 10));
            assert!(short > 0 && long < short * 16, "{what}: of 4 KB {short} letters were measured, and of 32 KB {long}");
        }
    }

    /// What is in view, and how far from its top.
    pub fn in_view(talk: &Talk) -> Vec<(String, u8, i64)> {
        let (top, room) = (talk.top, frame(talk).height());
        let rows = &talk.built.as_ref().unwrap().1.rows;
        rows.iter().filter(|row| row.y + row.height > top && row.y < top + room).map(|row| (row.id.clone(), row.part, (row.y - top).round() as i64)).collect()
    }

    fn held(talk: &Talk) -> (usize, usize) {
        (talk.conv.items.len(), talk.messages.count())
    }

    /// The page before what is held, as the program tells it of `all`.
    fn page(talk: &mut Talk, all: &[J], count: usize) {
        let first = talk.conv.first().unwrap();
        let (id, at) = (first.id.clone(), first.at);
        let before = all.partition_point(|item| item.num("at").unwrap() < at);
        let items = &all[before.saturating_sub(count)..before];
        let key = talk.ask(J::obj().with("do", "page").with("before", id));
        talk.earlier.awaits(&key);
        let part = J::obj().with("from", items[0].num("at").unwrap()).with("left", J::obj());
        hears(talk, &[J::obj().with("re", key).with("items", J::Arr(items.to_vec())).with("more", before > count).with("part", part).text()]);
        draw(talk);
    }

    #[test]
    fn what_was_said_long_ago_goes_once_the_end_is_read_and_comes_again_as_somebody_goes_back() {
        let mut talk = chat(&told(2_000, 12));
        let all: Vec<J> = talk.conv.items.iter().map(|item| item.j.clone()).collect();
        let (was, seen) = (held(&talk), in_view(&talk));
        draw(&mut talk);
        assert_eq!(held(&talk), was, "somebody may only look at the end on their way");
        let read = |talk: &mut Talk| {
            talk.place.read_on();
            draw(talk);
            draw(talk);
        };
        // Not under somebody who reads further up, nor while words are chosen
        // or looked for.
        let scale = frame(&talk);
        talk.scroll(&scale, 400.);
        read(&mut talk);
        assert_eq!(held(&talk), was);
        talk.scroll(&scale, -400.);
        talk.selection = Some((Point { row: 0, line: 0, char: 0 }, Point { row: 1, line: 0, char: 0 }));
        read(&mut talk);
        assert_eq!(held(&talk), was);
        talk.selection = None;
        // Then what is far goes: every message of the person's is known
        // still, and nothing in view moved.
        read(&mut talk);
        let (items, messages) = held(&talk);
        assert!((300..330).contains(&items) && messages == was.1 && talk.conv.more, "{items} {messages}");
        assert_eq!(in_view(&talk), seen);
        // Somebody goes back: what they read stays where it is as each page
        // comes over it, up to the very first.
        talk.scroll(&scale, 1e6);
        while talk.conv.more {
            draw(&mut talk);
            let read = in_view(&talk);
            page(&mut talk, &all, 200);
            assert_eq!(in_view(&talk).iter().filter(|row| read.contains(row)).count(), read.len());
        }
        assert_eq!((held(&talk), talk.messages.held.len()), (was, was.1));
        // The end again, and what comes meanwhile is told of as before.
        talk.follow_end();
        draw(&mut talk);
        read(&mut talk);
        assert_eq!((held(&talk), in_view(&talk)), ((items, messages), seen));
    }

    /// Ten of them open all day hold little more than what was said last in
    /// each.
    #[test]
    fn a_chat_out_of_sight_keeps_a_small_part_and_stands_where_it_stood_as_it_is_seen_again() {
        let heavy = |talk: &Talk| talk.conv.items.iter().map(|item| item.j.weight()).sum::<usize>();
        for (said, live) in [(3_000, 12), (100, 2_000)] {
            // The end, and some way up from it.
            for up in [0., 900., 9_000.] {
                let mut talk = chat(&told(said, live));
                let scale = frame(&talk);
                talk.scroll(&scale, up);
                draw(&mut talk);
                let (seen, was, runs) = (in_view(&talk), heavy(&talk), talk.conv.running().unwrap().id.clone());
                talk.rest();
                talk.slims();
                let now = heavy(&talk);
                assert!(talk.built.is_none() && talk.conv.running().unwrap().id == runs, "{said} {live} {up}");
                assert!(now < 320 << 10 || up > 0. && now < was, "{said} {live} {up}: {now} of {was}");
                draw(&mut talk);
                assert_eq!(in_view(&talk), seen, "{said} {live} {up}");
            }
        }
    }

    /// Two windows that hear the same for as long as it goes, of which one
    /// builds all of its rows each time: what is in them, what is read and
    /// what is chosen is the same in both, whatever comes, ends, opens and
    /// goes on.
    #[test]
    fn what_is_built_anew_alone_is_as_if_all_of_it_were() {
        for seed in 1..=12u64 {
            let lines = told(60, 9);
            let (mut a, mut b) = (chat(&lines), chat(&lines));
            // The clocks of both stand at the same.
            let now = a.conv.now();
            [&mut a, &mut b].into_iter().for_each(|talk| talk.conv.stands_at(now));
            let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut next = |most: usize| {
                state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                (state >> 33) as usize % most
            };
            let (mut n, mut at, mut steps, mut texts) = (1, 900_000, Vec::<(String, usize)>::new(), vec![("x".to_owned(), 5usize)]);
            // The turn that runs, the first of those it is one with, and
            // where it is to come, where that is not told yet.
            let (mut turn, mut first, mut comes) = ("t".to_owned(), "t".to_owned(), None::<usize>);
            for round in 0..160 {
                n += 1;
                at += 1;
                let mut lines = Vec::new();
                match next(18) {
                    // An answer or a thought goes on, or another begins.
                    0..=4 => {
                        let k = next(texts.len());
                        let add = [" kareler artık", " a word", r"\n\nAnd then **more** of it", " `src/render.rs`"][next(4)];
                        lines.push(format!(r#"{{"n":{n},"grow":{{"id":"{}","from":{},"text":"{add}"}}}}"#, texts[k].0, texts[k].1));
                        texts[k].1 += crate::chat::js::utf16(&add.replace(r"\n", " "));
                    }
                    5 => {
                        let kind = ["text", "thought"][next(2)];
                        let inside = steps.first().filter(|_| next(3) == 0).map_or(String::new(), |(id, _)| format!(r#","in":"{id}""#));
                        let begun = ["", "So"][next(2)];
                        lines.push(format!(r#"{{"n":{n},"set":[{{"id":"y{round}","kind":"{kind}","turn":"{turn}","at":{at},"text":"{begun}","open":true{inside}}}]}}"#));
                        texts.push((format!("y{round}"), begun.len()));
                    }
                    // A step begins, writes and ends; some are of a sub-agent.
                    6..=8 => {
                        let agent = next(4) == 0;
                        let inside = steps.iter().find(|(id, _)| id.starts_with('g')).filter(|_| next(2) == 0).map_or(String::new(), |(id, _)| format!(r#","in":"{id}""#));
                        let id = format!("{}{round}", if agent { "g" } else { "s" });
                        let verb = if agent { "agent" } else { ["run", "read", "edit"][next(3)] };
                        lines.push(format!(r#"{{"n":{n},"set":[{{"id":"{id}","kind":"step","turn":"{turn}","at":{at},"verb":"{verb}","title":"Does","what":"src/a{round}.rs","state":"doing","began":{}{inside}}}],"state":{{"phase":"working","can":["rewind"],"now":{{"text":"Does {round}","since":{},"item":"{id}"}}}}}}"#, a.conv.now(), a.conv.now()));
                        steps.push((id, at));
                    }
                    9 if !steps.is_empty() => {
                        let (id, _) = &steps[next(steps.len())];
                        let long = a.conv.get(id).map_or(0, |item| crate::chat::js::utf16(item.str("out")));
                        lines.push(format!(r#"{{"n":{n},"grow":{{"id":"{id}","from":{long},"out":"line {round}\n"}}}}"#));
                    }
                    10 | 11 if !steps.is_empty() => {
                        let (id, at) = steps.remove(next(steps.len()));
                        let was = a.conv.get(&id).unwrap().j.clone().with("state", ["done", "failed"][next(2)]).with("ms", 4000.);
                        assert_eq!(was.num("at"), Some(at as f64));
                        lines.push(format!(r#"{{"n":{n},"set":[{}]}}"#, was.text()));
                    }
                    12 => {
                        // Seconds pass.
                        for talk in [&mut a, &mut b] {
                            talk.conv.later(1000. * (1 + round % 3) as f64);
                        }
                    }
                    13 => {
                        // Somebody reads further up, or goes back to the end.
                        let by = [400., 2500., -900., -1e6][next(4)];
                        for talk in [&mut a, &mut b] {
                            let frame = frame(talk);
                            talk.scroll(&frame, by);
                        }
                    }
                    14 => {
                        // And opens or folds something, of what is there.
                        let acts: Vec<Act> = a.built.as_ref().unwrap().1.rows.iter().filter_map(|row| row.act.clone()).filter(|act| matches!(act, Act::Turn(_) | Act::Run(_) | Act::Step(_) | Act::Thought(_) | Act::Whole(_))).collect();
                        if !acts.is_empty() {
                            let act = &acts[next(acts.len())];
                            for talk in [&mut a, &mut b] {
                                talk.hold_pressed(act);
                                talk.opened.toggle(act);
                            }
                        }
                    }
                    15 => {
                        // Words are chosen, from one row to another.
                        let rows = a.built.as_ref().unwrap().1.rows.len();
                        let (from, to) = (next(rows), next(rows));
                        for talk in [&mut a, &mut b] {
                            talk.selection = Some((Point { row: from.min(to), line: 0, char: 0 }, Point { row: from.max(to), line: 0, char: 0 }));
                        }
                    }
                    // The turn ends, and the agent goes on: by itself, with
                    // that turn, or for something else. What it does may be
                    // told before the turn that is done in.
                    16 => match comes.take() {
                        None => {
                            let over = a.conv.get(&turn).unwrap().j.clone().with("end", "done").with("ms", 4000.);
                            let over = if next(2) == 0 { over.with("waits", J::obj().with("agents", 1.)) } else { over };
                            let why = format!(r#"{{"id":"w{round}","kind":"note","at":{at},"of":"why","tone":"plain","text":"“Part {round}” ended."}}"#);
                            lines.push(format!(r#"{{"n":{n},"set":[{},{why}]}}"#, over.text()));
                            (turn, comes) = (format!("t{round}"), Some(at));
                        }
                        Some(after) => {
                            let joins = if next(3) > 0 { format!(r#","joins":"{first}""#) } else { String::new() };
                            if joins.is_empty() {
                                first = turn.clone();
                            }
                            lines.push(format!(r#"{{"n":{n},"set":[{{"id":"{turn}","kind":"turn","at":{after}.5,"began":{now}{joins}}}]}}"#));
                        }
                    },
                    _ => {
                        // Another program is in front, and the chat again.
                        for talk in [&mut a, &mut b] {
                            talk.looked_at(round % 2 == 0);
                        }
                    }
                }
                for talk in [&mut a, &mut b] {
                    hears(talk, &lines);
                }
                b.conv.all_anew();
                draw(&mut a);
                draw(&mut b);
                let stands = |talk: &Talk| {
                    let (_, built) = talk.built.as_ref().unwrap();
                    let rows: Vec<_> = built.rows.iter().map(|row| (row.id.clone(), row.part, row.y.round() as i64, words(row))).collect();
                    (rows, talk.follow, talk.selection.clone())
                };
                assert!((a.top - b.top).abs() < 0.5, "seed {seed}, round {round}: {} and {}", a.top, b.top);
                let (mine, all) = (stands(&a), stands(&b));
                if let Some(k) = (0..mine.0.len().max(all.0.len())).find(|&k| mine.0.get(k) != all.0.get(k)) {
                    let near = |talk: &Talk| talk.built.as_ref().unwrap().1.near.clone();
                    panic!("seed {seed}, round {round}, row {k}: {:?}, not {:?}; near {:?} and {:?} at {} after {lines:?}", mine.0.get(k), all.0.get(k), near(&a), near(&b), a.top);
                }
                assert_eq!((mine.1, mine.2), (all.1, all.2), "seed {seed}, round {round}");
            }
        }
    }
}
