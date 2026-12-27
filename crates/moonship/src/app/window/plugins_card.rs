//! The page Plugins of Settings, as the window keeps it (ADR-0081): what is
//! pressed there done beside the window, on this computer, and the Plugins
//! read again after each.
use super::*;
use crate::app::plugins_page::{Outcome, PluginsPage};
use crate::plugins::{self, Here, Shown};

/// What the work beside the window brought back.
enum Done {
    Offered(Result<Shown, String>),
    Told(Result<String, String>),
}

#[derive(Default)]
pub(super) struct PluginsCard {
    page: Option<PluginsPage>,
    working: Vec<mpsc::Receiver<(Done, Result<Vec<Here>, String>)>>,
}

impl Viewer {
    /// The page in Settings' place for it: made, and its Plugins read, as
    /// that shows; gone with it.
    pub(super) fn tend_plugins_page(&mut self, view: View, place: Option<crate::app::settings_screen::Place>) {
        let Some(place) = place else {
            self.plugins_card.page = None;
            return;
        };
        if self.plugins_card.page.is_none() {
            self.plugins_card.page = Some(PluginsPage::default());
            self.work_on_plugins(view, || Done::Told(Ok(String::new())));
        }
        if let Some(page) = &mut self.plugins_card.page {
            page.inside = Some(place);
        }
        self.hear_plugins(view);
    }

    /// Takes in what the work beside the window brought.
    pub(super) fn hear_plugins(&mut self, view: View) {
        let mut heard = Vec::new();
        self.plugins_card.working.retain(|answer| match answer.try_recv() {
            Ok(done) => {
                heard.push(done);
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
        });
        let Some(page) = &mut self.plugins_card.page else { return };
        for (done, listed) in heard {
            match done {
                Done::Offered(Ok(shown)) => page.offered(shown),
                Done::Offered(Err(why)) | Done::Told(Err(why)) => page.told(why, true),
                Done::Told(Ok(words)) if words.is_empty() => {}
                Done::Told(Ok(words)) => page.told(words, false),
            }
            match listed {
                Ok(listed) => drop(page.take(listed)),
                Err(why) => page.told(why, true),
            }
            view.request_frame();
        }
    }

    /// Does `work` beside the window, then reads the Plugins again.
    fn work_on_plugins(&mut self, view: View, work: impl FnOnce() -> Done + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let sent = std::thread::Builder::new().name("plugins".into()).spawn(move || {
            let done = work();
            let _ = tx.send((done, plugins::here()));
            waker.wake();
        });
        if sent.is_ok() {
            self.plugins_card.working.push(rx);
        }
    }

    pub(super) fn plugins_input(&mut self, view: View, event: &Event) -> bool {
        match event {
            Event::Command(number) if Command::numbered(*number) == Some(Command::CloseTerminal) => {
                self.close_settings(view, false);
                return true;
            }
            Event::Key(_) | Event::Mouse(_) | Event::Scroll(_) | Event::Left | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } => {}
            _ => return false,
        }
        let Some(page) = &mut self.plugins_card.page else { return false };
        let outcome = page.input(view, event, self.size, self.glyphs.scale);
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_settings(view, false),
            Outcome::Look(source) => self.work_on_plugins(view, move || Done::Offered(plugins::offer(&source, None))),
            Outcome::Update(id) => self.work_on_plugins(view, move || Done::Offered(plugins::offer("", Some(&id)))),
            Outcome::Allow(shown) => self.work_on_plugins(view, move || Done::Told(plugins::allow(&shown))),
            Outcome::Turn(id, on) => self.work_on_plugins(view, move || Done::Told(plugins::set_on(&id, on).map(|()| format!("Turned {id} {}.", if on { "on" } else { "off" })))),
            Outcome::Remove(id) => self.work_on_plugins(view, move || Done::Told(plugins::take_away(&id).map(|()| format!("Removed {id}. What its commands kept stays.")))),
        }
        view.request_frame();
        true
    }

    pub(super) fn plugins_typing(&self) -> bool {
        self.plugins_card.page.as_ref().is_some_and(PluginsPage::typing)
    }

    pub(super) fn draw_plugins_page(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(page) = &self.plugins_card.page
            && let Some(at) = page.draw(self.size, self.glyphs.scale, &self.theme, over)
        {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_plugins_page(&self) -> String {
        self.plugins_card.page.as_ref().map(|page| page.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}
