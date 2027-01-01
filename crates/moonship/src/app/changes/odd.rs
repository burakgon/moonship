//! The changes of a project in the panel, which stays open over a restart:
//! whatever Git prints of them and however a file is called, they are drawn.

use super::*;
use crate::app::dice::{Dice, plays, reached};
use crate::app::talk::odd::{shell, text};
use crate::app::theme::DARK;
use crate::review::Patch;

/// What Git might print of one file, and what it never would.
fn patch(dice: &mut Dice) -> String {
    let mut all = String::new();
    if dice.one_in(3) {
        all += "diff --git a/x b/x\nindex 1..2 100644\n--- a/x\n+++ b/x\n";
    }
    for _ in 0..dice.below(5) {
        if !dice.one_in(9) {
            let mut number = || match dice.below(14) {
                0 => u64::from(u32::MAX),
                1 => u64::from(u32::MAX) + 1,
                2 => 0,
                _ => dice.below(3000) as u64,
            };
            let (old, new, went, came) = (number(), number(), number(), number());
            let of = if dice.one_in(2) { dice.word().replace('\n', " ") } else { String::new() };
            all += &format!("@@ -{old},{went} +{new},{came} @@ {of}\n");
        }
        for _ in 0..dice.below(30) {
            let sign = *dice.pick(&["+", "-", " ", " ", "+", "-", "\\ ", ""]);
            let line = match dice.below(6) {
                0 => String::new(),
                1 => shell(dice),
                2 => text(dice),
                3 => dice.word().repeat(1 + dice.below(4)),
                _ => "    let dirty = self.panes.iter().any(Pane::dirty);".to_owned(),
            };
            all += sign;
            all += &line.replace('\n', &format!("\n{sign}"));
            all.push('\n');
        }
    }
    all
}

#[test]
fn no_diff_ends_the_window() {
    plays("a diff", &["diffs", "marks", "lines chosen", "notes begun"], |dice| {
        let home = Home { terminal: 4, workspace: "orbit".into(), of: "orbit".into(), name: None, short: String::new(), folder: "/orbit".into(), call: Call::list(4, "/orbit") };
        let mut ui = Changes::new(home, Connection::default(), 0);
        let files: Vec<File> = (0..1 + dice.below(5))
            .map(|n| {
                let path = match dice.below(3) {
                    0 => format!("src/{n}.rs"),
                    1 => format!("{}{n}", dice.word()),
                    _ => dice.word(),
                };
                let from = if dice.one_in(5) { Some(dice.word()) } else { None };
                File { path, from, staged: dice.one_in(3), status: *dice.pick(&['M', 'A', 'D', 'R', '?', 'U', 'é']) }
            })
            .collect();
        ui.listed(Arc::new(List { root: "/orbit".into(), branch: dice.word(), files: files.clone() }));
        let mut version = 0;
        for _ in 0..1 + dice.below(4) {
            for (at, file) in files.iter().enumerate() {
                if dice.one_in(4) {
                    continue;
                }
                version += 1;
                let read = Diff::read(Patch { file: file.clone(), text: patch(dice), digest: [version; 32] });
                reached(if read.is_ok() { "diffs" } else { "diffs refused" }, 1);
                ui.arrived(at, read, dice.one_in(2));
            }
            ui.split = dice.one_in(2);
            for _ in 0..dice.below(10) {
                let lines = ui.diff.as_ref().map_or(0, |diff| diff.lines.len());
                match dice.below(12) {
                    0 => ui.focus(dice.below(files.len())),
                    1..=3 if lines > 0 => {
                        ui.select(dice.below(lines), false);
                        ui.select(dice.below(lines), true);
                        reached("lines chosen", 1);
                    }
                    4 if ui.span().is_some() => {
                        ui.write(None);
                        if let Some(writes) = ui.writing_mut() {
                            writes.body.insert(&text(dice));
                            reached("notes begun", 1);
                        }
                    }
                    5 => ui.save_note(),
                    6 => ui.leave_note(),
                    7 => ui.clear_choice(),
                    8 => drop((ui.quoted(), ui.noted(), ui.chat_quote())),
                    9 => ui.release(),
                    10 => ui.top = dice.below(9000) as f64,
                    _ => ui.show_number(&files[dice.below(files.len())].path, dice.below(3000) as u32, dice.one_in(2)),
                }
                let scale = *dice.pick(&[1., 1.25, 2.]);
                let side = |dice: &mut Dice| if dice.one_in(3) { dice.below(60) } else { dice.below(2400) } as i32;
                let area = Rect { x: 0, y: 0, width: side(dice), height: side(dice) };
                let g = ui.geometry(area, scale);
                ui.fit(&g);
                let g = ui.geometry(area, scale);
                let scene = ui.scene(&g, &DARK, true, dice.one_in(2));
                reached("marks", scene.marks.len());
            }
        }
    });
}
