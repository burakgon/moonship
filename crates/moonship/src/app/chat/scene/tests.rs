use super::*;
use crate::app::theme::DARK;

fn conversation() -> Thread {
    let mut t = Thread::new(3, false);
    let answer = (1..=60)
        .map(|i| {
            format!(
                "{i}. Keep the selected tab on the same project when the other project has a task with the same title."
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    t.turns.push(Turn {
        id: "test".into(),
        terminal: 3,
        number: 1,
        depth: 0,
        user: true,
        unread: false,
        ran: true,
        history_shortened: false,
        question: consult::Question {
            agent: "codex".into(),
            text: "Check navigation".into(),
            ..Default::default()
        },
        state: State::Answered,
        answers: 0,
        answer,
    });
    t
}

fn show(t: &Thread, width: i32, scale: f64) -> Scene {
    let part = rect(0, 0, (width as f64 * scale) as i32, (480. * scale) as i32);
    let shown = Shown {
        id: 3,
        part,
        header: rect(0, 0, part.width, 0),
        room: part,
    };
    t.scene(&shown, scale, &DARK, true)
}

#[test]
fn reading_an_answer_keeps_the_same_line_across_width_and_scale_changes() {
    let mut t = conversation();
    let initial = show(&t, 350, 2.);
    let y = t
        .transcript
        .borrow()
        .rows
        .iter()
        .find(|r| matches!(&r.body, Content::Answer(line) if line.source == 21 && line.first))
        .unwrap()
        .y;
    t.scroll_to(f64::from(y) + 6., initial.limit);
    for (width, scale) in [(350, 2.), (880, 2.), (560, 1.), (350, 2.)] {
        let g = show(&t, width, scale);
        let lines = t.transcript.borrow();
        let first = lines.rows.iter().find(|r| r.y + r.h > g.offset as i32).unwrap();
        let Content::Answer(line) = &first.body else {
            panic!("The answer was lost")
        };
        assert_eq!(line.source, 21, "width {width}, scale {scale}");
        assert_eq!(g.offset - f64::from(first.y), 3. * scale);
    }
}

#[test]
fn latest_never_covers_the_conversation_or_another_control() {
    let mut t = conversation();
    let initial = show(&t, 350, 1.);
    t.scroll_to(100., initial.limit);
    for (state, edits) in [
        (State::Answered, false),
        (State::Answered, true),
        (State::NeedsInput, true),
    ] {
        t.turns[0].state = state;
        t.turns[0].question.task = edits;
        t.edits = edits;
        for width in [240, 260, 320, 560, 880] {
            let g = show(&t, width, 1.);
            let (_, jump) = g
                .hits
                .iter()
                .find(|(a, _)| *a == Action::Latest)
                .unwrap_or_else(|| panic!("No jump at {width}, {state:?}, edit {edits}"));
            let overlaps = |r: &Rect| {
                r.x < jump.x + jump.width
                    && r.x + r.width > jump.x
                    && r.y < jump.y + jump.height
                    && r.y + r.height > jump.y
            };
            assert!(!overlaps(&g.feed), "width {width}");
            assert!(!overlaps(&g.field.unwrap()));
            for (a, r) in &g.hits {
                assert!(*a == Action::Latest || !overlaps(r), "width {width}, control {a:?}");
            }
        }
    }
}

#[test]
fn wrapping_a_long_paragraph_keeps_the_word_and_the_turn_in_view() {
    let mut t = conversation();
    let mut turn = t.turns[0].clone();
    turn.number = 2;
    turn.id = "next".into();
    turn.answer = "İstanbul — 画面 — scroll through this answer. ".repeat(140);
    t.turns.push(turn);
    let g = show(&t, 340, 1.);
    let (start, y) = t
        .transcript
        .borrow()
        .rows
        .iter()
        .find_map(|r| match &r.body {
            Content::Answer(l) if r.i == 1 && l.start > 1024 => Some((l.start, r.y)),
            _ => None,
        })
        .unwrap();
    t.scroll_to(f64::from(y), g.limit);
    let g = show(&t, 800, 1.);
    {
        let rendered = t.transcript.borrow();
        let row = rendered.rows.iter().find(|r| r.y == g.offset as i32).unwrap();
        assert_eq!(row.i, 1);
        let Content::Answer(l) = &row.body else {
            panic!("Not the answer")
        };
        assert!((l.start..l.start + l.text.len()).contains(&start));
    }
    t.turns.remove(0);
    t.transcript.get_mut().reset();
    let g = show(&t, 340, 1.);
    let rendered = t.transcript.borrow();
    let row = rendered.rows.iter().find(|r| r.y == g.offset as i32).unwrap();
    let Content::Answer(l) = &row.body else {
        panic!("Not the answer")
    };
    assert_eq!(l.start, start);
}

#[test]
fn a_long_question_and_its_reply_have_separate_reading_positions() {
    let mut t = conversation();
    t.turns[0].question.text = t.turns[0].answer.clone();
    let g = show(&t, 320, 1.);
    let offset = |t: &Thread| {
        let lines = t.transcript.borrow();
        let row = &lines.rows[0];
        let Content::Question { lines, .. } = &row.body else {
            panic!("Missing question")
        };
        let index = lines.iter().position(|l| l.source == 36 && l.first).unwrap();
        f64::from(row.y + 8) + index as f64 * 22.
    };
    t.scroll_to(offset(&t), g.limit);
    let wider = show(&t, 810, 1.);
    assert_eq!(wider.offset, offset(&t));
    t.scroll_to(wider.limit, wider.limit);
    let new = show(&t, 400, 1.);
    assert_eq!(new.offset, new.limit);
    assert!(!new.hits.iter().any(|(a, _)| *a == Action::Latest));
}
