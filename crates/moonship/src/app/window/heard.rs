//! The window for a screen reader: the list and the chats in front, told to
//! the system as they stand while somebody hears, and what is new spoken.
use super::*;
use crate::app::talk::heard::{Pressed, Speech};
use desktop::window::heard::{Heard, TOLD};

/// How long after the window told of itself last somebody is taken to hear.
const ASKED: Duration = Duration::from_secs(60);

/// What a press by the reader is on.
#[derive(Debug, Clone)]
enum Does {
    List(sidebar::Action),
    Chat((u32, Pressed)),
}

#[derive(Debug, Default)]
pub(super) struct Reader {
    /// What a press on each does, by its key, as the system was told last.
    does: HashMap<String, Does>,
    told: Option<Instant>,
    speech: Speech,
    /// What was spoken, for the control channel; and whether that hears.
    pub said: Vec<String>,
    pub hears: bool,
}

impl Reader {
    /// Whether a press on it does anything.
    pub fn presses(&self, key: &str) -> bool {
        self.does.contains_key(key)
    }
}

impl Viewer {
    fn is_heard(&self, view: View) -> bool {
        self.hearing.hears || !self.control && view.is_heard()
    }

    /// Tells what is in the window, and speaks what is new. Nothing where
    /// nobody hears.
    pub(super) fn tend_reader(&mut self, view: View) {
        if !self.is_heard(view) {
            return;
        }
        let now = Instant::now();
        if self.key {
            let how = self.settings.chosen.speaks();
            if let Some(bar) = &self.bar {
                let news = if self.has_dialog() { vec![] } else { self.talks.news(&self.connection, bar, how, now) };
                news.into_iter().for_each(|words| self.hearing.speech.add(words));
            }
        }
        if let Some(words) = self.hearing.speech.next(now) {
            if self.control {
                self.hearing.said.push(words);
            } else {
                view.announce(&words, false);
            }
        }
        if let Some(due) = self.hearing.speech.due(now) {
            view.own_waker().wake_after(due + Duration::from_millis(5));
        }
        // While words stream there is a frame for each of them.
        if let Some(told) = self.hearing.told.filter(|told| now.duration_since(*told) < TOLD) {
            view.own_waker().wake_after(TOLD.saturating_sub(now.duration_since(told)) + Duration::from_millis(5));
            return;
        }
        self.hearing.told = Some(now);
        let all = self.heard_now();
        if !self.control {
            view.tell(all);
        }
    }

    /// All that is told, in the order one reads it.
    pub(super) fn heard_now(&mut self) -> Vec<Heard> {
        self.hearing.does.clear();
        let mut all = vec![];
        let Some(bar) = &self.bar else { return all };
        for (heard, action) in bar.read_out() {
            self.hearing.does.insert(heard.key.clone(), Does::List(action));
            all.push(heard);
        }
        if !self.has_dialog() {
            for (heard, does) in self.talks.heard(&self.connection, bar, self.glyphs.scale) {
                if let Some(does) = does {
                    self.hearing.does.insert(heard.key.clone(), Does::Chat(does));
                }
                all.push(heard);
            }
        }
        // One thing alone has the keyboard.
        let beside = self.keys_beside();
        for heard in &mut all {
            heard.keys &= heard.key.starts_with("list ") || !beside && self.key;
        }
        all
    }

    /// Does what a press by the reader is for, as a press of the pointer
    /// there does.
    pub(super) fn press_heard(&mut self, view: View, key: &str) {
        if self.chrome_blocked() {
            return;
        }
        match self.hearing.does.get(key).cloned() {
            Some(Does::List(action)) => self.list_action(view, action),
            Some(Does::Chat(what)) => {
                if let Some(bar) = &self.bar {
                    self.talks.press_heard(view, &self.connection, bar, self.glyphs.scale, &what);
                }
            }
            None => {}
        }
        self.hearing.told = None;
        view.request_frame();
    }

    /// An agent of a conversation that is not in front came to need its
    /// person, or is done: by its name and how it stands.
    pub(super) fn say_elsewhere(&mut self, route: &Connection, alert: &Alert) {
        if self.hearing.told.is_none_or(|told| told.elapsed() > ASKED) {
            return;
        }
        let how = match alert.sound {
            alerts::Sound::Done => "is done",
            alerts::Sound::Blocked => "needs you",
            alerts::Sound::Error => "failed",
            alerts::Sound::Limit => "waits for its plan",
        };
        let Some(bar) = self.bar_at(route) else { return };
        let news: Vec<String> = self.not_in_front(route, &alert.ids).into_iter().map(|id| format!("{} {how}.", bar.name(id))).collect();
        news.into_iter().for_each(|words| self.hearing.speech.add(words));
    }
}
