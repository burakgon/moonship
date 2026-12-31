//! The conversations that were at work as every program on their computer
//! ended, as at a restart: none goes on by itself, and one press in the list
//! or in Search goes on with all of them, on every computer that answers.
use super::*;
use crate::app::computers::{Chat, Others};
use crate::app::sidebar::CutOff;
use crate::app::talk::cut::{Cuts, LONGEST, SETTLES};
use crate::app::tidy;

/// How long it is said that all went on.
const TOLD: Duration = Duration::from_secs(6);

#[derive(Default)]
pub(super) struct CutOffs {
    going: Cuts,
    /// Those that went on, and when.
    went: Option<(Vec<Chat>, Instant)>,
}

impl Viewer {
    /// What the list says of them: that they are gone on with, that all went
    /// on, or what there is to go on with. A window of its own says nothing.
    pub(super) fn cut_told(&self, now: Instant) -> Option<Others> {
        if !self.main() {
            return None;
        }
        if let Some((over, chats)) = self.cut_offs.going.stands() {
            return Some(Others::Carrying(over, chats));
        }
        let chats: Vec<Chat> = self.bar.as_ref()?.cut_off().iter().map(CutOff::told).collect();
        if !chats.is_empty() {
            return Some(Others::Cut(chats));
        }
        let (chats, _) = self.cut_offs.went.as_ref().filter(|(_, since)| now.saturating_duration_since(*since) < TOLD)?;
        Some(Others::WentOn(chats.clone()))
    }

    /// The press that goes on with all of them.
    pub(super) fn go_on_with_all(&mut self, view: View) {
        if !self.main() {
            return self.have_main(view, false, |main, view| main.go_on_with_all(view));
        }
        if !self.cut_offs.going.idle() {
            return;
        }
        let all = self.bar.as_ref().map(Bar::cut_off).unwrap_or_default();
        let all: Vec<_> = all.into_iter().filter_map(|cut| Some((self.route_of(&cut.computer)?, cut))).collect();
        if all.is_empty() {
            return;
        }
        self.cut_offs.going.begin(view, all, Instant::now());
        view.waker().wake_after(LONGEST + Duration::from_millis(10));
        self.tell_others(view);
        view.request_frame();
    }

    /// Goes on with them as far as their chats have come.
    pub(super) fn tend_cut_offs(&mut self, view: View) {
        if self.cut_offs.going.idle() {
            return;
        }
        let (now, cut) = (Instant::now(), self.bar.as_ref().map(Bar::cut_off).unwrap_or_default());
        let changed = self.cut_offs.going.tend(&cut, now);
        if changed {
            // One that went on, and is told as cut off still.
            view.waker().wake_after(SETTLES + Duration::from_millis(10));
        }
        let ended = self.cut_offs.going.ended(&cut, now);
        if let Some((went, stay)) = &ended {
            if !went.is_empty() && stay.is_empty() {
                self.cut_offs.went = Some((went.clone(), now));
                view.waker().wake_after(TOLD + Duration::from_millis(10));
            }
            match stay.as_slice() {
                [] => {}
                [(name, why)] => self.toast_failed(view, format!("“{}” did not go on. {why}", crate::app::text_field::visible(name))),
                all => self.toast_failed(view, format!("{} of {} chats did not go on: each says why", all.len(), all.len() + went.len())),
            }
        }
        if changed || ended.is_some() {
            self.tell_others(view);
            view.request_frame();
        }
    }

    /// The × of the line: they stay as they are. A computer that does not hear
    /// of it still tells of its own, and so does the line.
    pub(super) fn leave_cut(&mut self, view: View) {
        let mut computers: Vec<String> = self.bar.as_ref().map(Bar::cut_off).unwrap_or_default().into_iter().map(|cut| cut.computer).collect();
        computers.sort();
        computers.dedup();
        let asks = computers.iter().filter_map(|computer| Some((self.route_of(computer)?, vec!["cut".to_owned(), "leave".to_owned()]))).collect();
        drop(tidy::send(asks, view.waker()));
    }

    /// How Search offers the same, and which they are, or of the only one,
    /// whose name that says, what cut it off; none where there are none.
    pub(super) fn search_cut_off(&self) -> Option<(String, String)> {
        let told = self.cut_told(Instant::now())?;
        let Others::Cut(chats) = &told else { return None };
        let about = match chats.as_slice() {
            [_] => told.why().map(|[why, _]| why)?,
            _ => chats.iter().map(|chat| crate::app::text_field::visible(&chat.name)).collect::<Vec<_>>().join(", "),
        };
        Some((told.words()[0].clone(), about))
    }
}
