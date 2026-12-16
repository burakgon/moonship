use super::*;
use layout::rect;

impl Pages {
    pub(super) fn workspaces<'a>(&self, bar: &'a Bar) -> Vec<&'a Workspace> {
        if !bar.projects.ready {
            return vec![];
        }
        let current = bar.focus().and_then(|id| bar.projects.workspace(id));
        let query = self.search.value.trim().to_lowercase();
        bar.projects
            .workspaces
            .iter()
            .filter(|w| {
                (self.active != Some(Tool::Board) || !self.scoped || current.is_none_or(|here| here.root == w.root))
                    && (query.is_empty() || w.matches(&query))
            })
            .collect()
    }
}

impl Scene {
    pub(super) fn board(&mut self, pages: &Pages, bar: &Bar, theme: &Theme, area: Rect) {
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let c = &theme.chrome;
        let work = pages.workspaces(bar);
        let selected = work.iter().find(|ws| Some(&ws.id) == pages.selected.as_ref()).copied();
        let mut bottom = area.y + area.height;
        if let Some(ws) = selected {
            let closed = ws.terminals.is_empty();
            let linked = !ws.issue.is_empty();
            let width = 515. + if closed { 110. } else { 0. } + if linked { 104. } else { 0. };
            let wide = area.width >= px(width);
            let short = area.height < px(110.);
            let height = if short { px(25.) } else { px(30.) };
            let gap = if short { px(3.) } else { px(10.) };
            bottom -= (height + gap) * if wide { 1 } else { 2 } + gap;
            let detail = rect(area.x, bottom, area.width, area.y + area.height - bottom);
            self.paint()
                .fill(rect(detail.x, bottom, detail.width, px(0.5).max(1)), 0., c.rule);
            let confirm = closed && pages.forgetting.as_ref() == Some(&ws.id);
            let slots = if confirm { 2 } else { 1 + closed as i32 + 2 * linked as i32 };
            let limit = (detail.width + px(7.)) / slots - px(7.);
            let slot = |right, width| {
                let w = px(width).min(limit).max(0);
                rect(right - w, bottom + gap, w, height)
            };
            let button = slot(detail.x + detail.width, 70.);
            let second = slot(button.x - px(7.), 80.);
            let controls = if closed { second.x } else { button.x };
            let open = if confirm {
                Action::ConfirmForget(ws.id.clone())
            } else {
                Action::Open(ws.id.clone())
            };
            if pages.pending.is_none() {
                self.control(if confirm { "board confirm" } else { "board open" }, button, open);
            }
            if closed {
                let action = if confirm {
                    Action::Keep
                } else {
                    Action::Forget(ws.id.clone())
                };
                let over = pages.hover.as_ref() == Some(&action);
                if pages.pending.is_none() {
                    self.control(if confirm { "board cancel" } else { "board forget" }, second, action);
                }
                self.paint().fill(second, 6., if over { c.focus } else { c.group });
                if !confirm && second.width < px(63.) {
                    self.paint().icon(second, Icon::Trash, c.secondary);
                } else {
                    self.paint().text(
                        second,
                        if confirm { "Cancel" } else { "Forget…" },
                        Style::Message,
                        Align::Center,
                        c.label,
                    );
                }
            }
            let ink = if confirm {
                theme.status_label("error")
            } else {
                theme.accent()
            };
            self.paint().fill(button, 6., tint(ink, if confirm { 25 } else { 42 }));
            self.paint().text(
                button,
                if confirm { "Forget" } else { "Open" },
                Style::Title,
                Align::Center,
                ink,
            );
            if confirm {
                let r = if wide {
                    rect(detail.x, button.y, second.x - detail.x - px(12.), height)
                } else {
                    rect(detail.x, button.y + height + gap, detail.width, height)
                };
                self.paint().text(
                    r,
                    &format!("Keep files and forget {}?", ws.name),
                    Style::Title,
                    Align::Start,
                    c.label,
                );
            } else {
                // A local link can outlive GitHub access or fall outside the
                // latest result set. Detaching only needs the workspace.
                let controls = if linked {
                    let action = Action::Unlink(ws.id.clone(), ws.issue.clone());
                    let r = slot(controls - px(7.), 90.);
                    let enabled = pages.pending.is_none() && !bar.projects.busy();
                    let over = enabled && pages.hover.as_ref() == Some(&action);
                    if enabled {
                        self.control("board unlink", r, action);
                    }
                    self.paint().fill(r, 6., if over { c.focus } else { c.group });
                    self.paint().text(
                        r,
                        if r.width < px(80.) { "Unlink" } else { "Unlink task" },
                        Style::Message,
                        Align::Center,
                        if enabled { c.label } else { c.secondary },
                    );
                    r.x
                } else {
                    controls
                };
                let segment = if wide {
                    (controls - detail.x - px(14.)) / 4
                } else {
                    detail.width / 4
                };
                let segment = segment.min(px(94.));
                let x = if wide { controls - px(12.) - 4 * segment } else { area.x };
                let end = if wide { x } else { controls };
                let name = rect(area.x, button.y, end - area.x - px(7.), height);
                if linked {
                    let task = Action::BoardTask(ws.id.clone(), ws.issue.clone());
                    let r = Rect { width: name.width.min(px(196.)), ..name };
                    let hover = pages.hover.as_ref() == Some(&task);
                    if pages.pending.is_none() {
                        self.control("board task", r, task);
                    }
                    let mut p = self.paint();
                    p.fill(r, 6., tint(theme.accent(), if hover { 55 } else { 23 }));
                    if r.width < px(56.) {
                        p.icon(r, Icon::Tasks, theme.accent());
                    } else {
                        p.icon(Rect { width: px(28.), ..r }, Icon::Tasks, theme.accent());
                        let label = if r.width < px(130.) {
                            ws.issue.rfind('#').map_or(ws.issue.as_str(), |n| &ws.issue[n..])
                        } else {
                            &ws.issue
                        };
                        p.text(
                            rect(r.x + px(27.), r.y, r.width - px(30.), r.height),
                            label, Style::Message, Align::Start, theme.accent(),
                        );
                    }
                } else {
                    let label = if ws.branch.is_empty() {
                        ws.project.clone()
                    } else {
                        format!("{} · {}", ws.project, ws.branch)
                    };
                    self.paint().text(name, &label, Style::Title, Align::Start, c.label);
                }
                for (i, (id, label)) in STAGES.iter().enumerate() {
                    let r = rect(
                        x + i as i32 * segment,
                        button.y + if wide { 0 } else { height + gap },
                        segment,
                        button.height,
                    );
                    let a = Action::Stage(ws.id.clone(), i);
                    self.control(&format!("board-stage {id}"), r, a.clone());
                    let active = ws.stage == *id;
                    let mut p = self.paint();
                    if active || pages.hover == Some(a) {
                        p.fill(r, 5., if active { c.focus } else { c.group });
                    }
                    p.text(
                        r,
                        match *id {
                            "doing" if segment < px(78.) => "Doing",
                            "review" if segment < px(66.) => "Review",
                            _ => label,
                        },
                        Style::Note,
                        Align::Center,
                        if active { c.label } else { c.secondary },
                    );
                }
            }
        }
        if bottom <= area.y + px(30.) {
            return;
        }
        if work.is_empty() {
            if !pages.search.value.is_empty() {
                self.no_matches(pages, theme, area, "No matching workspaces");
            } else {
                self.paint().text(area, "Open a folder to get started", Style::Entry, Align::Center, c.secondary);
            }
            return;
        }
        let items = work.into_iter().map(|ws| {
            let signal = ws
                .terminals
                .iter()
                .filter_map(|&id| bar.terminal_facts(id))
                .filter(|f| f.exited.is_none())
                .filter_map(|f| {
                    let (priority, label, ink) = match f.attention_status() {
                        "blocked" => (0, "Waiting", theme.status_label("blocked")),
                        "error" => (1, "Failed", theme.status_label("error")),
                        "working" => (2, "Running", theme.accent()),
                        _ => return None,
                    };
                    Some((priority, f.inferred && f.questions == 0, label, ink))
                })
                .min_by_key(|&(priority, inferred, ..)| (inferred, priority));
            let (detail, color) = if let Some((_, inferred, label, color)) = signal {
                let label = if inferred {
                    format!("Likely {}", label.to_ascii_lowercase())
                } else {
                    label.into()
                };
                (label, color)
            } else {
                (
                    match ws.terminals.len() {
                        0 => "Saved".into(),
                        1 => "1 terminal".into(),
                        n => format!("{n} terminals"),
                    },
                    c.secondary,
                )
            };

            let place = if ws.branch.is_empty() { bar.abbreviate(&ws.folder) } else { ws.branch.clone() };
            layout::Card {
                icon: if ws.git { Icon::Branch } else { Icon::Folder },
                captions: layout::Captions::Workspace(ws, place),
                detail,
                color,
                lane: &ws.stage,
                active: pages.selected.as_ref() == Some(&ws.id),
                action: Action::Project(ws.id.clone()),
                shortcut: None,
                tag: format!("board-card {}", ws.name.replace(char::is_whitespace, "_")),
                extra: format!("{} ", ws.id),
            }
        });
        self.cards(
            pages,
            theme,
            Rect {
                height: bottom - area.y,
                ..area
            },
            &STAGES,
            items.collect(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::DARK;

    #[test]
    fn matching_branches_keep_distinct_projects_and_the_issue_number_on_board_and_list() {
        let mut bar = Bar::new(Default::default());
        let names = ["ios", "android"];
        bar.projects.preview(names.iter().zip(1..).map(|(part, id)| {
            (id, id, format!("/Code/moonship-mobile-experiment-release-candidate-{part}/Client"))
        }));
        bar.projects.ready = true;
        for ws in &mut bar.projects.workspaces {
            ws.stage = "doing".into();
            ws.name = "review/navigation".into();
            ws.branch = ws.name.clone();
            ws.git = true;
        }
        bar.projects.workspaces[0].issue = "team/Client#12345678".into();
        let pages = Pages { active: Some(Tool::Board), ..Default::default() };
        for width in [315, 538, 610, 810, 990] {
            for scale in [1., 2.] {
                let area = rect(0, 0, (width as f64 * scale) as i32, (380. * scale) as i32);
                let mut scene = Scene::new(area, scale);
                scene.board(&pages, &bar, &DARK, area);
                let labels: Vec<_> = scene.marks.iter().filter_map(|mark| match mark {
                    Mark::Label { text, .. } => Some(text.as_ref()),
                    _ => None,
                }).collect();
                for label in ["ios/Client", "android/Client", "#12345678"] {
                    assert!(labels.iter().any(|s| s.ends_with(label)), "{width} x {scale}: {labels:?}");
                }
            }
        }
    }

    #[test]
    fn a_projects_own_folder_goes_by_its_name_and_the_others_by_theirs() {
        let mut bar = Bar::new(Default::default());
        let folders = ["Orbit", "Atlas", "Workspaces/search", "Reading"];
        bar.projects.preview(folders.iter().zip(1..).map(|(name, id)| (id, id, format!("/Code/{name}"))));
        bar.projects.ready = true;
        for ws in &mut bar.projects.workspaces {
            (ws.git, ws.name, ws.branch, ws.stage) = (true, "main".into(), "main".into(), "doing".into());
        }
        let [_, _, branch, shared] = &mut bar.projects.workspaces[..] else { panic!() };
        (branch.project, branch.root, branch.name) = ("Orbit".into(), "/Code/Orbit".into(), "Better search".into());
        (shared.project, shared.root, shared.name) = ("Orbit".into(), "/Code/Orbit".into(), "Reading".into());
        (shared.folder, shared.shared, shared.own) = ("/Code/Orbit".into(), true, false);
        // The folder keeps its name once others share it. Without Git there
        // is no branch to tell, so the card says where it is.
        (bar.projects.workspaces[0].shared, bar.projects.workspaces[1].git) = (true, false);
        bar.projects.workspaces[1].branch.clear();
        let pages = Pages { active: Some(Tool::Board), ..Default::default() };
        let area = rect(0, 0, 1000, 500);
        let mut scene = Scene::new(area, 1.);
        scene.board(&pages, &bar, &DARK, area);
        let titles: Vec<_> = scene.marks.iter().filter_map(|mark| match mark {
            Mark::Label { text, style: Style::Title, .. } => Some(text.as_ref()),
            _ => None,
        }).filter(|title| STAGES.iter().all(|stage| stage.1 != *title)).collect();
        assert_eq!(titles, ["Orbit", "Atlas", "Better search", "Reading"]);
        for (text, count) in [("main", 1), ("/Code/Atlas", 1), ("Orbit", 3)] {
            let shown = scene.marks.iter().filter(|mark| matches!(mark, Mark::Label { text: t, .. } if t == text)).count();
            assert_eq!(shown, count, "{text}");
        }
    }
}
