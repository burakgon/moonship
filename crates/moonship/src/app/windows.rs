//! What each window has of its own outside its `Viewer`. The parts that draw
//! a window remember its last picture by themselves, as which button its
//! menu opened from and where a control stood, for the press that comes
//! next. They keep that in an [`Each`]: another window's picture never
//! takes its place.
//!
//! And what the windows are to each other. One of them is the main one: it
//! has the list of everything, and does what is done once in the program.
//! Each tells here what one sees in it, and hears here what another has to
//! tell it.
use super::connection::{Connection, Line};
use super::sidebar::Holds;
use super::window::Part;
use crate::notifications::Read;
use crate::settings::Settings;
use desktop::window::{App, View, Window};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// All that a window has so. Its `Viewer` holds it, and it goes with that.
#[derive(Clone, Default)]
pub struct Own(Rc<RefCell<Vec<Kept>>>);

/// The value of one [`Each`], by the place of its byte.
type Kept = (usize, Rc<dyn Any>);

thread_local! {
    /// What the window at hand has: nobody's where none is, as before the
    /// first opens.
    static HERE: RefCell<Own> = RefCell::default();
}

/// Has a window at hand for as long as this lives, and after it the one that
/// was before: one window can hear something in the middle of another's
/// event.
pub struct Here(Own);

#[must_use]
pub fn enter(own: &Own) -> Here {
    Here(HERE.replace(own.clone()))
}

impl Drop for Here {
    fn drop(&mut self) {
        HERE.replace(std::mem::take(&mut self.0));
    }
}

/// A value that every window has one of, a `static` where another would be a
/// `thread_local!`. It is never held over a call that gives a window an
/// event. The byte gives each a place in memory that no other has.
pub struct Each<T>(u8, PhantomData<fn() -> T>);

impl<T: Default + 'static> Each<T> {
    pub const fn new() -> Each<T> {
        Each(0, PhantomData)
    }

    /// Does something with the value of the window at hand.
    pub fn with<R>(&'static self, act: impl FnOnce(&T) -> R) -> R {
        let (own, place) = (HERE.with_borrow(Own::clone), std::ptr::from_ref(&self.0) as usize);
        let kept = own.0.borrow().iter().find(|(at, _)| *at == place).map(|(_, value)| value.clone());
        let value = kept.unwrap_or_else(|| {
            let first: Rc<dyn Any> = Rc::new(T::default());
            own.0.borrow_mut().push((place, first.clone()));
            first
        });
        act(value.downcast_ref().expect("a value is kept by its own place"))
    }
}

impl<T: Copy + Default + 'static> Each<Cell<T>> {
    pub fn get(&'static self) -> T {
        self.with(Cell::get)
    }

    pub fn set(&'static self, value: T) {
        self.with(|kept| kept.set(value));
    }
}

/// What a window is in its program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The one the App opens with. What is done once in the program is its
    /// to do, whichever window is in front: it calls the person, counts on
    /// the Dock, keeps Moonship new and looks after the computers.
    Main,
    /// Onto one Terminal alone, in a program of its own.
    One,
    /// Of a project or of a workspace, beside the main one.
    Own,
}

/// What one window has to tell another, which hears it at its next wake.
pub enum Word {
    /// A person asks for this Terminal of a computer, which it has: it is to
    /// show it.
    Go(Connection, u32),
    /// And for what this notification of a computer tells of.
    Told(String, Box<Read>),
    /// The settings are others now.
    Settings,
    /// To the main one: a window of its own came to the front.
    Front,
    /// Another one listens to a person who talks now: there is one
    /// microphone.
    Hush,
    /// A page an agent opened, whose Terminal this one has.
    Page(u32),
    /// This window is open for what it has, and is to be given that.
    Give(View),
    /// What a window had of what this one has from now on. `asked` where it
    /// opened for that and waits for it.
    Part { from: View, part: Box<Part>, asked: bool },
    /// A line of the control channel is for it.
    Say(String),
}

/// A window that is open, as the others know it.
struct Known {
    /// How the control channel calls it.
    number: u32,
    view: View,
    /// The window of one of its own, and what it hears its computer by:
    /// none of the first, which who opened it has.
    window: Option<(Window, Line)>,
    /// The computer it shows.
    computer: String,
    holds: Holds,
    /// The project its workspace is of, by its folder.
    project: Option<String>,
    /// Whether it knows its computer's list: until then what it is for is
    /// still where it was.
    ready: bool,
    /// Whether that is on its way to it.
    awaits: bool,
    /// The Terminals that show in it.
    shows: Vec<u32>,
    /// Whether it is on the screen, as a test has it: none where the system
    /// is asked.
    visible: Option<bool>,
    words: Vec<Word>,
}

