//! What the pointer and the keyboard do in the panel of the devices.
use super::pages::Page;
use super::*;
use crate::app::text_field::TextField;

impl Devices {
    /// The field that is open, and where its words are.
    fn field(&mut self, panel: Rect, scale: f64) -> Option<(&mut TextField, Rect)> {
        let foot = panel.y + panel.height - (6. * scale).round() as i32;
        if let Some(slip) = &mut self.slip {
            let words = slip.lay(panel, foot, scale).words(slip.at, scale)?;
            let at = slip.at;
            return Some((&mut slip.fields.get_mut(at)?.1, words));
        }
        match &mut self.page {
            Page::New(new) => Some((&mut new.name, Self::name_words(panel, scale))),
            _ => None,
        }
    }
}

impl Viewer {
    /// A press anywhere else takes the keyboard from the devices, and what is
    /// held there is let go.
    pub(in crate::app::window) fn devices_pointed(&mut self, view: View, event: &Event) {
        let Event::Mouse(m) = event else { return };
        if m.kind != MouseKind::Down || self.devices.keys == Keys::Nobody {
            return;
        }
        if !self.devices_area().is_some_and(|panel| panel.contains(m.x, m.y)) {
            self.device_lets_go();
            view.request_frame();
        }
    }

    /// The keyboard leaves the panel.
    pub(in crate::app::window) fn devices_let_go(&mut self) {
        self.device_lets_go();
    }

    /// The keyboard comes to the panel: whether it takes it.
    pub(in crate::app::window) fn devices_take_keys(&mut self) -> bool {
        if self.devices.slip.is_some() || matches!(self.devices.page, Page::New(_)) {
            self.devices.keys = Keys::Field;
            return true;
        }
        self.device_takes()
    }

    /// Whether the panel has something that takes the keyboard now.
    pub(in crate::app::window) fn devices_can_type(&self) -> bool {
        self.device_takes_keys() || self.devices_area().is_some() && (self.devices.slip.is_some() || matches!(self.devices.page, Page::New(_)))
    }

    /// Whether what goes on with the pointer began here.
    pub(in crate::app::window) fn devices_hold(&self) -> bool {
        let d = &self.devices;
        let drags = d.slip.as_ref().is_some_and(|slip| slip.fields.iter().any(|(_, field, _)| field.dragging)) || matches!(&d.page, Page::New(new) if new.name.dragging);
        self.devices_area().is_some() && (d.pressed.is_some() || d.hand.is_down() || drags)
    }

    /// What is for the devices whatever is in front: the files that were
    /// asked for, and the way to a picture that was kept.
    pub(in crate::app::window) fn devices_first(&mut self, view: View, event: &Event) -> bool {
        if self.shows_kept(event) {
            return true;
        }
        let Event::Files(paths) = event else { return false };
        let Some(id) = self.devices.chooses.take() else { return false };
        if let Some(device) = self.devices.side.device(&id).cloned() {
            paths.iter().for_each(|path| self.give_device_file(view, &device, path));
        }
        true
    }

    pub(in crate::app::window) fn devices_input(&mut self, view: View, event: &Event) -> bool {
        let Some(panel) = self.devices_area() else {
            if self.devices.keys != Keys::Nobody {
                self.device_lets_go();
            }
            return false;
        };
        if matches!(event, Event::Left | Event::Focus(false) | Event::Resized { .. }) {
            self.devices.forgets_pointer();
            if matches!(event, Event::Focus(false)) {
                // The keys that are down come up elsewhere.
                let keys = self.devices.keys;
                self.device_lets_go();
                self.devices.keys = keys;
            }
        }
        if self.card_in_front() || self.pressed.is_some() || self.held.is_some() || self.files.as_ref().is_some_and(|file| !file.alongside_tree()) || self.changes.as_ref().is_some_and(|changes| !changes.can_switch()) {
            self.devices.forgets_pointer();
            if self.card_in_front() && self.devices.keys == Keys::Screen {
                self.device_lets_go();
            }
            return false;
        }
        if self.devices.keys == Keys::Field && self.device_field_input(view, event, panel) {
            return true;
        }
        if self.devices.keys == Keys::Screen {
            // A command passes the device by, and what it opens has the
            // keys then.
            if let Event::Command(number) = event
                && *number != Command::SelectAll as isize
                && Command::numbered(*number).is_some_and(|command| matches!(command.reach(), crate::app::menus::Reach::Front | crate::app::menus::Reach::Terminal))
            {
                self.device_lets_go();
                return false;
            }
            if self.device_typed(view, event) {
                return true;
            }
        }
        self.devices_pointer(view, event, panel)
    }

