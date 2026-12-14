//! One-hop navigation is scoped to the exact computer, never just a terminal id.
use super::*;
impl Canvas<'_> {
    pub(super) fn thread_links(&mut self, r: Rect, d: &Detail, header: i32) -> i32 {
        let ui = self.ui;
        let current = &d.item;
        let key = &current.key;
        let parent = current.turn.as_ref().map(|t| t.question.parent);
        let has_history = current.turn.as_ref().is_some_and(|t| t.number > 1);
        let mut y = r.y + header;
        let scale = self.p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        if d.confirm || r.height < px(182.) || !ui.current() {
            return y;
        }
        let gap = px(6.);
        let h = px(if self.tight { 25. } else { 30. });
        let end = r.x + r.width;
        let mut x = r.x;
        let mut rows = 0;
        if has_history {
            let title = if d.fetching_history.is_some() {
                "Loading…"
            } else if d.expanded {
                "Hide earlier"
            } else {
                "Show earlier"
            };
            let w = px(103.).min(r.width);
            self.button(
                Action::History,
                rect(x, y, w, h),
                title,
                false,
                d.fetching_history.is_none(),
            );
            x += w + gap;
        }
        let same_host = |e: &Entry| {
            e.key.host == key.host
                && e.key.terminal != key.terminal
                && e.activity != Activity::Saved
        };
        let mut targets = std::collections::HashSet::new();
        let mut related = Vec::new();
        if let Some(p) = parent
            && let Some((i, e)) = ui
                .entries
                .iter()
                .enumerate()
                .find(|(_, e)| same_host(e) && e.key.terminal == p)
        {
            targets.insert(p);
            related.push((i, format!("From {}", e.name)));
        }
        for (i, e) in ui.entries.iter().enumerate() {
            if same_host(e)
                && e.turn
                    .as_ref()
                    .is_some_and(|t| t.question.parent == key.terminal)
                && targets.insert(e.key.terminal)
            {
                related.push((i, format!("{} · {}", e.name, e.label())));
            }
        }
        let max_rows = if r.height >= px(352.) { 2 } else { 1 };
        for (i, label) in related {
            let w = px(156.).min(r.width);
            if end - x < px(118.) {
                if rows + 1 == max_rows {
                    break;
                }
                rows += 1;
                x = r.x;
                y += h + gap;
            }
            let w = w.min(end - x);
            self.button(Action::Related(i), rect(x, y, w, h), &label, false, true);
            x += w + gap;
        }
        if x == r.x { y } else { y + h + gap }
    }
}
