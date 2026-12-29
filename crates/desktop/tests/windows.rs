//! Two windows in one process: each hears its own events, keeps its own
//! menus, tip and size, and is told of nothing once it closed. What only one
//! of the systems has to show of it is in its own file beside this one.
//!
//! A window is the main thread's, which libtest gives to no test: this
//! program runs its own, one after another. It takes names, `--exact`,
//! `--skip`, `--ignored`, `--include-ignored` and `--list` as libtest does.
use std::cell::RefCell;
use std::io::Write as _;
use std::panic::catch_unwind;
use std::rc::Rc;
use std::time::{Duration, Instant};

use desktop::graphics::Device;
use desktop::window::{App, Event, Handler, Key, KeyKind, Menu, MenuItem, MouseKind, OptionKey, Policy, View, Waker, Window, modifiers};

thread_local! {
    static APP: App = App::new(Policy::Prohibited).unwrap();
    static DEVICE: Device = Device::new().unwrap();
}

#[cfg(target_os = "linux")]
#[path = "windows/linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
#[path = "windows/mac.rs"]
mod mac;
#[cfg(target_os = "macos")]
use mac as system;
#[cfg(target_os = "macos")]
#[path = "windows/web.rs"]
mod web;
#[path = "windows/film.rs"]
mod film;

const CASES: &[(&str, fn())] = &[
    ("two_windows_each_hear_their_own_events", two_windows_each_hear_their_own_events),
    ("a_window_is_told_of_something_in_the_middle_of_anothers_event", a_window_is_told_of_something_in_the_middle_of_anothers_event),
    ("a_window_hears_at_once_what_another_has_it_hear", a_window_hears_at_once_what_another_has_it_hear),
    ("a_command_of_the_menu_goes_to_the_window_that_had_the_keys_last", a_command_of_the_menu_goes_to_the_window_that_had_the_keys_last),
    ("what_a_window_says_of_its_menus_holds_in_new_ones", what_a_window_says_of_its_menus_holds_in_new_ones),
    ("a_wake_for_a_window_that_went_does_nothing", a_wake_for_a_window_that_went_does_nothing),
    ("a_window_that_closes_hands_its_wakes_on", a_window_that_closes_hands_its_wakes_on),
    ("what_goes_on_in_another_window_wakes_both", what_goes_on_in_another_window_wakes_both),
    ("a_wake_is_heard_once_however_many_windows_it_went_through", a_wake_is_heard_once_however_many_windows_it_went_through),
    ("a_window_closes_in_the_middle_of_its_own_event", a_window_closes_in_the_middle_of_its_own_event),
    ("a_window_opened_after_one_closed_starts_clean", a_window_opened_after_one_closed_starts_clean),
    ("each_window_shows_its_own_tip", each_window_shows_its_own_tip),
    ("what_is_pasted_asked_and_typed_is_heard_in_that_order", what_is_pasted_asked_and_typed_is_heard_in_that_order),
    #[cfg(target_os = "linux")]
    ("each_window_keeps_its_size_under_its_name", each_window_keeps_its_size_under_its_name),
];

/// The pages in a window: only the Mac has a web view for them.
#[cfg(target_os = "macos")]
const PAGES: &[(&str, fn())] = web::CASES;
#[cfg(target_os = "linux")]
const PAGES: &[(&str, fn())] = &[];

/// Those that show their windows or write on the clipboard: they are left
/// out where somebody may be at work.
#[cfg(target_os = "linux")]
const SHOWN: &[(&str, fn())] = linux::SHOWN;
#[cfg(target_os = "macos")]
const SHOWN: &[(&str, fn())] = &[];