    /// The field that is open, and what sends it or puts it away.
    fn device_field_input(&mut self, view: View, event: &Event, panel: Rect) -> bool {
        let scale = self.glyphs.scale;
        let d = &mut self.devices;
        let Some((field, _)) = d.field(panel, scale) else {
            d.keys = Keys::Nobody;
            return false;
        };
        let mut typed = false;
        match event {
            Event::Text(text) | Event::Paste(text) => typed = field.insert(text, matches!(event, Event::Paste(_))),
            Event::Marked { text, selected } => {
                field.composing.clone_from(text);
                field.composing_cursor = *selected;
            }
            Event::Copy => {
                if let Some(text) = field.selected_text() {
                    let _ = view.set_pasteboard_text(text);
                }
            }
            Event::Command(number) if *number == Command::SelectAll as isize => field.select_all(),
            Event::Command(number) if *number == Command::CloseTerminal as isize => self.device_field_away(view),
            Event::Command(_) => {
                self.device_field_away(view);
                return false;
            }
            Event::Key(key) if key.kind != Some(KeyKind::Down) => {}
            Event::Key(key) if !key.composing && key.code == 0x35 => self.device_field_away(view),
            Event::Key(key) if !key.composing && matches!(key.code, 0x24 | 0x4c) => self.device_field_sent(view),
            Event::Key(key) if !key.composing && key.code == 0x30 => {
                if let Some(slip) = &mut d.slip {
                    let (count, back) = (slip.fields.len(), key.modifiers & modifiers::SHIFT != 0);
                    slip.at = (slip.at + if back { count - 1 } else { 1 }) % count;
                    slip.fields[slip.at].1.select_all();
                }
            }
            Event::Key(key) => typed = field.edit_key(view, key),
            _ => return false,
        }
        let d = &mut self.devices;
        if typed && let Page::New(new) = &mut d.page {
            (new.named, new.failed) = (true, None);
        }
        if typed && let Some(slip) = &mut d.slip {
            slip.failed = None;
        }
        view.request_frame();
        true
    }

    fn device_field_away(&mut self, view: View) {
        let d = &mut self.devices;
        if d.slip.take().is_some() {
            d.keys = Keys::Nobody;
            self.device_takes();
        } else {
            (d.page, d.keys) = (Page::All, Keys::Nobody);
        }
        view.request_frame();
    }

    fn device_field_sent(&mut self, view: View) {
        let d = &mut self.devices;
        if let Some(slip) = &mut d.slip {
            // Return goes to the next of several first, where that is empty.
            if let Some(next) = slip.fields.iter().position(|(_, field, _)| field.value.trim().is_empty()).filter(|_| slip.at + 1 < slip.fields.len()) {
                slip.at = next;
                return;
            }
            let Some(told) = slip.said().filter(|_| slip.ready()) else { return };
            (slip.busy, slip.failed) = (true, None);
            d.side.ask(told, Asked::Slip);
            view.request_frame();
            return;
        }
        self.make_device(view);
    }

