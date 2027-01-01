//! The card new work is asked on, whole: what is to be done, in a field
//! that writes, shows its files and listens as a chat's does; who does it,
//! on the line under it, how that opens, and Start; and under a hairline
//! where it goes, as `place` tells its halves. Where it is narrow the model
//! goes from the line first, then Start's arrow, then what the plan has
//! left; a half says its sentence on more lines. Narrower still, the agent
//! has a line of its own and the halves stand one under the other. Nothing
//! is cut but, at its end, the name of an agent or of a branch. Several agents
//! stand on lines of their own over the one with Start, each with a × that
//! takes it away again.
use super::*;
use super::place::{Half, NAMED, Says, Starts};
use crate::app::{
    look::{self as the, State},
    new_tab,
    new_work::world::World,
    talk::{self, composer_face},
    theme::scale as size,
    voice,
};

/// How round it is, in points; and the part with the words: its least
/// height, what is kept over them and beside them, and under them for the
/// line with Start.
const ROUND: f64 = 18.;
pub(super) const UPPER: f64 = 126.;
const OVER: f64 = 17.;
const BESIDE: f64 = 18.;
const UNDER: f64 = 58.;
/// A row of the words, as a chat's field has it. The second line of an
/// empty field, under its first.
pub(super) const ROW: f64 = 21.;
const SECOND: f64 = 20.;
/// The line with Start: what is kept round it, how high Start is and how
/// high what stands before it.
pub(super) const EDGE: f64 = 10.;
pub(super) const START: f64 = 32.;
/// Beside the button's words where they stand alone on it.
pub(super) const ALONE: f64 = 14.;
const CHIP: f64 = 28.;
/// "+", what parts it from the agent, and the agent from Chat | Terminal.
const PLUS: f64 = 31.;
const PLUS_GAP: f64 = 4.;
const FORM_GAP: f64 = 9.;
/// The least room of the agent's name, cut: with less left beside Chat |
/// Terminal, "+" and the agent go to a line of their own over it.
const NAME: f64 = 44.;
const OWN_LINE: f64 = 36.;
/// Of several agents, what parts one from the next, and the × at a chip's end.
const CHIPS_GAP: f64 = 6.;
const LESS: f64 = 20.;
/// The halves: what is kept round them and between them; the least height
/// of one, how round it is, where its words begin, what is kept after them
/// for the tick, and less of it after a branch's name; the height of its
/// title's line and of a line of its sentence.
const PAD: f64 = 5.;
const GAP: f64 = 4.;
const HALF: f64 = 54.;
const HALF_ROUND: f64 = 13.;
const LEAD: f64 = 39.;
const TAIL: f64 = 34.;
const TAIL_SAYS: f64 = 12.;
const TITLE: f64 = 18.;
const LINE: f64 = 17.;
/// The least a half is wide beside the other, for its title: narrower, one
/// stands under the other, each as wide as the card.
const SIDE_BY_SIDE: f64 = 170.;
/// The dot before who is at work in a folder, with the room after it.
const DOT: f64 = 7.;
const DOT_ROOM: f64 = 14.;

/// How high it is with nothing written and a line in each half, in points.
pub(super) const EMPTY: f64 = UPPER + 1. + 2. * PAD + HALF;

/// Words in lines no wider than `room` pixels, broken between words: the
/// blank between them stands on neither line.
pub(super) fn wrapped(style: Style, words: &str, room: i32, scale: f64) -> Vec<String> {
    let lines = crate::app::multiline::wrap(words, f64::from(room.max(1)), |text| style.wide(text) * scale);
    lines.into_iter().map(|line| words[line].trim().to_owned()).collect()
}

/// What the agent's chip says: who starts, the model it starts with, and
/// in the colour of what waits for you what its plan has left where that is
/// little, or what stands in the way.
pub(super) struct Chip {
    agent: Option<Agent>,
    pub name: String,
    pub model: Option<String>,
    pub left: Option<String>,
    /// The agent is not on the computer the work goes to: its name says
    /// that, in the colour of what waits for you.
    pub lacks: bool,
}

impl Chip {
    /// Of a page that starts nobody.
    pub(super) fn none() -> Self {
        Self { agent: None, name: String::new(), model: None, left: None, lacks: false }
    }

    fn wide(&self) -> f64 {
        let part = |words: &Option<String>| words.as_ref().map_or(0., |words| 7. + Style::Quiet.wide(words));
        // A point to spare for each word's rounding to pixels.
        9. + 16. + 7. + Style::Quiet.wide(&self.name) + part(&self.model) + part(&self.left) + 7. + 10. + 9.
    }

    /// What of it is shown, as one line.
    pub(super) fn says(&self) -> String {
        [Some(&self.name), self.model.as_ref(), self.left.as_ref()].into_iter().flatten().map(String::as_str).collect::<Vec<_>>().join(" | ")
    }
}

/// The chips of several agents, from the first line's top down: each with its
/// ×, and how many lines they take.
struct Crowd {
    chips: Vec<(Rect, Chip)>,
    less: Vec<Rect>,
    lines: i32,
}