/// The windows of the program, and what it has once for all of them.
///
/// It is never borrowed while a window is called, nor while one goes: the
/// system can tell another window something in the middle of that, and what
/// that does comes here again. What is needed is copied out first.
#[derive(Default)]
struct Register {
    app: Option<App>,
    /// The settings, as the main window applied them last.
    settings: Settings,
    /// Secure Keyboard Entry is on.
    secure: bool,
    /// Those that are open, in the order they came, the first of all first.
    open: Vec<Known>,
    /// Those that closed and are still to be taken down.
    closed: Vec<Known>,
    /// How many came so far.
    came: u32,
    /// The one with the keys: none while another program has them.
    keys: Option<View>,
    /// In a test, which words wait for as long as a file is there: what
    /// comes from another window, or that it is asked for.
    held_back: Option<(bool, PathBuf)>,
}

thread_local! {
    static REGISTER: RefCell<Register> = RefCell::default();
}

impl Register {
    fn add(&mut self, view: View, window: Option<(Window, Line)>, computer: &str, holds: Holds) -> u32 {
        self.came += 1;
        let ready = window.is_none();
        self.open.push(Known { number: self.came, view, window, computer: computer.to_owned(), holds, project: None, ready, awaits: !ready, shows: Vec::new(), visible: None, words: Vec::new() });
        self.came
    }

    fn known(&mut self, view: View) -> Option<&mut Known> {
        self.open.iter_mut().find(|known| known.view == view)
    }

    /// The window that has what this one is for while this one does not: of
    /// a workspace that of its project, else the main one.
    fn instead_of(&mut self, one: &Known) -> Option<&mut Known> {
        let shared = |known: &Known| {
            known.ready && known.computer == one.computer && matches!((&one.holds, &known.holds), (Holds::Workspace(_), Holds::Project(root)) if one.project.as_ref() == Some(root))
        };
        let at = self.open.iter().position(shared).or_else(|| self.open.iter().position(|known| known.holds == Holds::Everything))?;
        self.open.get_mut(at)
    }
}

/// The program has its first window.
pub fn begin(app: App, view: View, settings: Settings, secure: bool) {
    REGISTER.with_borrow_mut(|register| {
        (register.app, register.settings, register.secure) = (Some(app), settings, secure);
        register.add(view, None, "", Holds::Everything);
    });
}

/// Another window is open, for this of a computer. That stays where it is
/// until this one can take it ([`ready`]). Its number.
pub fn add(window: Window, line: Line, holds: Holds) -> u32 {
    let (view, computer) = (window.view(), line.route.name().to_owned());
    REGISTER.with_borrow_mut(|register| register.add(view, Some((window, line)), &computer, holds))
}

/// A window of its own knows its computer's list by now, and with it the
/// `project` of its workspace. Told once: from here on the others know that
/// it has what it holds, and the one that had it is to give it.
pub fn ready(view: View, project: Option<String>) {
    let begins = REGISTER.with_borrow_mut(|register| {
        let Some(at) = register.open.iter().position(|known| known.view == view && !known.ready) else { return false };
        let mut known = register.open.remove(at);
        (known.project, known.ready) = (project, true);
        if let Some(has) = register.instead_of(&known) {
            has.words.push(Word::Give(view));
        }
        register.open.insert(at, known);
        true
    });
    if begins {
        wake_all();
    }
}

/// What a window that was asked for is to be given, and the way to its
/// computer: none once it closed.
pub fn wants(view: View) -> Option<(Connection, Holds)> {
    REGISTER.with_borrow(|register| {
        let known = register.open.iter().find(|known| known.view == view)?;
        Some((known.window.as_ref()?.1.route.clone(), known.holds.clone()))
    })
}

/// Whether what a window is for is still on its way to it.
pub fn awaits(view: View) -> bool {
    REGISTER.with_borrow(|register| register.open.iter().any(|known| known.view == view && known.awaits))
}

/// A window of its own closes: the others know of it no more. `part` is what
/// it had, which another has from now on; and so is what it was told and did
/// not hear yet. It closes in the middle of an event of its own, so the main
/// one takes it down once it is empty ([`closed`]). How many lines of the
/// control channel nobody answers.
pub fn close(view: View, part: Part) -> usize {
    let Some((line, heir, unheard)) = REGISTER.with_borrow_mut(|register| {
        register.keys = register.keys.filter(|front| *front != view);
        let at = register.open.iter().position(|known| known.view == view && known.window.is_some())?;
        let mut gone = register.open.remove(at);
        let (words, own): (Vec<Word>, Vec<Word>) =
            std::mem::take(&mut gone.words).into_iter().partition(|word| matches!(word, Word::Go(..) | Word::Told(..) | Word::Page(_) | Word::Give(_) | Word::Part { .. }));
        let heir = register.instead_of(&gone).map(|heir| {
            heir.words.push(Word::Part { from: view, part: Box::new(part), asked: false });
            heir.words.extend(words.into_iter().map(|word| match word {
                Word::Part { from, part, .. } => Word::Part { from, part, asked: false },
                word => word,
            }));
            heir.view
        });
        let line = gone.window.as_ref().map(|(_, line)| line.clone());
        register.closed.push(gone);
        Some((line, heir, own.iter().filter(|word| matches!(word, Word::Say(_))).count()))
    }) else {
        return 0;
    };
    line.iter().for_each(Line::end);
    // What was begun in it and still goes on wakes the one that has it now.
    if let Some(heir) = heir {
        view.hand_wakes(heir);
    }
    wake_all();
    unheard
}