/// The window that heard something, by its name here, what it was told as,
/// and what.
type One = (&'static str, View, Event);

/// What the windows of a test heard, in the order it came.
#[derive(Clone, Default)]
struct Heard(Rc<RefCell<Vec<One>>>);

impl Heard {
    /// What this window heard since it was last asked of, in short, but for
    /// what it hears of itself as it opens.
    fn of(&self, name: &str) -> Vec<String> {
        let mut heard = self.0.borrow_mut();
        let (own, others) = std::mem::take(&mut *heard).into_iter().partition::<Vec<_>, _>(|(of, ..)| *of == name);
        *heard = others;
        assert!(own.iter().all(|(_, view, _)| *view == own[0].1), "{name} was told of something as another window");
        own.iter().filter(|(.., event)| !of_opening(event)).map(|(.., event)| short(event)).collect()
    }

    /// Turns the main loop until the window heard of something that begins so:
    /// what it heard by then.
    fn once(&self, name: &str, what: &str) -> Vec<String> {
        until(|| self.0.borrow().iter().any(|(of, _, event)| *of == name && short(event).starts_with(what)));
        self.of(name)
    }
}

/// What a window hears of itself as it opens.
fn of_opening(event: &Event) -> bool {
    matches!(event, Event::Resized { .. } | Event::Appearance)
}

/// An event in a word or two.
fn short(event: &Event) -> String {
    match event {
        Event::Key(Key { kind: Some(KeyKind::Down), text, .. }) => format!("key {text}"),
        Event::Key(key) => format!("{:?} {}", key.kind, key.base),
        Event::Mouse(mouse) => format!("{:?} {:.0}", mouse.kind, mouse.x).to_lowercase(),
        Event::Scroll(scroll) => format!("scroll {:.0}", scroll.x),
        event => format!("{event:?}").to_lowercase(),
    }
}

/// Keeps what its window hears, and then does what the test says.
struct Listener<F> {
    name: &'static str,
    heard: Heard,
    does: F,
}

impl<F: FnMut(View, &Event)> Handler for Listener<F> {
    fn event(&mut self, view: View, event: Event) {
        self.heard.0.borrow_mut().push((self.name, view, event.clone()));
        (self.does)(view, &event);
    }
}

/// Opens a window without showing it.
fn open(name: &'static str, heard: &Heard) -> Window {
    open_to(name, heard, |_, _| {})
}

fn open_to(name: &'static str, heard: &Heard, does: impl FnMut(View, &Event) + 'static) -> Window {
    let listener = Box::new(Listener { name, heard: heard.clone(), does });
    DEVICE.with(|device| Window::new(name, (400., 300.), device, true, false, listener)).unwrap()
}

/// How long what is to come is waited for: a busy computer takes its time.
const PATIENCE: Duration = Duration::from_secs(60);

/// Turns the main loop until `done`, while there is patience: whether it is.
fn until(done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + PATIENCE;
    while !done() {
        if Instant::now() > end {
            return false;
        }
        system::turn(Duration::from_millis(5));
    }
    true
}

/// A letter's key pressed alone, where a U.S. keyboard has it.
fn letter(of: &str) -> Key {
    let code = match of {
        "a" => 0,
        "b" => 11,
        "c" => 8,
        "t" => 17,
        _ => panic!("where is {of} on the keyboard?"),
    };
    Key { kind: Some(KeyKind::Down), code, characters: of.into(), base: of.into(), shifted: of.to_uppercase(), ..Key::default() }
}

const NEW_TAB: isize = 7;
const MENUS: &[Menu] = &[Menu { title: "File", items: &[MenuItem::Command("New Tab", NEW_TAB, "t", modifiers::COMMAND)] }];

/// The key the menus have for a new tab, which a window hears as `command(7)`.
fn new_tab() -> Key {
    Key { modifiers: modifiers::COMMAND, ..letter("t") }
}

fn two_windows_each_hear_their_own_events() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    for (window, name, still, key, x) in [(&one, "one", "other", "a", 10.), (&other, "other", "one", "b", 20.), (&one, "one", "other", "b", 30.)] {
        let view = window.view();
        view.focus(true);
        view.key(&letter(key)).unwrap();
        view.commit(key).unwrap();
        view.mouse(MouseKind::Moved, 0, x, 40., 0, 0).unwrap();
        view.leave();
        view.focus(false);
        assert_eq!(heard.of(name), ["focus(true)", &format!("key {key}"), &format!("text(\"{key}\")"), &format!("moved {x}"), "left", "focus(false)"]);
        view.waker().wake();
        assert_eq!(heard.once(name, "wake"), ["wake"]);
        view.request_frame();
        assert_eq!(heard.once(name, "frame"), ["frame"]);
        assert_eq!(heard.of(still), [""; 0]);
    }
}