/// A run of a half's sentence as it is drawn, and whether it is a name.
struct Run {
    rect: Rect,
    words: String,
    name: bool,
}

/// A half as it lies, in pixels.
pub(super) struct Laid {
    pub half: Half,
    pub rect: Rect,
    title: Rect,
    runs: Vec<Run>,
    /// The arrow after a branch's name and where it starts, and the two
    /// with it: a press there opens the branch's details.
    arrow: Option<Rect>,
    pub details: Option<Rect>,
    /// The × of the folder of a piece of work that is there already.
    pub clear: Option<Rect>,
}

/// Where the parts of the card are, in pixels.
pub(super) struct Card {
    pub rect: Rect,
    pub upper: Rect,
    pub words: Rect,
    /// How many rows are written, as far as they are in sight, and how many
    /// there can be.
    pub rows: f64,
    pub most: f64,
    pub files: Vec<Rect>,
    pub unfile: Vec<Rect>,
    pub plus: Rect,
    pub agent: Rect,
    pub chip: Chip,
    /// Those that start beside it, and the × of each, its own first: there
    /// are none of one alone.
    pub others: Vec<(Rect, Chip)>,
    pub less: Vec<Rect>,
    /// Chat | Terminal: the whole and each, where the agent can be both and
    /// the line has room for it.
    pub forms: Option<(Rect, [Rect; 2])>,
    pub start: Rect,
    /// What the button says, whether that is a step before the start, and
    /// whether the arrow of a start is on it.
    pub does: String,
    pub step: bool,
    pub arrow: bool,
    pub halves: Vec<Laid>,
    /// The conversation that goes on in what is chosen, in the place of the
    /// words and of who starts.
    pub going: Option<super::turn::Going>,
}

#[cfg(test)]
impl Laid {
    /// Whether what it says stays in it, each part beside the last.
    pub(super) fn inside(&self) -> bool {
        let (left, right, foot) = (self.rect.x, self.rect.x + self.rect.width, self.rect.y + self.rect.height);
        let there = self.runs.iter().map(|run| run.rect).chain([self.title]).chain(self.arrow).chain(self.details);
        there.into_iter().all(|r| r.width > 0 && r.x >= left && r.x + r.width <= right && r.y >= self.rect.y && r.y + r.height <= foot)
    }
}

impl Card {
    /// Whether more is written than is in sight: then the words scroll, and
    /// not the page.
    pub fn long(&self) -> bool {
        self.rows >= self.most
    }
}

/// The two ways an agent opens.
pub(super) const FORMS: [&str; 2] = ["Chat", "Terminal"];

/// How wide the button is with these words, and with the arrow of a start.
fn start_wide(words: &str, arrow: bool) -> f64 {
    if arrow { 13. + Style::Heading.wide(words) + 7. + 14. + 12. } else { 2. * ALONE + Style::Heading.wide(words) }
}

/// How wide each form's segment is with `air` on both its sides, and all.
fn forms_wide(air: f64) -> ([f64; 2], f64) {
    let each = FORMS.map(|word| Style::Quiet.wide(word).ceil() + 2. * air);
    (each, each[0] + each[1] + 6.)
}

/// Where a branch starts as it is drawn after "from": the first way `most`
/// pixels have room for, in its runs, each with whether it is a name and how
/// wide it is; the last way, its name cut at its end, where none has. With
/// how wide "from" is, and all of it with its arrow.
fn from_runs(from: &Starts, most: i32, scale: f64) -> (Vec<(String, bool, i32)>, i32, i32) {
    let px = |n: f64| (n * scale).round() as i32;
    let word = px(Style::Entry.wide("from")) + px(4.);
    let room = (most - word - px(14.)).max(px(24.));
    let run = |words: String, name: bool| {
        let wide = px(if name { Style::Tab } else { Style::Entry }.wide(&words)) + 1;
        (words, name, wide)
    };
    let wide = |runs: &[(String, bool, i32)]| runs.iter().map(|(_, _, wide)| wide).sum::<i32>();
    let mut ways = from.0.iter().map(|way| way.iter().map(|(words, name)| run(words.clone(), *name)).collect::<Vec<_>>());
    let runs = ways.find(|runs| wide(runs) <= room).unwrap_or_else(|| {
        let last = from.0.last().and_then(|way| way.first()).map_or("", |(words, _)| words);
        vec![run(crate::app::page::cut(Style::Tab, last, room, scale), true)]
    });
    let whole = word + wide(&runs) + px(14.);
    (runs, word, whole)
}

impl NewWorkspace {
    /// The chip of the agent, whole.
    pub(super) fn chip(&self) -> Chip {
        if let Some(lacks) = &self.lacks {
            return self.chip_lacks(lacks);
        }
        let profile = self.chosen_profile();
        let agent = profile.map(|profile| profile.agent).or_else(|| Agent::offered(&self.agent));
        let name = profile.map_or_else(|| shell_or(&self.agent).to_owned(), |profile| visible(&profile.title));
        let chip = Chip { agent, name, model: None, left: None, lacks: false };
        self.chip_says(chip, profile.map_or("", |profile| &profile.id), self.model_says())
    }

