//! A picture of the window in front, whichever app it is of, for one's
//! message: by keys that work in every app of a Mac once Settings says so, by
//! the menu, and on Linux by `moonship picture`. It is taken at once, while
//! that window is in front; then Moonship comes forward with the field it
//! went into. Nothing is sent by that, and what stands there stays.
use super::*;
use crate::app::snap::{self, Files};
use crate::app::talk::chips::Fill;
use crate::network::joining::Access;
use desktop::snap::Refused;

/// A picture whose conversation does not come in front for so long is told
/// of, and let go.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long the keyboard may be laid out otherwise before the keys of every
/// app are where they are written again.
const LAYOUT: Duration = Duration::from_secs(5);

/// Where a picture goes, as it was when it was asked for.
#[derive(Clone)]
enum Goes {
    /// The page new work is written on.
    Page,
    /// The field of a chat, or the prompt of an agent in its Terminal.
    Chat(Connection, u32),
    Terminal(Connection, u32),
}

/// What came of asking for one.
enum Came {
    Files(Files),
    Refused(Refused),
    /// It was taken, and did not get to the computer of its Terminal.
    Lost(String),
}

/// One that was taken, until what it goes into is in front: the prompt of an
/// agent, or the page of new work.
struct Landing {
    prompt: Option<(Connection, u32)>,
    files: Files,
    since: Instant,
    /// Its agent asks something in its Terminal, where words would be an
    /// answer: it goes in once that is given.
    waits: bool,
}

#[derive(Default)]
pub(super) struct Snapping {
    taking: Option<(Goes, mpsc::Receiver<Came>)>,
    landing: Vec<Landing>,
    /// The keys every app's person presses for it, as the system was told
    /// them, and when.
    keys: Option<crate::app::shortcuts::Chord>,
    told: Option<Instant>,
}

impl Viewer {
    /// Takes a picture of the window in front. What this window shows stays
    /// as it is until the picture is there; a second press meanwhile does
    /// nothing.
    pub(super) fn add_window(&mut self, view: View) {
        if self.snapping.taking.is_some() {
            return;
        }
        // Which app that is, before anything of Moonship's comes forward.
        let front = desktop::snap::front();
        if !snap::allowed() {
            return self.no_picture(view, &Refused::NotAllowed);
        }
        let goes = self.picture_goes();
        // Into a Terminal goes the path of it, on the computer that has that.
        let over = match &goes {
            Goes::Terminal(route, _) if route.remote() => Some(route.clone()),
            _ => None,
        };
        let (words, tested) = (self.settings.window_words, self.control);
        let (tell, answer) = mpsc::channel();
        let waker = view.waker();
        let takes = move || {
            let came = match snap::take(front, words, tested) {
                Err(refused) => Came::Refused(refused),
                Ok(files) => match over.map(|route| crate::app::sending::over(&route, &files, &|_, _| {})) {
                    None => Came::Files(files),
                    Some(Ok(there)) => Came::Files(there),
                    Some(Err(why)) => Came::Lost(why),
                },
            };
            if tell.send(came).is_ok() {
                waker.wake();
            }
        };
        match std::thread::Builder::new().name("window-picture".into()).spawn(takes) {
            Ok(_) => self.snapping.taking = Some((goes, answer)),
            Err(_) => self.toast_failed(view, super::turning::NO_ROOM),
        }
    }

    /// The page of new work, where one writes on it; the conversation in
    /// front, or one beside it in sight; else the one last written in, on any
    /// computer that answers.
    fn picture_goes(&self) -> Goes {
        if self.starting.writing() && !self.starting.turns() && !self.starting.gives_way() {
            return Goes::Page;
        }
        let Some(front) = &self.bar else { return Goes::Page };
        let chat = |route: &Connection, bar: &Bar, id: u32| self.talks.shows(route, bar, id) == Some(true);
        let of = |route: &Connection, bar: &Bar, id: u32| if chat(route, bar, id) { Goes::Chat(route.clone(), id) } else { Goes::Terminal(route.clone(), id) };
        let mut seen = self.panes.get(self.focused).into_iter().chain(&self.panes).map(|pane| pane.id);
        if let Some(id) = seen.find(|&id| front.agent_in(id).is_some() || chat(&self.connection, front, id)) {
            return of(&self.connection, front, id);
        }
        let Some((computer, id)) = front.last_written() else { return Goes::Page };
        if computer == self.connection.name() {
            return of(&self.connection, front, id);
        }
        self.fleet.every_bar().find(|(name, ..)| *name == computer).map_or(Goes::Page, |(_, route, bar, _)| of(route, bar, id))
    }

