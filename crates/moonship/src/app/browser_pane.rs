//! Browser panes live only in the App. The anchor determines their lifetime.
//! Dragging changes only where the pane is displayed.
use super::sidebar::Rect;
use crate::layout::Side;
use desktop::window::View;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dock {
    Beside(u32),
    Tab(usize),
}

#[derive(Debug)]
struct Pane {
    anchor: u32,
    key: u32,
    dock: Dock,
    title: String,
    activity: String,
    visible: bool,
    side: Option<Side>,
    share: f64,
    zoom: bool,
}

#[derive(Default)]
pub struct Browsers {
    // Parents precede children. Moving a single leaf promotes its children
    // first, so a drop onto a former descendant cannot create a cycle.
    panes: Vec<Pane>,
    pub active: Option<u32>,
    pub slots: Vec<Slot>,
    sent: Vec<Slot>,
    scale: f64,
    dragging: bool,
    retired: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub id: u32,
    pub side: Side,
    pub frame: Rect,
    pub divider: Rect,
    pub zoom: bool,
    standalone: bool,
    parent: Rect,
}

impl Slot {
    // One geometry for AppKit, the drag target and the control protocol.
    fn strip_points(self, scale: f64) -> i32 {
        let pt = |v: i32| (f64::from(v) / scale).round() as i32;
        let r = self.frame;
        if pt(r.x + r.width) - pt(r.x) < 620 && pt(r.y + r.height) - pt(r.y) >= 126 { 66 } else { 36 }
    }

    pub fn header(self, scale: f64) -> Rect {
        let height = (f64::from(self.strip_points(scale)) * scale).round() as i32;
        Rect { height: height.min(self.frame.height), ..self.frame }
    }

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
        if matches!(self.side, Side::Right | Side::Down) { 1.0 - first } else { first }
    }

    /// Whether a pixel is where its divider is taken hold of. The page is a
    /// view over the window that keeps its own pointer, so this reaches into
    /// the Terminal beside it, not into the page.
    pub fn grabbed(self, x: f64, y: f64, scale: f64) -> bool {
        if self.zoom {
            return false;
        }
        let (d, reach) = (self.divider, (5. * scale).round() as i32);
        match self.side {
            Side::Right => Rect { x: d.x - reach, width: d.width + reach, ..d },
            Side::Left => Rect { width: d.width + reach, ..d },
            Side::Down => Rect { y: d.y - reach, height: d.height + reach, ..d },
            Side::Up => Rect { height: d.height + reach, ..d },
        }
        .contains(x, y)
    }

    pub fn grip(self, scale: f64) -> Rect {
        let d = self.divider;
        let (w, h) = ((3.0 * scale).round() as i32, (34.0 * scale).round() as i32);
        let (width, height) = if self.across() { (w, h) } else { (h, w) };
        Rect { x: d.x + (d.width - width) / 2, y: d.y + (d.height - height) / 2, width, height }
    }
}

impl Browsers {
    pub fn is_empty(&self) -> bool {
        self.panes.is_empty()
    }

    // The Core allocates Terminal IDs upwards. Local row keys are allocated
    // from the other end, skipping live IDs, and never cross the Core wire.
    fn free_key(&self, used: impl Fn(u32) -> bool) -> u32 {
        (1..=u32::MAX).rev().find(|&k| !used(k) && self.anchor(k).is_none()).unwrap()
    }

    pub fn register(&mut self, id: u32, used: impl Fn(u32) -> bool) {
        if self.key(id).is_none() {
            self.panes.push(Pane {
                anchor: id,
                key: self.free_key(used),
                dock: Dock::Beside(id),
                title: "Browser".into(),
                activity: String::new(),
                visible: false,
                side: None,
                share: 0.5,
                zoom: false,
            });
        }
    }

    pub fn key(&self, id: u32) -> Option<u32> {
        self.panes.iter().find(|p| p.anchor == id).map(|p| p.key)
    }

    pub fn anchor(&self, key: u32) -> Option<u32> {
        self.panes.iter().find(|p| p.key == key).map(|p| p.anchor)
    }

    pub fn title(&self, key: u32) -> Option<&str> {
        self.panes.iter().find(|p| p.key == key).map(|p| p.title.as_str())
    }

    pub fn set_activity(&mut self, id: u32, activity: String) {
        if let Some(p) = self.panes.iter_mut().find(|p| p.anchor == id) {
            p.activity = activity;
        }
    }

    pub fn activity(&self, key: u32) -> Option<&str> {
        self.panes.iter().find(|p| (p.key == key || (!p.visible && p.anchor == key)) && !p.activity.is_empty())
            .map(|p| p.activity.as_str())
    }