    /// The chip of one that starts beside it.
    pub(super) fn chip_of(&self, other: &Other) -> Chip {
        let Some(profile) = self.profile_of(&other.profile) else { return self.chip_lacks(&other.agent) };
        let chip = Chip { agent: Some(profile.agent), name: visible(&profile.title), model: None, left: None, lacks: false };
        self.chip_says(chip, &profile.id, self.model_of(&other.agent, &other.choice))
    }

    /// One whose agent is not on the computer the work goes to.
    fn chip_lacks(&self, agent: &str) -> Chip {
        let name = format!("{} is not on {}", title(agent), self.computer());
        Chip { agent: Agent::offered(agent), name, model: None, left: None, lacks: true }
    }

    /// What `chip` says of the profile beside its name: what stands in the way
    /// of a start with it, else the model it starts with and what its plan has
    /// left.
    fn chip_says(&self, chip: Chip, profile: &str, model: Option<String>) -> Chip {
        if self.is_out(profile) {
            return Chip { left: Some("Sign in".into()), ..chip };
        }
        if let Some(until) = self.used_up_of(profile) {
            return Chip { left: Some(format!("used up{}", until_says(until))), ..chip };
        }
        Chip { model, left: self.low_of(profile), ..chip }
    }

    /// Whether the plan of a profile is used up, and until when.
    pub(super) fn used_up_of(&self, profile: &str) -> Option<Option<u64>> {
        new_tab::used_up(&self.connection.reading(profile)?, new_tab::now())
    }

    /// What its plan has left, where that is little.
    fn low_of(&self, profile: &str) -> Option<String> {
        let told = self.connection.reading(profile)?;
        let (left, tone) = new_tab::left_of(new_tab::shown_window(&told)?);
        (left > 0. && composer::low(Some((left, tone)))).then(|| format!("{left}% left"))
    }

    /// Lays the chips of several agents out from `x` on, in lines `room` wide:
    /// as many beside each other as each has room for with all it says. One
    /// with no room even on a line of its own says less, as one alone does.
    fn lay_crowd(&self, x: i32, room: i32, scale: f64) -> Option<Crowd> {
        if !self.with_others() {
            return None;
        }
        let px = |n: f64| (n * scale).round() as i32;
        let own = (self.chip(), self.is_free(&self.profile));
        let all = std::iter::once(own).chain(self.others.iter().map(|other| (self.chip_of(other), self.is_free(&other.profile))));
        let mut crowd = Crowd { chips: vec![], less: vec![], lines: 0 };
        let mut at = 0;
        for (mut chip, free) in all {
            let wide = |chip: &Chip| px(chip.wide() + LESS);
            if wide(&chip) > room {
                chip.model = None;
            }
            // What stands in the way of a start is said before its name is.
            if wide(&chip) > room && free {
                chip.left = None;
            }
            let least = px(chip.wide() - Style::Quiet.wide(&chip.name) + 12. + LESS);
            let width = if room < least { px(9. + 16. + 9. + LESS) } else { wide(&chip).min(room) };
            if crowd.lines == 0 || at + width > room {
                (at, crowd.lines) = (0, crowd.lines + 1);
            }
            let r = Rect { x: x + at, y: (crowd.lines - 1) * px(OWN_LINE), width, height: px(CHIP) };
            crowd.less.push(Rect { x: r.x + r.width - px(LESS + 3.), y: r.y + (r.height - px(LESS)) / 2, width: px(LESS), height: px(LESS) });
            crowd.chips.push((r, chip));
            at += width + px(CHIPS_GAP);
        }
        Some(crowd)
    }