    /// Hears of a picture that is taken, and puts one in its place that waits
    /// for it; has the keys of it work in every app, as Settings says.
    pub(super) fn tend_snapping(&mut self, view: View) {
        self.hold_everywhere(view);
        #[cfg(target_os = "linux")]
        if self.main() && crate::picture::asked() {
            // The window its person has before them.
            match windows::in_sight().filter(|there| *there != view) {
                Some(there) => {
                    let _ = windows::tell(there, windows::Word::Do(Box::new(|there, view| there.add_window(view))));
                }
                None => self.add_window(view),
            }
        }
        if let Some((_, answer)) = &self.snapping.taking {
            match answer.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                told => {
                    let Some((goes, _)) = self.snapping.taking.take() else { return };
                    match told.unwrap_or_else(|_| Came::Refused(Refused::Failed(String::new()))) {
                        Came::Files(files) => self.picture_taken(view, goes, files),
                        Came::Refused(refused) => self.no_picture(view, &refused),
                        Came::Lost(why) if why == crate::projects::UNKNOWN => self.picture_lost(view, "Moonship on that computer is of before files went there: the picture did not go."),
                        Came::Lost(why) => self.picture_lost(view, why),
                    }
                }
            }
        }
        self.pictures_land(view);
    }

    fn picture_taken(&mut self, view: View, goes: Goes, files: Files) {
        self.forward(view);
        self.see_windows(view);
        let (route, id, chat) = match goes {
            Goes::Page => return self.picture_on_page(view, files),
            Goes::Chat(route, id) => (route, id, true),
            Goes::Terminal(route, id) => (route, id, false),
        };
        // It closed since: what was taken is not lost with it.
        if !self.bar_at(&route).is_some_and(|bar| bar.ids().contains(&id)) {
            return self.picture_on_page(view, files);
        }
        let computer = route.name().to_owned();
        if let Some(there) = self.window_with(&computer, id) {
            return self.lead(view, there, &computer, move |there, view| there.picture_in(view, there.connection.clone(), id, chat, files));
        }
        self.picture_in(view, route, id, chat, files);
    }

    /// Puts a picture in the field of the chat of a Terminal, or in the
    /// prompt of its agent, and shows it.
    fn picture_in(&mut self, view: View, route: Connection, id: u32, chat: bool, files: Files) {
        self.clear_front(view);
        if chat {
            self.talks.fill(&route, id, Fill { local: files, ..Fill::default() });
            self.visit_terminal(view, &route, id);
            return view.request_frame();
        }
        self.visit_terminal(view, &route, id);
        self.snapping.landing.push(Landing { prompt: Some((route, id)), files, since: Instant::now(), waits: false });
        self.pictures_land(view);
    }

    /// The same on the page of new work, which opens for it.
    fn picture_on_page(&mut self, view: View, files: Files) {
        if !self.starting.writing() && !self.main() {
            return self.have_main(view, false, move |main, view| main.picture_on_page(view, files));
        }
        self.clear_front(view);
        if !self.starting.writing() || self.starting.turns() || self.starting.gives_way() {
            self.new_selected_workspace(view);
        }
        self.snapping.landing.push(Landing { prompt: None, files, since: Instant::now(), waits: false });
        self.pictures_land(view);
    }

    fn pictures_land(&mut self, view: View) {
        for landing in std::mem::take(&mut self.snapping.landing) {
            let stays = self.picture_lands(view, landing);
            self.snapping.landing.extend(stays);
        }
    }

    /// Puts it where it goes, once that is in front; else it is told back.
    fn picture_lands(&mut self, view: View, mut landing: Landing) -> Option<Landing> {
        let there = match &landing.prompt {
            // One that waited brings nothing in front: who looks at another
            // thing by now has it as they come back.
            Some((route, id)) => self.connection.same(route) && (!landing.waits || self.panes.iter().any(|pane| pane.id == *id)),
            None => self.starting.writing() && !self.starting.turns(),
        };
        let gone = |(route, id): &(Connection, u32)| self.bar_at(route).is_some_and(|bar| !bar.ids().contains(id));
        if landing.prompt.as_ref().is_some_and(gone) || !there && !landing.waits && landing.since.elapsed() >= PATIENCE {
            self.toast_failed(view, "The picture did not go into a message: what it was for did not come in front.");
            return None;
        }
        if !there {
            if !landing.waits {
                view.waker().wake_after(Duration::from_millis(100));
            }
            return Some(landing);
        }
        match &landing.prompt {
            Some((_, id)) => {
                let id = *id;
                if self.bar.as_ref().and_then(|bar| bar.terminal_facts(id)).is_some_and(|facts| facts.attention_status() == "blocked") {
                    if !std::mem::replace(&mut landing.waits, true) {
                        self.toast(view, None, "Answer the agent first. The picture goes into its prompt then.", None);
                    }
                    return Some(landing);
                }
                let text = landing.files.iter().map(|path| shell_escaped(path)).collect::<Vec<_>>().join(" ");
                self.hand(view, id, handing::Words { text, notes: None, files: Vec::new() });
            }
            None => {
                if let Some(card) = &mut self.starting.card {
                    card.attach_files(&landing.files);
                }
                self.starting.keep();
            }
        }
        view.request_frame();
        None
    }

    /// There is no picture: why, in front of what was in front. Where macOS
    /// does not allow it Settings has what is to be done.
    fn no_picture(&mut self, view: View, refused: &Refused) {
        if *refused == Refused::NotAllowed && cfg!(target_os = "macos") {
            self.forward(view);
            return self.show_setting(view, "add-a-window-from-every-app");
        }
        if let Some(why) = snap::why(refused) {
            self.picture_lost(view, why);
        }
    }

    fn picture_lost(&mut self, view: View, why: impl Into<String>) {
        self.forward(view);
        self.toast_failed(view, why);
    }

    /// Moonship in front of the app the picture is of.
    fn forward(&mut self, view: View) {
        if self.control {
            self.forwarded += 1;
        } else {
            view.bring_forward();
        }
    }

    pub(super) fn describe_snapping(&self, out: &mut String) {
        if self.snapping.taking.is_some() {
            out.push_str("window-picture taking\n");
        }
    }

    /// Settings' button beside what macOS has still to allow.
    pub(super) fn allow_windows(&mut self, view: View, access: Access) {
        if let Some(place) = snap::allow(access)
            && let Err(why) = native::open_url(place)
        {
            self.toast_failed(view, why);
        }
        view.request_frame();
    }

    /// Has the system give Moonship its keys in every app, or no more. A
    /// window that a test drives takes no key of the computer it runs on.
    fn hold_everywhere(&mut self, view: View) {
        if !self.main() || self.control {
            return;
        }
        let keys = crate::app::shortcuts::now().keys(Command::AddWindow).first().filter(|_| self.settings.window_picture).cloned();
        if keys == self.snapping.keys && (keys.is_none() || self.snapping.told.is_some_and(|at| at.elapsed() < LAYOUT)) {
            return;
        }
        let new = keys != self.snapping.keys;
        let told = desktop::snap::everywhere(keys.as_ref().map(|keys| (keys.key.as_str(), keys.code(), keys.held)), Command::AddWindow as isize);
        self.snapping.told = Some(Instant::now());
        self.snapping.keys = keys;
        if let Err(why) = told
            && new
        {
            let keys = crate::app::shortcuts::label(Command::AddWindow);
            self.toast_failed(view, format!("{keys} works in Moonship alone: {why}. Keyboard Shortcuts has room for other keys."));
        }
    }
}
