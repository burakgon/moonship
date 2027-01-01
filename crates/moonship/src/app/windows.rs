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
mod stands;
pub use stands::{InFront, Stands};

use super::connection::{Connection, Line};
use super::kept::Lines;
use super::question::Tone;
use super::sidebar::{Holds, Open, Shape};
use super::window::{Part, Viewer};
use crate::notifications::Read;
use crate::settings::Settings;
use desktop::window::{App, View, Window};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::fs::File;
use std::marker::PhantomData;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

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
    /// Another one listens to a person who talks now, or reads to them:
    /// there is one microphone, and they have two ears for one voice.
    Hush,
    /// A page an agent opened, whose Terminal this one has.
    Page(u32),
    /// What a person pressed in another window is for this one to do.
    Do(Press),
    /// To the main one: a person has this computer connected again, or has
    /// this one's Keeper begun, in the window that asks, which is told why
    /// where that cannot be.
    Connect(String, View),
    /// This computer's Keeper ended, and another brought the tabs back: this
    /// window, which a person has before them, is to say what that means.
    Ended(Vec<(Tone, String)>),
    /// This window is open for what it has, and is to be given that.
    Give(View),
    /// What a window had of what this one has from now on. `asked` where it
    /// opened for that and waits for it.
    Part { from: View, part: Box<Part>, asked: bool },
    /// It is to close. What it has goes where it was before; to the main
    /// window, and in front there, where it is `asked` for there.
    Close { asked: bool },
    /// A line of the control channel is for it.
    Say(String),
}

/// What a press does, in the window that is told of it.
pub type Press = Box<dyn FnOnce(&mut Viewer, View)>;

/// A window that is open, as the others know it.
struct Known {
    /// How the control channel calls it.
    number: u32,
    view: View,
    /// The window of one of its own, and what it hears its computer by:
    /// none of the first, which who opened it has.
    window: Option<(Window, Line)>,
    /// What it hears that by on another way there, which it is to go over
    /// to.
    next: Option<Line>,
    /// The computer it shows.
    computer: String,
    holds: Holds,
    /// The project its workspace is of, by its folder.
    project: Option<String>,
    /// Whether it knows its computer's list: until then what it is for is
    /// still where it was.
    ready: bool,
    /// Whether that is on its way to it: it does not show before.
    awaits: bool,
    /// Whether it shows behind the others then: one that comes back, which
    /// nobody asked for just now.
    behind: bool,
    /// Of a project's: the workspaces of it that were taken back into the
    /// main window, by their ids.
    back: Vec<String>,
    /// Whether it was closed while others are open. The main one alone goes
    /// on so, out of sight.
    away: bool,
    /// How it stands, as it said last, for it to be there again at the next
    /// start: none of the main one before it said so.
    stands: Option<Stands>,
    /// What there is in it to lose as Moonship quits.
    at_stake: AtStake,
    /// The Terminals that show in it.
    shows: Vec<u32>,
    /// Whether it is on the screen, as a test has it: none where the system
    /// is asked.
    visible: Option<bool>,
    words: Vec<Word>,
}

/// What the main window knows of the computers. It alone looks after them,
/// and the windows of their own go by the same ways.
#[derive(Default, PartialEq)]
pub struct Reach {
    /// The way to each: to the one in front there whether it answers or not,
    /// and to the others that do.
    pub ways: Vec<Connection>,
    /// The saved ones, and whether each is connected.
    pub saved: Vec<(String, bool)>,
    /// What it says of this computer's Keeper once that ended, and whether a
    /// person is to have another begun.
    pub ended: Option<(&'static str, bool)>,
}

impl Reach {
    /// The way to a computer: none that was left meanwhile.
    fn way(&self, computer: &str) -> Option<&Connection> {
        self.ways.iter().find(|way| way.name() == computer && !way.retired())
    }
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
    /// When a person pressed, typed or scrolled in one of them last.
    used: Option<Instant>,
    reach: Reach,
    /// Those that were open when Moonship was closed and are not yet again,
    /// and whether one could not open: then it waits for the next start.
    returning: Vec<(Stands, bool)>,
    /// What the main one had in front then, until it is so again.
    had_in_front: Option<InFront>,
    kept: OnDisk,
    /// In a test, which words wait for as long as a file is there: what
    /// comes from another window, or that it is asked for.
    held_back: Option<(bool, PathBuf)>,
}

thread_local! {
    static REGISTER: RefCell<Register> = RefCell::default();
}

impl Register {
    fn add(&mut self, view: View, window: Option<(Window, Line)>, computer: &str, holds: Holds, behind: bool) -> u32 {
        self.came += 1;
        super::kept::wakes(view.waker());
        let ready = window.is_none();
        self.open.push(Known {
            number: self.came,
            view,
            window,
            next: None,
            computer: computer.to_owned(),
            holds,
            project: None,
            ready,
            awaits: !ready,
            behind,
            back: Vec::new(),
            away: false,
            stands: None,
            at_stake: AtStake::default(),
            shows: Vec::new(),
            visible: None,
            words: Vec::new(),
        });
        self.came
    }

