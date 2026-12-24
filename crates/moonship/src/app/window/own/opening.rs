//! How a window of its own opens, as somebody asks for one, or by itself as
//! one that was open when Moonship was closed. The main window opens them
//! all. What one is for stays where it is, and in front there, until the new
//! one can show it: where none can open, nothing has moved.
use super::*;
use crate::app::windows::Stands;
use mpsc::TryRecvError;

/// How long a computer has to answer before its window is given up.
const PATIENCE: Duration = Duration::from_secs(5);

/// A window that is asked for: how it stands at first, and what for.
pub(super) struct Wanted {
    pub(super) stands: Stands,
    pub(super) size: (f64, f64),
    /// The window it is asked for in. It opens beside that, which says so
    /// where it cannot.
    pub(super) from: View,
    /// Whether it opens behind the others: nobody asked for it just now.
    pub(super) behind: bool,
    /// Whether the control channel waits for its number.
    pub(super) numbered: bool,
}

/// One on its way.
pub(super) struct Opening {
    wanted: Wanted,
    route: Connection,
    since: Instant,
    /// What it writes to its computer on: that may take its time.
    writer: mpsc::Receiver<std::io::Result<UnixStream>>,
    /// The window, from then on until it shows.
    view: Option<View>,
}

impl Opening {
    pub(super) fn is_for(&self, stands: &Stands) -> bool {
        self.wanted.stands.is(&stands.computer, &stands.holds)
    }
}

impl Viewer {
    /// Opens a window for a project or a workspace of a computer, like this
    /// one, or brings the one that has it forward.
    pub(in crate::app::window) fn open_window(&mut self, view: View, computer: &str, holds: Holds) {
        self.ask_for_window(view, computer, holds, false, false);
    }

    pub(super) fn ask_for_window(&mut self, view: View, computer: &str, holds: Holds, behind: bool, numbered: bool) {
        let Some(bar) = &self.bar else { return };
        let named = self.list_named(computer).and_then(|bar| bar.name_held(&holds)).unwrap_or_default();
        let stands = Stands { computer: computer.to_owned(), name: named, shape: bar.shape_for(&holds), front: None, holds };
        let wanted = Wanted { size: bar.opens_at(&stands.holds), stands, from: view, behind, numbered };
        if self.main() {
            return self.begin_window(view, wanted);
        }
        windows::tell_main(Word::Do(Box::new(move |main, view| main.begin_window(view, wanted))));
    }

    /// The main window's part of that.
    pub(super) fn begin_window(&mut self, view: View, wanted: Wanted) {
        let (computer, holds) = (wanted.stands.computer.as_str(), &wanted.stands.holds);
        let there = windows::with(computer, holds);
        let on_its_way = self.among.opening.iter_mut().find(|opening| opening.is_for(&wanted.stands));
        if wanted.numbered && (there.is_some() || on_its_way.is_some()) {
            return reply(Err("it has a window of its own".into()));
        }
        if let Some(there) = there {
            return windows::bring_forward(there, self.control);
        }
        // Asked for twice, it is the same one.
        if let Some(on_its_way) = on_its_way {
            on_its_way.wanted.behind &= wanted.behind;
            return;
        }
        let Some(route) = self.way_to(computer) else { return self.not_opened(view, wanted, None) };
        let (tx, writer) = mpsc::channel();
        let (line, waker) = (route.clone(), view.waker());
        let begun = std::thread::Builder::new().name("own-window".into()).spawn(move || {
            if tx.send(line.stream(false)).is_ok() {
                waker.wake();
            }
        });
        if let Err(e) = begun {
            return self.not_opened(view, wanted, Some(e.to_string()));
        }
        view.waker().wake_after(PATIENCE + Duration::from_millis(1));
        self.among.opening.push(Opening { wanted, route, since: Instant::now(), writer, view: None });
    }

    fn way_to(&self, computer: &str) -> Option<Connection> {
        if self.connection.name() == computer {
            return Some(self.connection.clone());
        }
        self.fleet.every_bar().find(|(name, ..)| *name == computer).map(|(_, route, ..)| route.clone())
    }

