//! What the pointer, the trackpad and the keyboard do on a device's screen:
//! a press is a finger, with Option held two of them, two fingers on the
//! trackpad push what is there, and what is typed is typed there.
use super::*;
use desktop::window::{Glide, Pinch, Scroll};

/// How long after the last of it two fingers that spread are lifted.
const LIFTS: Duration = Duration::from_millis(130);
/// How far each of them is from the middle as they begin.
const APART: f64 = 0.12;
/// What a wheel's line is, in points of this window.
const LINE: f64 = 36.;

/// Two fingers that spread or meet round a place.
struct Spread {
    x: f64,
    y: f64,
    by: f64,
    last: Instant,
}

/// The fingers on a device's screen.
#[derive(Default)]
pub(super) struct Hand {
    /// The device they are on, and where the first one is.
    on: Option<(String, (f64, f64))>,
    /// There is a second one: across the middle from the first, or beside
    /// it so far away.
    second: Option<Second>,
    spread: Option<Spread>,
}

impl Hand {
    pub(super) fn is_down(&self) -> bool {
        self.on.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Second {
    Across,
    Beside(f64, f64),
}

impl Second {
    fn of(self, (x, y): (f64, f64)) -> (f64, f64) {
        match self {
            Second::Across => (1. - x, 1. - y),
            Second::Beside(dx, dy) => ((x + dx).clamp(0., 1.), (y + dy).clamp(0., 1.)),
        }
    }
}

/// Fingers as they are told: which, what it does (0 down, 1 moved, 2 up), and
/// where, in parts of the screen.
fn at(phase: u8, places: &[(f64, f64)]) -> J {
    let one = |(which, (x, y)): (usize, &(f64, f64))| J::Arr(vec![J::Num(which as f64), J::Num(phase.into()), J::Num(*x), J::Num(*y)]);
    J::Arr(places.iter().enumerate().map(one).collect())
}

/// Where in the screen a place of the window is, however far outside.
fn within(screen: Rect, x: f64, y: f64) -> (f64, f64) {
    let part = |n: f64, from: i32, long: i32| ((n - f64::from(from)) / f64::from(long.max(1))).clamp(0., 1.);
    (part(x, screen.x, screen.width), part(y, screen.y, screen.height))
}

impl Devices {
    fn touches(&self, id: &str, phase: u8, first: (f64, f64), second: Option<Second>) {
        let places: Vec<_> = [Some(first), second.map(|second| second.of(first))].into_iter().flatten().collect();
        self.side.touch(self.side.tell("touch", id).with("at", at(phase, &places)));
    }

    /// Lifts whatever is on the screen.
    fn lifts(&mut self) {
        if let Some((id, place)) = self.hand.on.take() {
            let second = self.hand.second.take();
            self.touches(&id, 2, place, second);
        }
        self.ends_spread();
    }

    fn ends_spread(&mut self) {
        if let (Some(spread), Some(id)) = (self.hand.spread.take(), self.front.clone()) {
            self.spreads(&id, 2, &spread);
        }
    }

    fn spreads(&self, id: &str, phase: u8, spread: &Spread) {
        let off = (APART * spread.by).clamp(0.015, 0.6);
        let place = |by: f64| ((spread.x + by * off * 0.6).clamp(0., 1.), (spread.y + by * off).clamp(0., 1.));
        self.side.touch(self.side.tell("touch", id).with("at", at(phase, &[place(-1.), place(1.)])));
    }

    fn key(&self, id: &str, usage: u32, down: bool) {
        self.side.say(&self.side.tell("key", id).with("usage", u64::from(usage)).with("down", down));
    }

    /// A key pressed together with others, down and up again.
    fn chord(&self, id: &str, with: &[u32], usage: u32) {
        with.iter().for_each(|&one| self.key(id, one, true));
        self.key(id, usage, true);
        self.key(id, usage, false);
        with.iter().rev().for_each(|&one| self.key(id, one, false));
    }

    /// The keys that copy, paste and select all on a device: Command's on an
    /// Apple one, Control's on an Android.
    fn edit(&self, id: &str, letter: char) {
        let with = if self.side.device(id).is_some_and(|one| one.system == System::Ios) { 227 } else { 224 };
        self.chord(id, &[with], 4 + u32::from(letter) - u32::from('a'));
    }

    /// Text that is in the device's clipboard now goes in where it types.
    pub(super) fn pastes_there(&self, id: &str) {
        self.edit(id, 'v');
    }
}

impl Viewer {
    /// Nothing is pressed on a device any more, and it has the keys no longer.
    pub(super) fn device_lets_go(&mut self) {
        let d = &mut self.devices;
        d.lifts();
        if let Some(id) = d.front.clone() {
            for usage in std::mem::take(&mut d.held) {
                d.key(&id, usage, false);
            }
        }
        (d.keys, d.pressed) = (Keys::Nobody, None);
    }

    /// The device in front has the keys, where it takes any.
    pub(super) fn device_takes(&mut self) -> bool {
        if self.device_takes_keys() {
            self.devices.keys = Keys::Screen;
        }
        self.devices.keys != Keys::Nobody
    }

    /// Two fingers that spread are lifted once they rest.
    pub(super) fn tend_fingers(&mut self, view: View) {
        let Some(spread) = &self.devices.hand.spread else { return };
        match LIFTS.checked_sub(spread.last.elapsed()).filter(|left| !left.is_zero()) {
            Some(left) => view.waker().wake_after(left + Duration::from_millis(1)),
            None => self.devices.ends_spread(),
        }
    }

    /// What the pointer does on the screen. Whether it is the screen's.
    pub(super) fn finger(&mut self, view: View, m: &desktop::window::Mouse, screen: Rect, body: Rect) -> bool {
        let d = &mut self.devices;
        let place = within(screen, m.x, m.y);
        match m.kind {
            // The edge round it is as good: what comes in from there begins
            // at the first of its pixels.
            MouseKind::Down if m.button == 0 && !m.second() && body.contains(m.x, m.y) => {
                let Some(id) = d.front.clone() else { return false };
                d.lifts();
                let two = m.modifiers & modifiers::OPTION != 0;
                let beside = m.modifiers & modifiers::SHIFT != 0;
                d.hand.second = two.then(|| if beside { Second::Beside(if place.0 < 0.5 { 0.2 } else { -0.2 }, 0.) } else { Second::Across });
                d.touches(&id, 0, place, d.hand.second);
                d.hand.on = Some((id, place));
                self.device_takes();
                view.request_frame();
                true
            }
            MouseKind::Dragged => {
                let Some((id, last)) = &mut d.hand.on else { return false };
                if *last != place {
                    *last = place;
                    let id = id.clone();
                    d.touches(&id, 1, place, d.hand.second);
                }
                true
            }
            MouseKind::Up if d.hand.on.is_some() => {
                if let Some((_, last)) = &mut d.hand.on {
                    *last = place;
                }
                d.lifts();
                true
            }
            _ => false,
        }
    }

    pub(super) fn device_scrolled(&mut self, scroll: &Scroll, screen: Rect) {
        let scale = self.glyphs.scale;
        let d = &mut self.devices;
        let Some(id) = d.front.clone() else { return };
        // What goes on by itself does so on the device.
        if scroll.glide == Glide::Alone {
            return;
        }
        let points = if scroll.precise { scale } else { LINE * scale };
        let (x, y) = within(screen, scroll.x, scroll.y);
        let (dx, dy) = (scroll.dx * points / f64::from(screen.width.max(1)), scroll.dy * points / f64::from(screen.height.max(1)));
        let ends = scroll.glide == Glide::Left;
        if dx != 0. || dy != 0. || ends {
            let told = d.side.tell("scroll", &id).with("x", x).with("y", y).with("dx", dx).with("dy", dy);
            d.side.say(&if ends { told.with("end", true) } else { told });
        }
    }

    pub(super) fn device_pinched(&mut self, view: View, pinch: &Pinch, screen: Rect) {
        let d = &mut self.devices;
        let (Some(id), Some(by)) = (d.front.clone(), pinch.by) else { return };
        let (x, y) = within(screen, pinch.x, pinch.y);
        let now = Instant::now();
        match &mut d.hand.spread {
            Some(spread) => {
                (spread.by, spread.last) = ((spread.by * by).clamp(0.1, 5.), now);
            }
            None => {
                let spread = Spread { x, y, by: if by < 1. { 2.4 } else { 1. }, last: now };
                d.spreads(&id, 0, &spread);
                d.hand.spread = Some(spread);
            }
        }
        if let Some(spread) = &d.hand.spread {
            d.spreads(&id, 1, spread);
        }
        view.waker().wake_after(LIFTS + Duration::from_millis(1));
    }

    /// What is typed while the device has the keyboard. Whether it was for it.
    pub(super) fn device_typed(&mut self, view: View, event: &Event) -> bool {
        let d = &mut self.devices;
        let Some(id) = d.front.clone().filter(|_| d.keys == Keys::Screen) else { return false };
        match event {
            Event::Text(text) => d.side.say(&d.side.tell("text", &id).with("text", text.as_str())),
            Event::Paste(text) => {
                let told = d.side.tell("paste", &id).with("text", text.as_str());
                d.side.ask(told, Asked::Pasted(id));
            }
            Event::Copy => {
                d.edit(&id, 'c');
                // It is in its clipboard a moment later.
                let told = d.side.tell("copied", &id);
                d.side.ask(told, Asked::Copied);
            }
            Event::Command(number) if *number == Command::SelectAll as isize => d.edit(&id, 'a'),
            Event::Picture(path) => {
                if let Some(device) = d.front().cloned() {
                    self.give_device_file(view, &device, path);
                }
            }
            // What is being made is seen where it is made; what comes of it
            // is typed.
            Event::Marked { .. } => {}
            Event::Key(key) => return self.device_key(view, &id, key),
            _ => return false,
        }
        true
    }

    fn device_key(&mut self, _view: View, id: &str, key: &desktop::window::Key) -> bool {
        let d = &mut self.devices;
        let with = keys::held(key.modifiers);
        let commands = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL) != 0;
        match key.kind {
            Some(KeyKind::Down) if !key.composing => {
                if let Some(usage) = keys::special(key.code) {
                    if with.is_empty() {
                        // Held down it repeats there by itself.
                        if !key.repeat {
                            d.key(id, usage, true);
                            d.held.push(usage);
                        }
                    } else {
                        d.chord(id, &with, usage);
                    }
                } else if commands {
                    if let Some(usage) = keys::letter(key) {
                        d.chord(id, &with, usage);
                    }
                } else if !key.text.is_empty() {
                    d.side.say(&d.side.tell("text", id).with("text", key.text.as_str()));
                }
                true
            }
            Some(KeyKind::Down) => {
                if !key.text.is_empty() {
                    d.side.say(&d.side.tell("text", id).with("text", key.text.as_str()));
                }
                true
            }
            Some(KeyKind::Up) => {
                if let Some(usage) = keys::special(key.code)
                    && let Some(at) = d.held.iter().position(|&one| one == usage)
                {
                    d.held.remove(at);
                    d.key(id, usage, false);
                }
                true
            }
            Some(KeyKind::Modifiers) => true,
            None => false,
        }
    }

    /// What is dropped on a device: an app is installed, a picture or a film
    /// goes to its photos, and a link is opened.
    pub(super) fn device_given(&mut self, view: View, items: &[desktop::window::Dropped]) {
        use desktop::window::Dropped;
        let Some(device) = self.devices.front().cloned() else { return };
        for item in items {
            match item {
                Dropped::File(path) => self.give_device_file(view, &device, path),
                Dropped::Text(text) => {
                    let d = &mut self.devices;
                    let text = text.trim();
                    if text.contains("://") && !text.contains(char::is_whitespace) {
                        let told = d.side.tell("open", &device.id).with("link", text);
                        d.side.ask(told, Asked::Quiet);
                    } else {
                        let told = d.side.tell("paste", &device.id).with("text", text);
                        d.side.ask(told, Asked::Pasted(device.id.clone()));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_outside_the_screen_is_at_its_edge() {
        let screen = Rect { x: 100, y: 200, width: 400, height: 800 };
        assert_eq!(within(screen, 300., 600.), (0.5, 0.5));
        assert_eq!(within(screen, 50., 2000.), (0., 1.));
    }

    #[test]
    fn a_second_finger_is_across_the_middle_or_goes_beside_the_first() {
        assert_eq!(Second::Across.of((0.2, 0.3)), (0.8, 0.7));
        assert_eq!(Second::Beside(0.25, 0.).of((0.5, 0.4)), (0.75, 0.4));
        assert_eq!(at(0, &[(0.5, 0.25)]).text(), "[[0,0,0.5,0.25]]");
    }
}
