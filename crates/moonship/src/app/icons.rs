//! The App's icons, drawn by Moonship itself rather than taken from a font:
//! a few strokes and fills each, as coverage that a color tints. Each is
//! drawn once for each size and kept in the atlas with the glyphs.

use std::f64::consts::TAU;
use std::time::Duration;

/// An icon, in its own box of points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    /// Opens a Terminal.
    Plus,
    /// A working Agent: an arc going round a faint ring, at one of `TURN`
    /// steps of its turn; at the first, its head is at the top.
    Spinner(u8),
    /// A Terminal running a shell, or any program but an Agent: a prompt.
    Prompt,
    /// An Agent: a star of four points.
    Agent,
    Question,
    Complete,
    Problem,
    /// Opens a Pane beside another, to its right or below it: a window
    /// divided across or down.
    Computers,
    Workspace,
    Compose,
    Pin,
    Palette,
    Projects,
    Board,
    Tasks,
    Bot,
    Inspector,
    Ports,
    Phone,
    Settings,
    Monitor,
    Branch,
    Folder,
    File,
    Refresh,
    Server,
    Pencil,
    Copy,
    Trash,
    Power,
    More,
    Search,
    /// Rows of one kind: every Terminal, one under another.
    List,
    Browser,
    PaneRight,
    PaneBelow,
    /// Branch with a plus, arrow out of a card, and disclosure chevrons.
    NewHelper,
    Detach,
    Left,
    Right,
    Down,
    /// Closes a Terminal: a cross.
    Close,
}

/// The steps of the spinner's turn, and how long each is shown: a turn
/// takes a second and a half.
pub const TURN: u8 = 36;
pub const STEP: Duration = Duration::from_micros(41_667);

/// The coverage of an icon at `scale` pixels to a point: its width and
/// height in pixels, and a byte a pixel, rows top to bottom. Each pixel is
/// covered as far as its middle lies inside a part, smoothed over a pixel
/// at the part's edge; where parts meet, by the one covering it most.
pub fn draw(icon: Icon, scale: f64) -> (usize, usize, Vec<u8>) {
    let ((width, height), parts) = shape(icon);
    let (w, h) = ((width * scale).ceil() as usize, (height * scale).ceil() as usize);
    let mut data = vec![0; w * h];
    for y in 0..h {
        for x in 0..w {
            let at = ((x as f64 + 0.5) / scale, (y as f64 + 0.5) / scale);
            let ink = parts.iter().map(|part| part.ink * (0.5 - part.distance(at) * scale).clamp(0.0, 1.0)).fold(0.0, f64::max);
            data[y * w + x] = (ink * 255.0).round() as u8;
        }
    }
    (w, h, data)
}

/// What a part of an icon is: a line or an arc, drawn with a pen of a width
/// with round ends, or a shape filled.
enum Form {
    Line { from: (f64, f64), to: (f64, f64), width: f64 },
    /// Round `center`, clockwise from angle `from` to `to`, in radians from
    /// the right, down being a quarter turn.
    Arc { center: (f64, f64), radius: f64, from: f64, to: f64, width: f64 },
    Fill(Vec<(f64, f64)>),
}

/// A part of an icon, and how much of its color it takes.
struct Part {
    form: Form,
    ink: f64,
}

impl Part {
    /// How far a point is outside the part, in points: less than zero
    /// inside it.
    fn distance(&self, p: (f64, f64)) -> f64 {
        match &self.form {
            &Form::Line { from, to, width } => segment(p, from, to) - width / 2.0,
            &Form::Arc { center, radius, from, to, width } => {
                let v = (p.0 - center.0, p.1 - center.1);
                let along = (v.1.atan2(v.0) - from).rem_euclid(TAU);
                let end = |angle: f64| (center.0 + radius * angle.cos(), center.1 + radius * angle.sin());
                let off = if along <= to - from { (v.0.hypot(v.1) - radius).abs() } else { length(p, end(from)).min(length(p, end(to))) };
                off - width / 2.0
            }
            Form::Fill(points) => {
                let edges = points.iter().zip(points.iter().cycle().skip(1));
                let mut inside = false;
                let mut near = f64::MAX;
                for (&a, &b) in edges {
                    near = near.min(segment(p, a, b));
                    if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
                        inside = !inside;
                    }
                }
                if inside { -near } else { near }
            }
        }
    }
}

