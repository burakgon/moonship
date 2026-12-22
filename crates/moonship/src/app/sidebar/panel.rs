//! The panel at the right tells what changed in the workspace in front,
//! lists its files, or finds in them. What is in it belongs to the window;
//! its place, its width and the choice among the three are here.
use super::*;
use crate::app::projects::Workspace;
use crate::app::shipping::{Pill, Pulse};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Panel {
    #[default]
    Changes,
    Files,
    /// Find in the files of the project in front, and replace.
    FindInFiles,
}

/// The type of its tabs.
const SECTION: Style = Style::Title;

impl Panel {
    const ALL: [Panel; 3] = [Panel::Changes, Panel::Files, Panel::FindInFiles];

    pub(super) fn name(self) -> &'static str {
        match self {
            Panel::Changes => "changes",
            Panel::Files => "files",
            Panel::FindInFiles => "find-in-files",
        }
    }

    /// What its tab says: less where there is no room for all of it.
    fn label(self, short: bool) -> &'static str {
        match self {
            Panel::Changes => "Changes",
            Panel::Files => "Files",
            Panel::FindInFiles if short => "Find",
            Panel::FindInFiles => "Find in Files",
        }
    }

    pub(super) fn tip(self) -> Cow<'static, str> {
        match self {
            Panel::Changes => crate::app::shortcuts::hint("What changed in this workspace", crate::app::menus::Command::Review).into(),
            Panel::Files => "The files of this workspace".into(),
            Panel::FindInFiles => crate::app::shortcuts::hint("Find in the files of this workspace", crate::app::menus::Command::FindInProject).into(),
        }
    }

    /// Whether it is of the workspace's files: the tree, or what is found
    /// in them.
    pub fn of_files(self) -> bool {
        matches!(self, Panel::Files | Panel::FindInFiles)
    }
}

/// How wide it starts, and the least and the most a drag makes it.
pub const WIDTH: f64 = 304.0;
const LEAST: f64 = 240.0;
const MOST: f64 = 520.0;
/// What the card keeps beside it.
const CARD: f64 = 420.0;
/// What a Terminal keeps where the panel comes by itself: eighty columns of
/// the text as it is at first. Larger text takes nothing away from the
/// window.
const TERMINAL: f64 = 640.0;
const PILL_GAP: f64 = 8.0;

impl Bar {
    /// The room there is for a panel, in pixels.
    fn panel_room(&self) -> i32 {
        let start = if self.beside() { self.side() } else { self.px(size::EDGE) };
        self.size.0 as i32 - start - self.px(CARD + 2. * size::EDGE)
    }

    /// Whether the window has room for the panel beside the card.
    pub fn panel_fits(&self) -> bool {
        self.panel_room() >= self.px(LEAST) && self.above() >= self.px(300.)
    }

    /// The panel's column, from the window's top to its bottom: beside the
    /// card, or over it.
    pub fn panel(&self) -> Option<Rect> {
        self.panel_beside().or_else(|| self.panel_over())
    }

    pub(super) fn panel_beside(&self) -> Option<Rect> {
        let panel = self.panel_column(self.panel_room());
        let open = self.panel_open.unwrap_or_else(|| {
            let left = self.panel_room() + self.px(CARD) - panel.width;
            left - 2 * self.px(size::MAIN_X) >= self.px(TERMINAL)
        });
        (open && self.panel_fits()).then_some(panel)
    }

    /// In a window too narrow for both, the panel lies over the card while
    /// something is chosen in it, as the list does at the left.
    pub fn panel_over(&self) -> Option<Rect> {
        (self.panel_peeking && !self.panel_fits()).then(|| self.panel_column(self.size.0 as i32 - 2 * self.px(size::EDGE)))
    }

    fn panel_column(&self, room: i32) -> Rect {
        let width = room.min(self.px(self.panel_width));
        Rect { x: self.size.0 as i32 - self.px(size::EDGE) - width, y: 0, width, height: self.above() }
    }

    /// Whether the panel covers what else is at a pixel of the window.
    pub fn panel_covers(&self, x: f64) -> bool {
        self.panel_over().is_some_and(|panel| x >= f64::from(panel.x - self.px(size::EDGE)))
    }

