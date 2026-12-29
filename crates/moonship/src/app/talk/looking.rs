//! A picture of the conversation, large, in the chat's place, under the
//! head every page has: the one pressed, and those before and after it a
//! key away. A diagram too, alone. It is looked at through a lens (`lens`),
//! which brings it closer, and it is copied as a picture.

use super::drawing::{self, One};
use super::feed::{self, Picture};
use super::pictures::Source;
use super::view::{Frame, Talk, Want};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    lens::{self, Lens, Sight, Zoom},
    page::{self, Bit, Button, Head, HeadLaid, Lit, Part},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_keys,
    theme::Theme,
};
use desktop::window::{Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};
use std::fmt::Write as _;
use std::rc::Rc;

const ESCAPE: u16 = 0x35;
const SPACE: u16 = 0x31;
const LEFT: u16 = 0x7b;
const RIGHT: u16 = 0x7c;
const DOWN: u16 = 0x7d;
const UP: u16 = 0x7e;
/// Between its head and the picture.
const UNDER_HEAD: f64 = 12.;
/// What can be done with it, by a right click on it: the picture on the
/// clipboard, the system's own viewer, a copy marked up for the field, a file
/// where the person says, and where its own is. The first ones are in its
/// head, and the others under its "…", with those it has no room for.
const OFFERS: [(&str, &str, &str); 5] = [("copy", "Copy", COPY), ("open", "Open", "look:open"), ("mark-up", "Mark Up", "look:mark"), ("save", "Save…", SAVE), ("copy-path", "Copy Path", PATH)];
const IN_HEAD: usize = 3;
const COPY: &str = "look:copy";
const SAVE: &str = "look:save";
const PATH: &str = "look:path";
/// How far an arrow moves one that is closer than its page shows, in points.
const MOVES: f64 = 40.;
const COPY_KEY: &str = if cfg!(target_os = "linux") { "Ctrl+C" } else { "⌘C" };
/// A pane narrower than this has the arrows below the picture, not beside it.
const NARROW: f64 = 560.;

/// What is shown large: a picture of an item, by its number there, or a
/// diagram of one.
#[derive(Debug, Clone, PartialEq)]
pub enum Which {
    Picture(String, usize),
    Drawing(String, Rc<One>),
}

/// What the pointer finds there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// What its head has: an offer by its place in `OFFERS`, "…", the ×.
    Head(Part),
    Before,
    After,
    Picture,
    Beside,
}

/// Where its parts are.
struct Places {
    head: HeadLaid,
    before: Option<Rect>,
    after: Option<Rect>,
    /// The picture whole, and what there is to look at.
    whole: Rect,
    sight: Sight,
}

/// How its head is: how close it is looked at, where it is not whole, and
/// whether it was just copied.
#[derive(Clone, Copy, Default)]
struct Shows {
    closer: Option<f64>,
    copied: bool,
}

/// Its head: the picture's name, how large it is and which it is of them.
fn with_head<R>(one: &Picture, at: usize, count: usize, shows: Shows, then: impl FnOnce(&Head<'_>) -> R) -> R {
    let closer = shows.closer.map_or(String::new(), |scale| format!(" · {}%", (scale * 100.).round()));
    let (sizes, of) = (format!("{} × {}{closer}", one.width, one.height), format!("{} of {count}", at + 1));
    let state = [Bit::new(&of), Bit::new(&sizes).tail()];
    let copy = if shows.copied { Button::icon(Icon::Check, "Copied") } else { Button { key: COPY_KEY, ..Button::icon(Icon::Copy, "Copy") } };
    let plain = OFFERS.map(|(_, words, key)| if key == COPY { copy } else { Button::words(words) });
    then(&Head { name: &one.name, state: if count > 1 { &state } else { &state[1..] }, plain: &plain[..IN_HEAD], more: true, close: true, ..Head::default() })
}

/// What a letter that is typed asks of the picture that is looked at.
pub(super) fn zoom_of(key: &Key) -> Option<Zoom> {
    if key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) != 0 {
        return None;
    }
    match key.text.as_str() {
        "+" | "=" => Some(Zoom::In),
        "-" => Some(Zoom::Out),
        "0" => Some(Zoom::Whole),
        _ => None,
    }
}

/// Whether a key pastes: Control and V, which no menu has on Linux.
fn pastes(key: &Key) -> bool {
    cfg!(target_os = "linux") && key.modifiers & modifiers::CONTROL != 0 && key.base.eq_ignore_ascii_case("v")
}