    fn devices_pointer(&mut self, view: View, event: &Event, panel: Rect) -> bool {
        let scale = self.glyphs.scale;
        let d = &mut self.devices;
        // The screen of the one in front, where it can be touched.
        let glass = match (&d.page, d.front()) {
            (Page::Screen, Some(device)) if device.deaf.is_none() && d.absent(device).is_none() => {
                let l = d.layout(device, panel, scale);
                let card = l.slip.as_ref().map(|slip| slip.card);
                Some((l.screen, l.body, card))
            }
            _ => None,
        };
        let on_glass = |x: f64, y: f64| glass.filter(|(_, body, card)| body.contains(x, y) && !card.is_some_and(|card| card.contains(x, y)));
        match event {
            Event::Scroll(scroll) if panel.contains(scroll.x, scroll.y) => {
                if let Some((screen, ..)) = on_glass(scroll.x, scroll.y) {
                    self.device_scrolled(scroll, screen);
                } else if !matches!(d.page, Page::Screen) || d.front().is_none() {
                    d.scrolls(panel, scale, scroll.dy * if scroll.precise { scale } else { 42. * scale });
                    (d.hover, d.pressed) = (None, None);
                    view.request_frame();
                }
                true
            }
            Event::Pinch(pinch) if panel.contains(pinch.x, pinch.y) => {
                if let Some((screen, ..)) = on_glass(pinch.x, pinch.y) {
                    self.device_pinched(view, pinch, screen);
                }
                true
            }
            Event::Drop { items, x, y } if panel.contains(*x, *y) => {
                if matches!(d.page, Page::Screen) {
                    self.device_given(view, items);
                }
                true
            }
            Event::Mouse(m) => self.devices_mouse(view, m, panel, glass),
            _ => false,
        }
    }

    fn devices_mouse(&mut self, view: View, m: &desktop::window::Mouse, panel: Rect, glass: Option<(Rect, Rect, Option<Rect>)>) -> bool {
        let scale = self.glyphs.scale;
        let Some(bar) = &self.bar else { return false };
        let inside = panel.contains(m.x, m.y) && !bar.panel_grip(m.x, m.y);
        let covered = glass.and_then(|(.., card)| card).is_some_and(|card| card.contains(m.x, m.y));
        // A finger that is down goes on wherever the pointer does.
        if let Some((screen, body, _)) = glass
            && (matches!(m.kind, MouseKind::Dragged | MouseKind::Up) || inside && !covered)
            && self.finger(view, m, screen, body)
        {
            return true;
        }
        let d = &mut self.devices;
        // What is typed in goes along with a pointer that is held.
        if d.keys == Keys::Field
            && matches!(m.kind, MouseKind::Dragged | MouseKind::Up)
            && let Some((field, words)) = d.field(panel, scale)
            && field.dragging
        {
            field.pointer_in(Style::Quiet, m, words, scale);
            view.request_frame();
            return true;
        }
        if !inside && d.pressed.is_none() {
            if d.hover.take().is_some() {
                view.request_frame();
            }
            return false;
        }
        let hit = d.hit(panel, scale, m.x, m.y).filter(|_| inside);
        match m.kind {
            MouseKind::Moved | MouseKind::Dragged => {
                let over = hit.as_ref().map(|(act, _)| act.clone());
                if d.hover != over {
                    d.hover = over;
                    view.request_frame();
                }
                let tip = self.bar.as_ref().and_then(|bar| self.devices.tip(&hit.as_ref()?.0, bar));
                view.tool_tip(tip.as_deref());
                native::set_pointer(match hit {
                    Some((Act::Field(_), _)) => Pointer::Text,
                    Some(_) => Pointer::Link,
                    None => Pointer::Arrow,
                });
                self.forget_pointer(view);
            }
            MouseKind::Down if m.second() => {
                match hit {
                    Some((Act::Row(id) | Act::RowMore(id) | Act::Chip(id), _)) => self.device_row_menu(view, &id, None),
                    Some((Act::App(id) | Act::AppMore(id), _)) => self.device_app_menu(view, &id, None),
                    None if matches!(self.devices.page, Page::Screen) && !covered && self.devices.front.is_some() => self.device_menu(view, None),
                    _ => {}
                }
                view.request_frame();
            }
            MouseKind::Down if m.button == 0 => {
                match &hit {
                    Some((Act::Field(at), r)) => {
                        d.keys = Keys::Field;
                        let (at, words) = (*at, forms::words_in(*r, scale));
                        if let Some(slip) = &mut d.slip {
                            slip.at = at;
                        }
                        if let Some((field, _)) = d.field(panel, scale) {
                            field.pointer_in(Style::Quiet, m, words, scale);
                        }
                    }
                    _ => d.pressed = hit.map(|(act, _)| act),
                }
                view.request_frame();
            }
            MouseKind::Up if m.button == 0 => {
                let pressed = d.pressed.take();
                if let Some((act, r)) = hit.filter(|(act, _)| pressed.as_ref() == Some(act)) {
                    self.press_in_devices(view, act, r);
                }
                view.request_frame();
            }
            _ => {}
        }
        true
    }

