use super::*;
use crate::app::changes::publication::{Preview, Publication};

pub(in crate::app::changes) struct Sheet {
    panel: Rect,
    heading: Rect,
    detail: Rect,
    pub list: Rect,
    pub body: Rect,
    warning: Rect,
    actions: Rect,
    pub line: i32,
    pub limit: usize,
}

fn add(rows: &mut Vec<String>, text: &str, width: usize) {
    let mut cells = 0;
    let mut start = 0;
    let mut at = 0;
    for s in vt::graphemes(text) {
        let count = vt::cluster_width(s).max(1);
        if cells + count > width && at > start {
            rows.push(text[start..at].into());
            start = at;
            cells = 0;
        }
        cells += count;
        at += s.len();
    }
    rows.push(text[start..].into());
}

impl Geometry {
    pub(in crate::app::changes) fn publication(self, p: &Publication) -> Sheet {
        let px = |n| size(self.scale, n);
        let w = px(548.).min(self.panel.width - px(12.)).max(1);
        let inset = px(if w < px(360.) { 12. } else { 20. });
        let inner = w - 2 * inset;
        let cols = ((inner - px(30.)) as f64 / self.scale / 8.45).floor().max(5.) as usize;
        let count = {
            let (width, rows) = &mut *p.rows.borrow_mut();
            if *width != cols {
                rows.clear();
                if let Some(problem) = &p.problem {
                    add(rows, problem, cols);
                } else if let Some(preview) = &p.preview {
                    match preview {
                        Preview::Commit(r) => {
                            add(
                                rows,
                                &format!(
                                    "{}   ·   {}",
                                    r.branch,
                                    if r.head.is_empty() { "First commit" } else { &r.head }
                                ),
                                cols,
                            );
                            for name in &r.paths {
                                add(rows, name, cols);
                            }
                        }
                        Preview::Push(plan) => {
                            add(
                                rows,
                                &format!("{}  →  {}/{}", plan.branch, plan.remote, plan.target),
                                cols,
                            );
                            add(rows, &plan.destination, cols);
                            if plan.set_upstream {
                                add(rows, "Set this branch as upstream.", cols);
                            }
                        }
                    }
                }
                *width = cols;
            }
            rows.len()
        };
        let line = px(22.).max(1);
        let edit = matches!(p.preview, Some(Preview::Commit(_)));
        let cap = self.panel.height - px(12.);
        let compact = cap < px(332.);
        let pad = if compact { px(8.) } else { px(16.) };
        let body_height = if !edit {
            0
        } else if compact {
            px(40.)
        } else {
            px(86.)
        };
        let warning_height = if p.preview.is_some() {
            px(if compact { 22. } else { 29. })
        } else {
            0
        };
        let base = 2 * pad + px(88.) + warning_height + body_height + if edit { px(10.) } else { 0 };
        let visible = ((cap - base - px(12.)) / line).clamp(1, 7) as usize;
        let list_height = if count == 0 {
            0
        } else {
            count.min(visible) as i32 * line + px(12.)
        };
        let h = base + list_height;
        let panel = box_at(
            self.panel.x + (self.panel.width - w) / 2,
            self.panel.y + (self.panel.height - h) / 2,
            w,
            h,
        );
        let x = panel.x + inset;
        let heading = box_at(x, panel.y + pad, inner, px(25.));
        let detail = box_at(x, bottom(heading), inner, px(22.));
        let list = box_at(x, bottom(detail) + px(6.), inner, list_height);
        let body = box_at(x, bottom(list) + if edit { px(10.) } else { 0 }, inner, body_height);
        let warning = box_at(x, bottom(body), inner, warning_height);
        let actions = box_at(x, bottom(panel) - pad - px(30.), inner, px(30.));
        Sheet {
            panel,
            heading,
            detail,
            list,
            body,
            warning,
            actions,
            line,
            limit: count.saturating_sub(visible),
        }
    }
}

impl Changes {
    pub(super) fn publication_bar(
        &self,
        c: &mut Canvas,
        g: Geometry,
        footer: Rect,
        summary: &str,
        list: &crate::review::List,
    ) {
        let px = |n| size(g.scale, n);
        let mut room = box_at(g.list.x + px(12.), footer.y + px(10.), g.list.width - px(24.), px(32.));
        let staged = list.files.iter().filter(|f| f.staged).count();
        let working = !self.busy() && !self.call.historical();
        let push = working && !self.connection.remote() && room.width >= px(if staged > 0 { 164. } else { 65. });
        let commit = working && staged > 0;
        if push {
            let b = box_at(end(room) - px(66.), room.y, px(66.), room.height);
            c.button(Action::Push, b, "Push…", false);
            room.width -= px(73.);
        }
        if commit {
            let w = room.width.min(px(112.));
            let b = box_at(end(room) - w, room.y, w, room.height);
            c.button(Action::Commit, b, &format!("Commit {staged}…"), true);
            room.width -= w + px(7.);
        }
        if room.width >= px(50.) {
            let short;
            let label = if let Some(s) = &self.notice
                && (self.diff.is_none() || g.narrow)
            {
                s
            } else if room.width < px(135.) && push {
                let count = self.filtered.len();
                short = format!("{} {}", count, if count == 1 { "change" } else { "changes" });
                &short
            } else {
                summary
            };
            c.p.text(room, label, Style::Message, Align::Start, c.theme.chrome.secondary)
        }
    }

