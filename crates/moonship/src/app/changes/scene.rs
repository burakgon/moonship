//! Where everything of the page goes. One pass draws it, tells where a
//! press lands and says it in words, so that the three never differ.
use super::{
    Action, Changes, Kind, Relaxed, SHAPE, Spot, review,
    diff::{Diff, Row},
    find::Hit,
    gaps::Who,
    page::{Load, Piece, Section},
    pictures::{self, Side},
    rows::{Band, Room},
    visible,
};
use crate::app::{
    card::{self, Paint, tint},
    page as shared,
    files::syntax,
    glyphs::Style,
    icons::Icon,
    look::{self, Kind as Look, State},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::measure,
    theme::Theme,
};
use std::fmt::Write as _;

/// Sizes, in points, as the drawing has them: the head and the row of
/// find are the shared ones (`app::page`).
pub(super) const LINE: f64 = 20.;
/// From this width on there is room for two columns, and for the list of
/// files beside the page.
const WIDE: f64 = 680.;
const LISTED: f64 = 760.;
pub(super) const LIST: f64 = 236.;
/// The page's files stand this far in from its sides.
const INSET: f64 = 10.;
const SIGN: f64 = 16.;
const CORNER: f64 = 7.;

pub(super) fn bottom(r: Rect) -> i32 {
    r.y + r.height
}

pub(super) fn end(r: Rect) -> i32 {
    r.x + r.width
}

#[derive(Clone, Copy)]
pub(super) struct Geometry {
    pub area: Rect,
    /// The head; none in a pull request's Files, whose page has its own.
    pub bar: Rect,
    /// A notice under the head: the notes kept here could not be read.
    pub notice: Option<Rect>,
    /// The row of find under it, while find is open.
    pub find: Option<Rect>,
    /// The list of files at the left, where it is shown.
    pub list: Option<Rect>,
    /// Where the files are, one under the other.
    pub code: Rect,
    pub scale: f64,
    /// From the left of a column: where its line numbers end.
    pub number: i32,
    pub room: Room,
    /// How wide a cell of code is, in pixels.
    pub cell: f64,
}

impl Geometry {
    pub fn px(&self, points: f64) -> i32 {
        (points * self.scale).round() as i32
    }

    /// How many points of the page are in sight.
    pub fn page(&self) -> f64 {
        f64::from(self.code.height) / self.scale
    }

    /// A file's card, left to right.
    pub fn card(&self) -> Rect {
        Rect { x: self.code.x + self.px(INSET), width: self.code.width - 2 * self.px(INSET) - self.px(6.), ..self.code }
    }

    /// Where a piece of the page is on the screen.
    pub fn place(&self, top: f64, y: f64, height: f64) -> Rect {
        let card = self.card();
        Rect { x: card.x, width: card.width, y: self.code.y + ((y - top) * self.scale).round() as i32, height: (height * self.scale).round() as i32 }
    }
}

#[derive(Default)]
pub(super) struct Scene {
    pub hits: Vec<(Action, Rect)>,
    pub marks: Vec<Mark<'static>>,
    /// Everything in words, when they are asked for.
    pub words: Option<String>,
    pub caret: Option<Rect>,
    /// Where each gap was drawn: the file, which of its gaps, and where.
    pub gaps: Vec<(usize, usize, Rect)>,
}

impl Scene {
    pub fn at(&self, x: f64, y: f64) -> Option<Action> {
        self.hits.iter().rev().find(|(_, rect)| rect.contains(x, y)).map(|&(action, _)| action)
    }

    pub fn rect_of(&self, action: Action) -> Option<Rect> {
        self.hits.iter().find(|(other, _)| *other == action).map(|&(_, rect)| rect)
    }
}

pub(super) struct Canvas<'a> {
    pub p: Paint<'a, 'static>,
    pub theme: &'a Theme,
    hits: &'a mut Vec<(Action, Rect)>,
    pub words: &'a mut Option<String>,
    hover: Option<Action>,
    pressed: Option<Action>,
    /// What a press can reach: the files' part, while they are drawn.
    pub clip: Option<Rect>,
}

impl Canvas<'_> {
    pub fn px(&self, points: f64) -> i32 {
        self.p.px(points)
    }

    pub fn hover(&self) -> Option<Action> {
        self.hover
    }

    pub fn hover_is(&self, action: Action) -> bool {
        self.hover == Some(action)
    }

    pub fn wide(&self, style: Style, text: &str) -> i32 {
        (style.wide(text) * self.p.scale).ceil() as i32 + 1
    }

    pub fn hit(&mut self, action: Action, rect: Rect) {
        let rect = match self.clip {
            Some(clip) => {
                let (x, y) = (rect.x.max(clip.x), rect.y.max(clip.y));
                Rect { x, y, width: end(rect).min(end(clip)) - x, height: bottom(rect).min(bottom(clip)) - y }
            }
            None => rect,
        };
        if rect.width > 0 && rect.height > 0 {
            self.hits.push((action, rect));
        }
    }

    pub fn say(&mut self, what: std::fmt::Arguments<'_>, rect: Rect, words: &str) {
        if let Some(out) = self.words {
            let _ = writeln!(out, "{what} {rect} {words}");
        }
    }

    fn state(&self, action: Action) -> State {
        State { hover: self.hover == Some(action), pressed: self.pressed == Some(action), off: false, focus: false }
    }

    /// A button with words, and its key in a cap after them.
    #[allow(clippy::too_many_arguments)]
    fn button(&mut self, action: Action, what: &str, rect: Rect, label: &str, icon: Option<Icon>, key: Option<&str>, kind: Look) {
        let state = self.state(action);
        match key {
            None => look::button(&mut self.p, rect, label, icon, kind, state, self.theme),
            Some(key) => {
                look::button(&mut self.p, rect, "", None, kind, state, self.theme);
                let c = &self.theme.chrome;
                let caps = look::caps_wide(&[key], look::Cap::Small, self.p.scale);
                let words = self.wide(Style::Quiet, label);
                let icon_w = if icon.is_some() { self.px(18.) } else { 0 };
                let x = rect.x + (rect.width - icon_w - words - self.px(6.) - caps) / 2;
                if let Some(icon) = icon {
                    self.p.sized(Rect { x, width: self.px(14.), ..rect }, icon, 13., c.secondary);
                }
                self.p.text(Rect { x: x + icon_w, width: words, ..rect }, label, Style::Quiet, Align::Start, c.label);
                let at = x + icon_w + words + self.px(6.) + caps;
                look::caps(&mut self.p, at, rect.y + rect.height / 2, &[key], self.theme);
            }
        }
        self.say(format_args!("change {what}"), rect, label);
        self.hit(action, rect);
    }

    fn button_wide(&self, label: &str, icon: bool, key: Option<&str>) -> i32 {
        let caps = key.map_or(0, |key| look::caps_wide(&[key], look::Cap::Small, self.p.scale) + self.px(6.));
        look::button_wide(label, icon, self.p.scale) + caps
    }
}

/// Text of several lines on one.
pub(super) fn flat(text: &str) -> String {
    visible(&text.replace('\n', "⏎"))
}

