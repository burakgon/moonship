//! The Shortcuts page of Settings, and the keys the menus have: a change
//! there is written to the settings file as `keybind` lines, and the menus
//! are made again with what the file says then.
use super::*;
use crate::app::picker;
use crate::app::shortcuts::{self, Change, Chord};
use crate::app::question::{Question, Tone, Words};
use crate::app::shortcuts_page::{Asked, ShortcutsPage};
use super::menu::{Menu, Offer};

/// What the menu of a command's row does: records keys in place of some it
/// has, or besides them; takes some away; gives it those it came with.
#[derive(Clone)]
pub(super) enum Keys {
    Record(Option<Chord>),
    Drop(Chord),
    Reset,
}

/// The tallest the page's card grows, in points: its rows scroll in it.
const TALLEST: f64 = 680.;

fn px(n: f64, scale: f64) -> i32 {
    (n * scale).round() as i32
}

impl Viewer {
    /// Where the page is today: a card over the window, as tall as its rows
    /// want and the window has room for.
    pub(super) fn shortcuts_card(&self, page: &ShortcutsPage) -> Rect {
        let scale = self.glyphs.scale;
        // In Settings, where Settings has it.
        if page.embedded
            && let Some((_, place)) = self.settings_page()
        {
            return Rect { y: place.area.y + place.head, height: place.area.height - place.head, ..place.area };
        }
        picker::place(self.size, scale, page.height(&shortcuts::now(), scale).min(px(TALLEST, scale)))
    }

    /// Draws the page on its card, over the window a little out of reach.
    pub(super) fn draw_shortcuts(&self, page: &ShortcutsPage, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let area = self.shortcuts_card(page);
        // A page as Settings is.
        if !page.embedded {
            let mut p = crate::app::card::Paint { marks: &mut *marks, scale: self.glyphs.scale };
            crate::app::look::page(&mut p, self.size, area, &self.theme);
        }
        page.draw(&shortcuts::now(), self.settings.ghostty_keys, area, self.glyphs.scale, &self.theme, marks)
    }

    /// Opens the Shortcuts page: in place of the rows of Settings where
    /// they show, or over the window with Settings behind it.
    /// Since 0.30 it is a section of Settings: Settings opens there.
    pub(super) fn open_shortcuts(&mut self, view: View, _from_settings: bool) {
        self.settings_section(view, "keyboard-shortcuts");
        self.tend_settings_pages(view);
    }

    /// Opens it at the keys of copy mode, from that mode's card. The mode
    /// goes on once Settings has closed.
    pub(super) fn open_copy_keys(&mut self, view: View) {
        self.open_shortcuts(view, false);
        let Some(area) = self.screen.as_ref().and_then(|card| card.keys.as_ref()).map(|page| self.shortcuts_card(page)) else { return };
        if let Some(page) = self.screen.as_mut().and_then(|card| card.keys.as_mut()) {
            page.show_place("copy-mode", &shortcuts::now(), area, self.glyphs.scale);
        }
    }

    /// Makes the menus again with the keys the settings give, where they
    /// changed: the Sidebar's item and the secure keyboard's tick as they
    /// were.
    pub(super) fn install_keys(&mut self, view: View) {
        let map = shortcuts::of_settings(&self.settings);
        if map == *shortcuts::now() {
            return;
        }
        let menus = map.menus(if self.bar.is_some() { &menus::APP } else { &menus::ONE });
        if let Err(reason) = view.set_menus(&menus) {
            eprintln!("moonship: cannot set the menus' keys: {reason}");
            return;
        }
        shortcuts::set(map);
        if self.bar.as_ref().is_some_and(Bar::hidden)
            && let Err(reason) = view.retitle(Command::ToggleSidebar as isize, SHOW_SIDEBAR)
        {
            eprintln!("moonship: {reason}");
        }
        if self.secure
            && let Err(reason) = view.check(Command::SecureKeyboardEntry as isize, true)
        {
            eprintln!("moonship: {reason}");
        }
    }