/// As one window hears of a frame while a menu of the other is open.
fn a_window_is_told_of_something_in_the_middle_of_anothers_event() {
    let heard = Heard::default();
    let other = open("other", &heard);
    let told = other.view();
    let one = open_to("one", &heard, move |view, event| {
        if matches!(event, Event::Key(_)) {
            view.set_text_cursor(2, 4, 6, 8);
            // What a window is told in its own event waits until that is over.
            view.commit("one").unwrap();
            told.commit("other").unwrap();
        }
    });
    told.set_text_cursor(10, 12, 14, 16);
    one.view().key(&letter("a")).unwrap();
    let order: Vec<_> = heard.0.borrow().iter().filter(|(.., event)| !of_opening(event)).map(|(name, _, event)| (*name, short(event))).collect();
    assert_eq!(order, [("one", "key a".into()), ("other", "text(\"other\")".into()), ("one", "text(\"one\")".into())]);
    assert_eq!((heard.of("one").len(), heard.of("other").len()), (2, 1));
    assert_eq!([&one, &other].map(|window| window.view().text_cursor()), [[2, 4, 6, 8], [10, 12, 14, 16]]);
}

/// As one asks the others what they have before it goes on: it knows by the
/// time they are through. One that asks itself so hears it next.
fn a_window_hears_at_once_what_another_has_it_hear() {
    let heard = Heard::default();
    let (one, before) = (open("one", &heard), heard.clone());
    let there = one.view();
    let other = open_to("other", &heard, move |view, event| {
        if *event == Event::Focus(true) {
            view.hear();
            there.hear();
            assert_eq!(before.of("one"), ["wake"]);
            assert_eq!(before.of("other"), ["focus(true)"]);
        }
    });
    other.view().focus(true);
    assert_eq!(heard.of("other"), ["wake"]);
    // One that closed hears nothing.
    drop(one);
    there.hear();
    assert_eq!(heard.of("one"), [""; 0]);
}

fn a_command_of_the_menu_goes_to_the_window_that_had_the_keys_last() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    for window in [&one, &other] {
        window.view().set_menus(MENUS).unwrap();
    }
    for (window, name, still) in [(&one, "one", "other"), (&other, "other", "one"), (&one, "one", "other")] {
        let view = window.view();
        view.focus(true);
        view.key(&new_tab()).unwrap();
        // Also while none has them, as while a dialog is open.
        view.focus(false);
        view.key(&new_tab()).unwrap();
        assert_eq!(heard.of(name), ["focus(true)", "command(7)", "focus(false)", "command(7)"]);
        assert_eq!(heard.of(still), [""; 0]);
    }
    // The one that had them last is gone: they are the other's.
    drop(one);
    other.view().key(&new_tab()).unwrap();
    assert_eq!(heard.of("other"), ["command(7)"]);
}

/// What a window calls a command, and that it is ticked, stays so as the
/// command gets another key. The other window says nothing of it.
fn what_a_window_says_of_its_menus_holds_in_new_ones() {
    const OTHER_KEY: &[Menu] = &[Menu { title: "File", items: &[MenuItem::Command("New Tab", NEW_TAB, "b", modifiers::COMMAND)] }];
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    let give = |menus: &[Menu]| [&one, &other].map(|window| window.view().set_menus(menus).unwrap());
    let says = |window: &Window| {
        let view = window.view();
        view.focus(true);
        (view.menu_title(NEW_TAB).unwrap(), view.checked(NEW_TAB))
    };
    let (made, said) = (("New Tab".to_owned(), false), ("New Work".to_owned(), true));
    give(MENUS);
    one.view().retitle(NEW_TAB, "New Work").unwrap();
    one.view().check(NEW_TAB, true).unwrap();
    assert_eq!([says(&other), says(&one)], [made.clone(), said.clone()]);
    give(OTHER_KEY);
    assert_eq!([says(&other), says(&one)], [made, said]);
    // One hides it, and only its own menu has it no more.
    let shows = |window: &Window| {
        window.view().focus(true);
        let menus = window.view().menus().unwrap();
        let row = menus.lines().find(|line| line.starts_with("item New ")).unwrap();
        row.contains("\tvisible\t")
    };
    one.view().hide_item(NEW_TAB, true).unwrap();
    assert_eq!([shows(&other), shows(&one)], [true, false]);
    give(MENUS);
    assert_eq!([shows(&other), shows(&one)], [true, false]);
    one.view().hide_item(NEW_TAB, false).unwrap();
    give(OTHER_KEY);
    assert!(shows(&one) && one.view().hide_item(99, true).is_err());
    heard.of("one");
    one.view().key(&Key { modifiers: modifiers::COMMAND, ..letter("b") }).unwrap();
    assert_eq!(heard.of("one"), ["command(7)"]);
}