    /// Lays the card out from `y` down, as wide as `column`.
    pub(super) fn lay_card(&self, world: &World<'_>, column: Rect, y: i32, scale: f64) -> Card {
        if let Some(turn) = &self.aim.turn {
            return self.with_halves(world, column, scale, self.lay_turn(turn, world, column, y, scale));
        }
        let px = |n: f64| (n * scale).round() as i32;
        // The button says what it does, or the step before that.
        let next = self.next(&self.says(world));
        let step = next.is_some();
        let does = next.map_or_else(|| self.aim.verb(&self.who()).to_owned(), |(words, _)| words);
        let starts = !step && self.aim.starts(&self.who());
        // What stands on the line: "+", the agent, Chat | Terminal, and
        // Start at its end.
        let wide = f64::from(column.width) / scale - 2. * EDGE;
        let (mut arrow, mut air) = (starts, 10.);
        let end = |arrow: bool| 8. + voice::room() + start_wide(&does, arrow);
        // Several have lines of their own, with the "+" before the first.
        let crowd = self.lay_crowd(column.x + px(EDGE + PLUS + PLUS_GAP), column.width - px(2. * EDGE + PLUS + PLUS_GAP), scale);
        let several = crowd.is_some();
        let before = |chip: &Chip| if several { 0. } else { PLUS + PLUS_GAP + chip.wide() };
        let left = |chip: &Chip, arrow: bool, forms: f64| wide - before(chip) - forms - end(arrow);
        let forms = |air: f64| if self.form_shown().is_some() { FORM_GAP + forms_wide(air).1 } else { 0. };
        let mut chip = self.chip();
        let says_left = self.is_free(&self.profile);
        if left(&chip, arrow, forms(air)) < 0. {
            chip.model = None;
        }
        if left(&chip, arrow, forms(air)) < 0. {
            arrow = false;
        }
        if left(&chip, arrow, forms(air)) < 0. && says_left {
            chip.left = None;
        }
        if left(&chip, arrow, forms(air)) < 0. {
            air = 7.;
        }
        let name = Style::Quiet.wide(&chip.name);
        // Not even a few letters of its name would stand beside Chat |
        // Terminal: the two part, as long as that stands beside Start.
        let short = |forms: f64| left(&chip, arrow, forms) + name < NAME.min(name);
        let parted = forms(air) > 0. && (several || short(forms(air)));
        let forms_there = forms(air) > 0. && (!parted || forms_wide(air).1 + end(arrow) <= wide);
        let own_line = several || parted && forms_there;
        let lines = crowd.as_ref().map_or(i32::from(own_line), |crowd| crowd.lines);
        let taken = if own_line {
            // Alone on its line, it says all that has room there.
            chip = self.chip();
            let room = wide - PLUS - PLUS_GAP;
            if chip.wide() > room {
                chip.model = None;
            }
            if chip.wide() > room && says_left {
                chip.left = None;
            }
            room
        } else {
            wide - PLUS - PLUS_GAP - end(arrow) - if forms_there { forms(air) } else { 0. }
        };

        let inner = Rect { x: column.x + px(BESIDE), width: (column.width - px(2. * BESIDE)).max(1), y, height: 0 };
        // The files over the words, and the words, as large as a chat's, up
        // to half of the page.
        let most;
        let (rows, row, files, files_high) = {
            let (scale, _size) = talk::grown(scale);
            let px = |n: f64| (n * scale).round() as i32;
            most = composer::rows_most(f64::from(column.height) / scale);
            let rows = crate::between(self.composer.editor.rows(inner.width, scale) as f64, 1., most);
            let files = attached::tiles(&self.composer.files, inner.x, y + (OVER * scale).round() as i32, inner.width, scale);
            let high = if files.is_empty() { 0 } else { px(attached::height(&self.composer.files, f64::from(inner.width) / scale) + 9.) };
            (rows, ROW * scale, files, high)
        };
        let unfile = files.iter().map(|tile| attached::unfile(*tile, talk::grown(scale).0)).collect();
        let empty = self.composer.editor.field.value.is_empty() && self.second().is_some();
        let words_high = (rows * row).round() as i32;
        let least = if empty { words_high + px(SECOND + 1.) } else { words_high };
        let under = px(UNDER) + lines * px(OWN_LINE);
        let upper_high = (px(OVER) + files_high + least + under).max(px(UPPER));
        let upper = Rect { y, height: upper_high, ..column };
        // The field takes the room there is: a press under the words is one
        // on them.
        let words = Rect { y: y + px(OVER) + files_high, height: (upper_high - px(OVER) - files_high - under).max(words_high), ..inner };
        let words = if rows >= most { Rect { height: words_high, ..words } } else { words };

        let low = Rect { x: column.x + px(EDGE), y: upper.y + upper.height - px(EDGE + START), width: column.width - px(2. * EDGE), height: px(START) };
        let small = Rect { y: low.y + (low.height - px(CHIP)) / 2, height: px(CHIP), ..low };
        let own = Rect { y: small.y - lines * px(OWN_LINE), ..small };
        let plus = Rect { width: px(PLUS), ..own };
        // With no room for a letter of its name, its tile stands alone.
        let agent_wide = if taken < chip.wide() - name + 12. { 9. + 16. + 9. } else { chip.wide().min(taken) };
        let mut agent = Rect { x: plus.x + plus.width + px(PLUS_GAP), width: px(agent_wide), ..own };
        let (mut others, mut less) = (vec![], vec![]);
        if let Some(crowd) = crowd {
            let mut chips = crowd.chips.into_iter().map(|(r, chip)| (Rect { y: r.y + own.y, ..r }, chip));
            if let Some(first) = chips.next() {
                (agent, chip) = first;
            }
            others = chips.collect();
            less = crowd.less.into_iter().map(|r| Rect { y: r.y + own.y, ..r }).collect();
        }
        let forms = forms_there.then(|| {
            let (each, all) = forms_wide(air);
            let x = if own_line { low.x } else { agent.x + agent.width + px(FORM_GAP) };
            let whole = Rect { x, width: px(all), ..small };
            let first = Rect { x: whole.x + px(3.), y: whole.y + px(3.), width: px(each[0]), height: whole.height - 2 * px(3.) };
            let second = Rect { x: first.x + first.width, width: whole.x + whole.width - px(3.) - first.x - first.width, ..first };
            (whole, [first, second])
        });
        let start_wide = px(start_wide(&does, arrow));
        let start = Rect { x: low.x + low.width - start_wide, width: start_wide, ..low };

        self.with_halves(world, column, scale, Card { rect: upper, upper, words, rows, most, files, unfile, plus, agent, chip, others, less, forms, start, does, step, arrow, halves: vec![], going: None })
    }

