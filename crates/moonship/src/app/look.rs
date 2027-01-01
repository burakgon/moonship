//! How everything that floats and every control looks, one rule each:
//! a face one plane above what is under it, a one-pixel edge, small
//! corners, and a soft wide shadow where the look has light to cast one.
//! Menus, pop-overs, cards, dialogs, toasts, tooltips and the groups of
//! Settings are drawn by `float`; buttons, selects, segmented controls,
//! switches, steppers, fields, key caps and check boxes by the functions
//! below, each in its four states and with the ring of the keys.
//!
//! The numbers are the drawing's (`road-0270/design/page/look.html`) and
//! `theme::scale`'s; T3 Code's `components/ui` and Orca's were read for
//! them (see `road-0290/look/STUDY.md`).
use super::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Rgba, Theme, scale},
    windows::Each,
};
use std::cell::{Cell, RefCell};

/// One that floats over the window as it is drawn: where it is in sight, and
/// how round its corners are, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Floats {
    pub at: Rect,
    pub round: i32,
}

thread_local! {
    /// What floats of the frame that is drawn, from where that was asked for.
    static FLOATS: RefCell<Option<Vec<Floats>>> = const { RefCell::new(None) };
}

/// Notes what floats from here to the end of the frame. A page of the browser
/// is a view of its own over the window's, on both platforms: what the window
/// draws there is seen only where the page is cut out for it.
pub fn note_floats() {
    FLOATS.set(Some(Vec::new()));
}

/// What was noted since, and no more is.
pub fn floats() -> Vec<Floats> {
    FLOATS.take().unwrap_or_default()
}

fn floats_at(p: &Paint<'_, '_>, r: Rect, radius: f64) {
    FLOATS.with_borrow_mut(|floats| {
        let Some(floats) = floats else { return };
        let clip = p.marks.iter().rev().find_map(|mark| if let Mark::Clip(to) = mark { Some(*to) } else { None }).flatten();
        let at = clip.map_or(r, |clip| r.within(clip));
        if at.width > 0 && at.height > 0 {
            floats.push(Floats { at, round: if at == r { p.px(radius) } else { 0 } });
        }
    });
}

/// What floats, by the corners it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Float {
    Menu,
    Popover,
    Card,
    Dialog,
    Toast,
    Tooltip,
}

impl Float {
    pub fn radius(self) -> f64 {
        match self {
            Float::Menu => scale::MENU,
            Float::Popover | Float::Card => scale::GROUP,
            Float::Dialog => scale::DIALOG,
            Float::Toast => scale::MENU,
            Float::Tooltip => scale::CONTROL,
        }
    }
}

/// A one-pixel edge just inside `r`, its corners `radius` points round.
pub fn edge(p: &mut Paint<'_, '_>, r: Rect, radius: f64, color: Rgba) {
    edge_of(p, r, radius, 1., color);
}

/// An edge `width` points wide just inside `r`.
pub fn edge_of(p: &mut Paint<'_, '_>, r: Rect, radius: f64, width: f64, color: Rgba) {
    if r.width <= 0 || r.height <= 0 {
        return;
    }
    let line = p.px(width).max(1) as u16;
    p.marks.push(Mark::Edge { x: r.x, y: r.y, width: r.width as u16, height: r.height as u16, radius: p.px(radius).max(0) as u16, line, color });
}

/// A rounded outline in dashes `pen` points wide, its corners `round`
/// points, or its ends as round as it is high: the outline whole, then cut
/// every so often in the colour of its ground.
pub fn dashed(p: &mut Paint<'_, '_>, r: Rect, round: f64, pen: f64, ink: Rgba, ground: Rgba) {
    let scale = p.scale;
    let line = p.px(pen).max(1);
    let radius = (round * scale).min(f64::from(r.height) / 2.).min(f64::from(r.width) / 2.);
    p.marks.push(Mark::Edge { x: r.x, y: r.y, width: r.width as u16, height: r.height as u16, radius: radius.round() as u16, line: line as u16, color: ink });
    let mid = f64::from(line) / 2.;
    let (x, y, w, h) = (f64::from(r.x), f64::from(r.y), f64::from(r.width), f64::from(r.height));
    let round = radius - mid;
    let (across, down) = ((w - 2. * radius).max(0.), (h - 2. * radius).max(0.));
    let arc = std::f64::consts::FRAC_PI_2 * round;
    let whole = 2. * across + 2. * down + 4. * arc;
    let (dash, gap) = (4. * scale, 2.5 * scale);
    let count = (whole / (dash + gap)).round().max(1.);
    let step = whole / count;
    // A point along the outline's middle, from the top's left end, going
    // round to the right.
    let at = |mut d: f64| -> (f64, f64) {
        let corner = |cx: f64, cy: f64, from: f64, d: f64| {
            let a = from + d / round.max(0.5);
            (cx + round * a.cos(), cy + round * a.sin())
        };
        let half_pi = std::f64::consts::FRAC_PI_2;
        let pi = std::f64::consts::PI;
        if d < across {
            return (x + radius + d, y + mid);
        }
        d -= across;
        if d < arc {
            return corner(x + w - radius, y + radius, -half_pi, d);
        }
        d -= arc;
        if d < down {
            return (x + w - mid, y + radius + d);
        }
        d -= down;
        if d < arc {
            return corner(x + w - radius, y + h - radius, 0., d);
        }
        d -= arc;
        if d < across {
            return (x + w - radius - d, y + h - mid);
        }
        d -= across;
        if d < arc {
            return corner(x + radius, y + h - radius, half_pi, d);
        }
        d -= arc;
        if d < down {
            return (x + mid, y + h - radius - d);
        }
        d -= down;
        corner(x + radius, y + radius, pi, d.min(arc))
    };
    let side = gap.round().max(2.) as i32;
    for n in 0..count as usize {
        let (gx, gy) = at(n as f64 * step + dash + gap / 2.);
        p.fill(Rect { x: (gx - f64::from(side) / 2.).round() as i32, y: (gy - f64::from(side) / 2.).round() as i32, width: side, height: side }, 0., ground);
    }
}

/// The shadow of what floats at `r`: soft and wide, a little below it;
/// none on black.
pub fn shadow(p: &mut Paint<'_, '_>, r: Rect, radius: f64, theme: &Theme) {
    let Some(ink) = theme.shadow_ink() else { return };
    // As `0 14px 40px` would: its middle 14 points down, its edge fading
    // 20 points each way from a shape a little narrower than the card.
    let inset = p.px(4.);
    p.marks.push(Mark::Shadow {
        x: r.x + inset,
        y: r.y + p.px(14.),
        width: (r.width - 2 * inset).max(0) as u16,
        height: (r.height - p.px(10.)).max(0) as u16,
        radius: p.px(radius) as u16,
        soft: p.px(20.) as u16,
        color: ink,
    });
}

/// A surface: its shadow, its face and its edge.
pub fn surface(p: &mut Paint<'_, '_>, r: Rect, radius: f64, face: Rgb, cast: bool, theme: &Theme) {
    if cast {
        shadow(p, r, radius, theme);
        floats_at(p, r, radius);
    }
    p.fill(r, radius, tint(face, 0xff));
    edge(p, r, radius, theme.edge());
}

/// What floats, over the window: a menu, a card, a dialog.
pub fn float(p: &mut Paint<'_, '_>, r: Rect, kind: Float, theme: &Theme) {
    surface(p, r, kind.radius(), theme.plane(2), true, theme);
}

/// The window dimmed behind a dialog or a page.
pub fn scrim(p: &mut Paint<'_, '_>, size: (usize, usize), theme: &Theme) {
    p.fill(Rect { x: 0, y: 0, width: size.0 as i32, height: size.1 as i32 }, 0., theme.scrim());
}

/// A page over the window, as Settings is: the window dimmed, the page's
/// ground with its shadow and its edge.
pub fn page(p: &mut Paint<'_, '_>, size: (usize, usize), r: Rect, theme: &Theme) {
    scrim(p, size, theme);
    surface(p, r, scale::GROUP, theme.plane(0), true, theme);
}

/// A page in the window's middle (0.31): the work card's ground and edge
/// in its place, with no scrim and no shadow; the sidebar stays as it is.
pub fn middle(p: &mut Paint<'_, '_>, r: Rect, theme: &Theme) {
    let edge = p.px(0.5).max(1);
    let ring = Rect { x: r.x - edge, y: r.y - edge, width: r.width + 2 * edge, height: r.height + 2 * edge };
    p.fill(ring, 12.5, theme.chrome.edge);
    p.fill(r, 12., tint(theme.background, 0xff));
}

