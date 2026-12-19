use super::*;
use crate::app::multiline;
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    reading::{self, Line},
    renderer::{Align,Mark},
    search::fold,
    text_field,
    theme::Rgb,
};
use std::fmt::Write;

mod position;
pub(super) use position::Position;

/// What is written in the field that looks through a conversation.
pub(super) const FIND: Style = Style::Message;

#[cfg(test)]
mod tests;

pub(super) struct Scene {
    pub marks: Vec<Mark<'static>>,
    pub field: Option<Rect>,
    pub query: Option<Rect>,
    pub cursor: Option<Rect>,
    pub feed: Rect,
    pub hits: Vec<(Action, Rect)>,
    pub offset: f64,
    pub limit: f64,
    pub matches: usize,
}
impl Scene {
    pub fn hit(&self, x: f64, y: f64) -> Option<Action> {
        self.hits.iter().rev().find(|(_, r)| r.contains(x, y)).map(|(a, _)| *a)
    }
    pub fn describe(&self, t: &Thread, out: &mut String) {
        let id = t.terminal;
        for (action, r) in &self.hits {
            let name = match action {
                Action::Terminal => "terminal",
                Action::Show => "show",
                Action::Send => "send",
                Action::Mode => "mode",
                Action::Latest => "latest",
                Action::Refresh => "refresh",
                Action::Review => "review",
                Action::Keep => "keep",
                Action::Accept => "accept",
                Action::Find => "find",
                Action::Next => "next",
                Action::Back => "back",
                Action::CloseSearch => "close-search",
                Action::Copy(_) => "copy",
                Action::Stop(_) => "stop",
                Action::Cancel(_) => "cancel",
                Action::Resume(_) => "resume",
            };
            let _ = writeln!(out, "chat {id}.{name} {r}");
        }
        if t.console {
            return;
        }
        if let Some(r) = self.field {
            if !t.editor.field.value.is_empty() {
                let _ = writeln!(out, "chat {id}.draft {r} {}", t.editor.field.value.len());
            }
            let mode = if t.waiting().is_some() {
                "reply"
            } else if t.edits {
                "edit"
            } else {
                "ask"
            };
            let _ = writeln!(out, "chat {id}.{mode} {r}");
        }
        if let Some(r) = self.query {
            let _ = writeln!(out, "chat {id}.matches.{} {r}", self.matches);
        }
        if let Some(turn) = t.turns.last() {
            let _ = writeln!(out, "chat {id}.{}.{} {}", turn.state.word(), turn.number, self.feed);
        }
    }
}

struct Row {
    y: i32,
    h: i32,
    i: usize,
    body: Content,
}
enum Content {
    Question { w: i32, lines: Vec<Line> },
    Heading,
    Answer(Line),
}
#[derive(Default)]
pub(super) struct Transcript {
    width: i32,
    scale: f64,
    rows: Vec<Row>,
    height: i32,
    query: String,
    matches: Vec<usize>,
}
impl Transcript {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    fn layout(&mut self, t: &Thread, width: i32, scale: f64) {
        let px = |v: f64| (v * scale).round() as i32;
        if self.width != width || self.scale != scale {
            self.reset();
            self.width = width;
            self.scale = scale;
            let mut y = px(12.);
            for (i, turn) in t.turns.iter().enumerate() {
                let room = (width - px(28.) - (width / 10)).max(px(30.));
                let lines = reading::layout(&turn.question.text, room as f64 / scale, false);
                let w = lines.iter().map(|l| px(l.width())).max().unwrap_or(0).min(room) + px(27.);
                let h = px(16.) + px(22.) * lines.len() as i32;
                self.rows.push(Row {
                    y,
                    h,
                    i,
                    body: Content::Question { w, lines },
                });
                y += h + px(12.);
                self.rows.push(Row {
                    y,
                    h: px(31.),
                    i,
                    body: Content::Heading,
                });
                y += px(34.);
                if !turn.answer.is_empty() {
                    for line in reading::layout(&turn.answer, width as f64 / scale, true) {
                        let h = px(line.kind.height());
                        self.rows.push(Row {
                            y,
                            h,
                            i,
                            body: Content::Answer(line),
                        });
                        y += h;
                    }
                }
                y += px(26.);
            }
            self.height = y;
        }
        let query = t.search.as_ref().map(|q| fold(q.value.trim())).unwrap_or_default();
        if query != self.query {
            self.matches.clear();
            if !query.is_empty() {
                for (i, row) in self.rows.iter().enumerate() {
                    let matched = match &row.body {
                        Content::Question { .. } => fold(&t.turns[row.i].question.text).contains(&query),
                        Content::Answer(l) => fold(&l.text).contains(&query),
                        Content::Heading => false,
                    };
                    if matched {
                        self.matches.push(i);
                    }
                }
            }
            self.query = query;
        }
    }
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width: width.max(0),
        height: height.max(0),
    }
}