    /// Lays the halves out under the hairline of a card, where there is a
    /// choice.
    fn with_halves(&self, world: &World<'_>, column: Rect, scale: f64, card: Card) -> Card {
        let px = |n: f64| (n * scale).round() as i32;
        let halves = self.halves(world);
        if halves.is_empty() {
            return card;
        }
        let upper = card.upper;
        let line = px(1.).max(1);
        let top = upper.y + upper.height + line + px(PAD);
        let count = halves.len().max(1) as i32;
        let all = column.width - 2 * px(PAD);
        let beside = (all - (count - 1) * px(GAP)) / count;
        let beside = (beside >= px(SIDE_BY_SIDE)).then_some(beside);
        let first = Rect { x: column.x + px(PAD), y: top, width: beside.unwrap_or(all), height: 0 };
        // Each as many lines as its sentence needs; the two as high as the
        // higher.
        let lines = halves.iter().map(|half| says_lines(half, first, scale)).max().unwrap_or(1);
        let high = px(9. + TITLE + LINE * lines as f64 + 10.).max(px(HALF));
        let place = |n: i32| match beside {
            Some(width) => Rect { x: first.x + n * (width + px(GAP)), height: high, ..first },
            None => Rect { y: top + n * (high + px(GAP)), height: high, ..first },
        };
        let foot = if beside.is_some() { top + high } else { top + count * high + (count - 1) * px(GAP) };
        let halves = halves.into_iter().zip(0..).map(|(half, n)| lay_half(half, place(n), lines, scale)).collect();
        Card { rect: Rect { height: foot + px(PAD) - upper.y, ..upper }, halves, ..card }
    }

    /// Draws it, and tells where the caret is.
    pub(super) fn draw_card(&self, p: &mut Paint<'_, '_>, theme: &Theme, card: &Card, keys: bool) -> Option<Rect> {
        let c = &theme.chrome;
        let (scale, dark) = (p.scale, theme.is_dark());
        let face = composer_face(theme);
        // Its shadow, as under a chat's composer; its lower part on the
        // window's plane, the upper on a field's.
        let r = card.rect;
        p.marks.push(Mark::Shadow { x: r.x, y: r.y + p.px(6.), width: r.width as u16, height: r.height as u16, radius: p.px(ROUND) as u16, soft: p.px(22.) as u16, color: if dark { [0, 0, 0, 0x26] } else { [0x1a, 0x26, 0x40, 0x14] } });
        p.fill(r, ROUND, tint(theme.plane(1), 0xff));
        p.fill(card.upper, ROUND, tint(face, 0xff));
        if !card.halves.is_empty() {
            let square = p.px(ROUND).min(card.upper.height);
            p.fill(Rect { y: card.upper.y + card.upper.height - square, height: square, ..card.upper }, 0., tint(face, 0xff));
            p.fill(Rect { y: card.upper.y + card.upper.height, height: p.px(1.).max(1), ..card.upper }, 0., c.rule);
        }
        the::edge(p, r, ROUND, theme.edge());
        if let Some(going) = &card.going {
            self.draw_going(p, theme, going, keys);
            self.draw_start(p, theme, card, keys);
            card.halves.iter().for_each(|laid| self.draw_half(p, theme, laid, keys));
            return None;
        }

        // The files and the words.
        let writing = self.focus == Part::Words && keys;
        let caret = {
            let (scale, _size) = talk::grown(scale);
            let mut p = Paint { marks: p.marks, scale };
            let p = &mut p;
            if let Some(first) = card.files.first() {
                attached::paint(p, theme, &self.composer.files, &self.thumbs(scale), first.x, first.y, card.words.width);
            }
            let field = Rect { height: (card.rows * ROW * scale).round() as i32, ..card.words };
            let caret = self.composer.editor.draw_focused(p, field, theme, "", writing);
            let editor = &self.composer.editor;
            if editor.field.value.is_empty() && editor.field.composing.is_empty() && editor.heard.is_none() {
                let first = Rect { height: p.px(ROW), ..field };
                // Behind the caret, not under it.
                let first = Rect { x: first.x + p.px(4.), width: first.width - p.px(4.), ..first };
                p.text(first, &self.asks(), Style::Body, Align::Start, c.tertiary);
                if let Some(second) = self.second() {
                    let ink = std::array::from_fn(|i| ((u16::from(c.tertiary[i]) * 4 + u16::from(face[i])) / 5) as u8);
                    p.text(Rect { y: first.y + first.height + p.px(1.), height: p.px(SECOND), ..first }, &second, Style::Quiet, Align::Start, ink);
                }
            }
            caret
        };

        // The line: lit under the pointer, and while the menu it opened is.
        let over = the::lit(card.plus, self.hover == Some(Part::Plus));
        if over {
            p.fill(card.plus, size::CONTROL, theme.over());
        }
        p.sized(card.plus, Icon::Plus, 15., if over { c.label } else { c.secondary });
        for (n, (r, chip)) in std::iter::once((card.agent, &card.chip)).chain(card.others.iter().map(|(r, chip)| (*r, chip))).enumerate() {
            let part = if n == 0 { Part::Agent } else { Part::Other(n) };
            // Of several, the one whose agent is chosen just now is lit.
            let chosen = self.with_others() && !keys && self.picks == Some(n);
            let less = card.less.get(n).map(|less| (*less, self.hover == Some(Part::LessOne(n))));
            draw_chip(p, theme, r, chip, the::lit(r, self.hover == Some(part)) || chosen, less);
        }
        if let Some((whole, each)) = &card.forms {
            let hover = [Part::Form(true), Part::Form(false)].iter().position(|part| self.hover == Some(*part));
            let focused = keys && matches!(self.focus, Part::Form(_));
            the::segmented(p, *whole, each, &FORMS, Some(usize::from(!self.chat)), hover, State::REST.focused(focused), theme);
        }
        self.draw_start(p, theme, card, keys);
        let others = card.others.iter().zip(1..).map(|((r, _), n)| (Part::Other(n), *r));
        let less = card.less.iter().zip(0..).map(|(r, n)| (Part::LessOne(n), *r));
        for (part, r) in [(Part::Agent, card.agent), (Part::Plus, card.plus)].into_iter().chain(others).chain(less) {
            if keys && self.focus == part {
                the::ring(p, r, if matches!(part, Part::LessOne(_)) { size::HIGHLIGHT } else { size::CONTROL }, theme);
            }
        }
        for laid in &card.halves {
            self.draw_half(p, theme, laid, keys);
        }
        // The microphone left of Start, and while it listens here its strip
        // over the rest of the line.
        let here = self.composer.editor.heard.is_some();
        voice::dock(p, theme, r, r.y - p.px(6.), card.start, here, tint(face, 0xff));
        writing.then_some(caret)
    }

