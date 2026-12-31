//! The App's icons, drawn by Moonship itself rather than taken from a font:
//! a few strokes and fills each, as coverage that a color tints. Each is
//! drawn once for each size and kept in the atlas with the glyphs.

use crate::agents;
use std::f64::consts::TAU;
use std::time::Duration;

mod marks;

/// An icon, in a box of `BOX` points. Drawn in a smaller square, its
/// strokes are as much thinner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    /// A cup with its steam: the computer is kept awake; and without its
    /// steam, struck through: never (0.31).
    Cup,
    CupNever,
    Plus,
    /// A cross; a tick, bold enough for a small box, and the box without.
    Close,
    Check,
    Unchecked,
    Search,
    /// The panel at the window's left, and the one at its right.
    Sidebar,
    Panel,
    /// One beside the other, as the browser beside a session.
    Columns,
    /// A Terminal running a shell, or any program but an Agent.
    Prompt,
    /// An Agent: a star of four points, for one without a mark of its own.
    Agent,
    Claude,
    Codex,
    OpenCode,
    Pi,
    Antigravity,
    /// A working Agent: a quarter of a ring going round it, at one of
    /// `TURN` steps of its turn. At the first, it starts at the top.
    Spinner(u8),
    /// How full something is: a ring, so many of `TURN` steps of it drawn
    /// strong from its top.
    Room(u8),
    /// What is left of something: so many hundredths of a ring, from its
    /// top and clockwise, with round ends; a hundred is the whole ring, the
    /// track the others are drawn over.
    Share(u8),
    /// What an Agent came to: a question or a problem, each cut out of a
    /// disc, or an end.
    Question,
    Problem,
    Complete,
    /// What failed: a cross in a ring, as an end is a tick in one. What came
    /// to no end, a dash, and what nobody can tell of, a question mark.
    Failed,
    Unfinished,
    Unknown,
    Branch,
    Commit,
    PullRequest,
    /// A pull request that was merged: its branch come into the one it
    /// was for, as GitHub draws it.
    Merged,
    Folder,
    File,
    Browser,
    Settings,
    Computers,
    Monitor,
    /// The same struck through: a computer that does not answer.
    Unreached,
    Server,
    Refresh,
    Pencil,
    Copy,
    More,
    Left,
    Right,
    Up,
    Down,
    /// In a chat: what an agent thought, a picture to send, Send, a turn
    /// that failed, and a step of a plan to come.
    Thought,
    Picture,
    Send,
    Warn,
    Dot,
    /// An agent that opens as a chat: a bubble of words.
    Chat,
    /// What shows a value kept out of sight: an eye.
    Eye,
    /// What is not signed in.
    Lock,
    /// For menus and the sections of Settings: what destroys, the keys, how
    /// it looks, what it is, a window divided down, and going back a step.
    Trash,
    Keyboard,
    Palette,
    Info,
    /// A person.
    User,
    /// What a computer or a phone is, twice as large as the others are drawn
    /// and with a finer pen: a laptop, a screen on its foot, a rack; a phone
    /// in the hand, one that folds, half open, and a tablet.
    Laptop,
    Desktop,
    Rack,
    Handset,
    Foldable,
    Tablet,
    Watch,
    /// What is done to a phone: it is turned, its apps are gone through, its
    /// screen is kept as a picture; and an app on it.
    Rotate,
    Recents,
    Camera,
    App,
    /// A project's actions: run, test, lint, build, configure, debug; and
    /// Open In, a box with an arrow out of it. What plays or is read pauses.
    Play,
    Pause,
    Flask,
    Lint,
    Hammer,
    Wrench,
    Bug,
    OpenOut,
    /// All of the room for what is written, and less of it again: two arrows
    /// apart, and two that meet.
    Larger,
    Smaller,
    /// A message quoted in a reply: an arrow back.
    Reply,
    /// A conversation that goes on from here in a chat of its own: two
    /// ways that part (0.29), as a fork of a repository is drawn.
    Fork,
    /// The notifications: a bell; muted, struck through.
    Bell,
    Muted,
    /// A row snoozed until a time: a clock.
    Clock,
    /// An agent that was put to sleep: a moon. It stands for nothing else.
    Moon,
    /// Light or dark: a disc, one half of it filled, as macOS has it for the
    /// same.
    LightOrDark,
    /// Fewer rows of a list: a funnel.
    Filter,
    /// A box to put away what is done with: archived.
    Archive,
    /// Kept on top of the others: a pin, its needle down.
    Pin,
    /// Talking instead of typing: a microphone on its stand.
    Mic,
    /// A page that plays sound, and one muted: a speaker, with its waves or
    /// a cross.
    Speaker,
    SpeakerOff,
    /// A page that keeps nothing: a hat over glasses.
    Private,
    /// The home folder; and a repository that is brought from its server, an
    /// arrow down into a tray.
    Home,
    Bring,
    /// Lines that wrap: a line that turns back at its end to go on.
    Wrap,
    /// What a remark in an answer is, beside `Info`: a lamp for a hint, a
    /// bubble that calls for what must be known, a triangle for what may go
    /// wrong and an octagon for what does harm; and a star of five points for
    /// what there is to learn.
    Bulb,
    Important,
    Careful,
    Halt,
    Star,
    /// Where the strip is the window's top (Linux): the primary menu, three
    /// lines; and the window's own buttons, drawn in an 11-point box with
    /// one pen: minimize, maximize, restore while maximized, and close.
    Menu,
    Minimize,
    Maximize,
    Restore,
    Shut,
}

impl Icon {
    /// The mark of an agent, by its program or its own word.
    pub fn agent(name: &str) -> Icon {
        match agents::Agent::offered(name) {
            Some(agents::Agent::Claude) => Icon::Claude,
            Some(agents::Agent::Codex) => Icon::Codex,
            Some(agents::Agent::OpenCode) => Icon::OpenCode,
            Some(agents::Agent::Pi) => Icon::Pi,
            Some(agents::Agent::Antigravity) => Icon::Antigravity,
            Some(agents::Agent::Acp(_)) | None => Icon::Agent,
        }
    }
}

/// The side of every icon's box, in points.
pub const BOX: f64 = 16.0;

/// The steps of the spinner's turn, and how long each is shown: a turn
/// takes a second and a half.
pub const TURN: u8 = 36;
pub const STEP: Duration = Duration::from_micros(41_667);