/// The lower corners of the work card `card` again, over what was drawn
/// with a square ground on `part` of it: outside their arc the window's own
/// ground, and the card's hairline.
pub fn round_off(p: &mut Paint<'_, '_>, card: Rect, part: Rect, theme: &Theme) {
    let round = p.px(12.);
    let y = card.y + card.height - round;
    for x in [card.x, card.x + card.width - round] {
        let corner = Rect { x, y, width: round, height: round };
        if part.x >= x + round || part.x + part.width <= x || part.y + part.height <= y {
            continue;
        }
        p.marks.push(Mark::Clip(Some(corner)));
        // As wide as a square corner stands out of its arc, and more.
        for (out, radius, ink) in [(p.px(6.), round + p.px(6.), tint(theme.chrome.window, 0xff)), (p.px(0.5).max(1), p.px(12.5), theme.chrome.edge)] {
            p.marks.push(Mark::Edge { x: card.x - out, y: card.y - out, width: (card.width + 2 * out) as u16, height: (card.height + 2 * out) as u16, radius: radius as u16, line: out as u16, color: ink });
        }
        p.marks.push(Mark::Clip(None));
    }
}

/// What the cross of a page says under the pointer: its name, and Esc,
/// which still closes it, in the tip's cap.
pub const CLOSE_TIP: &str = "Close (Esc)";

/// The close of every page and sheet: a quiet × a control's height square,
/// in the middle of `r`, lit under the pointer. Esc is said in its tip,
/// not drawn.
pub fn cross(p: &mut Paint<'_, '_>, r: Rect, hover: bool, theme: &Theme) {
    let c = &theme.chrome;
    let side = p.px(scale::CONTROL_HIGH).min(r.width).min(r.height);
    let square = Rect { x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
    if hover {
        p.fill(square, scale::CONTROL, theme.over());
    }
    // A cross of 8.5 across.
    p.sized(square, Icon::Close, 17., if hover { c.label } else { c.secondary });
}

/// A group of rows on a page: the first plane, its edge, no shadow.
pub fn group(p: &mut Paint<'_, '_>, r: Rect, theme: &Theme) {
    surface(p, r, scale::GROUP, theme.plane(1), false, theme);
}

/// The line between two rows of a group, from edge to edge of it.
pub fn row_rule(p: &mut Paint<'_, '_>, x: i32, y: i32, width: i32, theme: &Theme) {
    let high = p.px(1.).max(1);
    p.fill(Rect { x, y, width, height: high }, 0., theme.edge());
}

/// What a control is doing now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub hover: bool,
    pub pressed: bool,
    pub off: bool,
    /// The keys are on it: the ring.
    pub focus: bool,
}

impl State {
    pub const REST: State = State { hover: false, pressed: false, off: false, focus: false };
    pub fn hover(hover: bool) -> State {
        State { hover, ..State::REST }
    }
    pub fn focused(mut self, focus: bool) -> State {
        self.focus = focus;
        self
    }
    pub fn off(mut self, off: bool) -> State {
        self.off = off;
        self
    }
    /// Lit as under the pointer while the menu it opened is open: the
    /// button at `r` is the one the menu stands under or over. The buttons
    /// and selects drawn here ask it themselves; one that draws a face of
    /// its own asks `lit`.
    pub fn opened(mut self, r: Rect) -> State {
        self.hover |= opened(r);
        self
    }
}

/// The button the window's open menu opened from, as it is drawn now.
static OPENED: Each<Cell<Option<Rect>>> = Each::new();
/// Whether that button was drawn lit since the window told of it.
static LIT: Each<Cell<bool>> = Each::new();
/// The button drawn under the pointer since then, not dim.
static OVER: Each<Cell<Option<Rect>>> = Each::new();

/// The window tells, before it draws, which button its open menu opened
/// from: none where no menu is open, or one opened at the pointer.
pub fn set_opened(r: Option<Rect>) {
    OPENED.set(r);
    LIT.set(false);
    OVER.set(None);
}

/// How a button at `r` stands: the one under the pointer is remembered,
/// and the one whose menu is open is lit as if it were.
fn met(r: Rect, state: State) -> State {
    if state.hover && !state.off {
        OVER.set(Some(r));
    }
    state.opened(r)
}

/// The button the pointer is on in the last picture, for a menu that what
/// it does opens later: it stands under the button that was pressed.
pub fn under_pointer() -> Option<Rect> {
    OVER.get()
}

/// Whether two places are one button's: a name beside it that is measured
/// anew moves it by a pixel or so while its menu is open, and no two
/// buttons are that near.
fn same(a: Rect, b: Rect) -> bool {
    let near = |a: i32, b: i32| (a - b).abs() <= 3;
    near(a.x, b.x) && near(a.y, b.y) && near(a.width, b.width) && near(a.height, b.height)
}

/// Whether the button at `r` opened the menu that is open: it shows lit,
/// as under the pointer, until the menu goes.
pub fn opened(r: Rect) -> bool {
    let holds = r.width > 0 && OPENED.get().is_some_and(|from| same(from, r));
    if holds {
        LIT.set(true);
    }
    holds
}

/// Whether a button that draws a face of its own shows lit: while the
/// pointer is on it, which is remembered as a shared button's is, and while
/// the menu it opened is open.
pub fn lit(r: Rect, hover: bool) -> bool {
    met(r, State::hover(hover)).hover
}

/// Whether the last picture had the open menu's button lit, as the
/// window's tests read it.
pub fn opener_lit() -> bool {
    LIT.get()
}

/// The ring round a control the keys are on: the ink at a little over
/// half strength, two points wide, just outside its edge.
pub fn ring(p: &mut Paint<'_, '_>, r: Rect, radius: f64, theme: &Theme) {
    let out = p.px(2.);
    let around = Rect { x: r.x - out, y: r.y - out, width: r.width + 2 * out, height: r.height + 2 * out };
    edge_of(p, around, radius + 2., 2., tint(theme.accent(), 0x8c));
}

/// How a control's ink is dimmed while it is off.
fn ink_of(ink: Rgb, state: State, theme: &Theme) -> Rgb {
    if !state.off {
        return ink;
    }
    let under = theme.plane(1);
    std::array::from_fn(|i| ((u16::from(ink[i]) * 4 + u16::from(under[i]) * 6) / 10) as u8)
}

/// The ink of what is drawn on a control's face beside its words, as an
/// arrow: dimmed while it is `off`.
pub fn ink(ink: Rgb, off: bool, theme: &Theme) -> Rgb {
    ink_of(ink, State::REST.off(off), theme)
}

/// The ink and style of a button's words.
fn words_ink(ink: Rgb, kind: Kind, state: State, theme: &Theme) -> (Rgb, Style) {
    if kind == Kind::Primary || kind.filled() { (ink, Style::Heading) } else { (ink_of(ink, state, theme), Style::Quiet) }
}

/// The white of the words on a filled button, in every look.
const ON_FILL: Rgb = [0xff, 0xff, 0xff];

/// The red a button that destroys or overrides is filled with: `#e5372d`
/// in the dark, the light look's danger in light.
pub fn danger_fill(theme: &Theme) -> Rgb {
    if theme.is_dark() { [0xe5, 0x37, 0x2d] } else { theme.danger() }
}

/// A button whose end, `more` wide, holds a chevron that offers others
/// of its kind: two faces side by side, its words in the first and the
/// chevron in the second, parted by a line a point wide.
pub fn split(p: &mut Paint<'_, '_>, r: Rect, more: i32, words: &str, kind: Kind, state: State, theme: &Theme) {
    let main = Rect { width: r.width - more, ..r };
    let chevron = Rect { x: main.x + main.width, width: more, ..r };
    // A menu of either half lights it as the pointer on it does: its
    // chevron's, or that of the words where they ask first ("Send to…").
    let state = state.opened(chevron).opened(main).opened(r);
    button(p, r, "", None, kind, state, theme);
    let c = &theme.chrome;
    let ink = match kind {
        Kind::Primary => theme.plane(0),
        Kind::Main | Kind::DangerMain => ON_FILL,
        Kind::Danger => theme.danger(),
        Kind::Plain | Kind::Quiet => c.label,
    };
    let (ink, style) = words_ink(ink, kind, state, theme);
    p.text(main, words, style, Align::Center, ink);
    // A filled face is cut apart by a point of the page's ground. One with an
    // edge is parted by a line of that edge, which such a cut would break.
    let line = p.px(1.).max(1);
    let cut = Rect { x: chevron.x, width: line, ..chevron };
    if matches!(kind, Kind::Plain | Kind::Danger) {
        p.fill(Rect { y: cut.y + line, height: cut.height - 2 * line, ..cut }, 0., theme.edge());
    } else {
        p.fill(cut, 0., tint(theme.plane(0), 0xff));
    }
    p.sized(chevron, Icon::Down, 14., ink);
}