    fn draw_start(&self, p: &mut Paint<'_, '_>, theme: &Theme, card: &Card, keys: bool) {
        let c = &theme.chrome;
        let over = self.hover == Some(Part::Start);
        let accent = theme.blue();
        // A step before the start is a button as others are: blue is only
        // what makes something.
        let (ground, ink) = if card.step {
            (tint(c.label, if over { 0x34 } else { 0x26 }), c.label)
        } else if over {
            (tint(std::array::from_fn(|i| accent[i].saturating_add((0xff - accent[i]) / 8)), 0xff), [0xff; 3])
        } else {
            (tint(accent, 0xff), [0xff; 3])
        };
        p.fill(card.start, size::CONTROL, ground);
        if card.arrow {
            let words = p.px(Style::Heading.wide(&card.does)) + 1;
            p.text(Rect { x: card.start.x + p.px(13.), width: words, ..card.start }, &card.does, Style::Heading, Align::Start, ink);
            p.sized(Rect { x: card.start.x + card.start.width - p.px(12. + 14.), width: p.px(14.), ..card.start }, Icon::Send, 14., ink);
        } else {
            p.text(card.start, &card.does, Style::Heading, Align::Center, ink);
        }
        if keys && self.focus == Part::Start {
            the::ring(p, card.start, size::CONTROL, theme);
        }
    }

    fn draw_half(&self, p: &mut Paint<'_, '_>, theme: &Theme, laid: &Laid, keys: bool) {
        let c = &theme.chrome;
        let (half, r) = (&laid.half, laid.rect);
        let over = the::lit(r, self.hover == Some(half.part)) || self.held == Some(half.part);
        if half.chosen {
            p.fill(r, HALF_ROUND, if theme.is_dark() { c.tile } else { tint(c.chosen, 0xff) });
        } else if over {
            p.fill(r, HALF_ROUND, theme.over());
        }
        if keys && self.focus == half.part {
            the::ring(p, r, HALF_ROUND, theme);
        }
        p.sized(Rect { x: r.x + p.px(13.), y: r.y + p.px(11.), width: p.px(16.), height: p.px(16.) }, half.icon, 16., if half.chosen { c.label } else { c.secondary });
        p.text(laid.title, &half.title, Style::Heading, Align::Start, if half.chosen { c.label } else { theme.said() });
        let warns = theme.status_label("blocked");
        let busy = matches!(half.says, Says::Busy(_));
        if let (true, Some(first)) = (busy, laid.runs.first()) {
            let side = p.px(DOT);
            p.fill(Rect { x: r.x + p.px(LEAD), y: first.rect.y + (first.rect.height - side) / 2, width: side, height: side }, DOT / 2., tint(warns, 0xff));
        }
        let lit = self.hover == Some(Part::Details);
        for run in &laid.runs {
            let (style, ink) = match (run.name, busy) {
                (true, _) => (Style::Tab, c.label),
                (false, true) => (Style::Entry, warns),
                (false, false) => (Style::Entry, if half.chosen { theme.said() } else { c.secondary }),
            };
            p.text(run.rect, &run.words, style, Align::Start, ink);
        }
        if let Some(arrow) = laid.arrow {
            p.sized(arrow, Icon::Down, 10., if lit || self.options { c.label } else { c.secondary });
        }
        if let (true, Some(details)) = (keys && self.focus == Part::Details, laid.details) {
            the::ring(p, details, size::HIGHLIGHT, theme);
        }
        match laid.clear {
            Some(clear) => {
                let lit = self.hover == Some(Part::Clear);
                if lit {
                    p.fill(clear, size::HIGHLIGHT, theme.over());
                }
                if keys && self.focus == Part::Clear {
                    the::ring(p, clear, size::HIGHLIGHT, theme);
                }
                p.sized(clear, Icon::Close, 13., if lit { c.label } else { c.secondary });
            }
            None if half.chosen && !half.alone => {
                p.sized(Rect { x: r.x + r.width - p.px(13. + 14.), y: r.y + p.px(12.), width: p.px(14.), height: p.px(14.) }, Icon::Check, 14., the::link_ink(theme));
            }
            None => {}
        }
    }

