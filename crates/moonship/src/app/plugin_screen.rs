//! A Plugin's screen of a project (ADR-0082), in the window's middle: Sweep
//! with an agent or its script, the steps of its run as a list of things to
//! do, and what it found by tone, each with its buttons. Moonship draws all
//! of it; the run is any program's words, capped and cleaned before.
use super::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{self, Kind as Face, State as Now},
    multiline, page,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::visible,
    theme::Theme,
};
use crate::plugins::panel::Tone;
use crate::plugins::progress::{Action, Finding, Progress, State};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View};
use std::fmt::Write as _;

const COLUMN: f64 = 760.;
const TOP: f64 = 16.;
const CAPTION: f64 = 28.;
const STEP: f64 = 26.;
const LINE: f64 = 18.;
const PAD: f64 = 14.;
const BUTTON: f64 = 26.;
const BETWEEN: f64 = 18.;
/// The most lines of a finding's detail.
const DETAIL_LINES: usize = 4;

/// Who sweeps: the Plugin's script, or an agent or profile by its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum By {
    Script,
    Agent(String),
}

/// What can be pressed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Sweep,
    With,
    /// The Plugin's own page, in the head.
    Page,
    Close,
    /// Button `n` of finding `at`.
    Act(usize, usize),
}

impl Spot {
    fn word(&self) -> String {
        match self {
            Spot::Sweep => "sweep".into(),
            Spot::With => "with".into(),
            Spot::Page => "page".into(),
            Spot::Close => "close".into(),
            Spot::Act(at, n) => format!("act {at}.{n}"),
        }
    }
}

/// What the window does after an event.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
    Sweep(By),
    /// The menu of who sweeps, under this.
    With(Rect),
    Act(Action),
}

struct Layout {
    head: page::HeadLaid,
    view: Rect,
    full: i32,
    captions: Vec<(String, Rect)>,
    note: Option<Rect>,
    steps: Vec<(usize, Rect)>,
    findings: Vec<(usize, Rect, Vec<String>)>,
    buttons: Vec<(Spot, Rect)>,
}

impl Layout {
    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        let head = self.head.spots.at(x as i32, y as i32).and_then(|part| match part {
            page::Part::Main => Some(Spot::Sweep),
            page::Part::MainArrow => Some(Spot::With),
            page::Part::Plain(0) => Some(Spot::Page),
            page::Part::Close => Some(Spot::Close),
            _ => None,
        });
        head.or_else(|| self.view.contains(x, y).then(|| self.buttons.iter().find(|(_, r)| r.contains(x, y)).map(|(spot, _)| spot.clone())).flatten())
    }
}

pub struct PluginScreen {
    /// The Plugin, the workspace it was opened over and that workspace's
    /// project, on the window's computer.
    pub plugin: String,
    pub name: String,
    pub workspace: String,
    pub root: String,
    pub sweep: Option<String>,
    pub script: Option<String>,
    /// The Plugin's own page: its label and path.
    pub page: Option<(String, String)>,
    pub by: By,
    /// The run as last read, and its stamp, for `plugin-run`.
    pub stamp: String,
    progress: Progress,
    /// What the window's own buttons take of its head.
    pub clear: (i32, i32),
    top: f64,
    hover: Option<Spot>,
    held: Option<Spot>,
    said: Option<String>,
    /// Which step what turns is at.
    pub step: std::cell::Cell<u8>,
}

impl PluginScreen {
    pub fn new(plugin: &crate::app::plugins::Plugin, workspace: String, root: String, by: By) -> Option<PluginScreen> {
        let screen = plugin.screen.as_ref()?;
        let by = match by {
            By::Agent(_) if screen.sweep.is_none() => By::Script,
            By::Script if screen.script.is_none() => By::Agent(String::new()),
            by => by,
        };
        Some(PluginScreen {
            plugin: plugin.id.clone(),
            name: screen.name.clone(),
            workspace,
            root,
            sweep: screen.sweep.clone(),
            script: screen.script.clone(),
            page: screen.page.clone(),
            by,
            stamp: String::new(),
            progress: Progress::default(),
            clear: (0, 0),
            top: 0.,
            hover: None,
            held: None,
            said: None,
            step: std::cell::Cell::new(0),
        })
    }

    /// Takes what `plugin-run` answered: whether that is news.
    pub fn take(&mut self, answer: &str) -> bool {
        if answer == "same" {
            return false;
        }
        let (stamp, text) = answer.split_once('\n').unwrap_or((answer, ""));
        self.stamp = stamp.to_owned();
        let progress = crate::plugins::progress::fold(text);
        let news = progress != self.progress;
        self.progress = progress;
        news
    }

