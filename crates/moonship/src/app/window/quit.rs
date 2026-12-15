//! A sent turn lives in the Core. Its unsent successor belongs to this
//! window, even when its tab or computer is in the background. Keep the
//! draft private and ask before the last step of a normal quit.
use super::*;
use crate::app::card::{self, Paint};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Drafts {
    Conversations,
    Bots,
    Both,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Stay,
    Discard,
}

pub(super) struct Prompt {
    drafts: Drafts,
    location: Option<String>,
    selected: Choice,
    pressed: Option<Choice>,
}

struct Layout {
    card: Rect,
    stay: Rect,
    discard: Rect,
}

impl Layout {
    fn new(size: (usize, usize), scale: f64) -> Self {
        let px = |n: f64| (scale * n).round() as i32;
        let w = (size.0 as i32 - px(16.)).clamp(0, px(364.));
        let h = (size.1 as i32 - px(12.)).clamp(0, px(138.));
        let x = (size.0 as i32 - w) / 2;
        let y = (size.1 as i32 - h) / 2;
        let card = Rect {
            x,
            y,
            width: w,
            height: h,
        };
        let pad = if w < px(260.) { px(8.) } else { px(16.) };
        let gap = px(8.);
        let width = (w - 2 * pad - gap).max(0);
        let height = px(30.).min(h / 3);
        let button = Rect {
            x: x + pad,
            y: y + h - height - pad.min(h / 10),
            width: (width / 2).min((width - px(118.)).max(width * 2 / 5)),
            height,
        };
        let discard = Rect {
            x: button.x + button.width + gap,
            width: width - button.width,
            ..button
        };
        Self {
            card,
            stay: button,
            discard,
        }
    }

    fn at(&self, x: f64, y: f64) -> Option<Choice> {
        if self.stay.contains(x, y) {
            Some(Choice::Stay)
        } else if self.discard.contains(x, y) {
            Some(Choice::Discard)
        } else {
            None
        }
    }
}

impl Prompt {
    pub(super) fn describe(&self, size: (usize, usize), scale: f64, rows: &mut String) {
        let l = Layout::new(size, scale);
        let what = match self.drafts {
            Drafts::Conversations => "conversations",
            Drafts::Bots => "bots",
            Drafts::Both => "both",
        };
        let focus = if self.selected == Choice::Stay {
            "stay"
        } else {
            "discard"
        };
        rows.push_str(&format!(
            "quit {what} {} {focus}\nquit stay {}\nquit discard {}\n",
            l.card, l.stay, l.discard
        ));
    }

    pub(super) fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let l = Layout::new(size, scale);
        marks.push(card::filled(
            Rect {
                x: 0,
                y: 0,
                width: size.0 as i32,
                height: size.1 as i32,
            },
            0.,
            scale,
            [0, 0, 0, 72],
        ));
        card::frame(l.card, scale, theme, marks);
        let c = &theme.chrome;
        let mut p = Paint { scale, marks };
        let narrow = l.card.width < p.px(275.);
        let caption = match self.drafts {
            Drafts::Conversations => "Unsent agent drafts",
            Drafts::Bots => "Unsaved bot drafts",
            Drafts::Both => "Agent and bot drafts",
        };
        let bounds = p.inset(l.card, if narrow { 8. } else { 16. }, 0.);
        let line = |top: i32, height: i32| Rect {
            y: bounds.y + top,
            height,
            ..bounds
        };
        let room = l.stay.y - bounds.y;
        p.text(
            line(0, room / 2),
            "Quit Moonship?",
            Style::Heading,
            Align::Start,
            c.label,
        );
        if !narrow && let Some(location) = &self.location {
            p.text(
                line(room / 2 - p.px(7.), room / 4),
                "Your unsent reply will be lost.",
                Style::Entry,
                Align::Start,
                c.label,
            );
            p.text(
                line(3 * room / 4 - p.px(7.), room / 4),
                location,
                Style::Message,
                Align::Start,
                c.secondary,
            );
        } else if narrow {
            p.text(
                line(room / 2 - p.px(5.), room / 4),
                caption,
                Style::Message,
                Align::Start,
                c.secondary,
            );
            p.text(
                line(3 * room / 4 - p.px(5.), room / 4),
                "will be lost.",
                Style::Message,
                Align::Start,
                c.secondary,
            );
        } else {
            p.text(
                line(room / 2 - p.px(4.), room / 3),
                &format!("{caption} will be lost."),
                Style::Entry,
                Align::Start,
                c.secondary,
            );
        }
        for (choice, rect, label) in [
            (Choice::Stay, l.stay, "Cancel"),
            (Choice::Discard, l.discard, "Discard & Quit"),
        ] {
            let accent = if choice == Choice::Stay {
                theme.accent()
            } else {
                theme.status_label("error")
            };
            let ink = if self.selected == choice {
                p.fill(rect, 7., card::tint(accent, 255));
                c.card
            } else {
                p.fill(rect, 7., c.rule);
                if choice == Choice::Discard {
                    theme.status_label("error")
                } else {
                    c.label
                }
            };
            p.text(
                rect,
                label,
                if narrow { Style::Message } else { Style::Entry },
                Align::Center,
                ink,
            );
        }
    }
}