/// `split` with keys after its words ("Commit 2 Files ⌘↩"), in their ink a
/// quarter faded into the face as `keyed` draws them; the keys go first
/// where the first face has no room for them. Where `more` is nought it is
/// one face. Its words keep the heading's weight while it is off.
#[allow(clippy::too_many_arguments)]
pub fn split_keyed(p: &mut Paint<'_, '_>, r: Rect, more: i32, words: &str, key: &str, kind: Kind, state: State, theme: &Theme) {
    if more > 0 {
        split(p, r, more, "", kind, state, theme);
    } else {
        button(p, r, "", None, kind, state, theme);
    }
    let c = &theme.chrome;
    let main = Rect { width: r.width - more, ..r };
    let (ink, under) = match kind {
        Kind::Primary => (theme.plane(0), c.label),
        Kind::Main => (ON_FILL, theme.blue()),
        Kind::DangerMain => (ON_FILL, danger_fill(theme)),
        Kind::Danger => (theme.danger(), theme.plane(2)),
        Kind::Plain => (c.label, theme.plane(2)),
        Kind::Quiet => (c.secondary, theme.plane(1)),
    };
    // A step is named in the heading's weight, dim or not: the one that
    // waits reads as the same step.
    let (ink, _) = words_ink(ink, kind, state, theme);
    let style = Style::Heading;
    let key = if keyed_wide(words, false, key, p.scale) <= main.width { key } else { "" };
    let keys = key_wide(key, p.scale);
    let words_wide = ((style.wide(words) * p.scale).ceil() as i32).min(main.width - keys - p.px(12.)).max(0);
    let x = main.x + (main.width - words_wide - keys) / 2;
    p.text(Rect { x, width: words_wide + 1, ..main }, words, style, Align::Start, ink);
    if !key.is_empty() {
        let faded: Rgb = std::array::from_fn(|i| ((u16::from(ink[i]) * 3 + u16::from(under[i])) / 4) as u8);
        let gap = p.px(7.);
        p.text(Rect { x: x + words_wide + gap, width: keys - gap + 1, ..main }, key, Style::Message, Align::Start, faded);
    }
}

/// A control's face and edge: the second plane, lit under the pointer
/// and more when pressed; the ink's edge and ring while the keys are on it.
fn face(p: &mut Paint<'_, '_>, r: Rect, radius: f64, ground: Rgb, state: State, theme: &Theme) {
    p.fill(r, radius, tint(ground, 0xff));
    if !state.off && (state.hover || state.pressed) {
        p.fill(r, radius, theme.over());
        if state.pressed {
            p.fill(r, radius, theme.over());
        }
    }
    if state.focus {
        ring(p, r, radius, theme);
        edge(p, r, radius, tint(theme.accent(), 0xff));
    } else {
        edge(p, r, radius, theme.edge());
    }
}

/// What a button is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An edge and the control's face.
    Plain,
    /// The one a surface is for: in the label's ink, its words in the
    /// ground's.
    Primary,
    /// The one main action of a page built on the shared head (`page.rs`):
    /// the accent's blue, white words. Pages move to it one by one, each
    /// with no other blue beside it.
    Main,
    /// What destroys: red words on a plain face.
    Danger,
    /// The main action of a question that destroys or overrides ("Close
    /// Pull Request", "Squash and Merge Anyway"): red, white words.
    DangerMain,
    /// No face until the pointer is on it: a link, a cross.
    Quiet,
}

impl Kind {
    /// Whether it is filled with a colour and has white words.
    pub fn filled(self) -> bool {
        matches!(self, Kind::Main | Kind::DangerMain)
    }
}

/// `path` as it fits in `room`: whole, or its last parts after "…/"; cut
/// only at its front, so that its last part, the program's or the
/// folder's name, stays.
pub fn fit_path(path: &str, style: Style, room: i32, scale: f64) -> String {
    let fits = |words: &str| (style.wide(words) * scale).ceil() as i32 <= room;
    if fits(path) {
        return path.to_owned();
    }
    let parts: Vec<&str> = path.split('/').collect();
    if let Some(short) = (1..parts.len()).map(|from| format!("…/{}", parts[from..].join("/"))).find(|short| fits(short)) {
        return short;
    }
    // Not even its name: as much of its end as fits.
    let chars: Vec<char> = path.chars().collect();
    (1..chars.len()).map(|from| format!("…{}", chars[from..].iter().collect::<String>())).find(|short| fits(short)).unwrap_or_else(|| "…".to_owned())
}

/// How wide a button is with `words` and an icon before them.
pub fn button_wide(words: &str, icon: bool, scale_: f64) -> i32 {
    let px = |n: f64| (n * scale_).round() as i32;
    // Measured in the weight of the primary button's words, the widest.
    (Style::Heading.wide(words) * scale_).ceil() as i32 + px(22.) + if icon { px(21.) } else { 0 }
}

/// A button's words that begin with a plus: that is drawn as the icon every
/// other button has.
pub fn signed(words: &str) -> (Option<Icon>, &str) {
    words.strip_prefix("+ ").map_or((None, words), |words| (Some(Icon::Plus), words))
}

/// How wide a button is with its keys after its words ("Save ⌘↩"); as
/// `button_wide` where it has none.
pub fn keyed_wide(words: &str, icon: bool, key: &str, scale_: f64) -> i32 {
    button_wide(words, icon, scale_) + key_wide(key, scale_)
}

/// The room keys take after a button's words, with the gap before them.
fn key_wide(key: &str, scale_: f64) -> i32 {
    if key.is_empty() { 0 } else { (Style::Message.wide(key) * scale_).ceil() as i32 + (7. * scale_).round() as i32 }
}

/// How wide a small button with `words` is.
pub fn small_wide(words: &str, scale_: f64) -> i32 {
    (scale::DIM.wide(words) * scale_).ceil() as i32 + (18. * scale_).round() as i32
}

/// A button on a line that says what goes on over a page: 24 points high,
/// 12-point words.
pub fn small(p: &mut Paint<'_, '_>, r: Rect, words: &str, state: State, theme: &Theme) {
    let state = met(r, state);
    face(p, r, scale::HIGHLIGHT, theme.plane(2), state, theme);
    p.text(r, words, scale::DIM, Align::Center, ink_of(theme.chrome.label, state, theme));
}

/// How wide a small button is with `words` and their keys after them.
pub fn small_keyed_wide(words: &str, key: &str, scale_: f64) -> i32 {
    small_wide(words, scale_) + key_wide(key, scale_)
}

/// A small button with its keys after its words, in their ink a quarter
/// faded into its face, where it has room for them.
pub fn small_keyed(p: &mut Paint<'_, '_>, r: Rect, words: &str, key: &str, state: State, theme: &Theme) {
    if key.is_empty() || small_keyed_wide(words, key, p.scale) > r.width {
        return small(p, r, words, state, theme);
    }
    let (state, under) = (met(r, state), theme.plane(2));
    face(p, r, scale::HIGHLIGHT, under, state, theme);
    let ink = ink_of(theme.chrome.label, state, theme);
    let (wide, keys) = ((scale::DIM.wide(words) * p.scale).ceil() as i32, key_wide(key, p.scale));
    let x = r.x + (r.width - wide - keys) / 2;
    p.text(Rect { x, width: wide + 1, ..r }, words, scale::DIM, Align::Start, ink);
    let faded: Rgb = std::array::from_fn(|i| ((u16::from(ink[i]) * 3 + u16::from(under[i])) / 4) as u8);
    let gap = p.px(7.);
    p.text(Rect { x: x + wide + gap, width: keys - gap + 1, ..r }, key, Style::Message, Align::Start, faded);
}

/// The keys of Return and of ⌘Return as a button shows them after its
/// words, written as the menus of this computer write them.
pub const RETURN_KEY: &str = "↩";
pub const COMMAND_RETURN_KEY: &str = if cfg!(target_os = "linux") { "Ctrl+↩" } else { "⌘↩" };

/// A button: 28 points high, 13-point words.
pub fn button(p: &mut Paint<'_, '_>, r: Rect, words: &str, icon: Option<Icon>, kind: Kind, state: State, theme: &Theme) {
    keyed(p, r, words, icon, "", kind, state, theme);
}

