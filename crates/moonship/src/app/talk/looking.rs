//! A picture of the conversation, large, in the chat's place: the one
//! pressed, and those before and after it a key away.

use super::feed::{self, Picture};
use super::pictures::Source;
use super::text;
use super::view::{Frame, Talk, Want};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use desktop::window::{Event, KeyKind, MouseKind, Pointer, View};
use std::fmt::Write as _;

const ESCAPE: u16 = 0x35;
const SPACE: u16 = 0x31;
const LEFT: u16 = 0x7b;
const RIGHT: u16 = 0x7c;
const BAR: f64 = 52.;
/// What marks a copy up for the field.
const MARK: &str = "Mark Up";
/// A pane narrower than this has the arrows below the picture, not beside it.
const NARROW: f64 = 560.;

/// What the pointer finds there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Close,
    Open,
    /// A copy of it marked up for the field (0.29).
    Mark,
    Before,
    After,
    Picture,
    Beside,
}

/// Where its parts are.
struct Places {
    close: Rect,
    open: Rect,
    mark: Rect,
    before: Option<Rect>,
    after: Option<Rect>,
    picture: Rect,
}

fn places(frame: &Frame, one: &Picture, at: usize, count: usize) -> Places {
    let (room, px) = (frame.room, |v: f64| (v * frame.scale).round() as i32);
    let close = Rect { x: room.x + room.width - px(12. + 28.), y: room.y + px((BAR - 28.) / 2.), width: px(28.), height: px(28.) };
    let open = px(text::wide(Style::Heading, "Open") + 24.);
    let open = Rect { x: close.x - px(6.) - open, width: open, ..close };
    let mark = px(text::wide(Style::Heading, MARK) + 24.);
    let mark = Rect { x: open.x - px(6.) - mark, width: mark, ..open };
    let narrow = room.width < px(NARROW);
    let (side, foot) = match (count > 1, narrow) {
        (true, true) => (12., 56.),
        (true, false) => (56., 24.),
        (false, _) => (if narrow { 12. } else { 24. }, 24.),
    };
    let side = px(side);
    let canvas = Rect { x: room.x + side, y: room.y + px(BAR), width: (room.width - 2 * side).max(1), height: (room.height - px(BAR + foot)).max(1) };
    // As large as goes, and no larger than a point for each of its pixels.
    let by = (f64::from(canvas.width) / one.width).min(f64::from(canvas.height) / one.height).min(frame.scale);
    let (width, height) = ((one.width * by).round().max(1.) as i32, (one.height * by).round().max(1.) as i32);
    let picture = Rect { x: canvas.x + (canvas.width - width) / 2, y: canvas.y + (canvas.height - height) / 2, width, height };
    let middle = room.x + room.width / 2;
    let (before, after, y) = if narrow {
        (middle - px(44.), middle + px(4.), canvas.y + canvas.height + px(8.))
    } else {
        (room.x + px(8.), room.x + room.width - px(48.), canvas.y + (canvas.height - px(40.)) / 2)
    };
    let arrow = |x: i32| Rect { x, y, width: px(40.), height: px(40.) };
    Places { close, open, mark, before: (at > 0).then(|| arrow(before)), after: (at + 1 < count).then(|| arrow(after)), picture }
}

impl Talk {
    /// Every picture of the conversation that is held, in its order.
    fn album(&self) -> Vec<Picture> {
        self.conv.items.iter().flat_map(feed::pictures).collect()
    }

    /// Shows picture `n` of item `id` large.
    pub fn look(&mut self, id: &str, n: usize) {
        self.looking = Some((id.to_owned(), n));
        self.look_hover = None;
    }

    /// Whether a picture is shown large; not once its item is gone.
    pub fn looks(&mut self) -> bool {
        if self.looking.is_some() && self.looked().is_none() {
            self.looking = None;
        }
        self.looking.is_some()
    }

