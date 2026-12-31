//! The screen of a simulator or an emulator in a place of a window's view.
//!
//! The program that has a device's screen draws it in a layer of its own, and
//! a layer here stands for that one: the window server puts the two together,
//! so that no picture goes from one process to the other, and none is drawn
//! by the window. `CALayerHost` is the class AppKit and WebKit do that with;
//! QuartzCore has it without a header. A device that is on another computer
//! comes as encoded pictures, which an `AVSampleBufferDisplayLayer` decodes
//! and shows (`AVFoundation/AVSampleBufferDisplayLayer.h`, and `CoreMedia/`
//! `CMSampleBuffer.h`, `CMBlockBuffer.h`, `CMFormatDescription.h`).
//!
//! The layer lies over what the window draws. Whatever the window drew over
//! it there is cut out of it ([`Stand::cuts`]). It hears no pointer: that is
//! the view's. All of this is the main thread's.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::Path;
use std::sync::OnceLock;

use crate::appkit::View;
use crate::cf::{self, Cf};
use crate::dl::framework;
use crate::frameworks::{CFTypeRef, CGAffineTransform, CGPoint, CGRect, CGSize, os};
use crate::metal::{Device, Texture};
use crate::objc::{self, Id, Retained, methods};

framework! {
    pub struct CoreMedia = c"/System/Library/Frameworks/CoreMedia.framework/CoreMedia";
    fn {
        fn CMVideoFormatDescriptionCreateFromH264ParameterSets(allocator: CFTypeRef, count: usize, sets: *const *const u8, sizes: *const usize, length: i32, made: *mut CFTypeRef) -> i32;
        fn CMBlockBufferCreateWithMemoryBlock(allocator: CFTypeRef, memory: *mut c_void, length: usize, own: CFTypeRef, source: *const c_void, offset: usize, held: usize, flags: u32, made: *mut CFTypeRef) -> i32;
        fn CMBlockBufferReplaceDataBytes(from: *const c_void, to: CFTypeRef, offset: usize, length: usize) -> i32;
        fn CMSampleBufferCreateReady(allocator: CFTypeRef, data: CFTypeRef, format: CFTypeRef, samples: isize, timings: isize, timing: *const c_void, sizes: isize, size: *const usize, made: *mut CFTypeRef) -> i32;
        fn CMSampleBufferGetSampleAttachmentsArray(sample: CFTypeRef, make: u8) -> CFTypeRef;
    }
    const {
        kCMSampleAttachmentKey_DisplayImmediately: CFTypeRef;
    }
}

framework! {
    /// What of CoreGraphics makes a shape.
    pub struct Paths = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
    fn {
        fn CGPathCreateMutable() -> CFTypeRef;
        fn CGPathMoveToPoint(path: CFTypeRef, transform: *const c_void, x: f64, y: f64);
        fn CGPathAddArcToPoint(path: CFTypeRef, transform: *const c_void, x1: f64, y1: f64, x2: f64, y2: f64, radius: f64);
        fn CGPathCloseSubpath(path: CFTypeRef);
        fn CGPathCreateCopyBySubtractingPath(path: CFTypeRef, less: CFTypeRef, even_odd: bool) -> CFTypeRef;
    }
    const {}
}

framework! {
    pub struct Dictionaries = c"/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation";
    fn {
        fn CFDictionarySetValue(dictionary: CFTypeRef, key: CFTypeRef, value: CFTypeRef);
    }
    const {}
}

