//! What is kept of updates, whatever was asked for and came of it.
use super::*;
use crate::projects::reads_back::{Dice, ODD};

/// Updates as people and this computer begin, leave and try them again, in
/// any order: what is written reads back in the Core that goes on, and after
/// a restart of the computer nothing that ended is another and nothing that
/// was cut runs.
#[test]
fn whatever_becomes_of_updates_reads_back() {
    let mut dice = Dice(0x0bad_cafe_1357_9bdf);
    let (mut book, mut fullest) = (Book::default(), 0);
    let asked = |dice: &mut Dice| {
        let profile = format!("{}@{}", dice.of(&["claude", "codex", "pi"]), dice.of(&ODD));
        let entry = Entry {
            kind: dice.of(&[Kind::Update, Kind::Install, Kind::Moonship]),
            profiles: if dice.roll(2) == 0 { vec![profile.clone()] } else { vec![profile.clone(), dice.of(&ODD).into()] },
            title: dice.of(&ODD).into(),
            from: dice.of(&["", "0.178.0"]).into(),
            to: format!("0.179.{}", dice.roll(3)),
            beside: dice.roll(2) == 0,
            now: dice.roll(2) == 0,
            on: dice.of(&["", "", "Mac mini", "büro \"2\""]).into(),
            profile,
            ..Entry::default()
        };
        Entry::from_asked(&entry.asked()).unwrap()
    };
    for step in 0..4_000_u64 {
        let ids: Vec<u32> = book.entries.iter().map(|entry| entry.id).collect();
        let id = if ids.is_empty() { 7 } else { dice.of(&ids) };
        match dice.roll(12) {
            0 | 1 => drop(book.start((0..1 + dice.roll(3)).map(|_| asked(&mut dice)).collect())),
            2 | 3 => drop(book.found((0..1 + dice.roll(3)).map(|_| asked(&mut dice)).collect())),
            4..=6 => {
                let state = [State::Runs, State::Asks(dice.of(&ODD).into()), State::Quiet(3), State::Done, State::Failed(dice.of(&ODD).into()), State::Cut(String::new())][dice.roll(6)].clone();
                book.settle(id, state, 1_800_000_000 + step);
                if let Some(entry) = book.get_mut(id) {
                    (entry.terminal, entry.shown, entry.window, entry.kept) = (Some(dice.roll(90) as u32), dice.roll(2) == 0, dice.roll(2) == 0, dice.roll(3));
                }
            }
            7 => drop(book.next(|_| step as usize % 3)),
            8 => drop(book.away((step % 2 == 0).then_some(id))),
            9 => drop(book.again(id)),
            10 => drop(book.out(id)),
            _ => book.leave(id),
        }
        fullest = fullest.max(book.entries.len());
        let text = book.text((7, 7), 99);
        assert!(text.len() < 1 << 20, "step {step}: {} bytes", text.len());
        assert_eq!(Book::of_text(&text, (7, 7), 99).as_ref(), Some(&book), "step {step}");
        let next = Book::of_text(&text, (8, 8), 99 + 2 * SAME_BOOT).unwrap();
        assert!(next.entries.iter().all(|entry| entry.state.over() && entry.terminal.is_none()), "step {step}");
        for was in book.entries.iter().filter(|entry| matches!(entry.state, State::Failed(_) | State::Cut(_))) {
            assert!(next.get(was.id).is_some_and(|entry| entry.state == was.state && entry.profile == was.profile), "step {step}: {was:?}");
        }
        let mut numbers: Vec<u32> = book.entries.iter().map(|entry| entry.id).collect();
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.len(), book.entries.len(), "step {step}: two with one number");
    }
    assert!(fullest > 5, "{fullest}");
}
