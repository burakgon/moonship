//! What opens over the page: the one list a start is chosen from, under its
//! name, and the menu of the folder one goes into, under that. Each has a
//! field on top that writes while it is open; the keys stay in it, and once
//! it is shut with nothing chosen they are where they were. The rows scroll
//! between the field and what is always under them, where there are more
//! than have room.
use super::*;
use crate::app::{
    look::{self as the},
    new_work::{
        Do,
        find::{self, Face, Finder, Row, Within},
        joined,
        world::World,
    },
    page::cut,
    theme::scale as size,
};

/// How wide each is, how far under what opened it, and what is kept inside.
const LIST: f64 = 470.;
const WAY: f64 = 320.;
const UNDER: f64 = 4.;
const PAD: f64 = 6.;
/// The field on top, with where its words begin.
const FIELD: f64 = 38.;
const FIELD_TEXT: f64 = 41.;
/// A row, what a group's name takes over the first of it, and what stands
/// round the line over the foot; a line of what is said in the place of
/// rows. How much of the rows shows at the most, and at the least where the
/// window is low.
const ROW: f64 = 30.;
const GROUP: f64 = 26.;
const RULE: f64 = 13.;
const SAID: f64 = 18.;
const MOST: f64 = 252.;
const LEAST: f64 = 90.;
const MARGIN: f64 = 12.;

/// The menu of the folder's way while it is open: the whole way, to be
/// written, and the row the keys are on, none while they are in the field.
#[derive(Clone, Debug)]
pub(super) struct Way {
    text: TextField,
    was: String,
    at: Option<usize>,
}

/// Where the parts of the one that is open are, in pixels.
pub(super) struct Over {
    pub frame: Rect,
    field: Rect,
    text: Rect,
    /// What scrolls, and how far it can.
    shown: Rect,
    most: i32,
    groups: Vec<(Rect, String)>,
    /// The rows and then those of the foot, each where it stands.
    rows: Vec<(Rect, Row)>,
    /// How many of them scroll.
    scrolls: usize,
    none: Option<(Rect, Vec<String>)>,
    rule: Option<Rect>,
    /// What the empty field asks for, and what is said under the foot.
    hint: String,
    under: Option<(Rect, Vec<String>)>,
}

impl Over {
    fn at(&self, x: f64, y: f64) -> Option<usize> {
        self.rows.iter().enumerate().position(|(n, (r, _))| r.contains(x, y) && (n >= self.scrolls || self.shown.contains(x, y)))
    }
}

impl NewWorkspace {
    /// Whether one of the two is open.
    pub(super) fn over(&self) -> bool {
        self.finder.is_some() || self.way.is_some()
    }

    /// Opens the list. Where a repository was chosen by its address that is
    /// in the field, to be mended; and the address or the name that stands in
    /// a new project's goes along into Clone Repository….
    pub(super) fn open_list(&mut self, within: Within, text: Option<String>) {
        let typed = text.unwrap_or_else(|| match &self.aim.on {
            crate::app::new_work::On::Repository(repo) if self.aim.kind == crate::app::new_work::Kind::Existing => repo.typed.clone(),
            _ => String::new(),
        });
        if !self.over() {
            self.before_over = self.focus;
        }
        self.way = None;
        self.close_options();
        self.composer.menu = None;
        self.list_scrolled = 0.;
        self.finder = Some(Finder::new(within, &typed));
    }

    /// Opens the menu of the folder's way.
    pub(super) fn open_way(&mut self, world: &World<'_>) {
        let Some(there) = world.find(&self.aim.at) else { return };
        let Some(parent) = self.aim.parent(world) else { return };
        let whole = self.aim.slot(world).map_or_else(|| joined(&parent, ""), |(parent, leaf)| joined(&parent, &leaf));
        let was = there.short(&whole);
        if !self.over() {
            self.before_over = self.focus;
        }
        self.finder = None;
        self.close_options();
        self.composer.menu = None;
        self.list_scrolled = 0.;
        self.way = Some(Way { text: TextField::new(was.clone(), true), was, at: None });
    }

