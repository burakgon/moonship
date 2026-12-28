//! What a view tells macOS's own accessibility of what it draws, for
//! VoiceOver and whatever else asks for it: an `NSAccessibilityElement` for
//! each thing, under the view, and what is new spoken. From the SDK's
//! headers: `NSAccessibilityProtocols.h`, `NSAccessibilityElement.h`,
//! `NSAccessibilityConstants.h` and `NSAccessibility.h`, whose constants have
//! their names as their values.
//!
//! Nothing is made or told until the system asks for what is in a window, or
//! while VoiceOver runs.

use std::cell::{Cell, RefCell};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::appkit::heard::{Heard, Part};
use crate::appkit::{self, Event, View};
use crate::cf;
use crate::frameworks::{CGPoint, CGRect, CGSize};
use crate::objc::{self, ClassDecl, Encode, Id, Retained, Sel, methods};

/// `NSRange`, in UTF-16 units.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Range {
    location: usize,
    length: usize,
}

// SAFETY: the encoding `@encode` gives NSRange.
unsafe impl Encode for Range {
    const ENCODING: &'static str = "{_NSRange=QQ}";
}

methods! {
    fn alloc() -> Id = Class c"NSObject" c"alloc";
    fn init() -> Id = Instance c"NSObject" c"init";
    fn array_with(objects: *mut Id, count: usize) -> Id = Class c"NSArray" c"arrayWithObjects:count:";
    fn dictionary_with(objects: *mut Id, keys: *mut Id, count: usize) -> Id = Class c"NSDictionary" c"dictionaryWithObjects:forKeys:count:";
    fn number(value: isize) -> Id = Class c"NSNumber" c"numberWithInteger:";
    fn shared_workspace() -> Id = Class c"NSWorkspace" c"sharedWorkspace";
    fn voice_over() -> bool = Instance c"NSWorkspace" c"isVoiceOverEnabled";
    fn view_window() -> Id = Instance c"NSView" c"window";
    fn to_window(rect: CGRect, view: Id) -> CGRect = Instance c"NSView" c"convertRect:toView:";
    fn to_screen(rect: CGRect) -> CGRect = Instance c"NSWindow" c"convertRectToScreen:";
    fn parent() -> Id = Instance c"NSAccessibilityElement" c"accessibilityParent";
    fn set_parent(parent: Id) = Instance c"NSAccessibilityElement" c"setAccessibilityParent:";
    fn set_role(role: Id) = Instance c"NSAccessibilityElement" c"setAccessibilityRole:";
    fn set_label(label: Id) = Instance c"NSAccessibilityElement" c"setAccessibilityLabel:";
    fn set_value(value: Id) = Instance c"NSAccessibilityElement" c"setAccessibilityValue:";
    fn set_focused(focused: bool) = Instance c"NSAccessibilityElement" c"setAccessibilityFocused:";
    fn set_selected(selected: bool) = Instance c"NSAccessibilityElement" c"setAccessibilitySelected:";
    fn set_expanded(expanded: bool) = Instance c"NSAccessibilityElement" c"setAccessibilityExpanded:";
    fn set_caret(range: Range) = Instance c"NSAccessibilityElement" c"setAccessibilitySelectedTextRange:";
    fn set_length(count: isize) = Instance c"NSAccessibilityElement" c"setAccessibilityNumberOfCharacters:";
}

crate::dl::framework! {
    pub struct Speaks = c"/System/Library/Frameworks/AppKit.framework/AppKit";
    fn {
        fn NSAccessibilityPostNotification(element: Id, notification: Id);
        fn NSAccessibilityPostNotificationWithUserInfo(element: Id, notification: Id, info: Id);
    }
    const {
    }
}

fn speaks() -> Option<&'static Speaks> {
    static SPEAKS: OnceLock<Option<Speaks>> = OnceLock::new();
    SPEAKS.get_or_init(|| Speaks::load().ok()).as_ref()
}

/// How long after the system asked last a window goes on telling, and how
/// often it is looked whether VoiceOver runs.
const ASKED: Duration = Duration::from_secs(60);
const LOOKED: Duration = Duration::from_secs(2);

struct Told {
    element: Retained,
    heard: Heard,
}

/// What one window told.
#[derive(Default)]
pub(crate) struct Reader {
    told: RefCell<Vec<Told>>,
    asked: Cell<Option<Instant>>,
    voice: Cell<Option<(Instant, bool)>>,
}