    /// Every event for the page, while it shows: whether it was the page's.
    pub(super) fn shortcuts_input(&mut self, view: View, event: &Event) -> bool {
        let in_settings = self.settings_page();
        let Some(page) = self.screen.as_mut().and_then(|card| card.keys.as_mut()) else { return false };
        match event {
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Left => {}
            Event::Drop { .. } => return true,
            Event::Copy if !page.typing() => return false,
            Event::Copy => {
                if let Some(text) = page.selected() {
                    let _ = view.set_pasteboard_text(text);
                }
                if std::mem::take(&mut self.copy_wanted) {
                    reply_text(&view.pasteboard_text().unwrap_or_default());
                }
                return true;
            }
            Event::Command(number) => {
                match Command::numbered(*number) {
                    Some(Command::SelectAll) => page.select_all(),
                    Some(Command::Settings | Command::CloseTerminal | Command::Shortcuts) => self.close_settings(view, false),
                    Some(Command::ClearScrollback) => {}
                    Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                    Some(_) => {
                        self.close_settings(view, true);
                        return false;
                    }
                }
                view.request_frame();
                return true;
            }
            _ => return false,
        }
        let embedded = page.embedded;
        let map = shortcuts::now();
        let area = match in_settings.filter(|_| embedded) {
            Some((_, place)) => Rect { y: place.area.y + place.head, height: place.area.height - place.head, ..place.area },
            None => picker::place(self.size, self.glyphs.scale, page.height(&map, self.glyphs.scale).min(px(TALLEST, self.glyphs.scale))),
        };
        let Some(page) = self.screen.as_mut().and_then(|card| card.keys.as_mut()) else { return false };
        let asked = page.input(view, event, &map, area, self.glyphs.scale);
        if let Event::Mouse(mouse) = event {
            self.pointer = page.pointer(&map, area, self.glyphs.scale, mouse.x, mouse.y);
        }
        view.take_every_key(page.recording());
        view.request_frame();
        match asked {
            Asked::Stay => {}
            Asked::Close => self.close_settings(view, false),
            Asked::Back if embedded => self.close_settings(view, false),
            Asked::Back => {
                if let Some(card) = &mut self.screen {
                    card.keys = None;
                }
                view.take_every_key(false);
            }
            Asked::File => self.open_settings_file(view),
            Asked::Ghostty => {
                let on = !self.settings.ghostty_keys;
                self.write_keys(view, None, |path| settings::write_setting(path, "ghostty-keys", if on { "on" } else { "off" }));
            }
            Asked::Change(change) => self.change_keys(view, change),
            Asked::Row(command, keys, changed) => {
                let mut menu = Menu::new();
                menu.caption(&shortcuts::table().iter().find(|row| row.command == command).map(|row| row.title.clone()).unwrap_or_default());
                if let Some(keys) = &keys {
                    menu.add(format!("Change {}…", keys.label()), Offer::KeysOf(command, Keys::Record(Some(keys.clone()))));
                }
                menu.add("Add Keys…", Offer::KeysOf(command, Keys::Record(None)));
                if let Some(keys) = keys {
                    menu.add(format!("Remove {}", keys.label()), Offer::KeysOf(command, Keys::Drop(keys)));
                }
                if changed {
                    menu.rule();
                    menu.add("Reset", Offer::KeysOf(command, Keys::Reset));
                }
                self.offer_at(view, menu, None);
            }
            Asked::Menu(under, items) => {
                // Reset All Keys… is there while nothing is set, not to be
                // chosen.
                let any = *map != shortcuts::Keymap::default() || self.settings.ghostty_keys;
                // The head's "…" is at its end; the tabs' is after them.
                let head = items.iter().any(|(_, word)| *word == "reset-all");
                let mut menu = Menu::new();
                for (words, word) in items {
                    if word == "reset-all" {
                        menu.rule();
                    }
                    menu.add(words, Offer::Keys(word));
                    if word == "reset-all" && !any {
                        menu.off();
                        menu.line("Every command has the keys it came with");
                    }
                }
                self.offer_at(view, menu, Some(under));
                if head {
                    self.menu_to_end(under);
                }
            }
        }
        true
    }

    /// Writes a change of keys to the settings file.
    pub(super) fn change_keys(&mut self, view: View, change: Change) {
        let (gone, added) = shortcuts::change(&self.settings.keybinds, &shortcuts::ghostty_now(), &change);
        let taken = |value: &str| gone.as_ref().is_none_or(|gone| gone.iter().any(|line| line == value));
        self.write_keys(view, Some(change.clone()), |path| settings::rewrite_lines(path, "keybind", taken, &added));
    }

    /// A choice of the menu of a command's row on the page.
    pub(super) fn keys_of_row(&mut self, view: View, command: Command, what: Keys) {
        match what {
            Keys::Drop(keys) => self.change_keys(view, Change::Drop(command, keys)),
            Keys::Reset => self.change_keys(view, Change::Reset(command)),
            Keys::Record(instead) => {
                if let Some(page) = self.screen.as_mut().and_then(|card| card.keys.as_mut()) {
                    page.record(command, instead);
                    view.take_every_key(true);
                }
            }
        }
        view.request_frame();
    }

    /// A choice of the page's "…", or of its tabs that had no room.
    pub(super) fn keys_more(&mut self, view: View, word: &'static str) {
        match word {
            "file" => self.open_settings_file(view),
            // Asked first, over Settings, which stays as it was.
            "reset-all" => {
                let lines = vec![(Tone::Lost, "The keys the settings file sets go: each command has Moonship’s own again.".to_owned())];
                let question = Question::new(Words { card: "reset-keys", cancel: "cancel", accept: "reset" }, "Reset every key?".to_owned(), lines, "Reset All Keys");
                self.ask(view, super::confirm::Matter::ResetKeys, question);
            }
            word => {
                if let Some(page) = self.screen.as_mut().and_then(|card| card.keys.as_mut()) {
                    page.show_filter(word);
                }
            }
        }
        view.request_frame();
    }

    /// Writes what a change of the page makes of the settings file, and
    /// applies what the file says then. Why it could not is said on the
    /// page.
    fn write_keys(&mut self, view: View, change: Option<Change>, write: impl FnOnce(&Path) -> Result<String, settings::Unwritten>) {
        let written = match settings::path() {
            Some(path) => write(&path).map_err(|problem| problem.briefly()),
            None => Err("there is no home folder to keep a settings file in".into()),
        };
        match written {
            Ok(text) => {
                let (settings, problems) = Settings::parse(&text, &self.settings);
                self.problems = problems;
                if let Some(card) = &mut self.screen {
                    card.problems(&self.problems);
                }
                self.apply(view, settings);
                // Ghostty's file is read again, as the tick is changed.
                if change.is_none() {
                    self.install_keys(view);
                }
                if let Some(page) = self.screen.as_mut().and_then(|card| card.keys.as_mut()) {
                    match &change {
                        Some(change) => page.saved(change),
                        None => page.read(),
                    }
                    view.waker().wake_after(crate::app::card::SAVED_FOR + Duration::from_millis(5));
                }
            }
            Err(why) => {
                if let Some(page) = self.screen.as_mut().and_then(|card| card.keys.as_mut()) {
                    let mut why: String = why;
                    if let Some(first) = why.get(..1) {
                        why = first.to_uppercase() + why.get(1..).unwrap_or_default();
                    }
                    page.refuse(why);
                }
            }
        }
        view.request_frame();
    }
}