    /// Shuts what is open, with the keys where they were before.
    pub(super) fn shut_over(&mut self) {
        if self.over() {
            (self.finder, self.way, self.over_lit) = (None, None, None);
            self.focus = self.before_over;
        }
    }

    /// The field of the one that is open.
    pub(super) fn over_field(&mut self) -> Option<&mut TextField> {
        match (&mut self.finder, &mut self.way) {
            (Some(finder), _) => Some(&mut finder.text),
            (None, Some(way)) => Some(&mut way.text),
            (None, None) => None,
        }
    }

    /// Its rows, those of its foot, and what is said in the place of rows.
    fn over_rows(&self, world: &World<'_>) -> (Vec<Row>, Vec<Row>, Option<String>) {
        if let Some(finder) = &self.finder {
            let rows = finder.rows(&self.aim, world);
            let (foot, nothing) = (finder.foot(&self.aim, world, &rows), finder.nothing(&self.aim, world, &rows));
            return (rows, foot, nothing);
        }
        let (rows, foot) = find::ways(&self.aim, world);
        (rows, foot, None)
    }

    fn over_at(&self) -> Option<usize> {
        self.finder.as_ref().map_or_else(|| self.way.as_ref().and_then(|way| way.at), |finder| finder.at)
    }

    /// The keys are on this row from now, which leads to that.
    fn put_over_at(&mut self, at: Option<(usize, Do)>) {
        let (at, lit) = at.unzip();
        self.over_lit = lit;
        match (&mut self.finder, &mut self.way) {
            (Some(finder), _) => finder.at = at,
            (None, Some(way)) => way.at = at,
            (None, None) => {}
        }
    }

    /// What comes late joins below: the row the keys are on is the same one,
    /// wherever it stands now. Where there was none, the first that came.
    pub(super) fn keep_lit(&mut self, world: &World<'_>) {
        if self.finder.is_none() {
            return;
        }
        let (rows, foot, _) = self.over_rows(world);
        let lit = self.over_lit.as_ref().and_then(|lit| rows.iter().chain(&foot).position(|row| row.does == *lit && !row.off));
        let first = || rows.iter().position(|row| !row.off);
        let at = lit.or_else(first).and_then(|at| Some((at, rows.iter().chain(&foot).nth(at)?.does.clone())));
        self.put_over_at(at);
    }

    /// One goes on after what the list was opened with, as a letter typed on
    /// the name.
    pub(super) fn at_end_of_list(&mut self) {
        if let Some(finder) = &mut self.finder {
            finder.text = TextField::new(std::mem::take(&mut finder.text.value), false);
        }
    }

