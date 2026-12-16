//! A Helper is a real Terminal. Only the one the user is looking at
//! joins the visible Panes, on top of them, in a place of its own.

use super::{Bar, Button, Line, Rect, Shown, size, status_dot};
use crate::app::card::filled;
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::renderer::{Align, Mark};
use crate::app::theme::Theme;
use std::borrow::Cow;

impl Bar {
    pub fn parent(&self, id: u32) -> Option<u32> {
        self.sidebar.helpers.parent(id)
    }

    pub fn children(&self, id: u32) -> &[u32] {
        self.sidebar.helpers.children(id)
    }

    pub fn popup(&self) -> Option<&Shown> {
        self.shown.last().filter(|shown| self.parent(shown.id).is_some())
    }

    pub fn tip(&self) -> Option<Cow<'_, str>> {
        let (x, y) = self.pointer?;
        if let Some(tip) = self.project_tip(x,y) { return Some(tip); }
        if let Some(tip) = self.machine_tip(x, y) { return Some(tip); }
        if self.browsers.slots.iter().any(|s| s.divider.contains(x, y)) {
            return Some(Cow::Borrowed("Drag to resize · Double-click to balance"));
        }
        Some(Cow::Borrowed(match self.button_at(x, y)? {
            Button::Browser(id) if self.browsers.visible(id) => {
                if cfg!(target_os = "linux") {
                    "Hide Browser Pane (Ctrl+Shift+B)"
                } else {
                    "Hide Browser Pane (⇧⌘B)"
                }
            }
            Button::Browser(_) => {
                if cfg!(target_os = "linux") {
                    "Show Browser Pane (Ctrl+Shift+B)"
                } else {
                    "Show Browser Pane (⇧⌘B)"
                }
            }
            Button::Workspaces(_) => {
                if cfg!(target_os = "linux") { "Workspaces (Ctrl+Alt+Shift+J)" } else { "Workspaces (⌥⌘J)" }
            }
            Button::Review(_) => {
                if cfg!(target_os = "linux") { "Review Changes (Ctrl+Alt+Shift+G)" } else { "Review Changes (⌥⌘G)" }
            }
            Button::NewHelper(_) => {
                if cfg!(target_os = "linux") {
                    "New Helper (Ctrl+Alt+Shift+T) · Right-click to ask or start an agent"
                } else {
                    "New Helper (⌥⌘T) · Right-click to ask or start an agent"
                }
            }
            Button::Agents(_) => "New task in this terminal’s folder. Right-click for more actions.",
            Button::Mode(_) => "Switch between a question and a task with edits (Tab)",
            Button::Send(_) => "Send the current message (Return)",
            Button::Stop(_) => "Stop this turn and keep the conversation (Ctrl-C)",
            Button::Hide(_) => {
                if cfg!(target_os = "linux") {
                    "Hide Helper (Ctrl+Shift+W)"
                } else {
                    "Hide Helper (⌘W)"
                }
            }
            Button::Detach(_) => "Move to Tab",
            Button::Fold(id) if self.folded.contains(&id) => "Show Helpers",
            Button::Fold(_) => "Collapse Helpers",
            Button::Peek(id) => return Some(self.name(id)),
            Button::More(..) => "Go to a Helper",
            Button::RowClose(id) if self.browsers.anchor(id).is_some() => "Close Browser Pane",
            Button::RowClose(_) | Button::Close(_) => "Close Terminal",
            Button::Right(_) => {
                if cfg!(target_os = "linux") {
                    "New Pane to the Right (Ctrl+Shift+D)"
                } else {
                    "New Pane to the Right (⌘D)"
                }
            }
            Button::Below(_) => {
                if cfg!(target_os = "linux") {
                    "New Pane Below (Ctrl+Alt+Shift+D)"
                } else {
                    "New Pane Below (⇧⌘D)"
                }
            }
            Button::Tool(tool) => return Some(self.tool_tip(tool)),
            Button::Terminals => "Find a terminal, project or command",
            Button::NewTerminal => "Open a terminal, chat, file or browser tab",
            Button::Computers => "Computers",
            Button::Unread => "Show all unread terminals on this computer",
            Button::Commands => {
                if cfg!(target_os = "linux") {
                    "Search Commands (Ctrl+Shift+P)"
                } else {
                    "Search Commands (⇧⌘P)"
                }
            }
            Button::Update => return Some(match &self.update {
                Some((_, text, _)) => Cow::Owned(format!("{text} · Review release notes")),
                None => Cow::Borrowed(concat!("What’s New in Moonship ", env!("CARGO_PKG_VERSION"))),
            }),
        }))
    }

    /// Stay near the opener in a Split, but borrow space across a divider
    /// when the opener is small. Leave its header reachable where possible.
    pub(super) fn popup_rect(&self, owner: Rect) -> Rect {
        let px = |points: f64| (points * self.scale).round() as i32;
        let main = self.main_area();
        let axis = |start: i32, span: i32, center: i32, wanted: i32, margin: i32| {
            let margin = margin.min(span / 8);
            let length = wanted.min(span - 2 * margin).max(1);
            let origin = (center - length / 2).clamp(start + margin, start + span - margin - length);
            (origin, length)
        };
        let (x, width) = axis(main.x, main.width, owner.x + owner.width / 2, (owner.width * 7 / 8).clamp(px(660.0), px(1120.0)), px(12.0));
        let (y, height) = axis(main.y, main.height, owner.y + owner.height / 2, (owner.height * 4 / 5).clamp(px(400.0), px(780.0)), px(42.0));
        Rect { x, y, width, height }
    }

    /// The same controls are used for pointing, drawing and describing a
    /// header. Fold overflow into a chooser scoped to just this Terminal.
    pub(super) fn chips(&self, shown: &Shown, actions: &[(Button, Rect)]) -> Vec<(Button, Rect)> {
        let children = self.children(shown.id);
        if children.is_empty() {
            return Vec::new();
        }
        let px = |points: f64| (points * self.scale).round() as i32;
        let header = shown.header;
        let height = px(22.0);
        let gap = px(4.0);
        let mut end = actions.last().map_or(header.x + header.width - px(size::CARD_BUTTON_END), |(_, rect)| rect.x) - gap;
        let space = end - self.header_text_x(header) - px(size::TITLE_LEAST + size::FOLDER_GAP);
        let more = px(36.0);
        if space < more || header.height < height {
            return Vec::new();
        }
        let min = px(76.0) + gap;
        let count = if children.len() <= 3 && children.len() as i32 * min <= space {
            children.len()
        } else {
            ((space - more - gap) / min).min(3) as usize
        };
        let mut buttons = Vec::with_capacity(count + 1);
        let mut push = |button, width| {
            let rect = Rect { x: end - width, y: header.y + (header.height - height) / 2, width, height };
            buttons.push((button, rect));
            end = rect.x - gap;
        };
        let mut room = space;
        if count < children.len() {
            push(Button::More(shown.id, children.len() - count), more);
            room -= more + gap;
        }
        if count > 0 {
            let name = self.names.get(&shown.id).map_or(0, |&(_, _, width)| width);
            let extra = (name - px(size::TITLE_LEAST)).clamp(0, room - count as i32 * min);
            let width = ((room - extra) / count as i32 - gap).min(px(124.0));
            for &id in children[..count].iter().rev() {
                push(Button::Peek(id), width);
            }
        }
        buttons
    }

    pub(super) fn visible_buttons(&self, shown: &Shown) -> Vec<(Button, Rect)> {
        let mut actions = self.card_buttons(shown);
        if self.tab_header(shown) {
            return actions;
        }
        let mut chips = self.chips(shown, &actions);
        let px = |n: f64| (n * self.scale).round() as i32;
        let end = chips.last().or(actions.last()).map_or(shown.header.x + shown.header.width - px(size::HEADER_X), |(_, r)| r.x - px(size::FOLDER_GAP));
        chips.extend(self.header_workspace(shown, end));
        let footer = self.footer_buttons(shown);
        if self.selection() != Some(shown.id) && self.pointed_card() != Some(shown.id) {
            return chips.into_iter().chain(footer).collect();
        }
        actions.extend(chips);
        actions.extend(footer);
        actions
    }

    pub(super) fn conversation_footer(&self, id: u32, rect: Rect) -> Option<Rect> {
        let px = |n: f64| (n * self.scale).round() as i32;
        let height = px(46.);
        (self.conversation(id) && rect.width >= px(235.) && rect.height >= px(185.))
            .then_some(Rect { y: rect.y + rect.height - height, height, ..rect })
    }

    fn footer_buttons(&self, shown: &Shown) -> Vec<(Button, Rect)> {
        let id = shown.id;
        if self.native_chat(id) { return vec![]; }
        let Some(foot) = self.conversation_footer(id, shown.part) else { return vec![] };
        let px = |n: f64| (n * self.scale).round() as i32;
        let send = Rect { x: foot.x + foot.width - px(94.), y: foot.y + px(9.), width: px(82.), height: px(28.) };
        let mut buttons = vec![(Button::Send(id), send)];
        if self.working(id) {
            buttons.push((Button::Stop(id), Rect { x: send.x - px(64.), width: px(58.), ..send }));
        }
        buttons
    }

    pub(super) fn draw_footer(&self, shown: &Shown, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        use crate::app::card::{Paint, tint};
        let id = shown.id;
        if self.native_chat(id) { return; }
        let Some(foot) = self.conversation_footer(id, shown.part) else { return };
        let c = &theme.chrome;
        let px = |n: f64| (n * self.scale).round() as i32;
        let mut p = Paint { marks, scale: self.scale };
        p.fill(Rect {height: px(0.5).max(1), ..foot}, 0., c.rule);
        let mut end = foot.x + foot.width;
        for (button,r) in self.footer_buttons(shown) {
            let hot = self.pointer.is_some_and(|(x,y)| r.contains(x,y));
            let stop = matches!(button, Button::Stop(_));
            let label = if stop { "Stop" } else if self.working(id) { "Queue  ↵" } else { "Send  ↵" };
            p.fill(r, 8., if stop {tint(c.status[4], if hot {48} else {24})} else {tint(c.label, if hot {210} else {255})});
            p.text(r, label, Style::Title, Align::Center, if stop { c.label } else { theme.background });
            end = r.x;
        }
        let state = self.status(id).unwrap_or(0);
        let hint = match state {
            1 => "Working · Type to queue a follow-up",
            2 => "Waiting for your reply",
            3 if self.message(id).starts_with("Task") => "Task finished · Check the changes before continuing",
            3 => "Reply received · Type a follow-up here",
            4 => "Turn failed · Check the error above",
            _ => "Type a message to continue",
        };
        let x = foot.x + px(91.);
        if end - x > px(50.) {
            p.fill(Rect { x, y:foot.y+px(20.), width:px(7.), height:px(7.) }, 4., tint(c.status[state],255));
            p.text(Rect {x:x+px(15.),width:end-x-px(25.),..foot},hint,Style::Message,Align::Start,c.secondary);
        }
    }

    /// The open Helper or one on the way to it, even several levels in.
    fn on_path(&self, id: u32) -> bool {
        let Some(shown) = self.popup() else { return false };
        let mut at = shown.id;
        loop {
            if id == at {
                return true;
            }
            let Some(parent) = self.parent(at) else { return false };
            at = parent;
        }
    }

    pub(super) fn draw_chip<'a>(&'a self, button: Button, rect: Rect, theme: &Theme, marks: &mut Vec<Mark<'a>>) {
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        let over = self.pointer.is_some_and(|(x, y)| rect.contains(x, y));
        let selected = matches!(button, Button::Peek(id) if self.on_path(id));
        let [r, g, b] = if selected { chrome.status[1] } else { chrome.label };
        marks.push(filled(rect, 7.0, self.scale, [r, g, b, if selected { 0x38 } else if over { 0x24 } else { 0x10 }]));
        let base = rect.y + rect.height / 2 + px(4.0);
        let (text, x, width, align) = match button {
            Button::More(_, count) => (Cow::Owned(format!("+{count}")), rect.x, rect.width, Align::Center),
            Button::Peek(id) => {
                let mid = rect.y + rect.height / 2;
                let side = px(7.0);
                let dot = Rect { x: rect.x + px(8.0), y: mid - side / 2, width: side, height: side };
                if let Some(status) = self.status(id) {
                    status_dot(dot, chrome.status[status], self.guessed(id), self.scale, marks);
                } else {
                    let [r, g, b] = chrome.secondary;
                    marks.push(Mark::Icon { icon: Icon::Prompt, x: rect.x + px(5.0), y: mid - px(7.0), color: [r, g, b, 255] });
                }
                (self.name(id), rect.x + px(21.0), rect.width - px(28.0), Align::Start)
            }
            _ => return,
        };
        marks.push(Mark::Label { text, style: Style::Note, x, y: base, width: width.max(0) as u16, align, color: chrome.label });
    }

    /// Keyboard navigation, attention and external focus requests reveal
    /// their destination, even inside a folded branch.
    pub(super) fn reveal(&mut self, mut id: u32) {
        self.reveal = Some(id);
        while let Some(parent) = self.parent(id) {
            self.folded.remove(&parent);
            id = parent;
        }
    }

    /// When folding away the selected Helper, return to the visible parent.
    pub fn fold(&mut self, id: u32) -> bool {
        let closing = self.folded.insert(id);
        if !closing {
            self.folded.remove(&id);
        }
        self.lay_out(self.size, self.scale);
        closing && self.focus().is_some_and(|focus| self.sidebar.helpers.descendants(id).any(|(child, _)| child == focus))
    }

    pub(super) fn fold_rect(&self, line: &Line) -> Option<Rect> {
        if self.children(line.id).is_empty() {
            return None;
        }
        let side = (18.0 * self.scale).round() as i32;
        let rect = line.rect;
        Some(Rect { x: rect.x - side, y: rect.y + (rect.height - side) / 2, width: side, height: side })
    }

    pub(super) fn in_head(&self, y: f64) -> bool {
        y < f64::from(self.list_top())
    }

    pub fn scroll_list(&mut self, dy: f64, precise: bool) -> bool {
        let old = self.scroll;
        let points = if precise { dy } else { dy * (size::ROW + size::ROW_GAP) };
        self.scroll = (old - points * self.scale).clamp(0.0, self.scroll_max);
        if old.round() == self.scroll.round() {
            return false;
        }
        self.drawn.clear();
        self.lay_out(self.size, self.scale);
        true
    }

    /// Scroll the strip and tree together under the fixed window controls.
    /// The hit boxes and the room a drag leaves move with the rows.
    pub(super) fn position_list(&mut self, bottom: i32) {
        let px = |points: f64| (points * self.scale).round() as i32;
        let height = self.list_bottom();
        self.scroll_max = f64::from((bottom + px(size::PAD) - height).max(0));
        let old = self.scroll;
        if height > self.list_top() && let Some(id) = self.reveal.take()
            && let Some(line) = self.lines.iter().find(|line| line.id == id)
        {
            let top = line.rect.y - self.list_top();
            let bottom = line.rect.y + line.rect.height + px(size::PAD) - height;
            self.scroll = self.scroll.max(f64::from(bottom)).min(f64::from(top));
        }
        self.scroll = self.scroll.clamp(0.0, self.scroll_max);
        if old != self.scroll {
            self.drawn.clear();
        }
        let offset = self.scroll.round() as i32;
        if offset == 0 {
            return;
        }
        self.machines.shift(offset);
        for rect in self.lines.iter_mut().map(|line| &mut line.rect)
            .chain(self.places.iter_mut().map(|place| &mut place.rect))
            .chain(self.entries.iter_mut().map(|(_, rect)| rect))
            .chain(&mut self.strip).chain(&mut self.rule).chain(&mut self.room)
        {
            rect.y -= offset;
        }
        for slot in &mut self.slots {
            slot.0 -= f64::from(offset);
        }
    }

    pub(super) fn tree_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let px = |points: f64| (points * self.scale).round() as i32;
        let chrome = &theme.chrome;
        if self.sidebar.helpers.is_empty() {
            return;
        }
        let mut rail = [0; 6];
        let stroke = px(1.0).max(1);
        let (head, bottom) = (self.list_top(), self.size.1 as i32);
        for line in &self.lines {
            let rect = self.drawn(line);
            let depth = line.depth.min(5);
            let mid = rect.y + rect.height / 2;
            rail[depth] = mid + px(9.0);
            if depth > 0 {
                let top = rail[depth - 1].max(head);
                rail[depth - 1] = mid;
                let x = rect.x - px(25.0);
                let end = rect.x - px(if self.children(line.id).is_empty() { 2.0 } else { 17.0 });
                if mid >= top && top < bottom {
                    let vertical = Rect { x, y: top, width: stroke, height: mid.min(bottom) - top + stroke };
                    marks.push(filled(vertical, 0.0, self.scale, chrome.rule));
                    if mid < bottom {
                        let horizontal = Rect { x, y: mid, width: end - x, height: stroke };
                        marks.push(filled(horizontal, 0.0, self.scale, chrome.rule));
                    }
                }
            }
            if rect.y >= bottom || rect.y + rect.height <= head {
                continue;
            }
            if let Some(at) = self.fold_rect(&Line { rect, ..*line }) {
                let icon = if self.folded.contains(&line.id) { Icon::Right } else { Icon::Down };
                let over = self.pointer.is_some_and(|(x, y)| at.contains(x, y));
                let [r, g, b] = if over { chrome.label } else { chrome.secondary };
                let (x, y) = (at.x + at.width / 2 - px(7.0), mid - px(7.0));
                marks.push(Mark::Icon { icon, x, y, color: [r, g, b, 255] });
            }
        }
    }

    /// Draw between the ordinary Panes and the Helper's grid.
    pub fn popup_marks(&self, theme: &Theme) -> Option<Vec<Mark<'_>>> {
        let shown = self.popup()?;
        let rect = shown.part;
        let px = |points: f64| (points * self.scale).round() as i32;
        let mut marks = self.above_panes(theme);
        marks.push(Mark::Shadow {
            x: rect.x, y: rect.y + px(7.0), width: rect.width as u16, height: rect.height as u16,
            radius: px(size::CARD_RADIUS) as u16, soft: px(24.0) as u16, color: [0, 0, 0, 0x68],
        });
        self.card(shown, theme, &mut marks);
        let rule = Rect { y: rect.y + shown.header.height - px(1.0), height: px(0.5).max(1), ..shown.header };
        marks.push(filled(rule, 0.0, self.scale, theme.chrome.rule));
        Some(marks)
    }
}
