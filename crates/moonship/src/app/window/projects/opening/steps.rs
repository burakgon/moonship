//! What is seen of a workspace while it is made: under the line of what is
//! being opened stand its steps, how many of its files are there and what
//! was printed last, with Cancel and the way into the project's own folder.
//! It comes where the computer tells its steps and one takes a moment; Esc
//! puts it away and the workspace is made on.
use super::*;
use crate::app::{
    look::{self, Kind, State},
    starts::{STEPS, Start, Then},
    tasks_page::lines_of,
};

const WIDE: f64 = 440.;
const STEP: f64 = 22.;
const SAID: f64 = 16.;
/// So many of the last lines that were printed.
const LINES: usize = 3;
const BUTTON: f64 = 26.;
const FOLDER: &str = "Work in the Project Folder";
const CANCEL: &str = "Cancel";

/// Where everything of it stands.
struct Card {
    area: Rect,
    /// The first line that was printed: how many there are of them.
    said: (i32, usize),
    folder: Option<Rect>,
    cancel: Rect,
}

impl Viewer {
    /// The one it is about.
    fn watched(&self) -> Option<&Start> {
        let job = self.project_actions.opening.as_ref().filter(|_| self.project_actions.failure.is_none())?;
        let start = self.starting.start(job.start?)?;
        (start.watch.as_ref()?.far.is_some() && matches!(job.launch, Launch::Sent { .. })).then_some(start)
    }

    fn card(&self) -> Option<Card> {
        let start = self.watched()?;
        let scale = self.glyphs.scale;
        let px = |n: f64| (scale * n).round() as i32;
        let main = self.main_workspace();
        let width = px(WIDE).min(main.width - px(24.));
        let printed = start.watch.as_ref()?.far.as_ref()?.says.len().min(LINES);
        let high = |lines: usize| px(HIGH) + px(STEP) * STEPS.len() as i32 + if lines > 0 { px(8.) + px(SAID) * lines as i32 } else { 0 } + px(12. + BUTTON + 12.);
        // In a low window the line alone says that it is on its way.
        let lines = [printed, 0].into_iter().find(|lines| high(*lines) + px(32.) <= main.height)?;
        let area = self.at_foot(width, high(lines));
        let button = |name: &str, end: i32| {
            let wide = look::button_wide(name, false, scale);
            Rect { x: end - wide, y: area.y + area.height - px(12. + BUTTON), width: wide, height: px(BUTTON) }
        };
        let cancel = button(CANCEL, area.x + area.width - px(12.));
        let folder = start.order.in_folder().map(|_| button(FOLDER, cancel.x - px(8.))).filter(|at| at.x >= area.x + px(12.));
        Some(Card { area, said: (area.y + px(HIGH) + px(STEP) * STEPS.len() as i32 + px(8.), lines), folder, cancel })
    }

    /// Where it is, for the line that is its head.
    pub(super) fn steps_area(&self) -> Option<Rect> {
        self.card().map(|card| card.area)
    }

    /// Its head, once it is cancelled.
    pub(super) fn steps_say(&self) -> Option<String> {
        self.watched().filter(|start| start.then().is_some()).map(|_| "Cancelling…".to_owned())
    }

    /// A press on it: its buttons do what they say, and beside them nothing
    /// happens, as it is read.
    pub(super) fn steps_input(&mut self, view: View, event: &Event) -> bool {
        let Event::Mouse(m) = event else { return false };
        let Some(card) = self.card().filter(|card| m.kind == MouseKind::Down && card.area.contains(m.x, m.y)) else { return false };
        let then = match () {
            () if m.button != 0 => None,
            () if card.cancel.contains(m.x, m.y) => Some(Then::Page),
            () => card.folder.filter(|at| at.contains(m.x, m.y)).map(|_| Then::Folder),
        };
        let id = self.watched().map(|start| start.id);
        if let Some((id, then)) = id.zip(then) {
            self.starting.stop(view, id, then);
            self.list_starts(view);
            view.request_frame();
        }
        true
    }

    pub(super) fn describe_steps(&self, rows: &mut String) {
        let (Some(card), Some(far)) = (self.card(), self.watched().and_then(|start| start.watch.as_ref()?.far.as_ref())) else { return };
        let files = far.files.map_or_else(String::new, |(done, of)| format!(" {done}/{of}"));
        rows.push_str(&format!("making {}{files}\n", STEPS[far.step].0));
        rows.extend(far.says.iter().rev().take(card.said.1).rev().map(|line| format!("making-says {line}\n")));
        if let Some(at) = card.folder {
            rows.push_str(&format!("button making-folder {at} {FOLDER}\n"));
        }
        rows.push_str(&format!("button making-cancel {} {CANCEL}\n", card.cancel));
    }

    /// What stands under its head.
    pub(super) fn draw_steps(&self, p: &mut Paint<'_, '_>) {
        let (Some(card), Some(start)) = (self.card(), self.watched()) else { return };
        let Some(far) = start.watch.as_ref().and_then(|watch| watch.far.as_ref()) else { return };
        let chrome = self.theme.chrome;
        let (x, right) = (card.area.x + p.px(34.), card.area.x + card.area.width - p.px(12.));
        for (n, (_, name)) in STEPS.iter().enumerate() {
            let row = Rect { x, y: card.area.y + p.px(HIGH) + p.px(STEP) * n as i32, width: right - x, height: p.px(STEP) };
            let (icon, mark, ink) = match n.cmp(&far.step) {
                std::cmp::Ordering::Less => (Icon::Check, chrome.secondary, chrome.secondary),
                std::cmp::Ordering::Equal => (Icon::Spinner(self.bar.as_ref().map_or(0, Bar::step)), self.theme.accent(), chrome.label),
                std::cmp::Ordering::Greater => (Icon::Dot, chrome.tertiary, chrome.tertiary),
            };
            p.sized(Rect { width: p.px(14.), ..row }, icon, 12., mark);
            // A Terminal alone has no agent to start.
            let name = if n + 1 == STEPS.len() && start.row().agent.is_empty() { "Opening the Terminal" } else { name };
            p.text(Rect { x: x + p.px(20.), width: row.width - p.px(20.), ..row }, name, Style::Tab, Align::Start, ink);
            if let Some((percent, (done, of))) = far.percent().zip(far.files).filter(|_| n == far.step) {
                p.text(row, &format!("{done} of {of} · {percent}%"), Style::Note, Align::End, chrome.secondary);
            }
        }
        for (n, line) in far.says.iter().rev().take(card.said.1).rev().enumerate() {
            let row = Rect { x, y: card.said.0 + p.px(SAID) * n as i32, width: right - x, height: p.px(SAID) };
            // A line without a space goes past its room, too.
            let mut line = lines_of(line, Style::Code, row.width, 1, p.scale).remove(0);
            let room = f64::from(row.width) / p.scale;
            if Style::Code.wide(&line) > room {
                while !line.is_empty() && Style::Code.wide(&format!("{line}…")) > room {
                    line.pop();
                }
                line.push('…');
            }
            p.text(row, &line, Style::Code, Align::Start, chrome.tertiary);
        }
        let state = State::REST.off(start.then().is_some());
        if let Some(at) = card.folder {
            look::button(p, at, FOLDER, None, Kind::Plain, state, &self.theme);
        }
        look::button(p, card.cancel, CANCEL, None, Kind::Plain, state, &self.theme);
    }
}