/// A button with its keys after its words, in their ink a quarter faded
/// into the face ("Save ⌘↩", the blue's in white): the keys go first where
/// the button has no room for them.
#[allow(clippy::too_many_arguments)]
pub fn keyed(p: &mut Paint<'_, '_>, r: Rect, words: &str, icon: Option<Icon>, key: &str, kind: Kind, state: State, theme: &Theme) {
    let c = &theme.chrome;
    let radius = scale::CONTROL;
    let state = met(r, state);
    let ink = match kind {
        Kind::Plain => c.label,
        Kind::Primary => theme.plane(0),
        Kind::Main | Kind::DangerMain => ON_FILL,
        Kind::Danger => theme.danger(),
        Kind::Quiet => if state.hover { c.label } else { c.secondary },
    };
    let under = match kind {
        Kind::Plain | Kind::Danger => {
            face(p, r, radius, theme.plane(2), state, theme);
            theme.plane(2)
        }
        Kind::Primary | Kind::Main | Kind::DangerMain => {
            let fill = match kind {
                Kind::Main => theme.blue(),
                Kind::DangerMain => danger_fill(theme),
                _ => c.label,
            };
            let lit = if state.pressed { 0xc8 } else if state.hover && !state.off { 0xe6 } else { 0xff };
            p.fill(r, radius, tint(fill, if state.off { 0x66 } else { lit }));
            if state.focus {
                ring(p, r, radius, theme);
            }
            fill
        }
        Kind::Quiet => {
            if !state.off && (state.hover || state.pressed) {
                p.fill(r, radius, theme.over());
            }
            if state.focus {
                ring(p, r, radius, theme);
            }
            theme.plane(1)
        }
    };
    let (ink, style) = words_ink(ink, kind, state, theme);
    let key = if keyed_wide(words, icon.is_some(), key, p.scale) <= r.width { key } else { "" };
    if icon.is_none() && key.is_empty() {
        p.text(r, words, style, Align::Center, ink);
        return;
    }
    let words_wide = (style.wide(words) * p.scale).ceil() as i32;
    let icon_wide = if icon.is_some() { p.px(15.) + p.px(6.) } else { 0 };
    let keys = key_wide(key, p.scale);
    let x = r.x + (r.width - icon_wide - words_wide - keys) / 2;
    if let Some(icon) = icon {
        p.sized(Rect { x, width: p.px(15.), ..r }, icon, 15., ink);
    }
    let words_at = if icon.is_some() { x + p.px(21.) } else { x };
    p.text(Rect { x: words_at, width: words_wide + 1, ..r }, words, style, Align::Start, ink);
    if !key.is_empty() {
        let faded: Rgb = std::array::from_fn(|i| ((u16::from(ink[i]) * 3 + u16::from(under[i])) / 4) as u8);
        let gap = p.px(7.);
        p.text(Rect { x: words_at + words_wide + gap, width: keys - gap + 1, ..r }, key, Style::Message, Align::Start, faded);
    }
}

/// How wide a select is that shows `value`.
pub fn select_wide(value: &str, scale_: f64) -> i32 {
    let px = |n: f64| (n * scale_).round() as i32;
    (Style::Quiet.wide(value) * scale_).ceil() as i32 + px(11. + 8. + 12. + 8.)
}

/// A select: its value and a chevron, opening a menu under it.
pub fn select(p: &mut Paint<'_, '_>, r: Rect, value: &str, state: State, theme: &Theme) {
    let c = &theme.chrome;
    let state = state.opened(r);
    face(p, r, scale::CONTROL, theme.plane(2), state, theme);
    let words = Rect { x: r.x + p.px(11.), width: r.width - p.px(11. + 8. + 12. + 8.) + 1, ..r };
    p.text(words, value, Style::Quiet, Align::Start, ink_of(c.label, state, theme));
    p.sized(Rect { x: r.x + r.width - p.px(8. + 12.), width: p.px(12.), ..r }, Icon::Down, 12., c.tertiary);
}

/// How wide a select is that shows `value` and a count after it.
pub fn select_counted_wide(value: &str, count: usize, scale_: f64) -> i32 {
    let px = |n: f64| (n * scale_).round() as i32;
    select_wide(value, scale_) + if count > 0 { count_pill_wide(count, scale_) + px(8.) } else { 0 }
}

fn count_pill_wide(count: usize, scale_: f64) -> i32 {
    (Style::Count.wide(&count.to_string()) * scale_).ceil() as i32 + (12. * scale_).round() as i32
}

/// A select with a count in a pill after its value ("Notes 1 ⌄", "Review
/// 2 ⌄"); none where the count is nought.
pub fn select_counted(p: &mut Paint<'_, '_>, r: Rect, value: &str, count: usize, state: State, theme: &Theme) {
    let c = &theme.chrome;
    select(p, r, "", state, theme);
    let words_w = (Style::Quiet.wide(value) * p.scale).ceil() as i32;
    let x = r.x + p.px(11.);
    p.text(Rect { x, width: words_w + 1, ..r }, value, Style::Quiet, Align::Start, ink_of(c.label, state, theme));
    if count > 0 {
        let w = count_pill_wide(count, p.scale);
        let high = p.px(16.);
        let pill = Rect { x: x + words_w + p.px(8.), y: r.y + (r.height - high) / 2, width: w, height: high };
        p.fill(pill, 8., tint(c.label, if theme.is_dark() { 0x1c } else { 0x14 }));
        p.text(pill, &count.to_string(), Style::Count, Align::Center, c.secondary);
    }
}

/// Where the segments of a segmented control of `words` lie, its right
/// end at `right` and its middle at `mid`: the whole, then each.
pub fn segments(words: &[&str], right: i32, mid: i32, scale_: f64) -> (Rect, Vec<Rect>) {
    let px = |n: f64| (n * scale_).round() as i32;
    let widths: Vec<i32> = words.iter().map(|word| (Style::Quiet.wide(word) * scale_).ceil() as i32 + px(22.)).collect();
    let pad = px(2.) + px(1.);
    let whole_w = widths.iter().sum::<i32>() + 2 * pad;
    let high = px(scale::SEGMENT_HIGH) + 2 * pad;
    let whole = Rect { x: right - whole_w, y: mid - high / 2, width: whole_w, height: high };
    let mut x = whole.x + pad;
    let each = widths
        .iter()
        .map(|&w| {
            let r = Rect { x, y: whole.y + pad, width: w, height: px(scale::SEGMENT_HIGH) };
            x += w;
            r
        })
        .collect();
    (whole, each)
}

/// The ground the segments of a segmented control stand in.
pub fn segment_ground(p: &mut Paint<'_, '_>, whole: Rect, theme: &Theme) {
    p.fill(whole, 8., theme.chrome.tile);
}

/// The chosen segment, raised from its control's ground: white on a light
/// theme, as what lies on the window is there, with an edge to part them.
pub fn segment_chosen(p: &mut Paint<'_, '_>, r: Rect, theme: &Theme) {
    let c = &theme.chrome;
    p.fill(Rect { y: r.y + p.px(1.), ..r }, scale::HIGHLIGHT, tint([0; 3], 0x20));
    p.fill(r, scale::HIGHLIGHT, tint(if theme.is_dark() { c.chosen } else { c.card }, 0xff));
    if !theme.is_dark() {
        edge(p, r, scale::HIGHLIGHT, theme.edge());
    }
}

/// A segmented control: the chosen one raised from the ground of all.
#[allow(clippy::too_many_arguments)]
pub fn segmented(p: &mut Paint<'_, '_>, whole: Rect, each: &[Rect], words: &[&str], chosen: Option<usize>, hover: Option<usize>, state: State, theme: &Theme) {
    let c = &theme.chrome;
    segment_ground(p, whole, theme);
    if state.focus {
        ring(p, whole, 8., theme);
    }
    for (at, (r, word)) in each.iter().zip(words).enumerate() {
        let on = chosen == Some(at);
        if on {
            segment_chosen(p, *r, theme);
        } else if hover == Some(at) && !state.off {
            p.fill(*r, scale::HIGHLIGHT, theme.over());
        }
        let ink = if on || hover == Some(at) { c.label } else { c.secondary };
        p.text(*r, word, Style::Quiet, Align::Center, ink_of(ink, state, theme));
    }
}

/// A switch of the drawing's size, its middle at `mid` and its right end
/// at `right`.
pub fn switch_at(right: i32, mid: i32, scale_: f64) -> Rect {
    let px = |n: f64| (n * scale_).round() as i32;
    let (w, h) = (px(scale::SWITCH.0), px(scale::SWITCH.1));
    Rect { x: right - w, y: mid - h / 2, width: w, height: h }
}