/// A name cut where it says least, in the middle.
pub(super) fn cut(style: Style, text: &str, room: f64) -> String {
    style.cut("review, middle", text, room, || {
        let parts: Vec<&str> = vt::graphemes(text).collect();
        let keep = |count: usize| format!("{}…{}", parts[..count.div_ceil(2)].concat(), parts[parts.len() - count / 2..].concat());
        let most = (0..parts.len()).collect::<Vec<_>>().partition_point(|&count| style.wide(&keep(count)) <= room);
        if most == 0 { String::new() } else { keep(most - 1) }
    })
}

/// How many lines no change touched stand before the change whose head is
/// line `at`: from the file's top, or from the change before.
fn unchanged(diff: &Diff, at: usize) -> Option<usize> {
    // "@@ -40,6 +40,9 @@": where the old side's lines begin, and how many.
    let old = |at: usize| -> Option<(usize, usize)> {
        let range = diff.lines.get(at)?.text.strip_prefix("@@ -")?.split(' ').next()?;
        let mut parts = range.split(',');
        let start: usize = parts.next()?.parse().ok()?;
        let count: usize = parts.next().map_or(Some(1), |count| count.parse().ok())?;
        Some((start, count))
    };
    let (start, _) = old(at)?;
    let which = diff.hunks.iter().position(|&hunk| hunk == at)?;
    let after = match which.checked_sub(1).and_then(|before| diff.hunks.get(before)) {
        Some(&before) => {
            let (from, count) = old(before)?;
            from + count
        }
        None => 1,
    };
    start.checked_sub(after).filter(|n| *n > 0)
}

/// The letter a file's status is told by, and its ink.
pub(super) fn letter(status: char, theme: &Theme) -> (char, [u8; 3]) {
    let c = &theme.chrome;
    match status {
        'A' | '?' => ('A', c.status[3]),
        'D' => ('D', c.status[4]),
        'U' => ('U', c.status[4]),
        'R' => ('R', theme.accent()),
        'C' => ('C', theme.accent()),
        _ => ('M', c.status[2]),
    }
}

impl Changes {
    pub(super) fn geometry(&self, area: Rect, scale: f64) -> Geometry {
        let px = |points: f64| (points * scale).round() as i32;
        // A pull request's diff stands under the head of its tab: it has a
        // head of its own only where it keeps notes, to list and send them.
        let notes = self.notes_head.unresolved + self.notes_head.resolved > 0;
        let head = if self.given.is_some() && !notes { 0 } else { px(shared::HEAD) };
        let bar = Rect { height: head.min(area.height), ..area };
        let mut top = bottom(bar);
        let mut row = |high: f64| {
            let r = Rect { y: top, height: px(high).min((bottom(area) - top).max(0)), ..area };
            top = bottom(r);
            r
        };
        let notice = self.unread.as_ref().filter(|_| head > 0).map(|_| row(shared::NOTICE));
        let find = self.find.open.then(|| row(shared::ROW));
        let below = Rect { y: top, height: (bottom(area) - top).max(0), ..area };
        let listed = self.list_shown() && area.width >= px(LISTED) && !self.sections.is_empty();
        let list = listed.then_some(Rect { width: px(LIST), ..below });
        let code = match list {
            Some(list) => Rect { x: end(list), width: below.width - list.width, ..below },
            None => below,
        };
        let wide = code.width >= px(WIDE);
        let paired = wide && self.split;
        let cell = Style::Diff.wide("0000000000") / 10.;
        let digits = self.sections.iter().filter_map(Section::diff).map(|diff| diff.digits()).max().unwrap_or(2).max(2) as f64;
        let number = 10. + digits * cell;
        let card = f64::from(code.width) / scale - 2. * INSET - 6.;
        let side = if paired { card / 2. } else { card };
        // Broken, a row that goes on leaves room for its mark.
        let mark = if Self::wrap() { 2. * cell } else { 0. };
        let columns = ((side - 2. * number - SIGN - 12. - mark) / cell).floor().max(8.) as usize;
        let room = Room { columns, paired, wrap: Self::wrap() };
        Geometry { area, bar, notice, find, list, code, scale, number: px(number), room, cell: cell * scale }
    }

    /// Lays out what is to be drawn, and keeps the place.
    pub(super) fn fit(&mut self, g: &Geometry) {
        let laid = Some((g.room, g.code.width));
        if self.dirty || self.laid != laid {
            // The file at the top stays where it is, and so does how far
            // into it the page is.
            let keep = self.keep.take().or_else(|| {
                let at = self.front()?;
                Some((self.sections.get(at)?.file.path.clone(), self.top - self.layout.top_of(at)))
            });
            self.gaps_now(g);
            self.lay_out(g.room, LINE);
            let of = |path: &str| self.sections.iter().position(|section| section.file.path == path);
            let went = self.stands.take().and_then(|stands| {
                let at = of(&stands.path).filter(|at| self.sections[*at].open)?;
                let diff = self.sections[at].diff()?;
                stands.lines.iter().find_map(|(line, y)| Some(self.line_y(at, diff.moved(&stands.diff, *line, *line)?)? - y))
            });
            if let Some(by) = went {
                self.top += by;
            } else if let Some((path, into)) = keep
                && let Some(at) = of(&path)
            {
                self.top = self.layout.top_of(at) + into.max(0.);
            }
            if self.reveal.is_none() {
                self.reveal = self.aimed.as_ref().and_then(|(path, line)| Some((of(path)?, *line)));
            }
            (self.dirty, self.laid) = (false, laid);
        }
        if let Some((at, line)) = self.reveal.take() {
            let page = g.page();
            self.aimed = self.reading.as_ref().and(self.sections.get(at)).map(|section| (section.file.path.clone(), line));
            self.top = match line.and_then(|line| self.line_y(at, line)) {
                Some(y) => (y - (page / 3.).floor()).max(self.layout.top_of(at)),
                None => self.layout.top_of(at),
            };
        }
        if std::mem::take(&mut self.find.reveal)
            && let Some(Hit { file, line, .. }) = self.find.current().cloned()
            && let Some(y) = self.line_y(file, line)
        {
            let page = g.page();
            if y < self.top || y + LINE > self.top + page {
                self.top = (y - (page * 0.35).floor()).max(0.);
            }
        }
        let most = self.layout.height - g.page() + 40.;
        self.top = crate::between(self.top, 0., most.max(0.));
        let widest = self.sections.iter().filter_map(Section::diff).flat_map(|diff| diff.lines.iter().map(|line| line.text.len())).max().unwrap_or(0) as f64;
        let room = (f64::from(g.card().width) / g.scale) - 2. * (f64::from(g.number) / g.scale) - SIGN - 24.;
        let cell = g.cell / g.scale;
        self.left = crate::between(self.left, 0., if g.room.wrap { 0. } else { (widest * cell - room).max(0.) });
    }

    /// Where a line of a file is on the page, from its top, in points.
    pub(super) fn line_y(&self, at: usize, line: usize) -> Option<f64> {
        let section = self.sections.get(at)?;
        let band = section.display.first_band(&section.rows, line);
        self.layout.band(at, band).map(|slot| slot.y).or_else(|| Some(self.layout.top_of(at)))
    }

    /// The line at the top of what is in sight of file `at`.
    pub(super) fn top_line_of(&self, at: usize) -> usize {
        let Some(section) = self.sections.get(at) else { return 0 };
        let first = self.layout.at(self.top);
        self.layout.slots.iter().skip(first).find_map(|slot| match slot.piece {
            Piece::Band(file, band) if file == at => section.display.line_of(&section.rows, band),
            _ => None,
        }).unwrap_or(0)
    }

