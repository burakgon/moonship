//! What is kept of a pull request, where its file is not read for a moment or
//! grows with every push.
use super::*;
use crate::projects::reads_back::{Dice, ODD, apart, unread_for_a_moment};
use crate::projects::host::{Check, Comment, Thread};

const REPO: &str = "team/Orbit";

/// The pull request as it stands after `push` pushes, `failing` of its checks
/// red.
fn after(push: usize, failing: usize) -> Page {
    Page {
        id: "PR_1".into(),
        number: 12,
        title: "Search".into(),
        url: "https://github.com/team/Orbit/pull/12".into(),
        state: "open",
        head: format!("{push:040x}"),
        mergeable: "yes",
        review: "none",
        viewer: "alex".into(),
        host: "GitHub",
        checks: (1..=failing).map(|n| Check { name: format!("CI / test (ubuntu-24.04, node 22, shard {n}/{failing})"), state: "failing", ..Check::default() }).collect(),
        ..Page::default()
    }
}

/// A person said of one pull request what its agent is told. As many checks
/// fail at every push as GitHub is asked for, and the watcher notes what it
/// told of them.
#[test]
fn what_a_person_chose_for_a_pull_request_outlives_many_pushes_with_many_failing_checks() {
    apart(module_path!(), "what_a_person_chose_for_a_pull_request_outlives_many_pushes_with_many_failing_checks", |_| {
        let id = "a".repeat(32);
        Note::seen(&id, REPO, "topic", &after(0, 100), true).unwrap();
        Note::change(&id, |note| {
            note.tell = "everything".into();
            true
        })
        .unwrap();
        for push in 1..=20 {
            let page = after(push, 100);
            let note = Note::seen(&id, REPO, "topic", &page, true).unwrap();
            let keys = waiting(&page, &note, false, "everything");
            // As `look` notes what it told.
            Note::change(&id, |note| {
                note.tell_of(&keys);
                true
            })
            .unwrap();
            let kept = Note::read(&id).map(|note| note.tell);
            assert_eq!(kept.as_deref(), Some("everything"), "after {push} pushes");
        }
    });
}

/// The same where the file is not read at one look of the watcher, which
/// comes every two minutes.
#[test]
fn what_a_person_chose_for_a_pull_request_outlives_a_moment_in_which_it_could_not_be_read() {
    apart(module_path!(), "what_a_person_chose_for_a_pull_request_outlives_a_moment_in_which_it_could_not_be_read", |lab| {
        let id = "a".repeat(32);
        Note::seen(&id, REPO, "topic", &after(0, 1), true).unwrap();
        Note::change(&id, |note| {
            note.tell = "off".into();
            true
        })
        .unwrap();
        unread_for_a_moment(&lab.join(format!("state/restore.projects.{id}.pull")), || drop(Note::seen(&id, REPO, "topic", &after(1, 1), true)));
        assert_eq!(Note::read(&id).map(|note| note.tell).as_deref(), Some("off"));
    });
}

/// Whatever is written on a pull request, and whatever a person does with it.
/// Few of its checks fail: what many of them make of the note is said above.
#[test]
fn whatever_is_noted_of_a_pull_request_reads_back() {
    apart(module_path!(), "whatever_is_noted_of_a_pull_request_reads_back", |_| {
        crate::restore::steps::leave_unflushed();
        let mut dice = Dice(0x9a11_0f0e_5711_2027);
        let id = "b".repeat(32);
        let mut comments: Vec<Comment> = Vec::new();
        for step in 0..1_500 {
            for _ in 0..dice.roll(4) {
                comments.push(Comment { id: format!("PRRC_kwDOAbCdEf{:010x}", comments.len()), author: dice.of(&["alex", "kim", "review-bot[bot]"]).into(), body: dice.of(&ODD).into(), at: step, role: dice.of(&["", "", "member"]), ..Comment::default() });
            }
            let page = Page {
                number: if dice.roll(200) == 0 { 13 } else { 12 },
                title: dice.of(&ODD).repeat(1 + dice.roll(4)),
                branch: "topic".into(),
                fork: dice.roll(300) == 0,
                state: if dice.roll(20) == 0 { dice.of(&["draft", "merged", "closed"]) } else { "open" },
                mergeable: dice.of(&["yes", "no", "unknown"]),
                review: dice.of(&["none", "approved", "changes", "required"]),
                comments: comments.clone(),
                threads: vec![Thread { id: "PRRT_1".into(), path: dice.of(&ODD).into(), comments: comments[..comments.len().min(9)].to_vec(), resolved: dice.roll(2) == 0, ..Thread::default() }],
                queue: dice.roll(3) as u64,
                checks: (0..dice.roll(5)).map(|n| Check { name: format!("{} {n}", dice.of(&ODD)), state: dice.of(&["failing", "passing"]), ..Check::default() }).collect(),
                ..after(step as usize / 3, 0)
            };
            let strangers: Vec<String> = comments.iter().rev().take(40).map(|comment| comment.id.clone()).collect();
            let (word, level) = (dice.of(&ODD), dice.of(&["", "off", "failures", "everything"]));
            let what = dice.roll(6);
            let noted = match what {
                0 | 1 => Some(Note::seen(&id, REPO, "topic", &page, what == 0).unwrap()),
                2 => {
                    Note::looked(&id, REPO, "topic", &page);
                    None
                }
                3 => Note::change(&id, |note| {
                    note.hand(strangers.clone());
                    note.untold = word.into();
                    true
                })
                .unwrap(),
                4 => Note::change(&id, |note| {
                    note.show(strangers.clone());
                    (note.tell, note.watch) = (level.into(), word.len() > 4);
                    true
                })
                .unwrap(),
                // As `look` notes what it told, or could not tell.
                _ => Note::change(&id, |note| {
                    let keys = waiting(&page, note, false, "everything");
                    note.missed.clone_from(&keys);
                    note.tell_of(&keys);
                    true
                })
                .unwrap(),
            };
            let kept = Note::read(&id);
            assert!(step < 9 || kept.is_some() || what == 2, "step {step}: {what}");
            if noted.is_some() {
                assert_eq!(kept, noted, "step {step}: {what}");
            }
        }
        let note = Note::read(&id).unwrap();
        assert!(note.said.len() == 300 && comments.len() > 1_000, "{} of {}", note.said.len(), comments.len());
    });
}
