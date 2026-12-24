//! The bar under a failed action's output (0.31): "Test failed", how many
//! of its tests failed where its output says so, its exit code; then
//! "Ask Claude Code to Fix It" with a caret for the other agents, and "Run
//! again" in the same tab. It stands while the action's Terminal is the
//! one in front and the action's last run there failed, but where a line
//! over the output says that its port is in use.
use super::*;
use crate::app::actions::{Action, State};
use crate::app::card::{Paint, tint};
use crate::app::icons::Icon;
use crate::app::projects::Workspace;
use crate::app::look::{self as the, State as Face};
use super::port_line::Taken;

/// How high the bar is, in points.
const HIGH: f64 = 40.;

/// What the bar knows of the failure in front: its Terminal, by its
/// computer, and what its output says, once that was read.
#[derive(Default)]
pub(super) struct Failure {
    pub(super) of: (String, u32),
    read: Option<Read>,
    reading: Option<mpsc::Receiver<Read>>,
    /// Where the pointer rests on the bar.
    over: Option<(f64, f64)>,
    /// The button a press began on.
    pressed: Option<Part>,
}

/// What the output of a failed action says.
struct Read {
    /// How many tests failed of how many.
    counted: Option<(u32, u32)>,
    /// That a port was in use: who has it is still asked.
    asks: bool,
    taken: Option<Taken>,
}

impl Failure {
    /// Whether the bar waits until it is known if a line over the output
    /// says what helps.
    fn waits(&self) -> bool {
        self.reading.is_some() && self.read.as_ref().is_none_or(|read| read.asks)
    }

    fn counted(&self) -> Option<(u32, u32)> {
        self.read.as_ref()?.counted
    }

    /// The port it could not have, and who has it.
    pub(super) fn taken(&self) -> Option<&Taken> {
        self.read.as_ref()?.taken.as_ref()
    }

    /// Takes in what the thread that reads the output has found: whether
    /// there was something new.
    fn hears(&mut self) -> bool {
        let Some(rx) = &self.reading else { return false };
        let ended = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => true,
            Ok(read) => !self.read.insert(read).asks,
        };
        if ended {
            self.reading = None;
        } else {
            self.hears();
        }
        true
    }
}

/// What can be pressed on the bar.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Ask,
    Others,
    Again,
}

/// Where its parts are.
struct Placed {
    bar: Rect,
    ask: Rect,
    caret: Rect,
    again: Rect,
}

impl Placed {
    fn part(&self, x: f64, y: f64) -> Option<Part> {
        [(Part::Ask, self.ask), (Part::Others, self.caret), (Part::Again, self.again)].into_iter().find(|(_, r)| r.contains(x, y)).map(|(part, _)| part)
    }
}

impl Viewer {
    /// The failed action whose Terminal is in front: its workspace, the
    /// action and its exit code.
    fn failed_in_front(&self) -> Option<(Workspace, Action, u32, i32)> {
        let bar = self.bar.as_ref()?;
        let front = self.panes.get(self.focused)?.id;
        let (ws, actions) = bar.front_actions()?;
        actions.list.iter().find_map(|action| match bar.action_state(ws, &action.id) {
            State::Failed(terminal, code) if terminal == front => Some((ws.clone(), action.clone(), terminal, code)),
            _ => None,
        })
    }

    /// The workspace and the action whose last run, in Terminal `id`,
    /// failed.
    pub(super) fn failed_run(&self, id: u32) -> Option<(Workspace, Action)> {
        let bar = self.bar.as_ref()?;
        let ws = bar.projects.workspace(id)?;
        let failed = |action: &&Action| matches!(bar.action_state(ws, &action.id), State::Failed(terminal, _) if terminal == id);
        let action = bar.projects.actions.as_ref()?.get(&ws.root)?.list.iter().find(failed)?;
        Some((ws.clone(), action.clone()))
    }

    fn failure_placed(&self, action: &Action) -> Option<Placed> {
        if self.desk.failure.waits() || self.port_line_stands() {
            return None;
        }
        let pane = self.panes.get(self.focused)?;
        let scale = self.glyphs.scale;
        let p = |n: f64| (n * scale).round() as i32;
        let (x, y) = (pane.at.0 as i32, pane.at.1 as i32);
        let (w, h) = (pane.room.0 as i32, pane.room.1 as i32);
        if w < p(360.) || h < p(120.) {
            return None;
        }
        let bar = Rect { x, y: y + h - p(HIGH), width: w, height: p(HIGH) };
        let again_w = the::button_wide("Run Again", true, scale);
        let again = Rect { x: bar.x + bar.width - p(12.) - again_w, y: bar.y + (bar.height - p(28.)) / 2, width: again_w, height: p(28.) };
        let ask_w = the::button_wide(&self.ask_words(action), false, scale);
        let caret = Rect { x: again.x - p(8.) - p(24.), width: p(24.), ..again };
        let ask = Rect { x: caret.x - ask_w, width: ask_w, ..again };
        Some(Placed { bar, ask, caret, again })
    }

