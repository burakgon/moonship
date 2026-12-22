//! The bar under a failed action's output (0.31): "Test failed", how many
//! of its tests failed where its output says so, its exit code; then
//! "Ask Claude Code to Fix It" with a caret for the other agents, and "Run
//! again" in the same tab. It stands while the action's Terminal is the
//! one in front and the action's last run there failed.
use super::*;
use crate::app::actions::{Action, State};
use crate::app::card::{Paint, tint};
use crate::app::icons::Icon;
use crate::app::projects::Workspace;
use crate::app::look::{self as the, State as Face};

/// How high the bar is, in points.
const HIGH: f64 = 40.;

/// What the bar knows of the failure in front: its Terminal, and how many
/// tests failed of how many, once its output was read.
#[derive(Default)]
pub(super) struct Failure {
    terminal: u32,
    counted: Option<(u32, u32)>,
    reading: Option<mpsc::Receiver<Option<(u32, u32)>>>,
    /// Where the pointer rests on the bar.
    over: Option<(f64, f64)>,
    /// The button a press began on.
    pressed: Option<Part>,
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

    fn failure_placed(&self, action: &Action) -> Option<Placed> {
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

    /// Reads how many tests failed once for each failure in front.
    fn count_failure(&mut self, view: View, terminal: u32) {
        let failure = &mut self.desk.failure;
        if failure.terminal == terminal && (failure.counted.is_some() || failure.reading.is_some()) {
            if let Some(rx) = &failure.reading
                && let Ok(counted) = rx.try_recv()
            {
                failure.counted = counted.or(Some((0, 0)));
                failure.reading = None;
                view.request_frame();
            }
            return;
        }
        *failure = Failure { terminal, ..Failure::default() };
        let (tx, rx) = mpsc::channel();
        let (route, waker) = (self.connection.clone(), view.waker());
        let spawned = std::thread::Builder::new().name("failure-count".into()).spawn(move || {
            let counted = super::actions::read_rows(&route, terminal, true).and_then(|rows| tests_failed(&rows));
            if tx.send(counted).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.desk.failure.reading = Some(rx);
        }
    }

    pub(super) fn draw_failure_bar(&self, over: &mut Vec<Mark<'_>>) {
        let Some((_, action, _, code)) = self.failed_in_front() else { return };
        let Some(at) = self.failure_placed(&action) else { return };
        let theme = &self.theme;
        let c = &theme.chrome;
        let mut p = Paint { marks: over, scale: self.glyphs.scale };
        let bad = theme.status_label("error");
        p.fill(at.bar, 0., tint(theme.plane(1), 0xff));
        p.fill(Rect { height: p.px(1.).max(1), ..at.bar }, 0., tint(bad, 0x80));
        let x = at.bar.x + p.px(14.);
        let title = format!("{} failed", action.name);
        let title_w = (Style::Heading.wide(&title) * p.scale).ceil() as i32;
        p.text(Rect { x, width: title_w + p.px(4.), ..at.bar }, &title, Style::Heading, Align::Start, bad);
        let said = match self.desk.failure.counted.filter(|(_, all)| *all > 0) {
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
        if matches!(event, Event::Frame | Event::Wake)
            && let Some((_, _, terminal, _)) = self.failed_in_front()
        {
            self.count_failure(view, terminal);
        }
        let Event::Mouse(m) = event else { return false };
        if self.pressed.is_some() || self.held.is_some() {
            return false;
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
        let Some((_, action, _, code)) = self.failed_in_front() else { return String::new() };
        let Some(at) = self.failure_placed(&action) else { return String::new() };
        let counted = self.desk.failure.counted.filter(|(_, all)| *all > 0).map_or_else(String::new, |(f, a)| format!(" {f} of {a}"));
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
