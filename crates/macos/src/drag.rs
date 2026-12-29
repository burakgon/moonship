//! Files dragged out of the window to the Finder or another application: a
//! copy of each goes where they are let go.

use crate::appkit::View;
use crate::cf;
use crate::frameworks::{CGPoint, CGRect, CGSize, os};
use crate::objc::{self, ClassDecl, Id, Retained, Sel, methods};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

methods! {
    fn shared_application() -> Id = Class c"NSApplication" c"sharedApplication";
    fn current_event() -> Id = Instance c"NSApplication" c"currentEvent";
    fn event_type() -> usize = Instance c"NSEvent" c"type";
    fn location_in_window() -> CGPoint = Instance c"NSEvent" c"locationInWindow";
    fn convert_from(point: CGPoint, view: Id) -> CGPoint = Instance c"NSView" c"convertPoint:fromView:";
    fn shared_workspace() -> Id = Class c"NSWorkspace" c"sharedWorkspace";
    fn icon_for_file(path: Id) -> Id = Instance c"NSWorkspace" c"iconForFile:";
    fn init_with_writer(writer: Id) -> Id = Instance c"NSDraggingItem" c"initWithPasteboardWriter:";
    fn set_dragging_frame(frame: CGRect, contents: Id) = Instance c"NSDraggingItem" c"setDraggingFrame:contents:";
    fn empty_array() -> Id = Class c"NSMutableArray" c"array";
    fn add_object(object: Id) = Instance c"NSMutableArray" c"addObject:";
    fn begin_dragging(items: Id, event: Id, source: Id) -> Id = Instance c"NSView" c"beginDraggingSessionWithItems:event:source:";
    fn source_mask(session: Id, context: isize) -> usize = Protocol c"NSDraggingSource" c"draggingSession:sourceOperationMaskForDraggingContext:";
    fn new() -> Id = Class c"NSObject" c"new";
}

/// How many files are held over a window now: they are put into it once they
/// are let go.
static HELD: AtomicUsize = AtomicUsize::new(0);

pub fn held() -> usize {
    HELD.load(Ordering::Relaxed)
}

pub fn hold(files: usize) {
    HELD.store(files, Ordering::Relaxed);
}

/// NSDragOperationCopy: nothing is ever moved out of where it is.
const COPY: usize = 1;
/// NSEventTypeLeftMouseDragged.
const DRAGGED: usize = 6;
const ICON: f64 = 48.;

extern "C" fn copies(_: Id, _: Sel, _: Id, _: isize) -> usize {
    COPY
}

/// Who a drag is told of: one for the process.
fn source() -> Option<Id> {
    static SOURCE: OnceLock<Option<usize>> = OnceLock::new();
    SOURCE
        .get_or_init(|| {
            let mut decl = ClassDecl::new(c"MoonshipDragSource", c"NSObject")?;
            let copies: extern "C" fn(Id, Sel, Id, isize) -> usize = copies;
            if !(decl.protocol(c"NSDraggingSource") && decl.method(c"draggingSession:sourceOperationMaskForDraggingContext:", copies)) {
                return None;
            }
            let class = decl.register();
            // SAFETY: a class of our own, a plain NSObject; the one made of
            // it lives for the process.
            let source = unsafe { new(class) };
            (!source.is_null()).then_some(source as usize)
        })
        .map(|source| source as Id)
}

/// Begins to drag the files at `paths`, while the pointer is dragged: whether
/// it did. The view hears nothing of the button after that.
pub fn files(view: View, paths: &[String]) -> bool {
    if os().is_err() {
        return false;
    }
    let (Some(source), Some(app), Some(workspace), Some(item), Some(array)) = (source(), objc::class(c"NSApplication"), objc::class(c"NSWorkspace"), objc::class(c"NSDraggingItem"), objc::class(c"NSMutableArray")) else { return false };
    objc::autoreleasepool(|| {
        // SAFETY: the main thread, within the event the application is at;
        // every object is checked, or made here and let go once the array
        // holds it. URLs are toll-free NSURLs, which write themselves.
        unsafe {
            let event = current_event(shared_application(app));
            if event.is_null() || event_type(event) != DRAGGED {
                return false;
            }
            let at = convert_from(view.id(), location_in_window(event), std::ptr::null_mut());
            let (items, mut count) = (empty_array(array), 0);
            for (n, path) in paths.iter().enumerate() {
                let (Ok(url), Ok(name)) = (cf::url(Path::new(path)), cf::string(path)) else { continue };
                let Some(one) = Retained::take(init_with_writer(cf::alloc(item), url.as_ptr().cast_mut().cast())) else { continue };
                let icon = icon_for_file(shared_workspace(workspace), name.as_id());
                let by = 6. * f64::from(u32::try_from(n).unwrap_or(0));
                set_dragging_frame(one.id(), CGRect { origin: CGPoint { x: at.x - ICON / 2. + by, y: at.y - ICON / 2. + by }, size: CGSize { width: ICON, height: ICON } }, icon);
                add_object(items, one.id());
                count += 1;
            }
            if count == 0 {
                return false;
            }
            !begin_dragging(view.id(), items, event, source).is_null()
        }
    })
}