    /// Where the bar begins, while it stands over the foot of the Terminal
    /// in front.
    pub(super) fn failure_top(&self) -> Option<i32> {
        let (_, action, ..) = self.failed_in_front()?;
        Some(self.failure_placed(&action)?.bar.y)
    }

    /// "Ask Claude Code to Fix It": the one verb, with the agent's name.
    fn ask_words(&self, _action: &Action) -> String {
        format!("Ask {} to Fix It", self.agent_here().unwrap_or_else(|| "the Agent".into()))
    }

    /// Reads the output once for each failure in front: how many tests
    /// failed, and whether a port was in use, and who has it.
    fn read_output(&mut self, view: View, workspace: String, command: String, terminal: u32) {
        let of = self.numbered(terminal);
        if self.desk.failure.of == of {
            return;
        }
        self.desk.failure = Failure { of, ..Failure::default() };
        let (tx, rx) = mpsc::channel();
        let (route, waker) = (self.connection.clone(), view.waker());
        let spawned = std::thread::Builder::new().name("failure-output".into()).spawn(move || {
            let rows = super::actions::read_rows(&route, terminal, true).unwrap_or_default();
            let counted = tests_failed(&rows);
            let named = crate::projects::actions::in_use(crate::projects::actions::after_command(&rows.join("\n"), &command));
            let _ = tx.send(Read { counted, asks: named.is_some(), taken: None });
            waker.wake();
            if let Some(named) = named {
                let taken = Taken::ask(&route, &workspace, &named, terminal);
                let _ = tx.send(Read { counted, asks: false, taken });
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.desk.failure.reading = Some(rx);
        }
    }

    pub(super) fn draw_failure_bar(&self, over: &mut Vec<Mark<'_>>) {
        self.draw_port_line(over);
        let Some((_, action, _, code)) = self.failed_in_front() else { return };
        let Some(at) = self.failure_placed(&action) else { return };
        let theme = &self.theme;
        let c = &theme.chrome;
        let mut p = Paint { marks: over, scale: self.glyphs.scale };
        let bad = theme.status_label("error");
        if let Some(half) = self.panes.get(self.focused).and_then(|pane| pane.half_row(at.bar)) {
            p.fill(half, 0., tint(theme.background, 0xff));
        }
        p.fill(at.bar, 0., tint(theme.plane(1), 0xff));
        p.fill(Rect { height: p.px(1.).max(1), ..at.bar }, 0., tint(bad, 0x80));
        let x = at.bar.x + p.px(14.);
        let title = format!("{} failed", action.name);
        let title_w = (Style::Heading.wide(&title) * p.scale).ceil() as i32;
        p.text(Rect { x, width: title_w + p.px(4.), ..at.bar }, &title, Style::Heading, Align::Start, bad);
        let said = match self.desk.failure.counted().filter(|(_, all)| *all > 0) {
            Some((failed, all)) => format!("{failed} of {all} · exit {code}"),
            None => format!("exit {code}"),
        };
        p.text(Rect { x: x + title_w + p.px(10.), width: at.ask.x - x - title_w - p.px(16.), ..at.bar }, &said, Style::Message, Align::Start, c.secondary);
        let over = self.desk.failure.over;
        let lit = |r: Rect| over.is_some_and(|(px, py)| r.contains(px, py));
        // What the bar is for, and the other agents at its end.
        let ask = Rect { width: at.ask.width + at.caret.width, ..at.ask };
        the::split(&mut p, ask, at.caret.width, &self.ask_words(&action), the::Kind::Main, Face::hover(lit(ask)), theme);
        the::button(&mut p, at.again, "Run Again", Some(Icon::Refresh), the::Kind::Plain, Face::hover(lit(at.again)), theme);
    }

    /// A press on the bar: Ask, the other agents, Run Again. It acts where
    /// it began, on the same button: words chosen in the output above and
    /// let go over the bar are the Terminal's. What stands over the bar has
    /// the event before it.
    pub(super) fn failure_bar_input(&mut self, view: View, event: &Event) -> bool {
        if matches!(event, Event::Frame | Event::Wake) {
            if let Some((ws, action, terminal, _)) = self.failed_in_front() {
                self.read_output(view, ws.id, action.command, terminal);
            }
            if self.desk.failure.hears() {
                view.request_frame();
            }
            self.tend_port_line(view);
        }
        let Event::Mouse(m) = event else { return false };
        // Nor is it reached where the list or the panel lies over it.
        if self.pressed.is_some() || self.held.is_some() || self.bar.as_ref().is_some_and(Bar::over_card) {
            return false;
        }
        if self.port_line_input(view, m) {
            return true;
        }
        let Some((ws, action, _, _)) = self.failed_in_front() else { return false };
        let Some(at) = self.failure_placed(&action) else { return false };
        let inside = at.bar.contains(m.x, m.y);
        let part = at.part(m.x, m.y);
        match m.kind {
            MouseKind::Moved if inside => {
                self.desk.failure.over = Some((m.x, m.y));
                native::set_pointer(Pointer::Arrow);
                view.request_frame();
            }
            MouseKind::Moved => {
                if self.desk.failure.over.take().is_some() {
                    view.request_frame();
                }
            }
            MouseKind::Down if m.button == 0 && !m.second() => self.desk.failure.pressed = part,
            MouseKind::Up if m.button == 0 => {
                let Some(pressed) = self.desk.failure.pressed.take() else { return inside };
                match part.filter(|part| *part == pressed) {
                    Some(Part::Ask) => self.read_failure(view, &ws.id, &action.id, false),
                    Some(Part::Others) => self.read_failure(view, &ws.id, &action.id, true),
                    Some(Part::Again) => self.run_action(view, ws, action),
                    None => {}
                }
                return true;
            }
            _ => {}
        }
        inside || self.desk.failure.pressed.is_some()
    }

    /// The bar in the window's scene.
    pub(super) fn describe_failure_bar(&self) -> String {
        let line = self.describe_port_line();
        let Some((_, action, _, code)) = self.failed_in_front() else { return line };
        let Some(at) = self.failure_placed(&action) else { return line };
        let counted = self.desk.failure.counted().filter(|(_, all)| *all > 0).map_or_else(String::new, |(f, a)| format!(" {f} of {a}"));
        format!(
            "failure-bar {} {} failed{counted} exit {code}\nfailure-button ask {} {}\nfailure-button others {}\nfailure-button again {} Run again\n",
            at.bar,
            action.name,
            at.ask,
            self.ask_words(&action),
            at.caret,
            at.again
        )
    }
}

/// How many tests failed of how many, as a test runner's summary says it:
/// Vitest's "Tests  1 failed | 12 passed (13)", Jest's "Tests: 1 failed,
/// 12 passed, 13 total", Cargo's "test result: FAILED. 12 passed; 1
/// failed", pytest's "1 failed, 12 passed in 0.52s". The last such line
/// counts; none where no line says it.
pub(super) fn tests_failed(rows: &[String]) -> Option<(u32, u32)> {
    rows.iter().rev().find_map(|row| {
        let lower = row.to_lowercase();
        if !lower.contains("failed") || !(lower.contains("passed") || lower.contains("total")) {
            return None;
        }
        let words: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
        let number_before = |name: &str| words.windows(2).find_map(|w| if w[1] == name { w[0].parse::<u32>().ok() } else { None });
        let failed = number_before("failed")?;
        let passed = number_before("passed").unwrap_or(0);
        let skipped = number_before("skipped").unwrap_or(0);
        let total = number_before("total").or_else(|| {
            // Vitest's "(13)" at the end of the line.
            let end = lower.trim_end().strip_suffix(')')?;
            end.rsplit('(').next()?.trim().parse::<u32>().ok()
        });
        let total = total.unwrap_or(failed.checked_add(passed)?.checked_add(skipped)?);
        (failed > 0 && total >= failed).then_some((failed, total))
    })
}

#[cfg(test)]
mod tests {
    use super::tests_failed;

    #[test]
    fn a_test_runners_summary_says_how_many_failed_of_how_many_and_any_other_line_nothing() {
        let rows = |text: &str| text.lines().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(tests_failed(&rows(" ✓ src/a.test.ts (12 tests)\n Tests  1 failed | 12 passed (13)\n Duration 1s")), Some((1, 13)));
        assert_eq!(tests_failed(&rows("Tests:       2 failed, 11 passed, 13 total")), Some((2, 13)));
        assert_eq!(tests_failed(&rows("test result: FAILED. 12 passed; 1 failed; 0 ignored; 0 measured")), Some((1, 13)));
        assert_eq!(tests_failed(&rows("===== 3 failed, 9 passed, 1 skipped in 0.52s =====")), Some((3, 13)));
        for nothing in ["Build failed with 3 errors", "test result: ok. 13 passed; 0 failed", "", "99999999999 failed, 1 passed"] {
            assert_eq!(tests_failed(&rows(nothing)), None, "{nothing}");
        }
    }
}
