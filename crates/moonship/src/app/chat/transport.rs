//! One-shot reads triggered by Sidebar changes. No browser, terminal
//! input, folder names, or ambient credentials cross this control path.
use super::*;
use crate::wire::{self, Reply};
use std::{io, sync::mpsc, time::Duration};

pub(super) enum Job {
    Overview,
    Read(String),
    History(String),
    Change(Box<Request>),
}
pub(super) struct Pending {
    out: mpsc::Receiver<Result<Vec<Turn>, &'static str>>,
    pub replying: bool,
}
impl Pending {
    pub fn start(view: View, route: &Connection, job: Job) -> Self {
        let replying = matches!(
            &job,
            Job::Change(req) if matches!(req.as_ref(), Request::Consult(Call::HumanReply { .. } | Call::Continue { .. }))
        );
        let (tx, out) = mpsc::channel();
        let epoch = route.interruptions();
        let r = route.clone();
        let waker = view.waker();
        if std::thread::Builder::new()
            .name("moonship-inbox".into())
            .spawn(move || {
                let result = execute(r, epoch, job);
                if tx.send(result).is_ok() {
                    waker.wake();
                }
            })
            .is_err()
        {
            view.waker().wake();
        }
        Self { out, replying }
    }
    pub fn take(&self) -> Option<Result<Vec<Turn>, &'static str>> {
        match self.out.try_recv() {
            Ok(done) => Some(done),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("Could not contact this computer")),
        }
    }
}
fn execute(route: Connection, epoch: u64, job: Job) -> Result<Vec<Turn>, &'static str> {
    let read = !matches!(job, Job::Change(_));
    let req = match job {
        Job::Overview => Request::Consult(Call::Overview),
        Job::Read(id) => Request::Consult(Call::Get { id, history: false }),
        Job::History(id) => Request::Consult(Call::Get { id, history: true }),
        Job::Change(req) => *req,
    };
    let current = || !route.stale() && !route.retired() && route.interruptions() == epoch;
    let request = || -> io::Result<Reply> {
        let mut s = route.stream(false)?;
        let timeout = Some(Duration::from_secs(if route.remote() { 10 } else { 4 }));
        s.set_read_timeout(timeout)?;
        s.set_write_timeout(timeout)?;
        if !current() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        wire::send(&mut s, &req.encode())?;
        let frame = wire::receive(&mut s, 8 << 20)?;
        Reply::decode(&frame).ok_or_else(|| io::ErrorKind::InvalidData.into())
    };
    if !current() {
        return Err("Computer disconnected");
    }
    let unknown = if read {
        "Couldn’t load updates. Try Refresh."
    } else {
        "Delivery unconfirmed. Check the conversation before retrying."
    };
    match request() {
        Ok(Reply::Turns(turns)) if current() => {
            if let Request::Consult(
                Call::HumanReply { parent, id, text, key }
                | Call::Continue {
                    parent, id, text, key, ..
                },
            ) = &req
                && !matches!(turns.as_slice(),[turn] if turn.user && !turn.id.is_empty()
                   && turn.id != *id && turn.question.parent == *parent
                   && turn.question.text==*text && turn.question.key == *key)
            {
                return Err(unknown);
            }
            Ok(turns)
        }
        Ok(Reply::Done) if matches!(req, Request::DismissQuestions { .. }) && current() => Ok(vec![]),
        Ok(Reply::Failed { reason }) => Err(match reason.as_str() {
            "malformed request" => "Update Moonship on this computer",
            "the opening Terminal is no longer running" => "The original Terminal has closed",
            "the conversation has changed" => "The conversation changed. Check the latest message.",
            "that question is no longer waiting for input" | "that turn has already ended" => {
                "Already handled. Check the conversation."
            }
            "these questions have changed" => "The questions changed. Review them again.",
            "this message is no longer queued" => "This message already started",
            "unknown or expired receipt" => "This result expired",
            _ => "Open the Terminal to continue",
        }),
        _ => Err(unknown),
    }
}