    pub(super) fn lay_over(&self, world: &World<'_>, lead: &super::lead::Lead, area: Rect, scale: f64) -> Option<Over> {
        if !self.over() {
            return None;
        }
        let px = |n: f64| (n * scale).round() as i32;
        let (rows, foot, nothing) = self.over_rows(world);
        let (under, wide) = if self.finder.is_some() { (lead.name, LIST) } else { (lead.way.as_ref().map_or(lead.name, |(r, _)| *r), WAY) };
        let width = px(wide).min(area.width - 2 * px(MARGIN)).max(px(120.));
        let x = under.x.min(area.x + area.width - px(MARGIN) - width).max(area.x + px(MARGIN));
        let inner = width - 2 * px(PAD);
        let none = nothing.map(|says| super::card::wrapped(Style::Message, &says, inner - px(20.), scale));
        // How high the rows are, whole.
        let mut whole = 0;
        let mut last = "";
        for row in &rows {
            if !row.group.is_empty() && row.group != last {
                whole += px(GROUP);
            }
            last = &row.group;
            whole += px(ROW);
        }
        if let Some(lines) = &none {
            whole += px(SAID) * lines.len() as i32 + px(12.);
        }
        let hint = self.finder.as_ref().map(|finder| finder.hint(&self.aim, world)).unwrap_or_default();
        let stays = self.finder.as_ref().and_then(|_| Finder::stays(&self.aim, world)).map(|says| super::card::wrapped(Style::Message, &says, inner - px(20.), scale));
        let stays_high = stays.as_ref().map_or(0, |lines| px(SAID) * lines.len() as i32 + px(12.));
        let rest = px(FIELD) + px(1.).max(1) + 2 * px(PAD) + stays_high + if foot.is_empty() { 0 } else { px(RULE) + px(ROW) * foot.len() as i32 };
        let bottom = area.y + area.height - px(MARGIN);
        let most = px(MOST).min(whole);
        // Low, the rows give way first, and then it goes up over what opened
        // it.
        let room = (bottom - (under.y + under.height + px(UNDER)) - rest).max(px(LEAST)).min(most);
        let high = rest + room;
        let y = (under.y + under.height + px(UNDER)).min(bottom - high).max(area.y + px(MARGIN));
        let frame = Rect { x, y, width, height: high };
        let field = Rect { height: px(FIELD), ..frame };
        let text = Rect { x: field.x + px(FIELD_TEXT), width: field.width - px(FIELD_TEXT + 12.), ..field };
        let shown = Rect { x: x + px(PAD), y: field.y + field.height + px(1.).max(1) + px(PAD), width: inner, height: room };
        let further = whole - room;
        let mut at = shown.y - crate::between(px(self.list_scrolled), 0, further.max(0));
        let (mut groups, mut placed) = (Vec::new(), Vec::new());
        let mut last = String::new();
        let scrolls = rows.len();
        for row in rows {
            if !row.group.is_empty() && row.group != last {
                groups.push((Rect { y: at, height: px(GROUP), ..shown }, row.group.clone()));
                at += px(GROUP);
            }
            last.clone_from(&row.group);
            placed.push((Rect { y: at, height: px(ROW), ..shown }, row));
            at += px(ROW);
        }
        let none = none.map(|lines| (Rect { y: at + px(6.), height: px(SAID) * lines.len() as i32, x: shown.x + px(10.), width: shown.width - px(20.) }, lines));
        let mut y = shown.y + shown.height;
        let rule = (!foot.is_empty()).then(|| {
            let r = Rect { x: shown.x + px(4.), y: y + px(RULE / 2.), width: shown.width - px(8.), height: px(1.).max(1) };
            y += px(RULE);
            r
        });
        for row in foot {
            placed.push((Rect { y, height: px(ROW), ..shown }, row));
            y += px(ROW);
        }
        let under = stays.map(|lines| (Rect { x: shown.x + px(10.), y: y + px(6.), width: shown.width - px(20.), height: px(SAID) * lines.len() as i32 }, lines));
        Some(Over { frame, field, text, shown, most: further.max(0), groups, rows: placed, scrolls, none, rule, hint, under })
    }

