//! What only the Mac has to show of two windows: they have one menu bar and
//! one Dock icon between them, a page of the browser is a window that hangs
//! on one of them, and one that closed is kept and opened again. None is
//! ever shown, nor is the program ever in front: that a window has the keys,
//! it is told as AppKit would tell it.
use std::cell::RefCell;
use std::ffi::{CStr, c_void};
use std::rc::Rc;
use std::time::{Duration, Instant};

use desktop::graphics::Target;
use desktop::window::{Event, MenuItem, OptionKey, View, Waker, Window, choose_in_dock, modifiers, open_with_app, reopen_app};
use macos::cf;
use macos::frameworks::{CGPoint, CGRect, CGSize};
use macos::objc::{self, Args, Encode, Id};

use super::{APP, DEVICE, Heard, Listener, MENUS, NEW_TAB, letter, new_tab, open, open_to, until};

pub const CASES: &[(&str, fn())] = &[
    ("a_command_before_any_window_had_the_keys_is_the_first_ones", a_command_before_any_window_had_the_keys_is_the_first_ones),
    ("a_command_over_a_page_is_of_the_window_it_lies_in", a_command_over_a_page_is_of_the_window_it_lies_in),
    ("the_menu_bar_says_what_the_window_in_front_says", the_menu_bar_says_what_the_window_in_front_says),
    (
        "a_hidden_row_takes_the_line_over_it_only_where_nothing_else_stands_under_that",
        a_hidden_row_takes_the_line_over_it_only_where_nothing_else_stands_under_that,
    ),
    ("the_dock_asks_the_first_window_and_after_it_the_one_in_front", the_dock_asks_the_first_window_and_after_it_the_one_in_front),
    ("a_window_opens_a_step_beside_another_and_over_none", a_window_opens_a_step_beside_another_and_over_none),
    ("each_window_draws_its_own_picture", each_window_draws_its_own_picture),
    ("a_window_opened_where_one_closed_has_nothing_of_it", a_window_opened_where_one_closed_has_nothing_of_it),
    ("a_late_wake_is_not_of_the_window_opened_there_since", a_late_wake_is_not_of_the_window_opened_there_since),
    ("no_window_opens_where_one_that_closed_is_not_done", no_window_opens_where_one_that_closed_is_not_done),
    ("a_closed_window_gives_back_what_it_drew_in", a_closed_window_gives_back_what_it_drew_in),
];

/// There is none to be had: the Mac keeps what a program remembers with the
/// user's own, whatever home the program is given. So no test here has a
/// window remember its size.
pub fn private_home() {}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, after_one: u8) -> i32;
}

/// Turns the main loop for so long: `App::run` would not come back.
pub fn turn(time: Duration) {
    let end = Instant::now() + time;
    while let Some(left) = end.checked_duration_since(Instant::now()).filter(|left| !left.is_zero()) {
        // SAFETY: the main thread's own loop, in a mode that lives forever.
        objc::autoreleasepool(|| unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, left.as_secs_f64(), 0) });
    }
}

const SOON: Duration = Duration::from_millis(50);

/// By then a window that closed is out of sight, and kept for the next.
const AT_REST: Duration = Duration::from_millis(1200);

/// Sends an object a message.
///
/// # Safety
/// The object has a method of that name, which takes and gives these.
unsafe fn send<R: Encode>(object: Id, message: &CStr, with: impl Args) -> R {
    // SAFETY: as the caller promises.
    unsafe { with.send(object, objc::sel(message)) }
}

fn application() -> Id {
    // SAFETY: the one application there is.
    unsafe { send(objc::class(c"NSApplication").unwrap(), c"sharedApplication", ()) }
}

/// The windows of this process, open or kept.
fn windows() -> Vec<Id> {
    // SAFETY: the application's windows, which none of these cases frees.
    unsafe {
        let all: Id = send(application(), c"windows", ());
        (0..send::<usize>(all, c"count", ())).map(|i| send(all, c"objectAtIndex:", (i,))).collect()
    }
}

