use super::*;
use crate::app::{multiline, theme::DARK};

fn issue(width: i32, state: &str, repo: &str, confirming: bool) -> Scene {
    let n = 12345678;
    let mut bar = Bar::new(Default::default());
    bar.projects.preview(std::iter::once((1, 1, "/Orbit".into())));
    let ws = &mut bar.projects.workspaces[0];
    ws.issue = format!("{repo}#{n}");
    let mut pages = Pages::default();
    let tasks = &mut pages.tasks;
    tasks.workspace = Some(ws.id.clone());
    tasks.repo = repo.into();
    tasks.items.push(Item {
        number: n,
        pr: false,
        title: "Keep the first workspace".into(),
        state: state.into(),
        url: crate::projects::github_url(repo, "issue", n).unwrap(),
        author: String::new(),
    });
    tasks.selected = Some(n);
    tasks.confirming = confirming.then_some(n);
    let mut scene = Scene::new(rect(0, 0, width, 380), 1.);
    scene.tasks(&pages, &bar, &DARK, scene.area, "Workstation");
    scene
}

#[test]
fn issue_action_keeps_its_meaning_at_each_label_breakpoint() {
    for (state, verb) in [("open", "Close"), ("closed", "Reopen")] {
        for width in [315, 345, 346, 348, 349, 350, 352, 445, 450, 455, 460, 465, 470, 540, 870] {
            let scene = issue(width, state, "team/Orbit", false);
            let (_, button) = scene
                .hits
                .iter()
                .find(|(a, _)| matches!(a, Action::Task(_, Intent::Change)))
                .unwrap();
            assert!(
                scene.marks.iter().any(|m| matches!(m,
                    Mark::Label { text, x, y, .. } if button.contains(*x as f64, *y as f64) && text.starts_with(verb)
                )),
                "expected {verb} at {width} pt"
            );
        }
    }
}

#[test]
fn issue_confirmation_identifies_the_number_and_full_repository_without_clipping() {
    let repo = format!("{}/{}-desktop", "w".repeat(39), "x".repeat(92));
    for width in [315, 352, 460, 540, 870] {
        let scene = issue(width, "open", &repo, true);
        let mut visible = String::new();
        for mark in &scene.marks {
            if let Mark::Label { text, width, .. } = mark
                && multiline::width(text) <= f64::from(*width)
            {
                visible.push_str(text);
            }
        }
        assert!(
            visible.contains("Close issue #12345678 on GitHub?")
                && visible.contains("Workstation")
                && visible.contains(&repo),
            "missing GitHub target at {width} pt: {visible}"
        );
    }
}