methods! {
    fn new_object() -> Id = Class c"NSObject" c"new";
    fn view_layer() -> Id = Instance c"NSView" c"layer";
    fn view_bounds() -> CGRect = Instance c"NSView" c"bounds";
    fn begin() = Class c"CATransaction" c"begin";
    fn commit() = Class c"CATransaction" c"commit";
    fn set_disable_actions(disables: bool) = Class c"CATransaction" c"setDisableActions:";
    fn insert_sublayer(layer: Id, at: u32) = Instance c"CALayer" c"insertSublayer:atIndex:";
    fn add_sublayer(layer: Id) = Instance c"CALayer" c"addSublayer:";
    fn remove_from_superlayer() = Instance c"CALayer" c"removeFromSuperlayer";
    fn is_geometry_flipped() -> bool = Instance c"CALayer" c"isGeometryFlipped";
    fn set_geometry_flipped(flipped: bool) = Instance c"CALayer" c"setGeometryFlipped:";
    fn set_frame(frame: CGRect) = Instance c"CALayer" c"setFrame:";
    fn set_bounds(bounds: CGRect) = Instance c"CALayer" c"setBounds:";
    fn set_position(position: CGPoint) = Instance c"CALayer" c"setPosition:";
    fn set_anchor_point(anchor: CGPoint) = Instance c"CALayer" c"setAnchorPoint:";
    fn set_affine_transform(transform: CGAffineTransform) = Instance c"CALayer" c"setAffineTransform:";
    fn set_masks_to_bounds(masks: bool) = Instance c"CALayer" c"setMasksToBounds:";
    fn set_corner_radius(radius: f64) = Instance c"CALayer" c"setCornerRadius:";
    fn set_background_color(color: CFTypeRef) = Instance c"CALayer" c"setBackgroundColor:";
    fn set_hidden(hidden: bool) = Instance c"CALayer" c"setHidden:";
    fn set_mask(mask: Id) = Instance c"CALayer" c"setMask:";
    fn set_path(path: CFTypeRef) = Instance c"CAShapeLayer" c"setPath:";
    fn set_context_id(context: u32) = Instance c"CALayerHost" c"setContextId:";
    fn set_video_gravity(gravity: Id) = Instance c"AVSampleBufferDisplayLayer" c"setVideoGravity:";
    fn enqueue(sample: CFTypeRef) = Instance c"AVSampleBufferDisplayLayer" c"enqueueSampleBuffer:";
    fn flush() = Instance c"AVSampleBufferDisplayLayer" c"flush";
    fn has_failed() -> isize = Instance c"AVSampleBufferDisplayLayer" c"status";
    fn array_object_at(index: usize) -> Id = Instance c"NSArray" c"objectAtIndex:";
}

struct Frameworks {
    paths: Paths,
    media: CoreMedia,
    dictionaries: Dictionaries,
}

// SAFETY: the tables hold functions, which any thread may call, and constant
// strings that never change.
unsafe impl Send for Frameworks {}
// SAFETY: as above.
unsafe impl Sync for Frameworks {}

fn frameworks() -> Result<&'static Frameworks, String> {
    static LOADED: OnceLock<Result<Frameworks, String>> = OnceLock::new();
    let load = || {
        os()?;
        crate::dl::open(c"/System/Library/Frameworks/QuartzCore.framework/QuartzCore")?;
        crate::dl::open(c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation")?;
        Ok(Frameworks { paths: Paths::load()?, media: CoreMedia::load()?, dictionaries: Dictionaries::load()? })
    };
    LOADED.get_or_init(load).as_ref().map_err(Clone::clone)
}

/// Opens what this needs, for the tests to check what is declared above.
pub fn opened() -> bool {
    frameworks().is_ok()
}

/// Whether a window here can show a screen that another program draws.
pub fn ready() -> bool {
    opened() && objc::class(c"CALayerHost").is_some()
}

/// A place in the view, in pixels from its top left, and how round it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub round: f64,
}

/// How a screen stands in the view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stand {
    pub at: Place,
    /// How many pixels the layer itself has each way, and by how many
    /// quarters clockwise it is turned to stand upright.
    pub size: (f64, f64),
    pub turn: u32,
    /// How round each of its corners is as it stands there, from the top left
    /// clockwise: `at.round` says nothing.
    pub corners: [f64; 4],
    /// What the window drew over it, which is seen through it.
    pub cuts: Vec<Place>,
    /// The color of what the window is dimmed with, red, green, blue and
    /// alpha.
    pub shade: Option<[u8; 4]>,
}

/// A screen in a window's view, until this is dropped.
#[derive(Debug)]
pub struct Glass {
    view: View,
    /// As large as the view, with its first point at the top left.
    root: Retained,
    /// Where the screen stands.
    clip: Retained,
    screen: Retained,
    shade: Retained,
    shape: Retained,
    encoded: bool,
    stands: RefCell<Option<Stand>>,
}

/// What gives a screen its encoded pictures, on whichever thread they come.
#[derive(Debug)]
pub struct Shows {
    screen: Retained,
    /// The sets that what comes now is decoded with, and what they are to it.
    format: Option<(Vec<Vec<u8>>, Cf)>,
}

// SAFETY: the layer takes its pictures on any one thread at a time
// (`requestMediaDataWhenReadyOnQueue:` has them come on a queue of one's
// own), which `&mut` sees to; the rest are values of its own.
unsafe impl Send for Shows {}

