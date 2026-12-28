//! A page that the system's own web view draws in a window's view, by the
//! real one: how it looks, what it can reach, and who has the pointer and the
//! keys over it. No window is shown for it. A page in one that is not on the
//! screen gets no frames, so what is told here is told without waiting for
//! one.
use std::cell::{Cell, RefCell};
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use desktop::web::{self, Made, Page, Place};
use desktop::window::{Event, Key, MouseKind, View, Web, WebPicture, Window, modifiers};

use super::{Heard, letter, open, open_to, until};

pub const CASES: &[(&str, fn())] = &[
    ("a_page_is_seen_as_it_is_and_says_what_our_script_says", a_page_is_seen_as_it_is_and_says_what_our_script_says),
    ("a_page_goes_nowhere_and_asks_the_web_at_one_door", a_page_goes_nowhere_and_asks_the_web_at_one_door),
    ("a_page_that_runs_nothing_still_has_our_script_beside_it", a_page_that_runs_nothing_still_has_our_script_beside_it),
    ("a_press_on_a_page_is_the_windows_to_hear_and_to_hand_on", a_press_on_a_page_is_the_windows_to_hear_and_to_hand_on),
    ("a_press_on_the_picture_of_a_page_goes_on_in_it", a_press_on_the_picture_of_a_page_goes_on_in_it),
    ("a_page_has_the_keys_until_escape_or_a_letter_for_the_window", a_page_has_the_keys_until_escape_or_a_letter_for_the_window),
    ("a_wheel_moves_a_page_only_where_that_goes_on", a_wheel_moves_a_page_only_where_that_goes_on),
    ("a_page_that_is_gone_says_nothing_and_gives_the_keys_back", a_page_that_is_gone_says_nothing_and_gives_the_keys_back),
];

/// Says what `tells` gives as soon as the page is there, and once more as it
/// is asked by `now()`: from the frame the page stands in.
fn beside(tells: &str) -> String {
    format!("if (self !== top && parent === top) {{ globalThis.now = () => webkit.messageHandlers.moonship.postMessage(String({tells})); addEventListener('DOMContentLoaded', now) }}")
}

fn page(view: View, id: u32, html: &str, beside: &str) -> Page {
    page_by(view, id, html, beside, true, 9)
}

fn page_by(view: View, id: u32, html: &str, beside: &str, runs: bool, door: u16) -> Page {
    // In a frame that is no place of its own, as whoever draws one has it.
    let html = format!("<!doctype html><base href='about:srcdoc'><meta charset=utf-8><style>html{{background:#204060;color:#fff}}body{{margin:0}}</style>{html}");
    let html = html.replace('&', "&amp;").replace('"', "&quot;");
    // Where no script runs, WebKit takes the words of a frame out as it reads
    // them: a script of ours makes the frame there.
    let holds = if runs { "<iframe sandbox='allow-scripts' srcdoc" } else { "<body data-page" };
    let html = format!("<!doctype html><style>html,body{{height:100%;margin:0}}iframe{{display:block;width:100%;height:100%;border:0}}</style>{holds}=\"{html}\">");
    let beside = &format!("{beside}; if (self === top) addEventListener('DOMContentLoaded', () => {{ const page = document.body.dataset.page; if (page) document.body.append(Object.assign(document.createElement('iframe'), {{ sandbox: 'allow-scripts', srcdoc: page }})) }})");
    let made = Made { html: &html, runs, first: "window.first = 'first'", beside, door };
    Page::open(view, id, &made, (400., 240.), 1.).unwrap()
}

fn at(x: f64, y: f64) -> Place {
    Place { x, y, width: 400., height: 240. }
}

/// What page `id` told since it was last asked, in words.
fn told(heard: &Heard, id: u32) -> Vec<String> {
    let mut all = heard.0.borrow_mut();
    let (own, others) = std::mem::take(&mut *all).into_iter().partition::<Vec<_>, _>(|(.., event)| matches!(event, Event::Web { page, .. } if *page == id));
    *all = others;
    let word = |event| match event {
        Event::Web { tells: Web::Said(said), .. } => said,
        Event::Web { tells: Web::Picture(picture), .. } => format!("{picture:?}"),
        Event::Web { tells, .. } => format!("{tells:?}").to_lowercase(),
        _ => unreachable!(),
    };
    own.into_iter().map(|(.., event)| word(event)).collect()
}

