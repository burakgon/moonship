//! PDF documents, through Core Graphics: how many pages one has, and a page
//! drawn as a picture.

use crate::cf::{self, Cf};
use crate::frameworks::{ALPHA_PREMULTIPLIED_LAST, CGPoint, CGRect, CGSize, os};

/// The page's crop box: what a viewer shows of it.
const CROP_BOX: i32 = 1;

/// A document read from `bytes`, unlocked.
fn document(bytes: &[u8]) -> Result<Cf, String> {
    let os = os()?;
    let data = cf::data(bytes)?;
    // SAFETY: owned results of Create functions; the provider holds the
    // data it reads.
    unsafe {
        let provider = Cf::take((os.cg.CGDataProviderCreateWithCFData)(data.as_ptr())).ok_or("cannot read the document")?;
        let document = Cf::take((os.cg.CGPDFDocumentCreateWithProvider)(provider.as_ptr())).ok_or("not a PDF document")?;
        if !(os.cg.CGPDFDocumentIsUnlocked)(document.as_ptr()) {
            return Err("locked with a password".into());
        }
        Ok(document)
    }
}

/// A document read once, its pages drawn one at a time from any thread.
pub struct Document(Cf);

impl std::fmt::Debug for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Document")
    }
}

// SAFETY: a CGPDFDocument does not change once made; its pages are drawn
// by one thread at a time, as the owner of this value does it.
unsafe impl Send for Document {}
unsafe impl Sync for Document {}

impl Document {
    /// The document in `bytes`, if it has pages.
    pub fn open(bytes: &[u8]) -> Result<Document, String> {
        let document = Document(document(bytes)?);
        document.pages().map(|_| document)
    }

    /// How many pages it has.
    pub fn pages(&self) -> Result<usize, String> {
        let os = os()?;
        // SAFETY: a live document.
        let count = unsafe { (os.cg.CGPDFDocumentGetNumberOfPages)(self.0.as_ptr()) };
        if count == 0 { Err("no pages".into()) } else { Ok(count) }
    }

    /// Its page `index`, as `page` draws it.
    pub fn page(&self, index: usize, scale: f64, side: usize) -> Result<(usize, usize, Vec<u8>), String> {
        draw(&self.0, index, scale, side)
    }
}

/// How many pages the document in `bytes` has.
pub fn pages(bytes: &[u8]) -> Result<usize, String> {
    Document::open(bytes)?.pages()
}

/// The page `index` (from 0) of the document in `bytes`, drawn on white at
/// `scale` pixels a point, turned as the page says, no side longer than
/// `side`: its width, height and pixels as `png::render` gives them.
pub fn page(bytes: &[u8], index: usize, scale: f64, side: usize) -> Result<(usize, usize, Vec<u8>), String> {
    draw(&document(bytes)?, index, scale, side)
}

fn draw(document: &Cf, index: usize, scale: f64, side: usize) -> Result<(usize, usize, Vec<u8>), String> {
    let os = os()?;
    // SAFETY: the page belongs to the live document and is not released;
    // the context draws into `pixels`, which holds its rows whole and
    // outlives it.
    unsafe {
        let count = (os.cg.CGPDFDocumentGetNumberOfPages)(document.as_ptr());
        if index >= count {
            return Err(format!("no page {}", index + 1));
        }
        let page = (os.cg.CGPDFDocumentGetPage)(document.as_ptr(), index + 1);
        if page.is_null() {
            return Err(format!("no page {}", index + 1));
        }
        let rect = (os.cg.CGPDFPageGetBoxRect)(page, CROP_BOX);
        let turned = (os.cg.CGPDFPageGetRotationAngle)(page).rem_euclid(180) == 90;
        let (w, h) = if turned { (rect.size.height, rect.size.width) } else { (rect.size.width, rect.size.height) };
        if !(w.is_finite() && h.is_finite()) || w < 1. || h < 1. {
            return Err("a page of no size".into());
        }
        // However large the page says it is, never more pixels than the
        // side allows: a page that would be is not drawn.
        let scale = scale.min(side as f64 / w.max(h));
        let (width, height) = ((w * scale).round().max(1.), (h * scale).round().max(1.));
        if !(width <= side as f64 && height <= side as f64) {
            return Err("a page too large to draw".into());
        }
        let (width, height) = (width as usize, height as usize);
        let bytes = width.checked_mul(height).and_then(|n| n.checked_mul(4)).ok_or("a page too large to draw")?;
        let space = Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB)).ok_or("no sRGB")?;
        let mut pixels = vec![0u8; bytes];
        let context = Cf::take((os.cg.CGBitmapContextCreate)(pixels.as_mut_ptr().cast(), width, height, 8, width * 4, space.as_ptr(), ALPHA_PREMULTIPLIED_LAST))
            .ok_or("cannot draw the page")?;
        let all = CGRect { origin: CGPoint { x: 0., y: 0. }, size: CGSize { width: width as f64, height: height as f64 } };
        (os.cg.CGContextSetRGBFillColor)(context.as_ptr(), 1., 1., 1., 1.);
        (os.cg.CGContextFillRect)(context.as_ptr(), all);
        (os.cg.CGContextScaleCTM)(context.as_ptr(), scale, scale);
        // The page turned and moved into a rectangle of its own size: the
        // transform then never scales it.
        let own = CGRect { origin: CGPoint { x: 0., y: 0. }, size: CGSize { width: w, height: h } };
        let transform = (os.cg.CGPDFPageGetDrawingTransform)(page, CROP_BOX, own, 0, true);
        (os.cg.CGContextConcatCTM)(context.as_ptr(), transform);
        (os.cg.CGContextDrawPDFPage)(context.as_ptr(), page);
        drop(context);
        Ok((width, height, pixels))
    }
}