struct Canvas<'a> {
    t: &'a Thread,
    p: Paint<'a, 'static>,
    theme: &'a Theme,
    hits: Vec<(Action, Rect)>,
}
impl Canvas<'_> {
    fn button(&mut self, a: Action, r: Rect, s: &str, ink: Rgb) {
        if r.width <= 0 {
            return;
        }
        self.hits.push((a, r));
        if self.t.hover == Some(a) {
            self.p.fill(r, 5., self.theme.chrome.tile);
        }
        self.p.text(r, s, Style::Title, Align::Center, ink);
    }
    fn icon(&mut self, a: Action, r: Rect, icon: Icon) {
        self.button(a, r, "", self.theme.chrome.label);
        self.p.icon(
            r,
            icon,
            if self.t.hover == Some(a) {
                self.theme.chrome.label
            } else {
                self.theme.chrome.secondary
            },
        );
    }
    fn heading(&mut self, r: Rect, i: usize) {
        let turn = &self.t.turns[i];
        let q = &turn.question;
        let c = &self.theme.chrome;
        let scale = self.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        // An answer tells by itself that there is one.
        let (status, color) = match turn.state {
            State::Running => ("Working…", 1),
            State::Answered | State::Clarified => ("", 0),
            State::Failed => ("Failed", 4),
            State::Cancelled => ("Stopped", 0),
            State::Queued => ("Queued", 1),
            State::NeedsInput => ("Waits for your answer", 2),
            State::Paused => ("Paused", 2),
            State::Stopping => ("Stopping…", 2),
        };
        let mut end = r.x + r.width;
        if !turn.answer.is_empty() {
            end -= px(28.);
            self.icon(
                Action::Copy(i),
                Rect {
                    x: end,
                    width: px(28.),
                    ..r
                },
                if self.t.copied == Some(i) {
                    Icon::Complete
                } else {
                    Icon::Copy
                },
            );
        }
        if turn.open() && turn.state != State::Stopping && self.t.send.is_none() {
            let queued = matches!(turn.state, State::Queued | State::Paused);
            let a = if queued { Action::Cancel(i) } else { Action::Stop(i) };
            end -= px(67.);
            let title = if queued {
                "Remove"
            } else if turn.state == State::NeedsInput {
                "Dismiss"
            } else {
                "Stop"
            };
            self.button(
                a,
                Rect {
                    x: end,
                    width: px(67.),
                    ..r
                },
                title,
                c.secondary,
            );
            if turn.state == State::Paused
                && self.t.waiting().is_none()
                && self.t.turns.iter().position(|t| t.state == State::Paused) == Some(i)
            {
                end -= px(66.);
                self.button(
                    Action::Resume(i),
                    Rect {
                        x: end,
                        width: px(66.),
                        ..r
                    },
                    "Resume",
                    c.label,
                );
            }
        }
        self.p.icon(Rect { width: px(18.), ..r }, Icon::Agent, c.status[color]);
        let x = r.x + px(24.);
        let name = crate::agents::Agent::named(&q.agent).map_or(q.agent.as_str(), |a| a.title());
        let w = (px(multiline::width(name) * 1.2) + px(6.)).min((end - x).max(0) / 2);
        self.p
            .text(Rect { x, width: w, ..r }, name, Style::Title, Align::Start, c.label);
        let label = match (status, q.task && end - x - w > px(210.)) {
            ("", true) => "Edits allowed".into(),
            (_, true) => format!("{status}  ·  Edits allowed"),
            (_, false) => status.into(),
        };
        self.p.text(
            Rect {
                x: x + w,
                width: end - x - w,
                ..r
            },
            &label,
            Style::Message,
            Align::Start,
            if matches!(color, 2 | 4) {
                c.status[color]
            } else {
                c.secondary
            },
        );
    }
    fn transcript(&mut self, feed: Rect, transcript: &Transcript, top: i32) {
        let scale = self.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let c = &self.theme.chrome;
        self.p.marks.push(Mark::Clip(Some(feed)));
        let first = transcript.rows.partition_point(|r| r.y + r.h <= top);
        let last = transcript.rows.partition_point(|r| r.y < top + feed.height);
        for (n, row) in transcript.rows[first..last].iter().enumerate() {
            let r = rect(feed.x, feed.y + row.y - top, feed.width, row.h);
            let highlight = transcript.matches.binary_search(&(first + n)).ok();
            if let Some(i) = highlight {
                let (under, round) = match &row.body {
                    Content::Question { w, .. } => (rect(r.x + r.width - w, r.y, *w, r.height), 14.),
                    _ => (r, 5.),
                };
                self.p.fill(
                    under,
                    round,
                    tint(
                        c.status[2],
                        if i == self.t.match_index % transcript.matches.len() {
                            72
                        } else {
                            30
                        },
                    ),
                );
            }
            match &row.body {
                Content::Question { w, lines } => {
                    let block = rect(r.x + r.width - w, r.y, *w, r.height);
                    self.p.fill(block, 14., tint(c.label, 17));
                    let leading = (feed.y - r.y - px(8.)).max(0) / px(22.).max(1);
                    for (idx, l) in lines.iter().enumerate().skip(leading as usize) {
                        let y = r.y + px(8.) + idx as i32 * px(22.);
                        if y >= feed.y + feed.height {
                            break;
                        }
                        l.paint(
                            &mut self.p,
                            rect(block.x + px(13.), y, *w - px(23.), px(22.)),
                            self.theme,
                        );
                    }
                }
                Content::Heading => self.heading(r, row.i),
                Content::Answer(line) => line.paint(&mut self.p, r, self.theme),
            }
        }
        self.p.marks.push(Mark::Clip(None));
    }
    fn composer(&mut self, r: Rect, focused: bool, scene: &mut Scene) {
        let c = &self.theme.chrome;
        let scale = self.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let t = self.t;
        let waiting = t.waiting();
        let ready = t.can_send();
        let sending = t.send.is_some();
        let active = focused && t.search.is_none() && t.confirm.is_none() && !sending;
        self.p.fill(
            r,
            13.,
            if active {
                tint(c.status[1], 134)
            } else {
                tint(c.secondary, 70)
            },
        );
        self.p.fill(self.p.inset(r, 1., 1.), 12., tint(c.window, 255));
        let field = rect(r.x + px(2.), r.y + px(1.), r.width - px(4.), r.height - px(37.));
        let hint = if waiting.is_some() {
            "Answer the question…"
        } else if t.edits {
            "Describe your changes…"
        } else {
            "Ask a follow-up…"
        };
        let caret = t.editor.draw_focused(&mut self.p, field, self.theme, hint, active);
        if active {
            scene.cursor = Some(caret);
        }
        scene.field = Some(field);
        let strip = rect(r.x + px(7.), r.y + r.height - px(35.), r.width - px(14.), px(28.));
        let send = rect(strip.x + strip.width - px(28.), strip.y, px(28.), strip.height);
        self.p.fill(send, 14., tint(c.label, if ready { 255 } else { 47 }));
        // The mark the chat's own Send button has.
        self.button(Action::Send, send, if sending { "…" } else { "" }, if ready { self.theme.background } else { c.secondary });
        if !sending {
            self.p.sized(send, Icon::Send, 14., if ready { self.theme.background } else { c.secondary });
        }
        let tight = r.width < px(315.);
        let button = rect(strip.x, strip.y, px(30.), strip.height);
        self.icon(Action::Terminal, button, Icon::Prompt);
        let x = button.x + button.width + px(3.);
        let task = waiting.map_or(t.edits, |w| w.question.task);
        let jump = scene.limit - scene.offset > px(42.) as f64;
        let label = match (waiting.is_some(), task, tight) {
            (true, true, false) => "Reply · Edits allowed",
            (true, false, false) => "Reply · Ask",
            (true, true, true) if jump && r.width < px(260.) => "Edits",
            (true, true, true) => "Reply · Edits",
            (true, false, true) => "Reply",
            (false, true, false) => "Edits allowed  ⌄",
            (false, true, true) => "Edit  ⌄",
            _ => "Ask  ⌄",
        };
        let mode = rect(
            x,
            button.y,
            (px(18.) + px(multiline::width(label) * 1.12)).min(send.x - x - px(6.)),
            button.height,
        );
        let ink = if task { c.status[2] } else { c.label };
        if waiting.is_none() && !sending {
            self.button(Action::Mode, mode, label, ink);
        } else {
            self.p.text(mode, label, Style::Title, Align::Center, ink);
        }
        let mut x = mode.x + mode.width + px(5.);
        let search = rect(send.x - px(38.), strip.y, px(30.), strip.height);
        // Leave the last line readable, including while the user edits
        // a draft. The jump shares the strip with the mode and search.
        if jump {
            let available = search.x - x - px(3.);
            if available >= px(28.) {
                let (width, label) = if available >= px(85.) {
                    (px(85.), "↓  Latest")
                } else {
                    (px(28.), "↓")
                };
                let jump = rect(x, strip.y, width, strip.height);
                self.p.fill(jump, 7., tint(c.label, 16));
                self.button(Action::Latest, jump, label, c.label);
                x += width + px(5.);
            }
        }
        if search.x >= x && t.search.is_none() {
            self.icon(Action::Find, search, Icon::Search);
        }
        if let Some(b) = t.base()
            && search.x - x > px(60.)
        {
            let model = if b.question.model.is_empty() {
                crate::agents::Agent::named(&b.question.agent).map_or(&*b.question.agent, |agent| agent.title())
            } else {
                &*b.question.model
            };
            self.p.text(
                rect(x, strip.y, search.x - x - px(4.), strip.height),
                &text_field::visible(model),
                Style::Message,
                Align::End,
                c.secondary,
            );
        }
    }
    fn notice(&mut self, r: Rect) {
        let t = self.t;
        let c = &self.theme.chrome;
        let scale = self.p.scale;
        let px = |n: f64| (n * scale).round() as i32;
        self.p.fill(r, 7., tint(c.status[2], 18));
        let (title, a, caption) = if let Some((_, state)) = &t.confirm {
            let keep = Rect {
                x: r.x + r.width - px(125.),
                width: px(54.),
                ..r
            };
            self.button(Action::Keep, keep, "Keep", c.label);
            match state {
                State::Paused | State::Queued => ("Remove this queued message?", Action::Accept, "Remove"),
                State::NeedsInput => ("Dismiss this question?", Action::Accept, "Dismiss"),
                _ => ("Stop this turn?", Action::Accept, "Stop"),
            }
        } else if t.retry {
            (
                t.warning.unwrap_or("Check the latest message."),
                Action::Refresh,
                "Refresh",
            )
        } else if t.stale() {
            ("New message. Use this draft here?", Action::Review, "Use draft")
        } else {
            (t.warning.unwrap_or(""), Action::Keep, "OK")
        };
        let w = px(if t.confirm.is_some() { 66. } else { 80. });
        let end = if t.confirm.is_some() { px(130.) } else { w };
        self.p.text(
            rect(r.x + px(8.), r.y, r.width - end - px(12.), r.height),
            title,
            Style::Message,
            Align::Start,
            c.label,
        );
        self.button(
            a,
            Rect {
                x: r.x + r.width - w,
                width: w,
                ..r
            },
            caption,
            c.label,
        );
    }
}
impl Thread {
    pub(super) fn scroll_to(&mut self, top: f64, limit: f64) {
        self.reading = if top < limit {
            self.transcript.borrow().position(self, top.max(0.))
        } else {
            None
        };
    }