/// Waits until page `id` told `what`: all it told by then.
fn once(heard: &Heard, id: u32, what: &str) -> Vec<String> {
    let all = RefCell::new(Vec::new());
    let there = until(|| {
        all.borrow_mut().extend(told(heard, id));
        all.borrow().iter().any(|said| said == what)
    });
    assert!(there, "page {id} never told {what:?}: {:?}", all.borrow());
    all.into_inner()
}

/// What the window itself heard since, without the pages.
fn window(heard: &Heard) -> Vec<String> {
    let all: Vec<_> = std::mem::take(&mut *heard.0.borrow_mut());
    all.into_iter().filter(|(.., event)| !matches!(event, Event::Web { .. } | Event::Resized { .. } | Event::Appearance)).map(|(.., event)| super::short(&event)).collect()
}

/// How page `id` looks.
fn picture(heard: &Heard, page: &Page, most: usize) -> WebPicture {
    page.picture(most);
    let found = RefCell::new(None);
    until(|| {
        let event = heard.0.borrow_mut().extract_if(.., |(.., event)| matches!(event, Event::Web { page: of, tells: Web::Picture(_) } if *of == page.id())).next();
        if let Some((.., Event::Web { tells: Web::Picture(picture), .. })) = event {
            *found.borrow_mut() = Some(picture);
        }
        found.borrow().is_some()
    });
    found.into_inner().flatten().expect("no picture")
}

fn color(picture: &WebPicture, x: usize, y: usize) -> [u8; 4] {
    picture.pixels[(y * picture.width + x) * 4..][..4].try_into().unwrap()
}

fn near(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3)
}

fn a_page_is_seen_as_it_is_and_says_what_our_script_says() {
    let heard = Heard::default();
    let window = open("one", &heard);
    let html = "<div style='height:60px;background:#c02020'></div><p id=p>words</p><script>document.title = window.first + typeof webkit</script>";
    let page = page(window.view(), 1, html, &beside("[document.title, innerWidth, typeof window.first, document.querySelector('div').offsetHeight]"));
    // The page's own window has what is said first, and nobody to speak to;
    // ours has nothing of the page's. A window in a test has two pixels to a
    // point.
    once(&heard, 1, "firstundefined,200,undefined,60");
    let whole = picture(&heard, &page, usize::MAX);
    let to = whole.width as f64 / 400.;
    assert!(near(color(&whole, whole.width / 2, (20. * 2. * to) as usize), [0xc0, 0x20, 0x20, 0xff]), "{whole:?}");
    assert!(near(color(&whole, whole.width - 2, whole.height - 2), [0x20, 0x40, 0x60, 0xff]), "{whole:?}");
    // No more pixels than were asked for, in the same shape.
    let less = picture(&heard, &page, whole.width * whole.height / 4);
    assert!(less.width * less.height <= whole.width * whole.height / 4 + whole.width && less.width.abs_diff(whole.width / 2) <= 2, "{less:?} of {whole:?}");
    // Larger units leave it less room.
    page.zoom(2.);
    page.run("setTimeout(now, 100)");
    once(&heard, 1, "firstundefined,100,undefined,60");
}

/// Who listens where a page's connections go, and what it was asked first:
/// it lets nobody through.
fn door() -> (u16, Arc<Mutex<Vec<Vec<u8>>>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let all = asked.clone();
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let Ok(mut client) = client else { return };
            let all = all.clone();
            std::thread::spawn(move || {
                let (mut hello, mut asks) = ([0; 3], [0; 5]);
                let _ = client.set_read_timeout(Some(Duration::from_secs(20)));
                if client.read_exact(&mut hello).is_err() || client.write_all(&[5, 0]).is_err() || client.read_exact(&mut asks).is_err() {
                    return;
                }
                let mut name = vec![0; asks[4] as usize + 2];
                let _ = client.read_exact(&mut name);
                assert_eq!((hello, &asks[..4]), ([5, 1, 0], &[5, 1, 0, 3][..]));
                all.lock().unwrap().push(name);
                let _ = client.write_all(&[5, 2, 0, 1, 0, 0, 0, 0, 0, 0]);
            });
        }
    });
    (port, asked)
}