/// A switch: a neutral track while off, the ink's only while on.
pub fn switch(p: &mut Paint<'_, '_>, r: Rect, on: bool, state: State, theme: &Theme) {
    let c = &theme.chrome;
    let radius = f64::from(r.height) / p.scale / 2.;
    if state.focus {
        ring(p, r, radius, theme);
    }
    let alpha = if state.off { 0x66 } else { 0xff };
    if on {
        let ink = theme.accent();
        p.fill(r, radius, tint(ink, alpha));
        if state.hover && !state.off {
            p.fill(r, radius, [0xff, 0xff, 0xff, 0x14]);
        }
    } else {
        p.fill(r, radius, theme.over());
        if state.hover && !state.off {
            p.fill(r, radius, theme.over());
        }
        edge(p, r, radius, theme.strong_edge());
    }
    let knob = p.px(scale::KNOB);
    let gap = (r.height - knob) / 2;
    let x = if on { r.x + r.width - gap - knob } else { r.x + gap };
    let ink = if on { [0xff, 0xff, 0xff] } else { c.secondary };
    let wide = if state.pressed && !state.off { p.px(2.) } else { 0 };
    let x = if on { x - wide } else { x };
    p.fill(Rect { x, y: r.y + gap, width: knob + wide, height: knob }, scale::KNOB / 2., tint(ink, alpha));
}

/// Where a stepper's parts lie, its right end at `right`: less, the
/// value, more.
pub fn stepper_at(right: i32, mid: i32, scale_: f64) -> (Rect, Rect, Rect) {
    let px = |n: f64| (n * scale_).round() as i32;
    let high = px(scale::CONTROL_HIGH);
    let y = mid - high / 2;
    let more = Rect { x: right - px(28.), y, width: px(28.), height: high };
    let value = Rect { x: more.x - px(34.), y, width: px(34.), height: high };
    let less = Rect { x: value.x - px(28.), y, width: px(28.), height: high };
    (less, value, more)
}

/// A stepper: one control with less and more at its ends and the value
/// between lines.
pub fn stepper(p: &mut Paint<'_, '_>, (less, value, more): (Rect, Rect, Rect), shown: &str, over: Option<bool>, state: State, theme: &Theme) {
    let c = &theme.chrome;
    let whole = Rect { x: less.x, y: less.y, width: more.x + more.width - less.x, height: less.height };
    face(p, whole, scale::CONTROL, theme.plane(2), State { hover: false, pressed: false, ..state }, theme);
    for (r, more_side) in [(less, false), (more, true)] {
        if over == Some(more_side) && !state.off {
            let inner = Rect { x: r.x + p.px(2.), y: r.y + p.px(2.), width: r.width - p.px(4.), height: r.height - p.px(4.) };
            p.fill(inner, 5., theme.over());
        }
        let lit = over == Some(more_side);
        p.text(r, if more_side { "+" } else { "−" }, Style::Quiet, Align::Center, ink_of(if lit { c.label } else { c.secondary }, state, theme));
    }
    let line = p.px(1.).max(1);
    p.fill(Rect { x: value.x, width: line, ..value }, 0., theme.edge());
    p.fill(Rect { x: value.x + value.width - line, width: line, ..value }, 0., theme.edge());
    p.text(value, shown, Style::Title, Align::Center, ink_of(c.label, state, theme));
}

/// A text field's face: the ground's plane, sunk below what it lies on,
/// an edge, the ink's edge and ring while it has the keys. What it says
/// goes inside the rectangle given back.
pub fn field(p: &mut Paint<'_, '_>, r: Rect, state: State, theme: &Theme) -> Rect {
    let ground = theme.plane(0);
    let ground = if theme.is_dark() && !theme.is_black() {
        std::array::from_fn(|i| (u16::from(ground[i]) * 82 / 100) as u8)
    } else {
        ground
    };
    face(p, r, scale::CONTROL, ground, State { hover: false, pressed: false, ..state }, theme);
    Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..r }
}

/// A search field: a lens, what is typed or its hint, and its key at the
/// end in a cap. Gives back where what is typed goes.
pub fn search(p: &mut Paint<'_, '_>, r: Rect, hint: &str, typed: bool, key: &str, state: State, theme: &Theme) -> Rect {
    let c = &theme.chrome;
    face(p, r, scale::CONTROL, theme.plane(if theme.is_dark() { 0 } else { 2 }), State { hover: false, pressed: false, ..state }, theme);
    p.sized(Rect { x: r.x + p.px(9.), width: p.px(14.), ..r }, Icon::Search, 14., c.tertiary);
    let mut end = r.x + r.width - p.px(6.);
    if !key.is_empty() && !typed {
        end = caps(p, end, r.y + r.height / 2, &[key], theme) - p.px(6.);
    }
    let text = Rect { x: r.x + p.px(30.), width: end - r.x - p.px(30.), ..r };
    if !typed {
        p.text(text, hint, Style::Quiet, Align::Start, c.tertiary);
    }
    text
}

/// Where what is typed stands in the search field at `r`.
pub fn search_words(r: Rect, scale_: f64) -> Rect {
    let px = |n: f64| (n * scale_).round() as i32;
    Rect { x: r.x + px(30.), width: r.width - px(6.) - px(30.), ..r }
}

/// How large a key's cap is: in a row of a page, or inside a menu, a
/// tooltip or a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Row,
    Small,
}

impl Cap {
    fn high(self) -> f64 {
        match self {
            Cap::Row => 20.,
            Cap::Small => scale::CAP_HIGH,
        }
    }
    fn style(self) -> Style {
        match self {
            Cap::Row => Style::Message,
            Cap::Small => Style::Count,
        }
    }
    fn radius(self) -> f64 {
        match self {
            Cap::Row => 5.,
            Cap::Small => 4.,
        }
    }
}

/// How wide the caps of `keys` are, side by side.
pub fn caps_wide(keys: &[&str], cap: Cap, scale_: f64) -> i32 {
    let px = |n: f64| (n * scale_).round() as i32;
    keys.iter().map(|key| cap_wide(key, cap, scale_) + px(4.)).sum::<i32>() - if keys.is_empty() { 0 } else { px(4.) }
}

fn cap_wide(key: &str, cap: Cap, scale_: f64) -> i32 {
    let px = |n: f64| (n * scale_).round() as i32;
    ((cap.style().wide(key) * scale_).ceil() as i32 + px(10.)).max(px(cap.high()))
}

/// Keys in small caps, the last ending at `end`, their middle at `mid`:
/// where the first begins.
pub fn caps(p: &mut Paint<'_, '_>, end: i32, mid: i32, keys: &[&str], theme: &Theme) -> i32 {
    caps_in(p, end, mid, keys, Cap::Small, theme)
}

/// Keys in caps of a size: a faint face and an edge, the key in the
/// second ink. The one cap every screen draws a key with.
pub fn caps_in(p: &mut Paint<'_, '_>, end: i32, mid: i32, keys: &[&str], cap: Cap, theme: &Theme) -> i32 {
    let c = &theme.chrome;
    let high = p.px(cap.high());
    let mut x = end;
    for key in keys.iter().rev() {
        let w = cap_wide(key, cap, p.scale);
        let r = Rect { x: x - w, y: mid - high / 2, width: w, height: high };
        p.fill(r, cap.radius(), theme.over());
        edge(p, r, cap.radius(), theme.edge());
        p.text(r, key, cap.style(), Align::Center, c.secondary);
        x = r.x - p.px(4.);
    }
    x + p.px(4.)
}

/// A check box of the drawing's size, its middle at `mid`.
pub fn check(p: &mut Paint<'_, '_>, r: Rect, on: bool, state: State, theme: &Theme) {
    if on {
        if state.focus {
            ring(p, r, 4., theme);
        }
        p.fill(r, 4., tint(theme.blue(), if state.off { 0x66 } else { 0xff }));
        p.sized(r, Icon::Check, 11., ON_FILL);
    } else {
        face(p, r, 4., theme.plane(2), state, theme);
        if !state.focus {
            edge(p, r, 4., theme.strong_edge());
        }
    }
}

/// A check box of the drawing's size whose thing is in it in part: the
/// ink's fill and a white dash, as a list's tick for a file staged down to
/// some of its lines.
pub fn check_part(p: &mut Paint<'_, '_>, r: Rect, state: State, theme: &Theme) {
    if state.focus {
        ring(p, r, 4., theme);
    }
    p.fill(r, 4., tint(theme.blue(), if state.off { 0x66 } else { 0xff }));
    let (wide, high) = (p.px(8.), p.px(1.5).max(1));
    p.fill(Rect { x: r.x + (r.width - wide) / 2, y: r.y + (r.height - high) / 2, width: wide, height: high }, 1., tint(ON_FILL, 0xff));
}