fn places(frame: &Frame, one: &Picture, at: usize, count: usize, shows: Shows) -> Places {
    let (area, px) = (frame.area, |v: f64| (v * frame.scale).round() as i32);
    let head = with_head(one, at, count, shows, |head| page::head_at(Rect { height: px(head.high()), ..area }, head, frame.scale));
    let top = head.rect.y + head.rect.height + px(UNDER_HEAD);
    let narrow = area.width < px(NARROW);
    let (side, foot) = match (count > 1, narrow) {
        (true, true) => (12., 56.),
        (true, false) => (56., 24.),
        (false, _) => (if narrow { 12. } else { 24. }, 24.),
    };
    let side = px(side);
    let canvas = Rect { x: area.x + side, y: top, width: (area.width - 2 * side).max(1), height: (area.y + area.height - px(foot) - top).max(1) };
    // As large as goes, and no larger than a point for each of its pixels.
    let by = (f64::from(canvas.width) / one.width).min(f64::from(canvas.height) / one.height).min(frame.scale);
    let (width, height) = ((one.width * by).round().max(1.) as i32, (one.height * by).round().max(1.) as i32);
    let whole = Rect { x: canvas.x + (canvas.width - width) / 2, y: canvas.y + (canvas.height - height) / 2, width, height };
    // Closer it has all there is under the head.
    let under = head.rect.y + head.rect.height;
    let view = Rect { y: under, height: (area.y + area.height - under).max(1), ..area };
    let half = |start: i32, size: i32| f64::from(start) + f64::from(size) / 2.;
    let sight = Sight { view, middle: (half(canvas.x, canvas.width), half(canvas.y, canvas.height)), size: (one.width, one.height), whole: by, least: by };
    let middle = area.x + area.width / 2;
    let (before, after, y) = if narrow {
        (middle - px(44.), middle + px(4.), canvas.y + canvas.height + px(8.))
    } else {
        (area.x + px(8.), area.x + area.width - px(48.), canvas.y + (canvas.height - px(40.)) / 2)
    };
    let arrow = |x: i32| Rect { x, y, width: px(40.), height: px(40.) };
    Places { head, before: (count > 1).then(|| arrow(before)), after: (count > 1).then(|| arrow(after)), whole, sight }
}

/// The part of a rectangle that is in another.
fn within(r: Rect, of: Rect) -> Rect {
    let (x, y) = (r.x.max(of.x), r.y.max(of.y));
    Rect { x, y, width: ((r.x + r.width).min(of.x + of.width) - x).max(0), height: ((r.y + r.height).min(of.y + of.height) - y).max(0) }
}

impl Talk {
    /// Every picture of the conversation that is held, in its order.
    fn album(&self) -> Vec<Picture> {
        self.conv.items.iter().flat_map(feed::pictures).collect()
    }

    /// Shows picture `n` of item `id` large.
    pub fn look(&mut self, id: &str, n: usize) {
        self.show_large(Which::Picture(id.to_owned(), n));
    }

    pub(super) fn show_large(&mut self, which: Which) {
        self.looking = Some(which);
        (self.look_hover, self.look_asked, self.look_lens) = (None, None, Lens::default());
    }

    /// Whether a picture is shown large; not once its item is gone.
    pub fn looks(&mut self) -> bool {
        if self.looking.is_some() && self.looked().is_none() {
            self.looking = None;
        }
        if self.looking.is_none() {
            // Closed, it is only copied or kept still.
            self.look_asked.take_if(|(_, key)| !matches!(*key, COPY | SAVE));
        }
        self.looking.is_some()
    }

    /// How its head is now.
    fn look_shows(&self) -> Shows {
        Shows { closer: self.look_lens.chosen(), copied: self.copied.as_ref().is_some_and(|(what, _)| what == COPY) }
    }

    /// Where its parts are, and where the picture is through the lens.
    fn look_places(&self, frame: &Frame, one: &Picture, at: usize, count: usize) -> (Places, Rect) {
        let places = places(frame, one, at, count, self.look_shows());
        let picture = if self.look_lens.sized() { self.look_lens.place(&places.sight) } else { places.whole };
        (places, picture)
    }