    /// Goes on with those on their way, at each wake of the main window.
    pub(super) fn tend_openings(&mut self, view: View) {
        for mut opening in std::mem::take(&mut self.among.opening) {
            let late = opening.since.elapsed() >= PATIENCE;
            let failed = match opening.view {
                // It has what it is for, or it closed meanwhile.
                Some(own) if !windows::awaits(own) => continue,
                Some(own) if late && !windows::given(own) => {
                    if windows::tell(own, Word::Close { asked: false }).is_ok() {
                        own.hear();
                    }
                    None
                }
                Some(_) => {
                    self.among.opening.push(opening);
                    continue;
                }
                None => match opening.writer.try_recv() {
                    Ok(Ok(writer)) => match self.open_own(&opening.wanted, opening.route.clone(), writer) {
                        Ok(own) => {
                            opening.view = Some(own);
                            self.among.opening.push(opening);
                            continue;
                        }
                        Err(reason) => Some(reason),
                    },
                    Err(TryRecvError::Empty) if !late => {
                        self.among.opening.push(opening);
                        continue;
                    }
                    Ok(Err(_)) | Err(_) => None,
                },
            };
            self.not_opened(view, opening.wanted, failed);
        }
    }

    /// Opens the window, out of sight until it has what it is for.
    fn open_own(&mut self, wanted: &Wanted, route: Connection, writer: UnixStream) -> Result<View, String> {
        let Wanted { stands, size, from, behind, numbered } = wanted;
        let told = sidebar::Shared::default();
        let mut bar = Bar::new(told.clone()).holding(stands.holds.clone());
        bar.away = route.remote();
        bar.groups_changed(route.name(), vec![group(&route)]);
        bar.take_shape(stands.shape);
        let mode = if self.control { Mode::Control } else { Mode::Normal };
        let (window, _, waker, _) = open(mode, *size, Role::Own, writer, route.clone(), Some(bar), |_, _, _| Vec::new())?;
        if desktop::browser::available() {
            window.view().browser("bind")?;
        }
        // Where it was left, for what it holds: never in a test, which must
        // leave the user's defaults alone.
        if !self.control && !window.remember_frame(&apart::frame_name(route.name(), &stands.holds))? {
            window.stand_beside(*from);
        }
        let (own, line) = (window.view(), route.line(&waker));
        let number = windows::add(window, line.clone(), stands.clone(), *behind);
        std::thread::spawn(move || sidebar::follow(&told, &line, false));
        if *numbered {
            reply_text(&number.to_string());
        }
        Ok(own)
    }

    /// None opened: that is said where it was asked for, with the reason, or
    /// that its computer does not answer. What it was for is where it was.
    fn not_opened(&mut self, view: View, wanted: Wanted, reason: Option<String>) {
        let Stands { computer, holds, .. } = &wanted.stands;
        windows::stays_away(computer, holds);
        windows::show_main(self.control);
        let reason = reason.unwrap_or_else(|| format!("{} does not answer", called(computer)));
        let words = format!("Could not open a window: {reason}");
        if wanted.numbered {
            return reply(Err(words));
        }
        let say = move |there: &mut Viewer, view| there.toast_failed(view, words);
        if wanted.from == view {
            say(self, view);
        } else if let Err(Word::Do(say)) = windows::tell(wanted.from, Word::Do(Box::new(say))) {
            say(self, view);
        }
    }

    /// What is typed is for the window that was given what was in front here
    /// until that one has the keys. What is left for this one.
    pub(in crate::app::window) fn typed_here(&mut self, view: View, event: Event) -> Option<Event> {
        let Some((there, since)) = self.among.handed else { return Some(event) };
        let typed = matches!(event, Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. });
        if typed && (windows::awaits(there) || since.elapsed() < HANDS_ON) {
            if let Err(Word::Do(press)) = windows::tell(there, Word::Do(Box::new(move |there, view| there.handle(view, event)))) {
                press(self, view);
            }
            return None;
        }
        if typed || matches!(event, Event::Focus(_)) || matches!(&event, Event::Mouse(mouse) if mouse.kind == MouseKind::Down) {
            self.among.handed = None;
        }
        Some(event)
    }
}