fn a_wake_for_a_window_that_went_does_nothing() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    let waker = one.view().waker();
    waker.wake();
    waker.wake_after(Duration::from_millis(1));
    drop(one);
    // Nor is one that opens after it woken in its place.
    let next = open("next", &heard);
    waker.wake_after(Duration::from_millis(1));
    std::thread::spawn(move || waker.wake()).join().unwrap();
    system::turn(Duration::from_millis(50));
    other.view().waker().wake();
    assert_eq!(heard.once("other", "wake"), ["wake"]);
    assert_eq!((heard.of("one"), heard.of("next")), (vec![], vec![]));
    next.view().waker().wake();
    assert_eq!(heard.once("next", "wake"), ["wake"]);
}

fn a_window_that_closes_hands_its_wakes_on() {
    let heard = Heard::default();
    let (one, two, other) = (open("one", &heard), open("two", &heard), open("other", &heard));
    let waker = one.view().waker();
    // Also one that was on its way as it closed, and each that comes after.
    waker.wake();
    one.view().hand_wakes(two.view());
    drop(one);
    assert_eq!(heard.once("two", "wake"), ["wake"]);
    waker.wake_after(Duration::from_millis(1));
    assert_eq!(heard.once("two", "wake"), ["wake"]);
    let elsewhere = waker.clone();
    std::thread::spawn(move || elsewhere.wake()).join().unwrap();
    assert_eq!(heard.once("two", "wake"), ["wake"]);
    // The one that got them closes too: they go on to the next.
    two.view().hand_wakes(other.view());
    drop(two);
    waker.wake();
    assert_eq!(heard.once("other", "wake"), ["wake"]);
    // What wakes no window wakes none of these.
    Waker::default().wake();
    system::turn(Duration::from_millis(50));
    assert_eq!(heard.of("other"), [""; 0]);
    // The next one closes while a wake is on its way there: that goes on too.
    let next = Rc::new(RefCell::new(Some(open("next", &heard))));
    let goes = next.clone();
    let last = open_to("last", &heard, move |view, event| {
        if matches!(event, Event::Wake)
            && let Some(next) = goes.take()
        {
            next.view().hand_wakes(view);
        }
    });
    other.view().hand_wakes(next.borrow().as_ref().unwrap().view());
    drop(other);
    waker.wake();
    last.view().waker().wake();
    system::turn(Duration::from_millis(100));
    assert!(next.borrow().is_none());
    assert_eq!(heard.of("last"), ["wake", "wake"]);
}

fn what_goes_on_in_another_window_wakes_both() {
    let heard = Heard::default();
    let (one, two) = (open("one", &heard), open("two", &heard));
    let [old, own] = [one.view().waker(), one.view().own_waker()];
    one.view().hand_wakes(two.view());
    let new = one.view().waker();
    // What was begun by then, whoever asks beside it, and how it asks.
    let ways: [&dyn Fn(); 4] = [
        &|| old.wake(),
        &|| old.wake_after(Duration::from_millis(1)),
        &|| [&new, &own, &old].into_iter().for_each(Waker::wake),
        &|| {
            let elsewhere = old.clone();
            std::thread::spawn(move || elsewhere.wake()).join().unwrap();
        },
    ];
    for (at, way) in ways.into_iter().enumerate() {
        way();
        assert_eq!((at, heard.once("one", "wake"), heard.once("two", "wake")), (at, vec!["wake".into()], vec!["wake".into()]));
    }
    // What was begun later is its own, as what stays with it is.
    for waker in [&new, &own] {
        waker.wake();
        waker.wake_after(Duration::from_millis(1));
    }
    system::turn(Duration::from_millis(50));
    assert_eq!(heard.of("two"), [""; 0]);
    assert!(!heard.of("one").is_empty());
    // It comes back and goes again: each is woken, and no more once that is
    // over.
    let there = two.view().waker();
    two.view().hand_wakes(one.view());
    one.view().hand_wakes(two.view());
    for waker in [&old, &new, &there] {
        waker.wake();
        assert!(!heard.once("one", "wake").is_empty() && !heard.once("two", "wake").is_empty());
        system::turn(Duration::from_millis(50));
        let _ = (heard.of("one"), heard.of("two"));
        system::turn(Duration::from_millis(50));
        assert_eq!((heard.of("one"), heard.of("two")), (vec![], vec![]));
    }
    // A window hands nothing to itself, where it would wake for ever.
    one.view().hand_wakes(one.view());
    old.wake();
    assert!(!heard.once("one", "wake").is_empty());
    system::turn(Duration::from_millis(50));
    let _ = heard.of("one");
    system::turn(Duration::from_millis(50));
    assert_eq!(heard.of("one"), [""; 0]);
    // The one it went to closes: what was begun wakes who is left.
    drop(two);
    old.wake();
    assert!(!heard.once("one", "wake").is_empty());
}

