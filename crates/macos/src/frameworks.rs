//! The C functions and constants of the frameworks, from the SDK's headers:
//! CoreFoundation (`CFBase.h`, `CFString.h`, `CFURL.h`, `CFData.h`,
//! `CFPropertyList.h`, `CFNumber.h`, `CFDate.h`, `CFError.h`),
//! CoreGraphics (`CGBitmapContext.h`, `CGContext.h`, `CGColorSpace.h`,
//! `CGColor.h`, `CGImage.h`, `CGDataProvider.h`), CoreText (`CTFont.h`),
//! ImageIO (`CGImageDestination.h`, `CGImageSource.h`) and Metal (`MTLDevice.h`).

use std::ffi::c_void;
use std::sync::OnceLock;

use crate::dl::framework;
use crate::objc::{Encode, Id};

pub type CFTypeRef = *const c_void;
pub type CFTypeID = usize;
pub type CFOptionFlags = usize;
pub type CFIndex = isize;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CFRange {
    pub location: CFIndex,
    pub length: CFIndex,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}

// SAFETY: the encodings `@encode` gives these structs.
unsafe impl Encode for CGPoint {
    const ENCODING: &'static str = "{CGPoint=dd}";
}
// SAFETY: as above.
unsafe impl Encode for CGSize {
    const ENCODING: &'static str = "{CGSize=dd}";
}
// SAFETY: as above.
unsafe impl Encode for CGRect {
    const ENCODING: &'static str = "{CGRect={CGPoint=dd}{CGSize=dd}}";
}

pub const UTF8: u32 = 0x0800_0100;
pub const CF_NUMBER_FLOAT64: CFIndex = 6;
pub const PLIST_XML: CFIndex = 100;
pub const PLIST_BINARY: CFIndex = 200;
pub const ALPHA_NONE: u32 = 0;
pub const ALPHA_PREMULTIPLIED_LAST: u32 = 1;
pub const ALPHA_PREMULTIPLIED_FIRST: u32 = 2;
pub const ALPHA_NONE_SKIP_FIRST: u32 = 6;
pub const ALPHA_INFO_MASK: u32 = 0x1f;
pub const BYTE_ORDER_32_LITTLE: u32 = 2 << 12;
pub const BYTE_ORDER_MASK: u32 = 0x7000;
pub const TRAIT_ITALIC: u32 = 1 << 0;
pub const TRAIT_BOLD: u32 = 1 << 1;
pub const TRAIT_COLOR_GLYPHS: u32 = 1 << 13;

