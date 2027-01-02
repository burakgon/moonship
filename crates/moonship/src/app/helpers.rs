//! What each Helper in a tab of its own was asked and asks now, for its
//! tab's title and its row in the list. The list a computer tells of says
//! only that something changed: its summary of all of them is read then,
//! once. A Terminal's output is never read for it.

use crate::app::{connection::Connection, sidebar::Bar};
use crate::consult::{Call, Turn};
use crate::sys::Waits as _;
use crate::wire::{self, Reply, Request};
use desktop::window::View;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// Of every computer a window showed.
#[derive(Default)]
pub struct Helpers(Vec<Summary>);

/// Which summary it is: the number that changes with it, and the connection
/// it was read on.
type Stamp = (u64, u64);

struct Summary {
    route: Connection,
    /// The one last asked for. One that did not come is not asked for again
    /// until it changed.
    asked: Option<Stamp>,
    coming: Option<Receiver<Option<Vec<Turn>>>>,
    read: Option<(Stamp, Vec<Turn>)>,
}

impl Helpers {
    /// Reads the summary of the computer in front anew where it changed,
    /// and tells the list what it says: whether that changes the list.
    pub fn sync(&mut self, view: View, route: &Connection, bar: &mut Bar) -> bool {
        self.0.retain(|summary| !summary.route.retired());
        if route.stale() || route.retired() || !bar.has_project_chats() {
            return false;
        }
        let at = self.0.iter().position(|summary| summary.route.same(route)).unwrap_or_else(|| {
            self.0.push(Summary { route: route.clone(), asked: None, coming: None, read: None });
            self.0.len() - 1
        });
        let summary = &mut self.0[at];
        match summary.coming.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(came) => {
                summary.coming = None;
                summary.read = summary.asked.zip(came.ok().flatten());
            }
        }
        let now = (bar.inbox_revision(), route.interruptions());
        if summary.coming.is_none() && summary.asked != Some(now) {
            (summary.asked, summary.coming) = (Some(now), Some(ask(view, route)));
        }
        summary.read.as_ref().is_some_and(|(stamp, turns)| *stamp == now && bar.set_chat_summary(turns))
    }
}

/// Asks beside the window, which it wakes with what came.
fn ask(view: View, route: &Connection) -> Receiver<Option<Vec<Turn>>> {
    let (told, coming) = channel();
    let (route, waker) = (route.clone(), view.waker());
    let _ = std::thread::Builder::new().name("moonship-helpers".into()).spawn(move || {
        let _ = told.send(summary(&route));
        waker.wake();
    });
    coming
}

fn summary(route: &Connection) -> Option<Vec<Turn>> {
    let before = route.interruptions();
    let mut stream = route.stream(false).ok()?;
    let most = Some(Duration::from_secs(if route.remote() { 10 } else { 4 }));
    stream.reads_within(most).ok()?;
    stream.writes_within(most).ok()?;
    wire::send(&mut stream, &Request::Consult(Call::Overview).encode()).ok()?;
    let reply = Reply::decode(&wire::receive(&mut stream, 8 << 20).ok()?)?;
    // Lost meanwhile and there again, it may be another computer's by now.
    let same = !route.stale() && !route.retired() && route.interruptions() == before;
    if let Reply::Turns(turns) = reply && same { Some(turns) } else { None }
}