fn a_page_goes_nowhere_and_asks_the_web_at_one_door() {
    let heard = Heard::default();
    let window = open("one", &heard);
    let (door, asked) = door();
    // Everything a page can do to go or to reach somewhere, none of which its
    // document forbids here: the view alone holds it.
    let html = r##"<a id=out href="https://out.example/">out</a><a id=part href="#there">part</a><div style="height:900px"></div><p id=there>there</p>
<img src="https://picture.example/a.png"><form id=form action="https://form.example/"></form>
<script>
const tries = [() => fetch("https://fetch.example/"), () => new WebSocket("wss://socket.example/"), () => navigator.sendBeacon("https://beacon.example/"),
  () => window.open("https://window.example/"), () => location = "https://location.example/", () => document.getElementById("form").submit(), () => out.click(),
  () => { const link = document.createElement("link"); link.rel = "preconnect"; link.href = "https://knock.example/"; document.head.append(link) },
  () => document.body.append(Object.assign(document.createElement("iframe"), { srcdoc: "<img src=https://within.example/>" })),
  () => document.body.append(Object.assign(document.createElement("iframe"), { src: "https://frame.example/" }))];
for (const one of tries) try { Promise.resolve(one()).catch(() => {}) } catch {}
// Nor has it anything of the document around it, or of a frame of its own.
let near = "done";
const own = document.body.appendChild(document.createElement("iframe"));
for (const other of [parent, own.contentWindow]) try { near = String(other.document) } catch {}
setTimeout(() => { part.click(); document.title = near }, 300);
</script>"##;
    let page = page_by(window.view(), 2, html, &beside("[document.title, location.href, there.textContent, scrollY > 0]"), true, door);
    let said = |what: &str| {
        until(|| {
            page.run("now()");
            super::system::turn(Duration::from_millis(100));
            told(&heard, 2).iter().any(|said| said == what)
        })
    };
    // It is where it was, at another part of itself.
    assert!(said("done,about:srcdoc#there,there,true"));
    assert!(until(|| asked.lock().unwrap().iter().any(|name| name.starts_with(b"picture.example"))));
    // Give what would come late its time. WebKit knocks at the place of a
    // link before it asks whether to go there: that is at the door as well.
    super::system::turn(Duration::from_millis(500));
    let asked = asked.lock().unwrap().clone();
    assert!(asked.iter().all(|name| name.ends_with(b".example\x01\xbb") && !name.starts_with(b"within")), "{asked:?}");
    assert!(said("done,about:srcdoc#there,there,true"));
}

fn a_page_that_runs_nothing_still_has_our_script_beside_it() {
    let heard = Heard::default();
    let window = open("one", &heard);
    let html = "<script>document.title = 'ran'</script><p onclick='this.textContent = 1'>words</p>";
    let page = page_by(window.view(), 3, html, &beside("[document.title, document.querySelector('p').textContent]"), false, 9);
    once(&heard, 3, ",words");
    page.run("document.querySelector('p').click(); now()");
    once(&heard, 3, ",words");
}

/// A page with something to press, to write in and to scroll, each by itself
/// in a row of a hundred units.
const PARTS: &str = "<style>*{box-sizing:border-box}div,button,textarea{display:block;width:200px;height:40px;margin:0;border:0;padding:0;font:16px sans-serif}</style>
<button onclick='pressed = (window.pressed ?? 0) + 1; this.dataset.pressed = pressed' onmousemove='this.dataset.moved = event.buttons'>press</button>
<textarea></textarea>
<div id=scrolls style='overflow:auto'><div style='height:400px'>long</div></div>";
const SAYS: &str = "[document.querySelector('button').dataset.pressed ?? 0, document.querySelector('button').dataset.moved ?? '-', document.querySelector('textarea').value, document.querySelector('#scrolls').scrollTop, document.activeElement.localName]";

fn parts(window: &Window, id: u32, heard: &Heard) -> Page {
    let page = page(window.view(), id, PARTS, &beside(SAYS));
    once(heard, id, "0,-,,0,body");
    page
}

/// Asks the page until it says so.
fn says(heard: &Heard, page: &Page, what: &str) {
    let last = RefCell::new(String::new());
    let there = until(|| {
        page.run("now()");
        super::system::turn(Duration::from_millis(30));
        let said = told(heard, page.id());
        if let Some(said) = said.last() {
            last.borrow_mut().clone_from(said);
        }
        said.iter().any(|said| said == what)
    });
    assert!(there, "it says {:?} and never {what:?}", last.borrow());
}

fn press(view: View, x: f64, y: f64) {
    view.mouse(MouseKind::Down, 0, x, y, 0, 1).unwrap();
    view.mouse(MouseKind::Up, 0, x, y, 0, 1).unwrap();
}

