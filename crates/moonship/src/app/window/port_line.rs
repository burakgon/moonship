//! The line over what a failed action printed where it says that a port of
//! its workspace is in use: who has it, and what helps. Show goes to the
//! Terminal of Moonship that has it; where another program does, Use Other
//! Ports gives the workspace another ten and starts the action again. The
//! bar under the output waits until the line is put away.
use super::*;
use crate::app::actions::State;
use crate::app::card::{Paint, tint};
use crate::app::look;
use crate::app::page::{self, Lit, Notice, NoticeLaid, Tone};
use crate::app::projects;
use crate::app::sidebar::Goes;
use std::collections::HashSet;

/// The room of the cross at the line's end, in points.
const CROSS: f64 = 28.;

/// A port of a workspace's ten that a failed action could not have, and who
/// has it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Taken {
    port: u16,
    holder: Holder,
}

#[derive(Debug, PartialEq, Eq)]
enum Holder {
    /// A Terminal of the same Moonship.
    Terminal(u32),
    /// Another program, by its name where the system tells it.
    Program(Option<String>),
}

impl Taken {
    fn words(&self) -> String {
        match &self.holder {
            Holder::Terminal(id) => format!("Port {} is in use in Terminal {id}.", self.port),
            Holder::Program(Some(name)) => format!("Port {} is in use by {name}.", self.port),
            Holder::Program(None) => format!("Port {} is in use by another program.", self.port),
        }
    }

    fn helps(&self) -> &'static str {
        match self.holder {
            Holder::Terminal(_) => "Show",
            Holder::Program(_) => "Use Other Ports",
        }
    }

    /// Asks a computer who has a port of a workspace that the run in
    /// Terminal `failed` said is in use: of those it `named` the one of the
    /// workspace's ten, else, where it named none, the first in use. None
    /// where it named only others, where the workspace has no ports of its
    /// own, and once nobody has one of them any more.
    pub(super) fn ask(route: &Connection, workspace: &str, named: &[u16], failed: u32) -> Option<Taken> {
        Self::read(&projects::request(route, &["ports", workspace]).ok()?, named, failed)
    }

    fn read(body: &str, named: &[u16], failed: u32) -> Option<Taken> {
        let value = projects::read(body)?;
        let number = |of: &crate::json::Value, key: &str| projects::number(body, of.get(key)?);
        projects::array(&value, "inUse")?.iter().find_map(|used| {
            let port = u16::try_from(number(used, "port")?).ok().filter(|port| named.is_empty() || named.contains(port))?;
            // What the failed run left behind is no Terminal to go to.
            let holder = match number(used, "terminal").filter(|id| *id != failed) {
                Some(id) => Holder::Terminal(id),
                None => Holder::Program(projects::text(used, "program").filter(|name| !name.is_empty())),
            };
            Some(Taken { port, holder })
        })
    }
}

/// What the line knows beside the failure it is about.
#[derive(Default)]
pub(super) struct PortLine {
    /// The failed runs whose line was put away, by their computers.
    pub(super) away: HashSet<(String, u32)>,
    asked: Option<Asked>,
    over: Option<Spot>,
    /// What a press began on.
    pressed: Option<Spot>,
}

/// Other ports asked for a workspace, whose action starts again with them.
struct Asked {
    computer: String,
    workspace: String,
    action: String,
    answer: mpsc::Receiver<Result<(), String>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Spot {
    Words,
    Helps,
    Away,
}

impl PortLine {
    /// Takes out what goes to another window: lines put away, and other
    /// ports asked for.
    pub(super) fn part(&mut self, route: &Connection, goes: &Goes) -> PortLine {
        let here = |computer: &str| computer == route.name();
        PortLine {
            away: self.away.extract_if(|(computer, id)| here(computer) && goes.has(*id)).collect(),
            asked: self.asked.take_if(|asked| here(&asked.computer) && goes.workspace(&asked.workspace)),
            over: None,
            pressed: None,
        }
    }