/// The windows that closed and have nothing any more: they go as the caller
/// lets go of them.
pub fn closed() -> Vec<Window> {
    REGISTER.with_borrow_mut(|register| {
        let waits: Vec<View> = register.open.iter().flat_map(|known| &known.words).filter_map(|word| if let Word::Part { from, .. } = word { Some(*from) } else { None }).collect();
        let gone: Vec<Known> = register.closed.extract_if(.., |known| !waits.contains(&known.view)).collect();
        gone.into_iter().filter_map(|known| Some(known.window?.0)).collect()
    })
}

/// The program ends, and with it the windows that are open yet.
pub fn end() {
    let left = REGISTER.take();
    drop(left);
}

fn views() -> Vec<View> {
    REGISTER.with_borrow(|register| register.open.iter().map(|known| known.view).collect())
}

fn wake_all() {
    views().into_iter().for_each(|view| view.waker().wake());
}

/// The application, once it has a window.
pub fn app() -> Option<App> {
    REGISTER.with_borrow(|register| register.app)
}

/// The settings a window of its own has: those of the main one, which alone
/// watches the file and says which lines it does not understand.
pub fn settings() -> Settings {
    REGISTER.with_borrow(|register| register.settings.clone())
}

/// The main window applied these, and the others are to.
pub fn set_settings(view: View, settings: &Settings) {
    REGISTER.with_borrow_mut(|register| register.settings.clone_from(settings));
    tell_others(view, || Word::Settings);
}

/// Whether Secure Keyboard Entry is on, for whichever window has the keys.
pub fn secure() -> bool {
    REGISTER.with_borrow(|register| register.secure)
}

/// Turns it on or off. Each of the windows given back has a menu that says
/// so.
pub fn set_secure(on: bool) -> Vec<View> {
    REGISTER.with_borrow_mut(|register| register.secure = on);
    views()
}

/// What the windows of their own hold of a computer, for the list of the one
/// that asks: what this one is still to give another it has yet.
pub fn held(asks: View, computer: &str) -> Vec<Holds> {
    REGISTER.with_borrow(|register| {
        let gives = |to: View| register.open.iter().any(|known| known.view == asks && known.words.iter().any(|word| matches!(word, Word::Give(view) if *view == to)));
        let own = register.open.iter().filter(|known| known.window.is_some() && known.ready && known.computer == computer && !gives(known.view));
        own.map(|known| known.holds.clone()).collect()
    })
}

/// The window that holds this of a computer. The main one has everything,
/// of each.
pub fn with(computer: &str, holds: &Holds) -> Option<View> {
    REGISTER.with_borrow(|register| {
        let has = |known: &&Known| known.holds == *holds && (*holds == Holds::Everything || known.computer == computer);
        register.open.iter().find(has).map(|known| known.view)
    })
}

/// The window the control channel calls by this number.
pub fn numbered(number: u32) -> Option<View> {
    REGISTER.with_borrow(|register| register.open.iter().find(|known| known.number == number).map(|known| known.view))
}

/// A window says what one sees in it: Terminals of a computer. A test says
/// too whether it is on the screen.
pub fn shows(view: View, visible: Option<bool>, computer: &str, terminals: impl Iterator<Item = u32>) {
    REGISTER.with_borrow_mut(|register| {
        let Some(known) = register.known(view) else { return };
        known.visible = visible;
        if known.computer != computer {
            computer.clone_into(&mut known.computer);
        }
        known.shows.clear();
        known.shows.extend(terminals);
    });
}

/// A window got the keys, or lost them. One that lost them speaks for itself
/// alone: the one that has them now may have said so before.
pub fn keys(view: View, has: bool) {
    REGISTER.with_borrow_mut(|register| match has {
        true => register.keys = Some(view),
        false => register.keys = register.keys.filter(|front| *front != view),
    });
}

/// The window in front, as [`front`] tells of it.
pub struct Front {
    pub view: View,
    pub computer: String,
    pub holds: Holds,
    /// The Terminals that show in it.
    pub shows: Vec<u32>,
}