impl Drop for Glass {
    fn drop(&mut self) {
        // SAFETY: a live layer, on the main thread.
        unsafe { remove_from_superlayer(self.root.id()) }
    }
}

fn made(class: &'static std::ffi::CStr) -> Result<Retained, String> {
    let of = objc::class(class).ok_or_else(|| format!("no {}", class.to_string_lossy()))?;
    // SAFETY: new makes an object that this side owns.
    unsafe { Retained::take(new_object(of)) }.ok_or_else(|| format!("no {}", class.to_string_lossy()))
}

/// Does it at once: nothing here comes slowly by itself.
fn at_once(what: impl FnOnce()) {
    let Some(class) = objc::class(c"CATransaction") else { return };
    // SAFETY: the class's own methods, on the main thread.
    unsafe {
        begin(class);
        set_disable_actions(class, true);
    }
    what();
    // SAFETY: as above.
    unsafe { commit(class) }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
    CGRect { origin: CGPoint { x, y }, size: CGSize { width, height } }
}

/// How a layer of `size` is laid into a place of `into`, turned by so many
/// quarters clockwise, where y goes down.
fn laid(size: (f64, f64), turn: u32, into: (f64, f64)) -> CGAffineTransform {
    let (w, h) = size;
    let (across, down) = if turn % 2 == 1 { (h, w) } else { (w, h) };
    let (sx, sy) = (into.0 / across.max(1.), into.1 / down.max(1.));
    match turn % 4 {
        1 => CGAffineTransform { a: 0., b: sy, c: -sx, d: 0., tx: h * sx, ty: 0. },
        2 => CGAffineTransform { a: -sx, b: 0., c: 0., d: -sy, tx: w * sx, ty: h * sy },
        3 => CGAffineTransform { a: 0., b: -sy, c: sx, d: 0., tx: 0., ty: w * sy },
        _ => CGAffineTransform { a: sx, b: 0., c: 0., d: sy, tx: 0., ty: 0. },
    }
}

impl Glass {
    /// The screen that another process draws in the layer it knows by this
    /// number.
    pub fn hosted(view: View, context: u32) -> Result<Self, String> {
        let screen = made(c"CALayerHost")?;
        // SAFETY: a live layer of that class.
        unsafe { set_context_id(screen.id(), context) };
        Self::new(view, screen, false)
    }

    /// A screen that comes as encoded pictures, and what is given them.
    pub fn encoded(view: View) -> Result<(Self, Shows), String> {
        frameworks()?;
        let screen = made(c"AVSampleBufferDisplayLayer")?;
        // AVLayerVideoGravityResize: the place has the picture's own form.
        let gravity = cf::string("AVLayerVideoGravityResize")?;
        // SAFETY: a live layer of that class, which copies the string.
        unsafe { set_video_gravity(screen.id(), gravity.as_id()) };
        let shows = Shows { screen: screen.clone(), format: None };
        Ok((Self::new(view, screen, true)?, shows))
    }

    fn new(view: View, screen: Retained, encoded: bool) -> Result<Self, String> {
        frameworks()?;
        let glass = Self {
            view,
            root: made(c"CALayer")?,
            clip: made(c"CALayer")?,
            screen,
            shade: made(c"CALayer")?,
            shape: made(c"CAShapeLayer")?,
            encoded,
            stands: RefCell::new(None),
        };
        at_once(|| {
            // SAFETY: live layers and a live view, on the main thread.
            unsafe {
                let under = view_layer(view.id());
                set_geometry_flipped(glass.root.id(), !is_geometry_flipped(under));
                set_anchor_point(glass.screen.id(), CGPoint::default());
                set_masks_to_bounds(glass.clip.id(), true);
                set_hidden(glass.root.id(), true);
                add_sublayer(glass.clip.id(), glass.screen.id());
                add_sublayer(glass.clip.id(), glass.shade.id());
                add_sublayer(glass.root.id(), glass.clip.id());
                // Under the views that stand in this one.
                insert_sublayer(under, glass.root.id(), 0);
            }
        });
        Ok(glass)
    }

    /// For a desktop whose windows draw a device's screen themselves
    /// (`desktop::glass` on Linux). Here none does.
    pub fn mapped(_: &Path, _: (usize, usize)) -> Result<Self, String> {
        Err("a device's screen is a layer here".into())
    }

    pub fn picture(&self) -> Option<u64> {
        None
    }

    pub fn drew(&self) {}
    pub fn rounds(&self, _: [f64; 4], _: f64) {}

    pub fn news(&self) -> (bool, Option<String>) {
        (false, None)
    }