    pub fn set_title(&mut self, id: u32, title: &str) {
        if let Some(p) = self.panes.iter_mut().find(|p| p.anchor == id) {
            p.title = title
                .trim()
                .chars()
                .filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
                .take(100)
                .collect();
            if p.title.is_empty() {
                p.title.push_str("Browser");
            }
        }
    }

    pub fn selection(&self) -> Option<u32> {
        self.active.and_then(|id| self.key(id))
    }

    // A detached tab has no Terminal in its row. Its anchor remains the
    // return destination and the lifetime owner.
    pub fn root(&self, id: u32) -> u32 {
        let mut key = self.key(id).unwrap_or(id);
        for pane in self.panes.iter().rev() {
            if pane.key == key
                && let Dock::Beside(parent) = pane.dock
            {
                key = parent;
            }
        }
        key
    }

    pub fn host(&self, id: u32) -> u32 {
        let root = self.root(id);
        self.anchor(root).unwrap_or(root)
    }

    pub fn tab(&self, id: u32) -> bool {
        self.anchor(self.root(id)).is_some()
    }

    pub fn needs_browser_focus(&self, id: u32) -> bool {
        self.tab(id) || self.panes.iter().any(|p| p.anchor == id && p.zoom)
    }

    pub fn visible(&self, id: u32) -> bool {
        self.panes.iter().any(|p| p.anchor == id && p.visible)
    }

    pub fn header_at(&self, x: f64, y: f64, scale: f64) -> Option<u32> {
        self.slots.iter().rev().find(|s| s.header(scale).contains(x, y)).and_then(|s| self.key(s.id))
    }

    pub fn in_order(&self, ids: &mut Vec<u32>) {
        for p in self.panes.iter().filter(|p| p.visible) {
            if !ids.contains(&p.key)
                && let Dock::Beside(parent) = p.dock
                && let Some(i) = ids.iter().position(|&id| id == parent)
            {
                let before = matches!(p.side, Some(Side::Left | Side::Up));
                ids.insert(if before { i } else { i + 1 }, p.key);
            }
        }
    }

    pub fn tabs(&self) -> impl Iterator<Item = (usize, u32)> {
        self.panes.iter().filter_map(|p| match p.dock {
            Dock::Tab(at) if p.visible => Some((at, p.key)),
            _ => None,
        })
    }

    fn lift(&mut self, id: u32) -> Option<Pane> {
        let i = self.panes.iter().position(|p| p.anchor == id)?;
        let pane = self.panes.remove(i);
        let mut target = pane.dock;
        for child in &mut self.panes {
            if child.dock == Dock::Beside(pane.key) {
                child.dock = target;
                if matches!(target, Dock::Tab(_)) {
                    target = Dock::Beside(child.key);
                }
            }
        }
        Some(pane)
    }

    pub fn beside(&mut self, id: u32, target: u32, side: Side) {
        if self.key(id) == Some(target) {
            return;
        }
        if let Some(mut pane) = self.lift(id) {
            pane.dock = Dock::Beside(target);
            pane.side = Some(side);
            pane.share = 0.5;
            pane.zoom = false;
            pane.visible = true;
            self.panes.push(pane);
        }
    }

    pub fn detach(&mut self, id: u32, at: usize) {
        if let Some(mut pane) = self.lift(id) {
            pane.dock = Dock::Tab(at);
            pane.visible = true;
            pane.zoom = false;
            self.panes.push(pane);
        }
    }

    /// Moving a Terminal alone leaves its browsers in the source group.
    pub fn leave_behind(&mut self, id: u32, other: Option<u32>, at: usize) -> bool {
        let mut target = other.map_or(Dock::Tab(at), Dock::Beside);
        let mut moved = false;
        for pane in &mut self.panes {
            if pane.visible && pane.dock == Dock::Beside(id) {
                pane.dock = target;
                pane.zoom = false;
                moved = true;
                if other.is_none() {
                    target = Dock::Beside(pane.key);
                }
            }
        }
        moved
    }

    pub fn select_terminal(&mut self, id: u32) {
        self.active = None;
        for p in &mut self.panes {
            if p.dock == Dock::Beside(id) {
                p.zoom = false;
            }
        }
    }

