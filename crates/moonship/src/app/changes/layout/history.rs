use super::*;
use Action::*;

pub(in crate::app::changes) struct Panel {
    pub list: Rect,
    pub page: usize,
    pub row: i32,
    dialog: Rect,
    filter: Rect,
    tabs: Rect,
    caption: Rect,
    hint: Rect,
    compact: bool,
}
impl Geometry {
    pub(in crate::app::changes) fn history(self, rows: usize) -> Panel {
        let px = |n| size(self.scale, n);
        let p = self.panel;
        let width = (p.width - px(14.)).min(px(632.));
        // History arrives asynchronously, often during the first press on
        // Branches. Anchor the controls and let only the list grow down.
        let max_height = (p.height - px(14.)).min(px(182.) + px(53.) * 8);
        let height = max_height.min(px(182.) + px(53.) * rows.clamp(3, 8) as i32);
        let compact = height < px(328.);
        let dialog = box_at(
            p.x + (p.width - width) / 2,
            p.y + (p.height - max_height) / 2,
            width,
            height,
        );
        let margin = px(if compact || width < px(400.) {
            10.
        } else {
            17.
        });
        let x = dialog.x + margin;
        let caption = box_at(
            x,
            dialog.y + px(if compact { 6. } else { 13. }),
            width - 2 * margin,
            px(28.),
        );
        let tabs = box_at(
            x,
            bottom(caption) + px(if compact { 5. } else { 11. }),
            caption.width,
            px(32.),
        );
        let filter = box_at(
            x,
            bottom(tabs) + px(if compact { 6. } else { 11. }),
            caption.width,
            px(31.),
        );
        let hint_h = if compact { 0 } else { px(39.) };
        let hint = box_at(x, bottom(dialog) - hint_h, caption.width, hint_h);
        let y = bottom(filter) + px(if compact { 6. } else { 12. });
        let list = box_at(
            x,
            y,
            caption.width,
            hint.y - y - px(if compact { 7. } else { 1. }),
        );
        let row = px(if compact { 43. } else { 53. }).max(1);
        let page = (list.height / row).max(1) as usize;
        Panel {
            list,
            page,
            row,
            dialog,
            filter,
            tabs,
            caption,
            hint,
            compact,
        }
    }
}

