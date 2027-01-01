//! The panel at the right tells what changed in the workspace in front, lists
//! its files, or shows the simulators and emulators. What is in it belongs to
//! the window; its place, its width and the choice between them are here.
use super::list::{branch_of, cut_middle};
use super::*;
use crate::app::projects::Workspace;
use crate::app::shipping::{Pill, Pulse};
use crate::app::text_field::visible;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Panel {
    #[default]
    Changes,
    Files,
    /// There where the computer has what those need, or where one runs.
    Devices,
}

/// The type of its tabs.
const SECTION: Style = Style::Title;

impl Panel {
    const ALL: [Panel; 3] = [Panel::Changes, Panel::Files, Panel::Devices];

    pub(super) fn name(self) -> &'static str {
        match self {
            Panel::Changes => "changes",
            Panel::Files => "files",
            Panel::Devices => "devices",
        }
    }

    /// What its tab says.
    fn label(self) -> &'static str {
        match self {
            Panel::Changes => "Changes",
            Panel::Files => "Files",
            Panel::Devices => "Devices",
        }
    }

    pub(super) fn tip(self) -> Cow<'static, str> {
        match self {
            Panel::Changes => crate::app::shortcuts::hint("What changed in this workspace", crate::app::menus::Command::Review).into(),
            Panel::Files => "The files of this workspace".into(),
            Panel::Devices => crate::app::shortcuts::hint("Simulators and emulators, live", crate::app::menus::Command::Devices).into(),
        }
    }
}

