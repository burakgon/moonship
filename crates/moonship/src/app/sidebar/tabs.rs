//! The focused workspace supplies the strip. One pane shares its header
//! with the tabs. Each visible pane owns its title. Other tabs share
//! the first pane's header so opening one never shrinks a split.
use super::*;
use crate::app::card::Paint;
use std::fmt::Write as _;

#[derive(Default)]
pub(super) struct Strip {
    pub(super) files: documents::Strip,
    pub bounds: Option<Rect>,
    pub actions: Vec<(Button, Rect)>,
    inline: Option<u32>,
    pub local: bool,
    items: Vec<(u32, Rect)>,
    panes: Vec<(u32, Rect)>,
}

/// Reserve the same room for the close target in active and inactive
/// tabs. Selection changes must never move the next tab under the pointer.
pub(super) fn preferred(name: &str, scale: f64) -> i32 {
    let cells: usize = vt::graphemes(name).take(26).map(|s| vt::cluster_width(s).max(1)).sum();
    (scale * (56. + (cells as f64) * 7.25).clamp(86., 192.)).round() as i32
}

/// Distribute the remaining space equally among labels still truncated.
/// A short shell name gives its unused width to a longer file name.
pub(super) fn fit(ideal: impl Iterator<Item = i32>, available: i32) -> Vec<i32> {
    let mut widths: Vec<_> = ideal.collect();
    let mut left = available.max(0);
    let mut order: Vec<_> = (0..widths.len()).collect();
    order.sort_unstable_by_key(|&i| widths[i]);
    for (at, i) in order.into_iter().enumerate() {
        widths[i] = widths[i].min(left / (widths.len() - at) as i32);
        left -= widths[i];
    }
    widths
}

impl Bar {
    pub(super) fn tab_header(&self, shown: &Shown) -> bool {
        self.tabs.inline == Some(shown.id)
    }

    /// Keyboard navigation uses the same sequence as the strip, including
    /// tabs outside its visible range. Terminal List keeps the host order.
    pub fn tab_order(&self) -> Vec<u32> {
        let mut ids = self.ids();
        if self.project_mode()
            && let Some(id) = self.focus()
            && self.projects.workspace(self.sidebar.helpers.root(id)).is_some()
        {
            ids.retain(|&key| self.same_workspace(id, key));
        }
        ids
    }

    fn displayed_tab(&self) -> Option<u32> {
        let selected = self.selection()?;
        Some(self.sidebar.helpers.root(selected))
    }

    // The popup owns its own title and the chips for its children.
    // The strip behind it still belongs to the opener.
    fn strip_tabs(&self) -> Vec<u32> {
        let mut ids = self.tab_order();
        if let Some(overlay) = self.focus().filter(|&id| self.parent(id).is_some()) {
            ids.retain(|&id| id != overlay && self.parent(id) != Some(overlay));
        }
        ids
    }

    pub(super) fn arrange_tabs(&mut self, area: &mut Rect) {
        self.tabs = Strip::default();
        let Some(id) = self.focus() else { return };
        let root = self.sidebar.helpers.root(id);
        if self.projects.workspace(root).is_none() {
            return;
        }
        let px = |n: f64| (self.scale * n).round() as i32;
        if (self.projects.list_terminals || self.hidden) && self.documents.is_empty()
            || area.height < px(100.)
            || area.width < px(180.)
        {
            return;
        }
        let selection = self.displayed_tab().unwrap_or(root);
        if let Some(group) = self.sidebar.rows.iter().find(|r| r.contains(root))
            && !matches!(group, Node::Terminal(_))
            && (self.documents.is_empty() || self.file_dock().is_some())
            && self.zoomed.is_none()
            && selection == root
            && self.browsers.active.is_none()
        {
            self.tabs.local = true;
            return;
        }
        let ids = self.strip_tabs();
        let inline = self.browsers.active.is_none()
            && !self.browsers.visible(root)
            && !self.console_chats.contains(&root)
            && matches!(
                self.sidebar.rows.iter().find(|r| r.contains(root)),
                Some(Node::Terminal(_))
            );
        let head = Rect {
            height: px(size::HEADER),
            ..*area
        };
        if !inline {
            area.y += head.height + px(2.);
            area.height -= head.height + px(2.);
        }
        self.strip_at(head, &ids, selection, inline);
    }