/// What was begun in a window goes on in each that is given something of it,
/// and back as that closes.
fn a_wake_is_heard_once_however_many_windows_it_went_through() {
    let heard = Heard::default();
    let one = open("one", &heard);
    let old = one.view().waker();
    for _ in 0..10 {
        let own = open("own", &heard);
        one.view().hand_wakes(own.view());
        own.view().hand_wakes(one.view());
    }
    // And each that is open yet hears it once, whichever way it came.
    let (two, three) = (open("two", &heard), open("three", &heard));
    for (from, to) in [(&one, &two), (&one, &three), (&three, &two)] {
        from.view().hand_wakes(to.view());
    }
    let names = ["one", "two", "three"];
    let ways: [&dyn Fn(); 2] = [&|| old.wake(), &|| old.wake_after(Duration::from_millis(1))];
    for way in ways {
        system::turn(Duration::from_millis(50));
        let _ = names.map(|name| heard.of(name));
        way();
        system::turn(Duration::from_millis(200));
        assert_eq!(names.map(|name| heard.of(name).iter().filter(|event| *event == "wake").count()), [1; 3]);
    }
}

fn a_window_closes_in_the_middle_of_its_own_event() {
    closes_in(&[
        ("key a", &|window| window.key(&letter("a")).unwrap()),
        ("text(\"a\")", &|window| window.commit("a").unwrap()),
        ("down 10", &|window| window.mouse(MouseKind::Down, 0, 10., 10., 0, 1).unwrap()),
        ("focus(true)", &|window| window.focus(true)),
        ("wake", &|window| window.waker().wake()),
        ("frame", &|window| window.request_frame()),
    ]);
}

/// How something begins that a window hears, and how it comes to hear it.
type Told<'a> = (&'a str, &'a dyn Fn(View));

/// Closes a window in the middle of each of these events: it hears nothing
/// after it, its handler goes once that is through with it, and the other
/// window goes on.
fn closes_in(ways: &[Told]) {
    let heard = Heard::default();
    let other = open("other", &heard);
    for (what, tell) in ways {
        let window: Rc<RefCell<Option<Window>>> = Rc::default();
        let (own, last, handler) = (window.clone(), (*what).to_owned(), Rc::new(()));
        let alive = Rc::downgrade(&handler);
        *window.borrow_mut() = Some(open_to("one", &heard, move |view, event| {
            if !short(event).starts_with(&last) {
                return;
            }
            // Of what it would hear next, it hears nothing.
            view.commit("b").unwrap();
            view.waker().wake();
            view.request_frame();
            view.tool_tip(Some("Close"));
            own.borrow_mut().take();
            let _ = (view.commit("c"), &handler);
            view.request_frame();
        }));
        let view = window.borrow().as_ref().unwrap().view();
        tell(view);
        until(|| window.borrow().is_none());
        // Its handler holds it: left open, it would be there in what comes
        // after.
        assert!(window.borrow_mut().take().is_none(), "{what} did not close it");
        system::turn(Duration::from_millis(20));
        assert!(heard.of("one").last().is_some_and(|last| last.starts_with(what)), "it heard something after {what}");
        assert!(alive.upgrade().is_none(), "the handler of a window closed in {what} is kept");
        other.view().key(&letter("b")).unwrap();
        assert_eq!(heard.of("other"), ["key b"]);
    }
}

