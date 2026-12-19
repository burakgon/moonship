//! The page of what rings: for each kind of notification a sound, a
//! notification of the system and the Dock's number; a sound of one's own
//! and how loud; quiet hours; and when a row is marked Done by itself.
//! What is changed is written to the settings file at once, a field's as
//! it is left.
use super::card::{Paint, tint};
use super::glyphs::Style;
use super::icons::Icon;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::text_field::TextField;
use super::theme::Theme;
use crate::notifications::{Kind, Rings, Ways};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View};

/// A control of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Done,
    Way(usize, Ways),
    Sound,
    Play,
    Quieter,
    Louder,
    Quiet,
    Merged,
    After(Option<u16>),
}

/// What the window is to do after an event.
pub enum Outcome {
    Stay,
    Close,
    /// A setting to write, as the file says it.
    Write(&'static str, String),
    /// Play the sound as it is set.
    Play,
}

/// The kinds, as the page names them: an agent's first.
const KINDS: [(Kind, &str); 6] = [
    (Kind::Done, "An agent finished"),
    (Kind::Asks, "An agent asks you"),
    (Kind::Failed, "An agent stopped with an error"),
    (Kind::Limit, "An agent reached its plan's limit"),
    (Kind::Checks, "Checks of a pull request"),
    (Kind::Tasks, "A scheduled task ran"),
];
/// Linux has no Dock: the number stands in the window's title there.
const WAYS: [(Ways, &str); 3] = [(Ways::SOUND, "Sound"), (Ways::SYSTEM, "Banner"), (Ways::DOCK, if cfg!(target_os = "linux") { "Count" } else { "Dock" })];
const AFTER: [Option<u16>; 5] = [None, Some(3), Some(7), Some(14), Some(30)];

/// Sizes, in points.
const WIDE: f64 = 600.;
const HEAD: f64 = 54.;
const KIND: f64 = 34.;
const COLUMN: f64 = 74.;
const SETTING: f64 = 62.;

pub struct Page {
    sound: TextField,
    quiet: TextField,
    /// The field typed in: the sound's or the quiet hours'.
    typing: Option<Spot>,
    hover: Option<Spot>,
    /// What was said of a field last: kept, or why not.
    said: Option<(Spot, Result<(), String>)>,
    top: f64,
    /// Done was pressed while a field was typed in: it goes once that is
    /// written.
    pub closing: bool,
}

struct Laid {
    card: Rect,
    view: Rect,
    done: Rect,
    columns: [i32; 3],
    kinds: Vec<Rect>,
    sound: Rect,
    play: Rect,
    quieter: Rect,
    louder: Rect,
    volume: Rect,
    quiet: Rect,
    merged: Rect,
    after: Vec<(Option<u16>, Rect)>,
    /// Where each setting's caption and line begin.
    captions: [Rect; 5],
    full: i32,
}

/// What a quiet-hours setting says as typed: `22:00-08:00`, empty for none.
fn quiet_words(quiet: Option<(u16, u16)>) -> String {
    quiet.map_or(String::new(), |(from, to)| format!("{}-{}", crate::notifications::clock(from), crate::notifications::clock(to)))
}

impl Page {
    pub fn new(rings: &Rings) -> Page {
        Page { sound: TextField::new(rings.sound_file.clone(), false), quiet: TextField::new(quiet_words(rings.quiet), false), typing: None, hover: None, said: None, top: 0., closing: false }
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Laid {
        let px = |n: f64| (n * scale).round() as i32;
        let width = px(WIDE).min(size.0 as i32 - px(24.)).max(0);
        let full_h = px(HEAD + 30. + KIND * KINDS.len() as f64 + 24. + SETTING * 3. + 30. + SETTING * 2. + 36. + 16.);
        let height = full_h.min(size.1 as i32 - px(100.)).max(px(HEAD + 60.));
        let card = Rect { x: (size.0 as i32 - width) / 2, y: px(60.), width, height };
        let done_w = (Style::Entry.wide("Done") * scale).ceil() as i32 + px(28.);
        let done = Rect { x: card.x + card.width - px(16.) - done_w, y: card.y + (px(HEAD) - px(30.)) / 2, width: done_w, height: px(30.) };
        let view = Rect { x: card.x, y: card.y + px(HEAD), width: card.width, height: card.height - px(HEAD) };
        let inner = card.x + px(24.);
        let right = card.x + card.width - px(24.);
        let mut y = view.y - (self.top * scale).round() as i32 + px(30.);
        let columns = [right - px(COLUMN * 3.), right - px(COLUMN * 2.), right - px(COLUMN)];
        let mut kinds = Vec::new();
        for _ in KINDS {
            kinds.push(Rect { x: inner, y, width: right - inner, height: px(KIND) });
            y += px(KIND);
        }
        y += px(24.);
        let caption = |y: i32| Rect { x: inner, y, width: right - inner, height: px(SETTING) };
        let control = |y: i32, w: f64| Rect { x: right - px(w), y: y + (px(SETTING) - px(30.)) / 2, width: px(w), height: px(30.) };
        let sound_caption = caption(y);
        let play = control(y, 64.);
        let sound = Rect { x: play.x - px(8.) - px(210.), width: px(210.), ..play };
        y += px(SETTING);
        let volume_caption = caption(y);
        let louder = control(y, 30.);
        let volume = Rect { x: louder.x - px(56.), width: px(54.), ..louder };
        let quieter = Rect { x: volume.x - px(32.), width: px(30.), ..louder };
        y += px(SETTING);
        let quiet_caption = caption(y);
        let quiet = control(y, 130.);
        y += px(SETTING) + px(30.);
        let merged_caption = caption(y);
        let merged = { let r = control(y, 34.); Rect { y: r.y + px(5.), height: px(20.), ..r } };
        y += px(SETTING);
        let after_caption = caption(y);
        // The days stand under their caption, from its start.
        let mut after = Vec::new();
        let mut x = inner;
        for days in AFTER {
            let words = Page::after_words(days);
            let w = (Style::Entry.wide(&words) * scale).ceil() as i32 + px(18.);
            after.push((days, Rect { x, y: y + px(SETTING) - px(4.), width: w, height: px(28.) }));
            x += w + px(4.);
        }
        y += px(SETTING) + px(36.);
        let full = y + px(16.) - (view.y - (self.top * scale).round() as i32);
        Laid { card, view, done, columns, kinds, sound, play, quieter, louder, volume, quiet, merged, after, captions: [sound_caption, volume_caption, quiet_caption, merged_caption, after_caption], full }
    }

    fn after_words(days: Option<u16>) -> String {
        days.map_or("Never".into(), |days| format!("{days} days"))
    }

    fn at(&self, laid: &Laid, x: f64, y: f64, scale: f64) -> Option<Spot> {
        if laid.done.contains(x, y) {
            return Some(Spot::Done);
        }
        if !laid.view.contains(x, y) {
            return None;
        }
        let px = |n: f64| (n * scale).round() as i32;
        for (at, row) in laid.kinds.iter().enumerate() {
            for (column, (way, _)) in laid.columns.iter().zip(WAYS) {
                let r = Rect { x: *column, y: row.y, width: px(COLUMN), height: row.height };
                if r.contains(x, y) {
                    return Some(Spot::Way(at, way));
                }
            }
        }
        let spots = [(laid.sound, Spot::Sound), (laid.play, Spot::Play), (laid.quieter, Spot::Quieter), (laid.louder, Spot::Louder), (laid.quiet, Spot::Quiet), (laid.merged, Spot::Merged)];
        if let Some((_, spot)) = spots.iter().find(|(r, _)| r.contains(x, y)) {
            return Some(*spot);
        }
        laid.after.iter().find(|(_, r)| r.contains(x, y)).map(|(days, _)| Spot::After(*days))
    }

    /// Leaves the field typed in: what it says, to write.
    fn leave(&mut self, rings: &Rings) -> Outcome {
        let Some(spot) = self.typing.take() else { return Outcome::Stay };
        let (name, field, was) = match spot {
            Spot::Sound => ("sound-file", &self.sound, rings.sound_file.clone()),
            _ => ("quiet-hours", &self.quiet, quiet_words(rings.quiet)),
        };
        let value = field.value.trim().to_owned();
        if value == was {
            return Outcome::Stay;
        }
        let value = if name == "quiet-hours" && value.is_empty() { "off".to_owned() } else { value };
        // What the file would refuse is said under the field, and kept
        // there to be put right.
        if let Err(why) = rings.clone().set(name, &value) {
            let why = match spot {
                Spot::Quiet => "Type from and to, such as 22:00-08:00, or leave it empty.".to_owned(),
                _ => format!("{}.", super::settings_screen::capitalized(&why)),
            };
            self.said = Some((spot, Err(why)));
            self.typing = Some(spot);
            return Outcome::Stay;
        }
        self.said = Some((spot, Ok(())));
        Outcome::Write(name, value)
    }

    fn field(&mut self, spot: Spot) -> &mut TextField {
        if spot == Spot::Sound { &mut self.sound } else { &mut self.quiet }
    }

    pub fn input(&mut self, event: &Event, rings: &Rings, size: (usize, usize), scale: f64, view: View) -> Outcome {
        let laid = self.lay_out(size, scale);
        view.request_frame();
        match event {
            Event::Text(words) | Event::Paste(words) => {
                if let Some(spot) = self.typing {
                    let field = self.field(spot);
                    field.clear_composing();
                    field.insert(words, matches!(event, Event::Paste(_)));
                }
            }
            Event::Marked { text, selected } => {
                if let Some(spot) = self.typing {
                    let field = self.field(spot);
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => match key.code {
                0x35 if self.typing.is_some() => {
                    // Esc puts back what the file says.
                    self.sound = TextField::new(rings.sound_file.clone(), false);
                    self.quiet = TextField::new(quiet_words(rings.quiet), false);
                    (self.typing, self.said) = (None, None);
                }
                0x35 => return Outcome::Close,
                0x24 | 0x4c | 0x30 => return self.leave(rings),
                _ => {
                    if let Some(spot) = self.typing {
                        self.field(spot).edit_key(view, key);
                    }
                }
            },
            Event::Scroll(scroll) if laid.card.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * KIND };
                let room = f64::from((laid.full - laid.view.height).max(0)) / scale;
                self.top = (self.top - by).clamp(0., room);
            }
            Event::Mouse(mouse) => {
                let spot = self.at(&laid, mouse.x, mouse.y, scale);
                self.hover = spot;
                match mouse.kind {
                    MouseKind::Moved => window::set_pointer(match spot {
                        Some(Spot::Sound | Spot::Quiet) => Pointer::Text,
                        Some(_) => Pointer::Link,
                        None => Pointer::Arrow,
                    }),
                    MouseKind::Down => {
                        if !laid.card.contains(mouse.x, mouse.y) {
                            let left = self.leave(rings);
                            return if matches!(left, Outcome::Stay) && self.typing.is_none() { Outcome::Close } else { left };
                        }
                        if self.typing.is_some() && self.typing != spot {
                            let left = self.leave(rings);
                            if !matches!(left, Outcome::Stay) || self.typing.is_some() {
                                return left;
                            }
                        }
                        return self.press(spot, rings, &laid, mouse, scale);
                    }
                    MouseKind::Dragged => {
                        if let Some(spot @ (Spot::Sound | Spot::Quiet)) = self.typing {
                            let r = if spot == Spot::Sound { laid.sound } else { laid.quiet };
                            let text = Rect { x: r.x + (10. * scale).round() as i32, width: r.width - (20. * scale).round() as i32, ..r };
                            self.field(spot).locate_in(Style::Entry, mouse.x, text, scale, true, 1);
                        }
                    }
                    MouseKind::Up => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn press(&mut self, spot: Option<Spot>, rings: &Rings, laid: &Laid, mouse: &desktop::window::Mouse, scale: f64) -> Outcome {
        let Some(spot) = spot else { return Outcome::Stay };
        match spot {
            Spot::Done => {
                let left = self.leave(rings);
                if matches!(left, Outcome::Stay) && self.typing.is_none() {
                    return Outcome::Close;
                }
                self.closing = self.typing.is_none();
                left
            }
            Spot::Way(at, way) => {
                let (kind, _) = KINDS.get(at).copied().unwrap_or(KINDS[0]);
                let ways = rings.ways(kind);
                let name = crate::notifications::NAMES.iter().find(|name| name.strip_prefix("ring-") == Some(kind.word()));
                Outcome::Write(name.copied().unwrap_or("ring-done"), ways.with(way, !ways.has(way)).words())
            }
            Spot::Sound | Spot::Quiet => {
                self.typing = Some(spot);
                self.said = None;
                let r = if spot == Spot::Sound { laid.sound } else { laid.quiet };
                let text = Rect { x: r.x + (10. * scale).round() as i32, width: r.width - (20. * scale).round() as i32, ..r };
                self.field(spot).locate_in(Style::Entry, mouse.x, text, scale, mouse.modifiers & desktop::window::modifiers::SHIFT != 0, mouse.clicks);
                Outcome::Stay
            }
            Spot::Play => Outcome::Play,
            Spot::Quieter => Outcome::Write("sound-volume", rings.volume.saturating_sub(10).to_string()),
            Spot::Louder => Outcome::Write("sound-volume", rings.volume.saturating_add(10).min(100).to_string()),
            Spot::Merged => Outcome::Write("done-when-merged", if rings.done_when_merged { "off" } else { "on" }.into()),
            Spot::After(days) => Outcome::Write("done-after", days.map_or("off".into(), |days| days.to_string())),
        }
    }

    /// Draws it; where the caret of the field typed in is.
    pub fn draw(&self, rings: &Rings, sounds: bool, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let laid = self.lay_out(size, scale);
        let c = &theme.chrome;
        super::tidy::frame(laid.card, 14., scale, theme, marks);
        let mut p = Paint { marks, scale };
        let lit = |spot: Spot| self.hover == Some(spot);
        let head = Rect { x: laid.card.x + p.px(24.), y: laid.card.y, width: laid.card.width - p.px(48.), height: p.px(HEAD) };
        p.text(head, "Notifications", Style::Title, Align::Start, c.label);
        let title_w = (Style::Title.wide("Notifications") * scale).ceil() as i32 + p.px(10.);
        p.text(Rect { x: head.x + title_w, width: laid.done.x - head.x - title_w - p.px(8.), ..head }, "What rings, and what is put away by itself", Style::Quiet, Align::Start, c.secondary);
        p.fill(laid.done, 8., tint(theme.accent(), if lit(Spot::Done) { 0xe0 } else { 0xff }));
        p.text(laid.done, "Done", Style::Entry, Align::Center, [0xff, 0xff, 0xff]);
        let hair = p.px(1.).max(1);
        p.fill(Rect { x: laid.card.x, y: laid.view.y, width: laid.card.width, height: hair }, 0., c.rule);
        p.marks.push(Mark::Clip(Some(laid.view)));
        // The kinds, each with its three ways.
        let first = laid.kinds.first().copied().unwrap_or(laid.view);
        let header = Rect { y: first.y - p.px(28.), height: p.px(24.), ..first };
        p.text(header, if sounds { "When something happens" } else { "When something happens (sounds are off in Settings)" }, Style::Caption, Align::Start, c.tertiary);
        for (column, (_, words)) in laid.columns.iter().zip(WAYS) {
            p.text(Rect { x: *column, width: p.px(COLUMN), ..header }, words, Style::Caption, Align::Center, c.tertiary);
        }
        for (at, (row, (kind, words))) in laid.kinds.iter().zip(KINDS).enumerate() {
            p.text(*row, words, Style::Entry, Align::Start, c.label);
            let ways = rings.ways(kind);
            for (column, (way, _)) in laid.columns.iter().zip(WAYS) {
                let side = p.px(18.);
                let r = Rect { x: column + (p.px(COLUMN) - side) / 2, y: row.y + (row.height - side) / 2, width: side, height: side };
                let on = ways.has(way);
                if lit(Spot::Way(at, way)) {
                    p.fill(Rect { x: r.x - p.px(5.), y: r.y - p.px(5.), width: side + p.px(10.), height: side + p.px(10.) }, 7., c.hover);
                }
                if on {
                    p.fill(r, 5., tint(theme.accent(), 0xff));
                    p.sized(r, Icon::Check, 12., [0xff, 0xff, 0xff]);
                } else {
                    p.fill(r, 5., tint(c.secondary, 0x60));
                    p.fill(Rect { x: r.x + hair * 2, y: r.y + hair * 2, width: r.width - hair * 4, height: r.height - hair * 4 }, 4., tint(c.card, 0xff));
                }
            }
        }
        let caption = |p: &mut Paint<'_, '_>, r: Rect, title: &str, line: &str, end: i32, error: bool| {
            let room = end - r.x - p.px(12.);
            p.text(Rect { y: r.y + p.px(12.), height: p.px(20.), width: room, ..r }, title, Style::Entry, Align::Start, c.label);
            p.text(Rect { y: r.y + p.px(33.), height: p.px(18.), width: room, ..r }, line, Style::Message, Align::Start, if error { theme.status_label("error") } else { c.tertiary });
        };
        let said = |spot: Spot, plain: &str| match &self.said {
            Some((at, Err(why))) if *at == spot => (why.clone(), true),
            Some((at, Ok(()))) if *at == spot && self.typing.is_none() => ("Kept.".to_owned(), false),
            _ => (plain.to_owned(), false),
        };
        let [sound_c, volume_c, quiet_c, merged_c, after_c] = laid.captions;
        p.fill(Rect { x: laid.card.x + p.px(24.), y: sound_c.y - p.px(12.), width: laid.card.width - p.px(48.), height: hair }, 0., c.rule);
        let line = if cfg!(target_os = "linux") { "The path of a mono 16-bit WAVE file of your own." } else { "The path of a sound file of your own." };
        let (words, error) = said(Spot::Sound, line);
        caption(&mut p, sound_c, "Sound", &words, laid.sound.x, error);
        let mut caret = self.field_marks(&mut p, laid.sound, &self.sound, Spot::Sound, "Moonship's tones", theme);
        p.fill(laid.play, 8., if lit(Spot::Play) { c.hover } else { tint(c.secondary, 0x22) });
        p.text(laid.play, "Play", Style::Entry, Align::Center, c.label);
        caption(&mut p, volume_c, "Loudness", "How loud a sound plays, Moonship's or your own.", laid.quieter.x, false);
        for (r, spot, words) in [(laid.quieter, Spot::Quieter, "−"), (laid.louder, Spot::Louder, "+")] {
            p.fill(r, 8., if lit(spot) { c.hover } else { tint(c.secondary, 0x22) });
            p.text(r, words, Style::Tab, Align::Center, c.label);
        }
        p.text(laid.volume, &format!("{}%", rings.volume), Style::Figure, Align::Center, c.label);
        let (words, error) = said(Spot::Quiet, if cfg!(target_os = "linux") { "From and to: nothing sounds or comes up; it is still counted." } else { "From and to: nothing sounds or comes up; the Dock still counts." });
        caption(&mut p, quiet_c, "Quiet hours", &words, laid.quiet.x, error);
        if let Some(at) = self.field_marks(&mut p, laid.quiet, &self.quiet, Spot::Quiet, "22:00-08:00", theme) {
            caret = Some(at);
        }
        let section = Rect { y: merged_c.y - p.px(28.), height: p.px(24.), ..merged_c };
        p.fill(Rect { x: laid.card.x + p.px(24.), y: section.y - p.px(4.), width: laid.card.width - p.px(48.), height: hair }, 0., c.rule);
        p.text(section, "Marked Done by itself", Style::Caption, Align::Start, c.tertiary);
        caption(&mut p, merged_c, "When its pull request is merged", "Unless an agent there works, asks or failed. Nothing is ever archived or deleted by itself.", laid.merged.x, false);
        let r = laid.merged;
        let on = rings.done_when_merged;
        p.fill(r, 10., if on { tint(theme.accent(), 0xff) } else { tint(c.secondary, 0x50) });
        let side = r.height - p.px(4.);
        let x = if on { r.x + r.width - p.px(2.) - side } else { r.x + p.px(2.) };
        p.fill(Rect { x, y: r.y + p.px(2.), width: side, height: side }, 8., [0xff; 4]);
        caption(&mut p, after_c, "When an agent finished there and it was left untouched for", "Counted from the last time you opened it.", after_c.x + after_c.width, false);
        for (days, r) in &laid.after {
            let chosen = rings.done_after == *days;
            p.fill(*r, 7., if chosen { tint(theme.accent(), 0x30) } else if lit(Spot::After(*days)) { c.hover } else { tint(c.secondary, 0x18) });
            p.text(*r, &Page::after_words(*days), Style::Entry, Align::Center, if chosen { theme.accent() } else { c.label });
        }
        p.marks.push(Mark::Clip(None));
        caret
    }

    fn field_marks(&self, p: &mut Paint<'_, '_>, r: Rect, field: &TextField, spot: Spot, placeholder: &str, theme: &Theme) -> Option<Rect> {
        let c = &theme.chrome;
        let typing = self.typing == Some(spot);
        let ring = p.px(1.).max(1);
        if typing {
            p.fill(Rect { x: r.x - ring, y: r.y - ring, width: r.width + 2 * ring, height: r.height + 2 * ring }, 8.5, tint(theme.accent(), 0xb0));
        }
        p.fill(r, 8., tint(c.card, 0xff));
        p.fill(r, 8., c.tile);
        let text = Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..r };
        field.paint_in(Style::Entry, p, theme, text, typing, placeholder)
    }

    pub fn describe(&self, rings: &Rings, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write as _;
        let laid = self.lay_out(size, scale);
        let mut out = format!("rings card {}\nbutton rings-done {} Done\n", laid.card, laid.done);
        for (at, (row, (kind, _))) in laid.kinds.iter().zip(KINDS).enumerate() {
            let ways = rings.ways(kind);
            for (column, (way, words)) in laid.columns.iter().zip(WAYS) {
                let r = Rect { x: *column, y: row.y, width: (COLUMN * scale).round() as i32, height: row.height };
                let _ = writeln!(out, "rings-way {}.{} {r} {}", kind.word(), words.to_lowercase(), if ways.has(way) { "on" } else { "off" });
            }
            let _ = at;
        }
        let said = |spot: Spot| match &self.said {
            Some((at, Err(why))) if *at == spot => format!(" | {why}"),
            Some((at, Ok(()))) if *at == spot => " | Kept.".to_owned(),
            _ => String::new(),
        };
        let _ = writeln!(out, "field rings-sound {} {}{}", laid.sound, self.sound.value, said(Spot::Sound));
        let _ = writeln!(out, "button rings-play {} Play", laid.play);
        let _ = writeln!(out, "rings-volume volume {} {}", laid.volume, rings.volume);
        let _ = writeln!(out, "button rings-quieter {}\nbutton rings-louder {}", laid.quieter, laid.louder);
        let _ = writeln!(out, "field rings-quiet {} {}{}", laid.quiet, self.quiet.value, said(Spot::Quiet));
        let _ = writeln!(out, "rings-merged merged {} {}", laid.merged, if rings.done_when_merged { "on" } else { "off" });
        for (days, r) in &laid.after {
            let _ = writeln!(out, "rings-after {} {r} {}", days.map_or("never".to_owned(), |days| days.to_string()), if rings.done_after == *days { "chosen" } else { "-" });
        }
        out
    }

    /// Takes the file as it is now: fields not typed in show it.
    pub fn read(&mut self, rings: &Rings) {
        if self.typing != Some(Spot::Sound) && self.said.as_ref().is_none_or(|(spot, said)| *spot != Spot::Sound || said.is_ok()) {
            self.sound = TextField::new(rings.sound_file.clone(), false);
        }
        if self.typing != Some(Spot::Quiet) && self.said.as_ref().is_none_or(|(spot, said)| *spot != Spot::Quiet || said.is_ok()) {
            self.quiet = TextField::new(quiet_words(rings.quiet), false);
        }
    }
}