    /// Has it stand there, or nowhere.
    pub fn stand(&self, stand: Option<Stand>) {
        if *self.stands.borrow() == stand {
            return;
        }
        let Ok(frameworks) = frameworks() else { return };
        let scale = self.view.points();
        at_once(|| {
            // SAFETY: live layers and a live view, on the main thread; paths
            // and colors are retained by the layers they are given to.
            objc::autoreleasepool(|| unsafe {
                let Some(stand) = &stand else {
                    return set_hidden(self.root.id(), true);
                };
                set_frame(self.root.id(), view_bounds(self.view.id()));
                let (wide, tall) = (stand.at.width / scale, stand.at.height / scale);
                set_frame(self.clip.id(), rect(stand.at.x / scale, stand.at.y / scale, wide, tall));
                if self.encoded {
                    set_frame(self.screen.id(), rect(0., 0., wide, tall));
                } else {
                    set_bounds(self.screen.id(), rect(0., 0., stand.size.0, stand.size.1));
                    set_position(self.screen.id(), CGPoint::default());
                    set_affine_transform(self.screen.id(), laid(stand.size, stand.turn, (wide, tall)));
                }
                let alike = stand.corners.iter().all(|round| *round == stand.corners[0]);
                let shape = (!alike || !stand.cuts.is_empty()).then(|| self.less(&frameworks.paths, stand, scale)).flatten();
                set_corner_radius(self.clip.id(), if shape.is_none() { stand.corners[0] / scale } else { 0. });
                match shape {
                    Some(path) => {
                        set_frame(self.shape.id(), rect(0., 0., wide, tall));
                        set_path(self.shape.id(), path.as_ptr());
                        set_mask(self.clip.id(), self.shape.id());
                    }
                    None => set_mask(self.clip.id(), std::ptr::null_mut()),
                }
                set_hidden(self.shade.id(), stand.shade.is_none());
                if let Some(shade) = stand.shade
                    && let Some(color) = color(shade)
                {
                    set_frame(self.shade.id(), rect(0., 0., wide, tall));
                    set_background_color(self.shade.id(), color.as_ptr());
                }
                set_hidden(self.root.id(), false);
            });
        });
        self.stands.replace(stand);
    }

    /// The shape of the place without what is cut out of it, in points.
    fn less(&self, paths: &Paths, stand: &Stand, scale: f64) -> Option<Cf> {
        let whole = Place { x: 0., y: 0., ..stand.at };
        let mut left = rounded(paths, whole, stand.corners, scale)?;
        for cut in &stand.cuts {
            let hole = rounded(paths, Place { x: cut.x - stand.at.x, y: cut.y - stand.at.y, ..*cut }, [cut.round; 4], scale)?;
            // SAFETY: two live paths; what is made is this side's.
            left = unsafe { Cf::take((paths.CGPathCreateCopyBySubtractingPath)(left.as_ptr(), hole.as_ptr(), false)) }?;
        }
        Some(left)
    }
}

/// Whether the picture of this key is a device's screen, which is drawn into
/// its texture then. As above: none is here.
pub fn fill(_: u64, _: &Device, _: &mut Option<Texture>) -> bool {
    false
}