    fn known(&mut self, view: View) -> Option<&mut Known> {
        self.open.iter_mut().find(|known| known.view == view)
    }

    /// The window that has what this one is for while this one does not: of
    /// a workspace that of its project, unless it was taken back from there,
    /// else the main one.
    fn instead_of(&mut self, one: &Known) -> Option<&mut Known> {
        let shared = |known: &Known| {
            known.ready && known.computer == one.computer && matches!((&one.holds, &known.holds), (Holds::Workspace(id), Holds::Project(root)) if one.project.as_ref() == Some(root) && !known.back.contains(id))
        };
        let at = self.open.iter().position(shared).or_else(|| self.open.iter().position(|known| known.holds == Holds::Everything))?;
        self.open.get_mut(at)
    }

    /// The main window has a workspace again that its project's window had.
    fn take_back(&mut self, computer: &str, root: &str, id: &str) {
        for known in self.open.iter_mut().filter(|known| known.computer == computer && matches!(&known.holds, Holds::Project(of) if of == root)) {
            known.back.push(id.to_owned());
        }
    }
}

/// The program has its first window.
pub fn begin(app: App, view: View, settings: Settings, secure: bool) {
    REGISTER.with_borrow_mut(|register| {
        (register.app, register.settings, register.secure) = (Some(app), settings, secure);
        register.add(view, None, "", Holds::Everything, false);
    });
}

/// Another window is open, for this of a computer. That stays where it is
/// until this one can take it ([`ready`]), and it does not show before:
/// `behind` the others then, where it comes back by itself. Its number.
pub fn add(window: Window, line: Line, stands: Stands, behind: bool) -> u32 {
    let view = window.view();
    REGISTER.with_borrow_mut(|register| {
        let number = register.add(view, Some((window, line)), &stands.computer, stands.holds.clone(), behind);
        if let Some(known) = register.known(view) {
            known.stands = Some(stands);
        }
        number
    })
}

/// Somebody asked for a window that is on its way: it comes in front.
fn wanted(view: View) {
    REGISTER.with_borrow_mut(|register| {
        if let Some(known) = register.known(view) {
            known.behind = false;
        }
    });
}

/// A window of its own has what it is for, and shows from now on: with the
/// keys, or behind the main one where it came back by itself. A test's
/// never comes to the screen.
pub fn show(view: View, tested: bool) {
    let behind = REGISTER.with_borrow(|register| {
        let known = register.open.iter().find(|known| known.view == view)?;
        register.open.iter().find(|main| known.behind && main.window.is_none()).map(|main| main.view)
    });
    match behind {
        None if tested => bring_forward(view, true),
        None => view.show(),
        Some(_) if tested => {}
        Some(main) => view.show_behind(main),
    }
}

/// Whether one that is on its way comes in front, with the keys.
pub fn comes_in_front(view: View) -> bool {
    REGISTER.with_borrow(|register| register.open.iter().any(|known| known.view == view && known.awaits && !known.behind))
}

/// A window of its own knows its computer's list by now, and with it the
/// `project` of its workspace, whose folder can move later. The first time
/// the others know from here on that it has what it holds, and the one that
/// had it is to give it.
pub fn ready(view: View, project: Option<String>) {
    let begins = REGISTER.with_borrow_mut(|register| {
        let Some(at) = register.open.iter().position(|known| known.view == view) else { return false };
        if register.open[at].ready {
            if project.is_some() {
                register.open[at].project = project;
            }
            return false;
        }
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

/// The folder of a window's project moved: it holds that where it is now.
pub fn go_along(view: View, to: Holds) {
    REGISTER.with_borrow_mut(|register| {
        if let Some(known) = register.known(view) {
            known.holds = to;
        }
    });
    wake_all();
}

/// What a window that was asked for is to be given, and the way to its
/// computer: none once it closed.
pub fn wants(view: View) -> Option<(Connection, Holds)> {
    REGISTER.with_borrow(|register| {
        let known = register.open.iter().find(|known| known.view == view)?;
        Some((known.window.as_ref()?.1.route.clone(), known.holds.clone()))
    })
}

/// What the main window knows of the computers now, for the windows of their
/// own: they hear it where it is other than before.
pub fn reach(reach: impl FnOnce() -> Reach) {
    let own: Vec<View> = REGISTER.with_borrow(|register| register.open.iter().filter(|known| known.window.is_some()).map(|known| known.view).collect());
    if own.is_empty() {
        return;
    }
    let reach = reach();
    if REGISTER.with_borrow_mut(|register| std::mem::replace(&mut register.reach, reach) != register.reach) {
        own.into_iter().for_each(|view| view.waker().wake());
    }
}

/// The way to a computer, as the main window has it.
pub fn way(computer: &str) -> Option<Connection> {
    REGISTER.with_borrow(|register| register.reach.way(computer).cloned())
}

/// The ways to all computers that answer, as the main window has them.
pub fn ways() -> Vec<Connection> {
    REGISTER.with_borrow(|register| register.reach.ways.iter().filter(|way| !way.stale()).cloned().collect())
}

/// Whether a saved computer is connected.
pub fn connected(computer: &str) -> Option<bool> {
    REGISTER.with_borrow(|register| register.reach.saved.iter().find(|(name, _)| name == computer).map(|(_, connected)| *connected))
}

/// What the main window says of this computer's Keeper that ended.
pub fn ended() -> Option<(&'static str, bool)> {
    REGISTER.with_borrow(|register| register.reach.ended)
}

/// Whether a window of its own shows a computer.
pub fn shown(computer: &str) -> bool {
    REGISTER.with_borrow(|register| register.open.iter().any(|known| known.window.is_some() && known.computer == computer))
}

/// A window of its own goes over to another way to its computer, which it
/// hears by this once it is there ([`went_over`]).
pub fn goes_over(view: View, line: Line) {
    let before = REGISTER.with_borrow_mut(|register| register.known(view).and_then(|known| known.next.replace(line)));
    before.iter().for_each(Line::end);
}

/// It is there, and hears nothing of the way before any more.
pub fn went_over(view: View) {
    let before = REGISTER.with_borrow_mut(|register| {
        let known = register.known(view)?;
        let (_, line) = known.window.as_mut()?;
        Some(std::mem::replace(line, known.next.take()?))
    });
    before.iter().for_each(Line::end);
}

/// Whether what a window is for is still on its way to it.
pub fn awaits(view: View) -> bool {
    REGISTER.with_borrow(|register| register.open.iter().any(|known| known.view == view && known.awaits))
}

/// Whether that was given to it, and it has it at its next wake.
pub fn given(view: View) -> bool {
    REGISTER.with_borrow(|register| register.open.iter().any(|known| known.view == view && known.words.iter().any(|word| matches!(word, Word::Part { .. }))))
}

/// A window of its own closes: the others know of it no more. `part` is what
/// it had, which another has from now on; and so is what it was told and did
/// not hear yet. Where it is `asked` for in the main one that has it, and in
/// front, also while the window of its project is open. It closes in the
/// middle of an event of its own, so the main one takes it down once it is
/// empty ([`closed`]). How many lines of the control channel nobody answers.
pub fn close(view: View, part: Part, asked: bool) -> usize {
    let Some((lines, heir, unheard)) = REGISTER.with_borrow_mut(|register| {
        register.keys = register.keys.filter(|front| *front != view);
        let at = register.open.iter().position(|known| known.view == view && known.window.is_some())?;
        let mut gone = register.open.remove(at);
        if let (true, Holds::Workspace(id), Some(root)) = (asked, &gone.holds, &gone.project) {
            register.take_back(&gone.computer, root, id);
        }
        let (words, own): (Vec<Word>, Vec<Word>) =
            std::mem::take(&mut gone.words).into_iter().partition(|word| !matches!(word, Word::Settings | Word::Front | Word::Hush | Word::Connect(..) | Word::Close { .. } | Word::Say(_)));
        let heir = register.instead_of(&gone).map(|heir| {
            heir.words.push(Word::Part { from: view, part: Box::new(part), asked });
            heir.words.extend(words.into_iter().map(|word| match word {
                Word::Part { from, part, .. } => Word::Part { from, part, asked: false },
                word => word,
            }));
            heir.view
        });
        let lines: Vec<Line> = gone.window.iter().map(|(_, line)| line).chain(&gone.next).cloned().collect();
        register.closed.push(gone);
        Some((lines, heir, own.iter().filter(|word| matches!(word, Word::Say(_))).count()))
    }) else {
        return 0;
    };
    lines.iter().for_each(Line::end);
    // What was begun in it and still goes on wakes the one that has it now.
    if let Some(heir) = heir {
        view.hand_wakes(heir);
    }
    wake_all();
    unheard
}

/// A workspace goes back into the main window, and the one of its project
/// keeps the others.
pub fn take_back(computer: &str, root: &str, id: &str) {
    REGISTER.with_borrow_mut(|register| register.take_back(computer, root, id));
    wake_all();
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

/// Whether a window has not closed.
pub fn open(view: View) -> bool {
    views().contains(&view)
}

/// Wakes each window, as something they all show is other than before.
pub fn wake_all() {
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
/// that asks: what this one is still to give another it has yet. One that
/// comes back has it from the start, before it is there.
pub fn held(asks: View, computer: &str) -> Open {
    REGISTER.with_borrow(|register| {
        let gives = |to: View| register.open.iter().any(|known| known.view == asks && known.words.iter().any(|word| matches!(word, Word::Give(view) if *view == to)));
        let own = register.open.iter().filter(|known| known.window.is_some() && known.computer == computer);
        let mut open = Open::default();
        for known in own.filter(|known| known.ready && !gives(known.view)) {
            open.windows.push(known.holds.clone());
            open.back.extend_from_slice(&known.back);
        }
        for (stands, _) in register.returning.iter().filter(|(stands, failed)| stands.computer == computer && !failed) {
            if !open.windows.contains(&stands.holds) {
                open.windows.push(stands.holds.clone());
            }
        }
        open
    })
}

/// Whether there is another window than the main one.
pub fn several() -> bool {
    REGISTER.with_borrow(|register| register.open.iter().any(|known| known.window.is_some() && !known.awaits))
}

/// Whether the main window is closed, out of sight, while others are open.
pub fn main_away() -> bool {
    REGISTER.with_borrow(|register| register.open.iter().any(|known| known.away))
}

/// Whether no other window than this one is in sight, or about to be as
/// somebody asked for it: once this one closes Moonship quits.
pub fn alone(view: View) -> bool {
    REGISTER.with_borrow(|register| register.open.iter().all(|known| known.view == view || known.away || known.awaits && known.behind))
}

/// The window a person has before them, for what the system asks of all of
/// them: the one with the keys, else the first in sight.
pub fn in_sight() -> Option<View> {
    REGISTER.with_borrow(|register| {
        let seen = || register.open.iter().filter(|known| !known.away && !known.awaits).map(|known| known.view);
        register.keys.filter(|keys| seen().any(|other| other == *keys)).or_else(|| seen().next())
    })
}

/// The main window is on the screen, whoever had it come: also the Dock's
/// menu, or a folder dropped on its icon.
pub fn is_there(view: View) {
    REGISTER.with_borrow_mut(|register| {
        if let Some(known) = register.known(view) {
            known.away = false;
        }
    });
}

/// Puts the main window out of sight, as it is closed while others are open.
/// It goes on with all that is done once in the program, and is as it was
/// once it is brought forward. The windows of a test are told what the
/// system would say.
pub fn put_away(view: View, tested: bool) {
    REGISTER.with_borrow_mut(|register| {
        if let Some(known) = register.known(view) {
            known.away = true;
        }
    });
    if !tested {
        return view.put_away();
    }
    view.focus(false);
    view.visible(false);
    if let Some(next) = in_sight() {
        next.focus(true);
    }
}

/// With no window left in sight the main one is there again. Moonship comes
/// in front of no other program with that.
pub fn show_main(tested: bool) {
    let main = REGISTER.with_borrow(|register| {
        let gone = register.open.iter().all(|known| known.away || known.awaits && known.behind);
        register.open.iter().find(|known| gone && known.away).map(|known| known.view)
    });
    if let Some(main) = main {
        is_there(main);
        if tested { main.visible(true) } else { main.show() }
    }
}

/// How a window stands now, called by what it holds.
pub fn stands(view: View, name: Option<&str>, shape: Shape, front: Option<InFront>) {
    let news = REGISTER.with_borrow_mut(|register| {
        let several = register.open.len() > 1;
        let Some(known) = register.known(view).filter(|known| !known.awaits) else { return false };
        let same = known.stands.as_ref().is_some_and(|stands| stands.holds == known.holds && stands.shape == shape && stands.front == front && name.is_none_or(|name| stands.name == name));
        if !same {
            let before = known.stands.take().map(|stands| stands.name).unwrap_or_default();
            known.stands = Some(Stands { computer: known.computer.clone(), holds: known.holds.clone(), name: name.map_or(before, str::to_owned), shape, front });
        }
        !same && several
    });
    // Which keeps it on the disk.
    if news && let Some(main) = with("", &Holds::Everything) {
        main.waker().wake();
    }
}

/// What a window of its own is called by what it holds, as it was last.
pub fn called(view: View) -> Option<String> {
    REGISTER.with_borrow(|register| {
        let known = register.open.iter().find(|known| known.view == view)?;
        known.stands.as_ref().map(|stands| stands.name.clone()).filter(|name| !name.is_empty())
    })
}

/// What a window had in front as Moonship was closed. It is asked for once,
/// as the window's list is there.
pub fn had_in_front(view: View) -> Option<InFront> {
    REGISTER.with_borrow_mut(|register| {
        let main = register.open.iter().any(|known| known.view == view && known.window.is_none());
        if main { register.had_in_front.take() } else { register.known(view)?.stands.as_mut()?.front.take() }
    })
}

/// What there is in a window to lose or to cut short as Moonship quits, or
/// begins anew by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AtStake {
    /// How many files have changes that are not saved.
    pub files: usize,
    /// Words on the page of a pull request that were not sent.
    pub pulls: bool,
    /// A scheduled task that was written and not made.
    pub tasks: bool,
    /// What was written on the page of the MCP servers and is kept nowhere,
    /// or is on its way to be, as it is said.
    pub servers: Vec<(Tone, String)>,
    /// A workspace is being made.
    pub making: bool,
    /// One is being deleted, or a project removed: which, in a sentence.
    pub leaving: Option<&'static str>,
    /// Something Moonship waits for before it begins anew by itself.
    pub waits: bool,
    /// It asks its person something.
    pub asks: bool,
    /// It has tabs of its own, which do not come back: with files or
    /// changes, and with pages of the browser, each by the profile it is in.
    pub documents: bool,
    pub pages: Vec<String>,
    /// What of the first two is in a repository or a workspace.
    pub loose: Vec<Loose>,
}

/// A file with changes that are not saved, or what was written on the page of
/// a pull request and not sent, as it is said: what to name before its
/// repository goes from sight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loose {
    pub computer: String,
    pub of: String,
    pub words: Option<String>,
}

impl AtStake {
    /// That of two windows together.
    #[must_use]
    pub fn and(self, other: AtStake) -> AtStake {
        AtStake {
            files: self.files + other.files,
            pulls: self.pulls | other.pulls,
            tasks: self.tasks | other.tasks,
            servers: self.servers.into_iter().chain(other.servers).collect(),
            making: self.making | other.making,
            leaving: self.leaving.or(other.leaving),
            waits: self.waits | other.waits,
            asks: self.asks | other.asks,
            documents: self.documents | other.documents,
            pages: self.pages.into_iter().chain(other.pages).collect(),
            loose: self.loose.into_iter().chain(other.loose).collect(),
        }
    }
}

/// What there is to lose in a window from now on. Once that is over the main
/// one, which can wait for it, goes on.
pub fn at_stake(view: View, now: AtStake) {
    let changed = REGISTER.with_borrow_mut(|register| Some(std::mem::replace(&mut register.known(view)?.at_stake, now.clone()) != now));
    if changed == Some(true) && let Some(main) = with("", &Holds::Everything).filter(|main| *main != view) {
        main.waker().wake();
    }
}

/// What there is to lose in the other windows, all taken together.
pub fn at_stake_elsewhere(view: View) -> AtStake {
    REGISTER.with_borrow(|register| register.open.iter().filter(|known| known.view != view).fold(AtStake::default(), |all, known| all.and(known.at_stake.clone())))
}

/// The profile of each page of the browser in the windows of their own, for
/// the main one to count.
pub fn pages() -> Vec<String> {
    REGISTER.with_borrow(|register| register.open.iter().filter(|known| known.window.is_some()).flat_map(|known| known.at_stake.pages.clone()).collect())
}

/// Another window with files that are not saved.
pub fn unsaved(view: View) -> Option<View> {
    REGISTER.with_borrow(|register| register.open.iter().find(|known| known.view != view && known.at_stake.files > 0).map(|known| known.view))
}

/// How many files are not saved in the windows of a project and of its
/// workspaces.
pub fn unsaved_of(computer: &str, root: &str) -> usize {
    REGISTER.with_borrow(|register| {
        let its = |known: &&Known| known.computer == computer && (known.project.as_deref() == Some(root) || matches!(&known.holds, Holds::Project(of) if of == root));
        register.open.iter().filter(its).map(|known| known.at_stake.files).sum()
    })
}

/// What the disk has of the windows.
#[derive(Default)]
struct OnDisk {
    /// None are kept of a window onto one Terminal, nor by an App opened
    /// beside the one that has the lock.
    lines: Lines,
    _lock: Option<File>,
    /// Since when they stand otherwise.
    changed: Option<Instant>,
    /// The person knows that they cannot be read.
    said: bool,
}

/// They are kept so long after a change: several come together.
const KEPT_AFTER: Duration = Duration::from_secs(1);

impl Register {
    /// Those that could not be read at the start come back once they can be,
    /// but for what is in front: the person went on by then.
    fn read_again(&mut self) {
        let Some(all) = self.kept.lines.again(Stands::of_line) else { return };
        let open = |stands: &Stands| stands.holds == Holds::Everything || self.open.iter().any(|known| known.window.is_some() && stands.is(&known.computer, &known.holds));
        self.returning.extend(all.into_iter().filter(|stands| !open(stands)).map(|stands| (stands, false)));
    }

    /// Also those that are still to come back: the computer of one may not
    /// answer for long.
    fn to_keep(&self) -> String {
        let there = |stands: &Stands| self.open.iter().any(|known| known.window.is_some() && stands.is(&known.computer, &known.holds));
        let open = self.open.iter().filter_map(|known| known.stands.clone());
        let returning = self.returning.iter().map(|(stands, _)| stands).filter(|stands| !there(stands)).cloned();
        stands::text(&open.chain(returning).collect::<Vec<_>>())
    }
}

/// Keeps on the disk how the windows stand, a moment after that changed.
/// The main one does, at each wake.
pub fn keep(view: View) {
    let since = REGISTER.with_borrow_mut(|register| {
        register.read_again();
        if !register.kept.lines.lacks(&register.to_keep()) {
            register.kept.changed = None;
            return None;
        }
        let before = register.kept.changed;
        register.kept.changed.get_or_insert_with(Instant::now);
        Some(before)
    });
    match since {
        Some(Some(since)) if since.elapsed() >= KEPT_AFTER => keep_now(),
        Some(None) => view.waker().wake_after(KEPT_AFTER + Duration::from_millis(1)),
        Some(Some(_)) | None => {}
    }
}

/// Keeps them as they stand now: a moment after a change, and as the program
/// is about to end.
pub fn keep_now() {
    REGISTER.with_borrow_mut(|register| {
        register.kept.changed = None;
        let lines = register.to_keep();
        register.kept.lines.keep(&lines);
    });
}

/// What is said where the windows that were open cannot be read: once.
pub fn unread() -> Option<String> {
    REGISTER.with_borrow_mut(|register| {
        let why = register.kept.lines.unread().filter(|_| !register.kept.said)?;
        let words = format!("The windows that were open could not be read ({why}): none is kept until they can be.");
        register.kept.said = true;
        Some(words)
    })
}

/// The windows that were open as Moonship was closed are to be there again:
/// those of the App whose own computer this is. A second one beside it opens
/// none of them, and keeps none of its own.
pub fn come_back(computer: &str) {
    let Some((place, lock)) = super::kept::path("windows", &[computer]).and_then(|place| super::kept::hold(&place).map(|lock| (place, lock))) else { return };
    let (lines, all) = Lines::at(Some(place), Stands::of_line);
    REGISTER.with_borrow_mut(|register| {
        register.kept = OnDisk { lines, _lock: Some(lock), ..OnDisk::default() };
        let (main, own): (Vec<Stands>, Vec<Stands>) = all.into_iter().partition(|stands| stands.holds == Holds::Everything);
        register.had_in_front = main.into_iter().find(|main| main.computer == computer).and_then(|main| main.front);
        register.returning = own.into_iter().map(|stands| (stands, false)).collect();
    });
}

/// Those that are still to come back.
pub fn returning() -> Vec<Stands> {
    REGISTER.with_borrow(|register| register.returning.iter().filter(|(_, failed)| !failed).map(|(stands, _)| stands.clone()).collect())
}

/// The folder of the project of one of them moved: it comes back there.
pub fn returns_for(computer: &str, holds: &Holds, to: &Holds) {
    REGISTER.with_borrow_mut(|register| {
        for (stands, _) in register.returning.iter_mut().filter(|(stands, _)| stands.is(computer, holds)) {
            stands.holds.clone_from(to);
        }
    });
}

/// What one of them held is gone.
pub fn returns_no_more(computer: &str, holds: &Holds) {
    REGISTER.with_borrow_mut(|register| register.returning.retain(|(stands, _)| !stands.is(computer, holds)));
}

/// A computer was removed: none comes back onto it.
pub fn return_no_more(computer: &str) {
    REGISTER.with_borrow_mut(|register| register.returning.retain(|(stands, _)| stands.computer != computer));
}

/// The windows onto another computer than this one, and those that are to
/// come back, which have none yet: with its name, and what each is called.
pub fn onto_computers() -> Vec<(Option<View>, String, String)> {
    REGISTER.with_borrow(|register| {
        let open = register.open.iter().filter(|known| known.window.is_some()).filter_map(|known| Some((Some(known.view), known.stands.as_ref()?)));
        let returning = register.returning.iter().map(|(stands, _)| (None, stands));
        open.chain(returning).filter(|(_, stands)| stands.computer != "local").map(|(view, stands)| (view, stands.computer.clone(), stands.name.clone())).collect()
    })
}

/// One could not open: the main window has what it holds, and the next
/// start tries again.
pub fn stays_away(computer: &str, holds: &Holds) {
    REGISTER.with_borrow_mut(|register| {
        for (stands, failed) in &mut register.returning {
            *failed |= stands.is(computer, holds);
        }
    });
    wake_all();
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
    let came = REGISTER.with_borrow_mut(|register| {
        let before = register.keys;
        register.keys = if has { Some(view) } else { before.filter(|front| *front != view) };
        crate::crash::in_front(register.keys.is_some());
        has && before.is_none()
    });
    // Those that stand beside it keep up again with what they show.
    if came {
        views().into_iter().filter(|other| *other != view).for_each(|other| other.waker().wake());
    }
}

/// A person does something in a window.
pub fn used() {
    REGISTER.with_borrow_mut(|register| register.used = Some(Instant::now()));
}

/// Whether nobody did anything in any of them for so long.
pub fn unused(long: Duration) -> bool {
    REGISTER.with_borrow(|register| register.used.is_none_or(|used| used.elapsed() >= long))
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
    let view = in_front()?;
    REGISTER.with_borrow(|register| {
        let known = register.open.iter().find(|known| known.view == view)?;
        Some(Front { view, computer: known.computer.clone(), holds: known.holds.clone(), shows: known.shows.clone() })
    })
}

/// The window that has the keys, while it is on the screen.
pub fn in_front() -> Option<View> {
    let (view, visible) = REGISTER.with_borrow(|register| {
        let known = register.open.iter().find(|known| register.keys == Some(known.view))?;
        Some((known.view, known.visible))
    })?;
    visible.unwrap_or_else(|| view.on_screen()).then_some(view)
}

/// The window a person has before them, where that is another than this one
/// and shows this computer.
pub fn front_beside(view: View, computer: &str) -> Option<Front> {
    front().filter(|front| front.view != view && front.computer == computer)
}

/// What each window has in front of a computer, as it said last.
pub fn fronts(computer: &str) -> Vec<u32> {
    REGISTER.with_borrow(|register| register.open.iter().filter(|known| known.computer == computer).filter_map(|known| Some(known.stands.as_ref()?.front.as_ref()?.terminal)).collect())
}

/// Whether a window has the keys.
pub fn has_keys(view: View) -> bool {
    REGISTER.with_borrow(|register| register.keys == Some(view))
}

/// The Terminals of a computer a person has before them: an agent there that
/// comes to need them rings nowhere.
pub fn seen(computer: &str) -> Vec<u32> {
    front().filter(|front| front.computer == computer).map(|front| front.shows).unwrap_or_default()
}

/// Brings a window forward, with the keys. One that waits for what it is for
/// comes once it has that. A test's window never comes to the screen, so
/// there the windows are told what the system would say.
pub fn bring_forward(view: View, tested: bool) {
    if awaits(view) {
        return wanted(view);
    }
    let was_away = REGISTER.with_borrow(|register| register.open.iter().any(|known| known.view == view && known.away));
    is_there(view);
    if !tested {
        return view.bring_forward();
    }
    if was_away {
        view.visible(true);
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

/// Has another window do something now, after what it was told before, for
/// the caller to know what that says before it goes on. One in the middle
/// of an event does it after that, and one that waits for what it is for
/// once it has that.
pub fn have(view: View, act: impl FnOnce(&mut Viewer, View) + 'static) {
    if tell(view, Word::Do(Box::new(act))).is_ok() {
        view.hear();
    }
}

/// The other windows that have something: not those that wait for it.
pub fn others(view: View) -> Vec<View> {
    let has = |known: &&Known| known.view != view && (!known.awaits || known.words.iter().any(|word| matches!(word, Word::Part { .. })));
    REGISTER.with_borrow(|register| register.open.iter().filter(has).map(|known| known.view).collect())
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

/// Tells each window something, this one too: it hears that after what others
/// gave it.
pub fn tell_all(word: impl Fn() -> Word) {
    for view in views() {
        let _ = tell(view, word());
    }
}

/// The next thing the others told a window, in the order they did. What is
/// about its Terminals waits for as long as those are on their way to it, and
/// what another had by the way this one goes over to until it is there.
pub fn word(view: View) -> Option<Word> {
    let (word, later) = REGISTER.with_borrow_mut(|register| {
        let held_back = register.held_back.as_ref().filter(|(_, file)| file.exists()).map(|(parts, _)| *parts);
        let Register { open, reach, .. } = register;
        let Some(known) = open.iter_mut().find(|known| known.view == view) else { return (None, false) };
        let next = known.window.as_ref().and_then(|(_, line)| reach.way(line.route.name()).filter(|way| !way.same(&line.route)));
        let (mut waits, mut later) = (known.awaits, false);
        let at = known.words.iter().position(|word| match word {
            Word::Settings | Word::Front | Word::Hush | Word::Connect(..) | Word::Close { .. } | Word::Say(_) => true,
            Word::Part { .. } | Word::Give(_) if held_back == Some(matches!(word, Word::Part { .. })) => {
                (waits, later) = (true, true);
                false
            }
            Word::Part { part, .. } if next.is_some_and(|next| part.route().same(next)) => false,
            Word::Ended(_) => next.is_none(),
            // Those of windows that closed are not what it opened for.
            Word::Part { .. } => true,
            Word::Go(..) | Word::Told(..) | Word::Page(_) | Word::Do(_) | Word::Give(_) => !waits,
        });
        let word = at.map(|at| known.words.remove(at));
        if matches!(word, Some(Word::Part { asked: true, .. })) && std::mem::take(&mut known.awaits) {
            // It has its own from here on: as it closes its project's has
            // that again, also where it was taken back from there before.
            let (computer, holds) = (known.computer.clone(), known.holds.clone());
            for known in register.open.iter_mut().filter(|known| known.computer == computer) {
                known.back.retain(|id| !matches!(&holds, Holds::Workspace(own) if own == id));
            }
            register.returning.retain(|(stands, _)| !stands.is(&computer, &holds));
        }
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
/// it is out of sight or has the keys, the Terminals that show in it, and
/// its title.
pub fn describe() -> String {
    let known: Vec<(View, String)> = REGISTER.with_borrow(|register| {
        let line = |known: &Known| {
            let holds = match &known.holds {
                Holds::Everything => "everything".to_owned(),
                Holds::Project(folder) => format!("project {folder}"),
                Holds::Workspace(id) => format!("workspace {id}"),
            };
            let keys = if known.awaits { " awaits" } else if known.away { " away" } else if register.keys == Some(known.view) { " keys" } else { "" };
            let shows: String = known.shows.iter().map(|id| format!(" {id}")).collect();
            (known.view, format!("window {} {} {holds}{keys} shows{shows}", known.number, known.computer))
        };
        register.open.iter().map(line).collect()
    });
    known.into_iter().map(|(view, line)| format!("{line} title {}\n", view.window_title())).collect()
}

#[cfg(test)]
mod tests {
    use super::super::kept;
    use super::*;

    const REPO: &str = r#"["local","project","/repo","list","246","panel","320","","Repo","","","",""]"#;
    const SITE: &str = r#"["local","workspace","w-2","away","300","by width","280","","Site","","","",""]"#;

    /// Moonship starts anew, and the windows that come back are told.
    fn started() -> Vec<String> {
        REGISTER.with_borrow_mut(|register| *register = Register::default());
        come_back("local");
        back()
    }

    fn back() -> Vec<String> {
        returning().into_iter().map(|stands| stands.name).collect()
    }

    fn in_a_folder(name: &str, test: impl FnOnce(&std::path::Path)) {
        let folder = std::env::temp_dir().join(format!("ms-windows-{name}-{}", std::process::id()));
        kept::TESTS.with(|own| *own.borrow_mut() = Some(folder.clone()));
        let place = kept::path("windows", &["local"]).unwrap();
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        test(&place);
        REGISTER.with_borrow_mut(|register| *register = Register::default());
        kept::TESTS.with(|own| *own.borrow_mut() = None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A name cut in the middle of a letter, and a kind of window that only a
    /// later version has: no other window is lost to them, now or later.
    #[test]
    fn a_line_that_says_nothing_costs_no_other_window_and_stays() {
        in_a_folder("odd", |place| {
            let (later, cut) = (r#"["local","screen","s-1"]"#, b"[\"local\",\"project\",\"/Caf\xc3");
            std::fs::write(place, [REPO.as_bytes(), b"\n", later.as_bytes(), b"\n", SITE.as_bytes(), b"\n", cut].concat()).unwrap();
            assert_eq!(started(), ["Repo", "Site"]);
            returns_no_more("local", &Holds::Workspace("w-2".into()));
            keep_now();
            kept::settle();
            let held = std::fs::read(place).unwrap();
            assert_eq!(held, [later.as_bytes(), b"\n", cut, b"\n", REPO.as_bytes(), b"\n"].concat(), "{}", String::from_utf8_lossy(&held));
            assert_eq!(started(), ["Repo"]);
        });
    }

    #[test]
    fn the_windows_are_those_before_or_those_after_wherever_the_writing_of_them_ends() {
        kept::before_or_after(|| kept::path("windows", &["local"]).unwrap(), &format!("{REPO}\n{SITE}\n"), &format!("{REPO}\n"), || {
            started();
            returns_no_more("local", &Holds::Workspace("w-2".into()));
            keep_now();
        });
    }

    #[test]
    fn windows_that_cannot_be_read_are_said_once_and_come_back_as_soon_as_they_can_be() {
        in_a_folder("unread", |place| {
            std::fs::create_dir(place).unwrap();
            assert!(started().is_empty());
            let said = unread().unwrap();
            assert!(said.starts_with("The windows that were open could not be read (") && unread().is_none(), "{said}");
            // The quit of a Moonship that knows of none leaves what is there.
            keep_now();
            kept::settle();
            assert!(place.is_dir());
            std::fs::remove_dir(place).unwrap();
            std::fs::write(place, format!("{REPO}\n")).unwrap();
            REGISTER.with_borrow_mut(|register| {
                register.kept.lines.ask_now();
                register.read_again();
            });
            assert_eq!(back(), ["Repo"]);
            keep_now();
            kept::settle();
            assert_eq!(std::fs::read_to_string(place).unwrap(), format!("{REPO}\n"));
        });
    }
}