framework! {
    pub struct CoreFoundation = c"/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation";
    fn {
        fn CFRelease(object: CFTypeRef);
        fn CFRetain(object: CFTypeRef) -> CFTypeRef;
        fn CFGetTypeID(object: CFTypeRef) -> CFTypeID;
        fn CFStringGetTypeID() -> CFTypeID;
        fn CFStringCreateWithBytes(allocator: CFTypeRef, bytes: *const u8, length: CFIndex, encoding: u32, external: u8) -> CFTypeRef;
        fn CFStringCreateWithCharacters(allocator: CFTypeRef, letters: *const u16, count: CFIndex) -> CFTypeRef;
        fn CFStringGetLength(string: CFTypeRef) -> CFIndex;
        fn CFStringGetBytes(string: CFTypeRef, range: CFRange, encoding: u32, loss: u8, external: u8, buffer: *mut u8, max_len: CFIndex, used_len: *mut CFIndex) -> CFIndex;
        fn CFURLCreateFromFileSystemRepresentation(allocator: CFTypeRef, path: *const u8, length: CFIndex, directory: u8) -> CFTypeRef;
        fn CFDataGetTypeID() -> CFTypeID;
        fn CFDataCreate(allocator: CFTypeRef, bytes: *const u8, length: CFIndex) -> CFTypeRef;
        fn CFDataCreateMutable(allocator: CFTypeRef, capacity: CFIndex) -> CFTypeRef;
        fn CFDataGetBytePtr(data: CFTypeRef) -> *const u8;
        fn CFDataGetLength(data: CFTypeRef) -> CFIndex;
        fn CFNumberGetTypeID() -> CFTypeID;
        fn CFNumberGetValue(number: CFTypeRef, kind: CFIndex, value: *mut c_void) -> u8;
        fn CFBooleanGetTypeID() -> CFTypeID;
        fn CFBooleanGetValue(boolean: CFTypeRef) -> u8;
        fn CFDateGetTypeID() -> CFTypeID;
        fn CFDateGetAbsoluteTime(date: CFTypeRef) -> f64;
        fn CFErrorCopyDescription(error: CFTypeRef) -> CFTypeRef;
        fn CFPropertyListCreateWithData(allocator: CFTypeRef, data: CFTypeRef, options: CFOptionFlags, format: *mut CFIndex, error: *mut CFTypeRef) -> CFTypeRef;
        fn CFAttributedStringCreateMutable(allocator: CFTypeRef, max_length: CFIndex) -> CFTypeRef;
        fn CFAttributedStringReplaceString(string: CFTypeRef, range: CFRange, replacement: CFTypeRef);
        fn CFAttributedStringSetAttribute(string: CFTypeRef, range: CFRange, name: CFTypeRef, value: CFTypeRef);
        fn CFArrayGetTypeID() -> CFTypeID;
        fn CFArrayGetCount(array: CFTypeRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(array: CFTypeRef, index: CFIndex) -> CFTypeRef;
        fn CFDictionaryGetTypeID() -> CFTypeID;
        fn CFDictionaryGetCount(dictionary: CFTypeRef) -> CFIndex;
        fn CFDictionaryGetKeysAndValues(dictionary: CFTypeRef, keys: *mut CFTypeRef, values: *mut CFTypeRef);
        fn CFDictionaryGetValue(dictionary: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
        fn CFLocaleCopyCurrent() -> CFTypeRef;
        fn CFLocaleGetIdentifier(locale: CFTypeRef) -> CFTypeRef;
        fn CFStringGetCString(string: CFTypeRef, buffer: *mut u8, size: CFIndex, encoding: u32) -> u8;
    }
    const {
        kCFBooleanTrue: CFTypeRef;
        kCFRunLoopCommonModes: CFTypeRef;
    }
}

framework! {
    pub struct CoreGraphics = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
    fn {
        fn CGColorSpaceCreateDeviceGray() -> CFTypeRef;
        fn CGColorSpaceCreateDeviceRGB() -> CFTypeRef;
        fn CGColorSpaceCreateWithName(name: CFTypeRef) -> CFTypeRef;
        fn CGColorCreate(space: CFTypeRef, components: *const f64) -> CFTypeRef;
        fn CGColorCreateCopyByMatchingToColorSpace(space: CFTypeRef, intent: i32, color: CFTypeRef, options: CFTypeRef) -> CFTypeRef;
        fn CGColorGetNumberOfComponents(color: CFTypeRef) -> usize;
        fn CGColorGetComponents(color: CFTypeRef) -> *const f64;
        fn CGBitmapContextCreate(data: *mut c_void, width: usize, height: usize, bits_per_component: usize, bytes_per_row: usize, space: CFTypeRef, info: u32) -> CFTypeRef;
        fn CGBitmapContextGetData(context: CFTypeRef) -> *mut c_void;
        fn CGBitmapContextGetBytesPerRow(context: CFTypeRef) -> usize;
        fn CGBitmapContextCreateImage(context: CFTypeRef) -> CFTypeRef;
        fn CGContextSetGrayFillColor(context: CFTypeRef, gray: f64, alpha: f64);
        fn CGContextSetRGBFillColor(context: CFTypeRef, red: f64, green: f64, blue: f64, alpha: f64);
        fn CGContextFillRect(context: CFTypeRef, rect: CGRect);
        fn CGContextClearRect(context: CFTypeRef, rect: CGRect);
        fn CGContextDrawImage(context: CFTypeRef, rect: CGRect, image: CFTypeRef);
        fn CGContextScaleCTM(context: CFTypeRef, x: f64, y: f64);
        fn CGContextTranslateCTM(context: CFTypeRef, x: f64, y: f64);
        fn CGContextRotateCTM(context: CFTypeRef, angle: f64);
        fn CGContextSaveGState(context: CFTypeRef);
        fn CGContextRestoreGState(context: CFTypeRef);
        fn CGContextMoveToPoint(context: CFTypeRef, x: f64, y: f64);
        fn CGContextAddLineToPoint(context: CFTypeRef, x: f64, y: f64);
        fn CGContextAddCurveToPoint(context: CFTypeRef, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64);
        fn CGContextClosePath(context: CFTypeRef);
        fn CGContextAddRect(context: CFTypeRef, rect: CGRect);
        fn CGContextEOClip(context: CFTypeRef);
        fn CGContextFillPath(context: CFTypeRef);
        fn CGContextStrokePath(context: CFTypeRef);
        fn CGContextSetRGBStrokeColor(context: CFTypeRef, red: f64, green: f64, blue: f64, alpha: f64);
        fn CGContextSetLineWidth(context: CFTypeRef, width: f64);
        fn CGContextSetLineCap(context: CFTypeRef, cap: i32);
        fn CGContextSetLineJoin(context: CFTypeRef, join: i32);
        fn CGContextSetLineDash(context: CFTypeRef, phase: f64, lengths: *const f64, count: usize);
        fn CGContextSetTextMatrix(context: CFTypeRef, matrix: CGAffineTransform);
        fn CGContextSetTextPosition(context: CFTypeRef, x: f64, y: f64);
        fn CGContextSetShouldAntialias(context: CFTypeRef, antialias: bool);
        fn CGContextSetAllowsFontSmoothing(context: CFTypeRef, allows: bool);
        fn CGContextSetShouldSmoothFonts(context: CFTypeRef, smooth: bool);
        fn CGContextSetAllowsFontSubpixelPositioning(context: CFTypeRef, allows: bool);
        fn CGContextSetShouldSubpixelPositionFonts(context: CFTypeRef, position: bool);
        fn CGContextSetAllowsFontSubpixelQuantization(context: CFTypeRef, allows: bool);
        fn CGContextSetShouldSubpixelQuantizeFonts(context: CFTypeRef, quantize: bool);
        fn CGImageCreate(width: usize, height: usize, bits_per_component: usize, bits_per_pixel: usize, bytes_per_row: usize, space: CFTypeRef, info: u32, provider: CFTypeRef, decode: *const f64, interpolate: bool, intent: i32) -> CFTypeRef;
        fn CGDataProviderCreateWithData(info: *mut c_void, data: *const c_void, size: usize, release: *const c_void) -> CFTypeRef;
        fn CGImageGetWidth(image: CFTypeRef) -> usize;
        fn CGImageGetHeight(image: CFTypeRef) -> usize;
        fn CGImageGetBitsPerPixel(image: CFTypeRef) -> usize;
        fn CGImageGetBitsPerComponent(image: CFTypeRef) -> usize;
        fn CGImageGetBytesPerRow(image: CFTypeRef) -> usize;
        fn CGImageGetBitmapInfo(image: CFTypeRef) -> u32;
        fn CGImageGetDataProvider(image: CFTypeRef) -> CFTypeRef;
        fn CGDataProviderCopyData(provider: CFTypeRef) -> CFTypeRef;
        fn CGEventCreateKeyboardEvent(source: CFTypeRef, key: u16, down: bool) -> CFTypeRef;
        fn CGEventCreateMouseEvent(source: CFTypeRef, kind: u32, position: CGPoint, button: u32) -> CFTypeRef;
        fn CGEventCreateScrollWheelEvent2(source: CFTypeRef, units: u32, count: u32, wheel1: i32, wheel2: i32, wheel3: i32) -> CFTypeRef;
        fn CGEventSetLocation(event: CFTypeRef, location: CGPoint);
        fn CGEventSetFlags(event: CFTypeRef, flags: u64);
        fn CGEventSetIntegerValueField(event: CFTypeRef, field: u32, value: i64);
        fn CGMainDisplayID() -> u32;
        fn CGDisplayBounds(display: u32) -> CGRect;
        fn CGDataProviderCreateWithCFData(data: CFTypeRef) -> CFTypeRef;
        fn CGPDFDocumentCreateWithProvider(provider: CFTypeRef) -> CFTypeRef;
        fn CGPDFDocumentIsUnlocked(document: CFTypeRef) -> bool;
        fn CGPDFDocumentGetNumberOfPages(document: CFTypeRef) -> usize;
        fn CGPDFDocumentGetPage(document: CFTypeRef, number: usize) -> CFTypeRef;
        fn CGPDFPageGetBoxRect(page: CFTypeRef, kind: i32) -> CGRect;
        fn CGPDFPageGetRotationAngle(page: CFTypeRef) -> i32;
        fn CGPDFPageGetDrawingTransform(page: CFTypeRef, kind: i32, rect: CGRect, rotate: i32, preserve_aspect_ratio: bool) -> CGAffineTransform;
        fn CGContextConcatCTM(context: CFTypeRef, transform: CGAffineTransform);
        fn CGContextDrawPDFPage(context: CFTypeRef, page: CFTypeRef);
    }
    const {
        kCGColorSpaceSRGB: CFTypeRef;
        kCGColorSpaceGenericRGB: CFTypeRef;
        kCGColorSpaceDisplayP3: CFTypeRef;
    }
}

framework! {
    pub struct CoreText = c"/System/Library/Frameworks/CoreText.framework/CoreText";
    fn {
        fn CTFontCreateWithName(name: CFTypeRef, size: f64, matrix: *const c_void) -> CFTypeRef;
        fn CTFontCopyFamilyName(font: CFTypeRef) -> CFTypeRef;
        fn CTFontManagerCopyAvailableFontFamilyNames() -> CFTypeRef;
        fn CTFontCopyPostScriptName(font: CFTypeRef) -> CFTypeRef;
        fn CTFontCopyFullName(font: CFTypeRef) -> CFTypeRef;
        fn CTFontCreateCopyWithAttributes(font: CFTypeRef, size: f64, matrix: *const c_void, attributes: CFTypeRef) -> CFTypeRef;
        fn CTFontCreateCopyWithSymbolicTraits(font: CFTypeRef, size: f64, matrix: *const c_void, value: u32, mask: u32) -> CFTypeRef;
        fn CTFontGetAscent(font: CFTypeRef) -> f64;
        fn CTFontGetDescent(font: CFTypeRef) -> f64;
        fn CTFontGetLeading(font: CFTypeRef) -> f64;
        fn CTFontGetUnderlinePosition(font: CFTypeRef) -> f64;
        fn CTFontGetUnderlineThickness(font: CFTypeRef) -> f64;
        fn CTFontGetSymbolicTraits(font: CFTypeRef) -> u32;
        fn CTFontGetGlyphsForCharacters(font: CFTypeRef, characters: *const u16, glyphs: *mut u16, count: CFIndex) -> bool;
        fn CTFontGetAdvancesForGlyphs(font: CFTypeRef, orientation: u32, glyphs: *const u16, advances: *mut CGSize, count: CFIndex) -> f64;
        fn CTFontGetBoundingRectsForGlyphs(font: CFTypeRef, orientation: u32, glyphs: *const u16, rects: *mut CGRect, count: CFIndex) -> CGRect;
        fn CTFontDrawGlyphs(font: CFTypeRef, glyphs: *const u16, positions: *const CGPoint, count: usize, context: CFTypeRef);
        fn CTTypesetterCreateWithAttributedString(string: CFTypeRef) -> CFTypeRef;
        fn CTTypesetterSuggestLineBreak(typesetter: CFTypeRef, start: CFIndex, width: f64) -> CFIndex;
        fn CTLineCreateWithAttributedString(string: CFTypeRef) -> CFTypeRef;
        fn CTLineCreateTruncatedLine(line: CFTypeRef, width: f64, truncation: u32, token: CFTypeRef) -> CFTypeRef;
        fn CTLineGetTypographicBounds(line: CFTypeRef, ascent: *mut f64, descent: *mut f64, leading: *mut f64) -> f64;
        fn CTLineGetGlyphRuns(line: CFTypeRef) -> CFTypeRef;
        fn CTLineDraw(line: CFTypeRef, context: CFTypeRef);
        fn CTRunGetAttributes(run: CFTypeRef) -> CFTypeRef;
    }
    const {
        kCTFontAttributeName: CFTypeRef;
        kCTForegroundColorFromContextAttributeName: CFTypeRef;
    }
}

framework! {
    pub struct ImageIO = c"/System/Library/Frameworks/ImageIO.framework/ImageIO";
    fn {
        fn CGImageDestinationCreateWithURL(url: CFTypeRef, kind: CFTypeRef, count: usize, options: CFTypeRef) -> CFTypeRef;
        fn CGImageDestinationCreateWithData(data: CFTypeRef, kind: CFTypeRef, count: usize, options: CFTypeRef) -> CFTypeRef;
        fn CGImageDestinationAddImage(destination: CFTypeRef, image: CFTypeRef, properties: CFTypeRef);
        fn CGImageDestinationFinalize(destination: CFTypeRef) -> bool;
        fn CGImageSourceCreateWithURL(url: CFTypeRef, options: CFTypeRef) -> CFTypeRef;
        fn CGImageSourceCreateWithData(data: CFTypeRef, options: CFTypeRef) -> CFTypeRef;
        fn CGImageSourceCreateImageAtIndex(source: CFTypeRef, index: usize, options: CFTypeRef) -> CFTypeRef;
        fn CGImageSourceCreateThumbnailAtIndex(source: CFTypeRef, index: usize, options: CFTypeRef) -> CFTypeRef;
        fn CGImageSourceGetCount(source: CFTypeRef) -> usize;
        fn CGImageSourceGetPrimaryImageIndex(source: CFTypeRef) -> usize;
    }
    const {
        kCGImageSourceCreateThumbnailFromImageAlways: CFTypeRef;
        kCGImageSourceCreateThumbnailWithTransform: CFTypeRef;
        kCGImageSourceThumbnailMaxPixelSize: CFTypeRef;
        kCGImageDestinationLossyCompressionQuality: CFTypeRef;
    }
}

framework! {
    pub struct HIToolbox = c"/System/Library/Frameworks/Carbon.framework/Frameworks/HIToolbox.framework/HIToolbox";
    fn {
        fn EnableSecureEventInput() -> i32;
        fn DisableSecureEventInput() -> i32;
    }
    const {}
}

framework! {
    pub struct Metal = c"/System/Library/Frameworks/Metal.framework/Metal";
    fn {
        fn MTLCreateSystemDefaultDevice() -> Id;
    }
    const {}
}

/// Every framework the App uses, loaded once.
#[derive(Debug)]
pub struct Os {
    pub cf: CoreFoundation,
    pub cg: CoreGraphics,
    pub ct: CoreText,
    pub io: ImageIO,
    pub hi: HIToolbox,
    pub metal: Metal,
}

// SAFETY: the tables hold functions, which any thread may call, and
// constant objects that never change.
unsafe impl Send for Os {}
// SAFETY: as above.
unsafe impl Sync for Os {}

static OS: OnceLock<Result<Os, String>> = OnceLock::new();

/// The frameworks, loaded the first time they are asked for.
pub fn os() -> Result<&'static Os, String> {
    OS.get_or_init(|| {
        // Opened for their classes, which the runtime then knows.
        crate::dl::open(c"/System/Library/Frameworks/Foundation.framework/Foundation")?;
        crate::dl::open(c"/System/Library/Frameworks/AppKit.framework/AppKit")?;
        crate::dl::open(c"/System/Library/Frameworks/QuartzCore.framework/QuartzCore")?;
        crate::dl::open(c"/System/Library/Frameworks/UserNotifications.framework/UserNotifications")?;
        Ok(Os {
            cf: CoreFoundation::load()?,
            cg: CoreGraphics::load()?,
            ct: CoreText::load()?,
            io: ImageIO::load()?,
            hi: HIToolbox::load()?,
            metal: Metal::load()?,
        })
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// The frameworks, which must have been loaded.
pub(crate) fn loaded() -> &'static Os {
    match OS.get() {
        Some(Ok(os)) => os,
        _ => panic!("the frameworks are used before they are loaded"),
    }
}

/// How a drawing is turned, moved and scaled: x' = a·x + c·y + tx,
/// y' = b·x + d·y + ty.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGAffineTransform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}
