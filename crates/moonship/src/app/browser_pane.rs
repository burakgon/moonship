//! A browser is a leaf next to a Terminal. It lives in the App, so it
//! follows that Terminal through splits and drags without starting a PTY,
//! changing the Core's tree, or putting browsing data in a Handoff.
use super::sidebar::Rect;
use crate::layout::Side;
use macos::appkit::View;
use std::collections::HashMap;
use std::fmt::Write;

#[derive(Debug)]
struct Pane {
    visible: bool,
    side: Option<Side>,
    share: f64,
    zoom: bool,
}

impl Default for Pane {
    fn default() -> Self {
        Self {
            visible: false,
            side: None,
            share: 0.5,
            zoom: false,
        }
    }
}

#[derive(Default)]
pub struct Browsers {
    panes: HashMap<u32, Pane>,
    pub slots: Vec<Slot>,
    sent: Vec<Slot>,
    scale: f64,
    retired: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub id: u32,
    pub side: Side,
    pub frame: Rect,
    pub divider: Rect,
    pub zoom: bool,
    parent: Rect,
}

impl Slot {
    pub fn across(self) -> bool {
        matches!(self.side, Side::Right | Side::Left)
    }

    fn share(self, x: f64, y: f64) -> f64 {
        let (offset, total, gap) = if self.across() {
            (x - f64::from(self.parent.x), self.parent.width, self.divider.width)
        } else {
            (y - f64::from(self.parent.y), self.parent.height, self.divider.height)
        };
        let first = (offset - f64::from(gap) / 2.0) / f64::from((total - gap).max(1));
        if matches!(self.side, Side::Right | Side::Down) {
            1.0 - first
        } else {
            first
        }
    }

    pub fn grip(self, scale: f64) -> Rect {
        let d = self.divider;
        let (w, h) = ((3.0 * scale).round() as i32, (34.0 * scale).round() as i32);
        let (width, height) = if self.across() { (w, h) } else { (h, w) };
        Rect {
            x: d.x + (d.width - width) / 2,
            y: d.y + (d.height - height) / 2,
            width,
            height,
        }
    }
}

impl Browsers {
    // Matched by the pane actions in browser/Page.h.
    pub fn action(&mut self, id: u32, action: u32) {
        if action == 3 {
            self.panes.remove(&id);
            return;
        }
        let pane = self.panes.entry(id).or_default();
        match action {
            1 => pane.visible = true,
            2 => pane.visible = false,
            4 => pane.zoom = !pane.zoom,
            5..=8 => {
                pane.side = Some([Side::Left, Side::Right, Side::Up, Side::Down][(action - 5) as usize]);
                pane.zoom = false;
            }
            9 => {
                pane.side = None;
                pane.zoom = false;
                pane.share = 0.5;
            }
            _ => {}
        }
    }

    pub fn visible(&self, id: u32) -> bool {
        self.panes.get(&id).is_some_and(|p| p.visible)
    }

    pub fn retain(&mut self, keep: impl Fn(u32) -> bool) {
        self.panes.retain(|&id, _| {
            if keep(id) {
                return true;
            }
            self.retired.push(id);
            false
        });
    }

    pub fn nudge(&mut self, id: u32, side: Side) -> bool {
        let across = matches!(side, Side::Left | Side::Right);
        let Some(slot) = self.slots.iter().find(|s| s.id == id && !s.zoom && s.across() == across) else { return false };
        let d = slot.divider;
        let share = slot.share(f64::from(d.x) + f64::from(d.width) / 2.0, f64::from(d.y) + f64::from(d.height) / 2.0);
        if let Some(pane) = self.panes.get_mut(&id) {
            pane.share = (share + if side == slot.side { -0.05 } else { 0.05 }).clamp(0.1, 0.9);
        }
        true
    }

    pub fn resize(&mut self, slot: Slot, point: Option<(f64, f64)>) {
        if let Some(pane) = self.panes.get_mut(&slot.id) {
            pane.share = point.map_or(0.5, |(x, y)| slot.share(x, y).clamp(0.1, 0.9));
        }
    }

