//! How talking looks: the microphone beside a field's Send, the strip
//! that stands in the field's line of controls while it listens (Cancel,
//! the microphone's level as bars, how long, and Stop), the word about
//! what happened above the field; over a Terminal a strip of its own with
//! the words as they come; in a field that has no line of controls the
//! level behind its caret; and the sign of what is not in sight.

use super::{Hit, Look, SIGN_DRAWN, drawn, look};
use crate::app::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    multiline::wrap,
    page::cut,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgba, Theme},
};
use std::time::Duration;

/// The microphone's button, and the gap before Send, in points.
const MIC: f64 = 32.;
const GAP: f64 = 6.;

/// How much of a field's line the microphone takes, in points: none
/// where there is no talking. Who hears is chosen in Voice Settings.
pub fn room() -> f64 {
    if !look().offered {
        return 0.;
    }
    MIC + GAP
}

/// Whether talking's strip covers a field's line of controls: while it
/// listens into that field.
pub fn covers(here: bool) -> bool {
    let look = look();
    here && look.offered && (look.listening || look.finishing)
}

/// `m:ss`.
fn clock(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}", s / 60, s % 60)
}

/// The level as bars, from `x` across `width` pixels, around `mid`.
fn bars(p: &mut Paint<'_, '_>, bars: &[f32], x: i32, width: i32, mid: i32, ink: [u8; 3]) {
    let (bar, gap) = (p.px(3.), p.px(2.));
    let fit = usize::try_from((width + gap) / (bar + gap).max(1)).unwrap_or(0).min(bars.len());
    let shown = bars.get(bars.len().saturating_sub(fit)..).unwrap_or_default();
    let most = p.px(18.);
    for (i, level) in shown.iter().enumerate() {
        let h = (f64::from(most) * f64::from(level.clamp(0., 1.)).sqrt()).round() as i32;
        let h = h.max(p.px(3.));
        let at = x + i32::try_from(i).unwrap_or(0) * (bar + gap);
        p.fill(Rect { x: at, y: mid - h / 2, width: bar, height: h }, 1.5, tint(ink, 0xff));
    }
}

/// A round button with an icon, lit under the pointer.
fn button(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, icon: Icon, lit: bool) {
    let c = &t.chrome;
    if lit {
        p.fill(r, f64::from(r.height) / p.scale / 2., tint(c.label, 0x14));
    }
    p.sized(r, icon, 14., if lit { c.label } else { c.secondary });
}

/// The recording's red, a little lighter under the pointer.
fn recording(t: &Theme, lit: bool) -> [u8; 3] {
    let red = t.chrome.status[4];
    if lit { std::array::from_fn(|i| red[i].saturating_add((0xff - red[i]) / 8)) } else { red }
}

/// Listening: the microphone, white in a round of the recording's red,
/// which a press stops. Not a square: that is an agent's Stop, beside it.
fn stop(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, lit: bool) {
    p.fill(r, f64::from(r.height) / p.scale / 2., tint(recording(t, lit), 0xff));
    p.sized(r, Icon::Mic, 16., [0xff; 3]);
}

/// The word about what happened, as it is laid out: the words in their
/// lines, and whether the button of what it offers stands under them.
struct Note<'a> {
    said: &'a (String, bool, Option<&'static str>),
    rows: Vec<&'a str>,
    words: i32,
    below: bool,
    width: i32,
    height: i32,
}