impl Shows {
    /// Shows the next picture: H.264 in units with their lengths before them,
    /// and before the first one the sets it is decoded with. Whether it could
    /// be.
    pub fn next(&mut self, sets: &[Vec<u8>], units: &[u8]) -> bool {
        let Ok(frameworks) = frameworks() else { return false };
        if units.is_empty() {
            return false;
        }
        let media = &frameworks.media;
        if !sets.is_empty() && self.format.as_ref().is_none_or(|(known, _)| known != sets) {
            let (all, sizes): (Vec<*const u8>, Vec<usize>) = sets.iter().map(|set| (set.as_ptr(), set.len())).unzip();
            let mut made = std::ptr::null();
            // SAFETY: as many sets as there are sizes, read within the call;
            // what is made is this side's.
            let format = unsafe {
                (media.CMVideoFormatDescriptionCreateFromH264ParameterSets)(std::ptr::null(), all.len(), all.as_ptr(), sizes.as_ptr(), 4, &mut made);
                Cf::take(made)
            };
            self.format = format.map(|format| (sets.to_vec(), format));
        }
        let Some((_, format)) = &self.format else { return false };
        let Ok(os) = os() else { return false };
        objc::autoreleasepool(|| {
            // SAFETY: a block of memory that CoreMedia makes, as long as what
            // is copied into it; one sample of that size without a time, as
            // it is shown at once; each thing made is given up at the end;
            // the layer retains the sample. The one dictionary of a new
            // sample may be written to.
            unsafe {
                let (mut block, mut sample) = (std::ptr::null(), std::ptr::null());
                (media.CMBlockBufferCreateWithMemoryBlock)(std::ptr::null(), std::ptr::null_mut(), units.len(), std::ptr::null(), std::ptr::null(), 0, units.len(), 1, &mut block);
                let Some(block) = Cf::take(block) else { return false };
                if (media.CMBlockBufferReplaceDataBytes)(units.as_ptr().cast(), block.as_ptr(), 0, units.len()) != 0 {
                    return false;
                }
                let size = units.len();
                (media.CMSampleBufferCreateReady)(std::ptr::null(), block.as_ptr(), format.as_ptr(), 1, 0, std::ptr::null(), 1, &size, &mut sample);
                let Some(sample) = Cf::take(sample) else { return false };
                let attached = (media.CMSampleBufferGetSampleAttachmentsArray)(sample.as_ptr(), 1);
                if !attached.is_null() {
                    let first = array_object_at(attached.cast_mut().cast(), 0);
                    (frameworks.dictionaries.CFDictionarySetValue)(first.cast_const().cast(), media.kCMSampleAttachmentKey_DisplayImmediately, os.cf.kCFBooleanTrue);
                }
                // AVQueuedSampleBufferRenderingStatusFailed: it takes nothing
                // any more until it is emptied.
                let failed = has_failed(self.screen.id()) == 2;
                if failed {
                    flush(self.screen.id());
                }
                enqueue(self.screen.id(), sample.as_ptr());
                !failed
            }
        })
    }
}

/// A rectangle with its corners so round, in points.
fn rounded(paths: &Paths, place: Place, corners: [f64; 4], scale: f64) -> Option<Cf> {
    let (x, y, w, h) = (place.x / scale, place.y / scale, place.width / scale, place.height / scale);
    let [top_left, top_right, right, left] = corners.map(|round| (round / scale).clamp(0., w.min(h).max(0.) / 2.));
    let none = std::ptr::null();
    // SAFETY: a path of this side's own, given up with it.
    unsafe {
        let path = Cf::take((paths.CGPathCreateMutable)())?;
        let to = path.as_ptr();
        (paths.CGPathMoveToPoint)(to, none, x + w / 2., y);
        let turns = [([x + w, y, x + w, y + h / 2.], top_right), ([x + w, y + h, x + w / 2., y + h], right), ([x, y + h, x, y + h / 2.], left), ([x, y, x + w / 2., y], top_left)];
        for ([x1, y1, x2, y2], round) in turns {
            (paths.CGPathAddArcToPoint)(to, none, x1, y1, x2, y2, round);
        }
        (paths.CGPathCloseSubpath)(to);
        Some(path)
    }
}

fn color(of: [u8; 4]) -> Option<Cf> {
    let os = os().ok()?;
    let parts = of.map(|part| f64::from(part) / 255.);
    // SAFETY: a color space's name, and four components for one of three
    // colors; what Create functions return is this side's.
    unsafe {
        let space = Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB))?;
        Cf::take((os.cg.CGColorCreate)(space.as_ptr(), parts.as_ptr()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a point of the layer comes to lie.
    fn to(laid: CGAffineTransform, (x, y): (f64, f64)) -> (f64, f64) {
        (laid.a * x + laid.c * y + laid.tx, laid.b * x + laid.d * y + laid.ty)
    }

    #[test]
    fn a_layer_is_turned_clockwise_into_its_place() {
        let tall = (1000., 2000.);
        assert_eq!(to(laid(tall, 0, (100., 200.)), (0., 0.)), (0., 0.));
        assert_eq!(to(laid(tall, 0, (100., 200.)), tall), (100., 200.));
        // Its first corner is at the right, and then at the lower right.
        assert_eq!(to(laid(tall, 1, (200., 100.)), (0., 0.)), (200., 0.));
        assert_eq!(to(laid(tall, 1, (200., 100.)), (1000., 0.)), (200., 100.));
        assert_eq!(to(laid(tall, 2, (100., 200.)), (0., 0.)), (100., 200.));
        assert_eq!(to(laid(tall, 3, (200., 100.)), (0., 0.)), (0., 100.));
        assert_eq!(to(laid(tall, 3, (200., 100.)), (1000., 2000.)), (200., 0.));
    }
}