    pub fn split(&mut self, id: u32, part: &mut Rect, scale: f64, gap: i32) {
        let Some(pane) = self.panes.get(&id).filter(|p| p.visible) else {
            return;
        };
        let px = |n: f64| (n * scale).round() as i32;
        let parent = *part;
        let can_row = parent.width >= px(340.0) + px(220.0) + gap;
        let can_stack = parent.height >= px(208.0) + px(120.0) + gap;
        let side = match pane.side {
            Some(side @ (Side::Left | Side::Right)) if can_row => side,
            Some(side @ (Side::Up | Side::Down)) if can_stack => side,
            _ if can_row && (parent.width >= px(760.0) || !can_stack) => Side::Right,
            _ => Side::Down,
        };
        let mut slot = Slot {
            id,
            side,
            frame: parent,
            divider: Rect::default(),
            parent,
            zoom: pane.zoom || !(can_row || can_stack),
        };
        // On a very small split keep the original Terminal size behind
        // the browser. Hiding or zooming it never makes the PTY 1x1.
        if !slot.zoom {
            let (start, size, min_web, min_term) = if slot.across() {
                (parent.x, parent.width, px(340.0), px(220.0))
            } else {
                (parent.y, parent.height, px(208.0), px(120.0))
            };
            let room = size - gap;
            let web = ((f64::from(room) * pane.share).round() as i32).clamp(min_web, room - min_term);
            let term = room - web;
            let (a, b, d) = if matches!(side, Side::Left | Side::Up) {
                (start, start + web + gap, start + web)
            } else {
                (start + term + gap, start, start + term)
            };
            let across = slot.across();
            let slice = |pos, length| {
                if across {
                    Rect {
                        x: pos,
                        width: length,
                        ..parent
                    }
                } else {
                    Rect {
                        y: pos,
                        height: length,
                        ..parent
                    }
                }
            };
            *part = slice(b, term);
            slot.frame = slice(a, web);
            slot.divider = slice(d, gap);
        }
        self.slots.push(slot);
    }

    // No messages, string formatting or allocations on ordinary keystrokes.
    pub fn sync(&mut self, view: View, covered: bool, scale: f64) {
        for id in self.retired.drain(..) {
            let _ = view.browser(&format!("forget {id}"));
        }
        let slots = if covered { &[][..] } else { &self.slots };
        if self.sent == slots && (slots.is_empty() || self.scale == scale) {
            return;
        }
        let mut layout = String::from("layout");
        for slot in slots {
            let Rect { x, y, width, height } = slot.frame;
            let pt = |n| (f64::from(n) / scale).round() as i32;
            let _ = write!(
                layout,
                " {},{},{},{},{},{},{}",
                slot.id,
                pt(x),
                pt(y),
                pt(x + width) - pt(x),
                pt(y + height) - pt(y),
                slot.side as u32,
                u8::from(slot.zoom)
            );
        }
        if view.browser(&layout).is_ok() {
            self.sent.clear();
            self.sent.extend_from_slice(slots);
            self.scale = scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_clamps_and_preserves_owner_bounds_on_every_edge() {
        let mut browsers = Browsers::default();
        browsers.action(1, 1);
        for action in 5..=8 {
            browsers.action(1, action);
            for share in [-1.0, 0.5, 2.0] {
                let mut term = Rect {
                    x: 400,
                    y: 655,
                    width: 1801,
                    height: 1207,
                };
                let full = term;
                browsers.slots.clear();
                browsers.panes.get_mut(&1).unwrap().share = share;
                browsers.split(1, &mut term, 2.0, 16);
                let slot = browsers.slots[0];
                let (web, d) = (slot.frame, slot.divider);
                let area = |r: Rect| r.width * r.height;
                assert_eq!(area(term) + area(web) + area(d), area(full));
                assert!(term.width >= 440 && term.height >= 240 && web.width >= 680 && web.height >= 416);
                let overlap =
                    |a: Rect, b: Rect| a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
                assert!(!overlap(term, web) && !overlap(d, term) && !overlap(d, web));
                let ratio = slot.share(f64::from(d.x + d.width / 2), f64::from(d.y + d.height / 2));
                assert!((ratio - f64::from(area(web)) / f64::from(area(web) + area(term))).abs() < 0.001);
            }
        }
    }

    #[test]
    fn narrow_cards_stack_and_background_tabs_do_not_take_space() {
        let mut browsers = Browsers::default();
        browsers.action(4, 1);
        let mut r = Rect {
            width: 650,
            height: 670,
            ..Rect::default()
        };
        browsers.split(2, &mut r, 1.0, 8);
        assert!(browsers.slots.is_empty());
        browsers.split(4, &mut r, 1.0, 8);
        assert_eq!(browsers.slots[0].side, Side::Down);
        assert_eq!(r.height, 331);
        browsers.action(4, 2);
        browsers.split(4, &mut r, 1.0, 8);
        assert_eq!(browsers.slots.len(), 1);
        browsers.retain(|_| false);
        assert_eq!(browsers.retired, [4]);
    }
}