    /// Asks every file for its gaps: the notes', then the filler's.
    fn gaps_now(&mut self, g: &Geometry) {
        let width = f64::from(g.card().width) / g.scale;
        let notes: Vec<Vec<super::Gap>> = (0..self.sections.len()).map(|at| self.note_gaps(at, width)).collect();
        for (at, mut gaps) in notes.into_iter().enumerate() {
            let Some(section) = self.sections.get(at) else { continue };
            if let (Some(diff), Some(filler)) = (section.diff(), self.given.as_ref().and_then(|given| given.filler.as_ref())) {
                gaps.extend(filler.gaps(&section.file, diff).into_iter().map(|gap| super::Gap { who: Who::Filler, ..gap }));
            }
            if let Some(section) = self.sections.get_mut(at) {
                section.gaps = gaps;
            }
        }
    }

    pub(super) fn scene(&self, g: &Geometry, theme: &Theme, keys: bool, words: bool) -> Scene {
        let mut scene = Scene { words: words.then(String::new), ..Scene::default() };
        let mut gaps = Vec::new();
        let caret = {
            let mut c = Canvas { p: Paint { marks: &mut scene.marks, scale: g.scale }, theme, hits: &mut scene.hits, words: &mut scene.words, hover: self.hovering, pressed: self.pressed, clip: None };
            c.p.fill(g.area, 0., tint(theme.background, 255));
            c.say(format_args!("changes {}", self.home.terminal), g.area, &self.title());
            let mut caret = None;
            if self.sections.is_empty() {
                let words = if self.trouble.is_empty() { "Reading…" } else { self.trouble.as_str() };
                self.middle(&mut c, g, words);
            } else {
                caret = self.files(&mut c, g, keys, &mut gaps);
            }
            if let Some(list) = g.list
                && let Some(at) = self.draw_list(&mut c, g, list, keys)
            {
                caret = Some(at);
            }
            self.bar(&mut c, g);
            if let Some(notice) = g.notice {
                self.unread_notice(&mut c, notice);
            }
            if let Some(row) = g.find
                && let Some(at) = self.find_row(&mut c, row, keys)
            {
                caret = Some(at);
            }
            if self.top > 0. && g.find.is_none() && g.notice.is_none() && g.bar.height > 0 {
                c.p.fill(Rect { y: bottom(g.bar), height: c.px(0.5).max(1), ..g.area }, 0., theme.chrome.rule);
            }
            // Comment and Ask go while a comment is written under the line,
            // as while a note is.
            let filling = self.given.as_ref().and_then(|given| given.filler.as_ref()).is_some_and(|filler| filler.typing());
            if let Some(span) = self.span().filter(|_| !self.dragging && !self.find.open && self.writing().is_none() && self.picker.is_none() && !filling) {
                self.pill(&mut c, g, span);
            }
            caret
        };
        scene.caret = caret;
        scene.gaps = gaps;
        if let Some(picker) = &self.picker {
            let at = self.picker_draw(picker, g, theme, &mut scene);
            scene.caret = at.or(scene.caret);
        }
        scene
    }

    fn middle(&self, c: &mut Canvas<'_>, g: &Geometry, words: &str) {
        let height = (g.code.height - c.px(60.).min(g.code.height / 3)).max(0);
        let rect = Rect { x: g.code.x + c.px(16.), width: g.code.width - c.px(32.), height, ..g.code };
        c.p.text(rect, words, Style::Quiet, Align::Center, c.theme.chrome.tertiary);
        c.say(format_args!("change empty"), rect, words);
        // Under it, where it was read and there is nothing.
        if self.reading.is_none() {
            self.next_link(c, Rect { y: rect.y + rect.height / 2 + c.px(14.), height: c.px(26.), ..rect });
        }
    }