    /// The picture shown large, which of them it is, and how many there are.
    fn looked(&self) -> Option<(Picture, usize, usize)> {
        let (id, n) = match self.looking.as_ref()? {
            Which::Picture(id, n) => (id, n),
            Which::Drawing(id, one) => {
                self.conv.get(id)?;
                let list = one.list()?;
                let (width, height) = drawing::large(&list);
                return Some((Picture { id: id.clone(), n: 0, name: drawing::name(&list).to_owned(), width, height }, 0, 1));
            }
        };
        let album = self.album();
        let at = album.iter().position(|p| p.id == *id && p.n == *n)?;
        Some((album[at].clone(), at, album.len()))
    }

    /// On to the next, or back to the one before: past the last the first
    /// comes again.
    fn leaf(&mut self, on: bool) {
        let Some((_, at, count)) = self.looked().filter(|(.., count)| *count > 1) else { return };
        let to = if on { at + 1 } else { at + count - 1 } % count;
        if let Some(next) = self.album().into_iter().nth(to) {
            self.look(&next.id, next.n);
        }
    }

    /// An arrow moves what is closer than its page shows, and leads to
    /// another picture else.
    fn look_arrow(&mut self, frame: &Frame, code: u16) {
        let (dx, dy) = match code {
            LEFT => (1., 0.),
            RIGHT => (-1., 0.),
            UP => (0., 1.),
            _ => (0., -1.),
        };
        let by = MOVES * frame.scale;
        let moved = self.look_through(frame, |lens, sight| (lens.sized() && lens.moves(sight)).then(|| lens.slide(sight, dx * by, dy * by)));
        if moved.flatten().is_none() && dx != 0. {
            self.leaf(dx < 0.);
        }
    }

    fn spot(&self, frame: &Frame, x: f64, y: f64) -> Option<Spot> {
        let (one, at, count) = self.looked()?;
        let (places, picture) = self.look_places(frame, &one, at, count);
        let on = |r: Option<Rect>| r.is_some_and(|r| r.contains(x, y));
        Some(match () {
            () if places.head.rect.contains(x, y) => places.head.spots.at(x as i32, y as i32).map_or(Spot::Beside, Spot::Head),
            () if on(places.before) => Spot::Before,
            () if on(places.after) => Spot::After,
            () if on(Some(picture)) => Spot::Picture,
            () => Spot::Beside,
        })
    }

    /// Whether the button of its head at a pixel is not on the screen yet.
    fn head_unseen(&self, frame: &Frame, x: f64, y: f64) -> bool {
        self.looked().is_some_and(|(one, at, count)| self.look_places(frame, &one, at, count).0.head.unseen(x, y))
    }

    /// A picture marked up, or one shown large, takes an event. Whether one
    /// did.
    pub fn pictured_input(&mut self, view: View, frame: &Frame, event: &Event) -> bool {
        let (frame, _size) = &frame.usual();
        self.marking.is_some() && self.mark_input(view, frame, event) || self.looks() && self.look_input(view, frame, event)
    }

    /// Has the lens over it do something. What it answers.
    fn look_through<T>(&mut self, frame: &Frame, then: impl FnOnce(&mut Lens, &Sight) -> T) -> Option<T> {
        let (one, at, count) = self.looked()?;
        let sight = self.look_places(frame, &one, at, count).0.sight;
        Some(then(&mut self.look_lens, &sight))
    }