/// AppKit's window of a view, found by a title that no other has.
fn window_of(view: View) -> Id {
    let title = view.window_title();
    view.set_window_title("this one");
    // SAFETY: live windows, and what each is called, read at once.
    let window = windows().into_iter().find(|window| unsafe { cf::text(send(*window, c"title", ())) } == "this one").unwrap();
    view.set_window_title(&title);
    window
}

/// Opens windows until none is left of those that closed before, and holds
/// them: the next that closes is the one opened again after it.
fn none_kept() -> Vec<Window> {
    turn(AT_REST);
    let mut held = Vec::new();
    loop {
        let had = windows().len();
        held.push(open("held", &Heard::default()));
        if windows().len() > had {
            return held;
        }
    }
}

/// A window as the browser's pages are. It is kept to the end.
fn page() -> Id {
    let rect = CGRect { origin: Default::default(), size: CGSize { width: 1., height: 1. } };
    // SAFETY: a window made here and never freed: borderless, buffered, and
    // nothing of the window server's before it is shown.
    unsafe {
        let page: Id = send(objc::class(c"NSWindow").unwrap(), c"alloc", ());
        let page: Id = send(page, c"initWithContentRect:styleMask:backing:defer:", (rect, 0usize, 2usize, true));
        send::<()>(page, c"setReleasedWhenClosed:", (false,));
        page
    }
}

/// Hangs a window on another, above it.
fn hang(page: Id, on: Id) {
    // SAFETY: two live windows; NSWindowAbove is 1.
    unsafe { send::<()>(on, c"addChildWindow:ordered:", (page, 1isize)) }
}

/// The window that another hangs on, or nil.
fn holder(page: Id) -> Id {
    // SAFETY: a live window.
    unsafe { send(page, c"parentWindow", ()) }
}

/// Tells that a window has the keys now, as AppKit tells whoever asks.
fn has_the_keys(window: Id) {
    let name = cf::string("NSWindowDidBecomeKeyNotification").unwrap();
    // SAFETY: the one center there is, a live window, and a live name.
    unsafe {
        let center: Id = send(objc::class(c"NSNotificationCenter").unwrap(), c"defaultCenter", ());
        send::<()>(center, c"postNotificationName:object:", (name.as_id(), window));
    }
}

/// The items of the bar's first menu as they show: ticked, or hidden.
fn bar() -> Vec<String> {
    // SAFETY: the live menu bar, and what its items answer, read at once.
    unsafe {
        let bar: Id = send(application(), c"mainMenu", ());
        let menu: Id = send(send(bar, c"itemAtIndex:", (0isize,)), c"submenu", ());
        let items = (0..send::<isize>(menu, c"numberOfItems", ())).map(|i| send::<Id>(menu, c"itemAtIndex:", (i,)));
        items
            .map(|item| {
                let title = if send(item, c"isSeparatorItem", ()) { "-".to_owned() } else { cf::text(send(item, c"title", ())) };
                let ticked = if send::<isize>(item, c"state", ()) == 1 { "✓ " } else { "" };
                format!("{ticked}{title}{}", if send(item, c"isHidden", ()) { ", hidden" } else { "" })
            })
            .collect()
    }
}

/// Fills the view's next surface with a color and shows it: how large it is,
/// and its first pixel.
fn draw(view: View, color: [f64; 4]) -> (usize, usize, Vec<u8>) {
    objc::autoreleasepool(|| {
        let drawable = view.next_drawable().unwrap();
        let frame = DEVICE.with(|device| device.frame(Target::Borrowed(drawable.texture()), color, |_| {})).unwrap();
        let (pixels, width, height) = drawable.copy(&frame).unwrap();
        drawable.present(&frame);
        frame.commit();
        frame.wait();
        (width, height, pixels.read()[..4].to_vec())
    })
}

