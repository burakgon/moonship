//! How talking looks: the microphone beside a field's Send, the strip
//! that stands in the field's line of controls while it listens (Cancel,
//! the microphone's level as bars, how long, and Stop), the word about
//! what happened above the field, and over a Terminal a strip of its own
//! with the words as they come.

use super::{Hit, Look, drawn, look};
use crate::app::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgba, Theme},
};
use std::time::Duration;

/// The microphone's button, and the gap before Send, in points.
const MIC: f64 = 32.;
const GAP: f64 = 6.;

/// How much of a field's line the microphone takes, in points, with who
/// hears beside it: none where there is no talking.
pub fn room() -> f64 {
    let look = look();
    if !look.offered {
        return 0.;
    }
    MIC + GAP + who_wide(&look)
}

/// Who hears, as the field names it beside its microphone; and its width,
/// in points, with its chevron and the gap after it.
fn who_wide(look: &Look) -> f64 {
    if look.who.is_empty() { 0. } else { Style::Message.wide(&look.who) + 2. + 4. + 14. + 4. }
}

/// Whether talking's strip covers a field's line of controls: while it
/// listens into that field.
pub fn covers(here: bool) -> bool {
    let look = look();
    here && look.offered && (look.listening || look.finishing)
}

/// Whether talking says a word above the field it listens into.
pub fn noted(here: bool) -> bool {
    here && look().note.is_some()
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

/// Listening: the microphone, white in a round of the recording's red,
/// which a press stops. Not a square: that is an agent's Stop, beside it.
fn stop(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, lit: bool) {
    let red = t.chrome.status[4];
    let ink = if lit { std::array::from_fn(|i| red[i].saturating_add((0xff - red[i]) / 8)) } else { red };
    p.fill(r, f64::from(r.height) / p.scale / 2., tint(ink, 0xff));
    p.sized(r, Icon::Mic, 16., [0xff; 3]);
}

/// The word about what happened: a small card of its own, its middle at
/// `middle` and its foot at `foot`, at most `most` wide; the microphone,
/// the words and the button of what it offers.
fn note(p: &mut Paint<'_, '_>, t: &Theme, middle: i32, foot: i32, most: i32, (text, warn, act): &(String, bool, Option<&'static str>), lit: bool) {
    let c = &t.chrome;
    let (pad, icon, gap) = (p.px(14.), p.px(14.), p.px(8.));
    let text_w = p.px(Style::Message.wide(text)) + p.px(2.);
    let act_w = act.map_or(0, |a| p.px(Style::Message.wide(a)) + p.px(2.));
    let act_gap = if act.is_some() { p.px(14.) } else { 0 };
    let width = (pad + icon + gap + text_w + act_gap + act_w + pad).min(most);
    if width < p.px(120.) {
        return;
    }
    let r = Rect { x: middle - width / 2, y: foot - p.px(34.), width, height: p.px(34.) };
    card::small(r, 17., p.scale, t, &mut *p.marks);
    p.sized(Rect { x: r.x + pad, width: icon, ..r }, Icon::Mic, 13., if *warn { c.status[2] } else { c.secondary });
    let words = Rect { x: r.x + pad + icon + gap, width: (r.width - 2 * pad - icon - gap - act_gap - act_w).max(0), ..r };
    p.text(words, text, Style::Message, Align::Start, if *warn { c.label } else { c.secondary });
    if let Some(act) = act {
        let b = Rect { x: words.x + words.width + act_gap, width: act_w, ..r };
        p.text(b, act, Style::Message, Align::Start, if lit { c.label } else { t.accent() });
        drawn(Hit::Act, Rect { x: b.x - p.px(6.), width: b.width + p.px(12.), ..r });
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
        let says = if look.finishing && look.after {
            "Transcribing…".to_owned()
        } else if look.finishing {
            "Finishing…".to_owned()
        } else if look.loud {
            "Too loud".to_owned()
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
            let step = (look.elapsed.as_millis() / crate::app::icons::STEP.as_millis().max(1) % u128::from(crate::app::icons::TURN)) as u8;
            p.sized(mic, Icon::Spinner(step), 16., c.secondary);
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
        // Who hears, named beside it: a press chooses another.
        let wide = p.px(who_wide(&look));
        if wide > 0 {
            let who = Rect { x: mic.x - wide, width: wide - p.px(4.), ..mic };
            let lit = look.hover == Some(Hit::Who);
            if lit {
                p.fill(Rect { y: who.y + p.px(4.), height: who.height - p.px(8.), ..who }, 6., tint(c.label, 0x10));
            }
            let words = Rect { x: who.x + p.px(4.), width: who.width - p.px(18.), ..who };
            p.text(words, &look.who, Style::Message, Align::Start, if lit { c.secondary } else { c.tertiary });
            p.sized(Rect { x: who.x + who.width - p.px(14.), width: p.px(12.), ..who }, Icon::Down, 9., c.tertiary);
            drawn(Hit::Who, who);
        }
    }
    drawn(Hit::Mic, mic);
    if here && let Some(said) = &look.note {
        // Over whatever stands there: the feed's last line.
        note(p, t, card.x + card.width / 2, top - p.px(10.), card.width - p.px(32.), said, look.hover == Some(Hit::Act));
    }
    mic.x - p.px(who_wide(&look))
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
            let (foot, most) = (pane.y + pane.height - p.px(16.), pane.width - p.px(32.));
            note(&mut p, t, pane.x + pane.width / 2, foot, most, said, look.hover == Some(Hit::Act));
        }
        return;
    };
    let width = pane.width.min(p.px(640.)) - p.px(32.);
    if width < p.px(200.) {
        return;
    }
    let h = p.px(44.);
    let r = Rect { x: pane.x + (pane.width - width) / 2, y: pane.y + pane.height - h - p.px(14.), width, height: h };
    card::small(r, 14., scale, t, &mut *p.marks);
    let inner = Rect { x: r.x + p.px(8.), y: r.y + p.px(6.), width: r.width - p.px(16.), height: r.height - p.px(12.) };
    let cancel = Rect { x: inner.x, width: p.px(32.), ..inner };
    button(&mut p, t, cancel, Icon::Close, look.hover == Some(Hit::Cancel));
    drawn(Hit::Cancel, cancel);
    let done = Rect { x: inner.x + inner.width - p.px(32.), width: p.px(32.), ..inner };
    if look.finishing {
        let step = (look.elapsed.as_millis() / crate::app::icons::STEP.as_millis().max(1) % u128::from(crate::app::icons::TURN)) as u8;
        p.sized(done, Icon::Spinner(step), 16., c.secondary);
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
            (true, true) => "Transcribing…",
            (true, false) => "Finishing…",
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
