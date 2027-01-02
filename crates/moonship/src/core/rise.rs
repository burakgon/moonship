//! What a Core owes the Keeper that begins it (ADR-0092): that it serves, once
//! it does, and where the Keeper finds the version before, should the next one
//! not come up.
use super::*;
use crate::before;
use crate::keeper;
use crate::notifications::{Kind, New};
use crate::program;
use crate::projects::tools::tilde;
use crate::runtime::Made;
use crate::store::Store;

/// The timer of a Core that began without the layout: it has come up then.
pub(super) const TIMER: usize = (1 << 39) + 7;

/// By what the entry of the list is found again that tells of it.
const LEFT_OUT: &str = "tabs left out";

impl Core {
    /// From here on whoever connects is answered. Its Keeper is told so, and
    /// gets what it is owed: until then nothing goes there, and one that never
    /// comes here is ended by it. Then whoever asked for the handoff hears that
    /// it is done, and what came meanwhile is answered.
    pub(super) fn begins_to_serve(&mut self) {
        self.serves = true;
        if self.keeper_link >= 4 {
            self.send_keeper(&ToKeeper::Serves);
        } else {
            self.flush_keeper();
        }
        if self.back.left_out.is_some() {
            let _ = self.kq.after(TIMER, keeper::has_to_serve());
        }
        if let Some(asked) = self.asked.take() {
            self.send(asked, &Reply::Done);
        }
        self.read_keeper();
        let clients: Vec<RawFd> = self.clients.keys().copied().collect();
        for fd in clients {
            self.serve_inbox(fd);
        }
    }

    /// It could not follow its Keeper to the next version, which waits to hear
    /// that it serves, as it goes on doing.
    pub(super) fn stays(&mut self) {
        self.keeper_link = link::VERSION; // as that of any Keeper that has handed off
        self.send_keeper(&ToKeeper::Serves);
    }

    /// The socket by which it is found is gone, with what cleared its folder,
    /// and its Keeper says to make another there. Whoever is connected stays so.
    pub(super) fn listen_anew(&mut self) {
        // Who came to the one of before and waits still is answered too.
        let _ = self.accept();
        let made = self.listen().inspect_err(|e| eprintln!("moonship: nobody but who is connected finds it: {e}")).ok();
        self.send_keeper(&ToKeeper::Listens { made });
    }

    fn listen(&mut self) -> io::Result<Made> {
        let (next, made) = self.runtime.listen()?;
        self.watch(next.as_raw_fd(), Source::Listener)?;
        let before = std::mem::replace(&mut self.listener, next);
        let _ = self.kq.change(before.as_raw_fd() as usize, sys::EVFILT_READ, sys::EV_DELETE, 0);
        self.sources.remove(&before.as_raw_fd());
        Ok(made)
    }

    /// The program that is installed: the one this Core and its Keeper hand
    /// off to, and that brings the next one. Its Keeper tells which that is: this
    /// Core may stand in for one that fell, and the program may have been moved
    /// since it was begun. Where that has none, it is the one that was named for
    /// it (`program`).
    pub(super) fn installed(&self) -> PathBuf {
        let begun = || Some(self.exe.clone()).filter(|exe| exe.is_file());
        program::of_keeper(&self.runtime)
            .or_else(|| program::offered(&self.runtime))
            .or_else(begun)
            .or_else(program::now_at)
            .unwrap_or_else(|| self.exe.clone())
    }

    /// What runs here, for whoever asks: its version, and in a line of its own
    /// why it is not the one that was to run, or how it was begun.
    pub(super) fn what_runs(&self) -> String {
        // Read from where the program has it, and not out of its instructions,
        // where a compiler puts so short a text: `tools/test-update-delta.py`
        // makes the next version of a program by another number in that place.
        let version = std::hint::black_box(version!());
        let fell = || Some(back::falls()).filter(|falls| *falls > 0).map(|falls| format!("Moonship's engine ended {falls} times in a row before this one came up."));
        let why = before::stands_in_for().map(before::says).or_else(fell);
        why.map_or_else(|| version.to_owned(), |why| format!("{version}\n{why}"))
    }

    /// The row that Terminal `id` is in, where this Core began without the
    /// layout, which says it: that of the folder its program works in. What is in
    /// none is in no list, so one of no project is without one.
    pub(super) fn row_it_works_in(&mut self, id: u32) -> Option<String> {
        self.back.left_out.as_ref()?;
        let folder = self.works_at(id);
        let row = folder.as_deref().and_then(|folder| self.projects.around(folder));
        row.or_else(|| folder.into_iter().chain([updates::home()]).find_map(|folder| self.projects.temp(&folder).ok()))
    }

    /// What this Core made of the tabs counts from here on, where it began
    /// without the layout with which others ended: it has come up, or brought
    /// back what is in no other. First the file as it was is kept beside, which
    /// alone has the names and Splits, and a person is told where they are.
    pub(super) fn does_without(&mut self) {
        if self.back.left_out.is_none() {
            return;
        }
        let (falls, of_this_keeper) = (back::falls(), !self.kept.is_empty());
        if falls > back::FALLS && of_this_keeper && let Some(path) = self.restore_path.as_deref().filter(|path| path.exists()) {
            let Ok(aside) = Store::new(path).aside() else {
                let _ = self.kq.after(TIMER, KEEP_AGAIN);
                return;
            };
            let body = format!("Moonship's engine ended {falls} times in a row and came up only without them. Everything that ran goes on. They are kept at {}.", tilde(&aside));
            self.list.notices.post(New::new(Kind::Failed, "Your tabs may be without names and splits".to_owned()).body(body).key(LEFT_OUT), String::new(), false, seconds());
        }
        self.back.left_out = None;
        self.leave_empty();
        self.keep_layout_now();
    }

    /// Tells a person once that the version they had installed does not run.
    pub(super) fn tell_what_fell(&mut self) {
        let Some(fell) = before::stands_in_for() else { return self.list.notices.take_back(before::KEY) };
        let body = format!("Moonship {} runs in its place, with everything that was open, until a newer one is installed.", version!());
        self.list.notices.post(New::new(Kind::Failed, format!("Moonship {fell} could not start")).body(body).key(before::KEY), String::new(), false, seconds());
    }
}