    pub(super) fn describe_card(&self, out: &mut String, card: &Card, keys: bool) {
        match &card.going {
            Some(going) => {
                self.describe_going(out, card, going);
                let _ = writeln!(out, "new-composer page {}", card.rect);
            }
            None => self.describe_words(out, card, keys),
        }
        let focus = |part: Part| if self.focus == part { " focus" } else { "" };
        let state = if card.step { " next" } else { "" };
        let _ = writeln!(out, "button start {}{}{state} {}", card.start, focus(Part::Start), card.does);
        for laid in &card.halves {
            let half = &laid.half;
            let busy = if matches!(half.says, Says::Busy(_)) { " busy" } else { "" };
            let _ = writeln!(out, "new-place {} {}{}{busy}{} {} | {}", half.word, laid.rect, if half.chosen { " holds" } else { "" }, focus(half.part), half.title, half.says.words());
            if let Some(r) = laid.details {
                let _ = writeln!(out, "button new-options {r} {}{} {}", if self.options { "open" } else { "closed" }, focus(Part::Details), half.says.words());
            }
            if let Some(r) = laid.clear {
                let _ = writeln!(out, "button new-clear {r}{} Choose Another Place", focus(Part::Clear));
            }
        }
    }

    /// The words, their files and who starts.
    fn describe_words(&self, out: &mut String, card: &Card, keys: bool) {
        let words = self.composer.text();
        let _ = writeln!(out, "new-words field {}{} text {}", card.words, self.composer.editor.field.describe(), visible(&words.replace('\n', "⏎")));
        let _ = writeln!(out, "new-hint field {} {}{}", card.words, self.asks(), self.second().map(|second| format!(" | {second}")).unwrap_or_default());
        let _ = writeln!(out, "new-composer page {}", card.rect);
        talk::pills::describe(&self.composer.editor, card.words, out);
        // Its caret, where it has the keys, as a chat's says.
        if self.focus == Part::Words && keys {
            let _ = writeln!(out, "new-caret page 0 0 0 0");
        }
        for (n, ((file, tile), unfile)) in self.composer.files.iter().zip(&card.files).zip(&card.unfile).enumerate() {
            let _ = writeln!(out, "new-file {n} {tile} {} | {}", file.name, file.says());
            let _ = writeln!(out, "new-unfile {n} {unfile}");
        }
        let focus = |part: Part| if self.focus == part { " focus" } else { "" };
        let _ = writeln!(out, "new-dock plus {}", card.plus);
        let _ = writeln!(out, "button attach {} Attach", card.plus);
        let _ = writeln!(out, "chip agent {}{} {}", card.agent, focus(Part::Agent), card.chip.says());
        for ((r, chip), n) in card.others.iter().zip(1..) {
            let _ = writeln!(out, "new-agent {n} {r}{} {}", focus(Part::Other(n)), chip.says());
        }
        for (r, n) in card.less.iter().zip(0..) {
            let _ = writeln!(out, "new-agent-off {n} {r}{}", focus(Part::LessOne(n)));
        }
        if let Some((_, each)) = &card.forms {
            for (n, (r, word)) in each.iter().zip(FORMS).enumerate() {
                let _ = writeln!(out, "new-form {} {r}{}{} {word}", ["chat", "terminal"][n], if self.chat == (n == 0) { " on" } else { "" }, focus(Part::Form(n == 0)));
            }
        }
    }
}

/// When a plan starts anew, after what is said of it: ` until 18:40`.
pub(super) fn until_says(until: Option<u64>) -> String {
    until.map(|at| format!(" until {}", crate::usage::when(at, new_tab::now(), new_tab::offset()))).unwrap_or_default()
}

/// How wide a half's sentence may be: it goes on under the tick.
fn says_room(r: Rect, scale: f64) -> i32 {
    let px = |n: f64| (n * scale).round() as i32;
    (r.width - px(LEAD) - px(TAIL_SAYS)).max(px(40.))
}

/// How many lines a half's sentence takes. A branch's takes one, or two
/// where what it says while nothing names it has no room on one: so it
/// keeps its height as its name is written.
fn says_lines(half: &Half, r: Rect, scale: f64) -> usize {
    let px = |n: f64| (n * scale).round() as i32;
    match &half.says {
        Says::Words(words) => wrapped(Style::Entry, words, says_room(r, scale), scale).len(),
        Says::Busy(words) => wrapped(Style::Entry, words, says_room(r, scale) - px(DOT_ROOM), scale).len(),
        Says::Branch(_, from) => {
            let room = says_room(r, scale);
            let (_, _, wide) = from_runs(from, room, scale);
            if px(Style::Entry.wide(NAMED) + 7.) + wide <= room { 1 } else { 2 }
        }
    }
}