    /// The one that is open has all that is pressed and typed; a press
    /// beside it only shuts it. What is chosen in it comes back.
    pub(super) fn over_input(&mut self, view: View, event: &Event, world: &World<'_>, over: &Over, scale: f64) -> Option<Do> {
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => return self.over_key(view, key, world, over, scale),
            Event::Text(words) | Event::Paste(words) => {
                let pasted = matches!(event, Event::Paste(_));
                let line = words.replace(['\r', '\n'], " ");
                if let Some(field) = self.over_field() {
                    field.clear_composing();
                    if field.insert(if pasted { line.trim() } else { &line }, pasted) {
                        self.over_typed(world);
                    }
                }
            }
            Event::Marked { text, selected } => {
                if let Some(field) = self.over_field() {
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
            }
            Event::Copy => {
                if let Some(words) = self.over_field().and_then(|field| field.selected_text().map(str::to_owned)) {
                    let _ = view.set_pasteboard_text(&words);
                }
            }
            Event::Scroll(scroll) if over.shown.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy } else { scroll.dy * 16. };
                self.list_scrolled = crate::between(self.list_scrolled - by, 0., f64::from(over.most) / scale);
            }
            Event::Mouse(mouse) => {
                let text = over.text;
                let within = over.frame.contains(mouse.x, mouse.y);
                if let Some(field) = self.over_field() {
                    match mouse.kind {
                        MouseKind::Down if mouse.button == 0 && over.field.contains(mouse.x, mouse.y) => {
                            field.locate_in(Style::Body, mouse.x, text, scale, mouse.modifiers & modifiers::SHIFT != 0, mouse.clicks);
                            field.dragging = true;
                            return None;
                        }
                        MouseKind::Dragged if field.dragging => {
                            field.locate_in(Style::Body, mouse.x, text, scale, true, 1);
                            return None;
                        }
                        MouseKind::Up => field.dragging = false,
                        _ => {}
                    }
                }
                let at = over.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(if over.field.contains(mouse.x, mouse.y) { Pointer::Text } else if at.is_some() { Pointer::Link } else { Pointer::Arrow });
                        self.hover = None;
                        if let Some(at) = at && let Some((_, row)) = over.rows.get(at) && !row.off {
                            self.put_over_at(Some((at, row.does.clone())));
                        }
                    }
                    MouseKind::Down if !within => {
                        self.shut_over();
                        self.held = None;
                    }
                    MouseKind::Up if let Some(at) = at && let Some((_, row)) = over.rows.get(at) && !row.off => return Some(row.does.clone()),
                    _ => {}
                }
            }
            _ => {}
        }
        None
    }

    fn over_key(&mut self, view: View, key: &Key, world: &World<'_>, over: &Over, scale: f64) -> Option<Do> {
        let composing = key.composing || self.over_field().is_some_and(|field| !field.composing.is_empty());
        if !composing {
            match key.code {
                0x35 => {
                    if !key.repeat {
                        self.step_back(world);
                    }
                    return None;
                }
                0x24 | 0x4c => return if key.repeat { None } else { self.over_return(world, over) },
                // The keys stay in it.
                0x30 => return None,
                0x7d | 0x7e => {
                    self.walk_over(over, key.code == 0x7d, scale);
                    return None;
                }
                _ => {}
            }
        }
        let field = self.over_field()?;
        let before = field.value.clone();
        field.edit_key(view, key);
        if field.value != before {
            self.over_typed(world);
        }
        None
    }

    /// Esc: from repositories alone or the computers back to all there is,
    /// and from there it is shut.
    fn step_back(&mut self, world: &World<'_>) {
        match &mut self.finder {
            Some(finder) if finder.within != Within::All => {
                *finder = Finder::new(Within::All, "");
                self.list_scrolled = 0.;
                self.over_typed(world);
            }
            _ => self.shut_over(),
        }
    }

    /// Return: the row the keys are on, or the way as it was written. With
    /// nothing found no row is lit, and nothing is made by it.
    fn over_return(&mut self, world: &World<'_>, over: &Over) -> Option<Do> {
        if let Some((_, row)) = self.over_at().and_then(|at| over.rows.get(at)) {
            return (!row.off).then(|| row.does.clone());
        }
        let way = self.way.as_ref()?;
        let (written, same) = (way.text.value.clone(), way.text.value == way.was);
        if same || self.aim.put_at(world, &written) {
            self.shut_over();
            self.focus = Part::Words;
        }
        None
    }

    /// Something else is written in it: the first row there is has the keys.
    pub(super) fn over_typed(&mut self, world: &World<'_>) {
        self.list_scrolled = 0.;
        if let Some(way) = &mut self.way {
            way.at = None;
            return;
        }
        let rows = self.over_rows(world).0;
        let first = rows.iter().enumerate().find(|(_, row)| !row.off).map(|(at, row)| (at, row.does.clone()));
        self.put_over_at(first);
    }

    /// The arrows go through the rows and then through the foot.
    fn walk_over(&mut self, over: &Over, down: bool, scale: f64) {
        let can: Vec<usize> = over.rows.iter().enumerate().filter(|(_, (_, row))| !row.off).map(|(n, _)| n).collect();
        let Some(last) = can.len().checked_sub(1) else { return };
        let at = self.over_at().and_then(|at| can.iter().position(|n| *n == at));
        let next = match (at, down) {
            (None, true) => 0,
            (None, false) => last,
            (Some(at), true) => if at == last { 0 } else { at + 1 },
            (Some(at), false) => if at == 0 { last } else { at - 1 },
        };
        self.put_over_at(Some((can[next], over.rows[can[next]].1.does.clone())));
        // One out of sight comes into it, with its group's name over it.
        if can[next] < over.scrolls {
            let (r, _) = &over.rows[can[next]];
            let named = over.groups.iter().any(|(group, _)| group.y + group.height == r.y);
            let top = r.y - if named { over.groups[0].0.height } else { 0 };
            let by = if top < over.shown.y { top - over.shown.y } else { (r.y + r.height - over.shown.y - over.shown.height).max(0) };
            self.list_scrolled = crate::between(self.list_scrolled + f64::from(by) / scale, 0., f64::from(over.most) / scale);
        }
    }

    pub(super) fn draw_over(&self, p: &mut Paint<'_, '_>, theme: &Theme, over: &Over, keys: bool) -> Option<Rect> {
        let c = &theme.chrome;
        the::float(p, over.frame, the::Float::Popover, theme);
        let icon = if self.finder.is_some() { Icon::Search } else { Icon::Folder };
        p.sized(Rect { x: over.field.x + p.px(16.), width: p.px(15.), ..over.field }, icon, 15., c.secondary);
        let field = match (&self.finder, &self.way) {
            (Some(finder), _) => &finder.text,
            (None, Some(way)) => &way.text,
            (None, None) => return None,
        };
        let caret = field.paint_in(Style::Body, p, theme, over.text, keys, &cut(Style::Body, &over.hint, over.text.width, p.scale));
        p.fill(Rect { y: over.field.y + over.field.height, height: p.px(1.).max(1), ..over.field }, 0., c.rule);
        let clip = p.clip();
        p.marks.push(Mark::Clip(Some(clip.map_or(over.shown, |clip| over.shown.within(clip)))));
        for (r, words) in &over.groups {
            let r = Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), y: r.y + p.px(3.), ..*r };
            p.text(r, &cut(Style::Message, words, r.width, p.scale), Style::Message, Align::Start, c.tertiary);
        }
        for (n, (r, row)) in over.rows.iter().enumerate().take(over.scrolls) {
            self.draw_over_row(p, theme, *r, row, self.over_at() == Some(n));
        }
        let says = |p: &mut Paint<'_, '_>, said: &Option<(Rect, Vec<String>)>| {
            let Some((r, lines)) = said else { return };
            let high = r.height / lines.len().max(1) as i32;
            for (n, line) in lines.iter().enumerate() {
                p.text(Rect { y: r.y + high * n as i32, height: high, ..*r }, line, Style::Message, Align::Start, c.secondary);
            }
        };
        says(p, &over.none);
        p.marks.push(Mark::Clip(clip));
        says(p, &over.under);
        if let Some(rule) = over.rule {
            p.fill(rule, 0., c.rule);
        }
        for (n, (r, row)) in over.rows.iter().enumerate().skip(over.scrolls) {
            self.draw_over_row(p, theme, *r, row, self.over_at() == Some(n));
        }
        caret.filter(|_| keys)
    }

    fn draw_over_row(&self, p: &mut Paint<'_, '_>, theme: &Theme, r: Rect, row: &Row, lit: bool) {
        let c = &theme.chrome;
        if lit && !row.off {
            p.fill(r, size::CONTROL, theme.over());
        }
        let ink = if row.off { c.tertiary } else { c.label };
        let sign = Rect { x: r.x + p.px(10.), y: r.y + (r.height - p.px(18.)) / 2, width: p.px(18.), height: p.px(18.) };
        match &row.face {
            Face::Tile(letters, hue) => {
                let (letter, under) = theme.hue(*hue);
                p.fill(sign, 5., under);
                p.text(sign, letters, Style::Chip, Align::Center, letter);
            }
            Face::Icon(icon) => p.sized(sign, *icon, 15., c.secondary),
        }
        let wide = |p: &Paint<'_, '_>, style: Style, words: &str| p.px(style.wide(words)) + 1;
        let mut x = sign.x + sign.width + p.px(9.);
        let mut end = r.x + r.width - p.px(10.);
        if row.tick {
            p.sized(Rect { x: end - p.px(14.), width: p.px(14.), ..r }, Icon::Check, 14., the::link_ink(theme));
            end -= p.px(14. + 6.);
        }
        if !row.end.is_empty() {
            let words = the::fit_path(&row.end, Style::Message, (end - x) / 2, p.scale);
            let width = wide(p, Style::Message, &words);
            p.text(Rect { x: end - width, width, ..r }, &words, Style::Message, Align::End, c.tertiary);
            end -= width + p.px(10.);
        }
        // Whose it is and the computer stay as long as the name has half of
        // what is left.
        let computer = if row.computer.is_empty() { 0 } else { p.px(9. + 12. + 5.) + wide(p, Style::Message, &visible(&row.computer)) };
        let room = (end - x - computer).max((end - x) / 2);
        let owner = cut(Style::Cell, &row.owner, room / 2, p.scale);
        if !owner.is_empty() {
            let width = wide(p, Style::Cell, &owner);
            p.text(Rect { x, width, ..r }, &owner, Style::Cell, Align::Start, c.tertiary);
            x += width - 1;
        }
        let name = cut(Style::Cell, &visible(&row.name), room - if owner.is_empty() { 0 } else { wide(p, Style::Cell, &owner) }, p.scale);
        let width = wide(p, Style::Cell, &name);
        p.text(Rect { x, width, ..r }, &name, Style::Cell, Align::Start, ink);
        x += width + p.px(9.);
        if computer > 0 && end - x > p.px(30.) {
            p.sized(Rect { x, width: p.px(12.), ..r }, Icon::Monitor, 12., c.secondary);
            x += p.px(12. + 5.);
            p.text(Rect { x, width: end - x, ..r }, &cut(Style::Message, &visible(&row.computer), end - x, p.scale), Style::Message, Align::Start, c.secondary);
        }
    }

    pub(super) fn describe_over(&self, out: &mut String, over: &Over) {
        let what = if self.finder.is_some() { "list" } else { "way" };
        let _ = writeln!(out, "new-{what} page {}", over.frame);
        let field = match (&self.finder, &self.way) {
            (Some(finder), _) => &finder.text,
            (None, Some(way)) => &way.text,
            (None, None) => return,
        };
        let _ = writeln!(out, "new-{what}-field field {} focus{} text {} | {}", over.field, field.describe(), visible(&field.value), over.hint);
        for (r, words) in &over.groups {
            let _ = writeln!(out, "new-{what}-group page {r} {words}");
        }
        for (n, (r, row)) in over.rows.iter().enumerate() {
            let states = [(self.over_at() == Some(n), " lit"), (row.tick, " chosen"), (row.off, " off")].iter().filter(|(on, _)| *on).map(|(_, word)| *word).collect::<String>();
            let more = [&row.computer, &row.end].into_iter().filter(|word| !word.is_empty()).map(|word| format!(" | {word}")).collect::<String>();
            let _ = writeln!(out, "new-{what}-row {n} {r}{states} {}{}{more}", row.owner, visible(&row.name));
        }
        if let Some((r, lines)) = &over.none {
            let _ = writeln!(out, "new-{what}-none page {r} {}", lines.join(" "));
        }
        if let Some((r, lines)) = &over.under {
            let _ = writeln!(out, "new-{what}-under page {r} {}", lines.join(" "));
        }
    }
}
