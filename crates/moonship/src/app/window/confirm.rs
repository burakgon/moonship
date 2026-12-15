//! Only the selected action runs. Both confirmations keep private text
//! out of the card, control descriptions and diagnostics.
use super::quit::Drafts;
use super::*;
use crate::app::card::{self, Paint};
use pane::{Input, PasteResult, Subscription};

enum Question {
    Quit {
        drafts: Drafts,
        location: Option<String>,
    },
    Paste {
        terminal: u32,
        focused: usize,
        pane: usize,
        subscription: Subscription,
        inputs: Vec<Input>,
        computer: String,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Stay,
    Accept,
}

pub(super) struct Prompt {
    question: Question,
    selected: Choice,
    pressed: Option<Choice>,
}

struct Layout {
    card: Rect,
    stay: Rect,
    accept: Rect,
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
        let accept = Rect {
            x: button.x + button.width + gap,
            width: width - button.width,
            ..button
        };
        Self {
            card,
            stay: button,
            accept,
        }
    }

    fn at(&self, x: f64, y: f64) -> Option<Choice> {
        if self.stay.contains(x, y) {
            Some(Choice::Stay)
        } else if self.accept.contains(x, y) {
            Some(Choice::Accept)
        } else {
            None
        }
    }
}

impl Prompt {
    pub(super) fn describe(&self, size: (usize, usize), scale: f64, rows: &mut String) {
        let l = Layout::new(size, scale);
        let Question::Quit { drafts, .. } = &self.question else {
            let focus = if self.selected == Choice::Stay {
                "cancel"
            } else {
                "paste"
            };
            rows.push_str(&format!(
                "paste review {} {focus}\npaste cancel {}\npaste confirm {}\n",
                l.card, l.stay, l.accept
            ));
            return;
        };
        let what = match drafts {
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
            l.card, l.stay, l.accept
        ));
    }

    pub(super) fn draw(
        &self,
        size: (usize, usize),
        scale: f64,
        theme: &Theme,
        marks: &mut Vec<Mark<'_>>,
    ) {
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
        let paste = matches!(self.question, Question::Paste { .. });
        let (title, action) = if paste {
            (
                if l.card.width < p.px(185.) {
                    "Paste lines?"
                } else {
                    "Paste multiple lines?"
                },
                "Paste",
            )
        } else {
            ("Quit Moonship?", "Discard & Quit")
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
            title,
            Style::Heading,
            Align::Start,
            c.label,
        );
        let (message, detail) = match &self.question {
            Question::Paste {
                terminal, computer, ..
            } => (
                if narrow {
                    "May run commands."
                } else {
                    "Commands may run immediately."
                }
                .to_owned(),
                Some(if narrow {
                    format!("#{terminal} · {computer}")
                } else {
                    format!("Terminal #{terminal} · {computer}")
                }),
            ),
            Question::Quit { drafts, location } => {
                let caption = match drafts {
                    Drafts::Conversations => "Unsent agent drafts",
                    Drafts::Bots => "Unsaved bot drafts",
                    Drafts::Both => "Agent and bot drafts",
                };
                if narrow {
                    (caption.to_owned(), Some("will be lost.".into()))
                } else if let Some(location) = location {
                    (
                        "Your unsent reply will be lost.".into(),
                        Some(location.clone()),
                    )
                } else {
                    (format!("{caption} will be lost."), None)
                }
            }
        };
        if let Some(detail) = detail {
            let adjust = p.px(if narrow { 5. } else { 7. });
            p.text(
                line(room / 2 - adjust, room / 4),
                &message,
                if narrow { Style::Message } else { Style::Entry },
                Align::Start,
                if narrow && !paste {
                    c.secondary
                } else {
                    c.label
                },
            );
            p.text(
                line(3 * room / 4 - adjust, room / 4),
                &detail,
                Style::Message,
                Align::Start,
                c.secondary,
            );
        } else {
            p.text(
                line(room / 2 - p.px(4.), room / 3),
                &message,
                Style::Entry,
                Align::Start,
                c.secondary,
            );
        }
        for (choice, rect, label) in [
            (Choice::Stay, l.stay, "Cancel"),
            (Choice::Accept, l.accept, action),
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
                if choice == Choice::Accept {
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
    pub(super) fn terminal_paste(&mut self, view: View, index: usize, text: String) {
        let Some(pane) = self.panes.get_mut(index) else {
            return;
        };
        pane.leave_history(view);
        if text.contains(['\r', '\n']) {
            self.paste_batch(view, index, vec![Input::Paste(text)], None);
        } else {
            pane.paste(text);
        }
    }

    pub(super) fn paste_batch(
        &mut self,
        view: View,
        index: usize,
        inputs: Vec<Input>,
        approved: Option<Subscription>,
    ) {
        let Some(pane) = self.panes.get_mut(index) else {
            return;
        };
        match pane.paste_batch(inputs, approved) {
            PasteResult::Review(subscription, inputs) => {
                self.confirmation = Some(Prompt {
                    question: Question::Paste {
                        terminal: pane.id,
                        focused: self.focused,
                        pane: index,
                        subscription,
                        inputs,
                        computer: match self.connection.name() {
                            "local" if cfg!(target_os = "macos") => "This Mac",
                            "local" => "Local",
                            name => name,
                        }
                        .into(),
                    },
                    selected: Choice::Stay,
                    pressed: None,
                });
                self.pressed = None;
                native::set_pointer(Pointer::Arrow);
                view.request_frame();
            }
            PasteResult::Gone => self.opening_failed(view, "Terminal changed · nothing pasted"),
            PasteResult::Sent => {}
        }
    }

    // The same terminal number can name different shells across computers
    // or a reconnect. A paste approval belongs to exactly one subscription.
    pub(super) fn check_paste_target(&mut self, view: View) {
        if let Some(Prompt {
            question:
                Question::Paste {
                    focused,
                    pane,
                    terminal,
                    subscription,
                    ..
                },
            ..
        }) = &self.confirmation
            && (self.focused != *focused
                || self.panes.get(*pane).is_none_or(|p| {
                    p.id != *terminal || lock(&p.live).subscription() != Some(*subscription)
                }))
        {
            self.confirmation = None;
            self.opening_failed(view, "Terminal changed · nothing pasted");
        }
    }

    pub(super) fn confirmation_input(&mut self, view: View, event: &Event) -> bool {
        let quitting = matches!(event, Event::Close)
            || matches!(event, Event::Command(n) if Command::numbered(*n) == Some(Command::Quit));
        // Dismissing a paste must still allow Quit to check for drafts.
        if matches!(
            self.confirmation.as_ref().map(|p| &p.question),
            Some(Question::Paste { .. })
        ) && matches!(
            event,
            Event::Focus(false) | Event::Visible(false) | Event::Close | Event::Command(_)
        ) {
            self.confirmation = None;
            view.request_frame();
        }
        let Some(prompt) = &mut self.confirmation else {
            // Finish any outstanding document prompts first. Their final
            // action routes Quit back here. Cancel always leaves drafts intact.
            if quitting
                && !self.changes.as_ref().is_some_and(Changes::writing)
                && !self.unsaved_files()
                && let Some(drafts) = self.unsent()
            {
                self.confirmation = Some(Prompt {
                    question: Question::Quit {
                        drafts,
                        location: self.draft_location(drafts),
                    },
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
                            Choice::Accept
                        } else {
                            Choice::Stay
                        };
                        None
                    }
                    LEFT | RIGHT if k.modifiers == 0 => {
                        prompt.selected = if k.code == LEFT {
                            Choice::Stay
                        } else {
                            Choice::Accept
                        };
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
            Event::Focus(false)
            | Event::Visible(false)
            | Event::Resized { .. }
            | Event::Command(_)
            | Event::Close => {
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
        if let Some(choice) = action
            && let Some(prompt) = self.confirmation.take()
            && choice == Choice::Accept
        {
            match prompt.question {
                Question::Quit { .. }
                    if !self.unsaved_files()
                        && !self.changes.as_ref().is_some_and(Changes::writing) =>
                {
                    self.quit(view)
                }
                Question::Paste {
                    pane,
                    terminal,
                    focused,
                    subscription,
                    inputs,
                    ..
                } if focused == self.focused
                    && self.panes.get(pane).is_some_and(|p| p.id == terminal) =>
                {
                    self.paste_batch(view, pane, inputs, Some(subscription));
                }
                _ => {}
            }
        }
        view.request_frame();
        true
    }
}