/// Draws an agent's chip in `r`; of several with the × that takes it away at
/// its end, and whether the pointer is on that.
fn draw_chip(p: &mut Paint<'_, '_>, theme: &Theme, r: Rect, chip: &Chip, lit: bool, less: Option<(Rect, bool)>) {
    let c = &theme.chrome;
    p.fill(r, 8., if lit { tint(c.label, 0x1c) } else { c.tile });
    let tile = Rect { x: r.x + p.px(9.), y: r.y + (r.height - p.px(16.)) / 2, width: p.px(16.), height: p.px(16.) };
    crate::app::marks::tile(p, tile, chip.agent, theme);
    let mut right = r.x + r.width;
    if let Some((less, lit)) = less {
        if lit {
            p.fill(less, size::HIGHLIGHT, theme.over());
        }
        p.sized(less, Icon::Close, 11., if lit { c.label } else { c.secondary });
        right = less.x + p.px(3.);
    }
    // Its tile alone, with a pixel for what was rounded.
    if right - r.x <= p.px(9. + 16. + 9.) + i32::from(less.is_some()) {
        return;
    }
    let arrow = Rect { x: right - p.px(9. + 10.), width: p.px(10.), ..r };
    let mut x = tile.x + tile.width + p.px(7.);
    let end = arrow.x - p.px(7.) + 1;
    let warns = theme.status_label("blocked");
    for (words, ink) in [(Some(&chip.name), if chip.lacks { warns } else { c.label }), (chip.model.as_ref(), c.secondary), (chip.left.as_ref(), warns)] {
        let Some(words) = words else { continue };
        let wide = (p.px(Style::Quiet.wide(words)) + 1).min(end - x);
        p.text(Rect { x, width: wide, ..r }, words, Style::Quiet, Align::Start, ink);
        x += wide - 1 + p.px(7.);
    }
    p.sized(arrow, Icon::Down, 10., c.tertiary);
}

/// Lays a half out in `r`, its sentence in up to `lines` lines.
fn lay_half(half: Half, r: Rect, lines: usize, scale: f64) -> Laid {
    let px = |n: f64| (n * scale).round() as i32;
    let x = r.x + px(LEAD);
    let title = Rect { x, y: r.y + px(9.), width: (r.width - px(LEAD + TAIL)).max(0), height: px(TITLE) };
    let line = |n: usize| Rect { x, y: title.y + title.height + px(LINE * n as f64), width: 0, height: px(LINE) };
    let (mut runs, mut arrow, mut details) = (Vec::new(), None, None);
    match &half.says {
        Says::Words(words) | Says::Busy(words) => {
            let by = if matches!(half.says, Says::Busy(_)) { px(DOT_ROOM) } else { 0 };
            let room = says_room(r, scale) - by;
            for (n, words) in wrapped(Style::Entry, words, room, scale).into_iter().enumerate() {
                runs.push(Run { rect: Rect { x: x + by, width: room + 1, ..line(n) }, words, name: false });
            }
        }
        Says::Branch(name, from) => {
            let room = says_room(r, scale);
            let two = lines > 1;
            // Where it starts stays whole as long as half the line holds
            // it; the name before it is cut at its end.
            let known = !from.0.is_empty();
            let (starts, word, after) = from_runs(from, if two { room } else { room / 2 }, scale);
            let after = if known { after } else { px(14.) };
            let (words, style) = match name {
                Some(name) => (name.clone(), Style::Tab),
                None => (if known { format!("{NAMED},") } else { NAMED.to_owned() }, Style::Entry),
            };
            let first = line(0);
            let most = if two && known { room } else { room - after - px(4.) };
            let words = crate::app::page::cut(style, &words, most, scale);
            let wide = px(style.wide(&words)) + 1;
            runs.push(Run { rect: Rect { width: wide, ..first }, words, name: name.is_some() });
            let mut at = if two && known { line(1) } else { Rect { x: x + wide + px(3.), ..first } };
            if known {
                runs.push(Run { rect: Rect { width: word, ..at }, words: "from".into(), name: false });
                at.x += word;
                for (words, name, wide) in starts {
                    runs.push(Run { rect: Rect { width: wide, ..at }, words, name });
                    at.x += wide;
                }
            }
            let sign = Rect { x: at.x + px(4.), width: px(10.), ..at };
            arrow = Some(sign);
            // All of it opens the details.
            let end = (first.x + wide).max(sign.x + sign.width);
            details = Some(Rect { x: x - px(4.), y: first.y, width: end + px(4.) - x + px(4.), height: at.y + at.height - first.y });
        }
    }
    let clear = (half.word == "work").then(|| Rect { x: r.x + r.width - px(9. + 22.), y: r.y + px(8.), width: px(22.), height: px(22.) });
    Laid { half, rect: r, title, runs, arrow, details, clear }
}