    fn press_in_devices(&mut self, view: View, act: Act, r: Rect) {
        let front = self.devices.front.clone();
        let say = |d: &Devices, what: &str, key: &str, value: &str| {
            if let Some(id) = &front {
                d.side.say(&d.side.tell(what, id).with(key, value));
            }
        };
        match act {
            Act::Chip(id) => self.show_device(view, &id),
            Act::Rest => self.devices_rest_menu(view, r),
            Act::All | Act::Back if matches!(self.devices.page, Page::Apps(_)) && act == Act::Back => {
                self.devices.page = Page::Screen;
            }
            Act::All => self.all_devices(view),
            Act::User(id) => {
                self.set_aside();
                self.look_at(view, id);
            }
            Act::Film => {
                if let Some(id) = front {
                    self.end_film(view, &id);
                }
            }
            Act::Main(Main::Start) => {
                if let Some(id) = front {
                    self.start_device(view, &id);
                }
            }
            // Both systems wake as the button that locks them is pressed.
            Act::Main(Main::Wake) => say(&self.devices, "press", "button", "lock"),
            Act::Main(Main::Again) => {
                let d = &mut self.devices;
                d.side.tries_again();
                d.unwatches();
            }
            Act::Fold(at) => say(&self.devices, "fold", "to", FOLDS[at].1),
            Act::Press(button) => {
                say(&self.devices, "press", "button", button);
                self.device_takes();
            }
            Act::Rotate => {
                if let Some(id) = &front {
                    let told = self.devices.side.tell("turn", id).with("to", "rotate");
                    self.devices.side.ask(told, Asked::Turned);
                }
            }
            Act::Picture => {
                if let Some(id) = front {
                    self.device_picture(view, &id, true);
                }
            }
            Act::More => self.device_menu(view, Some(r)),
            Act::Row(id) => self.start_device(view, &id),
            Act::RowMore(id) => self.device_row_menu(view, &id, Some(r)),
            Act::New(system) => self.new_device(view, system),
            Act::Kind => self.device_kinds_menu(view, false, r),
            Act::Version => self.device_kinds_menu(view, true, r),
            Act::Accept => self.device_field_sent_now(view),
            Act::Cancel => self.device_field_away(view),
            Act::App(id) => {
                let Page::Apps(apps) = &self.devices.page else { return };
                let told = self.devices.side.tell("launch", &apps.device).with("app", id);
                let device = apps.device.clone();
                self.devices.side.ask(told, Asked::Quiet);
                self.show_device(view, &device);
            }
            Act::AppMore(id) => self.device_app_menu(view, &id, Some(r)),
            Act::Back | Act::Field(_) => {}
        }
    }

    /// The button of the form: what is typed is sent, whichever field is
    /// empty.
    fn device_field_sent_now(&mut self, view: View) {
        if let Some(slip) = &mut self.devices.slip {
            slip.at = slip.fields.len().saturating_sub(1);
        }
        self.device_field_sent(view);
    }
}