    pub fn scene(&self, shown: &Shown, scale: f64, theme: &Theme, focused: bool) -> Scene {
        let px = |v: f64| (v * scale).round() as i32;
        let part = shown.part;
        let y = shown.header.y + shown.header.height;
        let area = rect(
            part.x + px(1.),
            y,
            part.width - px(2.),
            part.y + part.height - y - px(1.),
        );
        let mut scene = Scene {
            marks: vec![],
            cursor: None,
            field: None,
            query: None,
            feed: area,
            hits: vec![],
            offset: 0.,
            limit: 0.,
            matches: 0,
        };
        let mut marks = Vec::new();
        let mut canvas = Canvas {
            t: self,
            p: Paint {
                marks: &mut marks,
                scale,
            },
            theme,
            hits: vec![],
        };
        let c = &theme.chrome;
        let pad = if area.width < px(390.) { px(8.) } else { px(17.) };
        let w = (area.width - 2 * pad).clamp(1, px(820.));
        let x = area.x + (area.width - w) / 2;
        let bottom = area.y + area.height;
        if self.console {
            if part.width < px(235.) || part.height < px(185.) {
                return scene;
            }
            let show = rect(
                area.x + px(8.),
                bottom - px(37.),
                px(68.).min(area.width - px(18.)),
                px(28.),
            );
            canvas.p.fill(show, 7., tint(c.window, 255));
            canvas.button(Action::Show, show, "Chat", c.label);
        } else {
            canvas.p.fill(area, 0., tint(theme.background, 255));
            let limit = (area.height / 3).clamp(px(70.), px(166.));
            let more = if self.editor.field.value.is_empty() {
                0
            } else {
                self.editor.rows(w, scale).saturating_sub(1).min(4) as i32
            };
            let h = (px(84.) + more * px(21.)).min(limit);
            let composer = rect(x, bottom - h - px(12.), w, h);
            let mut end = composer.y - px(7.);
            if self.stale() || self.warning.is_some() || self.confirm.is_some() {
                end -= px(36.);
                canvas.notice(rect(x, end + px(4.), w, px(32.)));
            }
            let start = area.y + if self.search.is_some() { px(42.) } else { 0 };
            let feed = rect(x, start, w, end - start);
            scene.feed = feed;
            let mut lines = self.transcript.borrow_mut();
            lines.layout(self, w, scale);
            scene.matches = lines.matches.len();
            let max = (lines.height - feed.height).max(0);
            let matched = (!lines.matches.is_empty())
                .then(|| lines.rows[lines.matches[self.match_index % lines.matches.len()]].y);
            let top = self
                .reading
                .as_ref()
                .map(|position| lines.offset(self, position))
                .unwrap_or_else(|| matched.map_or(max, |at| at - feed.height / 3) as f64)
                .clamp(0., max as f64);
            scene.offset = top;
            scene.limit = max as f64;
            if self.turns.is_empty() {
                canvas.p.text(
                    feed,
                    if self.retry {
                        "Conversation unavailable"
                    } else {
                        "Loading conversation…"
                    },
                    Style::Entry,
                    Align::Center,
                    c.secondary,
                );
            } else if feed.height > 0 {
                canvas.transcript(feed, &lines, top as i32);
            }
            if max > 0 && feed.height > px(40.) {
                let thumb = (i64::from(feed.height).pow(2) / i64::from(lines.height)) as i32;
                let height = thumb.max(px(20.));
                let y = feed.y + ((feed.height - height) as f64 * top / max as f64) as i32;
                canvas.p.fill(
                    rect(area.x + area.width - px(5.), y, px(3.), height),
                    2.,
                    tint(c.label, 52),
                );
            }
            if let Some(search) = &self.search {
                let mut r = rect(x, area.y + px(6.), w, px(31.));
                canvas.p.fill(r, 8., tint(c.window, 255));
                let glass = Rect { width: px(32.), ..r };
                canvas.p.sized(glass, Icon::Search, 14., c.secondary);
                r = Rect { x: r.x + glass.width, width: r.width - glass.width, ..r };
                // The marks every find bar of the window draws.
                for (a, icon) in [(Action::CloseSearch, Icon::Close), (Action::Next, Icon::Down), (Action::Back, Icon::Up)] {
                    r.width -= px(29.);
                    canvas.icon(
                        a,
                        Rect {
                            x: r.x + r.width,
                            width: px(29.),
                            ..r
                        },
                        icon,
                    );
                }
                let n = scene.matches;
                let count = if n == 0 {
                    "0".to_owned()
                } else {
                    format!("{} / {n}", self.match_index % n + 1)
                };
                r.width -= px(66.);
                canvas.p.text(
                    Rect {
                        x: r.x + r.width,
                        width: px(66.),
                        ..r
                    },
                    &count,
                    Style::Message,
                    Align::Center,
                    c.secondary,
                );
                scene.query = Some(r);
                scene.cursor = search.paint_in(FIND, &mut canvas.p, theme, r, focused, "Find in this conversation");
            }
            canvas.composer(composer, focused, &mut scene);
        }
        scene.hits = canvas.hits;
        scene.marks = marks;
        scene
    }
}
