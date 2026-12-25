//! The phones on the page of Computers and Phones, a row each under the
//! computers: what each is and what it is called, whether it is here now or
//! when it last was, and at the row's end its name and its leaving. The row
//! itself leads to the phone on the map.
use super::{
    GROUP, ROW, Spot,
    map::{self, seam},
    visible, wrap,
};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    look::{self, Kind, State},
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};
use crate::network::picture::{Device, Id, Picture, Stands};
use std::fmt::Write as _;

/// The narrowest column whose rows have their two buttons: in a narrower one
/// the row is for the name, and leads to the map, which has them too.
const BUTTONS: f64 = 460.;

/// Where the phones are, scrolled with the computers.
#[derive(Default)]
pub struct Block {
    pub caption: Rect,
    /// A phone's row, and its buttons where it has them.
    rows: Vec<(Id, Rect)>,
    lines: Vec<(String, Rect)>,
    wrong: bool,
    pub frame: Rect,
}

/// How a phone stands, on its row; and whether that is something a person has
/// to see to.
fn says(device: &Device, picture: &Picture) -> (String, bool) {
    if !device.why.is_empty() {
        return (device.why.clone(), true);
    }
    let now = map::now();
    let quiet = device.quiet(now, crate::sys::utc_offset(now));
    let mut says = match (device.stands, quiet.as_str()) {
        (Stands::Seen(_), "Today" | "Yesterday") => format!("Last seen {}", quiet.to_lowercase()),
        (Stands::Seen(_), _) => format!("Last seen {quiet}"),
        _ => quiet,
    };
    if !device.system.is_empty() {
        let _ = write!(says, " · {}", device.system);
    }
    // It has this computer alone, whatever a person wants.
    if device.older && picture.computers().count() > 1 {
        says.push_str(" · Update Moonship on it to give it your other computers");
    }
    (says, false)
}

impl Block {
    /// Lays the phones out in a column that begins at `y`, and tells what of
    /// them can be pressed. `read`: what there is of them is known.
    pub fn lay_out(picture: &Picture, read: bool, (x, y, column): (i32, i32, i32), scale: f64, spots: &mut Vec<(Spot, Rect)>) -> Self {
        let px = |points: f64| (points * scale).round() as i32;
        let mut block = Block { caption: Rect { x: x + px(2.), y, width: column - px(4.), height: px(GROUP) }, ..Block::default() };
        let top = y + px(GROUP + 7.);
        let mut y = top;
        for phone in picture.phones() {
            let r = Rect { x, y, width: column, height: px(ROW) };
            spots.push((Spot::Held(phone.id.clone()), r));
            if f64::from(column) / scale >= BUTTONS {
                let mut end = x + column - px(12.);
                // One that cannot be read can only be taken away.
                let named = (!phone.garbled()).then(|| (Spot::Rename(phone.id.clone()), "Rename…"));
                for (spot, words) in std::iter::once((Spot::Remove(phone.id.clone()), "Remove…")).chain(named) {
                    let width = look::button_wide(words, false, scale);
                    spots.push((spot, Rect { x: end - width, y: r.y + (r.height - px(28.)) / 2, width, height: px(28.) }));
                    end -= width + px(8.);
                }
            }
            block.rows.push((phone.id.clone(), r));
            y += px(ROW);
        }
        // Those that could not be read are never taken for none.
        let (said, wrong) = match &picture.unread {
            Some(why) if picture.phones_unread() => (why.as_str(), true),
            _ if block.rows.is_empty() && read => ("No phone is connected yet. Connect a Phone… shows a code for it to scan.", false),
            _ => ("", false),
        };
        block.wrong = wrong;
        if block.rows.is_empty() || wrong {
            y += px(12.);
            for line in wrap(said, Style::Message, f64::from(column - px(28.)) / scale) {
                block.lines.push((line, Rect { x: x + px(14.), y, width: column - px(28.), height: px(17.) }));
                y += px(17.);
            }
            y += px(12.);
        }
        block.frame = Rect { x, y: top, width: column, height: y - top };
        block
    }

    /// Draws the rows in their box, those in sight of `list`.
    pub fn draw(&self, p: &mut Paint<'_, '_>, picture: &Picture, spots: &[(Spot, Rect)], list: Rect, lit: &dyn Fn(&Spot) -> State, theme: &Theme) {
        let c = &theme.chrome;
        p.text(self.caption, "Phones", Style::Heading, Align::Start, c.label);
        look::group(p, self.frame, theme);
        for (said, r) in &self.lines {
            p.text(*r, said, Style::Message, Align::Start, if self.wrong { theme.danger() } else { c.secondary });
        }
        let place = |spot: &Spot| spots.iter().find(|(one, _)| one == spot).map(|(_, r)| *r);
        for (at, (id, r)) in self.rows.iter().enumerate() {
            let Some(phone) = picture.device(id).filter(|_| r.y + r.height >= list.y && r.y <= list.y + list.height) else { continue };
            super::row_ground(p, *r, at == 0, lit(&Spot::Held(id.clone())), theme);
            let x = super::Computers::tile(p, *r, map::sign(phone.kind), theme);
            let buttons = [(Spot::Rename(id.clone()), "Rename…"), (Spot::Remove(id.clone()), "Remove…")];
            let end = buttons.iter().filter_map(|(spot, _)| place(spot)).map(|b| b.x).min().unwrap_or(r.x + r.width) - p.px(12.);
            p.text(Rect { x, y: r.y + p.px(10.), width: end - x, height: p.px(17.) }, &visible(&phone.name), Style::Name, Align::Start, c.label);
            let line = Rect { x, y: r.y + p.px(30.), width: end - x, height: p.px(15.) };
            // As a computer that answers has it.
            let here = phone.stands == Stands::Present;
            let words = if here { Rect { x: x + p.px(13.), width: line.width - p.px(13.), ..line } } else { line };
            if here {
                let side = p.px(7.);
                p.fill(Rect { x, y: line.y + (line.height - side) / 2, width: side, height: side }, 3.5, tint(c.status[3], 255));
            }
            let (said, wrong) = says(phone, picture);
            p.text(words, &said, Style::Message, Align::Start, if wrong { theme.status_label("error") } else { c.secondary });
            for (spot, words) in &buttons {
                if let Some(b) = place(spot) {
                    look::button(p, b, words, None, Kind::Plain, lit(spot), theme);
                }
            }
        }
    }

    /// The rows as the window's tests read them.
    pub fn describe(&self, picture: &Picture, spots: &[(Spot, Rect)], focus: &dyn Fn(&Spot) -> &'static str) -> String {
        let mut text = format!("computers-phones {} Phones\n", self.caption);
        for (said, r) in &self.lines {
            let _ = writeln!(text, "computers-phones-says {r}{} {said}", if self.wrong { " wrong" } else { "" });
        }
        for (id, r) in &self.rows {
            let Some(phone) = picture.device(id) else { continue };
            let _ = writeln!(text, "computers-held {} {r}{} | {} | {}", seam(id), focus(&Spot::Held(id.clone())), visible(&phone.name), says(phone, picture).0);
            for (spot, word) in [(Spot::Rename(id.clone()), "rename"), (Spot::Remove(id.clone()), "remove")] {
                if let Some((_, b)) = spots.iter().find(|(one, _)| *one == spot) {
                    let _ = writeln!(text, "computers-held-{word} {} {b}{} | {}", seam(id), focus(&spot), visible(&phone.name));
                }
            }
        }
        text
    }
}