    fn strip_at(&mut self, head: Rect, ids: &[u32], selection: u32, inline: bool) {
        let Some(selected) = ids.iter().position(|&i| i == selection) else {
            return;
        };
        let px = |n: f64| (self.scale * n).round() as i32;
        self.tabs.bounds = Some(head);
        if inline {
            self.tabs.inline = Some(selection);
        }
        let mut end = head.x + head.width - px(4.);
        let side = px(26.);
        let y = head.y + (head.height - side) / 2;
        if inline {
            for b in [
                Button::Right(selection),
                Button::Below(selection),
                Button::Browser(selection),
                Button::NewHelper(selection),
            ] {
                if matches!(b, Button::Browser(_)) && (!self.machines.is_local() || !desktop::browser::available()) {
                    continue;
                }
                let space = if !self.documents.is_empty() {
                    300.
                } else if self.tabs.local && ids.len() > 1 {
                    256.
                } else {
                    180.
                };
                if end - side < head.x + px(space) {
                    break;
                }
                end -= side;
                self.tabs.actions.push((
                    b,
                    Rect {
                        x: end,
                        y,
                        width: side,
                        height: side,
                    },
                ));
            }
        }
        let mut x = head.x + px(5.);
        let available = end - x - side - px(6.);
        let mut ideal = 0;
        for &key in ids {
            ideal += preferred(&self.pane_title(key), self.scale);
            if ideal >= available {
                break;
            }
        }
        let document_space = self.document_space(available, ids.len(), ideal);
        let available = available - document_space;
        let max = (available / px(94.).max(1)).max(1) as usize;
        let count = max.min(ids.len());
        let more = count < ids.len();
        let skip = (selected + 1).saturating_sub(count);
        let visible = &ids[skip..skip + count];
        let widths = fit(
            visible.iter().map(|&key| preferred(&self.pane_title(key), self.scale)),
            available - if more { side } else { 0 },
        );
        for (&key, width) in visible.iter().zip(widths) {
            let mut r = Rect {
                x,
                y,
                width: width - px(3.),
                height: side,
            };
            if key == selection && !self.file_replaces_terminal() {
                let close = px(22.);
                r.width -= close;
                let button = if self.parent(key).is_some() {
                    Button::Hide(key)
                } else {
                    Button::Close(key)
                };
                self.tabs.actions.push((
                    button,
                    Rect {
                        x: r.x + r.width,
                        width: close,
                        ..r
                    },
                ));
            }
            self.tabs.items.push((key, r));
            x += width;
        }
        if more {
            self.tabs.actions.push((
                Button::Tool(Tool::Search),
                Rect {
                    x,
                    y,
                    width: side,
                    height: side,
                },
            ));
            x += side;
        }
        x = self.place_documents(Rect {
            x,
            y,
            width: document_space,
            height: side,
        });
        self.tabs.actions.push((
            Button::NewTerminal,
            Rect {
                x,
                y,
                width: side,
                height: side,
            },
        ));
    }

    pub(super) fn per_pane_tabs(&mut self) {
        if !self.tabs.local && (self.tabs.bounds.is_none() || self.popup().is_none()) {
            return;
        }
        // Keep this anchor independent of focus. Moving between panes
        // must never move a tab under the pointer.
        if self.tabs.local
            && let Some(first) = self.shown.first()
            && !self.console_chats.contains(&first.id)
            && self.focus().is_some_and(|key| self.same_workspace(first.id, key))
            && first.header.width >= (172. * self.scale).round() as i32
            && first.header.height >= (size::HEADER * self.scale).round() as i32
        {
            let mut tabs = vec![first.id];
            tabs.extend(
                self.strip_tabs()
                    .into_iter()
                    .filter(|&id| !self.shown.iter().any(|p| p.id == id)),
            );
            if tabs.len() > 1 {
                self.strip_at(first.header, &tabs, first.id, true);
            }
        }
        // A helper's one tab is the header on the popup itself. Keep
        // the tab hit area clear of its child chips and action buttons.
        self.tabs.panes = self
            .shown
            .iter()
            .filter(|pane| (self.tabs.local || self.parent(pane.id).is_some()) && !self.tab_header(pane))
            .map(|pane| {
                let actions = self.card_buttons(pane);
                let right = self
                    .chips(pane, &actions)
                    .last()
                    .or_else(|| actions.last())
                    .map_or(pane.header.x + pane.header.width, |(_, r)| r.x);
                (
                    pane.id,
                    Rect {
                        width: (right - pane.header.x).max(0),
                        ..pane.header
                    },
                )
            })
            .collect();
    }