/// Lays it out at most `most` wide: on one line where that has room for it.
fn laid<'a>(p: &Paint<'_, '_>, most: i32, said: &'a (String, bool, Option<&'static str>)) -> Option<Note<'a>> {
    let wide = |words: &str| p.px(Style::Message.wide(words)) + p.px(2.);
    let sides = p.px(14. + 14. + 8. + 14.);
    let act = said.2.map_or(0, |act| p.px(14.) + wide(act));
    let (whole, room) = (wide(&said.0), most - sides - act);
    if whole <= room {
        return Some(Note { said, rows: vec![&said.0], words: whole, below: false, width: sides + whole + act, height: p.px(34.) });
    }
    let below = said.2.is_some() && room < p.px(200.);
    let room = if below { most - sides } else { room };
    if room < p.px(70.) {
        return None;
    }
    let rows: Vec<&str> = wrap(&said.0, f64::from(room) / p.scale - 2., |words| Style::Message.wide(words)).into_iter().map(|row| said.0[row].trim_end()).collect();
    let words = rows.iter().map(|row| wide(row)).max().unwrap_or(0);
    let lines = rows.len() as i32 + i32::from(below);
    let width = sides + if below { words.max(act - p.px(14.)) } else { words + act };
    Some(Note { said, rows, words, below, width, height: p.px(16.) + lines * p.px(18.) })
}

impl Note<'_> {
    /// Draws it, a small card of its own, its middle at `middle` and its
    /// foot at `foot`: the microphone, the words and the button.
    fn draw(&self, p: &mut Paint<'_, '_>, t: &Theme, middle: i32, foot: i32, lit: bool) {
        let c = &t.chrome;
        let (_, warn, act) = self.said;
        let r = Rect { x: middle - self.width / 2, y: foot - self.height, width: self.width, height: self.height };
        card::small(r, 17., p.scale, t, &mut *p.marks);
        let single = self.rows.len() == 1 && !self.below;
        let (first, high) = (r.y + p.px(8.), p.px(18.));
        let line = |at: usize| if single { r } else { Rect { y: first + at as i32 * high, height: high, ..r } };
        let words = r.x + p.px(14. + 14. + 8.);
        p.sized(Rect { x: r.x + p.px(14.), width: p.px(14.), ..line(0) }, Icon::Mic, 13., if *warn { c.status[2] } else { c.secondary });
        for (at, row) in self.rows.iter().enumerate() {
            p.text(Rect { x: words, width: self.words, ..line(at) }, row, Style::Message, Align::Start, if *warn { c.label } else { c.secondary });
        }
        if let Some(act) = act {
            let at = if self.below { Rect { x: words, ..line(self.rows.len()) } } else { Rect { x: words + self.words + p.px(14.), ..line(self.rows.len() - 1) } };
            let b = Rect { width: p.px(Style::Message.wide(act)) + p.px(2.), ..at };
            p.text(b, act, Style::Message, Align::Start, if lit { c.label } else { t.accent() });
            drawn(Hit::Act, Rect { x: b.x - p.px(6.), width: b.width + p.px(12.), ..b });
        }
    }
}