    /// The head, on the shared one: what the page is of, bare, with its
    /// chevron that offers the others; how many files against what, and
    /// the lines added and removed; at its right the notes' list, Send to
    /// the agent as the page's one blue, and "…". A pull request's Files
    /// have none: their page has the head.
    fn bar(&self, c: &mut Canvas<'_>, g: &Geometry) {
        use crate::app::line_notes::head::{self as notes, Part as Notes};
        use shared::{Bit, Head, Lit, Main, Part};
        let bar = g.bar;
        if bar.height == 0 {
            return;
        }
        let chrome = c.theme.chrome;
        let title = visible(&self.title());
        let icon = match &self.source {
            Some(source) if source.branch => Icon::Branch,
            Some(source) if source.turn.is_some() => Icon::Chat,
            Some(_) => Icon::Commit,
            None => Icon::Pencil,
        };
        let summary = self.summary();
        let bits = [Bit::new(&summary)];
        let read = !self.sections.is_empty();
        let totals = if read { self.totals() } else { None };
        // The notes: their list where there are any, and Send while some
        // wait (0.31).
        let shown = &self.notes_head;
        let listed = shown.unresolved + shown.resolved > 0;
        let label = notes::list_label(shown);
        let mut slots = Vec::new();
        if shown.saving {
            slots.push((Style::Note.wide(crate::app::line_notes::SAVING) + 4.).ceil());
        }
        if listed {
            slots.push(f64::from(look::select_counted_wide("Notes", shown.unresolved, 1.)));
        }
        let send = |short: bool| (shown.waiting > 0).then(|| notes::send_words(shown, short));
        let (long, short) = (send(false), send(true));
        fn send_main(words: &str) -> Main<'_> {
            Main { words, arrow: true, arrow_tip: "Other Ways to Send", ..Main::default() }
        }
        // A pull request's diff names what it shows; the tab's "…" has its
        // ways.
        let given = self.given.is_some();
        let base = if given {
            Head { name: &title, state: if read { &bits } else { &[] }, counts: totals, slots: &slots, rule: true, ..Head::default() }
        } else {
            Head { lead: Some(&title), lead_icon: Some(icon), state: if read { &bits } else { &[] }, counts: totals, slots: &slots, more: true, rule: true, ..Head::default() }
        };
        let mut head = Head { main: long.as_deref().map(send_main), ..base };
        let mut laid = shared::head_at(bar, &head, c.p.scale);
        // Too narrow for all its words, Send says less.
        if let (Some(long), Some(main)) = (&long, laid.spots.rect(Part::Main))
            && main.width < look::button_wide(long, false, c.p.scale)
        {
            head = Head { main: short.as_deref().map(send_main), ..base };
            laid = shared::head_at(bar, &head, c.p.scale);
        }
        let list_at = if listed { Some(slots.len() - 1) } else { None };
        let part_of = |action: Option<Action>| match action? {
            Action::Sources => Some(Part::Lead),
            Action::More => Some(Part::More),
            Action::NotesHead(Notes::Send) => Some(Part::Main),
            Action::NotesHead(Notes::More) => Some(Part::MainArrow),
            Action::NotesHead(Notes::List) => list_at.map(Part::Slot),
            _ => None,
        };
        let lit = Lit { hover: part_of(c.hover), pressed: part_of(c.pressed), keys: None };
        let mut said = Vec::new();
        shared::head(&mut c.p, &laid, &head, lit, c.theme, &mut |part, r, words| said.push((part, r, words.to_owned())));
        let mut parts = Vec::new();
        for (part, r, words) in said {
            match part {
                Part::Lead => {
                    c.say(format_args!("change source"), r, &title);
                    c.hit(Action::Sources, r);
                }
                Part::Name => c.say(format_args!("change name"), r, &title),
                Part::Bit(_) => {
                    let told = match totals {
                        Some((plus, minus)) => [(plus, "+"), (minus, "−")].iter().filter(|(n, _)| *n > 0).map(|(n, sign)| format!("{sign}{n}")).collect::<Vec<_>>().join(" "),
                        None => "…".into(),
                    };
                    let whole = laid.spots.rect(Part::End).map_or(r, |end_at| Rect { width: end(end_at) - r.x, ..r });
                    c.say(format_args!("change summary"), whole, &format!("{words} · {told}"));
                }
                Part::Slot(i) if Some(i) == list_at => {
                    look::select_counted(&mut c.p, r, "Notes", shown.unresolved, State { hover: lit.hover == Some(part), pressed: lit.pressed == Some(part), off: false, focus: false }, c.theme);
                    c.say(format_args!("notes-head list"), r, &label);
                    c.hit(Action::NotesHead(Notes::List), r);
                    parts.push((Notes::List, r, label.clone()));
                }
                Part::Slot(_) => {
                    let words = crate::app::line_notes::SAVING;
                    c.p.text(r, words, Style::Note, Align::End, chrome.tertiary);
                    c.say(format_args!("notes-head saving"), r, words);
                }
                Part::Main => {
                    c.say(format_args!("notes-head send"), r, &words);
                    c.hit(Action::NotesHead(Notes::Send), r);
                    parts.push((Notes::Send, r, words));
                }
                Part::MainArrow => {
                    c.say(format_args!("notes-head more"), r, "");
                    c.hit(Action::NotesHead(Notes::More), r);
                    parts.push((Notes::More, r, String::new()));
                }
                Part::More => {
                    c.say(format_args!("change more"), r, "");
                    c.hit(Action::More, r);
                    self.more_at.set(Some(r));
                }
                _ => {}
            }
        }
        *self.notes_parts.borrow_mut() = parts;
        // A word of what was just done, before the first control.
        if let Some((notice, _)) = &self.notice {
            let first = laid.spots.parts.iter().filter(|(part, _)| part.presses() && *part != Part::Lead).map(|(_, r)| r.x).min().unwrap_or(end(bar));
            let after = laid.spots.parts.iter().filter(|(part, _)| matches!(part, Part::Lead | Part::Name | Part::Bit(_) | Part::End)).map(|(_, r)| end(*r)).max().unwrap_or(bar.x);
            let width = c.wide(Style::Message, notice);
            let rect = Rect { x: first - width - c.px(16.), width, ..bar };
            if rect.x > after + c.px(10.) {
                c.p.fill(c.p.inset(rect, -6., 6.), 6., tint(chrome.label, 0x18));
                c.p.text(rect, notice, Style::Message, Align::Start, chrome.label);
            }
            c.say(format_args!("change notice"), rect, notice);
        }
    }

    /// The notes kept here could not be read: a notice under the head.
    fn unread_notice(&self, c: &mut Canvas<'_>, r: Rect) {
        let Some(why) = &self.unread else { return };
        let long = format!("The notes kept here could not be read ({why}): none is kept until they can be");
        let n = shared::Notice { tone: shared::Tone::Warn, words: &long, ..shared::Notice::default() };
        let laid = shared::notice_at(r, &n, c.p.scale);
        shared::notice(&mut c.p, &laid, &n, shared::Lit::default(), c.theme, &mut shared::quiet);
        c.p.fill(Rect { y: bottom(r) - c.px(1.).max(1), height: c.px(1.).max(1), ..r }, 0., c.theme.edge());
        c.say(format_args!("change notes-unread"), r, &long);
    }

    /// The row of find, under the head while find is open: its field with
    /// where it is among the matches, the match before and the next, and
    /// Done at its right.
    fn find_row(&self, c: &mut Canvas<'_>, row: Rect, keys: bool) -> Option<Rect> {
        let chrome = c.theme.chrome;
        c.p.fill(Rect { y: bottom(row) - c.px(1.).max(1), height: c.px(1.).max(1), ..row }, 0., c.theme.edge());
        let high = c.px(crate::app::theme::scale::CONTROL_HIGH);
        let mid = row.y + row.height / 2;
        let at = |x: i32, width: i32| Rect { x, y: mid - high / 2, width, height: high };
        let (left, right) = (row.x + c.px(18.), end(row) - c.px(14.));
        let done_w = look::button_wide("Done", false, c.p.scale);
        let done = at(right - done_w, done_w);
        c.button(Action::EndFind, "endfind", done, "Done", None, None, Look::Plain);
        let steps_w = c.px(60.);
        let field_w = c.px(340.).min(done.x - c.px(8.) - steps_w - c.px(8.) - left).max(c.px(100.));
        let field = at(left, field_w);
        let caret = self.search(c, field, keys);
        // The match before and the next, as one control.
        let steps = at(end(field) + c.px(8.), steps_w);
        look::button(&mut c.p, steps, "", None, Look::Plain, State::REST, c.theme);
        let half = steps.width / 2;
        for (action, what, icon, r) in [(Action::PrevMatch, "match-previous", Icon::Up, Rect { width: half, ..steps }), (Action::NextMatch, "match-next", Icon::Down, Rect { x: steps.x + half, width: steps.width - half, ..steps })] {
            let over = c.hover == Some(action);
            if over {
                c.p.fill(c.p.inset(r, 2., 2.), 5., c.theme.over());
            }
            c.p.sized(r, icon, 12., if over { chrome.label } else { chrome.secondary });
            c.say(format_args!("change {what}"), r, "");
            c.hit(action, r);
        }
        c.p.fill(Rect { x: steps.x + half, y: steps.y + c.px(6.), width: c.px(1.).max(1), height: steps.height - c.px(12.) }, 0., c.theme.edge());
        caret
    }

    /// Where what is looked for stands in its field: before how many there
    /// are.
    pub(super) fn find_words(&self, field: Rect, scale: f64) -> Rect {
        let text = look::search_words(field, scale);
        let status = self.find.status();
        let taken = if status.is_empty() { 0 } else { (Style::Message.wide(&status) * scale).ceil() as i32 + 1 + (8. * scale).round() as i32 };
        Rect { width: text.width - taken, ..text }
    }

    fn search(&self, c: &mut Canvas<'_>, field: Rect, keys: bool) -> Option<Rect> {
        let chrome = c.theme.chrome;
        let typing = keys && self.find.typing;
        let state = State { focus: typing, ..State::REST };
        let typed = self.find.open && (!self.find.field.value.is_empty() || !self.find.field.composing.is_empty());
        let text = look::search(&mut c.p, field, "Find in all files", typed, "", state, c.theme);
        let status = self.find.status();
        let room = self.find_words(field, c.p.scale);
        let width = text.width - room.width - c.px(8.);
        if width > 0 {
            c.p.text(Rect { x: end(text) - width, width, ..text }, &status, Style::Message, Align::Start, chrome.tertiary);
        }
        let caret = if typed || typing { self.find.field.paint_in(Style::Quiet, &mut c.p, c.theme, room, typing, "") } else { None };
        let query = if self.find.open { visible(&self.find.field.value) } else { String::new() };
        c.say(format_args!("change search"), field, &format!("{query} | {status}"));
        c.hit(Action::Find, field);
        if typing { caret } else { None }
    }

    /// The files, one under the other, as far as they are in sight.
    fn files(&self, c: &mut Canvas<'_>, g: &Geometry, keys: bool, gaps: &mut Vec<(usize, usize, Rect)>) -> Option<Rect> {
        let code = g.code;
        c.p.marks.push(Mark::Clip(Some(code)));
        c.clip = Some(code);
        let first = self.layout.at(self.top);
        let page = g.page();
        let mut caret = None;
        // The edge of each file's card in sight, from its head to its end.
        let mut cards: Vec<(usize, f64, f64)> = Vec::new();
        for slot in &self.layout.slots[first.min(self.layout.slots.len())..] {
            if slot.y > self.top + page {
                break;
            }
            let rect = g.place(self.top, slot.y, slot.height);
            let file = match slot.piece {
                Piece::Head(f) | Piece::Band(f, _) | Piece::More(f, _) | Piece::Say(f) | Piece::Pictures(f) | Piece::Gap(f, _) => f,
                Piece::Next => {
                    self.next_link(c, rect);
                    continue;
                }
            };
            match cards.last_mut() {
                Some((at, _, to)) if *at == file => *to = slot.y + slot.height,
                _ => cards.push((file, slot.y, slot.y + slot.height)),
            }
            let Some(section) = self.sections.get(file) else { continue };
            match slot.piece {
                Piece::Head(at) => self.head(c, g, at, section, rect),
                Piece::Band(at, band) => {
                    if let Some(diff) = section.diff() {
                        self.band(c, g, at, section, diff, band, rect);
                    }
                }
                Piece::More(at, hidden) => {
                    let words = if hidden == 1 { "1 more line".to_owned() } else { format!("{hidden} more lines") };
                    c.p.fill(rect, 0., tint(c.theme.chrome.label, if c.hover == Some(Action::Whole(at)) { 0x10 } else { 0x06 }));
                    let x = rect.x + g.number + c.px(8.);
                    c.p.sized(Rect { x, width: c.px(14.), ..rect }, Icon::Down, 11., c.theme.chrome.secondary);
                    c.p.text(Rect { x: x + c.px(20.), width: rect.width, ..rect }, &words, Style::Message, Align::Start, c.theme.chrome.secondary);
                    c.say(format_args!("change more-lines {at}"), rect, &words);
                    c.hit(Action::Whole(at), rect);
                }
                Piece::Say(at) => {
                    let words = match &section.load {
                        Load::Failed(why) => *why,
                        Load::Here(_) => "Only its name or its place changed.",
                        _ => "Reading…",
                    };
                    c.p.text(Rect { x: rect.x + g.number, width: rect.width - g.number, ..rect }, words, Style::Message, Align::Start, c.theme.chrome.tertiary);
                    c.say(format_args!("change file-empty {at}"), rect, words);
                }
                Piece::Pictures(at) => {
                    if let Load::Pictures(pair) = &section.load {
                        self.pictures(c, at, pair, rect);
                        c.p.marks.push(Mark::Clip(Some(code)));
                    }
                }
                Piece::Gap(at, which) => {
                    let Some(gap) = section.gaps.get(which) else { continue };
                    let clip = Rect { y: rect.y.max(code.y), height: bottom(rect).min(bottom(code)) - rect.y.max(code.y), ..rect };
                    gaps.push((at, which, rect));
                    let drawn = match gap.who {
                        Who::Notes => self.note_gap(c, g, at, gap.key, rect, clip, keys),
                        Who::Filler => {
                            // The filler's gap is its own to press in.
                            c.hit(Action::Gap(at, which), clip);
                            let filler = self.given.as_ref().and_then(|given| given.filler.as_ref());
                            let words = c.words.as_mut();
                            filler.and_then(|filler| filler.draw(gap.key, rect, clip, g.scale, c.theme, keys, c.p.marks, words))
                        }
                    };
                    if drawn.is_some() {
                        caret = drawn;
                    }
                }
                Piece::Next => {}
            }
        }
        for (at, from, to) in cards {
            let rect = g.place(self.top, from, (to - from).max(0.));
            let top_y = g.place(self.top, self.layout.top_of(at), 0.).y;
            let card = Rect { y: top_y, height: bottom(rect) - top_y, ..rect };
            look::edge(&mut c.p, card, CORNER, c.theme.edge());
        }
        c.p.marks.push(Mark::Clip(None));
        c.clip = None;
        // The bar of the scroll.
        let all = self.layout.height.max(1.);
        if all > page {
            let room = code.height;
            let height = (f64::from(room) * page / all).max(f64::from(c.px(24.))) as i32;
            let at = code.y + (f64::from(room - height) * (self.top / (all - page)).clamp(0., 1.)) as i32;
            let bar = Rect { x: end(code) - c.px(6.), y: at, width: c.px(3.), height };
            c.p.fill(bar, 1.5, tint(c.theme.chrome.secondary, 0x6e));
        }
        caret
    }

    /// The way on to the next repository with changes, in the middle of
    /// `row`.
    fn next_link(&self, c: &mut Canvas<'_>, row: Rect) {
        let Some(one) = self.onward() else { return };
        let files = one.files.unwrap_or_default();
        let words = &format!("Next: {}, {files} file{}", one.short, if files == 1 { "" } else { "s" });
        let (width, height) = (c.wide(Style::Note, words) + c.px(16.), c.px(22.).min(row.height));
        let link = Rect { x: row.x + (row.width - width) / 2, y: row.y + (row.height - height) / 2, width, height };
        if c.hover == Some(Action::Next) {
            c.p.fill(link, 5., c.theme.over());
        }
        c.p.text(link, words, Style::Note, Align::Center, c.theme.accent());
        c.say(format_args!("change next"), link, words);
        c.hit(Action::Next, link);
    }

    /// A file's head: its fold, letter, where it is, how much changed, and
    /// what can be done with it.
    fn head(&self, c: &mut Canvas<'_>, _g: &Geometry, at: usize, section: &Section, slot: Rect) {
        let chrome = c.theme.chrome;
        let rect = Rect { height: slot.height - c.px(4.), ..slot };
        let open = section.open;
        let face = c.theme.plane(1);
        c.p.fill(rect, CORNER, tint(face, 0xff));
        if open {
            // Square at its foot, where the code goes on.
            c.p.fill(Rect { y: bottom(rect) - c.px(CORNER), height: c.px(CORNER), ..rect }, 0., tint(face, 0xff));
            c.p.fill(Rect { y: bottom(rect) - c.px(1.).max(1), height: c.px(1.).max(1), ..rect }, 0., c.theme.edge());
        }
        if c.hover == Some(Action::Fold(at)) {
            c.p.fill(rect, CORNER, c.theme.over());
        }
        c.hit(Action::Fold(at), rect);
        let mut x = rect.x + c.px(8.);
        c.p.sized(Rect { x, width: c.px(14.), ..rect }, if open { Icon::Down } else { Icon::Right }, 11., chrome.secondary);
        x += c.px(20.);
        let (mark, ink) = letter(section.file.status, c.theme);
        c.p.text(Rect { x, width: c.px(12.), ..rect }, &mark.to_string(), Style::Letter, Align::Center, ink);
        x += c.px(18.);
        if matches!(section.load, Load::Pictures(_)) {
            c.p.sized(Rect { x, width: c.px(14.), ..rect }, Icon::Picture, 13., chrome.secondary);
            x += c.px(20.);
        }
        // What is at its right, from the right.
        let mut right = end(rect) - c.px(8.);
        let high = c.px(22.);
        let small = |x: i32, width: i32| Rect { x, y: rect.y + (rect.height - high) / 2, width, height: high };
        let mut aside = Vec::new();
        if let Some(given) = &self.given
            && let Some(viewed) = &given.viewed
        {
            let ticked = viewed.files.contains(&section.file.path) && !viewed.changed_since.contains(&section.file.path);
            let width = c.wide(Style::Quiet, "Viewed") + c.px(28.);
            right -= width;
            let tick = small(right, width);
            if c.hover == Some(Action::Viewed(at)) {
                c.p.fill(tick, 6., c.theme.over());
            }
            let box_at = Rect { x: tick.x + c.px(4.), y: tick.y + (high - c.px(14.)) / 2, width: c.px(14.), height: c.px(14.) };
            look::check(&mut c.p, box_at, ticked, State::REST, c.theme);
            c.p.text(Rect { x: tick.x + c.px(24.), width: width - c.px(24.), ..tick }, "Viewed", Style::Quiet, Align::Start, chrome.label);
            c.say(format_args!("change viewed {at}"), tick, if ticked { "Viewed | ticked" } else { "Viewed" });
            c.hit(Action::Viewed(at), tick);
            right -= c.px(8.);
            if viewed.changed_since.contains(&section.file.path) {
                aside.push(("Changed since you viewed it".to_owned(), chrome.status[2]));
            }
        }
        if section.file.status != 'D' && self.given.is_none() && !self.home.folder.is_empty() {
            let width = c.button_wide("Open File", false, None) - c.px(8.);
            right -= width;
            c.button(Action::Open(at), &format!("open-file {at}"), small(right, width), "Open File", None, None, Look::Quiet);
            right -= c.px(4.);
        }
        if let Some(out) = self.stages_file(at) {
            let (words, name) = if out { ("Unstage File", "unstage-file") } else { ("Stage File", "stage-file") };
            let width = c.button_wide(words, false, None) - c.px(8.);
            right -= width;
            c.button(Action::StageFile(at), &format!("{name} {at}"), small(right, width), words, None, None, Look::Quiet);
            right -= c.px(4.);
        }
        let matches = self.find.in_file(at);
        if matches > 0 {
            aside.push((if matches == 1 { "1 match".into() } else { format!("{matches} matches") }, [0xf5, 0xb9, 0x61]));
        }
        if !open {
            aside.push(("folded".into(), chrome.tertiary));
        }
        for (words, ink) in &aside {
            let width = c.wide(Style::Message, words);
            if right - width - c.px(12.) > x + c.px(80.) {
                right -= width + c.px(12.);
                c.p.text(Rect { x: right, width, ..rect }, words, Style::Message, Align::Start, *ink);
            }
        }
        // Where it is, then what Git says of it, then its lines.
        let path = visible(&section.file.path);
        let (folder, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(folder, name)| (folder, name));
        let mut tail = Vec::new();
        match section.file.status {
            'A' | '?' => tail.push(("new file".to_owned(), chrome.tertiary)),
            'D' => tail.push(("deleted".to_owned(), chrome.tertiary)),
            'R' => tail.push((format!("was {}", visible(section.file.from.as_deref().unwrap_or(""))), chrome.tertiary)),
            _ => {}
        }
        if let Some((plus, minus)) = section.counts() {
            if plus > 0 {
                tail.push((format!("+{plus}"), chrome.status[3]));
            }
            if minus > 0 {
                tail.push((format!("−{minus}"), chrome.status[4]));
            }
        }
        let room = right - x - c.px(8.);
        let tails: i32 = tail.iter().map(|(text, _)| c.wide(Style::Count, text) + c.px(7.)).sum();
        let lead = if folder.is_empty() { String::new() } else { format!("{folder}/") };
        let name_wide = c.wide(Style::Code, name);
        let lead_room = (room - tails - name_wide).max(0);
        let lead = cut(Style::Code, &lead, f64::from(lead_room) / c.p.scale);
        let lead_wide = if lead.is_empty() { 0 } else { c.wide(Style::Code, &lead) - 1 };
        c.p.text(Rect { x, width: lead_wide, ..rect }, &lead, Style::Code, Align::Start, chrome.tertiary);
        let name_room = (room - tails - lead_wide).max(c.px(20.));
        let name = cut(Style::Code, name, f64::from(name_room) / c.p.scale);
        let shown = c.wide(Style::Code, &name);
        c.p.text(Rect { x: x + lead_wide, width: shown, ..rect }, &name, Style::Code, Align::Start, chrome.label);
        let mut tx = x + lead_wide + shown + c.px(8.);
        for (text, ink) in &tail {
            let width = c.wide(Style::Count, text);
            if tx + width < right {
                c.p.text(Rect { x: tx, width, ..rect }, text, Style::Count, Align::Start, *ink);
            }
            tx += width + c.px(7.);
        }
        let told = tail.iter().map(|(text, _)| text.as_str()).chain(aside.iter().map(|(text, _)| text.as_str())).collect::<Vec<_>>().join(" ");
        c.say(format_args!("change head {at}"), rect, &format!("{mark} {path} {told}{}", if open { "" } else { " | folded" }));
    }

    /// A band of a file's code: one line, a piece of one, or two side by side.
    #[allow(clippy::too_many_arguments)]
    fn band(&self, c: &mut Canvas<'_>, g: &Geometry, at: usize, section: &Section, diff: &Diff, band: usize, rect: Rect) {
        let Some(&shape) = section.display.bands.get(band) else { return };
        match shape {
            Band::Full(i) => {
                if let Some(row) = section.rows.get(i) {
                    self.line(c, g, at, section, diff, row, rect, None);
                }
            }
            Band::Pair(before, after) => {
                let half = rect.width / 2;
                for (old, part, i) in [(true, Rect { width: half, ..rect }, before), (false, Rect { x: rect.x + half, width: rect.width - half, ..rect }, after)] {
                    match i.and_then(|i| section.rows.get(i)) {
                        Some(row) => self.line(c, g, at, section, diff, row, part, Some(old)),
                        None => c.p.fill(part, 0., tint(c.theme.chrome.label, 0x06)),
                    }
                }
                c.p.fill(Rect { x: rect.x + half, width: c.px(1.).max(1), ..rect }, 0., c.theme.edge());
            }
        }
    }

    /// A piece of a line: in one column, or in the left or the right of two.
    #[allow(clippy::too_many_arguments)]
    fn line(&self, c: &mut Canvas<'_>, g: &Geometry, at: usize, section: &Section, diff: &Diff, row: &Row, band: Rect, before: Option<bool>) {
        let chrome = c.theme.chrome;
        let dark = c.theme.is_dark();
        let Some(line) = diff.lines.get(row.line) else { return };
        let spot = Spot::of(at, row.line);
        let (sign, ink) = match line.kind {
            Kind::Add => ("+", chrome.status[3]),
            Kind::Remove => ("−", chrome.status[4]),
            _ => ("", chrome.tertiary),
        };
        let first = row.from == 0;
        let chosen = self.at == at && self.span().is_some_and(|(from, to)| from <= row.line && row.line <= to);
        let over = matches!(c.hover, Some(Action::Line(s) | Action::Add(s)) if s == spot);
        if chosen {
            // A chosen line is the accent's in place of its red or green;
            // its sign still says which it is.
            c.p.fill(band, 0., tint(c.theme.accent(), 0x29));
            c.p.fill(Rect { width: c.px(2.), ..band }, 0., tint(c.theme.accent(), 0xff));
        } else if !sign.is_empty() {
            c.p.fill(band, 0., tint(ink, if dark { 0x22 } else { 0x1a }));
        } else if line.kind == Kind::Hunk {
            c.p.fill(band, 0., tint(c.theme.accent(), if dark { 0x14 } else { 0x10 }));
        }
        // One column of numbers for a column of two, or for an added or
        // deleted file; two, old and new, for one column of a changed one.
        let numbers = if before.is_some() || section.single() { 1 } else { 2 };
        let gutter = g.number * numbers;
        let body = Rect { x: band.x + gutter + c.px(SIGN), width: band.width - gutter - c.px(SIGN) - c.px(8.), ..band };
        let chip = Rect { x: band.x + gutter - c.px(20.), y: band.y + c.px(1.), width: c.px(20.), height: band.height - c.px(2.) };
        let adds = over && first && !chosen && !self.dragging && !self.find.open && line.kind != Kind::Hunk && self.writing().is_none();
        if first && line.kind != Kind::Hunk {
            let shown: Vec<Option<u32>> = match (before, numbers) {
                (Some(true), _) => vec![line.old],
                (Some(false), _) => vec![line.new],
                (None, 1) => vec![line.new.or(line.old)],
                _ => vec![line.old, line.new],
            };
            for (n, number) in shown.into_iter().enumerate() {
                let rect = Rect { x: band.x + g.number * n as i32, width: g.number - c.px(6.), ..band };
                if !(adds && n + 1 == numbers as usize) {
                    c.p.text(rect, &number.map(|n| n.to_string()).unwrap_or_default(), Style::Diff, Align::End, chrome.tertiary);
                }
            }
        }
        if first {
            c.p.text(Rect { x: band.x + gutter, width: c.px(SIGN), ..band }, sign, Style::Diff, Align::Center, ink);
        }
        let shift = if g.room.wrap { 0 } else { (self.left * g.scale).round() as i32 };
        let text_x = body.x - shift;
        let from = if line.kind == Kind::Hunk { band.x } else { body.x };
        // "N unchanged lines" on a change's head: pressed over the line.
        let mut unfold = None;
        let clip = Rect { x: from, width: (end(band) - from).max(0), y: band.y.max(g.code.y), height: (bottom(band).min(bottom(g.code)) - band.y.max(g.code.y)).max(0) };
        c.p.marks.push(Mark::Clip(Some(clip)));
        if let Some(Some(range)) = section.display.emphasis.get(row.line) {
            let (from, to) = (row.from.max(range.start), row.to.min(range.end));
            if from < to {
                let x = text_x + measure(&line.text[row.from..from], g.scale);
                let width = measure(&line.text[from..to], g.scale);
                c.p.fill(Rect { x, width, ..body }, 2., tint(ink, if dark { 0x48 } else { 0x36 }));
            }
        }
        if self.find.open {
            self.matches(c, at, row, Rect { x: text_x, ..body }, &line.text);
        }
        match line.kind {
            Kind::Hunk => {
                if first {
                    let words = line.text.split(" @@").next().map(|head| format!("{head} @@")).unwrap_or_default();
                    let heading = line.heading();
                    let shown = if heading.is_empty() { words.clone() } else { format!("{words} {heading}") };
                    let mut x = band.x + c.px(10.);
                    // The lines between this change and the one before,
                    // which a press shows with the whole of this file.
                    if let Some(unchanged) = unchanged(diff, row.line).filter(|_| SHAPE.load(Relaxed) & review::WHOLE == 0 && !self.plain && self.given.is_none()) {
                        let words = if unchanged == 1 { "1 unchanged line".to_owned() } else { format!("{unchanged} unchanged lines") };
                        let width = c.wide(Style::Message, &words) + c.px(26.);
                        let part = Rect { x: band.x + c.px(4.), width, ..band };
                        if c.hover_is(Action::Unfold(at)) {
                            c.p.fill(c.p.inset(part, 0., 2.), 5., c.theme.over());
                        }
                        c.p.sized(Rect { x: part.x + c.px(4.), width: c.px(14.), ..part }, Icon::Down, 11., chrome.secondary);
                        c.p.text(Rect { x: part.x + c.px(20.), width: width - c.px(20.), ..part }, &words, Style::Message, Align::Start, chrome.secondary);
                        c.say(format_args!("change unfold {at} {}", row.line), part, &words);
                        unfold = Some(part);
                        x = part.x + width + c.px(10.);
                    }
                    c.p.text(Rect { x, width: end(band) - x, ..band }, &shown, Style::Diff, Align::Start, [0x6f, 0x8f, 0xd8]);
                }
            }
            Kind::Info => c.p.text(Rect { x: text_x, width: body.width + shift, ..body }, line.text.trim_start_matches("\\ "), Style::Message, Align::Start, chrome.tertiary),
            _ => {
                // A row a line goes on in starts with its mark.
                let mut text_x = text_x;
                if row.from > 0 {
                    let mark = (2. * g.cell).round() as i32;
                    c.p.text(Rect { x: text_x, width: mark, ..band }, "↳", Style::Diff, Align::Start, chrome.tertiary);
                    text_x += mark;
                }
                let text = line.text.get(..row.to).unwrap_or(&line.text);
                syntax::draw_row(&mut c.p, c.theme, Rect { x: text_x, width: body.width + shift, ..body }, text, row.from, syntax::language(&diff.patch.file.path));
            }
        }
        c.p.marks.push(Mark::Clip(Some(g.code)));
        let seen = Rect { y: band.y.max(g.code.y), height: (bottom(band).min(bottom(g.code)) - band.y.max(g.code.y)).max(0), ..band };
        if first {
            let words = if line.kind == Kind::Hunk { line.heading() } else { &line.text };
            // The first file's lines by their number alone, the others' as
            // "file:line".
            let file = if at > 0 { format!("{at}:") } else { String::new() };
            c.say(format_args!("change-line {file}{}", row.line), seen, &format!("{sign}{words}{}", if chosen { " | chosen" } else { "" }));
        }
        c.hit(Action::Line(spot), seen);
        if let Some(part) = unfold {
            c.hit(Action::Unfold(at), part);
        }
        // On a change's head: "Stage Change", or "Unstage Change".
        if line.kind == Kind::Hunk
            && first
            && let Some(out) = self.stages_hunk(at, row.line)
        {
            let (label, name) = if out { ("Unstage Change", "unstage-change") } else { ("Stage Change", "stage-change") };
            let width = c.button_wide(label, false, None) - c.px(8.);
            let rect = Rect { x: end(band) - width - c.px(6.), y: band.y + c.px(1.), width, height: band.height - c.px(2.) };
            c.button(Action::StageHunk(spot), &format!("{name} {at} {}", row.line), rect, label, None, None, Look::Quiet);
        }
        if adds {
            let lit = c.hover == Some(Action::Add(spot));
            c.p.fill(chip, 5., tint(c.theme.blue(), if lit { 255 } else { 0xd0 }));
            c.p.sized(chip, Icon::Plus, 12., [255; 3]);
            c.hit(Action::Add(spot), Rect { x: chip.x, width: chip.width, ..seen });
        }
    }

    fn matches(&self, c: &mut Canvas<'_>, at: usize, row: &Row, body: Rect, text: &str) {
        let (soft, strong) = ([0xf0, 0xa0, 0x30], [0xf0, 0xa0, 0x30]);
        let hits = self.find.row(at, row.line);
        let first = hits.partition_point(|hit| hit.span.end <= row.from);
        for hit in hits[first..].iter().take_while(|hit| hit.span.start < row.to) {
            // Where the list has just changed the matches are of the file that
            // stood here before, until its own are found.
            let place = |at: usize| body.x + measure(&text[row.from..text.floor_char_boundary(crate::between(at, row.from, row.to))], c.p.scale);
            let (x, to) = (place(hit.span.start), place(hit.span.end));
            let current = self.find.current() == Some(hit);
            let rect = Rect { x, y: body.y + c.px(2.), width: (to - x).max(1), height: body.height - c.px(4.) };
            if current {
                c.p.fill(rect, 2., tint(strong, 0xff));
            } else {
                c.p.fill(rect, 2., tint(soft, 0x48));
            }
        }
    }

    /// A picture file as it was and as it is.
    fn pictures(&self, c: &mut Canvas<'_>, at: usize, pair: &pictures::Pair, rect: Rect) {
        let chrome = c.theme.chrome;
        let pad = c.px(12.);
        let inner = Rect { x: rect.x + pad, y: rect.y + pad, width: rect.width - 2 * pad, height: rect.height - 2 * pad };
        let half = (inner.width - pad) / 2;
        let mut told = Vec::new();
        for (n, (side, name)) in [(&pair.before, "Before"), (&pair.after, "After")].into_iter().enumerate() {
            let column = Rect { x: inner.x + n as i32 * (half + pad), width: half, ..inner };
            let frame = Rect { height: column.height - c.px(22.), ..column };
            // A checkered ground, as picture editors show what is clear.
            let dark = c.theme.is_dark();
            let (one, two) = if dark { ([17, 17, 17], [11, 11, 13]) } else { ([255, 255, 255], [232, 232, 236]) };
            c.p.fill(frame, 6., tint(one, 0xff));
            let square = c.px(7.).max(3);
            c.p.marks.push(Mark::Clip(Some(frame)));
            let mut y = frame.y;
            let mut odd = false;
            while y < bottom(frame) {
                let mut x = frame.x + if odd { square } else { 0 };
                while x < end(frame) {
                    c.p.fill(Rect { x, y, width: square, height: square }, 0., tint(two, 0xff));
                    x += 2 * square;
                }
                y += square;
                odd = !odd;
            }
            c.p.marks.push(Mark::Clip(Some(c.p.inset(frame, 0., 0.))));
            let caption = Rect { y: bottom(frame) + c.px(4.), height: c.px(18.), ..column };
            let words = match side {
                Side::Shown(picture) => {
                    let (w, h) = (picture.width as f64, picture.height as f64);
                    let room = (f64::from(frame.width - 2 * pad), f64::from(frame.height - 2 * pad));
                    let s = (room.0 / w).min(room.1 / h).min(c.p.scale);
                    let (pw, ph) = ((w * s).round() as i32, (h * s).round() as i32);
                    let place = Rect { x: frame.x + (frame.width - pw) / 2, y: frame.y + (frame.height - ph) / 2, width: pw, height: ph };
                    if pw > 0 && ph > 0 && pw <= i32::from(u16::MAX) && ph <= i32::from(u16::MAX) {
                        c.p.marks.push(Mark::Picture { key: picture.key, x: place.x, y: place.y, width: pw as u16, height: ph as u16 });
                    }
                    format!("{name} · {} × {} · {}", picture.width, picture.height, pictures::size(picture.bytes))
                }
                Side::None => {
                    c.p.text(frame, if n == 0 { "Not there before" } else { "Deleted" }, Style::Message, Align::Center, chrome.tertiary);
                    format!("{name} · none")
                }
                Side::Not(why) => {
                    c.p.text(c.p.inset(frame, 12., 0.), why, Style::Message, Align::Center, chrome.tertiary);
                    format!("{name} · {why}")
                }
            };
            c.p.marks.push(Mark::Clip(Some(rect)));
            look::edge(&mut c.p, frame, 6., c.theme.edge());
            c.p.text(caption, &words, Style::Message, Align::Start, chrome.tertiary);
            told.push(words);
        }
        c.say(format_args!("change pictures {at}"), rect, &told.join(" | "));
    }

    /// What can be done with the chosen lines, under them.
    fn pill(&self, c: &mut Canvas<'_>, g: &Geometry, span: (usize, usize)) {
        let chrome = c.theme.chrome;
        let tight = g.area.width < c.px(380.);
        let comments = self.given.as_ref().is_some_and(|given| given.comments);
        let ask = match &self.agent {
            Some(name) if !tight => format!("Ask {}", cut(Style::Tab, name, 160.)),
            _ if tight => "Ask".into(),
            _ => "Ask an Agent".into(),
        };
        let note = if comments { "Comment" } else { "Add Note" };
        let parts = [(super::Action::Comment, "comment", note, crate::app::look::RETURN_KEY), (super::Action::Quote, "quote", ask.as_str(), crate::app::look::COMMAND_RETURN_KEY)];
        let (pad, gap) = (c.px(12.), c.px(8.));
        let wide = |label: &str, key: &str| c.wide(Style::Tab, label) + gap + c.wide(Style::Message, key) + 2 * pad;
        let widths = parts.map(|(_, _, label, key)| wide(label, key));
        let size = (widths.iter().sum::<i32>(), c.px(32.));
        let card = g.card();
        let x = (end(card) - c.px(14.) - size.0).max(card.x + c.px(6.));
        let Some(y) = self.line_y(self.at, span.1) else { return };
        let section = self.sections.get(self.at);
        let below = section.map_or(y, |section| {
            let band = section.display.last_band(&section.rows, span.1);
            self.layout.band(self.at, band).map_or(y, |slot| slot.y + slot.height)
        });
        let mut top = g.place(self.top, below, 0.).y + c.px(6.);
        if top + size.1 > bottom(g.code) - c.px(8.) {
            top = g.place(self.top, y, 0.).y - size.1 - c.px(6.);
        }
        if top < g.code.y || top + size.1 > bottom(g.code) {
            return;
        }
        let pill = Rect { x, y: top, width: size.0, height: size.1 };
        card::small(pill, 10., g.scale, c.theme, c.p.marks);
        let mut x = pill.x;
        for ((action, what, label, key), width) in parts.into_iter().zip(widths) {
            let part = Rect { x, width, ..pill };
            if crate::app::look::lit(part, c.hover == Some(action)) {
                c.p.fill(c.p.inset(part, 3., 3.), 7., tint(chrome.label, 0x14));
            }
            let words = c.wide(Style::Tab, label);
            c.p.text(Rect { x: x + pad, width: words, ..part }, label, Style::Tab, Align::Start, chrome.label);
            c.p.text(Rect { x: x + pad + words + gap, width: width - pad - words - gap, ..part }, key, Style::Message, Align::Start, chrome.tertiary);
            if x > pill.x {
                c.p.fill(Rect { x, width: c.px(0.5).max(1), y: pill.y + c.px(8.), height: pill.height - c.px(16.) }, 0., chrome.edge);
            }
            c.say(format_args!("change {what}"), part, label);
            c.hit(action, part);
            x += width;
        }
    }
}