/// A tooltip under or over `anchor`: the name, and its key in a cap.
/// Never out of the window.
pub fn tooltip(p: &mut Paint<'_, '_>, size: (usize, usize), anchor: Rect, name: &str, key: &str, theme: &Theme) -> Rect {
    let c = &theme.chrome;
    // A tip of several lines has them one under the other.
    let lines: Vec<&str> = name.lines().collect();
    let words = lines.iter().map(|line| (Style::Message.wide(line) * p.scale).ceil() as i32).max().unwrap_or(0);
    let keys = if key.is_empty() { 0 } else { cap_wide(key, Cap::Small, p.scale) + p.px(8.) };
    let (w, h) = (size.0 as i32, size.1 as i32);
    let width = (words + keys + p.px(16.)).min(w - p.px(8.)).max(0);
    let high = p.px(26.) + p.px(16.) * (lines.len().max(1) as i32 - 1);
    let below = anchor.y + anchor.height + p.px(6.);
    let y = if below + high <= h - p.px(4.) { below } else { (anchor.y - p.px(6.) - high).max(p.px(4.)) };
    let x = crate::between(anchor.x + anchor.width / 2 - width / 2, p.px(4.), (w - width - p.px(4.)).max(p.px(4.)));
    let r = Rect { x, y, width, height: high };
    float(p, r, Float::Tooltip, theme);
    for (i, line) in lines.iter().enumerate() {
        let at = Rect { x: r.x + p.px(8.), y: r.y + p.px(5.) + p.px(16.) * i as i32, width: (words + 1).min(r.width - p.px(16.) - keys), height: p.px(16.) };
        p.text(at, line, Style::Message, Align::Start, c.label);
    }
    if !key.is_empty() {
        caps(p, r.x + r.width - p.px(5.), r.y + r.height / 2, &[key], theme);
    }
    r
}

/// What a toast says, and what it offers.
pub struct Toast<'a> {
    pub icon: Option<(Icon, Rgb)>,
    pub words: &'a str,
    /// An action at its end, as Undo.
    pub action: Option<&'a str>,
}

/// How high a toast with one line is, in points; what each line more adds,
/// and the most it has.
const TOAST: f64 = 36.;
const TOAST_LINE: f64 = 18.;
const TOAST_LINES: usize = 6;

/// How wide a toast is with its words on one line.
pub fn toast_wide(toast: &Toast<'_>, scale_: f64) -> i32 {
    let px = |n: f64| (n * scale_).round() as i32;
    let words = (Style::Quiet.wide(toast.words) * scale_).ceil() as i32;
    let action = toast.action.map_or(0, |a| (Style::Heading.wide(a) * scale_).ceil() as i32 + px(12.));
    px(13.) + if toast.icon.is_some() { px(15. + 10.) } else { 0 } + words + action + px(12.)
}

/// How high a toast is that is `width` pixels wide: words with no room on
/// one line go on to the next, and are not cut.
pub fn toast_high(toast: &Toast<'_>, width: i32, scale_: f64) -> i32 {
    let px = |n: f64| (n * scale_).round() as i32;
    let room = width - (toast_wide(&Toast { words: "", icon: toast.icon, action: toast.action }, scale_));
    let lines = crate::app::tasks_page::lines_of(toast.words, Style::Quiet, room, TOAST_LINES, scale_).len().max(1);
    px(TOAST) + px(TOAST_LINE) * (lines as i32 - 1)
}

/// A toast at `r`: its icon, its words, on as many lines as it is high for,
/// and its action, in the ink's text. Gives back where the action is.
pub fn toast(p: &mut Paint<'_, '_>, r: Rect, toast: &Toast<'_>, over_action: bool, theme: &Theme) -> Option<Rect> {
    let c = &theme.chrome;
    float(p, r, Float::Toast, theme);
    let more = ((r.height - p.px(TOAST)) / p.px(TOAST_LINE).max(1)).max(0);
    let first = Rect { height: r.height - more * p.px(TOAST_LINE), ..r };
    let mut x = r.x + p.px(13.);
    if let Some((icon, ink)) = toast.icon {
        p.sized(Rect { x, width: p.px(15.), ..first }, icon, 15., ink);
        x += p.px(25.);
    }
    let room = toast.action.map_or(r.x + r.width - p.px(12.), |a| r.x + r.width - p.px(12.) - (Style::Heading.wide(a) * p.scale).ceil() as i32 - p.px(12.));
    let lines = if more > 0 { crate::app::tasks_page::lines_of(toast.words, Style::Quiet, room - x, more as usize + 1, p.scale) } else { vec![toast.words.to_owned()] };
    for (n, line) in lines.iter().enumerate() {
        let words = (Style::Quiet.wide(line) * p.scale).ceil() as i32;
        let at = Rect { x, y: first.y + p.px(TOAST_LINE) * n as i32, width: words.min(room - x) + 1, height: first.height };
        p.text(at, line, Style::Quiet, Align::Start, c.label);
    }
    let action = toast.action?;
    let w = (Style::Heading.wide(action) * p.scale).ceil() as i32;
    let at = Rect { x: r.x + r.width - p.px(12.) - w, width: w + 1, ..r };
    let ink = if over_action { c.label } else { link_ink(theme) };
    p.text(at, action, Style::Heading, Align::Start, ink);
    Some(Rect { x: at.x - p.px(6.), width: at.width + p.px(12.), ..r })
}

/// The ink of an action written as words, as a toast's Undo: the accent,
/// lighter on a dark ground to be read there.
pub fn link_ink(theme: &Theme) -> Rgb {
    if theme.is_dark() { [0x7f, 0xa0, 0xff] } else { theme.accent() }
}

/// A dialog's face, 420 points wide and as high as `high`, in the middle
/// of the window over its scrim: where it is.
pub fn dialog_at(size: (usize, usize), high: i32, scale_: f64) -> Rect {
    let px = |n: f64| (n * scale_).round() as i32;
    let (w, h) = (size.0 as i32, size.1 as i32);
    let width = px(420.).min(w - 2 * px(16.)).max(0);
    // A low window keeps a little of itself round it, never the answers.
    let height = high.min(h - 2 * px(8.)).max(0);
    Rect { x: (w - width) / 2, y: ((h - height) * 2 / 5).max(px(8.)), width, height }
}

/// Where an empty pane's state lies in `r`: its icon, its sentence in up
/// to three lines, and its one button, all in the pane's middle.
pub struct Empty {
    pub icon: Rect,
    pub lines: Vec<(Rect, String)>,
    pub button: Option<Rect>,
}