/// The coverage of an icon in a square of `side` pixels, a byte a pixel,
/// rows top to bottom. Each pixel is covered as far as its middle lies
/// inside a part, smoothed over a pixel at the part's edge: by the part
/// that covers it most. One that cuts takes away what lies under it, and
/// what comes after it stands in the gap.
pub fn draw(icon: Icon, side: u16) -> Vec<u8> {
    let parts = shape(icon);
    let scale = f64::from(side) / BOX;
    let side = usize::from(side);
    let mut data = vec![0; side * side];
    for (i, pixel) in data.iter_mut().enumerate() {
        let at = (((i % side) as f64 + 0.5) / scale, ((i / side) as f64 + 0.5) / scale);
        let covers = parts.iter().map(|part| part.ink * (0.5 - part.distance(at) * scale).clamp(0.0, 1.0));
        let covered = covers.fold(0.0, |under: f64, cover| if cover < 0.0 { under * (1.0 + cover) } else { under.max(cover) });
        *pixel = (covered * 255.0).round() as u8;
    }
    data
}

type Point = (f64, f64);

/// What a part of an icon is: a line, drawn with a pen of a width with
/// round ends, or a shape filled, inside an odd number of its outlines.
enum Form {
    Line(Vec<Point>, f64),
    Fill(Vec<Vec<Point>>),
}

/// A part of an icon, and how much of its color it takes: less than none
/// cuts it out of those before it.
struct Part {
    form: Form,
    ink: f64,
}

impl Part {
    /// How far a point is outside the part, in points: less than zero
    /// inside it.
    fn distance(&self, p: Point) -> f64 {
        match &self.form {
            Form::Line(points, width) => {
                points.windows(2).map(|ends| segment(p, ends[0], ends[1])).fold(f64::MAX, f64::min).sqrt() - width / 2.0
            }
            Form::Fill(outlines) => {
                let mut inside = false;
                let mut near = f64::MAX;
                for points in outlines {
                    for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                        near = near.min(segment(p, a, b));
                        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
                            inside = !inside;
                        }
                    }
                }
                if inside { -near.sqrt() } else { near.sqrt() }
            }
        }
    }

    fn cut(self) -> Part {
        Part { ink: -1.0, ..self }
    }
}

/// How far a point is from the line from `a` to `b`, squared.
fn segment(p: Point, a: Point, b: Point) -> f64 {
    let (ab, ap) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let length = (ab.0 * ab.0 + ab.1 * ab.1).max(f64::MIN_POSITIVE);
    let along = ((ap.0 * ab.0 + ap.1 * ab.1) / length).clamp(0.0, 1.0);
    let off = (ap.0 - ab.0 * along, ap.1 - ab.1 * along);
    off.0 * off.0 + off.1 * off.1
}

/// The pen the icons are drawn with, in points.
const PEN: f64 = 1.35;
/// The one the devices are drawn with, which are shown twice as large: two
/// points wide there, as the lines between them are, and on whole pixels.
const FINE: f64 = 1.0;

fn stroke(points: Vec<Point>) -> Part {
    Part { form: Form::Line(points, PEN), ink: 1.0 }
}

fn line<const N: usize>(points: [Point; N]) -> Part {
    stroke(points.to_vec())
}

/// A line drawn with another pen.
fn thick(part: Part, pen: f64) -> Part {
    match part.form {
        Form::Line(points, _) => Part { form: Form::Line(points, pen), ..part },
        Form::Fill(_) => part,
    }
}

/// Parts drawn with the devices' pen.
fn fine(parts: Vec<Part>) -> Vec<Part> {
    parts.into_iter().map(|part| thick(part, FINE)).collect()
}

/// An arc round a point, from one angle to another, in turns from the
/// right, down being a quarter.
fn arc((x, y): Point, radius: f64, from: f64, to: f64) -> Vec<Point> {
    let steps = ((to - from).abs() * 48.0).ceil().max(1.0);
    (0..=steps as usize)
        .map(|step| TAU * (from + (to - from) * step as f64 / steps))
        .map(|angle| (x + radius * angle.cos(), y + radius * angle.sin()))
        .collect()
}

fn ring(center: Point, radius: f64) -> Part {
    stroke(arc(center, radius, 0.0, 1.0))
}

fn disc(center: Point, radius: f64) -> Part {
    Part { form: Form::Fill(vec![arc(center, radius, 0.0, 1.0)]), ink: 1.0 }
}

/// A curve from `a` to `d`, drawn toward `b` and then `c`, as SVG's.
fn curve(a: Point, b: Point, c: Point, d: Point) -> Vec<Point> {
    let on = |t: f64, [a, b, c, d]: [f64; 4]| {
        let u = 1.0 - t;
        u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
    };
    (0..=12)
        .map(|step| f64::from(step) / 12.0)
        .map(|t| (on(t, [a.0, b.0, c.0, d.0]), on(t, [a.1, b.1, c.1, d.1])))
        .collect()
}

/// A line through `points` whose corners are `round` points round: open, or
/// closed where it ends at its start.
fn round<const N: usize>(points: [Point; N], round: f64) -> Part {
    let closed = points[0] == points[N - 1];
    let mut drawn = Vec::new();
    for i in 0..N - 1 {
        let (at, next) = (points[i], points[i + 1]);
        let before = if i > 0 { points[i - 1] } else { points[N - 2] };
        if i == 0 && !closed {
            drawn.push(at);
            continue;
        }
        let toward = |other: Point| {
            let length = (other.0 - at.0).hypot(other.1 - at.1);
            let part = (round / length).min(0.5);
            (at.0 + (other.0 - at.0) * part, at.1 + (other.1 - at.1) * part)
        };
        // Near enough to a quarter of a circle where the corner is right.
        let (from, to) = (toward(before), toward(next));
        let near = |end: Point| (end.0 + (at.0 - end.0) * 0.5523, end.1 + (at.1 - end.1) * 0.5523);
        drawn.extend(curve(from, near(from), near(to), to));
    }
    drawn.push(if closed { drawn[0] } else { points[N - 1] });
    stroke(drawn)
}

/// A rectangle with round corners.
fn frame((x, y): Point, (width, height): Point, corner: f64) -> Part {
    round([(x, y), (x + width, y), (x + width, y + height), (x, y + height), (x, y)], corner)
}

/// A gear: eight teeth round a wheel, a hole in its middle.
fn gear() -> Vec<Part> {
    let mut rim = Vec::new();
    for i in 0..8 {
        let at = TAU * f64::from(i) / 8.0;
        // Each tooth a flat top between two flanks, the root between teeth.
        for (offset, radius) in [(-0.30, 5.0), (-0.17, 6.5), (0.17, 6.5), (0.30, 5.0)] {
            let a = at + offset;
            rim.push((8.0 + radius * a.cos(), 8.0 + radius * a.sin()));
        }
    }
    let first = rim[0];
    rim.push(first);
    let rim: [Point; 33] = rim.try_into().unwrap_or([(8.0, 8.0); 33]);
    vec![round(rim, 0.6), ring((8.0, 8.0), 2.2)]
}