    /// The picture shown large, which of them it is, and how many there are.
    fn looked(&self) -> Option<(Picture, usize, usize)> {
        let (id, n) = self.looking.as_ref()?;
        let album = self.album();
        let at = album.iter().position(|p| p.id == *id && p.n == *n)?;
        Some((album[at].clone(), at, album.len()))
    }

    /// On to the next, or back to the one before.
    fn leaf(&mut self, on: bool) {
        let Some((_, at, _)) = self.looked() else { return };
        let to = if on { Some(at + 1) } else { at.checked_sub(1) };
        if let Some(next) = to.and_then(|to| self.album().into_iter().nth(to)) {
            self.look(&next.id, next.n);
        }
    }

    fn spot(&self, frame: &Frame, x: f64, y: f64) -> Option<Spot> {
        let (one, at, count) = self.looked()?;
        let places = places(frame, &one, at, count);
        let on = |r: Option<Rect>| r.is_some_and(|r| r.contains(x, y));
        Some(match () {
            () if on(Some(places.close)) => Spot::Close,
            () if on(Some(places.open)) => Spot::Open,
            () if on(Some(places.mark)) => Spot::Mark,
            () if on(places.before) => Spot::Before,
            () if on(places.after) => Spot::After,
            () if on(Some(places.picture)) => Spot::Picture,
            () => Spot::Beside,
        })
    }

    /// What the person does while one is shown large: whether it was for
    /// the picture.
    pub fn look_input(&mut self, view: View, frame: &Frame, event: &Event) -> bool {
        match event {
            Event::Mouse(m) => {
                let spot = self.spot(frame, m.x, m.y);
                match m.kind {
                    MouseKind::Moved => {
                        desktop::window::set_pointer(if matches!(spot, Some(Spot::Picture | Spot::Beside) | None) { Pointer::Arrow } else { Pointer::Link });
                        if self.look_hover == spot {
                            return true;
                        }
                        self.look_hover = spot;
                    }
                    MouseKind::Down if m.button == 0 => self.look_pressed = spot,
                    MouseKind::Up if m.button == 0 => {
                        let pressed = self.look_pressed.take();
                        match spot.filter(|_| pressed == spot) {
                            Some(Spot::Close | Spot::Beside) => self.looking = None,
                            Some(Spot::Before) => self.leaf(false),
                            Some(Spot::After) => self.leaf(true),
                            Some(Spot::Open) => self.open_looked(),
                            Some(Spot::Mark) => self.mark_looked(),
                            Some(Spot::Picture) | None => {}
                        }
                    }
                    _ => return true,
                }
            }
            Event::Key(k) if k.kind == Some(KeyKind::Down) => match k.code {
                ESCAPE | SPACE => self.looking = None,
                LEFT => self.leaf(false),
                RIGHT => self.leaf(true),
                _ => return true,
            },
            Event::Text(text) if text == " " => self.looking = None,
            Event::Key(_) | Event::Text(_) | Event::Scroll(_) | Event::Copy | Event::Paste(_) | Event::Marked { .. } => return true,
            // Files dropped go with the message.
            Event::Drop { .. } => {
                self.looking = None;
                view.request_frame();
                return false;
            }
            _ => return false,
        }
        view.request_frame();
        true
    }

    /// Marks a copy of it up for the field, once it is here.
    fn mark_looked(&mut self) {
        if let Some((one, _, _)) = self.looked()
            && let Some(bytes) = self.pictures.bytes(&one.id, one.n)
        {
            self.looking = None;
            self.mark_up_bytes(one.name, bytes);
        }
    }

    /// Has the system open it, once it is here.
    fn open_looked(&mut self) {
        if let Some((one, _, _)) = self.looked()
            && let Some(bytes) = self.pictures.bytes(&one.id, one.n)
        {
            self.wants.push(Want::Picture(one.name, bytes));
        }
    }