    // Matched by the pane actions in browser/Page.h.
    pub fn action(&mut self, id: u32, action: u32) {
        if matches!(action, 2 | 3) && self.active == Some(id) {
            self.active = None;
        }
        if action == 3 {
            self.lift(id);
            return;
        }
        if action == 2 {
            if let Some(mut p) = self.lift(id) {
                p.visible = false;
                self.panes.push(p);
            }
            return;
        }
        if action == 1 {
            self.register(id, |key| key == id);
        }
        if (4..=9).contains(&action) && self.key(id) == Some(self.root(id)) {
            self.beside(id, id, Side::Right);
            if action == 4 {
                return;
            }
        }
        let current = self.slots.iter().find(|slot| slot.id == id).map(|s| s.side);
        let Some(pane) = self.panes.iter_mut().find(|p| p.anchor == id) else {
            return;
        };
        match action {
            1 => pane.visible = true,
            4 => {
                if pane.side.is_none() {
                    pane.side = current;
                }
                pane.zoom = !pane.zoom;
            }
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

    pub fn retain(&mut self, keep: impl Fn(u32) -> bool) {
        let mut i = 0;
        while i < self.panes.len() {
            let (id, key) = (self.panes[i].anchor, self.panes[i].key);
            if !keep(id) {
                self.action(id, 3);
                self.retired.push(id);
                continue;
            }
            if keep(key) {
                let new = self.free_key(&keep);
                self.panes[i].key = new;
                for p in &mut self.panes {
                    if p.dock == Dock::Beside(key) {
                        p.dock = Dock::Beside(new);
                    }
                }
            }
            if let Dock::Beside(target) = self.panes[i].dock
                && !keep(target)
                && self.anchor(target).is_none()
            {
                self.panes[i].dock = Dock::Beside(id);
            }
            i += 1;
        }
    }

    pub fn nudge(&mut self, id: u32, side: Side) -> bool {
        let across = matches!(side, Side::Left | Side::Right);
        let Some(slot) = self.slots.iter().find(|s| s.id == id && !s.zoom && s.across() == across) else {
            return false;
        };
        let d = slot.divider;
        let share = slot.share(f64::from(d.x) + f64::from(d.width) / 2.0, f64::from(d.y) + f64::from(d.height) / 2.0);
        if let Some(pane) = self.panes.iter_mut().find(|p| p.anchor == id) {
            pane.share = (share + if side == slot.side { -0.05 } else { 0.05 }).clamp(0.1, 0.9);
        }
        true
    }

    pub fn resize(&mut self, slot: Slot, point: Option<(f64, f64)>) {
        if let Some(pane) = self.panes.iter_mut().find(|p| p.anchor == slot.id) {
            pane.share = point.map_or(0.5, |(x, y)| slot.share(x, y).clamp(0.1, 0.9));
        }
    }

    pub fn split(&mut self, id: u32, part: &mut Rect, scale: f64, gap: i32) {
        Self::branch(&self.panes, &mut self.slots, id, part, scale, gap);
    }

    pub fn standalone(&mut self, area: Rect, scale: f64, gap: i32) -> bool {
        let Some(active) = self.active else { return false };
        if let Some(pane) = self.panes.iter().find(|p| p.anchor == active && p.zoom) {
            self.slots.push(Slot {
                id: active,
                side: pane.side.unwrap_or(Side::Right),
                frame: area,
                parent: area,
                divider: Rect::default(),
                zoom: true,
                standalone: false,
            });
            return true;
        }
        let root = self.root(active);
        let Some(id) = self.anchor(root) else { return false };
        let mut frame = area;
        self.split(root, &mut frame, scale, gap);
        self.slots.push(Slot { id, frame, parent: area, divider: Rect::default(), side: Side::Right, zoom: true, standalone: true });
        true
    }

    fn branch(panes: &[Pane], slots: &mut Vec<Slot>, key: u32, part: &mut Rect, scale: f64, gap: i32) {
        for (i, p) in panes.iter().enumerate() {
            if p.visible && p.dock == Dock::Beside(key) {
                let mut slot = Self::cut(p, part, scale, gap);
                Self::branch(&panes[i + 1..], slots, p.key, &mut slot.frame, scale, gap);
                slots.push(slot);
            }
        }
    }

    fn cut(pane: &Pane, part: &mut Rect, scale: f64, gap: i32) -> Slot {
        let id = pane.anchor;
        let px = |n: f64| (n * scale).round() as i32;
        let parent = *part;
        let compact = matches!(pane.side, Some(Side::Left | Side::Right)) && parent.width < px(560.0) + gap;
        let (web_width, terminal_width) = if compact { (px(180.0), px(120.0)) } else { (px(340.0), px(220.0)) };
        let can_row = parent.width >= web_width + terminal_width + gap;
        let short = matches!(pane.side, Some(Side::Up | Side::Down)) && parent.height < px(328.0) + gap;
        let (web_height, terminal_height) = if short { (px(126.0), px(80.0)) } else { (px(208.0), px(120.0)) };
        let can_stack = parent.height >= web_height + terminal_height + gap;
        let side = match pane.side {
            Some(side @ (Side::Left | Side::Right)) if can_row => side,
            Some(side @ (Side::Up | Side::Down)) if can_stack => side,
            _ if can_row && (parent.width >= px(760.0) || !can_stack) => Side::Right,
            _ => Side::Down,
        };
        let mut slot = Slot { id, side, frame: parent, divider: Rect::default(), parent, zoom: !(can_row || can_stack), standalone: false };
        // On a very small split keep the original Terminal size behind
        // the browser. Hiding or zooming it never makes the PTY 1x1.
        if !slot.zoom {
            let (start, size, min_web, min_term) = if slot.across() {
                (parent.x, parent.width, web_width, terminal_width)
            } else {
                (parent.y, parent.height, web_height, terminal_height)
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
                if across { Rect { x: pos, width: length, ..parent } } else { Rect { y: pos, height: length, ..parent } }
            };
            *part = slice(b, term);
            slot.frame = slice(a, web);
            slot.divider = slice(d, gap);
        }
        slot
    }

    // No messages, string formatting or allocations on ordinary keystrokes.
    pub fn sync(&mut self, view: View, covered: bool, scale: f64, dragging: bool) {
        let dragging = dragging && !self.slots.is_empty();
        if self.dragging != dragging {
            let _ = view.browser(if dragging { "drag-on" } else { "drag-off" });
            self.dragging = dragging;
        }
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
                " {},{},{},{},{},{},{},{},{}",
                slot.id,
                pt(x),
                pt(y),
                pt(x + width) - pt(x),
                pt(y + height) - pt(y),
                slot.side as u32,
                u8::from(slot.zoom),
                u8::from(slot.standalone),
                slot.strip_points(scale)
            );
        }
        if view.browser(&layout).is_ok() {
            // An overlay or a different row can detach the key window.
            // Restore keyboard input only for a selected browser.
            if self.sent.is_empty()
                && let Some(id) = self.active
                && slots.iter().any(|s| s.id == id)
            {
                let _ = view.browser(&format!("focus {id}"));
            }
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
    fn reparenting_browser_groups_cannot_create_cycles_or_change_ownership() {
        let mut panes = Browsers::default();
        for id in 1..=3 {
            panes.action(id, 1);
        }
        let first = panes.key(1).unwrap();
        let second = panes.key(2).unwrap();
        let third = panes.key(3).unwrap();
        panes.beside(2, first, Side::Down);
        panes.beside(3, second, Side::Right);
        panes.beside(1, third, Side::Left);
        let mut order = vec![1];
        panes.in_order(&mut order);
        assert_eq!(order, [1, second, first, third]);
        let mut area = Rect { x: 0, y: 0, width: 2400, height: 1200 };
        let total = area.width * area.height;
        panes.split(1, &mut area, 1.0, 8);
        assert_eq!(panes.slots.len(), 3);
        let area_of = |r: Rect| r.width * r.height;
        let used = panes.slots.iter().map(|s| area_of(s.frame) + area_of(s.divider)).sum::<i32>();
        assert_eq!(area_of(area) + used, total);
        panes.action(2, 3);
        assert_eq!(panes.host(3), 1);
        assert_eq!(panes.anchor(first), Some(1));
        assert_eq!(panes.anchor(third), Some(3));
    }

    #[test]
    fn even_a_core_id_at_the_top_of_the_range_cannot_alias_a_browser_row() {
        let mut panes = Browsers::default();
        panes.register(6, |id| id == u32::MAX);
        panes.action(6, 1);
        let key = panes.key(6).unwrap();
        assert_ne!(key, u32::MAX);
        panes.action(7, 1);
        panes.beside(7, key, Side::Left);
        panes.retain(|id| [6, 7, key, u32::MAX].contains(&id));
        assert_eq!(panes.anchor(key), None);
        assert_eq!(panes.host(7), 6);
        panes.set_title(6, "\u{202e}\nDocs\t");
        assert_eq!(panes.title(panes.key(6).unwrap()), Some("Docs"));
    }

    #[test]
    fn split_clamps_and_preserves_owner_bounds_on_every_edge() {
        let mut browsers = Browsers::default();
        browsers.action(1, 1);
        for action in 5..=8 {
            browsers.action(1, action);
            for share in [-1.0, 0.5, 2.0] {
                let mut term = Rect { x: 400, y: 655, width: 1801, height: 1207 };
                let full = term;
                browsers.slots.clear();
                browsers.panes[0].share = share;
                browsers.split(1, &mut term, 2.0, 16);
                let slot = browsers.slots[0];
                let (web, d) = (slot.frame, slot.divider);
                let area = |r: Rect| r.width * r.height;
                assert_eq!(area(term) + area(web) + area(d), area(full));
                assert!(term.width >= 440 && term.height >= 240 && web.width >= 680 && web.height >= 416);
                let overlap = |a: Rect, b: Rect| a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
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
        let mut r = Rect { width: 650, height: 670, ..Rect::default() };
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
