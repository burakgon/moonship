//! The windows that were open as Moonship was closed are there again at its
//! next start: each once its computer answers and tells what it has, where
//! it stood, and behind the main one, which keeps the keys.
use super::*;

impl Viewer {
    pub(super) fn tend_returning(&mut self, view: View) {
        self.look_where_one_was(view);
        if let Some(words) = windows::unread() {
            self.toast_failed(view, words);
        }
        for mut stands in windows::returning() {
            let Some(bar) = self.list_there(&stands.computer) else { continue };
            if let Some(to) = bar.moved_to(&stands.holds) {
                windows::returns_for(&stands.computer, &stands.holds, &to);
                stands.holds = to;
            }
            let on_its_way = self.among.opening.iter().any(|opening| opening.is_for(&stands));
            if on_its_way || windows::with(&stands.computer, &stands.holds).is_some() {
                continue;
            }
            if bar.name_held(&stands.holds).is_none() {
                windows::returns_no_more(&stands.computer, &stands.holds);
                self.say_gone(view, Some(stands.name));
                continue;
            }
            let size = bar.opens_at(&stands.holds);
            self.begin_window(view, opening::Wanted { stands, size, from: view, behind: true, numbered: false });
        }
    }

    /// The list of a computer that answers, once that told its projects.
    fn list_there(&self, computer: &str) -> Option<&Bar> {
        let bar = if self.connection.name() == computer {
            self.bar.as_ref().filter(|_| self.told && !self.connection.stale())
        } else {
            self.fleet.ready_bars().find(|(name, _)| *name == computer).map(|(_, bar)| bar)
        };
        bar.filter(|bar| bar.projects.ready)
    }

    /// The main window has in front again what it had. The computer has one
    /// Terminal in front for all windows, which can be another one's.
    fn look_where_one_was(&mut self, view: View) {
        let Some(bar) = self.list_there(self.connection.name()) else { return };
        let had = windows::had_in_front(view).and_then(|had| bar.had_in_front(&had, &self.connection.numbered_by()));
        if let Some(id) = had.filter(|&id| bar.focus() != Some(id)) {
            self.look_at(view, id);
        }
    }

    /// The windows onto a computer that was removed close, and those that
    /// were to come back do not.
    pub(super) fn tend_removed(&mut self, view: View) {
        for (_, computer, _) in windows::onto_computers() {
            if self.fleet.connected(&computer).is_some() {
                self.among.saved.insert(computer);
            }
        }
        let removed: Vec<String> = self.among.saved.extract_if(|computer| self.fleet.connected(computer).is_none()).collect();
        let gone: Vec<_> = windows::onto_computers().into_iter().filter(|(_, computer, _)| removed.contains(computer)).collect();
        // All are closed before it is said of the first: none of them is to
        // be the one that says it.
        for (own, computer, _) in &gone {
            match *own {
                Some(own) if windows::tell(own, Word::Close { asked: false }).is_ok() => own.hear(),
                Some(_) => {}
                None => windows::return_no_more(computer),
            }
        }
        for (.., name) in gone {
            self.say_gone(view, Some(name));
        }
    }
}