impl Viewer {
    pub(super) fn unsaved_files(&self) -> bool {
        self.editors.unsaved() || self.files.as_deref().is_some_and(super::super::files::Files::unsaved)
    }

    pub(super) fn unsent(&self) -> Option<Drafts> {
        let agent = self.chats.drafts().next().is_some() || self.other_agent_drafts();
        let bots = self.pages.has_bot_drafts() || self.fleet.has_bot_drafts();
        match (agent, bots) {
            (true, true) => Some(Drafts::Both),
            (true, false) => Some(Drafts::Conversations),
            (false, true) => Some(Drafts::Bots),
            _ => None,
        }
    }

    fn other_agent_drafts(&self) -> bool {
        self.inbox.as_ref().is_some_and(Inbox::retain_drafts)
            || self
                .renaming
                .as_ref()
                .is_some_and(|p| p.message.is_some() && !p.draft.field.value.is_empty())
    }

    // Show the address the user can type into Quick open. Never put
    // draft text in a confirmation or a control description.
    fn draft_location(&self, drafts: Drafts) -> Option<String> {
        if drafts != Drafts::Conversations || self.other_agent_drafts() {
            return None;
        }
        let mut entries = self.chats.drafts();
        let (computer, id) = entries.next()?;
        entries
            .next()
            .is_none()
            .then(|| format!("Find “{} #{id}” in Quick open.", computer.name()))
    }

    pub(super) fn quit_input(&mut self, view: View, event: &Event) -> bool {
        let quitting = matches!(event, Event::Close)
            || matches!(event, Event::Command(n) if Command::numbered(*n) == Some(Command::Quit));
        let Some(prompt) = &mut self.quit_prompt else {
            // Finish any outstanding document prompts first. Their final
            // action routes Quit back here. Cancel always leaves drafts intact.
            if quitting
                && !self.changes.as_ref().is_some_and(Changes::writing)
                && !self.unsaved_files()
                && let Some(drafts) = self.unsent()
            {
                self.quit_prompt = Some(Prompt {
                    drafts,
                    location: self.draft_location(drafts),
                    selected: Choice::Stay,
                    pressed: None,
                });
                native::set_pointer(Pointer::Arrow);
                view.request_frame();
                return true;
            }
            return false;
        };
        let action = match event {
            Event::Key(k) if k.kind == Some(KeyKind::Down) && !k.repeat && !k.composing => {
                prompt.pressed = None;
                match k.code {
                    ESCAPE => Some(Choice::Stay),
                    TAB if k.modifiers & !modifiers::SHIFT == 0 => {
                        prompt.selected = if prompt.selected == Choice::Stay {
                            Choice::Discard
                        } else {
                            Choice::Stay
                        };
                        None
                    }
                    LEFT | RIGHT if k.modifiers == 0 => {
                        prompt.selected = if k.code == LEFT { Choice::Stay } else { Choice::Discard };
                        None
                    }
                    RETURN | ENTER | 0x31 if k.modifiers == 0 => Some(prompt.selected),
                    _ => None,
                }
            }
            Event::Mouse(m) if m.button == 0 => {
                let at = Layout::new(self.size, self.glyphs.scale).at(m.x, m.y);
                match m.kind {
                    MouseKind::Down => {
                        prompt.pressed = at;
                        None
                    }
                    MouseKind::Up => prompt.pressed.take().filter(|pressed| Some(*pressed) == at),
                    _ => return true,
                }
            }
            Event::Copy => {
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text("");
                }
                return true;
            }
            Event::Focus(false) | Event::Visible(false) | Event::Resized { .. } | Event::Command(_) | Event::Close => {
                prompt.pressed = None;
                prompt.selected = Choice::Stay;
                view.request_frame();
                return quitting || matches!(event, Event::Command(_));
            }
            Event::Key(_)
            | Event::Mouse(_)
            | Event::Text(_)
            | Event::Marked { .. }
            | Event::Drop { .. }
            | Event::Scroll(_)
            | Event::Paste(_) => return true,
            _ => return false,
        };
        if let Some(choice) = action {
            self.quit_prompt = None;
            if choice == Choice::Discard
                && !self.unsaved_files()
                && !self.changes.as_ref().is_some_and(Changes::writing)
            {
                self.quit(view);
            }
        }
        view.request_frame();
        true
    }
}