/// A sentence in lines of at most `room` pixels, broken at its spaces: the
/// last of `most` has all the rest.
fn broken(sentence: &str, style: Style, room: i32, most: usize, scale_: f64) -> Vec<String> {
    let fits = |line: &str| (style.wide(line) * scale_).ceil() as i32 <= room;
    let mut lines: Vec<String> = Vec::new();
    for word in sentence.split(' ') {
        let full = lines.len() >= most;
        match lines.last_mut() {
            Some(line) if full || fits(&format!("{line} {word}")) => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// The one empty state, laid out in `r`: what `empty` draws, and where its
/// button is pressed.
pub fn empty_at(r: Rect, words: &str, button: Option<&str>, scale_: f64) -> Empty {
    let px = |n: f64| (n * scale_).round() as i32;
    let room = crate::between(r.width - px(48.), 0, px(380.));
    let lines = broken(words, Style::Quiet, room, 3, scale_);
    let (icon_high, line) = (px(28.), px(19.));
    let under = if button.is_some() { px(16.) + px(scale::CONTROL_HIGH) } else { 0 };
    let high = icon_high + px(12.) + line * lines.len() as i32 + under;
    let mut y = r.y + ((r.height - high) / 2).max(0);
    let icon = Rect { x: r.x + (r.width - icon_high) / 2, y, width: icon_high, height: icon_high };
    y += icon_high + px(12.);
    let x = r.x + (r.width - room) / 2;
    let lines = lines
        .into_iter()
        .map(|text| {
            let at = Rect { x, y, width: room, height: line };
            y += line;
            (at, text)
        })
        .collect();
    let button = button.map(|words| {
        let w = button_wide(words, false, scale_);
        Rect { x: r.x + (r.width - w) / 2, y: y + px(16.), width: w, height: px(scale::CONTROL_HIGH) }
    });
    Empty { icon, lines, button }
}

/// An empty pane's one state, in its middle: an icon, one sentence in the
/// second ink (the danger's only where something failed: no remote or no
/// agent is none), and at most one button. Gives back where its button is.
pub fn empty(p: &mut Paint<'_, '_>, r: Rect, icon: Icon, words: &str, failed: bool, button: Option<(&str, State)>, theme: &Theme) -> Option<Rect> {
    let c = &theme.chrome;
    let at = empty_at(r, words, button.map(|(words, _)| words), p.scale);
    p.sized(at.icon, icon, 24., c.tertiary);
    let ink = if failed { theme.danger() } else { c.secondary };
    for (line, text) in &at.lines {
        p.text(*line, text, Style::Quiet, Align::Center, ink);
    }
    if let (Some(b), Some((words, state))) = (at.button, button) {
        self::button(p, b, words, None, Kind::Plain, state, theme);
    }
    at.button
}

/// Where an empty list's words lie that say more than that it is empty:
/// that in up to two lines, and under it a sentence after the other.
pub struct Told {
    pub head: Vec<(Rect, String)>,
    pub lines: Vec<(Rect, String)>,
    /// How high they are, with the air over them and under them.
    pub high: i32,
}

/// These words from the top of `r`, which is as high as there is room: a
/// sentence with no room for all its lines is cut short, and those after it
/// are left out. None where there is nothing to say, or no room to.
pub fn told_at(r: Rect, head: &str, sentences: &[String], scale_: f64) -> Option<Told> {
    let px = |n: f64| (n * scale_).round() as i32;
    let room = (r.width - px(48.)).max(0);
    let head = broken(head, Style::Strong, room, 2, scale_);
    let (above, tall, line) = (r.y + px(17.5), px(20.), px(18.));
    let top = above + tall * head.len() as i32 + px(4.5);
    let most = (r.y + r.height - px(10.) - top).max(0) / line;
    let mut lines: Vec<String> = Vec::new();
    for sentence in sentences {
        let left = most as usize - lines.len();
        if left > 0 {
            lines.extend(broken(sentence, Style::Quiet, room, left, scale_));
        }
    }
    if lines.is_empty() {
        return None;
    }
    let high = (top + line * lines.len() as i32 + px(22.) - r.y).min(r.height);
    let placed = |lines: Vec<String>, top: i32, height: i32| {
        let at = |n: usize| Rect { x: r.x + (r.width - room) / 2, y: top + height * n as i32, width: room, height };
        lines.into_iter().enumerate().map(|(n, text)| (at(n), text)).collect()
    };
    Some(Told { head: placed(head, above, tall), lines: placed(lines, top, line), high })
}

/// Those words: the first in the ink of a row's name, the rest in the
/// second.
pub fn told(p: &mut Paint<'_, '_>, at: &Told, theme: &Theme) {
    let c = &theme.chrome;
    for (line, text) in &at.head {
        p.text(*line, text, Style::Strong, Align::Center, c.label);
    }
    for (line, text) in &at.lines {
        p.text(*line, text, Style::Quiet, Align::Center, c.secondary);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::{DARK, LIGHT, OLED};
    use crate::app::windows::{Own, enter};

    /// Two windows can have a button at the same place: the one whose menu
    /// is open in the first is not lit in the second, and the one under the
    /// pointer there is none of the first's.
    #[test]
    fn a_menu_open_in_one_window_lights_no_button_in_another() {
        let button = Rect { x: 40, y: 8, width: 60, height: 26 };
        let (one, other) = (Own::default(), Own::default());
        let _here = enter(&one);
        set_opened(Some(button));
        {
            let _here = enter(&other);
            assert!(!lit(button, false) && !opener_lit());
            assert!(lit(button, true) && under_pointer() == Some(button));
            set_opened(None);
        }
        assert!(!opener_lit() && under_pointer().is_none());
        assert!(lit(button, false) && opener_lit());
    }

    #[test]
    fn every_look_has_planes_that_climb_and_an_edge_that_shows() {
        let sum = |c: Rgb| c.iter().map(|&v| u32::from(v)).sum::<u32>();
        for theme in [DARK, OLED] {
            assert!(sum(theme.plane(0)) < sum(theme.plane(1)) && sum(theme.plane(1)) < sum(theme.plane(2)), "{}", theme.name);
            assert!(theme.edge()[3] >= 0x14, "{}", theme.name);
        }
        assert_eq!(OLED.shadow_ink(), None);
        assert!(DARK.shadow_ink().is_some() && LIGHT.shadow_ink().is_some());
        assert_eq!(LIGHT.plane(2), [0xff; 3]);
    }

    /// A notice wider than it may be says all its words, on further lines:
    /// why something could not be done stands at the end of them.
    #[test]
    fn a_notice_too_long_for_a_line_says_all_its_words() {
        let words = "late-box was not added. The key was refused. Check ~/.ssh/config, then try again.";
        let icon = Some((Icon::Problem, [0; 3]));
        let whole = Toast { icon, words, action: None };
        let one = toast_wide(&whole, 2.);
        // As wide as its words: one line. Narrower: more, each inside it.
        for (width, more) in [(one, false), (one * 2 / 3, true), (one / 2, true)] {
            let r = Rect { x: 0, y: 0, width, height: toast_high(&whole, width, 2.) };
            assert_eq!(r.height > 72, more, "{width}");
            let mut marks = Vec::new();
            toast(&mut Paint { marks: &mut marks, scale: 2. }, r, &whole, false, &DARK);
            let lines: Vec<(&str, i32, i32, i32)> = marks.iter().filter_map(|m| if let Mark::Label { text, x, y, width, .. } = m { Some((text.as_ref(), *x, *y, i32::from(*width))) } else { None }).collect();
            assert_eq!(lines.iter().map(|line| line.0).collect::<Vec<_>>().join(" "), words);
            for (text, x, y, wide) in lines {
                assert!((Style::Quiet.wide(text) * 2.) as i32 <= wide && x + wide <= r.width && y > 0 && y < r.height, "{text} at {x} {y} {wide} in {r:?}");
            }
        }
        // With more to say than there is room for, and a word at its end.
        let long = Toast { icon: None, words: &words.repeat(TOAST_LINES * 3), action: Some("Undo") };
        let r = Rect { x: 0, y: 0, width: one / 2, height: toast_high(&long, one / 2, 2.) };
        let mut marks = Vec::new();
        let undo = toast(&mut Paint { marks: &mut marks, scale: 2. }, r, &long, false, &DARK).unwrap();
        let ends: Vec<i32> = marks.iter().filter_map(|m| if let Mark::Label { text, x, width, .. } = m { (text != "Undo").then_some(*x + i32::from(*width)) } else { None }).collect();
        assert!(ends.len() == TOAST_LINES && ends.iter().all(|&end| end <= undo.x + 14), "{ends:?} {undo:?}");
    }

    #[test]
    fn a_chosen_segment_is_raised_from_its_ground_in_every_look_and_a_split_button_keeps_its_edge_whole() {
        let sum = |c: [u8; 4]| c[..3].iter().map(|&v| u32::from(v)).sum::<u32>();
        for theme in [DARK, OLED, LIGHT] {
            let mut marks = Vec::new();
            let (whole, each) = segments(&["Chat", "Terminal"], 400, 40, 2.);
            segmented(&mut Paint { marks: &mut marks, scale: 2. }, whole, &each, &["Chat", "Terminal"], Some(0), None, State::REST, &theme);
            let face = |r: Rect| marks.iter().rev().find_map(|m| match m {
                Mark::Rect { x, y, width, height, color, .. } if (*x, *y, i32::from(*width), i32::from(*height)) == (r.x, r.y, r.width, r.height) => Some(*color),
                _ => None,
            });
            // The chosen one is opaque and lighter than the page; the other
            // is the ground alone.
            let raised = face(each[0]).unwrap();
            assert!(raised[3] == 0xff && sum(raised) >= sum(tint(theme.plane(1), 0xff)), "{} {raised:?}", theme.name);
            assert!(face(whole).is_some() && face(each[1]).is_none(), "{}", theme.name);
            // The line between a split button's halves is inside its edge
            // where it has one, and cuts through where it is filled.
            let r = Rect { x: 0, y: 0, width: 300, height: 56 };
            for (kind, inside) in [(Kind::Plain, true), (Kind::Main, false)] {
                let mut marks = Vec::new();
                split(&mut Paint { marks: &mut marks, scale: 2. }, r, 60, "Commit", kind, State::REST.off(true), &theme);
                let line = marks.iter().find_map(|m| match m {
                    Mark::Rect { x: 240, y, width: 2, height, .. } => Some((*y, i32::from(*height))),
                    _ => None,
                });
                assert_eq!(line, Some(if inside { (2, 52) } else { (0, 56) }), "{} {kind:?}", theme.name);
            }
        }
    }

    #[test]
    fn a_tooltip_never_leaves_the_window() {
        let mut marks = Vec::new();
        let mut p = Paint { marks: &mut marks, scale: 2. };
        for anchor in [Rect { x: 0, y: 0, width: 40, height: 40 }, Rect { x: 1300, y: 1650, width: 40, height: 40 }] {
            let r = tooltip(&mut p, (1360, 1700), anchor, "Split the Terminal Right", "⌘D", &DARK);
            assert!(r.x >= 0 && r.y >= 0 && r.x + r.width <= 1360 && r.y + r.height <= 1700, "{r}");
        }
    }

    /// The fills and the words a button was drawn with.
    fn drawn(kind: Kind, state: State, theme: &Theme) -> (Vec<Rgba>, Vec<Rgb>) {
        let mut marks = Vec::new();
        let mut p = Paint { marks: &mut marks, scale: 2. };
        button(&mut p, Rect { x: 10, y: 10, width: 200, height: 56 }, "Merge", None, kind, state, theme);
        let fills = marks.iter().filter_map(|mark| if let Mark::Rect { color, .. } = mark { Some(*color) } else { None }).collect();
        let words = marks.iter().filter_map(|mark| if let Mark::Label { color, .. } = mark { Some(*color) } else { None }).collect();
        (fills, words)
    }

    #[test]
    fn the_main_action_is_the_blue_with_white_words_in_every_look_and_what_destroys_is_red() {
        for theme in [DARK, LIGHT, OLED] {
            let (fills, words) = drawn(Kind::Main, State::REST, &theme);
            assert_eq!(fills, vec![tint(theme.blue(), 0xff)], "{}", theme.name);
            assert_eq!(words, vec![[0xff; 3]], "{}", theme.name);
            // Under the pointer, pressed and off, the same blue less or more.
            for (state, alpha) in [(State::hover(true), 0xe6), (State { pressed: true, ..State::REST }, 0xc8), (State::REST.off(true), 0x66)] {
                assert_eq!(drawn(Kind::Main, state, &theme).0, vec![tint(theme.blue(), alpha)], "{} {state:?}", theme.name);
            }
            // The pages not yet moved keep their answer in the label's ink,
            // its words in the ground's: no second blue beside a main one.
            let (fills, words) = drawn(Kind::Primary, State::REST, &theme);
            assert_eq!(fills, vec![tint(theme.chrome.label, 0xff)], "{}", theme.name);
            assert_eq!(words, vec![theme.plane(0)], "{}", theme.name);
            let (fills, words) = drawn(Kind::DangerMain, State::REST, &theme);
            assert_eq!(fills, vec![tint(danger_fill(&theme), 0xff)], "{}", theme.name);
            assert_eq!(words, vec![[0xff; 3]], "{}", theme.name);
            // Danger stays red words on a plain face.
            assert_eq!(drawn(Kind::Danger, State::REST, &theme).1, vec![theme.danger()], "{}", theme.name);
        }
    }

    #[test]
    fn whatever_draws_a_button_lights_it_while_the_menu_it_opened_is_open() {
        const MORE: i32 = 56;
        let r = Rect { x: 10, y: 10, width: 300, height: 56 };
        let caret = Rect { x: r.x + r.width - MORE, width: MORE, ..r };
        type Draw = fn(&mut Paint<'_, '_>, Rect, State);
        let ways: [(&str, Draw, Rect); 8] = [
            ("button", |p, r, state| button(p, r, "More", None, Kind::Plain, state, &DARK), r),
            ("keyed", |p, r, state| keyed(p, r, "Ask", None, "⌘K", Kind::Quiet, state, &DARK), r),
            ("small", |p, r, state| small(p, r, "Send", state, &DARK), r),
            ("select", |p, r, state| select(p, r, "Squash and Merge", state, &DARK), r),
            ("select counted", |p, r, state| select_counted(p, r, "Notes", 2, state, &DARK), r),
            // A menu of either half of it lights the whole.
            ("split's caret", |p, r, state| split(p, r, MORE, "Commit", Kind::Main, state, &DARK), caret),
            ("split's words", |p, r, state| split(p, r, MORE, "Send to…", Kind::Main, state, &DARK), Rect { width: r.width - MORE, ..r }),
            ("split", |p, r, state| split(p, r, MORE, "Commit", Kind::Main, state, &DARK), r),
        ];
        for (name, draw, opener) in ways {
            let drawn = |state: State| {
                let mut marks = Vec::new();
                draw(&mut Paint { marks: &mut marks, scale: 2. }, r, state);
                format!("{marks:?}")
            };
            set_opened(None);
            let (rest, hover) = (drawn(State::REST), drawn(State::hover(true)));
            assert!(rest != hover && !opener_lit(), "{name}");
            set_opened(Some(opener));
            assert!(!opener_lit(), "{name}");
            assert_eq!(drawn(State::REST), hover, "{name}");
            assert!(opener_lit(), "{name}");
            // Moved by a pixel, once the names before it are measured, it
            // is still the one.
            set_opened(Some(Rect { x: opener.x + 1, width: opener.width - 1, ..opener }));
            assert_eq!(drawn(State::REST), hover, "{name}");
            // With another button's menu open it is as it was, however
            // near that one stands.
            for other in [Rect { x: 900, ..opener }, Rect { x: opener.x + 24, ..opener }, Rect { y: opener.y + 20, ..opener }] {
                set_opened(Some(other));
                assert_eq!(drawn(State::REST), rest, "{name}");
                assert!(!opener_lit(), "{name}");
            }
        }
        // One that draws a face of its own asks the same, and the one under
        // the pointer is known for a menu that comes later.
        set_opened(None);
        assert!(!lit(r, false) && under_pointer().is_none());
        assert!(lit(r, true) && !lit(caret, false) && under_pointer() == Some(r) && !opener_lit());
        set_opened(Some(r));
        assert!(under_pointer().is_none() && lit(r, false) && !lit(caret, false) && opener_lit());
        set_opened(None);
    }

    #[test]
    fn a_page_closes_with_a_quiet_cross_that_says_esc_in_its_tip() {
        let mut marks = Vec::new();
        let mut p = Paint { marks: &mut marks, scale: 2. };
        cross(&mut p, Rect { x: 0, y: 0, width: 56, height: 48 }, false, &DARK);
        assert!(matches!(marks.as_slice(), [Mark::Icon { icon: Icon::Close, color, .. }] if color[..3] == DARK.chrome.secondary), "{marks:?}");
        assert!(CLOSE_TIP.starts_with("Close") && CLOSE_TIP.ends_with("(Esc)"));
    }

    #[test]
    fn what_an_empty_list_says_stands_in_its_middle_and_is_cut_short_where_there_is_no_room() {
        let says = ["Searched: Claude Code, Codex, Pi, OpenCode, Antigravity, and the chats you had here in the last 30 days.".to_owned(), "What was said to Gemini CLI in a Terminal is not searched.".to_owned()];
        for scale in [1., 2.] {
            let px = |n: f64| (n * scale).round() as i32;
            for width in [288., 400., 602.] {
                let r = Rect { x: 10, y: 20, width: px(width), height: px(600.) };
                let told = told_at(r, "Nothing found", &says, scale).unwrap();
                assert_eq!((told.head.len(), told.head[0].1.as_str()), (1, "Nothing found"));
                // Each sentence begins a line of its own, and all is said.
                assert!(told.lines.iter().any(|(_, line)| line.starts_with("What was said to")));
                assert_eq!(told.lines.iter().map(|(_, line)| line.as_str()).collect::<Vec<_>>().join(" "), says.join(" "));
                for (at, line) in &told.lines {
                    assert!((Style::Quiet.wide(line) * scale).ceil() as i32 <= at.width, "{line} in {width}");
                    assert_eq!((at.x - r.x) * 2 + at.width, r.width, "{width}");
                }
                assert_eq!(told.high, px(17.5) + px(20.) + px(4.5) + px(18.) * told.lines.len() as i32 + px(22.));
                // One line's room: it is cut there, and the next left out.
                let low = told_at(Rect { height: px(72.), ..r }, "Nothing found", &says, scale).unwrap();
                assert_eq!((low.lines.len(), low.lines[0].1.as_str(), low.high), (1, says[0].as_str(), px(72.)));
                assert!(told_at(Rect { height: px(60.), ..r }, "Nothing found", &says, scale).is_none());
                assert!(told_at(r, "Nothing found", &[], scale).is_none());
            }
        }
    }
}
