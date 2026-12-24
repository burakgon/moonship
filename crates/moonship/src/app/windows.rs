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
use super::connection::Line;
use super::sidebar::Holds;
use crate::notifications::Read;
use crate::settings::Settings;
use desktop::window::{App, View, Window};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;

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
    /// A person asks for this Terminal, which it has: it is to show it.
    Go(u32),
    /// And for what this notification tells of.
    Told(Box<Read>),
    /// The settings are others now.
    Settings,
    /// To the main one: a window of its own came to the front.
    Front,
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
}

thread_local! {
    static REGISTER: RefCell<Register> = RefCell::default();
}

impl Register {
    fn add(&mut self, view: View, window: Option<(Window, Line)>, computer: &str, holds: Holds) -> u32 {
        self.came += 1;
        self.open.push(Known { number: self.came, view, window, computer: computer.to_owned(), holds, shows: Vec::new(), visible: None, words: Vec::new() });
        self.came
    }

    fn known(&mut self, view: View) -> Option<&mut Known> {
        self.open.iter_mut().find(|known| known.view == view)
    }
}

/// The program has its first window.
pub fn begin(app: App, view: View, settings: Settings, secure: bool) {
    REGISTER.with_borrow_mut(|register| {
        (register.app, register.settings, register.secure) = (Some(app), settings, secure);
        register.add(view, None, "", Holds::Everything);
    });
}

/// Another window is open, with what it holds of a computer: the others,
/// which do not have that any more, are woken. Its number.
pub fn add(window: Window, line: Line, holds: Holds) -> u32 {
    let (view, computer) = (window.view(), line.route.name().to_owned());
    let number = REGISTER.with_borrow_mut(|register| register.add(view, Some((window, line)), &computer, holds));
    wake_all();
    number
}

/// A window of its own closes: the others know of it no more, and have what
/// it held. It closes in the middle of an event of its own, so the main one
/// takes it down as it wakes ([`closed`]).
pub fn close(view: View) {
    let gone = REGISTER.with_borrow_mut(|register| {
        register.keys = register.keys.filter(|front| *front != view);
        let gone = register.open.extract_if(.., |known| known.view == view && known.window.is_some());
        let before = register.closed.len();
        register.closed.extend(gone);
        register.closed[before..].iter().filter_map(|known| known.window.as_ref()).map(|(_, line)| line.clone()).collect::<Vec<_>>()
    });
    gone.iter().for_each(Line::end);
    wake_all();
}

/// The windows that closed, each with its computer and what it held: they go
/// as the caller lets go of them.
pub fn closed() -> Vec<(Window, String, Holds)> {
    let gone = REGISTER.with_borrow_mut(|register| std::mem::take(&mut register.closed));
    gone.into_iter().filter_map(|known| Some((known.window?.0, known.computer, known.holds))).collect()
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

/// What the windows of their own hold of a computer.
pub fn held(computer: &str) -> Vec<Holds> {
    REGISTER.with_borrow(|register| {
        let own = register.open.iter().filter(|known| known.window.is_some() && known.computer == computer);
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

/// Tells a window something.
pub fn tell(view: View, word: Word) {
    let known = REGISTER.with_borrow_mut(|register| register.known(view).map(|known| known.words.push(word)).is_some());
    if known {
        view.waker().wake();
    }
}

/// Tells the main window something.
pub fn tell_main(word: Word) {
    if let Some(main) = with("", &Holds::Everything) {
        tell(main, word);
    }
}

/// Tells each window but this one something.
pub fn tell_others(view: View, word: impl Fn() -> Word) {
    for other in views().into_iter().filter(|other| *other != view) {
        tell(other, word());
    }
}

/// What the others told a window since it asked last, in the order they did.
pub fn words(view: View) -> Vec<Word> {
    REGISTER.with_borrow_mut(|register| register.known(view).map(|known| std::mem::take(&mut known.words)).unwrap_or_default())
}

/// The windows for the control channel, a line each: its number, its
/// computer, what it holds, whether it has the keys, the Terminals that show
/// in it, and its title.
pub fn describe() -> String {
    let known: Vec<(View, String)> = REGISTER.with_borrow(|register| {
        let line = |known: &Known| {
            let holds = match &known.holds {
                Holds::Everything => "everything".to_owned(),
                Holds::Project(folder) => format!("project {folder}"),
                Holds::Workspace(id) => format!("workspace {id}"),
            };
            let keys = if register.keys == Some(known.view) { " keys" } else { "" };
            let shows: String = known.shows.iter().map(|id| format!(" {id}")).collect();
            (known.view, format!("window {} {} {holds}{keys} shows{shows}", known.number, known.computer))
        };
        register.open.iter().map(line).collect()
    });
    known.into_iter().map(|(view, line)| format!("{line} title {}\n", view.window_title())).collect()
}