impl Changes {
    pub(super) fn history_panel(&self, c: &mut Canvas, g: Geometry) -> Option<Rect> {
        let px = |n| size(g.scale, n);
        let chrome = &c.theme.chrome;
        let h = &self.history;
        let Panel {
            dialog,
            filter,
            tabs,
            caption,
            list,
            hint,
            row,
            compact,
            ..
        } = g.history(h.rows());
        card::frame(dialog, g.scale, c.theme, c.p.marks);
        c.p.text(
            Rect {
                width: caption.width - px(31.),
                ..caption
            },
            "Compare changes",
            Style::Dialog,
            Align::Start,
            chrome.label,
        );
        c.icon(
            Cancel,
            Rect {
                x: end(caption) - px(28.),
                width: px(28.),
                ..caption
            },
            Icon::Close,
        );
        let small = tabs.width < px(374.);
        c.p.fill(tabs, 9., tint(chrome.label, 14));
        for (n, (action, title)) in [
            (Current, if small { "Current" } else { "Working tree" }),
            (Commits, "Commits"),
            (Branches, if small { "Branches" } else { "Compare branch" }),
        ]
        .into_iter()
        .enumerate()
        {
            let r = box_at(
                tabs.x + px(2.) + n as i32 * tabs.width / 3,
                tabs.y + px(2.),
                tabs.width / 3 - px(4.),
                tabs.height - px(4.),
            );
            let active = action == if h.branches { Branches } else { Commits };
            if active {
                c.p.fill(r, 7., tint(chrome.lifted, 255))
            } else if c.hover == Some(action) {
                c.p.fill(r, 7., chrome.tile);
            }
            c.p.text(
                r,
                title,
                if small {
                    Style::Message
                } else {
                    Style::Heading
                },
                Align::Center,
                if active {
                    chrome.label
                } else {
                    chrome.secondary
                },
            );
            c.hit(action, r);
        }
        c.p.fill(c.p.inset(filter, -1., -1.), 9., tint(c.accent, 190));
        c.p.fill(filter, 8., tint(chrome.card, 255));
        c.p.icon(
            Rect {
                width: px(32.),
                ..filter
            },
            Icon::Search,
            chrome.secondary,
        );
        c.hit(HistoryFilter, filter);
        if !h.query.value.is_empty() {
            c.icon(
                ClearHistory,
                Rect {
                    x: end(filter) - px(29.),
                    width: px(29.),
                    ..filter
                },
                Icon::Close,
            );
        }
        let f = box_at(
            filter.x + px(30.),
            filter.y,
            filter.width - px(61.),
            filter.height,
        );
        let cursor = c.query(
            f,
            &h.query,
            true,
            if h.branches {
                "Find a base branch"
            } else if small {
                "Find a commit"
            } else {
                "Search by author, subject or commit ID"
            },
        );
        if h.filtered.is_empty() {
            let message = if h.pending.is_some() {
                "Reading history…"
            } else if let Some(e) = h.trouble {
                e
            } else if !h.query.value.is_empty() {
                "No matches. Try another search."
            } else if h.branches {
                "No other branches in this repository."
            } else {
                "No commits yet."
            };
            c.p.text(
                list,
                message,
                Style::Message,
                Align::Center,
                chrome.secondary,
            );
        } else {
            let first = h.scroll.floor() as usize;
            let mut y = list.y - (h.scroll.fract() * row as f64).round() as i32;
            c.p.marks.push(Mark::Clip(Some(list)));
            for (i, &n) in h.filtered.iter().enumerate().skip(first) {
                if y >= bottom(list) {
                    break;
                }
                let rev = &h.items()[n];
                let a = Revision(i);
                let rect = box_at(list.x, y, list.width - px(6.), row - px(2.));
                if i == h.at {
                    c.p.fill(
                        rect,
                        8.,
                        tint(c.accent, if c.theme.is_dark() { 54 } else { 32 }),
                    );
                } else if c.hover == Some(a) {
                    c.p.fill(rect, 8., chrome.tile);
                }
                let mut start = rect.x + px(10.);
                if !small {
                    if h.branches {
                        c.p.icon(
                            box_at(start, rect.y, px(20.), rect.height),
                            Icon::Branch,
                            chrome.status[1],
                        );
                    } else {
                        let chip = box_at(
                            start,
                            rect.y + (rect.height - px(22.)) / 2,
                            px(82.),
                            px(22.),
                        );
                        c.p.fill(chip, 6., tint(chrome.status[1], 22));
                        c.p.text(
                            chip,
                            &rev.short,
                            Style::Code,
                            Align::Center,
                            chrome.status[1],
                        );
                    }
                    start += px(if h.branches { 30. } else { 94. });
                }
                let active = h.current.as_ref().is_some_and(|r| r.key == rev.key);
                let title = box_at(
                    start,
                    rect.y + (rect.height - px(38.)) / 2,
                    end(rect) - start - px(if active { 34. } else { 10. }),
                    px(19.),
                );
                if active {
                    c.p.text(
                        Rect {
                            x: end(rect) - px(30.),
                            width: px(28.),
                            ..rect
                        },
                        "✓",
                        Style::Heading,
                        Align::Center,
                        chrome.status[1],
                    );
                }
                c.p.text(
                    title,
                    &visible(&rev.name),
                    Style::Heading,
                    Align::Start,
                    chrome.label,
                );
                let detail = if small || h.branches {
                    format!("{}  ·  {}", rev.short, visible(&rev.detail))
                } else {
                    visible(&rev.detail)
                };
                c.p.text(
                    Rect {
                        y: bottom(title),
                        ..title
                    },
                    &detail,
                    Style::Note,
                    Align::Start,
                    chrome.secondary,
                );
                c.row(list, rect, a);
                y += row;
            }
            c.p.marks.push(Mark::Clip(None));
            c.scroll_bar(
                list,
                h.scroll,
                h.filtered.len(),
                list.height as f64 / row as f64,
            );
        }
        if !compact {
            c.rule(box_at(hint.x, hint.y, hint.width, 1));
            let label = match (small, h.branches) {
                (true, true) => "Compare committed changes with a base.",
                (true, false) => "Choose a commit to see its changes.",
                (false, true) => {
                    "See what this branch added since it split from the selected branch."
                }
                (false, false) => {
                    "Last 100 commits   ·   ↑ ↓  Navigate    Return  Open    Esc  Back"
                }
            };
            c.p.text(hint, label, Style::Note, Align::Start, chrome.secondary);
        }
        cursor
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::changes::Surface;

    #[test]
    fn loading_git_history_does_not_move_the_branch_tabs_or_filter_during_a_click() {
        for (w, h, scale) in [(364, 513, 1.), (800, 744, 2.), (420, 220, 1.5)] {
            let area = Surface { main: box_at(10, 10, w, h), inspector: None };
            let g = Geometry::new(area, scale, false);
            let loading = g.history(0);
            for count in [1, 4, 32] {
                let ready = g.history(count);
                assert_eq!(loading.tabs, ready.tabs);
                assert_eq!(loading.filter, ready.filter);
                assert_eq!(loading.list.y, ready.list.y);
            }
        }
    }
}