    /// What the person does while one is shown large: whether it was for
    /// the picture.
    fn look_input(&mut self, view: View, frame: &Frame, event: &Event) -> bool {
        let moves = self.look_through(frame, |lens, sight| lens.sized() && lens.moves(sight)) == Some(true);
        let by_control = if cfg!(target_os = "linux") { super::of_the_menu(event).filter(|event| *event == Event::Copy) } else { None };
        match by_control.as_ref().unwrap_or(event) {
            Event::Mouse(m) => {
                let spot = self.spot(frame, m.x, m.y);
                match m.kind {
                    MouseKind::Moved => {
                        desktop::window::set_pointer(match spot {
                            Some(Spot::Picture | Spot::Beside) if moves => Pointer::Grab,
                            Some(Spot::Picture | Spot::Beside) | None => Pointer::Arrow,
                            _ => Pointer::Link,
                        });
                        if self.look_hover == spot {
                            return true;
                        }
                        self.look_hover = spot;
                        view.tool_tip(self.look_tip(frame, m.x, m.y).as_deref());
                    }
                    MouseKind::Down if self.head_unseen(frame, m.x, m.y) => {}
                    // What its head offers, at the pointer.
                    MouseKind::Down if m.second() => {
                        if matches!(spot, Some(Spot::Picture | Spot::Beside)) {
                            self.look_menu(None, |_| true);
                        }
                    }
                    MouseKind::Down if m.button == 0 => {
                        self.look_pressed = spot;
                        if matches!(spot, Some(Spot::Picture | Spot::Beside)) {
                            self.look_through(frame, |lens, sight| {
                                if m.clicks == 2 && spot == Some(Spot::Picture) {
                                    lens.toggle(sight, (m.x, m.y));
                                }
                                lens.hold(sight, m.x, m.y);
                            });
                        }
                    }
                    MouseKind::Dragged if moves => {
                        if self.look_through(frame, |lens, sight| lens.drag(sight, m.x, m.y)) != Some(true) {
                            return true;
                        }
                        desktop::window::set_pointer(Pointer::Grabbing);
                    }
                    MouseKind::Up if m.button == 0 => {
                        let pressed = self.look_pressed.take();
                        // Moved, it is no press beside it.
                        if self.look_lens.release() {
                            desktop::window::set_pointer(Pointer::Grab);
                            return true;
                        }
                        match spot.filter(|_| pressed == spot) {
                            Some(Spot::Head(Part::Close) | Spot::Beside) => self.looking = None,
                            Some(Spot::Head(Part::Plain(n))) => self.look_offer(OFFERS[n].2),
                            Some(Spot::Head(Part::More)) => self.look_more(frame),
                            Some(Spot::Before) => self.leaf(false),
                            Some(Spot::After) => self.leaf(true),
                            Some(Spot::Head(_) | Spot::Picture) | None => {}
                        }
                    }
                    _ => return true,
                }
            }
            Event::Key(k) if k.kind == Some(KeyKind::Down) => match k.code {
                ESCAPE | SPACE => self.looking = None,
                LEFT | RIGHT | UP | DOWN if k.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) == 0 => self.look_arrow(frame, k.code),
                _ if let Some(how) = zoom_of(k) => {
                    self.look_through(frame, |lens, sight| lens.step(sight, how));
                }
                // It would choose in a question nobody sees under it.
                _ if text_keys::types(k) && self.would_answer(k) => self.looking = None,
                _ if text_keys::types(k) || pastes(k) => return self.write_on(view),
                _ => return true,
            },
            Event::Text(text) if text == " " => self.looking = None,
            Event::Scroll(s) => {
                if self.look_through(frame, |lens, sight| lens.scroll(sight, s, frame.scale)) != Some(true) {
                    return true;
                }
            }
            Event::Pinch(p) => {
                self.look_through(frame, |lens, sight| lens.pinch(sight, p));
            }
            Event::Command(n) if let Some(how) = Zoom::asked(*n) => {
                self.look_through(frame, |lens, sight| lens.step(sight, how));
            }
            Event::Copy => self.look_offer(COPY),
            Event::Key(_) => return true,
            Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Drop { .. } => return self.write_on(view),
            _ => return false,
        }
        view.request_frame();
        true
    }

    /// Words written over it go on in the field, the first letter with them,
    /// and files dropped go with the message: none of it is for the picture.
    fn write_on(&mut self, view: View) -> bool {
        self.looking = None;
        view.request_frame();
        false
    }

    /// What the part of the head under the pointer says of itself.
    fn look_tip(&self, frame: &Frame, x: f64, y: f64) -> Option<String> {
        let (one, at, count) = self.looked()?;
        page::head_tip(&self.look_places(frame, &one, at, count).0.head, x as i32, y as i32)
    }

    /// What the head has no room for, and what is never in it, under its "…".
    fn look_more(&mut self, frame: &Frame) {
        let Some((one, at, count)) = self.looked() else { return };
        let head = self.look_places(frame, &one, at, count).0.head;
        self.look_menu(head.spots.rect(Part::More), |n| n >= IN_HEAD || head.folded.contains(&Part::Plain(n)));
    }

    /// Where the file of a picture is, on the computer of its chat, as far as
    /// that is told: of one its agent looked at, where it looked.
    pub(super) fn picture_path(&self, id: &str, n: usize) -> Option<String> {
        self.path_of(&Which::Picture(id.to_owned(), n))
    }

    fn path_of(&self, which: &Which) -> Option<String> {
        let Which::Picture(id, n) = which else { return None };
        let item = self.conv.get(id)?;
        let (all, path) = if item.kind == "user" { ("files", "path") } else { ("pictures", "file") };
        let looked = || Some(item.str("what")).filter(|what| item.str("verb") == "read" && !what.is_empty() && !what.contains('\n'));
        let path = item.j.arr(all).get(*n)?.str(path).or_else(looked)?;
        Some(self.file_named(path).0)
    }

    /// What a menu over picture `n` of item `id`, where it stands small or in
    /// its answer, offers, each with its key for `look_offer`.
    pub fn offers_of(&self, id: &str, n: usize) -> Vec<(&'static str, String)> {
        let path = self.path_of(&Which::Picture(id.to_owned(), n));
        let all = [("Copy Picture", COPY), ("Save Picture…", SAVE), ("Copy Path", PATH)];
        all.into_iter().filter(|(_, key)| *key != PATH || path.is_some()).map(|(words, key)| (words, format!("{key}:{n}:{id}"))).collect()
    }

    /// A menu of what can be done with it, under a place or at the pointer.
    fn look_menu(&mut self, under: Option<Rect>, has: impl Fn(usize) -> bool) {
        let path = self.looking.as_ref().and_then(|which| self.path_of(which));
        let lines = OFFERS.iter().enumerate().filter(|(n, (.., key))| has(*n) && (*key != PATH || path.is_some()));
        let lines = lines.map(|(_, (_, words, key))| ((*words).to_owned(), false, (*key).to_owned())).collect();
        self.wants.push(Want::Pick(self.terminal, lines, under));
    }

    /// Does what its head or a menu offers, by its key: puts the picture on
    /// the clipboard, has the system open it, marks a copy of it up for the
    /// field, or keeps it as a file. One still on its way does it as it
    /// comes. A key of a menu over a small one (`offers_of`) names the
    /// picture, which is not shown large for it.
    pub(super) fn look_offer(&mut self, key: &str) {
        let Some((key, rest)) = OFFERS.iter().find_map(|(.., of)| Some((*of, key.strip_prefix(of)?))) else { return };
        let named = rest.strip_prefix(':').and_then(|rest| rest.split_once(':')).and_then(|(n, id)| Some(Which::Picture(id.to_owned(), n.parse().ok()?)));
        let Some(which) = named.or_else(|| self.looking.clone()) else { return };
        if key == PATH {
            self.wants.extend(self.path_of(&which).map(Want::Clipboard));
            return;
        }
        if let Which::Drawing(_, one) = &which {
            one.make_file();
        }
        self.look_asked = Some((which, key));
        self.look_came();
    }

    /// Does what was asked of a picture, once it is here.
    pub(super) fn look_came(&mut self) {
        let Some((which, key)) = self.look_asked.clone() else { return };
        let bytes = match &which {
            Which::Drawing(_, one) => one.file(),
            Which::Picture(id, n) => {
                // What is nowhere any more never comes.
                if self.pictures.gone(id, *n) {
                    self.look_asked = None;
                }
                self.pictures.bytes(id, *n)
            }
        };
        let Some(bytes) = bytes else { return };
        self.look_asked = None;
        if key == COPY {
            self.wants.push(Want::CopyPicture(bytes));
            self.has_copied(COPY.to_owned());
            return;
        }
        if key == SAVE {
            let name = match &which {
                Which::Picture(id, n) => self.conv.get(id).and_then(|item| feed::pictures(item).into_iter().find(|one| one.n == *n)).map(|one| one.name),
                Which::Drawing(..) => self.looked().map(|(one, ..)| one.name),
            };
            self.wants.push(Want::SavePicture(name.unwrap_or_default(), bytes));
            return;
        }
        let Some((one, ..)) = self.looked() else { return };
        if key == "look:mark" {
            self.looking = None;
            self.mark_up_bytes(one.name, bytes);
        } else {
            self.wants.push(Want::Picture(one.name, bytes));
        }
    }

    pub fn paint_look(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) {
        let Some((one, at, count)) = self.looked() else { return };
        let ((places, r), px) = (self.look_places(frame, &one, at, count), |v: f64| (v * frame.scale).round() as i32);
        let c = &t.chrome;
        let source = Source::Item(one.id.clone(), one.n);
        let (width, height) = (places.whole.width.max(0) as usize, places.whole.height.max(0) as usize);
        let drawing = if let Some(Which::Drawing(_, one)) = &self.looking { Some(one.clone()) } else { None };
        let closer = self.look_lens.sized();
        // Closer, what is past the page is not drawn.
        if closer {
            p.marks.push(Mark::Clip(Some(places.sight.view)));
        }
        let made = lens::made((one.width, one.height), r.width.into());
        if let Some(one) = &drawing {
            feed::edge(p, r, c.label);
            one.paint_large(p, t, &self.waker, r, if closer { made.0 as i32 } else { r.width });
        }
        let shown = if drawing.is_some() {
            None
        } else {
            // As it was whole, until it is there with more of its own pixels.
            let whole = self.pictures.want(&self.waker, &source, width, height, feed::THUMB_RADIUS * frame.scale);
            let sharp = if closer { self.pictures.want(&self.waker, &source, made.0, made.1, 0.) } else { None };
            sharp.or(whole)
        };
        match shown {
            None if drawing.is_some() => {}
            Some(key) => {
                feed::edge(p, r, c.label);
                p.marks.push(Mark::Picture { key, x: r.x, y: r.y, width: r.width as u16, height: r.height as u16 });
            }
            None => {
                p.fill(within(r, places.sight.view), feed::THUMB_RADIUS, tint(c.label, 0x0f));
                let why = if self.pictures.gone(&one.id, one.n) {
                    Some("The picture is no longer there.")
                } else {
                    self.pictures.never(&source, width, height).then_some("This picture cannot be shown here.")
                };
                if let Some(why) = why {
                    // It may be smaller than the words are.
                    let middle = r.y + r.height / 2;
                    let line = Rect { x: frame.area.x, width: frame.area.width, y: middle, height: px(24.) };
                    p.sized(Rect { y: middle - px(30.), ..line }, Icon::Picture, 20., c.tertiary);
                    p.text(line, why, Style::Entry, Align::Center, c.secondary);
                }
            }
        }
        if closer {
            p.marks.push(Mark::Clip(None));
        }
        // Those beside it come meanwhile, for the next key.
        let album = self.album();
        for near in [at + 1, at.wrapping_sub(1)] {
            if let Some(near) = album.get(near) {
                let _ = self.pictures.bytes(&near.id, near.n);
            }
        }
        // The head, in a split where the Pane's line is.
        let hover = self.look_hover;
        p.fill(places.head.rect, 0., tint(t.background, 0xff));
        let lit = Lit::hover(match hover {
            Some(Spot::Head(part)) => Some(part),
            _ => None,
        });
        with_head(&one, at, count, self.look_shows(), |head| page::head(p, &places.head, head, lit, t, &mut page::quiet));
        for (place, spot, icon) in [(places.before, Spot::Before, Icon::Left), (places.after, Spot::After, Icon::Right)] {
            if let Some(place) = place {
                // Over a picture that comes under them they stay in sight.
                if closer {
                    p.fill(place, 8., tint(t.background, 0xd8));
                }
                p.fill(place, 8., tint(c.label, if hover == Some(spot) { 0x24 } else { 0 }));
                p.sized(place, icon, 20., c.secondary);
            }
        }
    }

    /// The picture shown large, in words, for the control channel.
    pub fn describe_look(&self, frame: &Frame, out: &mut String) {
        let Some((one, at, count)) = self.looked() else { return };
        let (places, r) = self.look_places(frame, &one, at, count);
        let _ = writeln!(out, "talk-look {}/{} {} {} {} {} {} {} × {} {} of {count}", one.id, one.n, r.x, r.y, r.width, r.height, one.name, one.width, one.height, at + 1);
        if let Some(scale) = self.look_lens.chosen() {
            let v = places.sight.view;
            let _ = writeln!(out, "talk-look-closer {} {} {} {} {}%", v.x, v.y, v.width, v.height, (scale * 100.).round());
        }
        if self.look_shows().copied {
            out.push_str("talk-look-copied\n");
        }
        let head = |part: Part| places.head.spots.rect(part);
        let offers = OFFERS.iter().take(IN_HEAD).enumerate().map(|(n, (name, ..))| (*name, head(Part::Plain(n))));
        let others = [("more", head(Part::More)), ("close", head(Part::Close)), ("before", places.before), ("after", places.after)];
        for (name, r) in offers.chain(others) {
            if let Some(r) = r {
                let _ = writeln!(out, "talk-look-button {name} {} {} {} {}", r.x, r.y, r.width, r.height);
            }
        }
    }
}
