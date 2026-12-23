//! The keep-awake card in the window (0.31): opened by the cup at the bar's
//! end, over it, on the computer in front. This computer's choice is its
//! settings file's; another's is asked of its Core and set there, which
//! only a person may.
use super::*;
use crate::app::awake_card::{AwakeCard, Outcome};
use crate::settings::Awake;

/// The card, and what another computer answers it.
pub(super) struct Awaking {
    card: AwakeCard,
    heard: Option<mpsc::Receiver<Result<String, String>>>,
}

/// What a computer's Core says of its keeping awake: `{"awake":…,"screen":…}`.
fn read(text: &str) -> Option<(Awake, bool)> {
    let told = crate::chat::js::J::parse(text)?;
    Some((Awake::named(told.str("awake")?)?, told.str("screen") == Some("on")))
}

impl Viewer {
    /// Opens the card over the cup, or closes it where it is open.
    pub(super) fn open_awake(&mut self, view: View) {
        view.request_frame();
        if self.awake_card.take().is_some() {
            return;
        }
        let Some(bar) = &self.bar else { return };
        let Some(anchor) = bar.foot.cup() else { return };
        let here = !self.connection.remote();
        let title = if here { String::new() } else { self.connection.name().to_owned() };
        let mode = here.then_some((self.settings.awake, self.settings.awake_screen));
        let card = AwakeCard::new(self.connection.name().to_owned(), here, &title, mode, anchor, bar.foot.top());
        let heard = (!here).then(|| self.ask_awake(view, vec!["awake".into()]));
        self.awake_card = Some(Awaking { card, heard });
    }

    /// Asks the computer in front's Core about its keeping awake, off the
    /// main thread.
    fn ask_awake(&self, view: View, args: Vec<String>) -> mpsc::Receiver<Result<String, String>> {
        let (tell, heard) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), view.waker());
        let _ = std::thread::Builder::new().name("awake-card".into()).spawn(move || {
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let _ = tell.send(crate::app::projects::request(&connection, &words));
            waker.wake();
        });
        heard
    }

    pub(super) fn awake_input(&mut self, view: View, event: &Event) -> bool {
        let Some(awaking) = &mut self.awake_card else { return false };
        match event {
            Event::Key(_) | Event::Mouse(_) | Event::Left => {}
            // Close Tab closes the card alone, and no tab behind it.
            Event::Command(number) => {
                self.awake_card = None;
                view.request_frame();
                return Command::numbered(*number) == Some(Command::CloseTerminal);
            }
            _ => return false,
        }
        let outcome = awaking.card.input(event, self.size, self.glyphs.scale);
        view.request_frame();
        match outcome {
            Outcome::Stay => true,
            Outcome::Through => {
                // A press elsewhere closes it, and goes on to what is there.
                if matches!(event, Event::Mouse(m) if m.kind == MouseKind::Down) {
                    self.awake_card = None;
                }
                false
            }
            Outcome::Close => {
                self.awake_card = None;
                native::set_pointer(Pointer::Arrow);
                true
            }
            Outcome::Set(awake, screen) => {
                if awaking.card.here {
                    let _ = self.write_setting(view, "awake", awake.word());
                    let _ = self.write_setting(view, "awake-screen", if screen { "on" } else { "sleep" });
                } else {
                    let args = vec!["awake".into(), "set".into(), awake.word().into(), if screen { "on".into() } else { "sleep".into() }];
                    let heard = self.ask_awake(view, args);
                    if let Some(awaking) = &mut self.awake_card {
                        awaking.heard = Some(heard);
                    }
                }
                true
            }
        }
    }

    /// Takes in what another computer answered; follows this computer's
    /// settings and the cup where the bar moved; closes where the computer
    /// in front is another.
    pub(super) fn tend_awake(&mut self) {
        let Some(awaking) = &mut self.awake_card else { return };
        if awaking.card.computer != self.connection.name() {
            self.awake_card = None;
            return;
        }
        if awaking.card.here {
            awaking.card.mode = Some((self.settings.awake, self.settings.awake_screen));
        } else if let Some(heard) = &awaking.heard
            && let Ok(answer) = heard.try_recv()
        {
            awaking.heard = None;
            match answer.map(|text| read(&text)) {
                Ok(Some(mode)) => (awaking.card.mode, awaking.card.refused) = (Some(mode), None),
                Ok(None) => awaking.card.refused = Some("Its answer could not be read.".into()),
                // A Moonship before 0.31 there knows no such request.
                Err(why) if why == crate::projects::UNKNOWN => {
                    (awaking.card.mode, awaking.card.refused) = (None, Some(format!("Update Moonship on {} to choose this here.", self.connection.name())));
                }
                Err(why) => awaking.card.refused = Some(why),
            }
        }
        if let Some(bar) = &self.bar
            && let Some(cup) = bar.foot.cup()
        {
            awaking.card.point(cup, bar.foot.top());
        }
    }

    pub(super) fn draw_awake(&self, over: &mut Vec<Mark<'_>>) {
        if let Some(awaking) = &self.awake_card {
            awaking.card.draw(self.size, self.glyphs.scale, &self.theme, over);
        }
    }

    pub(super) fn describe_awake(&self) -> String {
        self.awake_card.as_ref().map(|awaking| awaking.card.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}