impl Reader {
    /// The window's number of pixels to a point goes with the call.
    fn element(&self, key: &str) -> Option<Retained> {
        self.told.borrow().iter().find(|told| told.heard.key == key).map(|told| told.element.clone())
    }

    fn of(&self, element: Id) -> Option<Heard> {
        self.told.borrow().iter().find(|told| told.element.id() == element).map(|told| told.heard.clone())
    }
}

fn role(part: Part) -> &'static str {
    match part {
        Part::Words => "AXStaticText",
        Part::Heading => "AXHeading",
        Part::Button => "AXButton",
        Part::Link => "AXLink",
        Part::Picture => "AXImage",
        Part::Field => "AXTextArea",
    }
}

/// The class of the elements, which tell where they are as they are asked:
/// a window may have moved since.
fn class() -> Option<Id> {
    static CLASS: OnceLock<usize> = OnceLock::new();
    let class = *CLASS.get_or_init(|| {
        let Some(mut decl) = ClassDecl::new(c"MoonshipHeard", c"NSAccessibilityElement") else { return 0 };
        let made = decl.method(c"accessibilityFrame", frame as extern "C" fn(Id, Sel) -> CGRect)
            && decl.method(c"accessibilityPerformPress", press as extern "C" fn(Id, Sel) -> bool)
            && decl.method(c"accessibilityStringForRange:", string_for as extern "C" fn(Id, Sel, Range) -> Id)
            && decl.method(c"accessibilitySelectedText", selected_text as extern "C" fn(Id, Sel) -> Id)
            && decl.method(c"accessibilityLineForIndex:", line_for as extern "C" fn(Id, Sel, isize) -> isize)
            && decl.method(c"accessibilityRangeForLine:", range_for as extern "C" fn(Id, Sel, isize) -> Range);
        if made { decl.register() as usize } else { 0 }
    });
    (class != 0).then_some(class as Id)
}

/// What the view told of this element, and the view.
fn heard(element: Id) -> Option<(Id, Heard)> {
    // SAFETY: an element made here, whose parent is a view of ours, which
    // AppKit keeps as weakly as it says.
    let view = unsafe { parent(element) };
    if view.is_null() {
        return None;
    }
    Some((view, appkit::reader_of(view).of(element)?))
}

extern "C" fn frame(this: Id, _: Sel) -> CGRect {
    let Some((view, heard)) = heard(this) else { return CGRect::default() };
    let scale = View::of(view).points();
    let [x, y, width, height] = heard.place.map(|n| f64::from(n) / scale);
    // SAFETY: a live view, which counts from its top as the places do.
    unsafe {
        let window = view_window(view);
        if window.is_null() {
            return CGRect::default();
        }
        to_screen(window, to_window(view, CGRect { origin: CGPoint { x, y }, size: CGSize { width, height } }, std::ptr::null_mut()))
    }
}

extern "C" fn press(this: Id, _: Sel) -> bool {
    let Some((view, heard)) = heard(this).filter(|(_, heard)| heard.part != Part::Words) else { return false };
    appkit::deliver(view, Event::Heard(heard.key));
    true
}

/// A string of the caller's, or nil.
fn given(text: &str) -> Id {
    let Ok(string) = cf::string(text) else { return std::ptr::null_mut() };
    // SAFETY: a live string, which the pool the caller has lets go of.
    unsafe { objc::autoreleased(string.as_id()) }
}

/// What a range of UTF-16 units holds.
fn part_of(text: &str, range: Range) -> String {
    String::from_utf16_lossy(&text.encode_utf16().skip(range.location).take(range.length).collect::<Vec<_>>())
}

/// So many characters, in UTF-16 units.
fn units(text: &str, chars: usize) -> usize {
    text.chars().take(chars).map(char::len_utf16).sum()
}

fn caret(heard: &Heard) -> Range {
    let (at, chosen) = heard.caret;
    let location = units(&heard.value, at);
    Range { location, length: units(&heard.value, at + chosen) - location }
}

/// The lines, each from where to where, its break with it.
fn lines(text: &str) -> Vec<Range> {
    let mut at = 0;
    let mut all: Vec<Range> = text
        .split_inclusive('\n')
        .map(|line| {
            let length = line.encode_utf16().count();
            at += length;
            Range { location: at - length, length }
        })
        .collect();
    if text.is_empty() || text.ends_with('\n') {
        all.push(Range { location: at, length: 0 });
    }
    all
}

extern "C" fn string_for(this: Id, _: Sel, range: Range) -> Id {
    heard(this).map_or(std::ptr::null_mut(), |(_, heard)| given(&part_of(&heard.value, range)))
}