    /// Says what came of a press, such as a Terminal that did not open.
    pub fn say(&mut self, words: String) {
        self.said = Some(words);
    }

    /// Whether something of it is at work, so that it is asked again soon.
    pub fn works(&self) -> bool {
        self.progress.began > 0 && !self.progress.ended
    }

    fn who(&self) -> String {
        match &self.by {
            By::Script => "Script".into(),
            By::Agent(agent) if agent.is_empty() => "Agent".into(),
            By::Agent(agent) => agent.clone(),
        }
    }

    fn state(&self) -> String {
        let p = &self.progress;
        if p.began == 0 {
            return "Not swept here yet".into();
        }
        let done = p.steps.iter().filter(|step| matches!(step.state, State::Done | State::Skipped | State::Failed)).count();
        let by = if p.by.is_empty() { String::new() } else { format!(" by {}", p.by) };
        if p.ended {
            format!("Swept{by} · {} found", p.findings.len())
        } else {
            format!("Sweeping{by} · {done} of {} steps", p.steps.len())
        }
    }

    fn with_head<T>(&self, with: impl FnOnce(&page::Head<'_>) -> T) -> T {
        let state = self.state();
        let bits = [page::Bit::new(&state)];
        let words = format!("Sweep with {}", self.who());
        let main = page::Main { arrow: true, arrow_tip: "Sweep with Another", ..page::Main::new(&words) };
        let plain: Vec<page::Button<'_>> = self.page.iter().map(|(label, _)| page::Button::words(label)).collect();
        with(&page::Head { name: &self.name, state: &bits, plain: &plain, main: Some(main), close: true, rule: true, clear: self.clear, ..page::Head::default() })
    }

    /// The findings in the order they are shown: what is wrong first.
    fn order(&self) -> Vec<usize> {
        let rank = |tone: Tone| match tone {
            Tone::Bad => 0,
            Tone::Warn => 1,
            Tone::Unknown => 2,
            Tone::Good => 3,
        };
        let mut order: Vec<usize> = (0..self.progress.findings.len()).collect();
        order.sort_by_key(|at| rank(self.progress.findings[*at].tone));
        order
    }

    fn lay_out(&self, room: Rect, scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let head = self.with_head(|h| page::head_at(Rect { height: px(page::HEAD), ..room }, h, scale));
        let top = head.rect.y + head.rect.height;
        let view = Rect { y: top, height: (room.y + room.height - top).max(0), ..room };
        let column = (view.width - px(48.)).min(px(COLUMN)).max(0);
        let cx = view.x + (view.width - column) / 2;
        let from = view.y - px(self.top);
        let mut y = from + px(TOP);
        let mut laid = Layout { head, view, full: 0, captions: Vec::new(), note: None, steps: Vec::new(), findings: Vec::new(), buttons: Vec::new() };
        if self.progress.began == 0 || self.said.is_some() {
            laid.note = Some(Rect { x: cx, y, width: column, height: px(LINE) * 2 });
            y += px(LINE) * 2 + px(BETWEEN);
        }
        if !self.progress.steps.is_empty() {
            laid.captions.push(("Steps".into(), Rect { x: cx, y, width: column, height: px(CAPTION) }));
            y += px(CAPTION);
            for at in 0..self.progress.steps.len() {
                laid.steps.push((at, Rect { x: cx, y, width: column, height: px(STEP) }));
                y += px(STEP);
            }
            y += px(BETWEEN);
        }
        if !self.progress.findings.is_empty() {
            laid.captions.push((format!("Found · {}", self.progress.findings.len()), Rect { x: cx, y, width: column, height: px(CAPTION) }));
            y += px(CAPTION);
            let room = column - 2 * px(PAD) - px(16.);
            for at in self.order() {
                let finding = &self.progress.findings[at];
                let detail = lines(&finding.detail, room, scale);
                let evidence = if finding.evidence.is_empty() { 0 } else { px(LINE) };
                let buttons = if finding.actions.is_empty() { 0 } else { px(BUTTON) + px(8.) };
                let height = px(PAD) + px(LINE) + evidence + px(LINE) * detail.len() as i32 + buttons + px(PAD);
                let r = Rect { x: cx, y, width: column, height };
                let mut bx = cx + px(PAD) + px(16.);
                let by = y + height - px(PAD) - px(BUTTON);
                for (n, action) in finding.actions.iter().enumerate() {
                    let w = look::button_wide(&action.label, false, scale);
                    laid.buttons.push((Spot::Act(at, n), Rect { x: bx, y: by, width: w, height: px(BUTTON) }));
                    bx += w + px(6.);
                }
                laid.findings.push((at, r, detail));
                y += height + px(8.);
            }
        }
        laid.full = y - from + px(BETWEEN);
        laid
    }

    pub fn input(&mut self, view: View, event: &Event, room: Rect, scale: f64) -> Outcome {
        let layout = self.lay_out(room, scale);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) && key.code == 0x35 && !key.repeat => Outcome::Close,
            Event::Scroll(scroll) if layout.view.contains(scroll.x, scroll.y) => {
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * STEP * 3. };
                let most = f64::from((layout.full - layout.view.height).max(0)) / scale;
                self.top = (self.top - by).clamp(0., most);
                Outcome::Stay
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                Outcome::Stay
            }
            Event::Mouse(mouse) => {
                let spot = layout.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(if spot.is_some() { Pointer::Link } else { Pointer::Arrow });
                        if spot != self.hover {
                            view.request_frame();
                        }
                        self.hover = spot;
                        Outcome::Stay
                    }
                    MouseKind::Down if mouse.button == 0 => {
                        self.held = spot;
                        Outcome::Stay
                    }
                    MouseKind::Up if mouse.button == 0 => match self.held.take().filter(|held| Some(held) == spot.as_ref()) {
                        Some(held) => self.press(held, &layout),
                        None => Outcome::Stay,
                    },
                    _ => Outcome::Stay,
                }
            }
            _ => Outcome::Stay,
        }
    }

    fn press(&mut self, spot: Spot, layout: &Layout) -> Outcome {
        self.said = None;
        match spot {
            Spot::Close => Outcome::Close,
            Spot::Sweep => Outcome::Sweep(self.by.clone()),
            Spot::With => Outcome::With(layout.head.spots.rect(page::Part::Main).unwrap_or_default()),
            Spot::Page => self.page.clone().map_or(Outcome::Stay, |(label, path)| Outcome::Act(Action { label, does: crate::plugins::progress::Does::Page(path) })),
            Spot::Act(at, n) => self.progress.findings.get(at).and_then(|finding| finding.actions.get(n)).map_or(Outcome::Stay, |action| Outcome::Act(action.clone())),
        }
    }

    pub fn draw(&self, room: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let layout = self.lay_out(room, scale);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        p.fill(room, 0., tint(theme.plane(0), 255));
        let lit = |spot: Spot, part: page::Part| (self.hover.as_ref() == Some(&spot)).then_some(part);
        let hover = lit(Spot::Sweep, page::Part::Main).or_else(|| lit(Spot::With, page::Part::MainArrow)).or_else(|| lit(Spot::Close, page::Part::Close)).or_else(|| lit(Spot::Page, page::Part::Plain(0)));
        self.with_head(|h| page::head(&mut p, &layout.head, h, page::Lit { hover, ..page::Lit::default() }, theme, &mut |_, _, _| {}));
        p.marks.push(Mark::Clip(Some(layout.view)));
        if let Some(r) = layout.note {
            let words = self.said.clone().unwrap_or_else(|| format!("Sweep looks at this computer and this project, and changes nothing. {} runs it; its steps and what it finds show here as they come.", self.who()));
            for (n, line) in lines(&words, r.width, scale).iter().take(2).enumerate() {
                p.text(Rect { y: r.y + p.px(LINE) * n as i32, height: p.px(LINE), ..r }, line, Style::Message, Align::Start, if self.said.is_some() { c.status[4] } else { c.secondary });
            }
        }
        for (words, r) in &layout.captions {
            p.text(*r, words, Style::Section, Align::Start, c.label);
        }
        for (at, r) in &layout.steps {
            let step = &self.progress.steps[*at];
            let (icon, ink) = match step.state {
                State::Waiting => (Icon::Unchecked, c.tertiary),
                State::Running => (Icon::Spinner(self.step.get()), c.label),
                State::Done => (Icon::Check, c.status[3]),
                State::Failed => (Icon::Failed, c.status[4]),
                State::Skipped => (Icon::Dashed, c.tertiary),
            };
            p.sized(Rect { x: r.x, width: p.px(16.), ..*r }, icon, 14., ink);
            let x = r.x + p.px(26.);
            let label = visible(&step.label);
            let ink = if step.state == State::Running { c.label } else { c.secondary };
            p.text(Rect { x, width: r.width - p.px(26.), ..*r }, &page::cut(Style::Message, &label, r.width - p.px(26.), scale), Style::Message, Align::Start, ink);
            let after = (Style::Message.wide(&label) * scale).ceil() as i32 + p.px(12.);
            if !step.detail.is_empty() && after < r.width - p.px(60.) {
                let rest = r.width - p.px(26.) - after;
                p.text(Rect { x: x + after, width: rest, ..*r }, &page::cut(Style::Note, &visible(&step.detail), rest, scale), Style::Note, Align::Start, c.tertiary);
            }
        }
        for (at, r, detail) in &layout.findings {
            let finding = &self.progress.findings[*at];
            look::group(&mut p, *r, theme);
            let ink = tone_ink(finding, theme);
            let dot = p.px(8.);
            let x = r.x + p.px(PAD);
            let mut y = r.y + p.px(PAD);
            p.fill(Rect { x, y: y + (p.px(LINE) - dot) / 2, width: dot, height: dot }, 4., tint(ink, 255));
            let x = x + p.px(16.);
            let width = r.width - 2 * p.px(PAD) - p.px(16.);
            p.text(Rect { x, y, width, height: p.px(LINE) }, &page::cut(Style::Quiet, &visible(&finding.title), width, scale), Style::Quiet, Align::Start, c.label);
            y += p.px(LINE);
            if !finding.evidence.is_empty() {
                p.text(Rect { x, y, width, height: p.px(LINE) }, &page::cut(Style::Diff, &visible(&finding.evidence), width, scale), Style::Diff, Align::Start, c.tertiary);
                y += p.px(LINE);
            }
            for line in detail {
                p.text(Rect { x, y, width, height: p.px(LINE) }, line, Style::Message, Align::Start, c.secondary);
                y += p.px(LINE);
            }
        }
        for (spot, r) in &layout.buttons {
            let Spot::Act(at, n) = spot else { continue };
            let Some(action) = self.progress.findings.get(*at).and_then(|finding| finding.actions.get(*n)) else { continue };
            let state = Now { hover: self.hover.as_ref() == Some(spot), pressed: self.held.as_ref() == Some(spot), ..Now::REST };
            look::button(&mut p, *r, &action.label, None, Face::Plain, state, theme);
        }
        p.marks.push(Mark::Clip(None));
    }

    pub fn describe(&self, room: Rect, scale: f64) -> String {
        let layout = self.lay_out(room, scale);
        let mut out = format!("plugin-screen {} {} {}\n", self.plugin, layout.view, self.state());
        if let Some(said) = &self.said {
            let _ = writeln!(out, "plugin-screen-says {said}");
        }
        for (at, _) in &layout.steps {
            let step = &self.progress.steps[*at];
            let _ = writeln!(out, "plugin-step {} {} {} | {}", step.id, step.state.word(), step.label, step.detail);
        }
        for (at, _, _) in &layout.findings {
            let finding = &self.progress.findings[*at];
            let _ = writeln!(out, "plugin-finding {at} {} {:?} {} | {}", finding.id, finding.tone, finding.title, finding.evidence);
        }
        for (part, spot) in [(page::Part::Main, Spot::Sweep), (page::Part::MainArrow, Spot::With), (page::Part::Plain(0), Spot::Page), (page::Part::Close, Spot::Close)] {
            if let Some(r) = layout.head.spots.rect(part) {
                let words = match spot {
                    Spot::Sweep => format!("Sweep with {}", self.who()),
                    Spot::Page => self.page.as_ref().map(|(label, _)| label.clone()).unwrap_or_default(),
                    _ => String::new(),
                };
                let _ = writeln!(out, "button plugin-screen-{} {r} | {words}", spot.word());
            }
        }
        for (spot, r) in &layout.buttons {
            let Spot::Act(at, n) = spot else { continue };
            let label = self.progress.findings.get(*at).and_then(|finding| finding.actions.get(*n)).map_or("", |action| action.label.as_str());
            let _ = writeln!(out, "button plugin-screen-{} {r} | {label}", spot.word());
        }
        out
    }
}

fn tone_ink(finding: &Finding, theme: &Theme) -> super::theme::Rgb {
    let c = &theme.chrome;
    match finding.tone {
        Tone::Good => c.status[3],
        Tone::Bad => c.status[4],
        Tone::Warn => c.status[2],
        Tone::Unknown => c.tertiary,
    }
}

/// Words in at most `DETAIL_LINES` lines no wider than `room`.
fn lines(words: &str, room: i32, scale: f64) -> Vec<String> {
    if words.is_empty() {
        return Vec::new();
    }
    let broken = multiline::wrap(words, f64::from(room.max(1)), |text| Style::Message.wide(text) * scale);
    let mut lines: Vec<String> = broken.into_iter().map(|line| words[line].trim().to_owned()).collect();
    if lines.len() > DETAIL_LINES {
        let rest = lines.split_off(DETAIL_LINES - 1).join(" ");
        lines.push(page::cut(Style::Message, &rest, room, scale));
    }
    lines
}