    /// Shows the panel over the card of a narrow window, or puts it away:
    /// whether that changed.
    pub fn peek_panel(&mut self, peeking: bool) -> bool {
        let peeking = peeking && !self.panel_fits();
        std::mem::replace(&mut self.panel_peeking, peeking) != peeking
    }

    /// The workspace the panel is about: that of the Terminal keys go to.
    pub fn workspace_in_front(&self) -> Option<&Workspace> {
        self.workspace_of(self.focus()?)
    }

    pub fn workspace_of(&self, id: u32) -> Option<&Workspace> {
        self.projects.workspace(id).or_else(|| self.projects.workspace(self.sidebar.helpers.root(id)))
    }

    /// Whether a workspace is still there, as far as its computer has told.
    pub fn keeps(&self, id: &str) -> bool {
        !self.projects.ready || self.projects.workspaces.iter().any(|ws| ws.id == id)
    }

    /// What goes on in a workspace, for the panel to see when that changes.
    /// `rows` tells where each Terminal in sight is.
    pub fn pulse(&self, ws: &Workspace, rows: impl Iterator<Item = (u32, u64)>) -> Pulse {
        let told = || ws.terminals.iter().filter_map(|id| self.facts.get(id));
        let ids = |status: &str| told().filter(|facts| facts.exited.is_none() && facts.attention_status() == status).map(|facts| facts.id).collect();
        Pulse {
            branch: ws.branch.clone(),
            programs: told().map(|facts| (facts.id, facts.program.clone(), facts.exited.is_some())).collect(),
            working: ids("working"),
            asking: ids("blocked"),
            // An agent tells by itself when it is done.
            rows: rows.filter(|(id, _)| self.facts.get(id).is_some_and(|facts| facts.status.is_empty())).collect(),
        }
    }

    /// What the panel has under the choice among its three sides.
    pub fn panel_area(&self) -> Option<Rect> {
        let panel = self.panel()?;
        let top = self.px(size::EDGE + size::STRIP);
        Some(Rect { y: top, height: panel.height - top - self.px(size::EDGE), ..panel })
    }

    pub fn panel_grip(&self, x: f64, y: f64) -> bool {
        self.panel_beside().is_some_and(|panel| (x - f64::from(panel.x - self.px(size::EDGE / 2.))).abs() < 5. * self.scale && y >= 0. && y < f64::from(panel.height))
    }

    pub fn resize_panel(&mut self, width: f64) -> bool {
        let most = (f64::from(self.panel_room()) / self.scale).clamp(LEAST, MOST);
        let width = width.round().clamp(LEAST, most);
        std::mem::replace(&mut self.panel_width, width) != width
    }

    pub fn remembered_panel(width: f64) -> f64 {
        width.clamp(LEAST, MOST)
    }

    /// The choice among its three sides, on the line of the tabs.
    pub(super) fn sections(&self) -> Vec<(Button, Rect)> {
        self.section_tabs().into_iter().map(|(section, _, rect)| (Button::Section(section), rect)).collect()
    }

    /// Each side's tab, with its words.
    fn section_tabs(&self) -> Vec<(Panel, &'static str, Rect)> {
        let Some(panel) = self.panel() else { return Vec::new() };
        let height = self.px(size::TAB);
        // Each has room round its words. Where they would stand tight, the
        // last says less; in a narrow panel they do, so that it still ends in
        // it, and before the window's own buttons.
        let (gap, least, fair) = (self.px(4.), self.px(8.), self.px(16.));
        let room = panel.width - self.frame_panel_room() - 2 * gap;
        let wide = |short: bool| Panel::ALL.map(|section| self.wide(SECTION, section.label(short)));
        let short = wide(false).iter().sum::<i32>() + 3 * fair > room;
        let mut words = wide(short);
        let over = words.iter().sum::<i32>() + 3 * least - room;
        words[2] -= over.clamp(0, words[2]);
        let pad = ((room - words.iter().sum::<i32>()) / 3).clamp(least, self.px(20.));
        let mut x = panel.x;
        Panel::ALL
            .into_iter()
            .zip(words)
            .map(|(section, words)| {
                let width = words + pad;
                let rect = Rect { x, y: self.px(size::LINE) - height / 2, width, height };
                x += width + gap;
                (section, section.label(short), rect)
            })
            .collect()
    }