/// How wide it starts, and the least and the most a drag makes it.
pub const WIDTH: f64 = 304.0;
const LEAST: f64 = 240.0;
/// A tablet on its side has use for this much.
const MOST: f64 = 1000.0;
/// What the card keeps beside it.
const CARD: f64 = 420.0;
/// What a Terminal keeps where the panel comes by itself: eighty columns of
/// the text as it is at first. Larger text takes nothing away from the
/// window.
const TERMINAL: f64 = 640.0;
const PILL_GAP: f64 = 8.0;
/// The panel's icon in its button, with the room around it, where that says
/// something before it.
const PILL_ICON: f64 = 10. + 16. + 10.;
/// A branch's sign before its name there, and the least and the most of that:
/// no more than a sixth of the strip.
const SIGN: f64 = 12. + 4.;
const READ: f64 = 72.;
const NAMED: f64 = 240.;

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
        match self.new_work {
            Some(_) => (self.page_panel && self.panel_fits()).then(|| self.panel_column(self.panel_room())),
            None => self.panel_beside_work(),
        }
    }

    /// The panel beside the Terminals. The page new work is written on
    /// begins without it, and has it open or closed for itself.
    pub(super) fn panel_beside_work(&self) -> Option<Rect> {
        let panel = self.panel_column(self.panel_room());
        let open = self.panel_open.unwrap_or_else(|| {
            let left = self.panel_room() + self.px(CARD) - panel.width;
            left - 2 * self.px(size::MAIN_X) >= self.px(TERMINAL)
        });
        (open && self.filled.is_none() && self.panel_fits()).then_some(panel)
    }

    /// In a window too narrow for both, the panel lies over the card while
    /// something is chosen in it, as the list does at the left.
    pub fn panel_over(&self) -> Option<Rect> {
        (self.panel_peeking && !self.panel_fits()).then(|| self.panel_column(self.size.0 as i32 - 2 * self.px(size::EDGE)))
    }

    fn panel_column(&self, room: i32) -> Rect {
        let width = room.min(self.px(self.panel_width).max(self.sections_least()));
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

    /// Opens the panel or closes it, as the user wants it from now on: for
    /// as long as the page new work is written on shows where that is in
    /// front. Whether that is something to remember.
    pub fn open_panel(&mut self, open: bool) -> bool {
        if self.new_work.is_some() {
            self.page_panel = open;
            return false;
        }
        self.panel_open.replace(open) != Some(open)
    }

    /// The workspace the panel is about: that of the Terminal keys go to,
    /// or the one new work is written for.
    pub fn workspace_in_front(&self) -> Option<&Workspace> {
        match &self.new_work {
            Some(page) => self.projects.find(page.of.as_deref()?),
            None => self.focus().map_or_else(|| self.held_workspace(), |id| self.workspace_of(id)),
        }
    }

    pub fn workspace_of(&self, id: u32) -> Option<&Workspace> {
        self.projects.workspace(id).or_else(|| self.projects.workspace(self.sidebar.helpers.root(id)))
    }

    /// The agents, each once, that a Terminal of a workspace has and no chat:
    /// what one starts with is what it keeps until it ends, and has again as
    /// it wakes. Many tell nothing of how they are.
    pub fn agents_in_terminals(&self, ws: &Workspace) -> Vec<crate::agents::Agent> {
        let runs = |id: &&u32| self.chat_of(**id).is_none() && self.facts.get(*id).is_some_and(|facts| facts.exited.is_none());
        let mut agents: Vec<_> = Vec::new();
        for agent in ws.terminals.iter().filter(runs).filter_map(|&id| self.agent_in(id)) {
            if !agents.contains(&agent) {
                agents.push(agent);
            }
        }
        agents
    }

    /// Whether a workspace, or a repository of one, is still there, as far as
    /// its computer has told.
    pub fn keeps(&self, id: &str) -> bool {
        !self.projects.ready || self.projects.row_of(id).is_some()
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

    /// What the panel has under the choice between its two sides.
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
        let width = crate::between(width.round(), LEAST, most);
        std::mem::replace(&mut self.panel_width, width) != width
    }

    pub fn remembered_panel(width: f64) -> f64 {
        width.clamp(LEAST, MOST)
    }

    /// Whether the panel has the devices of the computer in front, and
    /// whether something came up there that was not looked at. Whether that
    /// is another way than it was.
    pub fn tell_devices(&mut self, there: bool, news: bool) -> bool {
        std::mem::replace(&mut self.devices, (there, news)) != (there, news)
    }

    /// The sides it has now.
    fn sides(&self) -> impl Iterator<Item = Panel> {
        let devices = self.devices.0 || self.panel == Panel::Devices;
        Panel::ALL.into_iter().filter(move |side| devices || *side != Panel::Devices)
    }

    /// What its tabs take at the least, with the window's own buttons after
    /// them.
    fn sections_least(&self) -> i32 {
        self.sides().map(|side| self.wide(SECTION, side.label()) + self.px(8. + 4.)).sum::<i32>() + self.frame_panel_room()
    }

    /// The choice between its sides, on the line of the tabs.
    pub(super) fn sections(&self) -> Vec<(Button, Rect)> {
        self.section_tabs().into_iter().map(|(section, rect)| (Button::Section(section), rect)).collect()
    }

    /// Each side's tab.
    fn section_tabs(&self) -> Vec<(Panel, Rect)> {
        let Some(panel) = self.panel() else { return Vec::new() };
        let (height, gap) = (self.px(size::TAB), self.px(4.));
        let sides: Vec<(Panel, i32)> = self.sides().map(|section| (section, self.wide(SECTION, section.label()))).collect();
        // Each has room round its words: less in a narrow panel, so that the
        // last ends before the window's own buttons.
        let count = sides.len() as i32;
        let room = panel.width - self.frame_panel_room() - gap * (count - 1);
        let pad = crate::between((room - sides.iter().map(|(_, words)| words).sum::<i32>()) / count, self.px(8.), self.px(20.));
        let mut x = panel.x;
        sides
            .into_iter()
            .map(|(section, words)| {
                let width = words + pad;
                let rect = Rect { x, y: self.px(size::LINE) - height / 2, width, height };
                x += width + gap;
                (section, rect)
            })
            .collect()
    }

    pub(super) fn panel_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let mut p = Paint { marks, scale: self.scale };
        for (section, r) in self.section_tabs() {
            let chosen = section == self.panel;
            let over = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            if chosen || over {
                p.fill(r, 8., if chosen { c.focus } else { c.hover });
            }
            p.text(r, section.label(), SECTION, Align::Center, if chosen || over { c.label } else { c.secondary });
            if section == Panel::Devices && self.devices.1 {
                p.fill(Rect { x: r.x + r.width - p.px(7.), y: r.y + p.px(4.), width: p.px(6.), height: p.px(6.) }, 3., tint(c.status[2], 255));
            }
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
        let Some(pill) = self.pill.filter(|_| self.panel().is_none()) else { return vec![] };
        match pill {
            Pill::Lines(added, removed) => {
                let parts = [('+', added, 3), ('−', removed, 4)];
                parts.into_iter().filter(|(_, count, _)| *count > 0).map(|(sign, count, ink)| (format!("{sign}{count}"), Some(ink))).collect()
            }
            Pill::Files(1) => vec![("1 file".into(), None)],
            Pill::Files(count) => vec![(format!("{count} files"), None)],
            Pill::Held(..) => pill.waits().into_iter().map(|(word, ink)| (word, Some(ink))).collect(),
        }
    }

    /// A branch with files in conflict has a red mark before what it says.
    fn pill_mark(&self) -> bool {
        matches!(self.pill.filter(|_| self.panel().is_none()), Some(Pill::Held(1.., _)))
    }

    /// Which branch what is in front is on, by its name: the one place over the
    /// work that says it, whatever the work is. The panel says it itself while
    /// it is open.
    fn pill_branch(&self) -> Option<String> {
        let ws = self.workspace_in_front().filter(|_| self.panel().is_none() && self.new_work.is_none())?;
        branch_of(ws).map(visible)
    }

    /// How wide the panel's button is, with what it says beside its icon.
    pub(super) fn pill_width(&self) -> i32 {
        if self.pill_parts().is_empty() { self.px(size::TAB) } else { self.pill_least() }
    }

    fn pill_least(&self) -> i32 {
        let texts: i32 = self.pill_parts().iter().map(|(text, _)| self.pill_text(text) + self.px(PILL_GAP)).sum();
        self.px(PILL_ICON) + texts + if self.pill_mark() { self.px(14. + 5.) } else { 0 }
    }

    /// The same with the branch before that, of whose name as much is said as
    /// there is room for in `most`, and the room it keeps: that of the longest
    /// name among the tabs of the strip, so that they stay where they are as
    /// another comes to the front. None where the name could not be read.
    pub(super) fn pill_on(&self, most: i32) -> Option<(i32, i32)> {
        let name = self.pill_branch()?;
        let beside = self.pill_least() + self.px(SIGN + PILL_GAP);
        let wide = |name: &str| self.pill_text(name).min(self.px(NAMED)).min((self.strip().width / 6).max(self.px(READ)));
        let said = wide(&name).min(most - beside);
        let there = self.workspace_in_front().map(|ws| self.strip_of(&ws.id)).unwrap_or_default();
        let names = there.into_iter().filter_map(|id| branch_of(self.projects.find(id)?));
        let kept = names.map(|name| wide(&visible(name))).max().unwrap_or(0).min(most - beside).max(said);
        (said >= wide(&name).min(self.px(READ))).then_some((beside + said, beside + kept))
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
        let left = r.width - self.pill_least();
        if let Some(name) = self.pill_branch().filter(|_| left > 0) {
            p.sized(Rect { x, width: p.px(12.), ..r }, Icon::Branch, 12., c.tertiary);
            let named = Rect { x: x + p.px(SIGN), width: left - p.px(SIGN + PILL_GAP), ..r };
            p.text(named, &cut_middle(Style::Pill, &name, named.width, self.scale), Style::Pill, Align::Start, if over { c.label } else { c.secondary });
            x += left;
        }
        if self.pill_mark() {
            p.sized(Rect { x, width: p.px(14.), ..r }, Icon::Warn, 14., c.status[4]);
            x += p.px(14. + 5.);
        }
        for (text, ink) in self.pill_parts() {
            let width = self.pill_text(&text);
            p.text(Rect { x, width, ..r }, &text, Style::Pill, Align::Start, ink.map_or(c.secondary, |ink| c.status[ink]));
            x += width + p.px(PILL_GAP);
        }
        let icon = Rect { x, width: p.px(16.), ..r };
        p.sized(icon, Icon::Panel, 16., if over { c.label } else { c.secondary });
        if self.devices.1 {
            p.fill(Rect { x: icon.x + p.px(12.), y: r.y + p.px(5.), width: p.px(6.), height: p.px(6.) }, 3., tint(c.status[2], 255));
        }
    }

    pub(super) fn pill_words(&self, r: Rect) -> String {
        let on = self.pill_branch().filter(|_| r.width > self.pill_least()).map(|name| format!(" on {name}"));
        on.into_iter().chain(self.pill_parts().into_iter().map(|(text, _)| format!(" {text}"))).collect()
    }

    /// What the pointer resting on it says: the branch whole, which it may have
    /// cut or had no room for.
    pub(super) fn pill_tip(&self, button: Button) -> Option<String> {
        let name = self.pill_branch().filter(|_| button == Button::Panel)?;
        Some(format!("On {name}\n{}", button.tip()))
    }

    pub(super) fn panel_texts() -> impl Iterator<Item = (Style, String)> {
        Panel::ALL.into_iter().map(|section| (SECTION, section.label().to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::Agent;

    /// Also one that sleeps, or that never tells how it is; not a chat, a
    /// shell or what has ended.
    #[test]
    fn a_workspace_has_the_agents_whose_terminals_have_not_ended() {
        let mut bar = Bar::new(Default::default());
        let mut told = |id: u32, facts: Facts| drop(bar.facts.insert(id, Facts { id, ..facts }));
        told(1, Facts { program: "zsh".into(), app: "claude-code".into(), status: "done".into(), ..Facts::default() });
        told(2, Facts { program: "zsh".into(), app: "codex".into(), status: "idle".into(), sleep: crate::asleep::ASLEEP, ..Facts::default() });
        told(3, Facts { program: "zsh".into(), app: "kimi".into(), ..Facts::default() });
        told(4, Facts { program: "opencode".into(), ..Facts::default() });
        told(5, Facts { program: "pi".into(), exited: Some(0), ..Facts::default() });
        told(6, Facts { program: "zsh".into(), ..Facts::default() });
        told(7, Facts { program: "moonship".into(), app: "pi".into(), status: "done".into(), ..Facts::default() });
        told(8, Facts { program: "claude".into(), ..Facts::default() });
        bar.sidebar.chats = vec![(7, "a-chat".into())];
        let ws = Workspace { terminals: (1..=8).collect(), ..crate::app::projects::told::rows("one").swap_remove(0) };
        let kimi = Agent::offered("kimi").unwrap();
        assert_eq!(bar.agents_in_terminals(&ws), [Agent::Claude, Agent::Codex, kimi, Agent::OpenCode]);
    }
}