extern "C" fn selected_text(this: Id, _: Sel) -> Id {
    heard(this).map_or(std::ptr::null_mut(), |(_, heard)| given(&part_of(&heard.value, caret(&heard))))
}

extern "C" fn line_for(this: Id, _: Sel, index: isize) -> isize {
    let Some((_, heard)) = heard(this) else { return 0 };
    let index = usize::try_from(index).unwrap_or(0);
    lines(&heard.value).iter().rposition(|line| line.location <= index).unwrap_or(0) as isize
}

extern "C" fn range_for(this: Id, _: Sel, line: isize) -> Range {
    let Some((_, heard)) = heard(this) else { return Range::default() };
    usize::try_from(line).ok().and_then(|line| lines(&heard.value).get(line).copied()).unwrap_or_default()
}

/// The view's own children for the system: what was told of last. That it
/// asks has the window tell from now on.
pub(crate) extern "C" fn children(this: Id, _: Sel) -> Id {
    let reader = appkit::reader_of(this);
    let since = reader.asked.replace(Some(Instant::now()));
    if since.is_none_or(|since| since.elapsed() > ASKED) {
        View::of(this).own_waker().wake();
        View::of(this).request_frame();
    }
    let mut all: Vec<Id> = reader.told.borrow().iter().map(|told| told.element.id()).collect();
    let Some(array) = objc::class(c"NSArray") else { return std::ptr::null_mut() };
    // SAFETY: live elements, which the array holds.
    unsafe { array_with(array, all.as_mut_ptr(), all.len()) }
}

pub(crate) extern "C" fn is_element(_: Id, _: Sel) -> bool {
    true
}

pub(crate) extern "C" fn view_role(_: Id, _: Sel) -> Id {
    given("AXGroup")
}

/// What has the keyboard, or the view.
pub(crate) extern "C" fn focused(this: Id, _: Sel) -> Id {
    let reader = appkit::reader_of(this);
    let told = reader.told.borrow();
    told.iter().find(|told| told.heard.keys).map_or(this, |told| told.element.id())
}

/// What is at a point of the screen: the last told of there, as that lies
/// over what is under it.
pub(crate) extern "C" fn hit(this: Id, _: Sel, point: CGPoint) -> Id {
    let reader = appkit::reader_of(this);
    let all: Vec<Id> = reader.told.borrow().iter().map(|told| told.element.id()).collect();
    let within = |r: CGRect| (r.origin.x..r.origin.x + r.size.width).contains(&point.x) && (r.origin.y..r.origin.y + r.size.height).contains(&point.y);
    all.into_iter().rev().find(|element| within(frame(*element, objc::sel(c"accessibilityFrame")))).unwrap_or(this)
}

fn post(element: Id, name: &str) {
    if let (Some(speaks), Ok(name)) = (speaks(), cf::string(name)) {
        // SAFETY: a live element and a live string.
        unsafe { (speaks.NSAccessibilityPostNotification)(element, name.as_id()) }
    }
}

impl View {
    /// Whether anybody hears what is told of the window: VoiceOver runs, or
    /// the system asked for it a moment ago.
    pub fn is_heard(self) -> bool {
        let reader = appkit::reader_of(self.id());
        if reader.asked.get().is_some_and(|asked| asked.elapsed() < ASKED) {
            return true;
        }
        let runs = match reader.voice.get().filter(|(since, _)| since.elapsed() < LOOKED) {
            Some((_, runs)) => runs,
            None => {
                // SAFETY: the shared workspace lives as long as the process.
                let runs = objc::class(c"NSWorkspace").is_some_and(|class| unsafe { voice_over(shared_workspace(class)) });
                reader.voice.set(Some((Instant::now(), runs)));
                runs
            }
        };
        runs
    }