/// As of an application that a script opened, which is not in front.
fn a_command_before_any_window_had_the_keys_is_the_first_ones() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    let view = one.view();
    view.set_menus(MENUS).unwrap();
    other.view().key(&new_tab()).unwrap();
    assert_eq!((heard.of("one"), heard.of("other")), (vec!["command(7)".to_owned()], vec![]));
    // With none open there is nobody to tell.
    drop((one, other));
    view.key(&new_tab()).unwrap();
    assert_eq!((heard.of("one"), heard.of("other")), (vec![], vec![]));
}

/// Chromium's own window has the keys while a page is typed in.
fn a_command_over_a_page_is_of_the_window_it_lies_in() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    one.view().set_menus(MENUS).unwrap();
    // The page's developer tools hang on the page, About on nothing.
    let (page, tools, about) = (page(), page(), page());
    hang(page, window_of(other.view()));
    hang(tools, page);
    let told = |window: Id| {
        one.view().focus(true);
        has_the_keys(window);
        one.view().key(&new_tab()).unwrap();
        ["one", "other"].map(|name| heard.of(name).iter().filter(|event| *event == "command(7)").count())
    };
    assert_eq!([page, tools, about].map(told), [[0, 1], [0, 1], [1, 0]]);
    // The pages of a window that closed are in no other, nor in the one
    // that opens there after it.
    drop(other);
    assert!(holder(page).is_null() && holder(tools) == page);
    turn(AT_REST);
    let next = open("next", &heard);
    assert_eq!((told(page), heard.of("next")), ([1, 0], vec![]));
    drop(next);
}

fn the_menu_bar_says_what_the_window_in_front_says() {
    const TALK: isize = 8;
    const BAR: &[desktop::window::Menu] = &[desktop::window::Menu {
        title: "Tools",
        items: &[MenuItem::Command("Hide", NEW_TAB, "t", modifiers::COMMAND), MenuItem::Separator, MenuItem::Command("Talk", TALK, "", 0)],
    }];
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    let (first, second) = (one.view(), other.view());
    first.set_menus(BAR).unwrap();
    first.focus(true);
    first.retitle(NEW_TAB, "Show").unwrap();
    first.check(NEW_TAB, true).unwrap();
    first.hide_item(TALK, true).unwrap();
    assert_eq!(bar(), ["✓ Show", "-, hidden", "Talk, hidden"]);
    // The other said nothing of its own yet: all is as the bar was made.
    second.focus(true);
    assert_eq!(bar(), ["Hide", "-", "Talk"]);
    second.check(TALK, true).unwrap();
    // What one behind says shows once that comes in front.
    first.retitle(NEW_TAB, "Hidden").unwrap();
    assert_eq!(bar(), ["Hide", "-", "✓ Talk"]);
    first.focus(true);
    assert_eq!(bar(), ["✓ Hidden", "-, hidden", "Talk, hidden"]);
    // Nor does a bar made again, as with other keys, forget it.
    second.set_menus(BAR).unwrap();
    assert_eq!(bar(), ["✓ Hidden", "-, hidden", "Talk, hidden"]);
    drop(one);
    assert_eq!(bar(), ["Hide", "-", "✓ Talk"]);
    assert!(second.check(99, true).is_err(), "no item has that command");
    drop(other);
    assert_eq!(bar(), ["Hide", "-", "Talk"]);
}

fn a_hidden_row_takes_the_line_over_it_only_where_nothing_else_stands_under_that() {
    const MAIN: isize = 8;
    const FRONT: isize = 9;
    const BAR: &[desktop::window::Menu] = &[desktop::window::Menu {
        title: "Window",
        items: &[MenuItem::Command("Zoom", NEW_TAB, "", 0), MenuItem::Separator, MenuItem::Command("Main", MAIN, "", 0), MenuItem::Separator, MenuItem::Command("One", FRONT, "", 0), MenuItem::Command("Two", 10, "", 0)],
    }];
    let heard = Heard::default();
    let one = open("one", &heard);
    let view = one.view();
    view.set_menus(BAR).unwrap();
    view.focus(true);
    view.hide_item(MAIN, true).unwrap();
    assert_eq!(bar(), ["Zoom", "-, hidden", "Main, hidden", "-", "One", "Two"]);
    view.hide_item(FRONT, true).unwrap();
    assert_eq!(bar(), ["Zoom", "-, hidden", "Main, hidden", "-", "One, hidden", "Two"]);
    view.hide_item(MAIN, false).unwrap();
    view.hide_item(FRONT, false).unwrap();
    assert_eq!(bar(), ["Zoom", "-", "Main", "-", "One", "Two"]);
}

