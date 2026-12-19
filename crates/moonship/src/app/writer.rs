//! A commit message, or a pull request's title and description, written by
//! the person's own agent on the computer that holds the workspace, beside
//! the window: it shows that it writes, can be stopped, and fills the field
//! as text the person corrects. Nothing is committed or sent by itself.
use super::card::{Paint, tint};
use super::connection::Connection;
use super::icons::Icon;
use super::projects::request;
use super::sidebar::Rect;
use super::theme::Theme;
use crate::chat::js::J;
use desktop::window::View;
use std::sync::mpsc;

/// What is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Commit,
    Pull,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Written {
    Message(String),
    Pull { title: String, body: String },
}

/// Who writes for a workspace: its profile, and what it is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Writer {
    pub profile: String,
    pub title: String,
}

/// The button beside a field the agent can write: who writes, and whether
/// it does now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub by: String,
    pub writing: bool,
}

/// How big the button is, in points, and how far from the field's corner.
const SIDE: f64 = 24.;
const INSET: f64 = 5.;

/// Where the text of a field goes, and the button in its top right corner
/// where an agent writes for it: the text keeps clear of that corner.
pub fn corner(field: Rect, scale: f64, button: Option<&Button>) -> (Rect, Option<Rect>) {
    let px = |points: f64| (points * scale).round() as i32;
    if button.is_none() || field.width < px(120.) {
        return (field, None);
    }
    let side = px(SIDE);
    let at = Rect { x: field.x + field.width - side - px(INSET), y: field.y + px(INSET), width: side, height: side };
    (Rect { width: field.width - side - px(INSET), ..field }, Some(at))
}

/// Draws the button: a star that writes, an arc while it writes that is a
/// square to stop it under the pointer; dim where there is nothing to
/// write about. What it says, for the window's description.
pub fn draw(p: &mut Paint<'_, '_>, rect: Rect, theme: &Theme, button: &Button, ready: bool, over: bool, step: u8) -> String {
    let c = theme.chrome;
    if over && (ready || button.writing) {
        p.fill(rect, 6., if button.writing { tint(theme.status_label("error"), 0x24) } else { tint(c.label, 0x16) });
    }
    if button.writing {
        if over {
            let side = p.px(9.);
            let square = Rect { x: rect.x + (rect.width - side) / 2, y: rect.y + (rect.height - side) / 2, width: side, height: side };
            p.fill(square, 2., tint(theme.status_label("error"), 255));
        } else {
            p.sized(rect, Icon::Spinner(step), 14., c.secondary);
        }
        return format!("writing by {}", button.by);
    }
    p.sized(rect, Icon::Agent, 14., if !ready { c.tertiary } else if over { c.label } else { c.secondary });
    format!("{} by {}", if ready { "ready" } else { "off" }, button.by)
}

/// What the button says under the pointer.
pub fn tip(button: &Button, kind: Kind, why_not: Option<&str>) -> String {
    if button.writing {
        return format!("{} is writing. Press to stop.", button.by);
    }
    match (why_not, kind) {
        (Some(why), _) => why.to_owned(),
        (None, Kind::Commit) => format!("Have {} write the message", button.by),
        (None, Kind::Pull) => format!("Have {} write the title and description", button.by),
    }
}

pub struct Writing {
    pub connection: Connection,
    pub id: String,
    pub by: String,
    answer: mpsc::Receiver<Result<Written, String>>,
}

const UPDATE: &str = "Update Moonship on this computer to have its agent write.";

/// A computer's answer to `write`.
pub fn parse(body: &str, kind: Kind) -> Option<Written> {
    let root = J::parse(body)?;
    if root.num("version") != Some(1.) {
        return None;
    }
    match kind {
        Kind::Commit => Some(Written::Message(root.str("message")?.to_owned())),
        Kind::Pull => Some(Written::Pull { title: root.str("title")?.to_owned(), body: root.str("body").unwrap_or_default().to_owned() }),
    }
}

impl Writing {
    /// Asks the profile's agent to write, for the files named or, with none,
    /// what is staged. None where no worker could start.
    pub fn start(view: View, connection: Connection, id: String, kind: Kind, writer: &Writer, files: Vec<String>, how: String) -> Option<Self> {
        let (tx, answer) = mpsc::channel();
        let (asked, of, profile, waker) = (connection.clone(), id.clone(), writer.profile.clone(), view.waker());
        let work = move || {
            let word = if kind == Kind::Commit { "commit" } else { "pr" };
            let mut args = vec!["write", &of, word, &profile];
            // Since 0.31: an older computer does not know it, and says so.
            if kind == Kind::Commit && !how.is_empty() {
                args.extend(["--how", &how]);
            }
            if kind == Kind::Commit && !files.is_empty() {
                args.push("--");
                args.extend(files.iter().map(String::as_str));
            }
            let written = match request(&asked, &args) {
                Ok(body) => parse(&body, kind).ok_or_else(|| UPDATE.to_owned()),
                Err(reason) if reason == crate::projects::UNKNOWN => Err(UPDATE.into()),
                Err(reason) => Err(reason),
            };
            if tx.send(written).is_ok() {
                waker.wake();
            }
        };
        std::thread::Builder::new().name("writer".into()).spawn(work).ok()?;
        Some(Self { connection, id, by: writer.title.clone(), answer })
    }

    /// What was written, once it is.
    pub fn poll(&self) -> Option<Result<Written, String>> {
        match self.answer.try_recv() {
            Ok(written) => Some(written),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("The connection broke off. Try again.".into())),
        }
    }

    /// Stops the agent; its answer says that it stopped.
    pub fn stop(&self) {
        let (connection, id) = (self.connection.clone(), self.id.clone());
        let _ = std::thread::Builder::new().name("writer-stop".into()).spawn(move || request(&connection, &["write-stop", &id]));
    }

    pub fn is(&self, connection: &Connection, id: &str) -> bool {
        self.connection.same(connection) && self.id == id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_answers_with_what_its_agent_wrote() {
        assert_eq!(parse(r#"{"version":1,"message":"Draw less\n\nOnly rows.","by":"Claude Code"}"#, Kind::Commit), Some(Written::Message("Draw less\n\nOnly rows.".into())));
        assert_eq!(parse(r#"{"version":1,"title":"Draw less","body":"- Rows","by":"Codex"}"#, Kind::Pull), Some(Written::Pull { title: "Draw less".into(), body: "- Rows".into() }));
        for bad in ["", "{}", r#"{"version":2,"message":"x"}"#, r#"{"version":1,"title":"x"}"#] {
            assert_eq!(parse(bad, Kind::Commit), None, "{bad}");
        }
    }
}