    pub(super) fn join(&mut self, part: PortLine) {
        let PortLine { away, asked, over: _, pressed: _ } = part;
        self.away.extend(away);
        self.asked = asked.or(self.asked.take());
    }
}

/// Where the line's parts are, and what it says.
struct Laid {
    line: Rect,
    notice: NoticeLaid,
    cross: Rect,
    words: String,
    helps: &'static str,
}

impl Laid {
    fn spot(&self, x: f64, y: f64) -> Option<Spot> {
        if !self.line.contains(x, y) {
            return None;
        }
        let helps = self.notice.spots.rect(page::Part::NoticeButton(0));
        Some(if self.cross.contains(x, y) {
            Spot::Away
        } else if helps.is_some_and(|r| r.contains(x, y)) {
            Spot::Helps
        } else {
            Spot::Words
        })
    }
}

impl Viewer {
    /// The Terminal of the failed run the line is about, on the computer in
    /// front, until the line is put away.
    fn port_taken(&self) -> Option<(u32, &Taken)> {
        let failure = &self.desk.failure;
        let here = failure.of.0 == self.connection.name() && !self.desk.port_line.away.contains(&failure.of);
        Some((failure.of.1, failure.taken().filter(|_| here)?))
    }

    /// The line, while its Terminal is shown with room for it.
    fn port_line(&self) -> Option<Laid> {
        let (terminal, taken) = self.port_taken()?;
        let line = self.bar.as_ref()?.panes().iter().find(|shown| shown.id == terminal)?.notice;
        if line.height == 0 {
            return None;
        }
        let px = |n: f64| (n * self.glyphs.scale).round() as i32;
        let cross = Rect { x: line.x + line.width - px(CROSS + 9.), width: px(CROSS), ..line };
        let (words, helps) = (taken.words(), taken.helps());
        let room = Rect { width: cross.x - line.x - px(5. - page::RIGHT), ..line };
        let notice = page::notice_at(room, &Notice { tone: Tone::Warn, words: &words, buttons: &[helps], ..Notice::default() }, self.glyphs.scale);
        Some(Laid { line, notice, cross, words, helps })
    }

    pub(super) fn port_line_stands(&self) -> bool {
        self.port_line().is_some()
    }

    /// On each frame and wake: the room for the line over its Terminal, and
    /// the action started again once the workspace has other ports.
    pub(super) fn tend_port_line(&mut self, view: View) {
        let over = self.port_taken().map(|(terminal, _)| terminal);
        if self.bar.as_mut().is_some_and(|bar| bar.line_over(over)) {
            self.place();
            view.request_frame();
        }
        let Some(asked) = &self.desk.port_line.asked else { return };
        let answer = match asked.answer.try_recv() {
            Ok(answer) => answer,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Could not ask this computer: try again.".into()),
        };
        let Some(Asked { computer, workspace, action, .. }) = self.desk.port_line.asked.take() else { return };
        if let Err(message) = answer {
            return self.tell_failure(view, &message);
        }
        // With another computer in front it is not started: the ports are
        // the workspace's all the same.
        if computer != self.connection.name() {
            return;
        }
        if let Some(bar) = &mut self.bar {
            bar.projects.refresh();
        }
        if let Some((ws, action)) = self.found_action(&workspace, &action)
            && let Some(bar) = &self.bar
            && matches!(bar.action_state(&ws, &action.id), State::Failed(..))
        {
            self.run_action(view, ws, action);
        }
    }

    pub(super) fn draw_port_line(&self, over: &mut Vec<Mark<'_>>) {
        let Some(at) = self.port_line() else { return };
        let theme = &self.theme;
        let mut p = Paint { marks: over, scale: self.glyphs.scale };
        p.fill(at.line, 0., tint(theme.plane(1), 0xff));
        // A notice has a line over it: that goes on over the cross, and one
        // like it parts the notice from the output.
        let thin = Rect { height: p.px(1.).max(1), ..at.line };
        let end = at.notice.rect.x + at.notice.rect.width;
        p.fill(Rect { x: end, width: thin.x + thin.width - end, ..thin }, 0., theme.edge());
        p.fill(Rect { y: thin.y + at.line.height - thin.height, ..thin }, 0., theme.edge());
        let PortLine { over: lit, pressed, .. } = &self.desk.port_line;
        let part = |spot: &Option<Spot>| (*spot == Some(Spot::Helps)).then_some(page::Part::NoticeButton(0));
        let notice = Notice { tone: Tone::Warn, words: &at.words, buttons: &[at.helps], ..Notice::default() };
        page::notice(&mut p, &at.notice, &notice, Lit { hover: part(lit), pressed: part(pressed), keys: None }, theme, &mut page::quiet);
        look::cross(&mut p, at.cross, *lit == Some(Spot::Away), theme);
    }