/// Neither the Dock nor the Finder knows of windows. The red button is one's
/// own.
fn the_dock_asks_the_first_window_and_after_it_the_one_in_front() {
    let heard = Heard::default();
    let (one, other, third) = (open("one", &heard), open("other", &heard), open("third", &heard));
    one.view().serve(&[MenuItem::Command("New Tab", NEW_TAB, "", 0)], false).unwrap();
    other.view().focus(true);
    heard.of("other");
    let asked = |red_button_of: View| {
        for only_the_window in [true, false] {
            APP.with(|app| app.request_close(red_button_of, only_the_window));
            turn(SOON);
        }
        choose_in_dock("New Tab").unwrap();
        open_with_app(&["/private/tmp"]).unwrap();
        reopen_app().unwrap();
        ["one", "other", "third"].map(|name| heard.of(name))
    };
    let (red_button, dock) = (vec!["close".to_owned()], ["quit", "command(7)", "open(\"/private/tmp\")", "reopen"].map(str::to_owned).to_vec());
    assert_eq!(asked(third.view()), [dock.clone(), vec![], red_button.clone()]);
    drop(one);
    assert_eq!(asked(third.view()), [vec![], dock, red_button]);
}

fn a_window_opens_a_step_beside_another_and_over_none() {
    let heard = Heard::default();
    let (one, other, third) = (open("one", &heard), open("other", &heard), open("third", &heard));
    // SAFETY: live windows, moved and asked at once.
    let frame = |window: &Window| unsafe { send::<CGRect>(window_of(window.view()), c"frame", ()) };
    unsafe { send::<()>(window_of(one.view()), c"setFrameOrigin:", (CGPoint { x: 300., y: 300. },)) };
    let (there, size) = (frame(&one), frame(&other).size);
    for (window, step) in [(&other, 28.), (&third, 56.)] {
        window.stand_beside(one.view());
        let at = frame(window);
        assert_eq!((at.origin.x, at.origin.y + at.size.height, at.size), (there.origin.x + step, there.origin.y + there.size.height - step, size));
    }
}

fn each_window_draws_its_own_picture() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    other.view().set_size(200., 100.);
    for _ in 0..3 {
        assert_eq!(draw(one.view(), [1., 0., 0., 1.]), (800, 600, vec![0, 0, 255, 255]));
        assert_eq!(draw(other.view(), [0., 0., 1., 1.]), (400, 200, vec![255, 0, 0, 255]));
    }
}