    /// Tells what is in the window now. What was there before and is there
    /// still is the same thing to the system.
    pub fn tell(self, all: Vec<Heard>) {
        let (reader, Some(class)) = (appkit::reader_of(self.id()), class()) else { return };
        objc::autoreleasepool(|| {
            let mut before = reader.told.take();
            let (mut moved, mut said) = (before.len() != all.len(), Vec::new());
            let mut now = Vec::with_capacity(all.len());
            for (at, heard) in all.into_iter().enumerate() {
                let same = before.get(at).filter(|told| told.heard.key == heard.key).map(|_| at).or_else(|| before.iter().position(|told| told.heard.key == heard.key));
                moved |= same != Some(at);
                let (element, was) = match same {
                    Some(k) => {
                        let told = &mut before[k];
                        // Its place keeps the others where they were.
                        (told.element.clone(), Some(std::mem::replace(&mut told.heard, Heard::new("", Part::Words, "", [0; 4]))))
                    }
                    None => {
                        // SAFETY: an element made here, this side's own.
                        let Some(element) = (unsafe { Retained::take(init(alloc(class))) }) else { continue };
                        // SAFETY: a live element and view.
                        unsafe { set_parent(element.id(), self.id()) };
                        (element, None)
                    }
                };
                if was.as_ref() != Some(&heard) {
                    said.extend(set(&element, &heard, was.as_ref()).into_iter().map(|name| (element.clone(), name)));
                }
                now.push(Told { element, heard });
            }
            reader.told.replace(now);
            // The system may ask at once what is there.
            if moved {
                post(self.id(), "AXLayoutChanged");
            }
            said.into_iter().for_each(|(element, name)| post(element.id(), name));
        });
    }

    /// Has the screen reader say `words`: at once and in place of what it
    /// says where that is `now`, else after it.
    pub fn announce(self, words: &str, now: bool) {
        let (Some(speaks), Some(dictionary), Some(numbers)) = (speaks(), objc::class(c"NSDictionary"), objc::class(c"NSNumber")) else { return };
        let (Ok(name), Ok(words), Ok(says), Ok(rank)) = (cf::string("AXAnnouncementRequested"), cf::string(words), cf::string("AXAnnouncementKey"), cf::string("AXPriorityKey")) else { return };
        objc::autoreleasepool(|| {
            // SAFETY: a live view and window, and what is told lives within
            // the pool.
            unsafe {
                let window = view_window(self.id());
                if window.is_null() {
                    return;
                }
                let mut values = [words.as_id(), number(numbers, if now { 90 } else { 50 })];
                let mut keys = [says.as_id(), rank.as_id()];
                let info = dictionary_with(dictionary, values.as_mut_ptr(), keys.as_mut_ptr(), 2);
                (speaks.NSAccessibilityPostNotificationWithUserInfo)(window, name.as_id(), info);
            }
        });
    }

    /// What the system is given for what the window told of, as it would
    /// read it: for tests.
    pub fn presses_heard(self, key: &str) -> bool {
        appkit::reader_of(self.id()).element(key).is_some_and(|element| press(element.id(), objc::sel(c"accessibilityPerformPress")))
    }
}

/// Gives an element what it is now, and tells which changes are said.
fn set(element: &Retained, heard: &Heard, was: Option<&Heard>) -> Vec<&'static str> {
    let field = heard.part == Part::Field;
    let words = heard.part == Part::Words;
    let (Ok(role), Ok(name), Ok(value)) = (cf::string(role(heard.part)), cf::string(&heard.name), cf::string(if words { &heard.name } else { &heard.value })) else { return vec![] };
    let id = element.id();
    // SAFETY: a live element and strings, which it copies or holds.
    unsafe {
        set_role(id, role.as_id());
        if words {
            // Words are read as what they say, not as what they are called.
            set_value(id, value.as_id());
        } else {
            set_label(id, name.as_id());
        }
        if field {
            set_value(id, value.as_id());
            set_length(id, heard.value.encode_utf16().count() as isize);
            set_caret(id, caret(heard));
        }
        if let Some(open) = heard.open {
            set_expanded(id, open);
        }
        set_selected(id, heard.chosen);
        set_focused(id, heard.keys);
    }
    let changed = |of: fn(&Heard) -> String| was.is_some_and(|was| of(was) != of(heard));
    let mut said = vec![];
    if field && changed(|heard| heard.value.clone()) {
        said.push("AXValueChanged");
    }
    if field && was.is_some_and(|was| was.caret != heard.caret) {
        said.push("AXSelectedTextChanged");
    }
    if heard.keys && was.is_none_or(|was| !was.keys) {
        said.push("AXFocusedUIElementChanged");
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_a_text_are_counted_as_the_system_counts_them() {
        let mut heard = Heard::new("f", Part::Field, "Message", [0; 4]);
        heard.value = "ağ 😀\nson".into();
        heard.caret = (3, 1);
        assert_eq!(caret(&heard), Range { location: 3, length: 2 });
        assert_eq!(part_of(&heard.value, caret(&heard)), "😀");
        assert_eq!(lines(&heard.value), [Range { location: 0, length: 6 }, Range { location: 6, length: 3 }]);
        assert_eq!(lines("a\n").len(), 2);
        assert_eq!(lines(""), [Range::default()]);
    }
}