    pub fn paint_look(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) {
        let Some((one, at, count)) = self.looked() else { return };
        let (c, places, px) = (&t.chrome, places(frame, &one, at, count), |v: f64| (v * frame.scale).round() as i32);
        let source = Source::Item(one.id.clone(), one.n);
        let r = places.picture;
        let (width, height) = (r.width.max(0) as usize, r.height.max(0) as usize);
        let shown = self.pictures.want(&self.waker, &source, width, height, feed::THUMB_RADIUS * frame.scale);
        match shown {
            Some(key) => {
                feed::edge(p, r, c.label);
                p.marks.push(Mark::Picture { key, x: r.x, y: r.y, width: r.width as u16, height: r.height as u16 });
            }
            None => {
                p.fill(r, feed::THUMB_RADIUS, tint(c.label, 0x0f));
                let why = if self.pictures.gone(&one.id, one.n) {
                    Some("The picture is no longer there.")
                } else {
                    self.pictures.never(&source, width, height).then_some("This picture cannot be shown here.")
                };
                if let Some(why) = why {
                    // It may be smaller than the words are.
                    let middle = r.y + r.height / 2;
                    let line = Rect { x: frame.room.x, width: frame.room.width, y: middle, height: px(24.) };
                    p.sized(Rect { y: middle - px(30.), ..line }, Icon::Picture, 20., c.tertiary);
                    p.text(line, why, Style::Entry, Align::Center, c.secondary);
                }
            }
        }
        // Those beside it come meanwhile, for the next key.
        let album = self.album();
        for near in [at + 1, at.wrapping_sub(1)] {
            if let Some(near) = album.get(near) {
                let _ = self.pictures.bytes(&near.id, near.n);
            }
        }
        let hover = self.look_hover;
        let lit = |spot: Spot, p: &mut Paint<'_, '_>, r: Rect, at: u8| p.fill(r, 8., tint(c.label, if hover == Some(spot) { 0x24 } else { at }));
        let mut x = frame.room.x + px(20.);
        let end = places.mark.x - px(12.);
        let sizes = format!("{} × {}", one.width, one.height);
        let of = match count {
            1 => sizes,
            _ if frame.room.width < px(NARROW) => format!("{} of {count}", at + 1),
            _ => format!("{sizes} · {} of {count}", at + 1),
        };
        let of_wide = px(text::wide(Style::Entry, &of)) + 2;
        let name = (px(text::wide(Style::Heading, &one.name)) + 2).min((end - x - of_wide - px(10.)).max(0));
        p.text(Rect { x, width: name, ..places.close }, &one.name, Style::Heading, Align::Start, c.label);
        x += name + px(10.);
        p.text(Rect { x, width: (end - x).max(0), ..places.close }, &of, Style::Entry, Align::Start, c.secondary);
        lit(Spot::Open, p, places.open, 0x14);
        p.text(places.open, "Open", Style::Heading, Align::Center, c.label);
        lit(Spot::Mark, p, places.mark, 0x14);
        p.text(places.mark, MARK, Style::Heading, Align::Center, c.label);
        lit(Spot::Close, p, places.close, 0);
        p.sized(places.close, Icon::Close, 16., c.label);
        for (place, spot, icon) in [(places.before, Spot::Before, Icon::Left), (places.after, Spot::After, Icon::Right)] {
            if let Some(place) = place {
                lit(spot, p, place, 0);
                p.sized(place, icon, 20., c.secondary);
            }
        }
    }

    /// The picture shown large, in words, for the control channel.
    pub fn describe_look(&self, frame: &Frame, out: &mut String) {
        let Some((one, at, count)) = self.looked() else { return };
        let places = places(frame, &one, at, count);
        let r = places.picture;
        let _ = writeln!(out, "talk-look {}/{} {} {} {} {} {} {} × {} {} of {count}", one.id, one.n, r.x, r.y, r.width, r.height, one.name, one.width, one.height, at + 1);
        for (name, r) in [("close", Some(places.close)), ("open", Some(places.open)), ("mark-up", Some(places.mark)), ("before", places.before), ("after", places.after)] {
            if let Some(r) = r {
                let _ = writeln!(out, "talk-look-button {name} {} {} {} {}", r.x, r.y, r.width, r.height);
            }
        }
    }
}