fn a_window_opened_after_one_closed_starts_clean() {
    let heard = Heard::default();
    let one = open("one", &heard);
    let view = one.view();
    view.set_menus(MENUS).unwrap();
    view.retitle(NEW_TAB, "New Terminal").unwrap();
    view.check(NEW_TAB, true).unwrap();
    view.hide_item(NEW_TAB, true).unwrap();
    view.set_option(OptionKey::Alt);
    view.take_every_key(true);
    view.set_text_cursor(2, 4, 6, 8);
    view.set_size(500., 320.);
    view.tool_tip(Some("Close"));
    view.compose("´", 1).unwrap();
    view.enter_full_screen();
    view.waker().wake();
    view.request_frame();
    drop(one);
    let next = open("next", &heard);
    let view = next.view();
    view.set_menus(MENUS).unwrap();
    assert_eq!(view.menu_title(NEW_TAB).as_deref(), Some("New Tab"));
    assert!(!view.checked(NEW_TAB) && !view.menus().unwrap().contains("hidden\t"));
    assert_eq!((view.option(), view.text_cursor(), view.size()), (OptionKey::default(), [0; 4], (800, 600, 2.)));
    // Longer than a tip is held before it shows.
    system::turn(Duration::from_millis(600));
    assert_eq!((view.held_tip(), heard.of("next")), (None, vec![]));
    // No input method is in the middle of a word, and the menus have their
    // keys.
    view.key(&letter("a")).unwrap();
    view.key(&new_tab()).unwrap();
    assert_eq!(heard.of("next"), ["key a", "command(7)"]);
}

/// On a pasteboard of the window's own, so that it is nobody's at work.
fn what_is_pasted_asked_and_typed_is_heard_in_that_order() {
    let heard = Heard::default();
    let one = open("one", &heard);
    let view = one.view();
    assert_eq!(view.private_pasteboard_text(), None);
    view.use_private_pasteboard(&format!("com.bgnresearch.moonship.test.windows.{}", std::process::id())).unwrap();
    // What has a look has it beside the text, up to what is copied next.
    view.set_pasteboard_words("**words**", "<b>words</b>").unwrap();
    assert_eq!((view.private_pasteboard_text().as_deref(), view.private_pasteboard_html().as_deref()), (Some("**words**"), Some("<b>words</b>")));
    view.set_pasteboard_text("words").unwrap();
    assert_eq!((view.private_pasteboard_text().as_deref(), view.private_pasteboard_html()), (Some("words"), None));
    view.read_paste();
    view.key(&letter("a")).unwrap();
    let asked = view.ask_pasteboard(true);
    view.key(&letter("b")).unwrap();
    view.read_paste();
    let beside = view.ask_pasteboard(false);
    view.key(&letter("c")).unwrap();
    assert_ne!(asked, beside);
    let (pasted, told) = ("paste(\"words\")".to_owned(), |asked: usize| format!("pasteboard {{ asked: {asked}, text: some(\"words\") }}"));
    assert_eq!(heard.once("one", "key c"), [pasted.clone(), "key a".into(), told(asked), "key b".into(), pasted, told(beside), "key c".into()]);
    view.release_private_pasteboard();
}

fn each_window_shows_its_own_tip() {
    let heard = Heard::default();
    let (one, other) = (open("one", &heard), open("other", &heard));
    let shown = || [&one, &other].map(|window| window.view().held_tip());
    let tips = |of: [Option<&str>; 2]| of.map(|tip| tip.map(str::to_owned));
    one.view().tool_tip(Some("New Tab"));
    other.view().tool_tip(Some("Close"));
    assert!(until(|| shown() == tips([Some("New Tab"), Some("Close")])), "{:?}", shown());
    // Each is woken to draw its own.
    assert_eq!((heard.once("one", "wake"), heard.once("other", "wake")), (vec!["wake".to_owned()], vec!["wake".to_owned()]));
    // A press puts away the one of its window, which stays away as the
    // pointer goes from the other.
    assert!(one.view().put_tip_away() && !one.view().put_tip_away());
    assert_eq!(shown(), tips([None, Some("Close")]));
    one.view().tool_tip(Some("New Tab"));
    other.view().tool_tip(None);
    assert_eq!(shown(), [None, None]);
    // A tip goes with its window.
    one.view().tool_tip(Some("Settings"));
    other.view().tool_tip(Some("Close"));
    drop(one);
    assert!(until(|| other.view().held_tip().as_deref() == Some("Close")));
}