/// The word about what happened, its foot at `foot`.
fn note(p: &mut Paint<'_, '_>, t: &Theme, middle: i32, foot: i32, most: i32, said: &(String, bool, Option<&'static str>), lit: bool) {
    if let Some(note) = laid(p, most, said) {
        note.draw(p, t, middle, foot, lit);
    }
}

/// The step a turning arc is at.
fn step(look: &Look) -> u8 {
    (look.elapsed.as_millis() / crate::app::icons::STEP.as_millis().max(1) % u128::from(crate::app::icons::TURN)) as u8
}

/// Draws talking in a field that has no line of controls, while it is talked
/// into: the level right behind its caret, which stands at the start of
/// `caret` in the line that is, a press on which stops; and what happened
/// over the `field`. With nothing in it yet (`empty`), that it listens, in
/// place of what it asks for.
pub fn at_caret(p: &mut Paint<'_, '_>, t: &Theme, caret: Rect, field: Rect, empty: bool) {
    let look = look();
    let c = &t.chrome;
    super::in_sight();
    if look.listening || look.finishing {
        let (high, inner) = (p.px(20.), p.px(14.));
        let says = look.ending;
        let width = if look.finishing { p.px(3. + 14. + 5. + 8.) + p.px(Style::Message.wide(says)) + p.px(2.) } else { p.px(3. + 14. + 5. + 7. * 5. - 2. + 7.) };
        // Where the line ends first it stands over the end of the line
        // before, and not on what is under the field.
        let (x, end) = (caret.x + caret.width + p.px(5.), field.x + field.width - p.px(4.));
        let middle = caret.y + caret.height / 2;
        let r = if x + width <= end {
            Rect { x, y: middle - high / 2, width, height: high }
        } else {
            Rect { x: (end - width).max(field.x), y: caret.y - high, width, height: high }
        };
        card::small(r, 10., p.scale, t, &mut *p.marks);
        let first = Rect { x: r.x + p.px(3.), y: r.y + (high - inner) / 2, width: inner, height: inner };
        let after = Rect { x: first.x + inner + p.px(5.), width: r.x + r.width - first.x - inner - p.px(5.), ..r };
        if look.finishing {
            p.sized(first, Icon::Spinner(step(&look)), 12., c.secondary);
            p.text(after, says, Style::Message, Align::Start, c.secondary);
        } else {
            let lit = look.hover == Some(Hit::Done);
            p.fill(first, 7., tint(recording(t, lit), 0xff));
            p.sized(first, Icon::Mic, 9., [0xff; 3]);
            bars(p, &look.bars, after.x, p.px(7. * 5. - 2.), r.y + high / 2, if look.loud { c.status[2] } else { c.secondary });
            drawn(Hit::Done, r);
            let says = if look.loud {
                "Too loud"
            } else if look.after {
                "Words come when you stop"
            } else {
                "Listening…"
            };
            let words = Rect { x: r.x + r.width + p.px(8.), y: caret.y, width: p.px(Style::Message.wide(says)) + p.px(2.), height: caret.height };
            if empty && words.x + words.width <= end {
                p.text(words, says, Style::Message, Align::Start, if look.loud { c.status[2] } else { c.tertiary });
            }
        }
    }
    let page = p.clip();
    let most = (field.width - p.px(16.)).max(p.px(300.)).min(page.map_or(i32::MAX, |page| page.width - p.px(16.)));
    if let Some(note) = look.note.as_ref().and_then(|said| laid(p, most, said)) {
        let gap = p.px(6.);
        let over = field.y - gap;
        let foot = if page.is_none_or(|page| over - note.height >= page.y) { over } else { field.y + field.height + gap + note.height };
        let half = note.width / 2;
        let middle = field.x + field.width / 2;
        let middle = page.map_or(middle, |page| middle.max(page.x + p.px(8.) + half).min(page.x + page.width - p.px(8.) - half));
        note.draw(p, t, middle, foot, look.hover == Some(Hit::Act));
    }
}

/// Draws talking in a field's card: the microphone left of Send, and while
/// it listens into this field (`here`), the strip over the line of
/// controls and the word above the card. `top` is where what stands over
/// the card begins; `face` the card's own color. The x the field's other
/// controls at the right end before.
pub fn dock(p: &mut Paint<'_, '_>, t: &Theme, card: Rect, top: i32, send: Rect, here: bool, face: Rgba) -> i32 {
    let look = look();
    if !look.offered {
        return send.x;
    }
    let c = &t.chrome;
    let mic = Rect { x: send.x - p.px(GAP + MIC), width: p.px(MIC), ..send };
    let busy = here && (look.listening || look.finishing);
    if busy {
        super::in_sight();
        // The strip covers the field's controls from the card's edge.
        let strip = Rect { x: card.x + p.px(8.), y: send.y, width: mic.x - p.px(GAP) - card.x - p.px(8.), height: send.height };
        p.fill(Rect { x: strip.x, y: strip.y - p.px(2.), width: strip.width + p.px(4.), height: strip.height + p.px(4.) }, 8., face);
        let cancel = Rect { x: strip.x, y: strip.y + p.px(2.), width: p.px(28.), height: p.px(28.) };
        button(p, t, cancel, Icon::Close, look.hover == Some(Hit::Cancel));
        drawn(Hit::Cancel, cancel);
        let time = clock(look.elapsed);
        let time_w = p.px(Style::Message.wide("00:00")) + p.px(2.);
        let time_r = Rect { x: strip.x + strip.width - time_w - p.px(4.), width: time_w, ..strip };
        p.text(time_r, &time, Style::Message, Align::End, c.tertiary);
        let says = if look.finishing {
            look.ending.to_owned()
        } else if look.loud {
            "Too loud".to_owned()
        } else if look.loading {
            super::LOADS.to_owned()
        } else if look.after {
            format!("{}: words when you stop", look.language)
        } else {
            look.language.clone()
        };
        let says_w = p.px(Style::Message.wide(&says)) + p.px(2.);
        let room = time_r.x - p.px(12.) - (cancel.x + cancel.width + p.px(10.));
        // Whole or not at all: the shorter way of saying it where the
        // longer does not fit.
        let (says, says_w) = if room - says_w - p.px(12.) >= p.px(40.) || !look.after || look.finishing || look.loud {
            (says, says_w)
        } else {
            let short = "Words when you stop".to_owned();
            let w = p.px(Style::Message.wide(&short)) + p.px(2.);
            (short, w)
        };
        let (says_r, bars_w) = if room - says_w - p.px(12.) >= p.px(40.) {
            (Some(Rect { x: time_r.x - p.px(12.) - says_w, width: says_w, ..strip }), room - says_w - p.px(12.))
        } else {
            (None, room)
        };
        let ink = if look.loud { c.status[2] } else if look.finishing { c.tertiary } else { c.secondary };
        bars(p, &look.bars, cancel.x + cancel.width + p.px(10.), bars_w.min(p.px(5. * 28.)), strip.y + strip.height / 2, ink);
        if let Some(r) = says_r {
            p.text(r, &says, Style::Message, Align::End, if look.loud { c.status[2] } else { c.tertiary });
        }
        if look.finishing {
            p.sized(mic, Icon::Spinner(step(&look)), 16., c.secondary);
        } else {
            stop(p, t, mic, look.hover == Some(Hit::Mic));
        }
    } else {
        let lit = look.hover == Some(Hit::Mic);
        if lit {
            p.fill(mic, MIC / 2., tint(c.label, 0x10));
        }
        let ink = if look.refused { c.status[2] } else if here && look.asking { t.accent() } else { c.tertiary };
        p.sized(mic, Icon::Mic, 16., ink);
    }
    drawn(Hit::Mic, mic);
    if here && let Some(said) = &look.note {
        super::in_sight();
        // Over whatever stands there: the feed's last line.
        note(p, t, card.x + card.width / 2, top - p.px(10.), card.width - p.px(32.), said, look.hover == Some(Hit::Act));
    }
    mic.x
}

/// Draws talking over the Terminal at `pane` (pixels), if it listens into
/// it or has something to say there.
pub fn terminal(id: u32, pane: Rect, scale: f64, t: &Theme, marks: &mut Vec<Mark<'_>>) {
    let look: Look = look();
    let listening = look.terminal.as_ref().filter(|(of, ..)| *of == id);
    let said = look.note.as_ref().filter(|_| look.note_terminal == Some(id));
    if listening.is_none() && said.is_none() {
        return;
    }
    let mut p = Paint { marks, scale };
    let c = &t.chrome;
    let Some((_, text, settled)) = listening else {
        if let Some(said) = said {
            super::in_sight();
            let (foot, most) = (pane.y + pane.height - p.px(16.), pane.width - p.px(32.));
            note(&mut p, t, pane.x + pane.width / 2, foot, most, said, look.hover == Some(Hit::Act));
        }
        return;
    };
    let width = pane.width.min(p.px(640.)) - p.px(32.);
    if width < p.px(200.) {
        return;
    }
    super::in_sight();
    let h = p.px(44.);
    let r = Rect { x: pane.x + (pane.width - width) / 2, y: pane.y + pane.height - h - p.px(14.), width, height: h };
    card::small(r, 14., scale, t, &mut *p.marks);
    let inner = Rect { x: r.x + p.px(8.), y: r.y + p.px(6.), width: r.width - p.px(16.), height: r.height - p.px(12.) };
    let cancel = Rect { x: inner.x, width: p.px(32.), ..inner };
    button(&mut p, t, cancel, Icon::Close, look.hover == Some(Hit::Cancel));
    drawn(Hit::Cancel, cancel);
    let done = Rect { x: inner.x + inner.width - p.px(32.), width: p.px(32.), ..inner };
    if look.finishing {
        p.sized(done, Icon::Spinner(step(&look)), 16., c.secondary);
    } else {
        stop(&mut p, t, done, look.hover == Some(Hit::Done));
        drawn(Hit::Done, done);
    }
    let time_w = p.px(Style::Message.wide("00:00")) + p.px(2.);
    let time_r = Rect { x: done.x - p.px(8.) - time_w, width: time_w, ..inner };
    p.text(time_r, &clock(look.elapsed), Style::Message, Align::End, c.tertiary);
    let bars_x = cancel.x + cancel.width + p.px(8.);
    let bars_w = p.px(5. * 12.);
    let ink = if look.loud { c.status[2] } else { c.secondary };
    bars(&mut p, &look.bars, bars_x, bars_w, inner.y + inner.height / 2, ink);
    // The words, their end in sight: what may still change lighter.
    let words = Rect { x: bars_x + bars_w + p.px(12.), width: time_r.x - p.px(12.) - (bars_x + bars_w + p.px(12.)), ..inner };
    if words.width <= 0 {
        return;
    }
    if text.is_empty() {
        let says = match (look.finishing, look.after) {
            (true, _) => look.ending,
            _ if look.loading => super::LOADS,
            (false, true) => "Words come when you stop",
            (false, false) => "Listening…",
        };
        p.text(words, says, Style::Body, Align::Start, c.tertiary);
        return;
    }
    let settled = (*settled).min(text.len());
    let (firm, soft) = text.split_at(settled);
    let soft_w = p.px(Style::Body.wide(soft));
    let firm_w = p.px(Style::Body.wide(firm));
    // The end stays in sight: what does not fit goes off at the start.
    let shift = (firm_w + soft_w - words.width).max(0);
    p.marks.push(Mark::Clip(Some(words)));
    let x = words.x - shift;
    p.text(Rect { x, width: firm_w + p.px(2.), ..words }, firm, Style::Body, Align::Start, c.label);
    p.text(Rect { x: x + firm_w, width: soft_w + p.px(2.), ..words }, soft, Style::Body, Align::Start, c.tertiary);
    p.marks.push(Mark::Clip(None));
}

/// The least room the sign of what is not in sight takes, in points: the
/// microphone, which stops it, and the level.
pub const SIGN: f64 = STOPS + 7. * 5. - 2. + 8.;
/// The microphone's part of it, and the most of a name it says; and the least
/// of one that is worth reading.
const STOPS: f64 = 28.;
const NAMED: f64 = 180.;
const READS: f64 = 44.;

/// What the sign of talking says that goes on out of sight.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sign {
    /// What is talked into, by its name.
    pub named: String,
    /// Whether a press on that goes there.
    pub leads: bool,
    /// It lies over what a page shows, not in a room of its own.
    pub floats: bool,
}