fn length(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// How far a point is from the line from `a` to `b`.
fn segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (ab, ap) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let t = ((ap.0 * ab.0 + ap.1 * ab.1) / (ab.0 * ab.0 + ab.1 * ab.1)).clamp(0.0, 1.0);
    length(p, (a.0 + ab.0 * t, a.1 + ab.1 * t))
}

/// An icon's box, in points.
pub fn size(icon: Icon) -> (f64, f64) {
    match icon {
        Icon::Computers
        | Icon::File | Icon::Refresh | Icon::Folder | Icon::Branch | Icon::Monitor | Icon::Server | Icon::Pencil | Icon::Trash | Icon::Copy
        | Icon::Pin | Icon::Compose | Icon::Palette | Icon::Projects
        | Icon::Workspace | Icon::Board | Icon::Tasks | Icon::Bot | Icon::Inspector | Icon::Ports | Icon::Phone | Icon::Settings
        | Icon::Power | Icon::More
        | Icon::Search
        | Icon::List
        | Icon::Browser
        | Icon::Plus
        | Icon::Prompt
        | Icon::Agent
        | Icon::Question | Icon::Complete | Icon::Problem
        | Icon::Spinner(_)
        | Icon::PaneRight
        | Icon::PaneBelow
        | Icon::Close
        | Icon::NewHelper
        | Icon::Detach
        | Icon::Left
        | Icon::Right
        | Icon::Down => (14.0, 14.0),
    }
}