/// Not on macOS, which keeps a window's place in the defaults of the person
/// who runs this, whatever home the program is given.
#[cfg(target_os = "linux")]
fn each_window_keeps_its_size_under_its_name() {
    let heard = Heard::default();
    let sizes = [("Moonship", (640., 480.)), ("Second", (520., 360.))];
    let open_as = |name: &str| {
        let window = open("one", &heard);
        window.remember_frame(name).unwrap();
        window
    };
    let left = sizes.map(|(name, size)| {
        let window = open_as(name);
        window.view().set_size(size.0, size.1);
        window
    });
    drop(left);
    for (name, size) in sizes {
        let (width, height, scale) = open_as(name).view().size();
        assert_eq!((width as f64 / scale, height as f64 / scale), size, "{name}");
    }
}

/// Whether the windows of a test may show here.
fn may_show() -> bool {
    #[cfg(target_os = "linux")]
    return linux::nobody_is_at_work();
    #[cfg(target_os = "macos")]
    false
}

fn end(code: i32) -> ! {
    #[cfg(target_os = "linux")]
    linux::end(code);
    #[cfg(target_os = "macos")]
    std::process::exit(code)
}

/// What the command line asks for.
#[derive(Default)]
struct Asked {
    names: Vec<String>,
    skip: Vec<String>,
    exact: bool,
    list: bool,
    ignored: bool,
    only_ignored: bool,
}

impl Asked {
    fn new(mut words: impl Iterator<Item = String>) -> Self {
        let mut asked = Self::default();
        while let Some(word) = words.next() {
            match word.as_str() {
                "--exact" => asked.exact = true,
                "--list" => asked.list = true,
                "--include-ignored" => asked.ignored = true,
                "--ignored" => (asked.ignored, asked.only_ignored) = (true, true),
                "--skip" => asked.skip.extend(words.next()),
                // One that says something of libtest's own.
                "--test-threads" | "--format" | "--color" | "--logfile" | "-Z" => drop(words.next()),
                word if word.starts_with('-') => {}
                word => asked.names.push(word.to_owned()),
            }
        }
        asked
    }

    fn wants(&self, name: &str) -> bool {
        let is = |word: &String| if self.exact { name == word } else { name.contains(word.as_str()) };
        (self.names.is_empty() || self.names.iter().any(is)) && !self.skip.iter().any(is)
    }
}

fn main() {
    let asked = Asked::new(std::env::args().skip(1));
    let all: Vec<_> = CASES.iter().chain(system::CASES).chain(PAGES).chain(film::CASES).map(|case| (case, false)).chain(SHOWN.iter().map(|case| (case, true))).collect();
    let count = all.len();
    let chosen: Vec<_> = all.into_iter().filter(|((name, _), shown)| asked.wants(name) && (*shown || !asked.only_ignored)).collect();
    if asked.list {
        chosen.iter().for_each(|((name, _), _)| println!("{name}: test"));
        return;
    }
    // Before there is another thread, or anything of the system's.
    system::private_home();
    APP.with(|_| ());
    println!("\nrunning {} test{}", chosen.len(), if chosen.len() == 1 { "" } else { "s" });
    let begun = Instant::now();
    let (mut passed, mut ignored, mut failed) = (0, 0, Vec::new());
    for ((name, case), shown) in &chosen {
        print!("test {name} ... ");
        let _ = std::io::stdout().flush();
        let runs = !shown || asked.ignored || may_show();
        let done = catch_unwind(|| runs.then(case).is_some());
        println!("{}", match done {
            Ok(true) => {
                passed += 1;
                "ok"
            }
            Ok(false) => {
                ignored += 1;
                "ignored, it shows its windows"
            }
            Err(_) => {
                failed.push(name);
                "FAILED"
            }
        });
    }
    if !failed.is_empty() {
        println!("\nfailures:");
        failed.iter().for_each(|name| println!("    {name}"));
    }
    println!(
        "\ntest result: {}. {passed} passed; {} failed; {ignored} ignored; 0 measured; {} filtered out; finished in {:.2}s\n",
        if failed.is_empty() { "ok" } else { "FAILED" },
        failed.len(),
        count - chosen.len(),
        begun.elapsed().as_secs_f64(),
    );
    let _ = std::io::stdout().flush();
    end(if failed.is_empty() { 0 } else { 101 })
}
