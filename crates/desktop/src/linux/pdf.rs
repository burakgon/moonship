//! PDF documents: Linux has no library every desktop carries that draws
//! them, so their pages are not drawn here; a viewer of the desktop's opens
//! them.

/// What is said where a page would be.
const NONE: &str = "PDF pages are drawn on a Mac; open it in a PDF viewer here";

/// A document read once; none is, here.
#[derive(Debug)]
pub struct Document;

impl Document {
    pub fn open(_bytes: &[u8]) -> Result<Document, String> {
        Err(NONE.into())
    }
    pub fn pages(&self) -> Result<usize, String> {
        Err(NONE.into())
    }
    pub fn page(&self, _index: usize, _fit: impl FnOnce(f64, f64) -> Result<Fit, String>) -> Result<(usize, usize, Vec<u8>), String> {
        Err(NONE.into())
    }
}

pub fn pages(_bytes: &[u8]) -> Result<usize, String> {
    Err(NONE.into())
}

/// How a page is drawn: its width and height in pixels, and the pixels for
/// a point of it.
pub type Fit = (usize, usize, f64);

pub fn page(_bytes: &[u8], _index: usize, _fit: impl FnOnce(f64, f64) -> Result<Fit, String>) -> Result<(usize, usize, Vec<u8>), String> {
    Err(NONE.into())
}