/// The window's own icons are drawn in an 11-point box with a pen of 1.15
/// there: in the 16-point box, as much larger.
const ELEVEN: f64 = BOX / 11.0;
fn eleven(points: Vec<Point>) -> Part {
    thick(stroke(points.into_iter().map(|(x, y)| (x * ELEVEN, y * ELEVEN)).collect()), 1.15 * ELEVEN)
}
fn eleven_frame((x, y): Point, (width, height): Point, corner: f64) -> Part {
    thick(frame((x * ELEVEN, y * ELEVEN), (width * ELEVEN, height * ELEVEN), corner * ELEVEN), 1.15 * ELEVEN)
}

/// An icon's parts, in points of its box.
fn shape(icon: Icon) -> Vec<Part> {
    let window = || frame((2.2, 3.0), (11.6, 10.0), 2.4);
    match icon {
        Icon::Plus => vec![line([(8.0, 3.2), (8.0, 12.8)]), line([(3.2, 8.0), (12.8, 8.0)])],
        Icon::Close => vec![line([(4.8, 4.8), (11.2, 11.2)]), line([(11.2, 4.8), (4.8, 11.2)])],
        Icon::Menu => [3.0, 5.5, 8.0].into_iter().map(|y| eleven(vec![(1.5, y), (9.5, y)])).collect(),
        Icon::Minimize => vec![eleven(vec![(2.0, 5.5), (9.0, 5.5)])],
        Icon::Maximize => vec![eleven_frame((2.0, 2.0), (7.0, 7.0), 1.4)],
        // The square in front, and behind it the upper right of a second.
        Icon::Restore => vec![
            eleven_frame((1.6, 3.4), (6.0, 6.0), 1.3),
            thick(round([(3.9 * ELEVEN, 3.4 * ELEVEN), (3.9 * ELEVEN, 1.6 * ELEVEN), (9.4 * ELEVEN, 1.6 * ELEVEN), (9.4 * ELEVEN, 7.1 * ELEVEN), (7.6 * ELEVEN, 7.1 * ELEVEN)], 1.3 * ELEVEN), 1.15 * ELEVEN),
        ],
        Icon::Shut => vec![eleven(vec![(2.3, 2.3), (8.7, 8.7)]), eleven(vec![(8.7, 2.3), (2.3, 8.7)])],
        Icon::Check => vec![thick(line([(3.6, 8.4), (6.5, 11.3), (12.5, 4.9)]), 2.2)],
        Icon::Unchecked => vec![thick(frame((1.6, 1.6), (12.8, 12.8), 3.6), 1.32)],
        Icon::Search => vec![ring((7.1, 7.1), 4.1), line([(10.2, 10.2), (13.2, 13.2)])],
        Icon::Sidebar => vec![window(), line([(6.4, 3.0), (6.4, 13.0)])],
        Icon::Panel => vec![window(), line([(9.6, 3.0), (9.6, 13.0)])],
        Icon::Columns => vec![window(), line([(8.0, 3.0), (8.0, 13.0)])],
        Icon::Prompt => vec![line([(3.4, 4.4), (7.0, 8.0), (3.4, 11.6)]), line([(8.6, 11.8), (12.6, 11.8)])],
        Icon::Agent => {
            let tips = [(8.0, 1.8), (14.2, 8.0), (8.0, 14.2), (1.8, 8.0)];
            let outline = (0..4).flat_map(|i| {
                let (from, to) = (tips[i], tips[(i + 1) % 4]);
                // A little off the lines from the tips to the middle.
                let near = |tip: Point, other: Point| {
                    let pull = |tip: f64, other: f64| tip + (8.0 - tip) * 0.58 + (other - 8.0) * 0.08;
                    (pull(tip.0, other.0), pull(tip.1, other.1))
                };
                curve(from, near(from, to), near(to, from), to)
            });
            vec![Part { form: Form::Fill(vec![outline.collect()]), ink: 1.0 }]
        }
        Icon::Claude | Icon::Codex | Icon::OpenCode | Icon::Pi | Icon::Antigravity => marks::parts(icon),
        Icon::Spinner(step) => {
            let from = f64::from(step % TURN) / f64::from(TURN) - 0.25;
            let track = Part { ink: 0.22, ..ring((8.0, 8.0), 5.6) };
            vec![track, stroke(arc((8.0, 8.0), 5.6, from, from + 0.25))]
        }
        Icon::Room(step) => {
            let full = f64::from(step.min(TURN)) / f64::from(TURN);
            let track = Part { ink: 0.28, ..ring((8.0, 8.0), 5.6) };
            vec![track, thick(stroke(arc((8.0, 8.0), 5.6, -0.25, full - 0.25)), 2.0)]
        }
        // Drawn 14 points square, as a ring of 12 in a box of 16 with a pen
        // of 2.4 is: its line 2.1 points wide.
        Icon::Share(left) => {
            let left = f64::from(left.min(100)) / 100.0;
            vec![thick(stroke(arc((8.0, 8.0), 6.0, -0.25, left - 0.25)), 2.4)]
        }
        Icon::Question | Icon::Unknown => {
            let mut mark = arc((8.05, 6.53), 1.75, 0.503, 1.159);
            mark.extend(curve((9.0, 8.0), (8.3, 8.4), (8.0, 8.7), (8.0, 9.3)));
            let dot = disc((8.0, 11.2), 0.85);
            if icon == Icon::Unknown { vec![ring((8.0, 8.0), 5.7), stroke(mark), dot] } else { vec![disc((8.0, 8.0), 6.3), stroke(mark).cut(), dot.cut()] }
        }
        Icon::Problem => {
            vec![disc((8.0, 8.0), 6.3), line([(8.0, 4.7), (8.0, 8.6)]).cut(), disc((8.0, 11.2), 0.85).cut()]
        }
        Icon::Complete => vec![ring((8.0, 8.0), 5.7), line([(5.6, 8.2), (7.3, 9.9), (10.5, 6.2)])],
        Icon::Failed => vec![ring((8.0, 8.0), 5.7), line([(6.0, 6.0), (10.0, 10.0)]), line([(10.0, 6.0), (6.0, 10.0)])],
        Icon::Unfinished => vec![ring((8.0, 8.0), 5.7), line([(5.6, 8.0), (10.4, 8.0)])],
        Icon::Branch => vec![
            ring((4.6, 3.9), 1.6),
            ring((4.6, 12.1), 1.6),
            ring((11.4, 5.2), 1.6),
            line([(4.6, 5.5), (4.6, 10.5)]),
            stroke(curve((11.4, 6.8), (11.4, 9.4), (4.6, 8.0), (4.6, 10.5))),
        ],
        Icon::Commit => vec![ring((8.0, 8.0), 2.6), line([(8.0, 1.5), (8.0, 5.4)]), line([(8.0, 10.6), (8.0, 14.5)])],
        Icon::PullRequest => vec![
            ring((4.6, 3.9), 1.6),
            ring((4.6, 12.1), 1.6),
            ring((11.4, 12.1), 1.6),
            line([(4.6, 5.5), (4.6, 10.5)]),
            round([(11.4, 10.5), (11.4, 4.7), (8.0, 4.7)], 1.6),
            line([(9.6, 3.0), (7.9, 4.7), (9.6, 6.4)]),
        ],
        Icon::Merged => vec![
            ring((4.6, 3.9), 1.6),
            ring((4.6, 12.1), 1.6),
            ring((11.6, 8.6), 1.6),
            line([(4.6, 5.5), (4.6, 10.5)]),
            stroke(curve((4.6, 5.5), (4.6, 7.6), (6.2, 8.6), (10.0, 8.6))),
        ],
        Icon::Folder => vec![round(
            [(2.2, 3.3), (6.1, 3.3), (7.5, 4.9), (13.8, 4.9), (13.8, 12.6), (2.2, 12.6), (2.2, 3.3)],
            1.4,
        )],
        Icon::File => {
            vec![round([(4.0, 2.6), (9.0, 2.6), (12.0, 5.6), (12.0, 13.4), (4.0, 13.4), (4.0, 2.6)], 0.6), line([(9.0, 2.9), (9.0, 5.6), (11.7, 5.6)])]
        }
        Icon::Browser => {
            let side = |x| stroke(curve((8.0, 2.4), (x, 6.0), (x, 10.0), (8.0, 13.6)));
            vec![ring((8.0, 8.0), 5.6), line([(2.4, 8.0), (13.6, 8.0)]), side(11.6), side(4.4)]
        }
        // Settings is the gear every program has (0.30), not sliders.
        Icon::Settings => gear(),
        // The computer's screen stops short of the phone before it.
        Icon::Computers => vec![
            round([(10.8, 4.6), (10.8, 3.2), (1.8, 3.2), (1.8, 10.0), (8.6, 10.0)], 1.5),
            line([(4.2, 12.8), (8.2, 12.8)]),
            frame((10.2, 6.2), (4.0, 7.0), 1.2),
        ],
        // A screen and the line of its foot, without a stand.
        Icon::Monitor | Icon::Unreached => {
            let mut parts = vec![frame((1.8, 2.6), (12.4, 8.6), 1.8), line([(5.6, 13.6), (10.4, 13.6)])];
            if icon == Icon::Unreached {
                parts.push(thick(line([(2.0, 1.2), (14.6, 14.4)]), 4.0).cut());
                parts.push(line([(1.6, 1.4), (14.2, 14.6)]));
            }
            parts
        }
        Icon::Server => vec![
            frame((2.2, 2.8), (11.6, 4.4), 1.3),
            frame((2.2, 8.8), (11.6, 4.4), 1.3),
            disc((4.9, 5.0), 0.7),
            disc((4.9, 11.0), 0.7),
        ],
        Icon::Refresh => vec![stroke(arc((8.0, 8.0), 4.9, 0.0, 0.83)), line([(12.9, 2.7), (12.9, 5.6), (10.0, 5.6)])],
        Icon::Pencil => {
            vec![round([(3.0, 13.0), (3.7, 10.1), (10.7, 3.1), (12.9, 5.3), (5.9, 12.3), (3.0, 13.0)], 0.4), line([(9.2, 4.6), (11.4, 6.8)])]
        }
        Icon::Copy => vec![
            frame((5.6, 5.6), (7.6, 7.6), 1.6),
            round([(3.6, 10.4), (2.8, 10.4), (2.8, 2.8), (10.4, 2.8), (10.4, 3.6)], 1.4),
        ],
        Icon::More => [3.8, 8.0, 12.2].map(|x| disc((x, 8.0), 1.2)).into(),
        Icon::Home => vec![
            line([(2.6, 7.7), (8.0, 3.1), (13.4, 7.7)]),
            round([(4.3, 6.5), (4.3, 12.9), (11.7, 12.9), (11.7, 6.5)], 1.2),
        ],
        Icon::Bring => vec![line([(8.0, 2.4), (8.0, 9.6)]), line([(4.9, 6.7), (8.0, 9.8), (11.1, 6.7)]), line([(2.8, 12.9), (13.2, 12.9)])],
        Icon::Left => vec![line([(9.4, 4.8), (6.2, 8.0), (9.4, 11.2)])],
        Icon::Right => vec![line([(6.6, 4.8), (9.8, 8.0), (6.6, 11.2)])],
        Icon::Up => vec![line([(4.8, 9.6), (8.0, 6.4), (11.2, 9.6)])],
        Icon::Down => vec![line([(4.8, 6.6), (8.0, 9.8), (11.2, 6.6)])],
        Icon::Thought => {
            let left = curve((7.8, 3.9), (7.2, 3.3), (6.6, 3.2), (6.2, 3.2));
            let mut lobe = left;
            lobe.extend(curve((6.2, 3.2), (4.5, 3.2), (3.4, 4.4), (3.4, 5.8)));
            lobe.extend(curve((3.4, 5.8), (2.5, 6.3), (2.0, 7.1), (2.0, 8.1)));
            lobe.extend(curve((2.0, 8.1), (2.0, 9.3), (2.8, 10.3), (4.0, 10.6)));
            lobe.extend(curve((4.0, 10.6), (4.2, 11.9), (5.2, 12.8), (6.5, 12.8)));
            lobe.extend(curve((6.5, 12.8), (7.1, 12.8), (7.6, 12.6), (8.0, 12.3)));
            let other: Vec<Point> = lobe.iter().map(|&(x, y)| (16.0 - x, y)).collect();
            vec![stroke(lobe), stroke(other), line([(8.0, 3.9), (8.0, 12.3)])]
        }
        Icon::Picture => vec![
            frame((2.2, 3.0), (11.6, 10.0), 2.2),
            line([(2.6, 11.0), (5.8, 7.8), (8.4, 10.4), (10.2, 8.6), (13.4, 11.6)]),
            ring((10.6, 6.0), 1.0),
        ],
        Icon::Send => vec![line([(8.0, 13.0), (8.0, 3.4)]), line([(3.9, 7.4), (8.0, 3.3), (12.1, 7.4)])],
        Icon::Warn => vec![ring((8.0, 8.0), 5.7), line([(8.0, 5.0), (8.0, 8.6)]), disc((8.0, 10.95), 0.75)],
        Icon::Dot => vec![thick(ring((8.0, 8.0), 4.6), 1.4)],
        Icon::Chat => {
            // A rounded bubble with its tail at the lower left.
            let mut edge = curve((5.0, 2.8), (3.3, 2.8), (2.2, 3.9), (2.2, 5.6));
            edge.extend(curve((2.2, 5.6), (2.2, 6.6), (2.2, 7.4), (2.2, 8.4)));
            edge.extend(curve((2.2, 8.4), (2.2, 10.0), (3.2, 11.0), (4.6, 11.1)));
            edge.extend([(4.6, 13.2), (7.4, 11.2)]);
            edge.extend(curve((7.4, 11.2), (8.6, 11.2), (9.8, 11.2), (11.0, 11.2)));
            edge.extend(curve((11.0, 11.2), (12.7, 11.2), (13.8, 10.1), (13.8, 8.4)));
            edge.extend(curve((13.8, 8.4), (13.8, 7.4), (13.8, 6.6), (13.8, 5.6)));
            edge.extend(curve((13.8, 5.6), (13.8, 3.9), (12.7, 2.8), (11.0, 2.8)));
            edge.push((5.0, 2.8));
            vec![stroke(edge)]
        }
        Icon::Trash => vec![
            line([(2.8, 4.4), (13.2, 4.4)]),
            round([(6.2, 4.4), (6.2, 2.6), (9.8, 2.6), (9.8, 4.4)], 0.8),
            round([(4.0, 4.4), (4.8, 13.4), (11.2, 13.4), (12.0, 4.4)], 1.2),
            line([(6.8, 7.0), (6.8, 10.8)]),
            line([(9.2, 7.0), (9.2, 10.8)]),
        ],
        Icon::Keyboard => {
            let mut parts = vec![frame((1.6, 3.6), (12.8, 8.8), 1.8), line([(5.4, 10.2), (10.6, 10.2)])];
            for y in [6.0, 8.1] {
                parts.extend([4.2, 6.7, 9.3, 11.8].map(|x| disc((x, y), 0.62)));
            }
            parts
        }
        Icon::Palette => vec![ring((8.0, 8.0), 6.0), disc((5.7, 6.7), 0.75), disc((8.0, 5.0), 0.75), disc((10.3, 6.7), 0.75)],
        Icon::Wrap => {
            let mut turn = vec![(2.6, 8.0), (10.9, 8.0)];
            turn.extend(arc((10.9, 10.2), 2.2, -0.25, 0.25));
            turn.push((7.6, 12.4));
            vec![line([(2.6, 3.6), (13.2, 3.6)]), stroke(turn), line([(9.3, 10.7), (7.5, 12.4), (9.3, 14.1)]), line([(2.6, 12.4), (4.8, 12.4)])]
        }
        Icon::Info => vec![ring((8.0, 8.0), 5.7), line([(8.0, 7.4), (8.0, 11.0)]), disc((8.0, 5.1), 0.75)],
        Icon::Bulb => {
            // Its glass, open below where the socket is.
            let mut glass = vec![(6.2, 11.0), (6.2, 9.9)];
            glass.extend(arc((8.0, 6.2), 4.2, 0.33, 1.17));
            glass.extend([(9.8, 9.9), (9.8, 11.0), (6.2, 11.0)]);
            vec![stroke(glass), line([(6.6, 13.6), (9.4, 13.6)])]
        }
        Icon::Important => {
            let mut parts = shape(Icon::Chat);
            parts.extend([line([(8.0, 4.9), (8.0, 7.2)]), disc((8.0, 9.2), 0.75)]);
            parts
        }
        Icon::Careful => vec![round([(8.0, 2.4), (14.2, 13.2), (1.8, 13.2), (8.0, 2.4)], 1.4), line([(8.0, 6.6), (8.0, 9.3)]), disc((8.0, 11.3), 0.75)],
        Icon::Halt => {
            let corners: [Point; 9] = std::array::from_fn(|k| {
                let turn = TAU * (k as f64 + 0.5) / 8.0;
                (8.0 + 6.4 * turn.cos(), 8.0 + 6.4 * turn.sin())
            });
            vec![stroke(corners.to_vec()), line([(8.0, 5.0), (8.0, 8.6)]), disc((8.0, 10.95), 0.75)]
        }
        Icon::Star => {
            let points = (0..=10).map(|k| {
                let (turn, far) = (TAU * (f64::from(k) / 10.0 - 0.25), if k % 2 == 0 { 6.3 } else { 2.7 });
                (8.0 + far * turn.cos(), 8.4 + far * turn.sin())
            });
            vec![stroke(points.collect())]
        }
        Icon::User => {
            let mut shoulders = curve((2.7, 14.0), (3.7, 11.3), (5.7, 10.0), (8.0, 10.0));
            shoulders.extend(curve((8.0, 10.0), (10.3, 10.0), (12.3, 11.3), (13.3, 14.0)));
            vec![ring((8.0, 5.3), 2.7), stroke(shoulders)]
        }
        Icon::Laptop => fine(vec![frame((3.0, 3.0), (10.0, 7.5), 1.4), line([(1.5, 12.5), (14.5, 12.5)])]),
        Icon::Desktop => fine(vec![frame((2.0, 2.5), (12.0, 8.0), 1.4), line([(8.0, 10.5), (8.0, 13.5)]), line([(5.5, 13.5), (10.5, 13.5)])]),
        Icon::Rack => fine(vec![
            frame((2.5, 2.5), (11.0, 5.0), 1.4),
            frame((2.5, 8.5), (11.0, 5.0), 1.4),
            disc((5.25, 5.0), 0.65),
            disc((5.25, 11.0), 0.65),
            line([(8.5, 5.0), (11.0, 5.0)]),
            line([(8.5, 11.0), (11.0, 11.0)]),
        ]),
        Icon::Handset => fine(vec![frame((4.5, 1.5), (7.0, 13.0), 1.8), line([(7.25, 3.5), (8.75, 3.5)])]),
        Icon::Foldable => fine(vec![
            round([(8.0, 3.5), (2.5, 2.0), (2.5, 12.5), (8.0, 14.0), (13.5, 12.5), (13.5, 2.0), (8.0, 3.5)], 1.2),
            line([(8.0, 3.5), (8.0, 14.0)]),
        ]),
        Icon::Tablet => fine(vec![frame((2.5, 1.5), (11.0, 13.0), 1.8), line([(6.5, 12.5), (9.5, 12.5)])]),
        Icon::Watch => fine(vec![
            frame((4.0, 4.0), (8.0, 8.0), 2.2),
            line([(5.5, 4.0), (6.0, 1.5), (10.0, 1.5), (10.5, 4.0)]),
            line([(5.5, 12.0), (6.0, 14.5), (10.0, 14.5), (10.5, 12.0)]),
        ]),
        // A phone on its way from upright to its side, and the way it goes.
        Icon::Rotate => vec![
            round([(6.6, 2.9), (13.1, 9.4), (9.4, 13.1), (2.9, 6.6), (6.6, 2.9)], 1.1),
            stroke(arc((8.0, 8.0), 6.0, -0.19, -0.03)),
            line([(12.0, 6.2), (13.9, 7.1), (14.8, 5.3)]),
            stroke(arc((8.0, 8.0), 6.0, 0.31, 0.47)),
            line([(4.0, 9.8), (2.1, 8.9), (1.2, 10.7)]),
        ],
        Icon::Recents => vec![frame((3.3, 3.3), (9.4, 9.4), 1.8)],
        Icon::Camera => vec![
            round([(2.0, 4.8), (5.0, 4.8), (6.2, 3.0), (9.8, 3.0), (11.0, 4.8), (14.0, 4.8), (14.0, 12.8), (2.0, 12.8), (2.0, 4.8)], 1.3),
            ring((8.0, 8.7), 2.3),
        ],
        Icon::App => fine(vec![frame((2.5, 2.5), (11.0, 11.0), 3.0), ring((8.0, 8.0), 2.6)]),
        Icon::Eye => {
            let mut lids = curve((1.5, 8.0), (3.4, 4.9), (5.6, 3.5), (8.0, 3.5));
            lids.extend(curve((8.0, 3.5), (10.4, 3.5), (12.6, 4.9), (14.5, 8.0)));
            lids.extend(curve((14.5, 8.0), (12.6, 11.1), (10.4, 12.5), (8.0, 12.5)));
            lids.extend(curve((8.0, 12.5), (5.6, 12.5), (3.4, 11.1), (1.5, 8.0)));
            vec![stroke(lids), ring((8.0, 8.0), 1.9)]
        }
        Icon::Lock => {
            let body = round([(3.6, 7.4), (12.4, 7.4), (12.4, 13.6), (3.6, 13.6), (3.6, 7.4)], 1.2);
            let mut shackle = vec![(5.4, 7.4), (5.4, 5.2)];
            shackle.extend(arc((8.0, 5.2), 2.6, 0.5, 1.0));
            shackle.push((10.6, 7.4));
            vec![body, stroke(shackle)]
        }
        Icon::Play => vec![round([(5.0, 3.0), (12.8, 8.0), (5.0, 13.0), (5.0, 3.0)], 1.3)],
        Icon::Pause => vec![line([(5.6, 3.4), (5.6, 12.6)]), line([(10.4, 3.4), (10.4, 12.6)])],
        Icon::Flask => vec![
            round([(6.6, 2.6), (6.6, 6.4), (2.9, 12.0), (3.6, 13.3), (12.4, 13.3), (13.1, 12.0), (9.4, 6.4), (9.4, 2.6)], 0.9),
            line([(5.6, 2.6), (10.4, 2.6)]),
            line([(4.9, 9.8), (11.1, 9.8)]),
        ],
        Icon::Lint => vec![
            line([(1.9, 4.6), (3.1, 5.8), (5.3, 3.4)]),
            line([(7.6, 4.6), (14.1, 4.6)]),
            line([(1.9, 10.8), (3.1, 12.0), (5.3, 9.6)]),
            line([(7.6, 10.8), (14.1, 10.8)]),
        ],
        Icon::Hammer => vec![
            round([(6.7, 4.2), (8.7, 2.2), (13.2, 6.7), (11.2, 8.7), (6.7, 4.2)], 0.7),
            line([(2.8, 13.2), (9.2, 6.8)]),
        ],
        Icon::Wrench => vec![stroke(arc((10.3, 5.7), 3.1, 0.0, 0.75)), line([(8.1, 7.9), (2.8, 13.2)])],
        Icon::Bug => vec![
            frame((5.1, 5.2), (5.8, 8.2), 2.8),
            stroke(arc((8.0, 5.2), 1.9, 0.5, 1.0)),
            line([(8.0, 7.6), (8.0, 13.0)]),
            line([(5.1, 8.0), (2.6, 7.0)]),
            line([(10.9, 8.0), (13.4, 7.0)]),
            line([(5.1, 10.6), (2.4, 10.6)]),
            line([(10.9, 10.6), (13.6, 10.6)]),
            line([(5.6, 12.6), (3.2, 13.8)]),
            line([(10.4, 12.6), (12.8, 13.8)]),
        ],
        Icon::OpenOut => vec![
            round([(7.0, 3.0), (3.0, 3.0), (3.0, 13.0), (13.0, 13.0), (13.0, 9.0)], 1.8),
            line([(9.4, 2.6), (13.4, 2.6), (13.4, 6.6)]),
            line([(13.2, 2.8), (7.6, 8.4)]),
        ],
        Icon::Larger => vec![
            line([(9.8, 2.6), (13.4, 2.6), (13.4, 6.2)]),
            line([(13.2, 2.8), (9.4, 6.6)]),
            line([(6.2, 13.4), (2.6, 13.4), (2.6, 9.8)]),
            line([(2.8, 13.2), (6.6, 9.4)]),
        ],
        Icon::Smaller => vec![
            line([(9.4, 3.0), (9.4, 6.6), (13.0, 6.6)]),
            line([(9.6, 6.4), (13.4, 2.6)]),
            line([(6.6, 13.0), (6.6, 9.4), (3.0, 9.4)]),
            line([(6.4, 9.6), (2.6, 13.4)]),
        ],
        Icon::Reply => {
            let mut tail = vec![(2.8, 8.0), (10.2, 8.0)];
            tail.extend(arc((10.2, 11.0), 3.0, -0.25, 0.0));
            tail.push((13.2, 12.6));
            vec![line([(6.4, 4.4), (2.8, 8.0), (6.4, 11.6)]), stroke(tail)]
        }
        Icon::Fork => vec![
            ring((4.2, 3.8), 1.6),
            ring((11.8, 3.8), 1.6),
            ring((8.0, 12.2), 1.6),
            round([(4.2, 5.4), (4.2, 7.9), (11.8, 7.9), (11.8, 5.4)], 1.6),
            line([(8.0, 7.9), (8.0, 10.6)]),
        ],
        Icon::Bell | Icon::Muted => {
            let mut dome = curve((3.2, 11.2), (4.4, 9.8), (4.4, 8.6), (4.4, 7.0));
            dome.extend(curve((4.4, 7.0), (4.4, 4.8), (6.0, 3.2), (8.0, 3.2)));
            dome.extend(curve((8.0, 3.2), (10.0, 3.2), (11.6, 4.8), (11.6, 7.0)));
            dome.extend(curve((11.6, 7.0), (11.6, 8.6), (11.6, 9.8), (12.8, 11.2)));
            dome.push((3.2, 11.2));
            let mut parts = vec![stroke(dome), line([(6.6, 13.2), (9.4, 13.2)]), line([(8.0, 1.6), (8.0, 3.2)])];
            if icon == Icon::Muted {
                parts.push(thick(line([(2.4, 2.4), (13.6, 13.6)]), 2.6).cut());
                parts.push(line([(2.4, 2.4), (13.6, 13.6)]));
            }
            parts
        }
        Icon::Clock => vec![ring((8.0, 8.0), 5.6), line([(8.0, 4.8), (8.0, 8.0), (10.4, 9.4)])],
        // As large as the rings of the other states: three quarters of one,
        // and the half of a smaller that is cut out of it, up at the right.
        Icon::Moon => {
            let mut edge = arc((8.0, 8.0), 5.6, 0.0, 0.75);
            edge.extend(arc((10.8, 5.2), 2.8 * std::f64::consts::SQRT_2, 0.625, 0.125));
            vec![stroke(edge)]
        }
        Icon::LightOrDark => vec![ring((8.0, 8.0), 5.6), Part { form: Form::Fill(vec![arc((8.0, 8.0), 5.6, 0.25, 0.75)]), ink: 1.0 }],
        Icon::Cup | Icon::CupNever => {
            // The drawing's cup, from its 14 points to these 16.
            let mut parts = vec![
                line([(2.9, 6.9), (10.9, 6.9)]),
                round([(2.9, 6.9), (2.9, 13.1), (10.9, 13.1), (10.9, 6.9)], 2.6),
                stroke(arc((11.9, 9.25), 1.5, -0.25, 0.25)),
            ];
            if icon == Icon::Cup {
                parts.extend([line([(5.3, 2.5), (5.3, 4.3)]), line([(8.5, 2.5), (8.5, 4.3)])]);
            } else {
                parts.push(line([(2.1, 14.2), (13.9, 2.3)]));
            }
            parts
        }
        Icon::Filter => vec![round([(2.4, 3.6), (13.6, 3.6), (9.4, 8.6), (9.4, 12.8), (6.6, 11.4), (6.6, 8.6), (2.4, 3.6)], 0.8)],
        Icon::Pin => vec![
            line([(5.2, 2.2), (10.8, 2.2)]),
            round([(6.3, 2.2), (6.3, 6.4), (3.9, 9.4), (12.1, 9.4), (9.7, 6.4), (9.7, 2.2)], 0.7),
            line([(8.0, 9.4), (8.0, 14.0)]),
        ],
        Icon::Archive => vec![
            frame((2.0, 3.0), (12.0, 3.4), 1.0),
            round([(3.0, 6.4), (3.0, 13.0), (13.0, 13.0), (13.0, 6.4)], 1.2),
            line([(6.4, 9.0), (9.6, 9.0)]),
        ],
        Icon::Mic => vec![
            // Its head, round at both ends, in the cup of its stand.
            frame((5.9, 1.9), (4.2, 8.0), 2.1),
            stroke(arc((8.0, 7.6), 4.3, 0.0, 0.5)),
            line([(8.0, 11.9), (8.0, 14.0)]),
            line([(5.7, 14.0), (10.3, 14.0)]),
        ],
        Icon::Speaker | Icon::SpeakerOff => {
            let body = Part { form: Form::Fill(vec![vec![(1.8, 6.0), (4.4, 6.0), (7.8, 3.0), (7.8, 13.0), (4.4, 10.0), (1.8, 10.0)]]), ink: 1.0 };
            if icon == Icon::SpeakerOff {
                vec![body, line([(10.2, 6.0), (14.2, 10.0)]), line([(14.2, 6.0), (10.2, 10.0)])]
            } else {
                vec![body, stroke(arc((8.4, 8.0), 2.6, -0.11, 0.11)), stroke(arc((8.4, 8.0), 5.2, -0.13, 0.13))]
            }
        }
        Icon::Private => vec![
            Part { form: Form::Fill(vec![vec![(4.6, 3.0), (11.4, 3.0), (12.4, 7.0), (3.6, 7.0)]]), ink: 1.0 },
            line([(1.6, 7.6), (14.4, 7.6)]),
            ring((5.0, 11.3), 2.1),
            ring((11.0, 11.3), 2.1),
            line([(7.1, 11.0), (8.9, 11.0)]),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Icon; 109] = [
        Icon::Menu,
        Icon::Minimize,
        Icon::Maximize,
        Icon::Restore,
        Icon::Shut,
        Icon::Lock,
        Icon::Plus,
        Icon::Close,
        Icon::Check,
        Icon::Unchecked,
        Icon::Search,
        Icon::Sidebar,
        Icon::Panel,
        Icon::Columns,
        Icon::Prompt,
        Icon::Agent,
        Icon::Claude,
        Icon::Codex,
        Icon::OpenCode,
        Icon::Pi,
        Icon::Antigravity,
        Icon::Spinner(0),
        Icon::Question,
        Icon::Problem,
        Icon::Complete,
        Icon::Failed,
        Icon::Unfinished,
        Icon::Unknown,
        Icon::Branch,
        Icon::Commit,
        Icon::PullRequest,
        Icon::Merged,
        Icon::Folder,
        Icon::File,
        Icon::Browser,
        Icon::Settings,
        Icon::Computers,
        Icon::Monitor,
        Icon::Unreached,
        Icon::Server,
        Icon::Refresh,
        Icon::Pencil,
        Icon::Copy,
        Icon::More,
        Icon::Left,
        Icon::Right,
        Icon::Up,
        Icon::Down,
        Icon::Spinner(9),
        Icon::Room(12),
        Icon::Share(81),
        Icon::Share(100),
        Icon::Thought,
        Icon::Picture,
        Icon::Send,
        Icon::Warn,
        Icon::Dot,
        Icon::Chat,
        Icon::Eye,
        Icon::Play,
        Icon::Pause,
        Icon::Flask,
        Icon::Lint,
        Icon::Hammer,
        Icon::Wrench,
        Icon::Bug,
        Icon::OpenOut,
        Icon::Larger,
        Icon::Smaller,
        Icon::Reply,
        Icon::Fork,
        Icon::Bell,
        Icon::Muted,
        Icon::Clock,
        Icon::Moon,
        Icon::LightOrDark,
        Icon::Cup,
        Icon::CupNever,
        Icon::Filter,
        Icon::Archive,
        Icon::Pin,
        Icon::Mic,
        Icon::Speaker,
        Icon::SpeakerOff,
        Icon::Private,
        Icon::Trash,
        Icon::Keyboard,
        Icon::Palette,
        Icon::Info,
        Icon::User,
        Icon::Laptop,
        Icon::Desktop,
        Icon::Rack,
        Icon::Handset,
        Icon::Foldable,
        Icon::Tablet,
        Icon::Watch,
        Icon::Rotate,
        Icon::Recents,
        Icon::Camera,
        Icon::App,
        Icon::Home,
        Icon::Bring,
        Icon::Wrap,
        Icon::Bulb,
        Icon::Important,
        Icon::Careful,
        Icon::Halt,
        Icon::Star,
    ];

    /// The coverage at a point of the icon's box, at two pixels to a point.
    fn at(icon: Icon, (x, y): Point) -> u8 {
        draw(icon, 32)[(y * 2.0) as usize * 32 + (x * 2.0) as usize]
    }

    #[test]
    fn every_icon_is_whole_in_its_box_and_no_two_look_the_same() {
        let drawn = ALL.map(|icon| draw(icon, 48));
        for (i, data) in drawn.iter().enumerate() {
            let icon = ALL[i];
            assert!(data.contains(&255), "{icon:?} is faint");
            let edge = (0..48).flat_map(|n| [n, 47 * 48 + n, n * 48, n * 48 + 47]);
            assert!(edge.into_iter().all(|pixel| data[pixel] == 0), "{icon:?} is cut at its box");
            assert!(drawn[..i].iter().all(|other| other != data), "{icon:?} looks like another");
        }
    }

    #[test]
    fn an_edge_is_smoothed_by_how_much_of_a_pixel_it_covers() {
        // The plus's upright bar is 1.35 points wide around x = 8: at 2
        // pixels to a point it covers pixels 14.65 to 17.35 across.
        let data = draw(Icon::Plus, 32);
        let row = 8 * 32;
        assert_eq!(data[row + 13], 0);
        assert!((87..=92).contains(&data[row + 14]), "{}", data[row + 14]);
        assert_eq!((data[row + 15], data[row + 16]), (255, 255));
        assert!((87..=92).contains(&data[row + 17]), "{}", data[row + 17]);
        assert_eq!(data[row + 18], 0);
    }

    #[test]
    fn the_spinner_turns_its_arc_round_a_faint_ring() {
        let (top, right, bottom, left) = ((8.4, 2.4), (13.6, 7.6), (7.6, 13.6), (2.4, 8.4));
        let faint = at(Icon::Spinner(0), bottom);
        assert!((40..=70).contains(&faint), "{faint}");
        assert!(at(Icon::Spinner(0), top) > 200 && at(Icon::Spinner(0), right) > 200);
        assert_eq!(at(Icon::Spinner(0), left), faint);
        assert_eq!(at(Icon::Spinner(0), (8.0, 8.0)), 0);
        // Half a turn on, the arc is across from where it was.
        let half = TURN / 2;
        assert!(at(Icon::Spinner(half), bottom) > 200 && at(Icon::Spinner(half), left) > 200);
        assert!(at(Icon::Spinner(half), top) < 100);
        // Each step turns it, and a step past the turn is the one it comes
        // round to.
        let steps: Vec<_> = (0..TURN).map(|step| draw(Icon::Spinner(step), 32)).collect();
        for (i, a) in steps.iter().enumerate() {
            assert!(steps[i + 1..].iter().all(|b| a != b), "step {i} looks like a later one");
        }
        assert_eq!(draw(Icon::Spinner(TURN + 3), 32), steps[3]);
    }

    /// Twice as large as other icons, a device's upright and level lines lie
    /// on whole pixels at one and at two to a point: none is blurred.
    #[test]
    fn a_device_has_sharp_sides_at_the_size_it_is_shown() {
        for icon in [Icon::Laptop, Icon::Desktop, Icon::Rack, Icon::Handset, Icon::Tablet] {
            for side in [32_u16, 64] {
                let (data, wide) = (draw(icon, side), usize::from(side));
                // Across the middle of its upper half, clear of the corners.
                let row = &data[wide * wide * 5 / 16..][..wide];
                let inks: Vec<u8> = row.iter().copied().filter(|&ink| ink > 0).collect();
                assert!(!inks.is_empty() && inks[0] == 255 && inks[inks.len() - 1] == 255, "{icon:?} at {side}: {inks:?}");
            }
        }
    }

    #[test]
    fn a_share_is_an_arc_from_the_top_round_as_far_as_is_left() {
        // The ring's line, at two pixels to a point: 6 points from the
        // middle, 2.4 wide.
        let (top, right, bottom, left) = ((8.0, 2.2), (13.8, 8.0), (8.0, 13.8), (2.2, 8.0));
        let whole = Icon::Share(100);
        for point in [top, right, bottom, left] {
            assert!(at(whole, point) > 200, "{point:?}");
        }
        assert_eq!(at(whole, (8.0, 8.0)), 0);
        // A quarter and a little more reaches the right, not the bottom.
        let quarter = Icon::Share(30);
        assert!(at(quarter, (9.6, 2.2)) > 200 && at(quarter, right) > 200);
        assert_eq!(at(quarter, bottom), 0);
        assert_eq!(at(quarter, left), 0);
        // Three quarters and a little more: all but the top's left.
        let most = Icon::Share(81);
        assert!(at(most, bottom) > 200 && at(most, left) > 200);
        assert_eq!(at(most, (5.0, 3.0)), 0);
        // Its ends are round: the line goes on half a pen past its start.
        assert!(at(quarter, (7.2, 2.2)) > 100);
    }

    #[test]
    fn the_moon_is_a_sickle_open_to_the_upper_right() {
        let (top, right, bottom, left) = ((8.0, 2.4), (13.5, 8.0), (8.0, 13.6), (2.4, 8.0));
        for point in [top, right, bottom, left, (8.0, 8.0)] {
            assert!(at(Icon::Moon, point) > 200, "{point:?}");
        }
        for open in [(12.0, 4.0), (10.8, 5.2), (5.0, 10.0)] {
            assert_eq!(at(Icon::Moon, open), 0, "{open:?}");
        }
    }

    #[test]
    fn a_question_is_cut_out_of_its_disc() {
        for icon in [Icon::Question, Icon::Problem] {
            assert_eq!(at(icon, (3.0, 8.0)), 255, "{icon:?}");
            assert!(at(icon, (8.0, 11.2)) < 30, "{icon:?}");
            assert_eq!(at(icon, (0.5, 0.5)), 0, "{icon:?}");
        }
    }

    #[test]
    fn what_is_crossed_out_has_its_slash_in_a_gap() {
        for (icon, crossed) in [(Icon::Monitor, Icon::Unreached), (Icon::Bell, Icon::Muted)] {
            assert_eq!((at(icon, (8.0, 8.0)), at(crossed, (8.0, 8.0))), (0, 255), "{crossed:?}");
        }
        assert!(at(Icon::Monitor, (4.4, 2.6)) > 200 && at(Icon::Unreached, (4.4, 2.6)) < 30);
    }

    #[test]
    fn a_frames_corners_are_round_and_it_is_divided_where_it_says() {
        for icon in [Icon::Sidebar, Icon::Panel] {
            for edge in [(5.0, 3.0), (5.0, 13.0), (2.2, 5.5), (13.8, 5.5)] {
                assert!(at(icon, edge) > 200, "{icon:?} {edge:?}");
            }
            assert_eq!(at(icon, (2.0, 2.8)), 0, "{icon:?}");
        }
        assert!(at(Icon::Sidebar, (6.4, 6.0)) > 200 && at(Icon::Sidebar, (9.6, 6.0)) == 0);
        assert!(at(Icon::Panel, (9.6, 6.0)) > 200 && at(Icon::Panel, (6.4, 6.0)) == 0);
    }

    #[test]
    fn a_turn_of_steps_takes_a_second_and_a_half() {
        let turn = STEP * u32::from(TURN);
        assert!(turn.abs_diff(Duration::from_millis(1500)) < Duration::from_millis(1), "{turn:?}");
    }
}