/// Draws the sign at the end of `room`: the microphone, a press on which
/// stops, the level, and what is talked into by its name, as much of these as
/// there is room for. What happened stands before it where the room has a line
/// for that, else under it, or over it where it `floats`, within `page`.
pub fn sign(p: &mut Paint<'_, '_>, t: &Theme, room: Rect, page: Rect, sign: Sign) {
    let look = look();
    let c = &t.chrome;
    let mut all: Option<Rect> = None;
    if look.listening || look.finishing {
        // As wide while it listens as after that: nothing of it moves under
        // the pointer as one stops.
        let wide = |words: &str| p.px(Style::Message.wide(words)) + p.px(2.);
        let (stops, few, says, named) = (p.px(STOPS), p.px(7. * 5. - 2.), wide("Transcribing…"), wide(&sign.named).min(p.px(NAMED)));
        let sides = p.px(10. + 10.);
        let (level, name) = if stops + says + sides + named <= room.width {
            (says, named)
        } else {
            let left = room.width - stops - few - sides;
            (few, if left >= named.min(p.px(READS)) { named.min(left) } else { 0 })
        };
        let width = if name > 0 { stops + level + sides + name } else { p.px(SIGN) };
        if width <= room.width {
            let r = Rect { x: room.x + room.width - width, width, ..room };
            let over = look.hover == Some(Hit::There);
            if sign.floats {
                card::small(r, 8., p.scale, t, &mut *p.marks);
            }
            if !sign.floats || over {
                p.fill(r, 8., if over { c.tab } else { c.hover });
            }
            let side = p.px(18.);
            let round = Rect { x: r.x + (stops - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
            let level = Rect { x: r.x + stops, width: level, ..r };
            if look.finishing {
                p.sized(round, Icon::Spinner(step(&look)), 14., c.secondary);
            } else {
                p.fill(round, 9., tint(recording(t, look.hover == Some(Hit::Done)), 0xff));
                p.sized(round, Icon::Mic, 11., [0xff; 3]);
                drawn(Hit::Done, Rect { width: stops, ..r });
            }
            if look.finishing && level.width == says {
                p.text(level, look.ending, Style::Message, Align::Start, c.secondary);
            } else {
                bars(p, &look.bars, level.x, level.width, r.y + r.height / 2, if look.finishing { c.tertiary } else if look.loud { c.status[2] } else { c.secondary });
            }
            if name > 0 {
                let at = Rect { x: level.x + level.width + p.px(10.), width: name, ..r };
                p.text(at, &cut(Style::Message, &sign.named, name, p.scale), Style::Message, Align::Start, if over { c.label } else { c.secondary });
            }
            if sign.leads {
                drawn(Hit::There, if look.finishing { r } else { Rect { x: level.x, width: r.x + r.width - level.x, ..r } });
            }
            all = Some(r);
        }
    }
    if let Some(said) = &look.note {
        let (end, gap) = (all.map_or(room.x + room.width, |r| r.x - p.px(8.)), p.px(8.));
        let lit = look.hover == Some(Hit::Act);
        let one_line = laid(p, end - room.x, said).filter(|note| !sign.floats && note.rows.len() == 1 && !note.below);
        let most = (page.width - p.px(32.)).min(p.px(420.));
        let (note, end, foot) = match one_line {
            Some(note) => {
                let foot = room.y + room.height / 2 + note.height / 2;
                (Some(note), end, foot)
            }
            None => {
                let note = laid(p, most, said);
                let foot = if sign.floats { all.map_or(room.y + room.height, |r| r.y - gap) } else { room.y + room.height + gap + note.as_ref().map_or(0, |note| note.height) };
                (note, room.x + room.width, foot)
            }
        };
        if let Some(note) = note {
            let middle = (end - note.width + note.width / 2).max(page.x + p.px(8.) + note.width / 2);
            note.draw(p, t, middle, foot, lit);
            let at = Rect { x: middle - note.width / 2, y: foot - note.height, width: note.width, height: note.height };
            all = Some(all.map_or(at, |r| around(r, at)));
        }
    }
    SIGN_DRAWN.with(|drawn| *drawn.borrow_mut() = all.map(|r| (r, sign)));
}

/// What holds both.
fn around(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect { x, y, width: (a.x + a.width).max(b.x + b.width) - x, height: (a.y + a.height).max(b.y + b.height) - y }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::DARK;

    const PAGE: Rect = Rect { x: 0, y: 0, width: 1000, height: 700 };

    /// The sign with `width` free at the strip's end: where all of it is, the
    /// words it says and what can be pressed.
    fn drawn_in(width: i32, look: Look, sign_: Sign) -> (Option<Rect>, Vec<String>, Vec<(Hit, Rect)>) {
        super::super::LOOK.with(|l| *l.borrow_mut() = look);
        super::super::hide();
        let mut marks = Vec::new();
        let room = Rect { x: 900 - width, y: 6, width, height: 28 };
        sign(&mut Paint { marks: &mut marks, scale: 1. }, &DARK, room, PAGE, sign_);
        let words = marks.iter().filter_map(|mark| if let Mark::Label { text, .. } = mark { Some(text.to_string()) } else { None }).collect();
        (super::super::sign_at().map(|(r, _)| r), words, super::super::hits())
    }

    fn of(named: &str) -> Sign {
        Sign { named: named.into(), leads: true, floats: false }
    }

    fn listening() -> Look {
        Look { listening: true, bars: vec![0.4; 28], ending: "Transcribing…", ..Look::default() }
    }

    fn finishing() -> Look {
        Look { finishing: true, listening: false, ..listening() }
    }

    /// Whose it is, as much of that as there is room for; its end is the
    /// strip's, and it is as wide while one talks as after that, so that
    /// nothing moves under the pointer that stopped it.
    #[test]
    fn the_sign_says_whose_it_is_and_stays_as_wide_when_one_stops() {
        let long = "Aramanın sonuçları yazarken titriyor ve eski cevap yenisinin üstüne yazılıyor";
        for (width, named, says, state) in [(400, "Flaky test", "Flaky test", true), (400, long, "Aramanın", true), (150, "Flaky test", "Flaky test", false), (150, long, "Aram", false), (90, "Flaky test", "", false)] {
            let (at, words, hits) = drawn_in(width, listening(), of(named));
            let at = at.unwrap();
            assert_eq!(at.x + at.width, 900, "{width}");
            assert!(at.width <= width && words.len() == usize::from(!says.is_empty()) && words.iter().all(|word| word.starts_with(says)), "{width}: {words:?}");
            // The microphone stops it, all after that goes there.
            let [(Hit::Done, stop), (Hit::There, there)] = hits[..] else { panic!("{width}: {hits:?}") };
            assert_eq!((stop.x, stop.x + stop.width, there.x + there.width), (at.x, there.x, 900));
            // Stopped, what goes on is said where it has the room, and there
            // is nothing to stop any more.
            let (after, words, hits) = drawn_in(width, finishing(), of(named));
            assert_eq!((after, hits), (Some(at), vec![(Hit::There, at)]), "{width}");
            assert_eq!(words.iter().any(|word| word == "Transcribing…"), state, "{width}: {words:?}");
        }
        // Its least room, and none in less than that.
        assert_eq!(drawn_in(SIGN as i32, listening(), of(long)).0.map(|r| r.width), Some(SIGN as i32));
        assert_eq!(drawn_in(SIGN as i32 - 1, listening(), of(long)), (None, vec![], vec![]));
        // A field one cannot be led to is named alone.
        let (.., hits) = drawn_in(400, listening(), Sign { leads: false, ..of("Commit message") });
        assert!(matches!(hits[..], [(Hit::Done, _)]), "{hits:?}");
        // What says how it went is never wider than what the sign has for it.
        for ending in ["Transcribing…", "Translating…", "Tidying…", "Finishing…"] {
            assert!(Style::Message.wide(ending) <= Style::Message.wide("Transcribing…"), "{ending}");
        }
    }

    /// What went wrong is told there too, with what helps: on one line in the
    /// strip where it fits, else under it, and over the sign where that lies
    /// over a page.
    #[test]
    fn what_happened_to_what_was_said_out_of_sight_is_told_there() {
        let look = || Look { note: Some(("OpenAI could not hear it: it does not answer.".into(), true, Some("Try Again"))), ..Look::default() };
        let act = |hits: &[(Hit, Rect)]| hits.iter().find(|(hit, _)| *hit == Hit::Act).map(|(_, r)| *r).unwrap();
        let (at, words, hits) = drawn_in(600, look(), of("Flaky test"));
        let at = at.unwrap();
        assert_eq!((words.len(), at.x + at.width, at.y + at.height / 2), (2, 900, 20), "{words:?}");
        assert!(at.contains(f64::from(act(&hits).x), f64::from(act(&hits).y + 4)));
        let (at, ..) = drawn_in(200, look(), of("Flaky test"));
        assert!(at.is_some_and(|at| at.y > 34 && at.x + at.width == 900), "{at:?}");
        let (at, ..) = drawn_in(300, Look { note: look().note, ..listening() }, Sign { floats: true, ..of("Flaky test") });
        assert!(at.is_some_and(|at| at.y + at.height == 34 && at.y < 0 && at.x + at.width == 900), "{at:?}");
    }
}