/// An icon's box, in points, and its parts, drawn in points.
fn shape(icon: Icon) -> ((f64, f64), Vec<Part>) {
    let line = |from, to, width| Part { form: Form::Line { from, to, width }, ink: 1.0 };
    let parts = match icon {
        Icon::Inspector => {
            let outline =
                [(2., 2.), (12., 2.), (13., 3.), (13., 11.), (12., 12.), (2., 12.), (1., 11.), (1., 3.), (2., 2.)];
            let mut strokes: Vec<_> = outline.windows(2).map(|p| line(p[0], p[1], 1.2)).collect();
            strokes.push(line((8.9, 2.5), (8.9, 11.5), 1.2));
            strokes
        }
        Icon::Bot => {
            let outline = [
                (3., 4.),
                (11., 4.),
                (12.5, 5.5),
                (12.5, 10.5),
                (11., 12.),
                (3., 12.),
                (1.5, 10.5),
                (1.5, 5.5),
                (3., 4.),
            ];
            let mut strokes: Vec<_> = outline.windows(2).map(|p| line(p[0], p[1], 1.25)).collect();
            strokes.extend([
                line((7., 1.4), (7., 4.), 1.2),
                line((4.8, 7.4), (4.8, 8.5), 1.55),
                line((9.2, 7.4), (9.2, 8.5), 1.55),
            ]);
            strokes
        }
        Icon::Tasks => {
            let mut strokes = vec![];
            for y in [3.7, 10.1] {
                strokes.extend([
                    line((1., y), (2.5, y + 1.5), 1.35),
                    line((2.5, y + 1.5), (5., y - 1.6), 1.35),
                    line((7.2, y), (13., y), 1.3),
                ]);
            }
            strokes
        }
        Icon::Board => {
            let mut strokes = vec![];
            for (x, end) in [(1., 10.), (5.8, 7.8), (10.6, 12.)] {
                let outline = [(x, 2.), (x + 2.4, 2.), (x + 2.4, end), (x, end), (x, 2.)];
                strokes.extend(outline.windows(2).map(|p| line(p[0], p[1], 1.15)));
            }
            strokes
        }
        Icon::Pin => {
            let points = [
                (2.1, 6.8),
                (3.3, 5.6),
                (5., 5.65),
                (8.25, 2.4),
                (8.1, 1.25),
                (9.1, 1.),
                (13., 4.9),
                (12.75, 5.9),
                (11.6, 5.75),
                (8.35, 9.),
                (8.4, 10.7),
                (7.2, 11.9),
                (2.1, 6.8),
            ];
            let mut strokes: Vec<_> = points.windows(2).map(|p| line(p[0], p[1], 1.12)).collect();
            strokes.push(line((4.55, 9.45), (1.25, 12.75), 1.25));
            strokes
        }
        Icon::Compose => {
            let box_edge = [
                (7., 2.25),
                (2.7, 2.25),
                (1.3, 3.65),
                (1.3, 11.35),
                (2.7, 12.75),
                (10.4, 12.75),
                (11.8, 11.35),
                (11.8, 7.),
            ];
            let pencil = [(5., 9.), (5.45, 6.95), (11.18, 1.22), (12.78, 2.82), (7.05, 8.55), (5., 9.)];
            box_edge.windows(2).chain(pencil.windows(2)).map(|p| line(p[0], p[1], 1.2)).collect()
        }
        Icon::Palette => {
            let edge =
                [(2., 2.), (12., 2.), (13., 3.), (13., 11.), (12., 12.), (2., 12.), (1., 11.), (1., 3.), (2., 2.)];
            let mut strokes: Vec<_> = edge.windows(2).map(|p| line(p[0], p[1], 1.15)).collect();
            strokes.extend([
                line((3.8, 5.), (6., 7.), 1.2),
                line((6., 7.), (3.8, 9.), 1.2),
                line((7.6, 9.), (10.1, 9.), 1.2),
            ]);
            strokes
        }
        Icon::Projects => {
            let upper =
                [(9.8, 4.45), (9.8, 2.6), (8.6, 1.4), (2.2, 1.4), (1., 2.6), (1., 9.), (2.2, 10.2), (3.9, 10.2)];
            let lower = [
                (4., 5.65),
                (5.2, 4.45),
                (7.5, 4.45),
                (9., 6.),
                (12., 6.),
                (13., 7.),
                (13., 11.45),
                (11.9, 12.55),
                (5.1, 12.55),
                (4., 11.45),
                (4., 5.65),
            ];
            upper.windows(2).chain(lower.windows(2)).map(|p| line(p[0], p[1], 1.2)).collect()
        }
        Icon::Workspace => {
            let outline = [(7., 1.4), (13., 4.8), (7., 8.), (1., 4.8), (7., 1.4)];
            let base = [(1., 8.7), (7., 12.1), (13., 8.7)];
            outline.windows(2).chain(base.windows(2)).map(|p| line(p[0], p[1], 1.25)).collect()
        }
        Icon::Phone => {
            let p = [(4.,1.),(10.,1.),(11.,2.),(11.,12.),(10.,13.),(4.,13.),(3.,12.),(3.,2.),(4.,1.)];
            let mut a: Vec<_> = p.windows(2).map(|p| line(p[0], p[1], 1.25)).collect();
            a.push(line((6.,10.8),(8.,10.8),1.2));
            a
        }
        Icon::Ports => vec![
            line((1.5,4.),(12.,4.),1.3), line((9.4,1.4),(12.,4.),1.3),line((9.4,6.6),(12.,4.),1.3),
            line((12.5,10.),(2.,10.),1.3), line((4.6,7.4),(2.,10.),1.3),line((4.6,12.6),(2.,10.),1.3)
        ],
        Icon::Settings => {
            let mut a = Vec::new();
            for (y,x) in [(3.,5.),(7.,9.5),(11.,4.)] {
                a.push(line((1.,y),(x-1.4,y),1.2));
                a.push(line((x+1.4,y),(13.,y),1.2));
                a.push(Part { form: Form::Arc { center:(x,y), radius:1.55, from:0., to:TAU, width:1.2 },ink:1.0 });
            }
            a
        }
        Icon::File => {
            let outline = [(3., 1.3), (8., 1.3), (11.3, 4.6), (11.3, 12.7), (3., 12.7), (3., 1.3)];
            let fold = [(8., 1.3), (8., 4.6), (11.3, 4.6)];
            outline.windows(2).chain(fold.windows(2)).map(|p| line(p[0], p[1], 1.1)).collect()
        }
        Icon::Refresh => vec![
            Part {
                form: Form::Arc { center: (7., 7.), radius: 4.9, from: 0.25, to: TAU - 0.54, width: 1.25 },
                ink: 1.,
            },
            line((11.7, 1.5), (11.7, 4.9), 1.2),
            line((11.7, 4.9), (8.3, 4.9), 1.2),
        ],
        Icon::Folder => {
            let points = [(1.1, 3.1), (1.9, 2.3), (5.5, 2.3), (7.1, 4.0), (12., 4.0), (12.9, 4.9), (12.9, 10.9), (12.1, 11.7), (1.9, 11.7), (1.1, 10.9), (1.1, 3.1)];
            points.windows(2).map(|p| line(p[0], p[1], 1.25)).collect()
        }
        Icon::Branch => {
            let mut path = vec![
                line((3.5, 4.75), (3.5, 9.25), 1.35),
                line((10.5, 4.75), (10.5, 5.5), 1.35),
                line((10.5, 5.5), (9.5, 6.6), 1.35),
                line((9.5, 6.6), (5., 7.5), 1.35),
                line((5., 7.5), (3.5, 9.25), 1.35),
            ];
            for center in [(3.5, 3.), (3.5, 11.), (10.5, 3.)] {
                path.push(Part { form: Form::Arc { center, radius: 1.7, from: 0., to: TAU, width: 1.35 }, ink: 1.0 });
            }
            path
        }
        Icon::Plus => vec![line((7.0, 2.2), (7.0, 11.8), 1.6), line((2.2, 7.0), (11.8, 7.0), 1.6)],
        Icon::Monitor | Icon::Server | Icon::Copy => {
            let mut parts = vec![];
            let mut box_at = |l,t,r,b| {
                let q = 1.45;
                let w = 1.18;
                parts.extend([line((l+q,t),(r-q,t),w),line((r,t+q),(r,b-q),w),
                    line((l+q,b),(r-q,b),w),line((l,t+q),(l,b-q),w)]);
                for (i, center) in [(r-q,b-q),(l+q,b-q),(l+q,t+q),(r-q,t+q)].into_iter().enumerate() {
                    parts.push(Part { form: Form::Arc { center, radius:q, from:i as f64*TAU/4., to:(i+1) as f64*TAU/4.,width:w }, ink:1. });
                }
            };
            if icon == Icon::Copy {
                box_at(4.75,4.75,12.5,12.5);
                parts.extend([
                    line((1.5,8.7),(1.5,2.9),1.18),
                    line((1.5,2.9),(2.9,1.5),1.18),
                    line((2.9,1.5),(8.7,1.5),1.18),
                ]);
            } else if icon == Icon::Monitor {
                box_at(1.,1.65,13.,10.);
                parts.extend([line((7.,10.),(7.,12.5),1.25),line((4.2,12.5),(9.8,12.5),1.25)]);
            } else {
                box_at(1.25,1.35,12.75,5.85);
                box_at(1.25,8.15,12.75,12.65);
                for y in [3.6,10.4] { parts.push(line((3.55,y),(3.62,y),1.25)); }
            }
            parts
        }
        Icon::Pencil => {
            let points = [(1.7,12.3),(2.4,9.25),(10.3,1.35),(12.65,3.7),(4.75,11.6),(1.7,12.3)];
            let mut parts: Vec<_> = points.windows(2).map(|p| line(p[0],p[1],1.2)).collect();
            parts.push(line((8.7,3.1),(10.9,5.3),1.1));
            parts
        }
        Icon::Trash => vec![
            line((1.6,3.55),(12.4,3.55),1.2), line((5.4,1.4),(8.6,1.4),1.3),
            line((3.,3.8),(3.6,12.5),1.15), line((11.,3.8),(10.4,12.5),1.15),
            line((3.6,12.5),(10.4,12.5),1.15), line((5.7,5.9),(5.85,10.1),1.05), line((8.3,5.9),(8.15,10.1),1.05),
        ],
        Icon::Computers => {
            let mut parts = Vec::new();
            for (x, y, w, h) in [(1., 1.4, 8.3, 6.3), (5., 6., 8., 6.3)] {
                for (a, b) in [((x, y), (x + w, y)), ((x, y), (x, y + h)), ((x, y + h), (x + w, y + h)), ((x + w, y + h), (x + w, y))] {
                    parts.push(line(a, b, 1.25));
                }
            }
            parts
        }
        Icon::Power => vec![
            Part { form: Form::Arc { center: (7., 7.6), radius: 5.2, from: -0.96, to: 4.10, width: 1.45 }, ink: 1.0 },
            line((7., 1.), (7., 6.8), 1.5),
        ],
        Icon::More => [2.3, 7., 11.7].into_iter().map(|x| line((x, 7.), (x+0.05, 7.), 2.4)).collect(),
        Icon::Search => vec![
            Part { form: Form::Arc { center: (5.9, 5.9), radius: 4.55, from: 0.0, to: TAU, width: 1.45 }, ink: 1.0 },
            line((9.3, 9.3), (12.9, 12.9), 1.65),
        ],
        Icon::List => [3., 7., 11.]
            .into_iter()
            .flat_map(|y| [line((1.9, y), (1.95, y), 1.9), line((5., y), (12.9, y), 1.3)])
            .collect(),
        Icon::Browser => {
            let ring = Part { form: Form::Arc { center: (7.0,7.0), radius: 5.8, from: 0.0, to: TAU, width: 1.15 }, ink: 1.0 };
            let mut globe = vec![ring, line((1.5,7.0), (12.5,7.0), 1.05)];
            let point = |n: usize| {
                let a = TAU * n as f64 / 32.0;
                (7.0 + 2.6 * a.cos(), 7.0 + 5.7 * a.sin())
            };
            globe.extend((0..32).map(|i| line(point(i), point(i+1), 1.0)));
            globe
        }
        Icon::Question | Icon::Complete | Icon::Problem => {
            let mut shapes = vec![Part {
                form: Form::Arc { center: (7., 7.), radius: 5.85, from: 0., to: TAU, width: 1.22 },
                ink: 1.,
            }];
            if icon == Icon::Complete {
                shapes.push(line((4., 7.1), (6.15, 9.15), 1.35));
                shapes.push(line((6.15, 9.15), (10.15, 5.), 1.35));
            } else {
                shapes.push(line((7., 10.1), (7., 10.1), 1.55));
                if icon == Icon::Problem {
                    shapes.push(line((7., 4.), (7., 7.8), 1.45));
                } else {
                    shapes.push(Part {
                        form: Form::Arc { center: (7., 5.65), radius: 1.72, from: 3.39, to: 7.33, width: 1.34 },
                        ink: 1.,
                    });
                    shapes.push(line((7.85, 7.13), (7., 7.97), 1.34));
                }
            }
            shapes
        }
        Icon::Spinner(step) => {
            let (center, radius, width) = ((7.0, 7.0), 5.2, 1.8);
            let head = -TAU / 4.0 + TAU * f64::from(step % TURN) / f64::from(TURN);
            let ring = Part { form: Form::Arc { center, radius, from: 0.0, to: TAU, width }, ink: 0.28 };
            let arc = Part { form: Form::Arc { center, radius, from: head - 0.3 * TAU, to: head, width }, ink: 1.0 };
            vec![ring, arc]
        }
        Icon::Prompt => vec![line((3.0, 3.8), (6.6, 7.2), 1.6), line((6.6, 7.2), (3.0, 10.6), 1.6), line((8.0, 10.6), (11.4, 10.6), 1.6)],
        Icon::Agent => {
            // Four points six points out from the middle, each side between
            // two a curve drawn in toward it.
            let tips = [(7.0, 1.0), (13.0, 7.0), (7.0, 13.0), (1.0, 7.0)];
            let pull = |(x, y): (f64, f64)| (7.0 + (x - 7.0) * 0.12, 7.0 + (y - 7.0) * 0.12);
            let mut outline = Vec::new();
            for (i, &from) in tips.iter().enumerate() {
                let to = tips[(i + 1) % 4];
                let control = pull((from.0 + to.0 - 7.0, from.1 + to.1 - 7.0));
                for step in 0..8 {
                    let t = f64::from(step) / 8.0;
                    let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * (1.0 - t) * t, t * t);
                    outline.push((a * from.0 + b * control.0 + c * to.0, a * from.1 + b * control.1 + c * to.1));
                }
            }
            vec![Part { form: Form::Fill(outline), ink: 1.0 }]
        }
        Icon::PaneRight | Icon::PaneBelow => {
            // A frame with round corners, divided in its middle.
            let ((left, top), (right, bottom), radius, width) = ((1.5, 2.5), (12.5, 11.5), 2.2, 1.2);
            let arc = |center, from: f64| Part { form: Form::Arc { center, radius, from, to: from + TAU / 4.0, width }, ink: 1.0 };
            let mut frame = vec![
                line((left + radius, top), (right - radius, top), width),
                line((left + radius, bottom), (right - radius, bottom), width),
                line((left, top + radius), (left, bottom - radius), width),
                line((right, top + radius), (right, bottom - radius), width),
                arc((left + radius, top + radius), TAU / 2.0),
                arc((right - radius, top + radius), TAU * 3.0 / 4.0),
                arc((right - radius, bottom - radius), 0.0),
                arc((left + radius, bottom - radius), TAU / 4.0),
            ];
            frame.push(match icon {
                Icon::PaneRight => line((7.0, top), (7.0, bottom), width),
                _ => line((left, 7.0), (right, 7.0), width),
            });
            frame
        }
        Icon::NewHelper => vec![
            line((2.0, 2.0), (2.0, 8.0), 1.4),
            line((2.0, 8.0), (3.2, 9.2), 1.4),
            line((3.2, 9.2), (5.0, 9.2), 1.4),
            line((6.4, 9.2), (12.4, 9.2), 1.4),
            line((9.4, 6.2), (9.4, 12.2), 1.4),
            line((2.0, 2.0), (5.2, 2.0), 1.4),
        ],
        Icon::Detach => vec![
            line((2.0, 5.0), (2.0, 12.0), 1.3), line((2.0, 12.0), (9.0, 12.0), 1.3),
            line((5.0, 9.0), (11.8, 2.2), 1.4), line((6.5, 2.2), (11.8, 2.2), 1.4),
            line((11.8, 2.2), (11.8, 7.5), 1.4),
        ],
        Icon::Down => vec![line((3.0, 5.2), (7.0, 9.2), 1.5), line((7.0, 9.2), (11.0, 5.2), 1.5)],
        Icon::Left => vec![line((8.8, 3.0), (4.8, 7.0), 1.5), line((4.8, 7.0), (8.8, 11.0), 1.5)],
        Icon::Right => vec![line((5.2, 3.0), (9.2, 7.0), 1.5), line((9.2, 7.0), (5.2, 11.0), 1.5)],
        Icon::Close => vec![line((3.2, 3.2), (10.8, 10.8), 1.3), line((10.8, 3.2), (3.2, 10.8), 1.3)],
    };
    (size(icon), parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The coverage at a point of the icon's box, in points.
    fn at(icon: Icon, scale: f64, (x, y): (f64, f64)) -> u8 {
        let (width, _, data) = draw(icon, scale);
        data[(y * scale) as usize * width + (x * scale) as usize]
    }

    #[test]
    fn an_icon_fills_its_box_at_any_scale() {
        assert_eq!(draw(Icon::Plus, 2.0).0, 28);
        assert_eq!(draw(Icon::Plus, 2.0).1, 28);
        assert_eq!(draw(Icon::Agent, 1.0).0, 14);
        let (width, height, data) = draw(Icon::Prompt, 3.0);
        assert_eq!((width, height, data.len()), (42, 42, 1764));
    }

    #[test]
    fn a_stroke_covers_its_middle_and_nothing_far_from_it() {
        // The plus's bars cross at the middle of its box.
        assert_eq!(at(Icon::Plus, 2.0, (7.0, 7.0)), 255);
        assert_eq!(at(Icon::Plus, 2.0, (7.0, 3.0)), 255);
        assert_eq!(at(Icon::Plus, 2.0, (0.5, 0.5)), 0);
        assert_eq!(at(Icon::Plus, 2.0, (3.0, 3.0)), 0);
    }

    #[test]
    fn an_edge_is_smoothed_by_how_much_of_a_pixel_it_covers() {
        // The plus's upright bar is 1.6 points wide around x = 7: at 2
        // pixels to a point it covers pixels 12.4 to 15.6 across, so pixel
        // 12 is 60% covered, as is pixel 15.
        let (width, _, data) = draw(Icon::Plus, 2.0);
        let row = 6 * width;
        assert_eq!(data[row + 11], 0);
        assert!((150..=156).contains(&data[row + 12]), "{}", data[row + 12]);
        assert_eq!(data[row + 13], 255);
        assert!((150..=156).contains(&data[row + 15]), "{}", data[row + 15]);
        assert_eq!(data[row + 16], 0);
    }

    #[test]
    fn the_spinner_turns_its_arc_round_a_faint_ring() {
        let scale = 2.0;
        // At the first step the arc's head is at the top, and the arc lies
        // behind it, to the left; the ring's bottom is faint.
        let (top, bottom, left, right) = ((7.0, 1.8), (7.0, 12.2), (1.8, 7.0), (12.2, 7.0));
        let faint = at(Icon::Spinner(0), scale, bottom);
        assert!((40..=90).contains(&faint), "{faint}");
        assert_eq!(at(Icon::Spinner(0), scale, left), 255);
        assert_eq!(at(Icon::Spinner(0), scale, (7.0, 7.0)), 0);
        // Half a turn on, the arc is at the bottom, right of it.
        let half = TURN / 2;
        assert_eq!(at(Icon::Spinner(half), scale, bottom), 255);
        assert_eq!(at(Icon::Spinner(half), scale, right), 255);
        assert_eq!(at(Icon::Spinner(half), scale, top), faint);
        // Each step turns it: no two steps look the same.
        let steps: Vec<Vec<u8>> = (0..TURN).map(|step| draw(Icon::Spinner(step), scale).2).collect();
        for (i, a) in steps.iter().enumerate() {
            assert!(steps[i + 1..].iter().all(|b| a != b), "step {i} looks like a later one");
        }
        // A step past the turn is the step it comes round to.
        assert_eq!(draw(Icon::Spinner(TURN + 3), scale), draw(Icon::Spinner(3), scale));
    }

    #[test]
    fn the_prompt_is_a_chevron_and_a_line_after_it() {
        let prompt = |p| at(Icon::Prompt, 2.0, p);
        // The chevron's point and its arms' ends; nothing inside it.
        assert_eq!(prompt((6.0, 7.0)), 255);
        assert_eq!(prompt((3.5, 4.5)), 255);
        assert_eq!(prompt((3.5, 9.5)), 255);
        assert_eq!(prompt((3.5, 7.0)), 0);
        // The line, along the chevron's foot, and nothing above it.
        assert_eq!(prompt((9.5, 10.0)), 255);
        assert_eq!(prompt((9.5, 7.0)), 0);
    }

    #[test]
    fn the_agent_is_a_star_of_four_points() {
        let star = |p| at(Icon::Agent, 2.0, p);
        assert_eq!(star((7.0, 7.0)), 255);
        for point in [(7.0, 4.0), (10.0, 7.0), (7.0, 10.0), (4.0, 7.0)] {
            assert_eq!(star(point), 255, "{point:?}");
        }
        for between in [(3.0, 3.0), (11.0, 3.0), (11.0, 11.0), (3.0, 11.0)] {
            assert_eq!(star(between), 0, "{between:?}");
        }
    }

    #[test]
    fn the_close_button_is_a_cross() {
        let cross = |p| at(Icon::Close, 2.0, p);
        for on in [(7.0, 7.0), (4.0, 4.0), (10.0, 4.0), (4.0, 10.0), (10.0, 10.0)] {
            assert_eq!(cross(on), 255, "{on:?}");
        }
        for off in [(7.0, 3.5), (3.5, 7.0), (10.5, 7.0), (7.0, 10.5)] {
            assert_eq!(cross(off), 0, "{off:?}");
        }
    }

    #[test]
    fn a_pane_buttons_frame_is_divided_across_for_the_right_and_down_for_below() {
        let (right, below) = (|p| at(Icon::PaneRight, 2.0, p), |p| at(Icon::PaneBelow, 2.0, p));
        // Both frames: their edges, round at the corners, with nothing past them.
        for edge in [(7.0, 2.5), (7.0, 11.5), (1.5, 7.0), (12.5, 7.0)] {
            assert_eq!(right(edge), 255, "{edge:?}");
            assert_eq!(below(edge), 255, "{edge:?}");
        }
        // Where square corners would meet, round ones leave nothing.
        for corner in [(1.25, 2.25), (12.75, 11.75)] {
            assert_eq!(right(corner), 0, "{corner:?}");
            assert_eq!(below(corner), 0, "{corner:?}");
        }
        // One divided across, the other down.
        assert_eq!(right((7.0, 5.0)), 255);
        assert_eq!(right((4.0, 7.0)), 0);
        assert_eq!(below((4.0, 7.0)), 255);
        assert_eq!(below((7.0, 5.0)), 0);
    }

    #[test]
    fn an_icons_box_is_the_one_it_is_drawn_in() {
        for icon in [Icon::Plus, Icon::Spinner(0), Icon::Prompt, Icon::Agent, Icon::PaneRight, Icon::PaneBelow, Icon::Close] {
            let (width, height) = size(icon);
            assert_eq!(draw(icon, 2.0).0, (width * 2.0).ceil() as usize, "{icon:?}");
            assert_eq!(draw(icon, 2.0).1, (height * 2.0).ceil() as usize, "{icon:?}");
        }
    }

    #[test]
    fn a_turn_of_steps_takes_a_second_and_a_half() {
        let turn = STEP * u32::from(TURN);
        assert!(turn.abs_diff(Duration::from_millis(1500)) < Duration::from_millis(1), "{turn:?}");
    }
}
