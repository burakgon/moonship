//! The line over a Terminal whose agent asks for what its own program does
//! not show: a key, on a card of the conversation, or what the person does
//! elsewhere, with its page and Done. Its button shows the chat, which has
//! both.
use super::*;
use crate::app::card::{Paint, tint};
use crate::app::icons::Icon;
use crate::app::page::{self, Lit, Notice, NoticeLaid};

/// As in the menu of a tab.
const SHOW: &str = "Show as Chat";

/// The Terminal over whose line the pointer is, and whether on its button;
/// and the one whose button a press began on.
#[derive(Default)]
pub(super) struct AskedLines {
    over: Option<(u32, bool)>,
    pressed: Option<u32>,
}

/// One as it is drawn.
struct Laid {
    id: u32,
    line: Rect,
    words: String,
    icon: Icon,
    notice: NoticeLaid,
}

impl Laid {
    fn notice(&self) -> Notice<'_> {
        Notice { icon: Some(self.icon), words: &self.words, buttons: &[SHOW], ..Notice::default() }
    }

    fn button(&self) -> Rect {
        self.notice.spots.rect(page::Part::NoticeButton(0)).unwrap_or_default()
    }
}

impl Viewer {
    /// The Terminals in front whose agents ask so and that could show it as
    /// a chat, with what each asks.
    fn asked_beside(&self) -> impl Iterator<Item = (crate::app::sidebar::Shown, String)> {
        let bar = self.bar.as_ref();
        bar.into_iter().flat_map(move |bar| {
            let asks = move |shown: &crate::app::sidebar::Shown| Some((*shown, bar.asks_beside(shown.id)?));
            bar.panes().iter().filter_map(asks).filter(move |(shown, _)| self.talks.forms(&self.connection, bar, shown.id) == Some(false))
        })
    }

    /// The lines, where there is room for them.
    fn asked_lines(&self) -> Vec<Laid> {
        let laid = |(shown, words): (crate::app::sidebar::Shown, String)| {
            let elsewhere = self.bar.as_ref().and_then(|bar| bar.terminal_facts(shown.id)).is_some_and(|facts| facts.elsewhere);
            let mut laid = Laid { id: shown.id, line: shown.notice, words, icon: if elsewhere { Icon::User } else { Icon::Lock }, notice: NoticeLaid::default() };
            laid.notice = page::notice_at(laid.line, &laid.notice(), self.glyphs.scale);
            laid
        };
        self.asked_beside().filter(|(shown, _)| shown.notice.height > 0).map(laid).collect()
    }

    /// On each frame and wake: the room for a line over each of them.
    fn tend_asked_lines(&mut self, view: View) {
        let ids = self.asked_beside().map(|(shown, _)| shown.id).collect();
        if self.bar.as_mut().is_some_and(|bar| bar.lines_over(ids)) {
            self.place();
            view.request_frame();
        }
    }

    pub(super) fn draw_asked_lines(&self, over: &mut Vec<Mark<'_>>) {
        for at in self.asked_lines() {
            let theme = &self.theme;
            let mut p = Paint { marks: over, scale: self.glyphs.scale };
            p.fill(at.line, 0., tint(theme.plane(1), 0xff));
            let part = |on: bool| on.then_some(page::Part::NoticeButton(0));
            let AskedLines { over, pressed } = &self.asked_over;
            let lit = Lit { hover: part(*over == Some((at.id, true))), pressed: part(*pressed == Some(at.id)), keys: None };
            page::notice(&mut p, &at.notice, &at.notice(), lit, theme, &mut page::quiet);
            // It parts the line from the Terminal, as the one over it does.
            let thin = p.px(1.).max(1);
            p.fill(Rect { y: at.line.y + at.line.height - thin, height: thin, ..at.line }, 0., theme.edge());
        }
    }

    /// The pointer on a line: a press acts where it began. Whether a line has
    /// the event.
    pub(super) fn asked_lines_input(&mut self, view: View, event: &Event) -> bool {
        if matches!(event, Event::Frame | Event::Wake) {
            self.tend_asked_lines(view);
        }
        let Event::Mouse(m) = event else { return false };
        // Nor is it reached where the list or the panel lies over it.
        if self.pressed.is_some() || self.held.is_some() || self.bar.as_ref().is_some_and(Bar::over_card) {
            return false;
        }
        let at = self.asked_lines().into_iter().find(|at| at.line.contains(m.x, m.y));
        let button = at.as_ref().filter(|at| at.button().contains(m.x, m.y)).map(|at| at.id);
        match m.kind {
            MouseKind::Moved => {
                let over = at.as_ref().map(|at| (at.id, button.is_some()));
                if std::mem::replace(&mut self.asked_over.over, over) != over {
                    let cut = at.as_ref().filter(|at| button.is_none() && at.notice.shown != at.words);
                    view.tool_tip(cut.map(|at| at.words.as_str()));
                    view.request_frame();
                }
                if over.is_some() {
                    native::set_pointer(Pointer::Arrow);
                }
            }
            MouseKind::Down if m.button == 0 && !m.second() => {
                self.asked_over.pressed = button;
                view.request_frame();
            }
            MouseKind::Up if m.button == 0 => {
                let Some(id) = self.asked_over.pressed.take() else { return at.is_some() };
                view.request_frame();
                if button == Some(id) {
                    self.asked_over.over = None;
                    self.look_at(view, id);
                    self.show_form(view, id, true);
                }
                return true;
            }
            _ => {}
        }
        at.is_some() || self.asked_over.pressed.is_some()
    }

    /// The lines in the window's scene.
    pub(super) fn describe_asked_lines(&self) -> String {
        self.asked_lines().iter().map(|at| format!("asked-line {} {} {}\nasked-button {} {} {SHOW}\n", at.id, at.line, at.words, at.id, at.button())).collect()
    }
}