    /// A tab strip is a filtered view of the host's ordered groups.
    /// Convert the two halves of a displayed tab into a slot in that
    /// order, before translating browser slots back to host positions.
    pub(super) fn tab_slot(&self, drag: &Drag, (x, y): (f64, f64)) -> Option<(u32, Rect)> {
        let head = self.tabs.bounds?;
        if !head.contains(x, y) {
            return None;
        }
        let px = |n: f64| (self.scale * n).round() as i32;
        let (target, r) = self.tabs.items.iter().find_map(|&(id, r)| {
            let extend = if Some(id) == self.displayed_tab() { px(22.) } else { 0 };
            let hit = Rect {
                width: r.width + extend + px(3.),
                ..r
            };
            hit.contains(x, y).then_some((id, hit))
        })?;
        let groups = self.groups();
        let from = groups.iter().position(|(_, ids)| ids.contains(&drag.id))?;
        let to = groups.iter().position(|(_, ids)| ids.contains(&target))?;
        if from == to || groups[from].0 != groups[to].0 {
            return None;
        }
        let after = x >= f64::from(r.x + r.width / 2);
        let mut slot = to + usize::from(after);
        if groups[from].1.len() == 1 && from < slot {
            slot -= 1;
        }
        if drag.home == Some(slot) {
            return None;
        }
        let side = px(2.).max(1);
        let mark = Rect {
            x: r.x + if after { r.width } else { 0 } - side,
            width: side,
            ..r
        };
        Some((slot as u32 + 1, mark))
    }

    pub(super) fn same_workspace(&self, a: u32, b: u32) -> bool {
        let key = |id| self.browsers.anchor(id).unwrap_or(id);
        let workspace = |id| self.projects.workspace(self.sidebar.helpers.root(key(id)));
        matches!((workspace(a),workspace(b)),(Some(a),Some(b)) if a.id==b.id)
    }

    pub fn tab_at(&self, x: f64, y: f64) -> Option<u32> {
        self.tabs
            .items
            .iter()
            .chain(&self.tabs.panes)
            .find_map(|&(id, r)| r.contains(x, y).then_some(id))
    }

    pub(super) fn tab_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some(head) = self.tabs.bounds else { return };
        let c = &theme.chrome;
        let scale = self.scale;
        let px = |n: f64| (scale * n).round() as i32;
        let mut p = Paint { marks, scale };
        p.fill(
            Rect {
                y: head.y + head.height,
                height: px(0.5).max(1),
                ..head
            },
            0.,
            c.rule,
        );
        for &(key, r) in &self.tabs.items {
            let selected = Some(key) == self.displayed_tab() && !self.file_replaces_terminal();
            let hover = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            if selected {
                p.fill(
                    Rect {
                        width: r.width + px(22.),
                        ..r
                    },
                    5.,
                    c.focus,
                );
            } else if hover {
                p.fill(r, 5., c.group);
            }
            let (icon, color) = if self.browsers.anchor(key).is_some() {
                (Icon::Browser, c.secondary)
            } else {
                self.icon(key, theme)
            };
            p.icon(Rect { width: px(28.), ..r }, icon, color);
            let ink = if selected || hover { c.label } else { c.secondary };
            p.text(
                Rect {
                    x: r.x + px(27.),
                    width: r.width - px(31.),
                    ..r
                },
                &self.pane_title(key),
                Style::Entry,
                Align::Start,
                ink,
            );
        }
        for &(b, r) in &self.tabs.actions {
            self.button_mark(b, r, theme, marks);
        }
    }

    pub(super) fn describe_tabs(&self, out: &mut String) {
        self.describe_documents(out);
        for &(key, r) in self.tabs.items.iter().chain(&self.tabs.panes) {
            let _ = writeln!(out, "tab {key} {r} {}", self.pane_title(key));
        }
        if self.tabs.inline.is_none() {
            for &(b, r) in &self.tabs.actions {
                let _ = writeln!(out, "button {} {r}", b.name());
            }
        }
    }
}