/// A window that hands on what is pressed `within` that place to the page it
/// is given then, as the App does where a page is what was pressed.
fn hands_on(heard: &Heard, within: Place) -> (Window, Rc<RefCell<Option<Page>>>) {
    let there = Rc::new(RefCell::new(None::<Page>));
    let page = there.clone();
    let window = open_to("one", heard, move |_, event| {
        if let (Event::Mouse(mouse), Some(page)) = (event, page.borrow().as_ref())
            && (mouse.kind, mouse.button) == (MouseKind::Down, 0)
            && (within.x..within.x + within.width).contains(&mouse.x)
            && (within.y..within.y + within.height).contains(&mouse.y)
        {
            page.takes_press();
        }
    });
    (window, there)
}

fn a_press_on_a_page_is_the_windows_to_hear_and_to_hand_on() {
    let heard = Heard::default();
    let (one, there) = hands_on(&heard, at(100., 200.));
    let view = one.view();
    *there.borrow_mut() = Some(parts(&one, 4, &heard));
    let with = |run: &dyn Fn(&Page)| run(there.borrow().as_ref().unwrap());
    // It is there, and not seen: a press is the window's alone.
    with(&|page| page.stand(at(100., 200.), None));
    press(view, 200., 240.);
    assert_eq!(window(&heard), ["down 200", "up 200"]);
    // Of what is seen of it the button is half cut off. The window hears of
    // the press, and nothing of what comes of it.
    with(&|page| page.stand(at(100., 200.), Some(Place { x: 0., y: 240., width: 800., height: 300. })));
    press(view, 200., 250.);
    assert_eq!(window(&heard), ["down 200"]);
    with(&|page| says(&heard, page, "1,-,,0,body"));
    // Beside it, and once it is out of sight again, it is the window's.
    press(view, 90., 250.);
    with(&|page| page.stand(at(100., 200.), None));
    press(view, 200., 250.);
    assert_eq!(window(&heard), ["down 90", "up 90", "down 200", "up 200"]);
    with(&|page| says(&heard, page, "1,-,,0,body"));
    // One the window keeps for itself, as with a menu open, is not the
    // page's at all.
    let kept = open("two", &heard);
    let page = parts(&kept, 14, &heard);
    page.stand(at(0., 0.), Some(at(0., 0.)));
    press(kept.view(), 100., 40.);
    assert_eq!(window(&heard), ["down 100", "up 100"]);
    says(&heard, &page, "0,-,,0,body");
    there.take();
}

fn a_press_on_the_picture_of_a_page_goes_on_in_it() {
    let heard = Heard::default();
    let (there, went) = (Rc::new(RefCell::new(None::<Page>)), Rc::new(Cell::new(None)));
    let (page, took) = (there.clone(), went.clone());
    // The window has a picture of it until the button goes down there.
    let one = open_to("one", &heard, move |_, event| {
        if let (Event::Mouse(mouse), Some(page)) = (event, page.borrow().as_ref())
            && mouse.kind == MouseKind::Down
        {
            page.stand(at(0., 0.), Some(at(0., 0.)));
            took.set(Some(page.takes_press()));
        }
    });
    let view = one.view();
    *there.borrow_mut() = Some(parts(&one, 5, &heard));
    let with = |run: &dyn Fn(&Page)| run(there.borrow().as_ref().unwrap());
    with(&|page| page.stand(at(0., 0.), None));
    view.mouse(MouseKind::Down, 0, 100., 40., 0, 1).unwrap();
    assert_eq!((went.take(), window(&heard)), (Some(true), vec!["down 100".into()]));
    // AppKit gives the view what comes of a press it got.
    with(&|page| page.stand(at(0., 0.), None));
    view.mouse(MouseKind::Dragged, 0, 110., 40., 0, 0).unwrap();
    view.mouse(MouseKind::Up, 0, 110., 40., 0, 1).unwrap();
    assert_eq!(window(&heard), [""; 0]);
    with(&|page| says(&heard, page, "1,1,,0,body"));
    // And what comes after that is its own again.
    view.mouse(MouseKind::Moved, 0, 120., 40., 0, 0).unwrap();
    view.mouse(MouseKind::Up, 0, 120., 40., 0, 1).unwrap();
    assert_eq!(window(&heard), ["moved 120", "up 120"]);
    // Out of any press there is none to go on.
    with(&|page| assert!(!page.takes_press()));
    there.take();
}