/// Neither a window nor its view is ever freed, as nobody can tell whether
/// AppKit or a thread still knows of them: both are opened again as another
/// window. Here is what AppKit keeps of the one before.
fn a_window_opened_where_one_closed_has_nothing_of_it() {
    let _held = none_kept();
    let heard = Heard::default();
    let one = open("one", &heard);
    let (view, window, page) = (one.view(), window_of(one.view()), page());
    hang(page, window);
    one.set_appearance(Some(true)).unwrap();
    view.set_size(300., 200.);
    view.hold_keys(&[(letter("t").code, modifiers::COMMAND)]);
    view.compose("´", 1).unwrap();
    draw(view, [1., 0., 0., 1.]);
    let had = windows().len();
    drop(one);
    turn(AT_REST);
    heard.0.take();

    let next = open("next", &heard);
    assert!(next.view() == view && windows().len() == had, "another window was made");
    // As a window made for it.
    let opened: Vec<_> = heard.0.take().into_iter().map(|(.., event)| event).collect();
    assert_eq!(opened, [Event::Appearance, Event::Resized { width: 800, height: 600, scale: 2. }]);
    assert_eq!((view.window_title().as_str(), window_of(view)), ("next", window));
    assert!(holder(page).is_null());
    // SAFETY: the live window, its live view and a live surface.
    objc::autoreleasepool(|| unsafe {
        let shown: Id = send(window, c"contentView", ());
        assert!(send::<Id>(window, c"appearance", ()).is_null() && !send::<bool>(window, c"isVisible", ()));
        assert!(!send::<bool>(shown, c"hasMarkedText", ()));
        // It draws in what its view shows.
        let surface = view.next_drawable().unwrap();
        assert_eq!(send::<Id>(surface.id(), c"layer", ()), send::<Id>(shown, c"layer", ()));
    });
    assert_eq!(draw(view, [0., 0., 1., 1.]), (800, 600, vec![255, 0, 0, 255]));
    assert_eq!((view.surfaces(), view.restorable(), view.tabbing_mode(), view.option()), (2, false, 2, OptionKey::default()));
    view.set_menus(MENUS).unwrap();
    view.focus(true);
    view.key(&new_tab()).unwrap();
    assert_eq!(heard.of("next"), ["focus(true)", "command(7)"]);

    // One that draws under its title bar is no such window.
    drop(next);
    turn(AT_REST);
    let seamless = DEVICE.with(|device| Window::new("seamless", (400., 300.), device, true, true, Box::new(Listener { name: "seamless", heard: heard.clone(), does: |_: View, _: &Event| {} }))).unwrap();
    assert!(seamless.view() != view);
    assert!(open("next", &heard).view() == view);
}

fn a_late_wake_is_not_of_the_window_opened_there_since() {
    let _held = none_kept();
    let heard = Heard::default();
    let one = open("one", &heard);
    let (view, waker) = (one.view(), one.view().waker());
    waker.wake_after(AT_REST + SOON);
    drop(one);
    turn(AT_REST);
    let next = open("next", &heard);
    assert!(next.view() == view, "another window was made");
    std::thread::spawn(move || waker.wake()).join().unwrap();
    Waker::default().wake();
    turn(3 * SOON);
    assert_eq!((heard.of("one"), heard.of("next")), (vec![], vec![]));
    view.waker().wake();
    assert_eq!(heard.once("next", "wake"), ["wake"]);
}

/// A menu may stay open for long in a window that closed meanwhile, as an
/// agent closed it.
fn no_window_opens_where_one_that_closed_is_not_done() {
    let _held = none_kept();
    let heard = Heard::default();
    let (own, next) = (Rc::new(RefCell::new(None::<Window>)), Rc::new(RefCell::new(None::<Window>)));
    let act = {
        let (own, next, heard) = (own.clone(), next.clone(), heard.clone());
        move |_: View, event: &Event| {
            if *event == Event::Left {
                own.take();
                turn(AT_REST);
                next.replace(Some(open("next", &heard)));
            }
        }
    };
    let window = open_to("one", &heard, act);
    let view = window.view();
    own.replace(Some(window));
    view.leave();
    assert!(next.take().unwrap().view() != view);
    assert!(open("after", &heard).view() == view);
}

/// A window draws in two surfaces of its size: tens of megabytes on a large
/// display, which nobody would miss in one that is kept.
fn a_closed_window_gives_back_what_it_drew_in() {
    // SAFETY: the live device all windows draw with.
    let held = || DEVICE.with(|device| unsafe { send::<usize>(device.id(), c"currentAllocatedSize", ()) });
    // Those of the windows that closed before go first.
    turn(AT_REST);
    let before = held();
    let one = open("one", &Heard::default());
    one.view().set_size(1200., 800.);
    for _ in 0..3 {
        draw(one.view(), [0., 1., 0., 1.]);
    }
    let surfaces = 2 * 2400 * 1600 * 4;
    assert!(held() >= before + surfaces, "{before} bytes before, {} drawn", held());
    drop(one);
    assert!(until(|| held() < before + surfaces / 10), "{before} bytes before, {} after", held());
}