    /// The pointer on the line. As on the bar under the output a press acts
    /// where it began. Whether the line has the event.
    pub(super) fn port_line_input(&mut self, view: View, m: &native::Mouse) -> bool {
        let at = self.port_line();
        let spot = at.as_ref().and_then(|at| at.spot(m.x, m.y));
        match m.kind {
            MouseKind::Moved => {
                if std::mem::replace(&mut self.desk.port_line.over, spot) != spot {
                    let cut = at.filter(|at| at.notice.shown != at.words).map(|at| at.words);
                    view.tool_tip(match spot {
                        Some(Spot::Words) => cut.as_deref(),
                        Some(Spot::Away) => Some("Put away"),
                        _ => None,
                    });
                    view.request_frame();
                }
                if spot.is_some() {
                    native::set_pointer(Pointer::Arrow);
                }
            }
            MouseKind::Down if m.button == 0 && !m.second() => {
                self.desk.port_line.pressed = spot;
                view.request_frame();
            }
            MouseKind::Up if m.button == 0 => {
                let Some(pressed) = self.desk.port_line.pressed.take() else { return spot.is_some() };
                view.request_frame();
                match spot.filter(|spot| *spot == pressed) {
                    Some(Spot::Helps) => self.port_helps(view),
                    Some(Spot::Away) => {
                        self.desk.port_line.away.insert(self.desk.failure.of.clone());
                        self.desk.port_line.over = None;
                        view.tool_tip(None);
                        self.tend_port_line(view);
                    }
                    _ => {}
                }
                return true;
            }
            _ => {}
        }
        spot.is_some() || self.desk.port_line.pressed.is_some()
    }

    /// Show, or Use Other Ports.
    fn port_helps(&mut self, view: View) {
        let Some((failed, taken)) = self.port_taken() else { return };
        if let Holder::Terminal(id) = taken.holder {
            let route = self.connection.clone();
            return self.visit_terminal(view, &route, id);
        }
        // Asked once: the action starts again as the answer comes.
        if self.desk.port_line.asked.is_some() {
            return;
        }
        let Some((ws, action)) = self.failed_run(failed) else { return };
        let (tx, answer) = mpsc::channel();
        let (route, workspace, waker) = (self.connection.clone(), ws.id.clone(), view.waker());
        let spawned = std::thread::Builder::new().name("other-ports".into()).spawn(move || {
            let said = projects::request(&route, &["ports", &workspace, "other"]).map(|_| ()).map_err(|reason| if reason == crate::projects::UNKNOWN { projects::older(&route) } else { reason });
            if tx.send(said).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.desk.port_line.asked = Some(Asked { computer: self.connection.name().to_owned(), workspace: ws.id, action: action.id, answer });
        }
    }

    /// The line in the window's scene.
    pub(super) fn describe_port_line(&self) -> String {
        let Some(at) = self.port_line() else { return String::new() };
        let helps = at.notice.spots.rect(page::Part::NoticeButton(0)).unwrap_or_default();
        format!("port-line {} {}\nport-button helps {helps} {}\nport-button away {}\n", at.line, at.words, at.helps, at.cross)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whose the port is that a failed run could not have: a Terminal of
    /// Moonship by its number, any other program by its name.
    #[test]
    fn a_port_in_use_is_said_with_who_has_it() {
        let body = r#"{"version":1,"port":21340,"inUse":[{"port":21340,"program":"node","terminal":12},{"port":21342,"program":"ruby"},{"port":21343}]}"#;
        let says = |named: &[u16], failed| Taken::read(body, named, failed).map(|taken| (taken.words(), taken.helps()));
        assert_eq!(says(&[21340], 9), Some(("Port 21340 is in use in Terminal 12.".into(), "Show")));
        assert_eq!(says(&[3000, 21342], 9), Some(("Port 21342 is in use by ruby.".into(), "Use Other Ports")));
        assert_eq!(says(&[21343], 9), Some(("Port 21343 is in use by another program.".into(), "Use Other Ports")));
        // It named none: the first of them.
        assert_eq!(says(&[], 9).map(|said| said.0), Some("Port 21340 is in use in Terminal 12.".into()));
        // The failed run's own Terminal is no other place to go to.
        assert_eq!(says(&[21340], 12), Some(("Port 21340 is in use by node.".into(), "Use Other Ports")));
        // Free again, or not one of the workspace's; and a workspace
        // without ports.
        assert_eq!(says(&[21341], 9), None);
        assert_eq!(says(&[3000], 9), None);
        assert_eq!(Taken::read(r#"{"version":1}"#, &[], 9), None);
    }
}