    pub(super) fn publication_dialog(&self, c: &mut Canvas, g: Geometry) -> Option<Rect> {
        let p = self.publication.as_deref()?;
        let px = |n| size(g.scale, n);
        let s = g.publication(p);
        let chrome = &c.theme.chrome;
        card::frame(s.panel, g.scale, c.theme, c.p.marks);
        let title = if p.push { "Push branch" } else { "Commit staged changes" };
        c.p.text(s.heading, title, Style::Dialog, Align::Start, chrome.label);
        let host = if self.connection.remote() {
            self.connection.name()
        } else {
            "This computer"
        };
        let folder = self.list.as_ref()?.root.rsplit('/').next().unwrap_or("");
        let mut description = format!("{}   /   {}", visible(host), visible(folder));
        let (hooks, signed) = match &p.preview {
            Some(Preview::Commit(r)) => {
                description.push_str(&format!(
                    "   ·   {} staged {}",
                    r.paths.len(),
                    if r.paths.len() == 1 { "file" } else { "files" }
                ));
                (r.hooks, r.signed)
            }
            Some(Preview::Push(r)) => {
                description.push_str(&format!("   ·   {}", r.head));
                (r.hooks, r.signed)
            }
            None => {
                if p.problem.is_some() {
                    description = "Review required".into()
                } else if p.writing() {
                    description = if p.push { "Pushing…" } else { "Committing…" }.into()
                } else {
                    description = if p.push {
                        "Checking destination…"
                    } else {
                        "Reading staged files…"
                    }
                    .into()
                }
                (false, false)
            }
        };
        c.p.text(s.detail, &description, Style::Message, Align::Start, chrome.secondary);
        if s.list.height > 0 {
            c.p.fill(s.list, 7., tint(chrome.label, 13));
            let n = ((s.list.height - px(12.)) / s.line) as usize;
            let start = (p.offset.floor() as usize).min(s.limit);
            let rows = p.rows.borrow();
            for (i, row) in rows.1.iter().skip(start).take(n).enumerate() {
                let line = box_at(
                    s.list.x + px(10.),
                    s.list.y + px(6.) + i as i32 * s.line,
                    s.list.width - px(22.),
                    s.line,
                );
                let color = if p.problem.is_some() {
                    c.minus
                } else if start + i == 0 {
                    chrome.status[1]
                } else {
                    chrome.label
                };
                c.p.text(
                    line,
                    row,
                    if p.problem.is_some() { Style::Title } else { Style::Code },
                    Align::Start,
                    color,
                )
            }
            c.scroll_bar(s.list, start as f64, rows.1.len(), n as f64);
        }
        let cursor = if s.body.height > 0 {
            c.p.fill(s.body, 8., tint(chrome.status[1], 155));
            c.p.fill(c.p.inset(s.body, 1., 1.), 7., tint(chrome.card, 255));
            c.hit(Action::Message, s.body);
            Some(p.body.draw(&mut c.p, s.body, c.theme, "Commit message"))
        } else {
            None
        };
        let warn = if p.warning() {
            "Use up to 8 KB of text."
        } else if hooks && signed {
            "Signing enabled. Git hooks can run commands and edit files."
        } else if hooks {
            "Git hooks can run commands and edit files."
        } else if signed {
            "Signing enabled. Git may request a signature."
        } else if p.push {
            "Only this branch will be pushed."
        } else {
            "Unstaged edits stay on disk."
        };
        c.p.text(
            s.warning,
            warn,
            Style::Message,
            Align::Start,
            if hooks || p.warning() {
                c.minus
            } else {
                chrome.secondary
            },
        );
        let footer = s.actions;
        if !p.writing() {
            let primary = p.preview.is_some() || p.problem.is_some();
            let w = (footer.width / 2 - px(4.)).min(px(114.));
            let action = box_at(end(footer) - w, footer.y, w, footer.height);
            let cancel = box_at(
                if primary { action.x - px(8.) - w } else { action.x },
                action.y,
                w,
                action.height,
            );
            c.button(Action::Cancel, cancel, "Cancel", false);
            if p.problem.is_some() {
                c.button(Action::Recheck, action, "Review again", true);
            } else if let Some(plan) = &p.preview {
                let label = match plan {
                    Preview::Push(_) => "Push branch",
                    Preview::Commit(_) => "Commit",
                };
                if p.ready() {
                    c.button(Action::Proceed, action, label, true);
                } else {
                    c.p.fill(action, 8., tint(c.accent, 64));
                    c.p.text(action, label, Style::Heading, Align::Center, chrome.secondary)
                }
            }
        }
        cursor
    }
}