impl Front {
    /// Whether it has what is in the window that holds this of a computer:
    /// an agent there needs no more than its sound. The main one's list
    /// tells of every window's.
    pub fn has(&self, computer: &str, window: Option<&Holds>) -> bool {
        self.holds == Holds::Everything || self.computer == computer && window == Some(&self.holds)
    }
}

/// The window a person has before them, with the keys and on the screen:
/// none while Moonship is behind another program.
pub fn front() -> Option<Front> {
    let (front, visible) = REGISTER.with_borrow(|register| {
        let known = register.open.iter().find(|known| register.keys == Some(known.view))?;
        let front = Front { view: known.view, computer: known.computer.clone(), holds: known.holds.clone(), shows: known.shows.clone() };
        Some((front, known.visible))
    })?;
    visible.unwrap_or_else(|| front.view.on_screen()).then_some(front)
}

/// The Terminals of a computer a person has before them: an agent there that
/// comes to need them rings nowhere.
pub fn seen(computer: &str) -> Vec<u32> {
    front().filter(|front| front.computer == computer).map(|front| front.shows).unwrap_or_default()
}

/// Brings a window forward, with the keys. A test's window never comes to
/// the screen, so there the windows are told what the system would say.
pub fn bring_forward(view: View, tested: bool) {
    if !tested {
        return view.bring_forward();
    }
    let before = REGISTER.with_borrow(|register| register.keys).filter(|before| *before != view);
    if let Some(before) = before {
        before.focus(false);
    }
    view.focus(true);
}

/// Tells a window something: one that closed cannot hear it, and the word is
/// given back.
pub fn tell(view: View, word: Word) -> Result<(), Word> {
    REGISTER.with_borrow_mut(|register| match register.known(view) {
        Some(known) => {
            known.words.push(word);
            Ok(())
        }
        None => Err(word),
    })?;
    view.waker().wake();
    Ok(())
}

/// Tells the main window something.
pub fn tell_main(word: Word) {
    if let Some(main) = with("", &Holds::Everything) {
        let _ = tell(main, word);
    }
}

/// Tells each window but this one something.
pub fn tell_others(view: View, word: impl Fn() -> Word) {
    for other in views().into_iter().filter(|other| *other != view) {
        let _ = tell(other, word());
    }
}

/// The next thing the others told a window, in the order they did. What is
/// about its Terminals waits for as long as those are on their way to it.
pub fn word(view: View) -> Option<Word> {
    let (word, later) = REGISTER.with_borrow_mut(|register| {
        let held_back = register.held_back.as_ref().filter(|(_, file)| file.exists()).map(|(parts, _)| *parts);
        let Some(known) = register.known(view) else { return (None, false) };
        let (mut waits, mut later) = (known.awaits, false);
        let at = known.words.iter().position(|word| match word {
            Word::Settings | Word::Front | Word::Hush | Word::Say(_) => true,
            Word::Part { .. } | Word::Give(_) if held_back == Some(matches!(word, Word::Part { .. })) => {
                (waits, later) = (true, true);
                false
            }
            // Those of windows that closed are not what it opened for.
            Word::Part { .. } => true,
            Word::Go(..) | Word::Told(..) | Word::Page(_) | Word::Give(_) => !waits,
        });
        let word = at.map(|at| known.words.remove(at));
        known.awaits &= !matches!(word, Some(Word::Part { asked: true, .. }));
        (word, later)
    });
    if later {
        view.waker().wake_after(Duration::from_millis(10));
    }
    word
}

/// For a test: the parts that go from window to window, or the asking for
/// them, wait for as long as a file is there.
pub fn hold_back(parts: bool, file: PathBuf) {
    REGISTER.with_borrow_mut(|register| register.held_back = Some((parts, file)));
}

/// The windows for the control channel, a line each: its number, its
/// computer, what it holds, whether that is still on its way to it, whether
/// it has the keys, the Terminals that show in it, and its title.
pub fn describe() -> String {
    let known: Vec<(View, String)> = REGISTER.with_borrow(|register| {
        let line = |known: &Known| {
            let holds = match &known.holds {
                Holds::Everything => "everything".to_owned(),
                Holds::Project(folder) => format!("project {folder}"),
                Holds::Workspace(id) => format!("workspace {id}"),
            };
            let keys = if known.awaits { " awaits" } else if register.keys == Some(known.view) { " keys" } else { "" };
            let shows: String = known.shows.iter().map(|id| format!(" {id}")).collect();
            (known.view, format!("window {} {} {holds}{keys} shows{shows}", known.number, known.computer))
        };
        register.open.iter().map(line).collect()
    });
    known.into_iter().map(|(view, line)| format!("{line} title {}\n", view.window_title())).collect()
}