fn a_page_has_the_keys_until_escape_or_a_letter_for_the_window() {
    let heard = Heard::default();
    let (one, there) = hands_on(&heard, at(0., 0.));
    let view = one.view();
    *there.borrow_mut() = Some(parts(&one, 6, &heard));
    let borrowed = there.borrow();
    let page = borrowed.as_ref().unwrap();
    let key = |code: u16, characters: &str| Key { kind: Some(desktop::window::KeyKind::Down), code, characters: characters.into(), base: characters.into(), shifted: characters.into(), ..Key::default() };
    page.stand(at(0., 0.), Some(at(0., 0.)));
    assert_eq!(web::with_keys(view), None);
    // Its button is pressed: nothing there takes what is typed.
    press(view, 100., 40.);
    assert_eq!((web::with_keys(view), told(&heard, 6)), (Some(6), vec!["keys(true)".into()]));
    window(&heard);
    view.key(&letter("a")).unwrap();
    assert_eq!((window(&heard), web::with_keys(view)), (vec!["key a".into()], None));
    // Its field is, and has what is typed, also what the window has else.
    press(view, 100., 120.);
    page.types(true);
    view.key(&letter("b")).unwrap();
    says(&heard, page, "1,-,b,0,textarea");
    view.key(&Key { modifiers: modifiers::COMMAND, ..key(0x7b, "\u{f702}") }).unwrap();
    view.key(&letter("c")).unwrap();
    says(&heard, page, "1,-,cb,0,textarea");
    assert_eq!((window(&heard), web::with_keys(view)), (vec!["down 100".into()], Some(6)));
    // Escape gives them back, and the page hears nothing of it.
    view.key(&key(0x35, "\u{1b}")).unwrap();
    assert_eq!((window(&heard), web::with_keys(view)), (vec![], None));
    view.key(&letter("a")).unwrap();
    assert_eq!(window(&heard), ["key a"]);
    says(&heard, page, "1,-,cb,0,textarea");
    // The window takes them back itself, once.
    press(view, 100., 120.);
    assert!(web::take_keys_back(view) && !web::take_keys_back(view));
    drop(borrowed);
    there.take();
}

fn a_wheel_moves_a_page_only_where_that_goes_on() {
    let heard = Heard::default();
    let one = open("one", &heard);
    let view = one.view();
    let page = parts(&one, 7, &heard);
    page.stand(at(0., 0.), Some(at(0., 0.)));
    // A quarter of a second lies between two turns that belong together.
    let rest = || super::system::turn(Duration::from_millis(400));
    view.scroll(0, -20, true, 100., 200.).unwrap();
    assert_eq!(window(&heard), ["scroll 100"]);
    rest();
    page.scrolls(web::DOWN);
    // Up is not its way: what goes on right after stays with who began.
    view.scroll(0, 20, true, 100., 200.).unwrap();
    view.scroll(0, -20, true, 100., 200.).unwrap();
    assert_eq!(window(&heard), ["scroll 100", "scroll 100"]);
    rest();
    view.scroll(0, -20, true, 100., 200.).unwrap();
    says(&heard, &page, "0,-,,20,body");
    // Its end does not hand the same turn on.
    page.scrolls(web::UP);
    rest();
    let begun = Instant::now();
    view.scroll(0, 20, true, 100., 200.).unwrap();
    page.scrolls(0);
    view.scroll(0, 20, true, 100., 200.).unwrap();
    assert!(begun.elapsed() > Duration::from_millis(200) || window(&heard).is_empty());
    says(&heard, &page, "0,-,,0,body");
}

fn a_page_that_is_gone_says_nothing_and_gives_the_keys_back() {
    let heard = Heard::default();
    let (one, there) = hands_on(&heard, at(0., 0.));
    let view = one.view();
    let page = parts(&one, 8, &heard);
    page.stand(at(0., 0.), Some(at(0., 0.)));
    *there.borrow_mut() = Some(page);
    press(view, 100., 40.);
    assert_eq!(web::with_keys(view), Some(8));
    window(&heard);
    let page = there.take().unwrap();
    page.run("setInterval(now, 1)");
    page.picture(usize::MAX);
    drop(page);
    assert_eq!(web::with_keys(view), None);
    view.key(&letter("a")).unwrap();
    press(view, 100., 40.);
    super::system::turn(Duration::from_millis(300));
    assert_eq!((told(&heard, 8), window(&heard)), (vec![], vec!["key a".into(), "down 100".into(), "up 100".into()]));
    // Another is opened in the same window as if none had been there.
    let next = parts(&one, 9, &heard);
    next.stand(at(0., 0.), Some(at(0., 0.)));
    *there.borrow_mut() = Some(next);
    press(view, 100., 40.);
    says(&heard, there.borrow().as_ref().unwrap(), "1,-,,0,body");
    there.take();
}