    pub(super) fn panel_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let mut p = Paint { marks, scale: self.scale };
        for (section, words, r) in self.section_tabs() {
            let chosen = section == self.panel;
            let over = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            if chosen || over {
                p.fill(r, 8., if chosen { c.focus } else { c.hover });
            }
            p.text(r, words, SECTION, Align::Center, if chosen || over { c.label } else { c.secondary });
        }
    }

    /// What the panel lies on, over the card of a narrow window.
    pub fn panel_ground(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some(panel) = self.panel_over() else { return };
        let edge = self.px(size::EDGE);
        let ground = Rect { x: panel.x - edge, width: panel.width + 2 * edge, ..panel };
        let (width, height) = (ground.width as u16, ground.height as u16);
        marks.push(Mark::Shadow { x: ground.x, y: 0, width, height, radius: 0, soft: self.px(24.) as u16, color: [0, 0, 0, 0x60] });
        marks.push(filled(ground, 0., self.scale, tint(theme.chrome.window, 255)));
        marks.push(filled(Rect { width: self.px(1.).max(1), ..ground }, 0., self.scale, theme.chrome.edge));
        self.panel_marks(theme, marks);
        self.frame_marks(theme, marks);
    }

    /// The parts of the pill that stands for the panel while it is closed,
    /// each with the number of its color among the Statuses'.
    fn pill_parts(&self) -> Vec<(String, Option<usize>)> {
        match self.pill.filter(|_| self.panel().is_none()) {
            Some(Pill::Lines(added, removed)) => {
                let parts = [('+', added, 3), ('−', removed, 4)];
                parts.into_iter().filter(|(_, count, _)| *count > 0).map(|(sign, count, ink)| (format!("{sign}{count}"), Some(ink))).collect()
            }
            Some(Pill::Files(1)) => vec![("1 file".into(), None)],
            Some(Pill::Files(count)) => vec![(format!("{count} files"), None)],
            Some(Pill::Held(1, _)) => vec![("1 conflict".into(), Some(4))],
            Some(Pill::Held(0, doing)) => vec![(doing.into(), Some(2))],
            Some(Pill::Held(count, _)) => vec![(format!("{count} conflicts"), Some(4))],
            None => vec![],
        }
    }

    /// A branch with files in conflict has a red mark before what it says.
    fn pill_mark(&self) -> bool {
        matches!(self.pill.filter(|_| self.panel().is_none()), Some(Pill::Held(1.., _)))
    }

    /// How wide the panel's button is, with what it says beside its icon.
    pub(super) fn pill_width(&self) -> i32 {
        let parts = self.pill_parts();
        if parts.is_empty() {
            return self.px(size::TAB);
        }
        let texts: i32 = parts.iter().map(|(text, _)| self.pill_text(text) + self.px(PILL_GAP)).sum();
        let mark = if self.pill_mark() { self.px(14. + 5.) } else { 0 };
        self.px(10. + 16. + 10.) + texts + mark
    }

    fn pill_text(&self, text: &str) -> i32 {
        (Style::Pill.wide(text) * self.scale).ceil() as i32 + 1
    }

    pub(super) fn pill_marks(&self, r: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let over = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
        let c = &theme.chrome;
        let mut p = Paint { marks, scale: self.scale };
        if over {
            p.fill(r, 8., c.hover);
        }
        let mut x = r.x + p.px(10.);
        if self.pill_mark() {
            p.sized(Rect { x, width: p.px(14.), ..r }, Icon::Warn, 14., c.status[4]);
            x += p.px(14. + 5.);
        }
        for (text, ink) in self.pill_parts() {
            let width = self.pill_text(&text);
            p.text(Rect { x, width, ..r }, &text, Style::Pill, Align::Start, ink.map_or(c.secondary, |ink| c.status[ink]));
            x += width + p.px(PILL_GAP);
        }
        p.sized(Rect { x, width: p.px(16.), ..r }, Icon::Panel, 16., if over { c.label } else { c.secondary });
    }

    pub(super) fn pill_words(&self) -> String {
        self.pill_parts().into_iter().map(|(text, _)| format!(" {text}")).collect()
    }

    pub(super) fn panel_texts() -> impl Iterator<Item = (Style, String)> {
        [false, true].into_iter().flat_map(|short| Panel::ALL.map(|section| (SECTION, section.label(short).to_owned())))
    }
}
