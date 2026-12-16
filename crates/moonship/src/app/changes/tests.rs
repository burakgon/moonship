use super::*;
use crate::{
    app::theme::{DARK, LIGHT},
    review::Patch,
};

fn sample() -> Changes {
    let mut ui = Changes::new(4, "/project".into(), Connection::default());
    let file = File {
        path: "src/İş.rs".into(),
        status: 'M',
        staged: false,
        from: None,
    };
    ui.diff = Some(
        Diff::read(Patch {
            file: file.clone(),
            text: "@@ -1,2 +1,2 @@\n-old\n+new\n same\n".into(),
            digest: [42; 32],
        })
        .map(Arc::new)
        .unwrap(),
    );
    ui.list = Some(List {
        root: "/project".into(),
        branch: "work".into(),
        files: vec![file.clone()],
    });
    ui.file = Some(file);
    ui.refilter();
    ui
}

#[test]
fn ties_feedback_to_the_original_patch_and_connection() {
    let mut ui = sample();
    ui.select(2, false);
    ui.select(1, true);
    ui.edit(None);
    ui.review
        .editor
        .as_mut()
        .unwrap()
        .body
        .insert("Is this the intended change?");
    ui.save_note();
    assert_eq!(ui.span(), Some((1, 2)));
    assert_eq!(ui.note_at(2), Some(0));
    let origin = ui.origin();
    let mut books = Notebooks::default();
    books.store(ui);

    let mut different = sample();
    books.restore(&mut different);
    assert!(different.review.notes.is_empty());
    different.connection = origin.connection.clone();
    different.folder = "/other".into();
    books.restore(&mut different);
    assert!(different.review.notes.is_empty());
    different.folder.clone_from(&origin.folder);
    different.id += 1;
    books.restore(&mut different);
    assert!(different.review.notes.is_empty());
    different.id = origin.id;
    Arc::get_mut(different.diff.as_mut().unwrap())
        .unwrap()
        .patch
        .digest = [7; 32];
    books.restore(&mut different);
    assert_eq!(different.note_at(2), None);
    let text = different.words().unwrap();
    assert!(
        text.contains("İş.rs#1 (old)–#1") && text.contains("> +new") && text.contains("intended")
    );
    books.store(different);
    // An Agent has them now. They are gone from the list, and can be
    // brought back.
    books.given(&origin);
    let mut same = sample();
    same.connection = origin.connection;
    books.restore(&mut same);
    assert!(same.review.notes.is_empty() && same.review.given);
    assert_eq!(same.review.removed.len(), 1);
}

#[test]
fn a_full_review_preserves_saved_notes_and_unsaved_text() {
    let mut ui = sample();
    ui.select(1, false);
    ui.edit(None);
    ui.review.editor.as_mut().unwrap().body.insert("Existing");
    ui.save_note();
    ui.select(2, false);
    ui.edit(None);
    ui.review
        .editor
        .as_mut()
        .unwrap()
        .body
        .insert(&"a".repeat(crate::consult::QUESTION));
    ui.save_note();
    assert_eq!(ui.modal, Modal::Edit);
    let e = ui.review.editor.as_ref().unwrap();
    assert!(e.problem.is_some());
    assert_eq!(e.body.field.value.len(), crate::consult::QUESTION);
    assert_eq!(ui.review.notes.len(), 1);
    assert!(ui.words().unwrap().contains("Existing"));
}

#[test]
fn every_control_fits_the_smallest_window_and_hits_its_own_center() {
    use layout::Geometry;
    let mut ui = sample();
    ui.select(2, false);
    ui.edit(None);
    ui.review.editor.as_mut().unwrap().body.insert("Look here");
    ui.save_note();
    ui.edit(Some(0));
    for scale in [1.0_f64, 1.25, 1.45, 1.75, 2.] {
        for (w, h) in [
            (320., 240.),
            (360., 500.),
            (420., 340.),
            (474., 529.),
            (610., 610.),
            (740., 340.),
            (1160., 700.),
        ] {
            for detail in [false, true] {
                let g = Geometry::new(
                    Surface {
                        main: crate::app::sidebar::Rect {
                            x: 0,
                            y: 0,
                            width: (w * scale).round() as i32,
                            height: (h * scale).round() as i32,
                        },
                        panel: None,
                    },
                    scale,
                    detail,
                );
                ui.fit(g);
                ui.find.open = detail;
                ui.find.typing = detail;
                for modal in [
                    Modal::None,
                    Modal::Edit,
                    Modal::Notes,
                    Modal::History,
                    Modal::Confirm,
                ] {
                    ui.modal = modal;
                    let scene = ui.scene(g, if detail { &DARK } else { &LIGHT });
                    for &(a, r) in &scene.hits {
                        let p = g.panel;
                        assert!(
                            r.x >= p.x
                                && r.y >= p.y
                                && r.x + r.width <= p.x + p.width
                                && r.y + r.height <= p.y + p.height,
                            "{a:?} {r:?} in {p:?}"
                        );
                        let center =
                            scene.hit((r.x + r.width / 2) as f64, (r.y + r.height / 2) as f64);
                        assert_eq!(center, Some(a), "{w}×{h} @{scale} {modal:?} {r:?}");
                    }
                }
            }
        }
    }
}
